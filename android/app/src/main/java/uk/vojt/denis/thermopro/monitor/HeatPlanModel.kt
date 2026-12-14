package uk.vojt.denis.thermopro.monitor

import android.app.Application
import android.content.Context
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import java.io.File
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
import uniffi.thermopro_ffi.checkServer

internal enum class DataSource { Bluetooth, Server, Demo }
internal enum class Appearance { System, Light, Dark }

internal data class Dashboard(
    val source: DataSource? = null,
    val address: String = "",
    val allowLocalHttp: Boolean = false,
    val scene: JSONObject? = null,
    val error: String? = null,
    val connectionError: String? = null,
    val connecting: Boolean = false,
    val scan: ScanState = ScanState.Stopped,
)

internal data class PlanView(
    val layer: String = "t",
    val selection: String? = null,
    val timelineIndex: Int? = null,
    val chartRange: String = "86400",
    val fahrenheit: Boolean = false,
    val appearance: Appearance = Appearance.System,
)

internal class HeatPlanModel(application: Application, private val saved: SavedStateHandle) :
    AndroidViewModel(application) {
    private val preferences = application.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val database = File(application.filesDir, "history.db")
    private val config = File(application.filesDir, "config.json")
    private val nativeLock = Mutex()
    private var monitor: Monitor? = null
    private var foreground = false
    private var poll: Job? = null

    private val updates = MutableStateFlow(Dashboard())
    val state = updates.asStateFlow()
    private val viewUpdates = MutableStateFlow(
        PlanView(
            layer = saved["layer"] ?: "t",
            selection = saved["selection"],
            timelineIndex = saved["timelineIndex"],
            chartRange = saved["chartRange"] ?: "86400",
            fahrenheit = preferences.getBoolean("fahrenheit", false),
            appearance = Appearance.entries.firstOrNull { it.name == preferences.getString("appearance", "") }
                ?: Appearance.System,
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
        Monitor.localWithAppScanner(config.absolutePath, database.absolutePath) to ""
    }

    fun showDemo() = changeSource(DataSource.Demo) {
        val offset = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000L
        Monitor.demo(offset) to ""
    }

    fun connect(address: String, allowLocalHttp: Boolean, validate: Boolean = true) =
        changeSource(DataSource.Server) {
            val url = serverAddress(address, allowLocalHttp)
            val checked = if (validate) checkServer(url).url else url
            Monitor.server(checked) to checked
        }

    private fun changeSource(source: DataSource, create: () -> Pair<Monitor, String>) {
        if (state.value.connecting) return
        updates.update { it.copy(connecting = true, connectionError = null) }
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) {
                    nativeLock.withLock {
                        val (next, address) = create()
                        val previous = monitor
                        monitor = next
                        runCatching { previous?.pause() }
                        previous?.close()
                        updates.value = Dashboard(
                            source = source,
                            address = address,
                            allowLocalHttp = address.startsWith("http://", ignoreCase = true),
                            connecting = true,
                        )
                        if (source != DataSource.Demo) {
                            preferences.edit().putString("source", source.name).putString("server", address).apply()
                        }
                    }
                }
                updateScan()
                refresh()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                updates.update { it.copy(connectionError = e.message ?: "Could not open this data source.") }
            } finally {
                updates.update { it.copy(connecting = false) }
            }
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
        viewModelScope.launch(Dispatchers.IO) {
            nativeLock.withLock {
                try {
                    monitor?.pause()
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
        withContext(Dispatchers.IO) {
            nativeLock.withLock {
                val current = monitor ?: return@withLock
                val choice = view.value
                try {
                    val request = JSONObject().put("layer", choice.layer)
                        .put("sel", choice.selection)
                        .put("idx", choice.timelineIndex)
                        .put("range", choice.chartRange)
                        .put("heat_cols", 100)
                        .put("limit", 65535)
                        .put("fahrenheit", choice.fahrenheit)
                    val scene = JSONObject(current.scene(request.toString()))
                    if (view.value == choice) updates.update { it.copy(scene = scene, error = null) }
                } catch (e: Exception) {
                    updates.update { it.copy(error = e.message ?: "Could not load readings.") }
                }
            }
        }
    }

    fun select(id: String) = changeView { it.copy(selection = id) }
    fun layer(layer: String) = changeView { it.copy(layer = layer) }
    fun timeline(index: Int?) = changeView { it.copy(timelineIndex = index) }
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
        saved["chartRange"] = current.chartRange
        viewRefresh?.cancel()
        viewRefresh = viewModelScope.launch { refresh() }
    }

    override fun onCleared() {
        scanner.stop()
        packets.close()
        CoroutineScope(Dispatchers.IO).launch {
            nativeLock.withLock {
                runCatching { monitor?.pause() }
                monitor?.close()
                monitor = null
            }
        }
        super.onCleared()
    }
}
