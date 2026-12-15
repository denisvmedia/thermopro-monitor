package uk.vojt.denis.thermopro.monitor

import android.app.Application
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.util.AtomicFile
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileNotFoundException
import java.util.TimeZone
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONObject
import uniffi.thermopro_ffi.Monitor
import uniffi.thermopro_ffi.PlanEditor
import uniffi.thermopro_ffi.checkConfig
import uniffi.thermopro_ffi.checkServer

internal enum class DataSource { Bluetooth, Server, Demo }
internal enum class Appearance { System, Light, Dark }
internal enum class AirOperation { Command, SignIn, SignOut }

internal data class Dashboard(
    val source: DataSource? = null,
    val address: String = "",
    val allowLocalHttp: Boolean = false,
    val scene: JSONObject? = null,
    val error: String? = null,
    val connectionError: String? = null,
    val fileMessage: String? = null,
    val connecting: Boolean = false,
    val scan: ScanState = ScanState.Stopped,
    val airOperation: AirOperation? = null,
    val airError: String? = null,
)

internal data class PlanView(
    val layer: String = "t",
    val selection: String? = null,
    val timelineIndex: Int? = null,
    val timelineRange: String = "86400",
    val chartRange: String = "86400",
    val fahrenheit: Boolean = false,
    val appearance: Appearance = Appearance.Dark,
)

internal data class PlanEditorView(
    val example: Boolean,
    val snapshot: JSONObject? = null,
    val trace: Bitmap? = null,
    val busy: Boolean = true,
    val error: String? = null,
)

