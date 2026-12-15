package uk.vojt.denis.thermopro.monitor

import android.Manifest
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.PowerManager
import android.os.SystemClock
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.lifecycle.Lifecycle
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

class BackgroundCollectionTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    @Test
    fun aVirtualThermometerIsReadAfterClosingTheDashboardAndTurningOffTheScreen() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        assumeTrue(Build.VERSION.SDK_INT >= 33)
        assumeTrue(InstrumentationRegistry.getArguments().getString("heatplanBleBeacon") == "true")
        val context = instrumentation.targetContext.applicationContext as HeatPlanApplication
        val collector = context.bluetooth
        val power = context.getSystemService(PowerManager::class.java)!!
        val notifications = context.getSystemService(NotificationManager::class.java)!!
        val preferences = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

        for (permission in BluetoothScan.permissions + Manifest.permission.POST_NOTIFICATIONS) {
            instrumentation.uiAutomation.grantRuntimePermission(context.packageName, permission)
        }

        try {
            app.onNodeWithText("Use this device’s Bluetooth").performClick()
            await("the virtual thermometer on the dashboard") { readingTime(collector) != null }
            val dashboardMonitor = runBlocking { collector.monitorLock.withLock { collector.monitor } }

            app.onNodeWithText("Settings").performClick()
            app.onNode(hasText("Collect in background") and isEnabled()).performScrollTo().performClick()
            await("the notification and the filtered scan") {
                collector.status.value.mode == CollectionMode.Running &&
                    collector.status.value.scan == ScanState.Scanning &&
                    notifications.activeNotifications.any { it.id == BluetoothCollectionService.NOTIFICATION_ID }
            }
            app.onNode(isDialog()).saveScreenshot(app.activity.filesDir, "background-collection.png")

            app.activityRule.scenario.moveToState(Lifecycle.State.DESTROYED)
            shell("input keyevent KEYCODE_SLEEP")
            await("the display to turn off") { !power.isInteractive }
            val screenOffAt = System.currentTimeMillis() / 1000.0
            await("a new Bluetooth reading with the display off", timeoutMs = 45_000) {
                val last = readingTime(collector)
                last != null && last > screenOffAt + 1
            }
            assertTrue(!power.isInteractive)
            assertSame(dashboardMonitor, runBlocking { collector.monitorLock.withLock { collector.monitor } })

            val notification = notifications.activeNotifications.single { it.id == BluetoothCollectionService.NOTIFICATION_ID }
            notification.notification.actions.single { it.title == "Stop collection" }.actionIntent.send()
            await("collection and its notification to stop") {
                collector.status.value.mode == CollectionMode.Off &&
                    collector.status.value.scan == ScanState.Stopped &&
                    notifications.activeNotifications.none { it.id == BluetoothCollectionService.NOTIFICATION_ID }
            }
            val stoppedAt = readingTime(collector)
            SystemClock.sleep(2_000)
            assertEquals(stoppedAt, readingTime(collector))
        } finally {
            shell("input keyevent KEYCODE_WAKEUP")
            shell("wm dismiss-keyguard")
            instrumentation.runOnMainSync {
                collector.stopBackground()
                collector.selectLocal(false)
            }
            runBlocking(Dispatchers.IO) {
                collector.monitorLock.withLock {
                    collector.monitor?.forgetSensor("B634")
                    collector.replaceMonitor(null)
                }
            }
            preferences.edit().remove("source").remove("server").commit()
        }
    }

    private fun shell(command: String) {
        val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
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

    private fun await(what: String, timeoutMs: Long = 25_000, done: () -> Boolean) {
        val end = SystemClock.elapsedRealtime() + timeoutMs
        while (SystemClock.elapsedRealtime() < end) {
            if (done()) return
            SystemClock.sleep(125)
        }
        check(done()) { "Timed out waiting for $what." }
    }
}
