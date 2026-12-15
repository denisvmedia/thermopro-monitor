package uk.vojt.denis.thermopro.monitor

import android.Manifest
import android.bluetooth.BluetoothAdapter
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat

class MainActivity : ComponentActivity() {
    private val model by viewModels<HeatPlanModel>()
    private val permission = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        model.updateScan()
    }
    private val enableBluetooth = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        model.updateScan()
    }
    private val notificationPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) model.startBackgroundCollection() else model.backgroundNotificationsDenied()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            HeatPlanApp(
                model = model,
                askPermission = { permission.launch(BluetoothScan.permissions) },
                enableBluetooth = {
                    runCatching { enableBluetooth.launch(Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE)) }
                        .onFailure { openSettings(Settings.ACTION_BLUETOOTH_SETTINGS) }
                },
                enableLocation = { openSettings(Settings.ACTION_LOCATION_SOURCE_SETTINGS) },
                backgroundCollection = ::backgroundCollection,
                notificationSettings = {
                    startActivity(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                        .putExtra(Settings.EXTRA_APP_PACKAGE, packageName))
                },
                appSettings = {
                    startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
                },
                updateSystemBars = { dark ->
                    WindowCompat.getInsetsController(window, window.decorView).apply {
                        isAppearanceLightStatusBars = !dark
                        isAppearanceLightNavigationBars = !dark
                    }
                },
            )
        }
    }

    override fun onStart() {
        super.onStart()
        model.foreground()
    }

    override fun onResume() {
        super.onResume()
        model.updateScan()
    }

    override fun onStop() {
        if (!isChangingConfigurations) model.background()
        super.onStop()
    }

    private fun backgroundCollection(enabled: Boolean) {
        if (!enabled) model.stopBackgroundCollection()
        else if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(
                this, Manifest.permission.POST_NOTIFICATIONS,
            ) != PackageManager.PERMISSION_GRANTED) {
            notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            model.startBackgroundCollection()
        }
    }

    private fun openSettings(action: String) {
        startActivity(Intent(action))
    }
}