internal class HeatPlanModel(application: Application, private val saved: SavedStateHandle) :
    AndroidViewModel(application) {
    private val preferences = application.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val database = File(application.filesDir, "history.db")
    private val config = AtomicFile(File(application.filesDir, "config.json"))
    private val nativeLock = Mutex()
    private val editorUpdates = MutableStateFlow<PlanEditorView?>(null)
    val editor = editorUpdates.asStateFlow()
    private val editorLock = Mutex()
    private var draft: PlanEditor? = null
    private val traceFile = AtomicFile(File(application.filesDir, "trace-plan.png"))
    private var monitor: Monitor? = null
    private val sessions = ServerSessions(application)
    // Accessed only while holding nativeLock.
    private var serverCookies: String? = null
    private var foreground = false
    private var poll: Job? = null

    private val updates = MutableStateFlow(Dashboard())
    val state = updates.asStateFlow()
    private val viewUpdates = MutableStateFlow(
        PlanView(
            layer = saved["layer"] ?: "t",
            selection = saved["selection"],
            timelineIndex = saved["timelineIndex"],
            timelineRange = saved["timelineRange"] ?: "86400",
            chartRange = saved["chartRange"] ?: "86400",
            fahrenheit = preferences.getBoolean("fahrenheit", false),
            appearance = Appearance.entries.firstOrNull { it.name == preferences.getString("appearance", "") }
                ?: Appearance.Dark,
        )
    )
    val view = viewUpdates.asStateFlow()
    private val packets = Channel<Advertisement>(capacity = 64, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    private val scanner = BluetoothScan(application, ::scanChanged) { packets.trySend(it) }

    init {
        viewModelScope.launch(Dispatchers.IO) {
            for (packet in packets) {
                nativeLock.withLock {
                    if (state.value.source == DataSource.Bluetooth && state.value.scan == ScanState.Scanning) {
                        monitor?.receiveAdvertisement(
                            packet.name, packet.address, packet.manufacturer, packet.data,
                            packet.rssi, packet.receivedMs,
                        )
                    }
                }
            }
        }
        when (preferences.getString("source", null)) {
            DataSource.Bluetooth.name -> useBluetooth()
            DataSource.Server.name -> {
                val url = preferences.getString("server", "").orEmpty()
                connect(url, url.startsWith("http://", ignoreCase = true), validate = false)
            }
        }
    }

    fun useBluetooth() = changeSource(DataSource.Bluetooth) {
        openBluetooth() to ""
    }

    private fun openBluetooth(): Monitor {
        // Finish AtomicFile recovery before Rust opens the base file on its own.
        try {
            config.openRead().close()
        } catch (_: FileNotFoundException) {
            // A new installation, with no imported floor plan yet.
        }
        return Monitor.localWithAppScanner(config.baseFile.absolutePath, database.absolutePath)
    }

    fun importPlan(uri: Uri) {
        if (state.value.source == DataSource.Server) return
        changeSource(DataSource.Bluetooth) {
            val resolver = getApplication<Application>().contentResolver
            val bytes = requireNotNull(resolver.openInputStream(uri)) { "Could not open the plan." }.use { input ->
                val output = ByteArrayOutputStream()
                val buffer = ByteArray(8192)
                var read = input.read(buffer)
                while (read >= 0) {
                    require(output.size() + read <= 4 * 1024 * 1024) { "The plan exceeds 4 MB." }
                    output.write(buffer, 0, read)
                    read = input.read(buffer)
                }
                output.toByteArray()
            }
            installPlan(bytes) to ""
        }
    }

    private fun installPlan(bytes: ByteArray): Monitor {
        checkConfig(bytes.toString(Charsets.UTF_8))
        val backup = readPlan()
        try {
            monitor?.pause()
            writePlan(bytes)
            return openBluetooth()
        } catch (error: Exception) {
            try {
                if (backup == null) config.delete() else writePlan(backup)
            } catch (restore: Exception) {
                error.addSuppressed(restore)
            }
            monitor?.resume()
            throw error
        }
    }

    fun exportPlan(uri: Uri) {
        if (state.value.source == DataSource.Server) return
        viewModelScope.launch {
            nativeLock.withLock {
                val message = try {
                    withContext(Dispatchers.IO) {
                        val bytes = readPlan() ?: "{}".toByteArray()
                        val resolver = getApplication<Application>().contentResolver
                        requireNotNull(resolver.openOutputStream(uri, "wt")) { "Could not open the destination." }
                            .use { it.write(bytes) }
                    }
                    "Plan exported."
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    e.message ?: "Could not export the plan."
                }
                updates.update { it.copy(fileMessage = message) }
            }
        }
    }

    private fun readPlan(): ByteArray? = try {
        config.readFully()
    } catch (_: FileNotFoundException) {
        null
    }

    private fun writePlan(bytes: ByteArray) {
        val output = config.startWrite()
        try {
            output.write(bytes)
            config.finishWrite(output)
        } catch (e: Exception) {
            config.failWrite(output)
            throw e
        }
    }

    fun openPlanEditor() {
        if (state.value.source == DataSource.Server || state.value.connecting || editor.value != null) return
        val example = state.value.source == DataSource.Demo
        editorUpdates.value = PlanEditorView(example, busy = false)
        editOnWorker { view ->
            val json = nativeLock.withLock {
                if (example) checkNotNull(monitor).localPlanConfig()
                else readPlan()?.toString(Charsets.UTF_8) ?: "{}"
            }
            val plan = PlanEditor.open(json)
            draft = plan
            view.copy(snapshot = JSONObject(plan.snapshot()), trace = if (example) null else readTrace(traceFile))
        }
    }

    fun editPlan(operation: JSONObject, onSuccess: () -> Unit = {}) = editOnWorker(onSuccess) { view ->
        view.copy(snapshot = JSONObject(checkNotNull(draft).applyEdit(operation.toString())))
    }

    fun undoPlan() = editOnWorker { view -> view.copy(snapshot = JSONObject(checkNotNull(draft).undo())) }

    fun redoPlan() = editOnWorker { view -> view.copy(snapshot = JSONObject(checkNotNull(draft).redo())) }

    fun importTrace(uri: Uri) = editOnWorker { view ->
        val image = decodeTrace(getApplication<Application>().contentResolver, uri)
        if (!view.example) writeTrace(traceFile, image)
        view.copy(trace = image)
    }

    fun removeTrace() = editOnWorker { view ->
        if (!view.example) traceFile.delete()
        view.copy(trace = null)
    }

    fun deleteLocalHistory(sensor: String) = editOnWorker { view ->
        check(state.value.source == DataSource.Bluetooth && !view.example) { "No local history is open." }
        nativeLock.withLock { checkNotNull(monitor).forgetSensor(sensor) }
        view
    }

    private fun editOnWorker(onSuccess: () -> Unit = {}, edit: suspend (PlanEditorView) -> PlanEditorView) {
        val view = editor.value ?: return
        if (view.busy) return
        editorUpdates.value = view.copy(busy = true, error = null)
        viewModelScope.launch {
            try {
                val next = withContext(Dispatchers.IO) { editorLock.withLock { edit(view) } }
                editorUpdates.value = next.copy(busy = false, error = null)
                onSuccess()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                editorUpdates.value = view.copy(busy = false, error = e.message ?: "Could not edit the plan.")
            }
        }
    }

    fun closePlanEditor() {
        val current = editor.value ?: return
        if (current.busy) return
        val previous = draft
        draft = null
        editorUpdates.value = null
        previous?.close()
    }

    fun savePlanEditor() {
        val view = editor.value ?: return
        if (view.busy || state.value.connecting || state.value.source == DataSource.Server) return
        editorUpdates.value = view.copy(busy = true, error = null)
        viewModelScope.launch {
            val json = try {
                withContext(Dispatchers.IO) { editorLock.withLock { checkNotNull(draft).config() } }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                editorUpdates.value = view.copy(busy = false, error = e.message ?: "Could not save the plan.")
                return@launch
            }
            changeSource(if (view.example) DataSource.Demo else DataSource.Bluetooth, onResult = { error ->
                editorUpdates.value = view.copy(busy = false, error = error)
                if (error == null) closePlanEditor()
            }) {
                if (view.example) Monitor.demoWithPlan(demoOffset(), json) to ""
                else installPlan(json.toByteArray(Charsets.UTF_8)) to ""
            }
        }
    }

    fun showDemo() = changeSource(DataSource.Demo) { Monitor.demo(demoOffset()) to "" }

    private fun demoOffset(): Long = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000L

    fun connect(address: String, allowLocalHttp: Boolean, validate: Boolean = true) =
        changeSource(DataSource.Server) {
            val url = serverAddress(address, allowLocalHttp)
            val checked = if (validate) checkServer(url).url else url
            Monitor.server(checked) to checked
        }

    private fun changeSource(
        source: DataSource, onResult: (String?) -> Unit = {}, create: () -> Pair<Monitor, String>,
    ) {
        if (state.value.connecting) return
        updates.update { it.copy(connecting = true, connectionError = null) }
        viewModelScope.launch {
            var error: String? = null
            try {
                nativeLock.withLock {
                    val address = withContext(Dispatchers.IO) {
                        val (next, address) = create()
                        serverCookies = if (source == DataSource.Server && httpsEndpoint(address) != null)
                            runCatching { sessions.read(address) }.getOrNull()
                        else null
                        serverCookies?.let(next::setSession)
                        val previous = monitor
                        monitor = next
                        runCatching { previous?.pause() }
                        previous?.close()
                        if (source != DataSource.Demo) {
                            preferences.edit().putString("source", source.name).putString("server", address).apply()
                        }
                        address
                    }
                    updates.value = Dashboard(
                        source = source,
                        address = address,
                        allowLocalHttp = address.startsWith("http://", ignoreCase = true),
                        connecting = true,
                    )
                }
                updateScan()
                refresh()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = e.message ?: "Could not open this data source."
                updates.update { it.copy(connectionError = error) }
                updateScan()
            } finally {
                updates.update { it.copy(connecting = false) }
            }
            onResult(error)
        }
    }

    fun foreground() {
        foreground = true
        updateScan()
        if (poll?.isActive == true) return
        poll = viewModelScope.launch {
            while (true) {
                refresh()
                delay(if (state.value.source == DataSource.Server) 5_000 else 1_500)
            }
        }
    }

    fun background() {
        foreground = false
        updateScan()
        poll?.cancel()
        poll = null
        viewModelScope.launch {
            nativeLock.withLock {
                try {
                    withContext(Dispatchers.IO) { monitor?.pause() }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    updates.update { it.copy(error = e.message ?: "Could not save local history.") }
                }
            }
        }
    }

    fun updateScan() {
        if (foreground && state.value.source == DataSource.Bluetooth) scanner.start()
        else scanner.stop()
    }

    private fun scanChanged(status: ScanState) {
        updates.update { it.copy(scan = status) }
        viewModelScope.launch(Dispatchers.IO) {
            nativeLock.withLock {
                if (state.value.source == DataSource.Bluetooth) {
                    monitor?.setAppScanning(state.value.scan == ScanState.Scanning)
                }
            }
        }
    }

    private suspend fun refresh() {
        nativeLock.withLock {
            val current = monitor ?: return@withLock
            val choice = view.value
            try {
                // Keep native I/O off the UI thread and publish the result on the ViewModel's dispatcher.
                val scene = withContext(Dispatchers.IO) {
                    val request = JSONObject().put("layer", choice.layer)
                        .put("sel", choice.selection)
                        .put("idx", choice.timelineIndex)
                        .put("span", choice.timelineRange)
                        .put("chart", false)
                        .put("ac_controls", state.value.source == DataSource.Server)
                        .put("heat_cols", 100)
                        .put("limit", 65535)
                        .put("fahrenheit", choice.fahrenheit)
                    JSONObject(current.scene(request.toString()))
                }
                if (view.value == choice) updates.update { it.copy(scene = scene, error = null) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (view.value == choice) updates.update { it.copy(error = e.message ?: "Could not load readings.") }
            }
        }
    }

    fun changeAirConditioner(name: String, field: String, value: Any) =
        runAirOperation(AirOperation.Command) { monitor, dashboard ->
            val controls = dashboard.scene?.optJSONObject("ac_controls")?.let(AirControls::read)
            check(controls?.canChange == true && controls.units.any { it.name == name }) {
                "This air conditioner is not available for changes."
            }
            monitor.changeAirConditioner(name, JSONObject().put(field, value).toString())
        }

    fun verifyAirSignIn(cookies: String, accepted: () -> Unit) =
        runAirOperation(AirOperation.SignIn, onSuccess = accepted) { monitor, dashboard ->
            check(httpsEndpoint(dashboard.address) != null) { "Use HTTPS to sign in to this server." }
            monitor.setSession(cookies)
            try {
                val control = AirControls.read(JSONObject(monitor.airConditioners()))
                check(control.requiresSignIn && control.signedIn) { "Finish signing in on the server’s page." }
                sessions.save(dashboard.address, cookies)
                serverCookies = cookies
            } catch (e: Exception) {
                monitor.setSession(serverCookies)
                throw e
            }
        }

    fun clearAirError() {
        updates.update { it.copy(airError = null) }
    }

    fun signOutAir() = runAirOperation(AirOperation.SignOut) { monitor, dashboard ->
        sessions.clear(dashboard.address)
        serverCookies = null
        monitor.setSession(null)
    }

    private fun runAirOperation(
        kind: AirOperation, onSuccess: () -> Unit = {}, change: (Monitor, Dashboard) -> Unit,
    ) {
        val starting = state.value
        if (starting.source != DataSource.Server || starting.connecting || starting.airOperation != null) return
        updates.update { it.copy(airOperation = kind, airError = null) }
        viewModelScope.launch {
            var error: String? = null
            var applied = false
            try {
                nativeLock.withLock {
                    val current = state.value
                    val active = monitor
                    if (current.source == DataSource.Server && current.address == starting.address &&
                        !current.connecting && active != null) {
                        withContext(Dispatchers.IO) { change(active, current) }
                        applied = true
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = e.message ?: "Could not update the air conditioner."
            }
            refresh()
            if (state.value.source == DataSource.Server && state.value.address == starting.address) {
                updates.update { it.copy(airOperation = null, airError = error) }
                if (applied) onSuccess()
            }
        }
    }

    suspend fun readHistory(sensor: String, span: HistorySpan): JSONObject? = withContext(Dispatchers.IO) {
        nativeLock.withLock {
            monitor?.chart(sensor, span.from, span.to, 300L)
                ?.takeUnless { it == "null" }?.let(::JSONObject)
        }
    }

    fun select(id: String) = changeView { it.copy(selection = id) }
    fun layer(layer: String) = changeView { it.copy(layer = layer) }
    fun timeline(index: Int?) = changeView { it.copy(timelineIndex = index) }
    fun timelineRange(range: String) = changeView { it.copy(timelineRange = range, timelineIndex = null) }
    fun range(range: String) = changeView { it.copy(chartRange = range) }

    fun fahrenheit(enabled: Boolean) {
        preferences.edit().putBoolean("fahrenheit", enabled).apply()
        changeView { it.copy(fahrenheit = enabled) }
    }

    fun appearance(appearance: Appearance) {
        preferences.edit().putString("appearance", appearance.name).apply()
        viewUpdates.update { it.copy(appearance = appearance) }
    }

    private var viewRefresh: Job? = null

    private fun changeView(change: (PlanView) -> PlanView) {
        val current = change(view.value)
        viewUpdates.value = current
        saved["layer"] = current.layer
        saved["selection"] = current.selection
        saved["timelineIndex"] = current.timelineIndex
        saved["timelineRange"] = current.timelineRange
        saved["chartRange"] = current.chartRange
        viewRefresh?.cancel()
        viewRefresh = viewModelScope.launch { refresh() }
    }

    override fun onCleared() {
        scanner.stop()
        packets.close()
        CoroutineScope(Dispatchers.IO).launch {
            editorLock.withLock { draft?.close(); draft = null }
            nativeLock.withLock {
                runCatching { monitor?.pause() }
                monitor?.close()
                monitor = null
            }
        }
        super.onCleared()
    }
}
