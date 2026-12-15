package uk.vojt.denis.thermopro.monitor

import android.Manifest
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import android.util.Log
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
    fun backgroundCollectionReadsWithTheScreenOffAndRecoversAfterDoze() {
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
            awaitReadingAfter(collector, now(), "a reading from the filtered scan before turning off the screen")
            app.onNode(isDialog()).saveScreenshot(app.activity.filesDir, "background-collection.png")

            app.activityRule.scenario.moveToState(Lifecycle.State.DESTROYED)
            shell("input keyevent KEYCODE_SLEEP")
            await("the display to turn off") { !power.isInteractive }
            awaitReadingAfter(collector, now() + 1, "a new Bluetooth reading with the display off")
            assertTrue(!power.isInteractive)
            assertSame(dashboardMonitor, runBlocking { collector.monitorLock.withLock { collector.monitor } })
            measureCpu("collecting", collector, power)

            exerciseDoze(collector, power)
            assertSame(dashboardMonitor, runBlocking { collector.monitorLock.withLock { collector.monitor } })

            val notification = notifications.activeNotifications.single { it.id == BluetoothCollectionService.NOTIFICATION_ID }
            notification.notification.actions.single { it.title == "Stop collection" }.actionIntent.send()
            await("collection and its notification to stop") {
                collector.status.value.mode == CollectionMode.Off &&
                    collector.status.value.scan == ScanState.Stopped &&
                    notifications.activeNotifications.none { it.id == BluetoothCollectionService.NOTIFICATION_ID }
            }
            val stoppedAt = readingTime(collector)
            measureCpu("stopped", collector, power)
            assertTrue(!power.isInteractive)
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

    private fun exerciseDoze(collector: BluetoothCollection, power: PowerManager) {
        try {
            shell("dumpsys battery unplug")
            shell("dumpsys deviceidle force-idle")
            await("Android to enter Doze") { power.isDeviceIdleMode }
            assertTrue(!power.isInteractive)
            measureCpu("doze", collector, power)
            assertTrue(power.isDeviceIdleMode)
        } finally {
            shell("dumpsys deviceidle unforce")
            shell("dumpsys battery reset")
        }
        await("Android to leave Doze") { !power.isDeviceIdleMode }
        try {
            awaitReadingAfter(collector, now(), "a new Bluetooth reading after leaving Doze")
        } finally {
            Log.i("HeatPlanPowerTest",
                "After Doze: mode=${collector.status.value.mode} scan=${collector.status.value.scan} " +
                    "deep=${shell("dumpsys deviceidle get deep")} light=${shell("dumpsys deviceidle get light")}")
        }
        assertTrue(!power.isInteractive)
        Log.i("HeatPlanPowerTest", "Collection received a fresh reading after Doze with the display still off")
    }

    private fun measureCpu(phase: String, collector: BluetoothCollection, power: PowerManager) {
        val readingBefore = readingTime(collector)
        val idleBefore = power.isDeviceIdleMode
        val screenBefore = power.isInteractive
        val startedAt = SystemClock.elapsedRealtime()
        val cpuBefore = Process.getElapsedCpuTime()
        SystemClock.sleep(30_000)
        val cpuMs = Process.getElapsedCpuTime() - cpuBefore
        val elapsedMs = SystemClock.elapsedRealtime() - startedAt
        val readingAfter = readingTime(collector)
        assertEquals(idleBefore, power.isDeviceIdleMode)
        assertEquals(screenBefore, power.isInteractive)
        Log.i(
            "HeatPlanPowerTest",
            "phase=$phase cpu_ms=$cpuMs elapsed_ms=$elapsedMs doze=$idleBefore display_on=$screenBefore " +
                "reading_advanced=${readingAfter != null && (readingBefore == null || readingAfter > readingBefore)}",
        )
    }

    private fun now(): Double = System.currentTimeMillis() / 1000.0

    private fun awaitReadingAfter(collector: BluetoothCollection, after: Double, what: String) {
        await(what, timeoutMs = 45_000) {
            readingTime(collector)?.let { it > after } == true
        }
    }

    private fun shell(command: String): String {
        val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
        return ParcelFileDescriptor.AutoCloseInputStream(automation.executeShellCommand(command))
            .bufferedReader().use { it.readText().trim() }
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
