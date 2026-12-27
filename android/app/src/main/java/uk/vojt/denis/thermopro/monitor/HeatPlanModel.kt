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
import java.io.OutputStream
import java.util.TimeZone
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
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
import uniffi.thermopro_ffi.checkWeather

internal enum class DataSource { Bluetooth, Server, Demo }
internal enum class Appearance { System, Light, Dark }
internal enum class AirOperation { Command, SignIn, SignOut }
internal enum class DeviceOperation { Exporting, Resetting }

internal const val PENDING_RESET = "pending_reset_delete_history"
private const val HISTORY_EXPORT_PREFIX = "heatplan-export-"

internal data class Dashboard(
    val source: DataSource? = null,
    val address: String = "",
    val allowLocalHttp: Boolean = false,
    val scene: JSONObject? = null,
    val error: String? = null,
    val connectionError: String? = null,
    val fileMessage: String? = null,
    val connecting: Boolean = false,
    val deviceOperation: DeviceOperation? = null,
    val resetPending: Boolean = false,
    val airOperation: AirOperation? = null,
    val airError: String? = null,
) {
    val dataBusy get() = connecting || deviceOperation != null || resetPending
    val serverUnavailable get() = source == DataSource.Server && error != null
}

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
    val initialTrace: Bitmap? = null,
    val busy: Boolean = true,
    val error: String? = null,
) {
    val geometryChanged get() = snapshot?.optBoolean("dirty") == true
    val traceChanged get() = trace !== initialTrace
    val dirty get() = geometryChanged || traceChanged
}

