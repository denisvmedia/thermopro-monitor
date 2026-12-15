package uk.vojt.denis.thermopro.monitor

import android.content.Context
import android.net.Uri
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.withLock
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

class DeviceDataTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    @Test
    fun exportsLocalReadingsAndResetsWithOrWithoutHistory() {
        val context = disposableContext()
        val collector = context.bluetooth
        val preferences = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
        val plan = collector.config.baseFile
        val trace = File(context.filesDir, "trace-plan.png")
        val database = File(context.filesDir, "history.db")
        val sessions = ServerSessions(context)
        val server = "https://example.test"
        val export = File.createTempFile("device-data-test-", ".csv", context.cacheDir)
        try {
            runBlocking(Dispatchers.IO) {
                collector.monitorLock.withLock {
                    plan.writeText("""{"title":"Local test plan","sensors":{"A1B2":{"name":"Fixture sensor"}}}""")
                    trace.writeText("test trace reference")
                    sessions.save(server, "fixture=sample")
                    collector.openMonitor(reload = true).use { monitor ->
                        monitor.setAppScanning(true)
                        assertTrue(monitor.receiveAdvertisement(
                            "TP358S (A1B2)", "12:34:56:78:A1:B2", 0x1cc2u.toUShort(),
                            byteArrayOf(0, 0x4c, 0x22, 0x1b, 1), -77, System.currentTimeMillis(),
                        ))
                        monitor.pause()
                    }
                }
            }
            val activity = app.activity
            val model = app.runOnIdle { ViewModelProvider(activity)[HeatPlanModel::class.java] }
            app.runOnIdle {
                model.useBluetooth()
                model.fahrenheit(true)
            }
            await("the Bluetooth source") { model.state.value.source == DataSource.Bluetooth && !model.state.value.connecting }
            app.runOnIdle { model.exportHistory(Uri.fromFile(export)) }
            await("the export to finish") { model.state.value.fileMessage?.startsWith("Exported ") == true }
            assertTrue(export.readText().contains("Temperature (F)"))
            assertTrue(export.readText().contains(",A1B2,Fixture sensor,37.0,76,100,-77"))

            openReset()
            app.onNodeWithText("Cancel").performClick()
            assertTrue(plan.exists())
            assertTrue(trace.exists())
            assertTrue(sessions.read(server) == "fixture=sample")
            app.onNodeWithText("Reset HeatPlan…").performScrollTo().performClick()
            app.onNodeWithText("Reset").performClick()
            await("welcome after keeping local history") {
                model.state.value.source == null && model.state.value.deviceOperation == null && !model.state.value.resetPending
            }
            app.onNodeWithText("Use this device’s Bluetooth").assertIsDisplayed()
            assertFalse(plan.exists())
            assertFalse(trace.exists())
            assertNull(sessions.read(server))
            assertTrue(preferences.all.isEmpty())
            assertFalse(model.view.value.fahrenheit)
            assertTrue(database.exists())
            app.runOnIdle { model.exportHistory(Uri.fromFile(export)) }
            await("the preserved history to export") { model.state.value.fileMessage?.startsWith("Exported ") == true }
            assertTrue(export.readText().contains(",A1B2,Fixture sensor,2.8,76,100,-77"))

            openReset()
            app.onNodeWithText("Also delete local history").performClick()
            app.onNodeWithText("Reset and delete history").performClick()
            await("the SQLite database to be deleted") {
                !database.exists() && model.state.value.deviceOperation == null && !model.state.value.resetPending
            }
            assertFalse(File(context.filesDir, "history.db-wal").exists())
            assertFalse(File(context.filesDir, "history.db-shm").exists())
            assertNull(runBlocking { collector.monitorLock.withLock { collector.monitor } })
            assertTrue(preferences.all.isEmpty())
        } finally {
            export.delete()
        }
    }

    @Test
    fun finishesAnInterruptedResetBeforeOpeningThePreviousSource() {
        val context = disposableContext()
        val preferences = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
        val plan = context.bluetooth.config.baseFile
        plan.writeText("""{"title":"Plan left by interrupted reset"}""")
        val saved = SavedStateHandle(mapOf("layer" to "h", "selection" to "B634"))
        assertTrue(preferences.edit().putString("source", DataSource.Bluetooth.name)
            .putBoolean(PENDING_RESET, false).commit())
        val reopened = app.runOnIdle { HeatPlanModel(context, saved) }
        await("the stored reset to finish") {
            reopened.state.value.deviceOperation == null && !reopened.state.value.resetPending
        }
        assertNull(reopened.state.value.source)
        assertFalse(plan.exists())
        assertTrue(preferences.all.isEmpty())
        assertFalse(saved.contains("layer"))
        assertFalse(saved.contains("selection"))
    }

    private fun disposableContext(): HeatPlanApplication {
        assumeTrue(InstrumentationRegistry.getArguments().getString("heatplanDisposableDeviceData") == "true")
        return InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as HeatPlanApplication
    }

    private fun openReset() {
        app.onNodeWithText("Settings").performClick()
        app.onNodeWithText("Reset HeatPlan…").performScrollTo().performClick()
        app.waitUntil(20_000) { app.onAllNodesWithText("Reset HeatPlan?").fetchSemanticsNodes().isNotEmpty() }
    }

    private fun await(description: String, condition: () -> Boolean) {
        app.waitUntil(description, 20_000, condition)
    }
}
