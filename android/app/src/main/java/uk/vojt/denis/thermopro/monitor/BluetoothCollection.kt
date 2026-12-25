package uk.vojt.denis.thermopro.monitor

import android.bluetooth.BluetoothAdapter
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.database.sqlite.SQLiteDatabase
import android.location.LocationManager
import android.os.Build
import android.util.AtomicFile
import androidx.core.content.ContextCompat
import java.io.File
import java.io.FileNotFoundException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import uniffi.thermopro_ffi.Monitor

internal enum class CollectionMode { Off, Starting, Running, Stopping }

internal data class CollectionStatus(
    val scan: ScanState = ScanState.Stopped,
    val mode: CollectionMode = CollectionMode.Off,
    val notice: String? = null,
    val notificationsBlocked: Boolean = false,
    val storageError: String? = null,
)

/** Owns the one local monitor and radio scan for both the dashboard and foreground service. */
internal class BluetoothCollection(private val context: Context) {
    val monitorLock = Mutex()
    val config = AtomicFile(File(context.filesDir, "config.json"))
    private val database = File(context.filesDir, "history.db")
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val packets = Channel<Advertisement>(capacity = 64, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    private val updates = MutableStateFlow(CollectionStatus())
    val status = updates.asStateFlow()

    // Native monitor operations run off the main thread under monitorLock.
    var monitor: Monitor? = null
        private set
    private var nativeScanning = false

    // Activity and service lifecycle changes run on the main thread.
    private val visible = mutableSetOf<Any>()
    private var localSelected = false
    private val scanner = BluetoothScan(context, ::scanChanged, ::receive)
    val supportsBackground get() = Build.VERSION.SDK_INT >= 33

    init {
        val filter = IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED).apply {
            addAction(LocationManager.MODE_CHANGED_ACTION)
        }
        ContextCompat.registerReceiver(context, object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = refreshScan()
        }, filter, ContextCompat.RECEIVER_EXPORTED)
        scope.launch(Dispatchers.IO) {
            for (packet in packets) {
                monitorLock.withLock {
                    if (status.value.scan == ScanState.Scanning) {
                        syncNativeScan()
                        monitor?.receiveAdvertisement(
                            packet.name, packet.address, packet.manufacturer, packet.data,
                            packet.rssi, packet.receivedMs,
                        )
                    }
                }
            }
        }
    }

    private fun receive(packet: Advertisement) {
        packets.trySend(packet)
    }

    /** Caller holds monitorLock. Finish any config recovery before Rust reads the base file. */
    fun openMonitor(reload: Boolean = false): Monitor {
        if (!reload) monitor?.let { return it }
        try {
            config.openRead().close()
        } catch (_: FileNotFoundException) {
            // An install with no saved floor plan.
        }
        val next = Monitor.localWithAppScanner(config.baseFile.absolutePath, database.absolutePath)
        val weather = WeatherChoice.read(context.getSharedPreferences("settings", Context.MODE_PRIVATE))
        // It was checked before it was kept. Without a forecast the readings still count.
        runCatching { next.setWeather(weather.url, weather.home) }
        return next
    }

    /** Caller holds monitorLock and has stopped discovery. */
    fun resetLocalFiles(deleteHistory: Boolean) {
        if (!deleteHistory) monitor?.pause()
        monitor?.close()
        monitor = null
        nativeScanning = false
        while (packets.tryReceive().isSuccess) Unit
        config.removePrivateFile()
        if (deleteHistory) {
            SQLiteDatabase.deleteDatabase(database)
            check(context.filesDir.list()?.none {
                it == database.name || it.startsWith("${database.name}-")
            } == true) { "Could not delete the local history." }
        }
        updates.value = CollectionStatus(mode = status.value.mode)
    }

    /** Caller holds monitorLock. A rejected config leaves its current monitor in place. */
    fun replaceMonitor(next: Monitor?) {
        val previous = monitor
        if (previous === next) return
        monitor = next
        nativeScanning = false
        previous?.let {
            save(it)
            it.close()
        }
        syncNativeScan()
    }

    fun selectLocal(selected: Boolean) {
        localSelected = selected
        if (!selected) stopBackground()
        refreshScan()
    }

    fun visible(owner: Any, present: Boolean) {
        if (present) visible.add(owner) else visible.remove(owner)
        refreshScan()
    }

    fun startBackground() {
        val current = status.value
        if (!supportsBackground || !localSelected || visible.isEmpty() || current.mode != CollectionMode.Off) return
        if (current.scan != ScanState.Scanning) {
            updates.update { it.copy(notice = "Start Bluetooth discovery before starting background collection.") }
            return
        }
        if (!BluetoothCollectionService.notificationsReady(context)) {
            notificationsDenied()
            return
        }

        updates.update { it.copy(mode = CollectionMode.Starting, notice = null, notificationsBlocked = false) }
        try {
            ContextCompat.startForegroundService(context, Intent(context, BluetoothCollectionService::class.java))
        } catch (_: IllegalStateException) {
            serviceStopped("Open HeatPlan to start background collection.")
        } catch (_: SecurityException) {
            serviceStopped("Android did not allow background Bluetooth collection. Check the app permissions.")
        }
    }

    fun notificationsDenied() {
        updates.update {
            it.copy(notice = "Allow HeatPlan notifications to collect in the background.", notificationsBlocked = true)
        }
    }

    fun stopBackground() {
        val mode = status.value.mode
        if (mode == CollectionMode.Off || mode == CollectionMode.Stopping) return
        updates.update { it.copy(mode = CollectionMode.Stopping, notice = null, notificationsBlocked = false) }
        if (mode == CollectionMode.Running &&
            !context.stopService(Intent(context, BluetoothCollectionService::class.java))) {
            serviceStopped()
        }
        // A service still being started will promote itself and then stop.
        refreshScan()
    }

    fun serviceStarted(): Boolean {
        if (status.value.mode != CollectionMode.Starting || !localSelected) return false
        updates.update { it.copy(mode = CollectionMode.Running) }
        refreshScan()
        return true
    }

    fun serviceStopped(message: String? = null) {
        updates.update { it.copy(mode = CollectionMode.Off, notice = message ?: it.notice) }
        refreshScan()
    }

    fun refreshScan() {
        val background = status.value.mode == CollectionMode.Running
        if (background && !BluetoothCollectionService.notificationsReady(context)) {
            stopBackground()
            notificationsDenied()
            return
        }
        if (localSelected && (visible.isNotEmpty() || background)) scanner.start(filtered = background)
        else scanner.stop()
    }

    private fun scanChanged(scan: ScanState) {
        if (status.value.scan == scan) return
        updates.update { it.copy(scan = scan) }
        if (status.value.mode == CollectionMode.Running) BluetoothCollectionService.updateNotification(context, scan)
        scope.launch(Dispatchers.IO) { monitorLock.withLock { syncNativeScan() } }
    }

    private fun syncNativeScan() {
        val current = monitor ?: return
        val scanning = status.value.scan == ScanState.Scanning
        if (scanning == nativeScanning) return
        nativeScanning = scanning
        if (scanning) {
            current.resume()
            current.setAppScanning(true)
        } else {
            save(current)
        }
    }

    private fun save(current: Monitor) {
        try {
            current.pause()
            updates.update { it.copy(storageError = null) }
        } catch (e: Exception) {
            updates.update { it.copy(storageError = e.message ?: "Could not save local history.") }
        }
    }
}

internal fun AtomicFile.removePrivateFile() {
    delete()
    check(listOf("", ".new", ".bak").none { File(baseFile.path + it).exists() }) {
        "Could not remove ${baseFile.name}."
    }
}
