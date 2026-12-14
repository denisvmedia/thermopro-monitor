package uk.vojt.denis.thermopro.monitor

import android.bluetooth.BluetoothAdapter
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.location.LocationManager
import android.net.Uri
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
    private val radioChanges = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            model.updateScan()
        }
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
        val filter = IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED).apply {
            addAction(LocationManager.MODE_CHANGED_ACTION)
        }
        ContextCompat.registerReceiver(this, radioChanges, filter, ContextCompat.RECEIVER_EXPORTED)
        model.foreground()
    }

    override fun onResume() {
        super.onResume()
        model.updateScan()
    }

    override fun onStop() {
        unregisterReceiver(radioChanges)
        if (!isChangingConfigurations) model.background()
        super.onStop()
    }

    private fun openSettings(action: String) {
        startActivity(Intent(action))
    }
}
