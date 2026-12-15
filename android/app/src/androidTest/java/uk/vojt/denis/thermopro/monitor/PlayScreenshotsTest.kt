package uk.vojt.denis.thermopro.monitor

import android.app.UiAutomation
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.ParcelFileDescriptor
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

class PlayScreenshotsTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()
    private val device get() = InstrumentationRegistry.getInstrumentation().uiAutomation

    @After
    fun restoreRotation() {
        device.setRotation(UiAutomation.ROTATION_UNFREEZE)
    }

    @Test
    fun captureTabletExampleHomeForPlay() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("heatplanPlayTablet") == "true")
        rotate(UiAutomation.ROTATION_FREEZE_90, Configuration.ORIENTATION_LANDSCAPE)
        app.onNodeWithText("Explore the example home").performClick()
        val kitchen = "Kitchen (9C0D)"
        val history = "Temperature and humidity history"
        waitFor(kitchen)
        waitFor("Floor plan history time")
        waitFor(history)
        val bedroomRow = app.onNode(hasText("Bedroom") and isSelectable())
        val kitchenRow = app.onNode(hasText("Kitchen") and isSelectable())
        val picker = app.onNode(hasText("Thermometers") and hasClickAction())
        bedroomRow.assertIsDisplayed()
        kitchenRow.assertIsDisplayed()
        picker.assertDoesNotExist()
        app.onNodeWithContentDescription("Floor plan history time").assertIsDisplayed()
        app.onNodeWithText("28°").assertIsDisplayed()
        capture("tablet-plan.png")

        app.onNode(hasText("Humidity") and isSelectable()).performClick()
        app.waitUntil(20_000) {
            app.onAllNodes(hasText("80%")).fetchSemanticsNodes().isNotEmpty()
        }
        bedroomRow.performClick().assertIsSelected()
        waitForSensorDetails("C3D4")
        waitFor(history)
        app.onNodeWithContentDescription(history).assertIsDisplayed()
        capture("tablet-humidity.png")

        kitchenRow.performClick().assertIsSelected()
        waitForSensorDetails("9C0D")
        app.onNodeWithContentDescription("Open chart").performScrollTo().performClick()
        app.onNodeWithText("Kitchen history").assertIsDisplayed()
        waitFor(history)
        capture("tablet-history.png", app.onNode(isDialog()))
        val chart = app.onNodeWithContentDescription(history)
        fun period() = chart.fetchSemanticsNode().config[SemanticsProperties.StateDescription]
        val initialPeriod = period()
        app.onNodeWithContentDescription("6 hours").performClick().assertIsSelected()
        app.waitUntil(20_000) { period() != initialPeriod }
        app.onNodeWithText("Zoom in").performClick()
        val zoomedPeriod = period()
        app.onNodeWithText("Done").performClick()

        rotate(UiAutomation.ROTATION_FREEZE_0, Configuration.ORIENTATION_PORTRAIT)
        picker.assertIsDisplayed().performClick()
        app.onNode(hasText("Kitchen") and hasClickAction() and hasAnyAncestor(isDialog())).assertIsSelected()
        app.onNodeWithText("Done").performClick()
        waitFor(history)
        assertEquals(zoomedPeriod, period())
        app.onNode(hasText("Humidity") and isSelectable()).assertIsSelected()

        // A picker opened in the narrow layout should close when the persistent list returns.
        picker.performClick()
        rotate(UiAutomation.ROTATION_FREEZE_90, Configuration.ORIENTATION_LANDSCAPE)
        app.onNode(isDialog()).assertDoesNotExist()
        kitchenRow.assertIsDisplayed().assertIsSelected()
        waitFor(history)
        assertEquals(zoomedPeriod, period())

        withSplitScreen {
            kitchenRow.assertDoesNotExist()
            picker.assertIsDisplayed().performClick()
            app.onNode(hasText("Kitchen") and hasClickAction() and hasAnyAncestor(isDialog())).assertIsSelected()
            app.onNodeWithText("Done").performClick()
            waitFor(history)
            chart.performScrollTo().assertIsDisplayed()
            assertEquals(zoomedPeriod, period())
        }
        kitchenRow.assertIsDisplayed().assertIsSelected()
        waitFor(history)
        assertEquals(zoomedPeriod, period())

        app.onNodeWithContentDescription("Edit plan").performScrollTo().performClick()
        waitFor("Plan drawing")
        capture("tablet-editor.png")
    }

    private fun rotate(rotation: Int, orientation: Int) {
        check(device.setRotation(rotation))
        app.waitUntil(20_000) {
            app.activity.resources.configuration.orientation == orientation
        }
    }

    private fun withSplitScreen(verify: () -> Unit) {
        val task = app.activity.taskId
        val fullWidth = app.activity.resources.configuration.screenWidthDp
        val split = "dumpsys activity service SystemUIService WMShell splitscreen"
        val settings = shell("am start -W -a android.settings.SETTINGS")
        check(settings.contains("Status: ok")) { settings }
        try {
            // Move HeatPlan next to Settings on the Android 16 emulator.
            shell("$split moveToSideStage $task 0")
            app.waitUntil(20_000) {
                app.activity.isInMultiWindowMode &&
                    app.activity.resources.configuration.screenWidthDp < fullWidth
            }
            verify()
        } finally {
            shell("$split exitSplitScreen $task")
        }
        app.waitUntil(20_000) {
            !app.activity.isInMultiWindowMode &&
                app.activity.resources.configuration.screenWidthDp == fullWidth
        }
    }

    private fun shell(command: String): String =
        ParcelFileDescriptor.AutoCloseInputStream(device.executeShellCommand(command))
            .bufferedReader().use { it.readText() }

    private fun waitFor(description: String) {
        app.waitUntil(20_000) {
            app.onAllNodesWithContentDescription(description, substring = true).fetchSemanticsNodes().isNotEmpty()
        }
    }

    private fun waitForSensorDetails(id: String) {
        app.waitUntil(20_000) {
            app.onAllNodesWithText("$id · ", substring = true).fetchSemanticsNodes().isNotEmpty()
        }
    }

    private fun capture(name: String, node: SemanticsNodeInteraction = app.onRoot()) {
        val image = node.captureToImage().asAndroidBitmap()
        val width = 3200
        val height = 1800
        check(image.width in (width * 9 / 10)..width && image.height in (height * 9 / 10)..height) {
            "Expected a capture matching the ${width}×${height} display, got ${image.width}×${image.height}."
        }
        val framed = if (image.width == width && image.height == height) image
        else Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { bitmap ->
            // A dialog includes window margins. Keep its pixels at native size.
            Canvas(bitmap).apply {
                drawColor(image.getPixel(0, 0) or 0xff000000.toInt())
                drawBitmap(image, (width - image.width) / 2f, (height - image.height) / 2f, null)
            }
        }
        try {
            framed.setHasAlpha(false)
            File(app.activity.filesDir, name).outputStream().use {
                check(framed.compress(Bitmap.CompressFormat.PNG, 100, it))
            }
        } finally {
            if (framed !== image) framed.recycle()
        }
    }
}
