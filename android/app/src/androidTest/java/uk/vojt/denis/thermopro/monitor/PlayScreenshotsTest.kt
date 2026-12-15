package uk.vojt.denis.thermopro.monitor

import android.app.UiAutomation
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.After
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
        check(device.setRotation(UiAutomation.ROTATION_FREEZE_90))
        app.waitUntil(20_000) {
            app.activity.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
        }
        app.onNodeWithText("Explore the example home").performClick()
        val kitchen = "Kitchen (9C0D)"
        val history = "Temperature and humidity history"
        waitFor(kitchen)
        waitFor("Floor plan history time")
        waitFor(history)
        app.onNodeWithContentDescription("Floor plan history time").assertIsDisplayed()
        app.onNodeWithText("28°").assertIsDisplayed()
        capture("tablet-plan.png")

        app.onNode(hasText("Humidity") and hasClickAction()).performClick()
        app.waitUntil(20_000) {
            app.onAllNodes(hasText("80%")).fetchSemanticsNodes().isNotEmpty()
        }
        capture("tablet-humidity.png")

        app.onNodeWithContentDescription(kitchen, substring = true).performScrollTo().performClick()
        waitFor(history)
        app.onNodeWithContentDescription("Open chart").performScrollTo().performClick()
        waitFor(history)
        capture("tablet-history.png", app.onNode(isDialog()))
        app.onNodeWithText("Done").performClick()
        app.onNodeWithContentDescription("Edit plan").performScrollTo().performClick()
        waitFor("Plan drawing")
        capture("tablet-editor.png")
    }

    private fun waitFor(description: String) {
        app.waitUntil(20_000) {
            app.onAllNodesWithContentDescription(description, substring = true).fetchSemanticsNodes().isNotEmpty()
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
