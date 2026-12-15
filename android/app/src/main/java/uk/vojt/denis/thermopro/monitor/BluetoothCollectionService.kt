package uk.vojt.denis.thermopro.monitor

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

class BluetoothCollectionService : Service() {
    private val collector get() = (application as HeatPlanApplication).bluetooth
    private var error: String? = null
    private val idleReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (collector.status.value.mode == CollectionMode.Running &&
                context.getSystemService(PowerManager::class.java)?.isDeviceIdleMode == false) {
                // A scan can stay registered when Android stops delivering results during Doze.
                    Log.d("HeatPlanBluetooth", "Refreshing active background scan after leaving Doze")
                collector.refreshScan(restart = true)
            }
        }
    }

    override fun onCreate() {
        super.onCreate()
        ContextCompat.registerReceiver(this, idleReceiver,
            IntentFilter(PowerManager.ACTION_DEVICE_IDLE_MODE_CHANGED), ContextCompat.RECEIVER_NOT_EXPORTED)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (Build.VERSION.SDK_INT < 33) {
            stopSelf(startId)
            return START_NOT_STICKY
        }
        if (intent?.action == STOP) {
            collector.stopBackground()
            stopSelf(startId)
            return START_NOT_STICKY
        }
        try {
            ServiceCompat.startForeground(this, NOTIFICATION_ID, notification(this, collector.status.value.scan),
                ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
            if (!collector.serviceStarted()) stopSelf(startId)
        } catch (_: SecurityException) {
            error = "Android did not allow background Bluetooth collection. Check the app permissions."
            stopSelf(startId)
        } catch (_: IllegalStateException) {
            error = "Open HeatPlan to start background collection."
            stopSelf(startId)
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        unregisterReceiver(idleReceiver)
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        collector.serviceStopped(error)
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL_ID = "bluetooth_collection"
        private const val STOP = "uk.vojt.denis.thermopro.monitor.STOP_BLUETOOTH_COLLECTION"
        internal const val NOTIFICATION_ID = 207

        internal fun notificationsReady(context: Context): Boolean {
            val manager = context.getSystemService(NotificationManager::class.java) ?: return false
            manager.createNotificationChannel(NotificationChannel(
                CHANNEL_ID, "Thermometer collection", NotificationManager.IMPORTANCE_LOW,
            ))
            return (Build.VERSION.SDK_INT < 33 || ContextCompat.checkSelfPermission(
                context, Manifest.permission.POST_NOTIFICATIONS,
            ) == PackageManager.PERMISSION_GRANTED) && manager.areNotificationsEnabled() &&
                manager.getNotificationChannel(CHANNEL_ID)?.importance != NotificationManager.IMPORTANCE_NONE
        }

        @SuppressLint("MissingPermission")
        internal fun updateNotification(context: Context, scan: ScanState) {
            if (notificationsReady(context)) {
                context.getSystemService(NotificationManager::class.java)
                    ?.notify(NOTIFICATION_ID, notification(context, scan))
            }
        }

        private fun notification(context: Context, scan: ScanState): Notification {
            val open = PendingIntent.getActivity(context, NOTIFICATION_ID,
                Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val stop = PendingIntent.getService(context, NOTIFICATION_ID,
                Intent(context, BluetoothCollectionService::class.java).setAction(STOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val detail = when (scan) {
                ScanState.Scanning -> "Reading nearby ThermoPro thermometers"
                ScanState.PermissionRequired -> "Collection paused · Bluetooth permission required"
                ScanState.BluetoothOff -> "Collection paused · Bluetooth is off"
                ScanState.LocationOff -> "Collection paused · Location is off"
                ScanState.Unavailable, ScanState.Failed -> "Collection paused · Open HeatPlan to retry"
                ScanState.Stopped -> "Preparing Bluetooth collection"
            }
            return NotificationCompat.Builder(context, CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_dashboard_temperature)
                .setContentTitle("HeatPlan Bluetooth collection")
                .setContentText(detail)
                .setOnlyAlertOnce(true)
                .setOngoing(true)
                .setContentIntent(open)
                .addAction(0, "Stop collection", stop)
                .build()
        }
    }
}