internal class HeatPlanModel(application: Application, private val saved: SavedStateHandle) :
    AndroidViewModel(application) {
    private val preferences = application.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val bluetooth = (application as HeatPlanApplication).bluetooth
    private val config = bluetooth.config
    private val nativeLock = bluetooth.monitorLock
    val collection = bluetooth.status
    val supportsBackgroundCollection get() = bluetooth.supportsBackground
    private val editorUpdates = MutableStateFlow<PlanEditorView?>(null)
    val editor = editorUpdates.asStateFlow()
    private val editorLock = Mutex()
    private var draft: PlanEditor? = null
    private val traceFile = AtomicFile(File(application.filesDir, "trace-plan.png"))
    private var exampleTrace: Bitmap? = null
    private var remoteMonitor: Monitor? = null
    private var usesLocalMonitor = false
    private val monitor: Monitor? get() = if (usesLocalMonitor) bluetooth.monitor else remoteMonitor
    private val sessions = ServerSessions(application)
    // Accessed only while holding nativeLock.
    private var serverCookies: String? = null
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
    private val weatherUpdates = MutableStateFlow(WeatherChoice.read(preferences))
    val weather = weatherUpdates.asStateFlow()

    init {
        if (preferences.contains(PENDING_RESET)) {
            resetDevice()
        } else when (preferences.getString("source", null)) {
            DataSource.Bluetooth.name -> useBluetooth()
            DataSource.Server.name -> {
                val url = preferences.getString("server", "").orEmpty()
                connect(url, url.startsWith("http://", ignoreCase = true), validate = false)
            }
        }
    }

    fun useBluetooth() = changeSource(DataSource.Bluetooth) {
        bluetooth.openMonitor() to ""
    }

    fun importPlan(uri: Uri) {
        if (state.value.source == DataSource.Server || state.value.dataBusy) return
        updates.update { it.copy(fileMessage = null) }
        changeSource(DataSource.Bluetooth, onResult = { error ->
            if (error == null) updates.update { it.copy(fileMessage = "Plan imported.") }
        }) {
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

    private fun installPlan(bytes: ByteArray, saveReference: () -> Unit = {}): Monitor {
        checkConfig(bytes.toString(Charsets.UTF_8))
        val backup = readPlan()
        try {
            writePlan(bytes)
            val next = bluetooth.openMonitor(reload = true)
            try {
                saveReference()
                return next
            } catch (error: Exception) {
                runCatching { next.close() }.onFailure(error::addSuppressed)
                throw error
            }
        } catch (error: Exception) {
            try {
                if (backup == null) config.removePrivateFile() else writePlan(backup)
            } catch (restore: Exception) {
                error.addSuppressed(restore)
            }
            throw error
        }
    }

    fun exportPlan(uri: Uri) {
        if (state.value.source == DataSource.Server) return
        exportFile("Could not export the plan.") {
            val bytes = nativeLock.withLock { readPlan() ?: "{}".toByteArray() }
            writeExport(uri) { it.write(bytes) }
            "Plan exported."
        }
    }

    fun exportHistory(uri: Uri) {
        val fahrenheit = view.value.fahrenheit
        exportFile("Could not export local history.") {
            val temporary = File.createTempFile(HISTORY_EXPORT_PREFIX, ".csv", getApplication<Application>().cacheDir)
            try {
                // Use a separate SQLite connection while the dashboard keeps receiving readings.
                val rows = nativeLock.withLock { bluetooth.openMonitor(reload = true) }.use {
                    it.exportCsv(temporary.absolutePath, fahrenheit)
                }
                writeExport(uri) { output -> temporary.inputStream().use { it.copyTo(output) } }
                if (rows == 1uL) "Exported 1 reading." else "Exported $rows readings."
            } finally {
                temporary.delete()
            }
        }
    }

    private fun exportFile(fallback: String, export: suspend () -> String) {
        if (state.value.dataBusy) return
        updates.update { it.copy(deviceOperation = DeviceOperation.Exporting, fileMessage = null) }
        viewModelScope.launch {
            try {
                val message = withContext(Dispatchers.IO) { export() }
                updates.update { it.copy(fileMessage = message) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                updates.update { it.copy(fileMessage = e.message ?: fallback) }
            } finally {
                updates.update { it.copy(deviceOperation = null) }
            }
        }
    }

    private fun writeExport(uri: Uri, write: (OutputStream) -> Unit) {
        val resolver = getApplication<Application>().contentResolver
        requireNotNull(resolver.openOutputStream(uri, "wt")) { "Could not open the destination." }.use(write)
    }

    fun resetDevice(deleteHistory: Boolean = false) {
        val current = state.value
        if (current.connecting || current.deviceOperation != null || current.airOperation != null || editor.value != null) return
        updates.value = Dashboard(deviceOperation = DeviceOperation.Resetting)
        bluetooth.selectLocal(false)
        viewRefresh?.cancel()
        viewModelScope.launch {
            try {
                withContext(NonCancellable) {
                    nativeLock.withLock {
                        withContext(Dispatchers.IO) {
                            val erase = deleteHistory || preferences.getBoolean(PENDING_RESET, false)
                            check(preferences.edit().putBoolean(PENDING_RESET, erase).commit()) {
                                "Could not save the reset choice."
                            }
                            usesLocalMonitor = false
                            remoteMonitor?.close()
                            remoteMonitor = null
                            serverCookies = null
                            bluetooth.resetLocalFiles(erase)
                            traceFile.removePrivateFile()
                            getApplication<Application>().cacheDir.listFiles().orEmpty()
                                .filter { it.name.startsWith(HISTORY_EXPORT_PREFIX) }
                                .forEach { check(it.delete() || !it.exists()) { "Could not remove a temporary export." } }
                            sessions.clearAll()
                            check(preferences.edit().clear().commit()) { "Could not reset settings." }
                        }
                        listOf("layer", "selection", "timelineIndex", "timelineRange", "chartRange").forEach {
                            saved.remove<Any>(it)
                        }
                        exampleTrace = null
                        viewUpdates.value = PlanView()
                        weatherUpdates.value = WeatherChoice()
                        updates.value = Dashboard()
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                updates.value = Dashboard(resetPending = true, connectionError = e.message ?: "Could not finish the reset.")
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
        if (state.value.source == DataSource.Server || state.value.dataBusy || editor.value != null) return
        val example = state.value.source == DataSource.Demo
        val savedExampleTrace = exampleTrace
        editorUpdates.value = PlanEditorView(example, busy = false)
        editOnWorker { view ->
            val json = nativeLock.withLock {
                if (example) checkNotNull(monitor).localPlanConfig()
                else readPlan()?.toString(Charsets.UTF_8) ?: "{}"
            }
            val plan = PlanEditor.open(json)
            draft = plan
            val trace = if (example) savedExampleTrace else readTrace(traceFile)
            view.copy(snapshot = JSONObject(plan.snapshot()), trace = trace, initialTrace = trace)
        }
    }

    fun editPlan(operation: JSONObject, onSuccess: () -> Unit = {}) = editOnWorker(onSuccess) { view ->
        view.copy(snapshot = JSONObject(checkNotNull(draft).applyEdit(operation.toString())))
    }

    fun undoPlan() = editOnWorker { view -> view.copy(snapshot = JSONObject(checkNotNull(draft).undo())) }

    fun redoPlan() = editOnWorker { view -> view.copy(snapshot = JSONObject(checkNotNull(draft).redo())) }

    fun importTrace(uri: Uri) = editOnWorker { view ->
        view.copy(trace = decodeTrace(getApplication<Application>().contentResolver, uri))
    }

    fun removeTrace() = editOnWorker { view -> view.copy(trace = null) }

    private fun saveLocalTrace(view: PlanEditorView) {
        if (!view.traceChanged) return
        val image = view.trace
        if (image == null) traceFile.removePrivateFile() else writeTrace(traceFile, image)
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
        if (view.busy || !view.dirty || state.value.dataBusy || state.value.source == DataSource.Server) return
        if (!view.geometryChanged) {
            editOnWorker(onSuccess = {
                if (view.example) exampleTrace = view.trace
                closePlanEditor()
            }) {
                if (!it.example) saveLocalTrace(it)
                it
            }
            return
        }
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
                if (error == null) {
                    if (view.example) exampleTrace = view.trace
                    closePlanEditor()
                }
            }) {
                if (view.example) Monitor.demoWithPlan(demoOffset(), json) to ""
                else installPlan(json.toByteArray(Charsets.UTF_8)) { saveLocalTrace(view) } to ""
            }
        }
    }

    fun showDemo() = changeSource(DataSource.Demo, onResult = { error ->
        if (error == null) exampleTrace = null
    }) { Monitor.demo(demoOffset()) to "" }

    private fun demoOffset(): Long = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000L

    fun connect(address: String, allowLocalHttp: Boolean, validate: Boolean = true) =
        changeSource(DataSource.Server) {
            val url = serverAddress(address, allowLocalHttp)
            val checked = if (validate) checkServer(url).url else url
            val next = Monitor.server(checked)
            val weather = WeatherChoice.read(preferences)
            runCatching { next.setWeather(weather.url, weather.home) }
            next to checked
        }

    private fun changeSource(
        source: DataSource, onResult: (String?) -> Unit = {}, create: () -> Pair<Monitor, String>,
    ) {
        if (state.value.dataBusy) return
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
                        val previous = remoteMonitor
                        usesLocalMonitor = source == DataSource.Bluetooth
                        bluetooth.replaceMonitor(next.takeIf { usesLocalMonitor })
                        remoteMonitor = next.takeUnless { usesLocalMonitor }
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
                bluetooth.selectLocal(source == DataSource.Bluetooth)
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
        bluetooth.visible(this, true)
        if (poll?.isActive == true) return
        poll = viewModelScope.launch {
            while (true) {
                refresh()
                delay(if (state.value.source == DataSource.Server) 5_000 else 1_500)
            }
        }
    }

    fun background() {
        bluetooth.visible(this, false)
        poll?.cancel()
        poll = null
        viewModelScope.launch {
            nativeLock.withLock {
                try {
                    withContext(Dispatchers.IO) { remoteMonitor?.pause() }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    updates.update { it.copy(error = e.message ?: "Could not save local history.") }
                }
            }
        }
    }

    fun updateScan() = bluetooth.refreshScan()
    fun startBackgroundCollection() = bluetooth.startBackground()
    fun stopBackgroundCollection() = bluetooth.stopBackground()
    fun backgroundNotificationsDenied() = bluetooth.notificationsDenied()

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

    /** Keeps the service after it has answered once; an empty address turns the weather off. */
    fun useWeather(url: String, home: String) {
        if (weather.value.checking) return
        val before = weather.value.copy(error = null)
        weatherUpdates.value = before.copy(checking = true)
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) {
                    if (url.isNotEmpty()) checkWeather(url, home)
                    nativeLock.withLock {
                        WeatherChoice(url, home).write(preferences)
                        if (state.value.source != DataSource.Demo) monitor?.setWeather(url, home)
                    }
                }
                weatherUpdates.value = WeatherChoice(url, home)
                refresh()
            } catch (e: CancellationException) {
                weatherUpdates.value = before
                throw e
            } catch (e: Exception) {
                weatherUpdates.value = before.copy(error = e.message ?: "Could not ask the weather service.")
            }
        }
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
        bluetooth.visible(this, false)
        CoroutineScope(Dispatchers.IO).launch {
            editorLock.withLock { draft?.close(); draft = null }
            nativeLock.withLock {
                runCatching { remoteMonitor?.pause() }
                remoteMonitor?.close()
                remoteMonitor = null
            }
        }
        super.onCleared()
    }
}
