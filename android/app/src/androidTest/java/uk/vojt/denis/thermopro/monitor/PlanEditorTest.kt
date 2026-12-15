package uk.vojt.denis.thermopro.monitor

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.net.Uri
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasContentDescription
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
