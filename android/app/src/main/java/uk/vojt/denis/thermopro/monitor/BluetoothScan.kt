package uk.vojt.denis.thermopro.monitor

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.BluetoothManager
import android.bluetooth.le.BluetoothLeScanner
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanRecord
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.Context
import android.content.pm.PackageManager
import android.location.LocationManager
import android.os.Build
import android.os.SystemClock
import androidx.annotation.RequiresApi
import androidx.core.content.ContextCompat

internal enum class ScanState {
    Stopped, Scanning, PermissionRequired, BluetoothOff, LocationOff, Unavailable, Failed
}

internal data class Advertisement(
    val name: String,
    val address: String,
    val manufacturer: UShort,
    val data: ByteArray,
    val rssi: Short,
    val receivedMs: Long,
)

internal class BluetoothScan(
    private val context: Context,
    private val status: (ScanState) -> Unit,
    private val receive: (Advertisement) -> Unit,
) {
    private data class Active(val scanner: BluetoothLeScanner, val callback: ScanCallback, val filtered: Boolean)

    private var active: Active? = null

    // The UI's runtime permission checks and the guarded calls below use the same set.
    @SuppressLint("MissingPermission")
    fun start(filtered: Boolean) {
        if (permissions.any { ContextCompat.checkSelfPermission(context, it) != PackageManager.PERMISSION_GRANTED }) {
            stop(ScanState.PermissionRequired)
            return
        }
        try {
            val adapter = context.getSystemService(BluetoothManager::class.java)?.adapter
            if (adapter == null) {
                stop(ScanState.Unavailable)
                return
            }
            if (!adapter.isEnabled) {
                stop(ScanState.BluetoothOff)
                return
            }
            if (Build.VERSION.SDK_INT <= 30 && !locationEnabled()) {
                stop(ScanState.LocationOff)
                return
            }
            if (active?.filtered == filtered) {
                status(ScanState.Scanning)
                return
            }
            val scanner = adapter.bluetoothLeScanner
            if (scanner == null) {
                stop(ScanState.Unavailable)
                return
            }
            val callback = object : ScanCallback() {
                override fun onScanResult(callbackType: Int, result: ScanResult) {
                    if (active?.callback === this) read(result)
                }

                override fun onBatchScanResults(results: MutableList<ScanResult>) {
                    if (active?.callback === this) results.forEach(::read)
                }

                override fun onScanFailed(errorCode: Int) {
                    if (active?.callback === this) stop(ScanState.Failed)
                }
            }
            stopActive()
            active = Active(scanner, callback, filtered)
            val filters = if (filtered && Build.VERSION.SDK_INT >= 33) listOf(
                backgroundScanFilter(),
            ) else emptyList()
            scanner.startScan(
                filters,
                ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_BALANCED).build(),
                callback,
            )
            status(ScanState.Scanning)
        } catch (_: SecurityException) {
            stop(ScanState.PermissionRequired)
        } catch (_: IllegalStateException) {
            stop(ScanState.BluetoothOff)
        }
    }

    @SuppressLint("MissingPermission")
    fun stop(reason: ScanState = ScanState.Stopped) {
        stopActive()
        status(reason)
    }

    @SuppressLint("MissingPermission")
    private fun stopActive() {
        val scan = active
        active = null
        if (scan != null) {
            // The permissions or adapter state may have changed since startScan.
            runCatching { scan.scanner.stopScan(scan.callback) }
        }
    }

    @SuppressLint("MissingPermission")
    private fun read(result: ScanResult) {
        val record = result.scanRecord ?: return
        val data = record.manufacturerSpecificData
        if (data.size() != 1) return
        try {
            val name = record.deviceName ?: result.device.name ?: return
            val lag = (SystemClock.elapsedRealtimeNanos() - result.timestampNanos).coerceAtLeast(0)
            receive(
                Advertisement(
                    name, result.device.address, data.keyAt(0).toUShort(),
                    data.valueAt(0), result.rssi.toShort(), System.currentTimeMillis() - lag / 1_000_000,
                )
            )
        } catch (_: SecurityException) {
            stop(ScanState.PermissionRequired)
        }
    }

    private fun locationEnabled(): Boolean {
        val location = context.getSystemService(LocationManager::class.java) ?: return false
        return if (Build.VERSION.SDK_INT >= 28) location.isLocationEnabled else
            location.isProviderEnabled(LocationManager.GPS_PROVIDER) ||
                location.isProviderEnabled(LocationManager.NETWORK_PROVIDER)
    }

    companion object {
        @RequiresApi(33)
        internal fun backgroundScanFilter(): ScanFilter =
            // Android's Bluetooth service drops a type-only filter when unpacking it.
            // A zero mask accepts manufacturer data without pinning its changing ID.
            ScanFilter.Builder().setAdvertisingDataTypeWithData(
                ScanRecord.DATA_TYPE_MANUFACTURER_SPECIFIC_DATA,
                byteArrayOf(0),
                byteArrayOf(0),
            ).build()

        val permissions: Array<String>
            get() = if (Build.VERSION.SDK_INT >= 31) {
                arrayOf(Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT)
            } else {
                arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION)
            }
    }
}
