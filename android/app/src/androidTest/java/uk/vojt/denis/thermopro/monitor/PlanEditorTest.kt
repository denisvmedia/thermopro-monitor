package uk.vojt.denis.thermopro.monitor

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.net.Uri
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.lifecycle.ViewModelProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

class PlanEditorTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    @Test
    fun exampleRoomCanBeDrawnUndoneAndSaved() {
        app.onNodeWithText("Explore the example home").performClick()
        openEditor()
        app.onRoot().saveScreenshot(app.activity.filesDir, "plan-editor.png")

        app.onNodeWithText("Draw room").performClick()
        app.onNodeWithText("Snap").performClick()
        app.onNodeWithContentDescription("Plan drawing").performTouchInput {
            val left = width * 0.44f
            val right = width * 0.57f
            val top = height * 0.37f
            val bottom = height * 0.56f
            click(Offset(left, top))
            click(Offset(right, top))
            click(Offset(right, bottom))
            click(Offset(left, bottom))
        }
        app.onNodeWithText("New room name").performScrollTo().performTextReplacement("Reading nook")
        app.onNodeWithText("Finish room").performScrollTo().performClick()
        app.waitUntil(20_000) {
            app.onAllNodesWithText("Finish room").fetchSemanticsNodes().isEmpty()
        }
        waitFor("Reading nook")
        val undo = app.onNodeWithText("Undo")
        if (!undo.isDisplayed()) undo.performScrollTo()
        undo.performClick()
        app.waitUntil(20_000) {
            app.onAllNodesWithText("Reading nook").fetchSemanticsNodes().isEmpty()
        }
        app.onNodeWithText("Redo").performClick()
        waitFor("Reading nook")
        val image = fixtureImage(Color.RED)
        try {
            val model = model()
            importImage(model, image)
            app.onNodeWithText("Apply").performClick()
            awaitEditorClosed(model)
            openEditor()
            waitFor("Reading nook")
            app.onNodeWithText("Reading nook").assertExists()
            assertEquals(Color.RED, model.editor.value?.trace?.getPixel(0, 0))
            app.onNodeWithText("Close").performClick()
            awaitEditorClosed(model)
        } finally {
            image.delete()
        }
    }

    @Test
    fun localTraceChangesCanBeSavedOrDiscardedWithoutChangingGeometry() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("heatplanDisposableDeviceData") == "true")
        val activity = app.activity
        val settings = activity.getSharedPreferences("settings", Context.MODE_PRIVATE)
        val trace = File(activity.filesDir, "trace-plan.png")
        val original = fixtureImage(Color.RED)
        val replacement = fixtureImage(Color.BLUE)
        val model = model()
        try {
            app.runOnIdle { model.useBluetooth() }
            app.waitUntil(20_000) {
                model.state.value.source == DataSource.Bluetooth && !model.state.value.dataBusy
            }
            openLocalEditor(model)
            app.onNodeWithText("Save").assertIsNotEnabled()
            importImage(model, original)
            assertFalse(trace.exists())
            app.onNodeWithText("Save").performClick()
            awaitEditorClosed(model)
            assertEquals(Color.RED, storedTraceColor(trace))

            openLocalEditor(model)
            importImage(model, replacement)
            assertEquals(Color.RED, storedTraceColor(trace))
            discardChanges(model)
            openLocalEditor(model)
            assertEquals(Color.RED, model.editor.value?.trace?.getPixel(0, 0))

            app.onNodeWithText("Remove image").performScrollTo().performClick()
            awaitTraceRemoval(model)
            discardChanges(model)
            assertEquals(Color.RED, storedTraceColor(trace))

            openLocalEditor(model)
            app.onNodeWithText("Remove image").performScrollTo().performClick()
            awaitTraceRemoval(model)
            app.onNodeWithText("Save").performClick()
            awaitEditorClosed(model)
            assertFalse(trace.exists())
            openLocalEditor(model)
            assertNull(model.editor.value?.trace)
            app.onNodeWithText("Close").performClick()
            awaitEditorClosed(model)
        } finally {
            trace.delete()
            original.delete()
            replacement.delete()
            settings.edit().remove("source").remove("server").commit()
        }
    }

    @Test
    fun localPlanRoundTripsWithWallsAndAnIgnoredThermometer() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("heatplanDisposableDeviceData") == "true")
        val context = app.activity.application as HeatPlanApplication
        val model = model()
        val original = File.createTempFile("plan-import-", ".json", context.cacheDir)
        val exported = File.createTempFile("plan-export-", ".json", context.cacheDir)
        val invalid = File.createTempFile("plan-invalid-", ".json", context.cacheDir)
        try {
            original.writeText(
                """
                {
                  "title": "Imported fixture",
                  "plan": {
                    "view_box": [0,0,1000,700],
                    "outline": [[20,20],[980,20],[980,680],[20,680]],
                    "rooms": [{"id":"office","name":"Office","points":[[60,60],[940,60],[940,640],[60,640]]}]
                  },
                  "sensors": {"E4C1":{"name":"Fixture thermometer"}}
                }
                """.trimIndent(),
            )
            invalid.writeText("""{"title":"Rejected","sensors":{"E4C1":{"room":"missing"}}}""")
            importPlan(model, original)
            seedThermometer(context.bluetooth)
            openEditor()
            app.onNodeWithText("Draw walls").performClick()
            app.onNodeWithContentDescription("Plan drawing").performTouchInput {
                click(Offset(width * 0.38f, height * 0.35f))
                click(Offset(width * 0.60f, height * 0.36f))
                click(Offset(width * 0.64f, height * 0.52f))
                click(Offset(width * 0.55f, height * 0.62f))
                click(Offset(width * 0.36f, height * 0.56f))
            }
            app.onNodeWithText("Finish walls").performScrollTo().performClick()
            awaitDocument(model) { it.getJSONObject("plan").getJSONArray("outline").length() == 5 }

            selectThermometer("Fixture thermometer")
            app.onNodeWithText("Thermometer name").performScrollTo().performTextReplacement("Desk")
            app.onNodeWithText("Rename thermometer").performScrollTo().performClick()
            awaitDocument(model) { it.getJSONObject("sensors").getJSONObject("E4C1").optString("name") == "Desk" }
            app.onNodeWithText("Place on plan").performScrollTo().performClick()
            val fit = app.onNodeWithText("Fit")
            if (!fit.isDisplayed()) fit.performScrollTo()
            app.onNodeWithContentDescription("Plan drawing").performTouchInput { click(center) }
            awaitDocument(model) { it.getJSONObject("sensors").getJSONObject("E4C1").optString("room") == "office" }
            app.onNodeWithText("Ignore thermometer").performScrollTo().performClick()
            awaitDocument(model) { it.optJSONArray("ignored")?.optString(0) == "E4C1" }
            app.onNodeWithText("Save").performClick()
            awaitEditorClosed(model)

            app.onNodeWithText("Settings").performClick()
            app.onNodeWithText("Export plan").performScrollTo().assertIsDisplayed()
            app.runOnIdle { model.exportPlan(Uri.fromFile(exported)) }
            waitFor("Plan exported.")
            app.onNodeWithText("Done").performClick()
            val saved = JSONObject(exported.readText())
            assertEditedPlan(saved)

            importPlan(model, original)
            importPlan(model, exported)
            app.onNodeWithText("Settings").performClick()
            app.runOnIdle { model.importPlan(Uri.fromFile(invalid)) }
            app.waitUntil(20_000) { !model.state.value.dataBusy && model.state.value.connectionError != null }
            assertTrue(model.state.value.connectionError.orEmpty().contains("missing"))
            assertNull(model.state.value.fileMessage)
            app.onNodeWithText("Done").performClick()
            openEditor()
            assertEditedPlan(checkNotNull(model.editor.value?.snapshot).getJSONObject("document"))

            selectThermometer("Desk · ignored")
            assertTrue(thermometerHasHistory(context.bluetooth))
            app.onNodeWithText("Delete saved readings").performScrollTo().performClick()
            app.onNodeWithText("Cancel").performClick()
            assertTrue(thermometerHasHistory(context.bluetooth))
            app.onNodeWithText("Delete saved readings").performScrollTo().performClick()
            app.onNodeWithText("Delete readings").performClick()
            app.waitUntil(20_000) { model.editor.value?.busy == false }
            assertFalse(thermometerHasHistory(context.bluetooth))
            assertEditedPlan(checkNotNull(model.editor.value?.snapshot).getJSONObject("document"))
        } finally {
            original.delete()
            exported.delete()
            invalid.delete()
            app.waitUntil(20_000) { !model.state.value.dataBusy && model.editor.value?.busy != true }
            app.runOnIdle {
                model.closePlanEditor()
                model.resetDevice(deleteHistory = true)
            }
            app.waitUntil(20_000) { model.state.value.source == null && !model.state.value.dataBusy }
        }
    }

    private fun importPlan(model: HeatPlanModel, file: File) {
        app.onNodeWithText("Settings").performClick()
        app.onNodeWithText("Import plan").performScrollTo().assertIsDisplayed()
        app.runOnIdle { model.importPlan(Uri.fromFile(file)) }
        waitFor("Plan imported.")
        app.onNodeWithText("Plan imported.").performScrollTo().assertIsDisplayed()
        app.onNodeWithText("Done").performClick()
    }

    private fun selectThermometer(name: String) {
        app.onNode(hasText(name) and isSelectable()).performScrollTo().performClick()
    }

    private fun awaitDocument(model: HeatPlanModel, condition: (JSONObject) -> Boolean) {
        app.waitUntil(20_000) {
            val editor = model.editor.value
            editor != null && !editor.busy && editor.snapshot?.optJSONObject("document")?.let(condition) == true
        }
    }

    private fun assertEditedPlan(document: JSONObject) {
        assertEquals("Imported fixture", document.getString("title"))
        assertEquals(5, document.getJSONObject("plan").getJSONArray("outline").length())
        val sensor = document.getJSONObject("sensors").getJSONObject("E4C1")
        assertEquals("Desk", sensor.getString("name"))
        assertEquals("office", sensor.getString("room"))
        assertEquals(500.0, sensor.getDouble("x"), 20.0)
        assertEquals(350.0, sensor.getDouble("y"), 20.0)
        assertEquals("E4C1", document.getJSONArray("ignored").getString(0))
    }

    private fun seedThermometer(collector: BluetoothCollection) = runBlocking(Dispatchers.IO) {
        collector.monitorLock.withLock {
            collector.openMonitor(reload = true).use { monitor ->
                monitor.setAppScanning(true)
                assertTrue(monitor.receiveAdvertisement(
                    "TP358S (E4C1)", "12:34:56:78:E4:C1", 0x1cc2u.toUShort(),
                    byteArrayOf(0, 0x4c, 0x22, 0x1b, 1), -77, System.currentTimeMillis(),
                ))
                monitor.pause()
            }
        }
    }

    private fun thermometerHasHistory(collector: BluetoothCollection): Boolean = runBlocking(Dispatchers.IO) {
        collector.monitorLock.withLock {
            checkNotNull(collector.monitor).chart("E4C1", 0L, System.currentTimeMillis() / 1000 + 60L, 300L) != "null"
        }
    }

    private fun model(): HeatPlanModel {
        val activity = app.activity
        return app.runOnIdle { ViewModelProvider(activity)[HeatPlanModel::class.java] }
    }

    private fun fixtureImage(color: Int): File {
        val image = File.createTempFile("plan-trace-", ".png", app.activity.cacheDir)
        val bitmap = Bitmap.createBitmap(8, 8, Bitmap.Config.ARGB_8888)
        bitmap.eraseColor(color)
        image.outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        return image
    }

    private fun importImage(model: HeatPlanModel, image: File) {
        app.runOnIdle { model.importTrace(Uri.fromFile(image)) }
        app.waitUntil(20_000) { model.editor.value?.let { !it.busy && it.trace != null && it.traceChanged } == true }
    }

    private fun openLocalEditor(model: HeatPlanModel) {
        app.runOnIdle { model.openPlanEditor() }
        app.waitUntil(20_000) { model.editor.value?.let { !it.busy && it.snapshot != null } == true }
    }

    private fun awaitTraceRemoval(model: HeatPlanModel) {
        app.waitUntil(20_000) { model.editor.value?.let { !it.busy && it.trace == null && it.traceChanged } == true }
    }

    private fun awaitEditorClosed(model: HeatPlanModel) {
        app.waitUntil(20_000) { model.editor.value == null }
    }

    private fun discardChanges(model: HeatPlanModel) {
        app.onNodeWithText("Close").performClick()
        app.onNodeWithText("Discard").performClick()
        awaitEditorClosed(model)
    }

    private fun storedTraceColor(file: File) = BitmapFactory.decodeFile(file.path)?.getPixel(0, 0)

    private fun openEditor() {
        val editPlan = hasContentDescription("Edit plan") and isEnabled()
        try {
            app.waitUntil(20_000) { app.onAllNodes(editPlan).fetchSemanticsNodes().isNotEmpty() }
            app.onNode(editPlan).performScrollTo().performClick()
            app.waitUntil(20_000) {
                app.onAllNodesWithContentDescription("Plan drawing").fetchSemanticsNodes().isNotEmpty()
            }
        } catch (error: Throwable) {
            app.onRoot().saveScreenshot(app.activity.filesDir, "plan-editor-failure.png")
            throw error
        }
    }

    private fun waitFor(text: String) {
        app.waitUntil(20_000) {
            app.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()
        }
    }
}
