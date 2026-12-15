package uk.vojt.denis.thermopro.monitor

import android.accessibilityservice.AccessibilityServiceInfo
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.ParcelFileDescriptor
import android.view.accessibility.AccessibilityNodeInfo
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.core.content.ContextCompat
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

class BluetoothPermissionTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val automation get() = instrumentation.uiAutomation
    private val beaconAvailable get() = InstrumentationRegistry.getArguments().getString("heatplanBleBeacon") == "true"
    private val nearbyDevices = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    private val permissionButton = if (nearbyDevices) "Allow Bluetooth" else "Allow Location"

    @Test
    fun denyAndAllowDiscoveryFromTheSystemDialog() {
        val context = testContext()
        val collector = context.bluetooth
        assertTrue(BluetoothScan.permissions.none { granted(context, it) })
        app.onNodeWithText("Use this device’s Bluetooth").performClick()
        awaitScanState(collector, ScanState.PermissionRequired)

        app.onNodeWithText(permissionButton).performClick()
        clickPermissionDialog("permission_deny_button")
        assertFalse(BluetoothScan.permissions.any { granted(context, it) })
        app.onNodeWithText(permissionButton).assertIsDisplayed()

        app.onNodeWithText(permissionButton).performClick()
        clickPermissionDialog("permission_allow_foreground_only_button", "permission_allow_button")
        awaitDiscoveryPermission(context)

        if (beaconAvailable) {
            app.waitUntil("the virtual sensor after granting access", 25_000) { readingTime(collector) != null }
            try {
                shell("cmd bluetooth_manager disable")
                awaitScanState(collector, ScanState.BluetoothOff)
                app.onNodeWithText("Turn on Bluetooth").assertIsDisplayed()

                val disabledAt = System.currentTimeMillis() / 1000.0
                shell("cmd bluetooth_manager enable")
                awaitScanState(collector, ScanState.Scanning)
                app.waitUntil("a newer reading after restarting Bluetooth", 25_000) {
                    (readingTime(collector) ?: 0.0) > disabledAt
                }
                runBlocking(Dispatchers.IO) {
                    collector.monitorLock.withLock { checkNotNull(collector.monitor).pause() }
                }
            } finally {
                shell("cmd bluetooth_manager enable")
            }
        }
    }

    @Test
    fun reopensTheSavedSourceAfterAndroidRevokesPermission() {
        val context = testContext()
        val collector = context.bluetooth
        assertTrue(BluetoothScan.permissions.none { granted(context, it) })
        val preferences = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
        assertTrue(preferences.getString("source", null) == DataSource.Bluetooth.name)
        awaitScanState(collector, ScanState.PermissionRequired)
        app.onNodeWithText(permissionButton).assertIsDisplayed()
        app.onNodeWithText("App permissions").assertIsDisplayed()
        val persisted = if (beaconAvailable) readingTime(collector) else null
        if (beaconAvailable) assertTrue(persisted != null)

        app.onNodeWithText("App permissions").performClick()
        awaitWindow("com.android.settings")
        // Regrant through the OS while app settings are open, then let onResume refresh discovery.
        BluetoothScan.permissions.forEach { automation.grantRuntimePermission(context.packageName, it) }
        shell("input keyevent KEYCODE_BACK")
        awaitWindow(context.packageName)
        awaitDiscoveryPermission(context)
        if (persisted != null) {
            app.waitUntil("a live reading newer than the stored reading", 25_000) {
                (readingTime(collector) ?: 0.0) > persisted
            }
        }
    }

    private fun testContext(): HeatPlanApplication {
        assumeTrue(InstrumentationRegistry.getArguments().getString("heatplanBluetoothPermissions") == "true")
        return instrumentation.targetContext.applicationContext as HeatPlanApplication
    }

    private fun awaitDiscoveryPermission(context: HeatPlanApplication) {
        app.waitUntil("Bluetooth discovery permission granted", 20_000) {
            BluetoothScan.permissions.all { granted(context, it) } &&
                context.bluetooth.status.value.scan != ScanState.PermissionRequired
        }
    }

    private fun granted(context: Context, permission: String) =
        ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED

    private fun awaitScanState(collector: BluetoothCollection, state: ScanState) {
        app.waitUntil("Bluetooth discovery state $state", 20_000) { collector.status.value.scan == state }
    }

    private fun clickPermissionDialog(vararg ids: String) {
        val info = checkNotNull(automation.serviceInfo)
        val originalFlags = info.flags
        info.flags = originalFlags or AccessibilityServiceInfo.FLAG_REPORT_VIEW_IDS
        automation.serviceInfo = info
        try {
            app.waitUntil("the Android permission dialog action", 15_000) {
                val root = automation.rootInActiveWindow ?: return@waitUntil false
                val idPackages = setOf("com.android.permissioncontroller", root.packageName.toString())
                ids.any { id ->
                    idPackages.any { pkg ->
                        root.findAccessibilityNodeInfosByViewId("$pkg:id/$id").any { button ->
                            button.performAction(AccessibilityNodeInfo.ACTION_CLICK)
                        }
                    }
                }
            }
            awaitWindow(instrumentation.targetContext.packageName)
        } finally {
            info.flags = originalFlags
            automation.serviceInfo = info
        }
    }

    private fun awaitWindow(packageName: String) {
        app.waitUntil("the $packageName window", 15_000) {
            automation.rootInActiveWindow?.packageName?.toString() == packageName
        }
    }

    private fun shell(command: String) {
        ParcelFileDescriptor.AutoCloseInputStream(automation.executeShellCommand(command)).use { it.readBytes() }
    }

    private fun readingTime(collector: BluetoothCollection): Double? = runBlocking(Dispatchers.IO) {
        collector.monitorLock.withLock {
            val monitor = collector.monitor ?: return@withLock null
            val sensors = JSONObject(monitor.answer("/api/sensors")).optJSONArray("sensors") ?: return@withLock null
            sensors.objects().firstOrNull { it.optString("sensor") == "B634" }
                ?.optJSONObject("reading")?.optDouble("seen")
        }
    }
}
