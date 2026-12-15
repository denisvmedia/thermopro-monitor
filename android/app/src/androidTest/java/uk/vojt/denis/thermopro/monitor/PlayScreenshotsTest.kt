package uk.vojt.denis.thermopro.monitor

import android.app.UiAutomation
import android.content.res.Configuration
import android.graphics.Bitmap
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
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
    fun captureExampleHomeForPlay() {
        val layout = InstrumentationRegistry.getArguments().getString("heatplanPlayLayout")
        assumeTrue(layout == "phone" || layout == "tablet")
        val phone = layout == "phone"
        val rotation = if (phone) UiAutomation.ROTATION_FREEZE_0 else UiAutomation.ROTATION_FREEZE_90
        val orientation = if (phone) Configuration.ORIENTATION_PORTRAIT else Configuration.ORIENTATION_LANDSCAPE
        check(device.setRotation(rotation))
        app.waitUntil(20_000) { app.activity.resources.configuration.orientation == orientation }
        app.onNodeWithText("Explore the example home").performClick()
        val kitchen = "Kitchen (9C0D)"
        waitFor(kitchen)
        waitFor("Floor plan history time")
        capture("$layout-plan.png", phone)

        if (!phone) {
            app.onNode(hasText("Humidity") and hasClickAction()).performClick()
            app.waitUntil(20_000) {
                app.onAllNodesWithContentDescription("Floor plan history time").fetchSemanticsNodes().isNotEmpty() &&
                    app.onAllNodes(hasText("80%")).fetchSemanticsNodes().isNotEmpty()
            }
            capture("tablet-humidity.png", phone)
        }

        app.onNodeWithContentDescription(kitchen, substring = true).performScrollTo().performClick()
        val history = "Temperature and humidity history"
        waitFor(history)
        if (phone) {
            app.onNodeWithContentDescription(history).performScrollTo()
            capture("phone-history.png", phone)
        } else {
            app.onNodeWithText("Open chart").performScrollTo().performClick()
            waitFor(history)
            capture("tablet-history.png", phone)
            app.onNodeWithText("Done").performClick()
            app.onNodeWithContentDescription("Edit plan").performScrollTo().performClick()
            waitFor("Plan drawing")
            capture("tablet-editor.png", phone)
        }
    }

    private fun waitFor(description: String) {
        app.waitUntil(20_000) {
            app.onAllNodesWithContentDescription(description, substring = true).fetchSemanticsNodes().isNotEmpty()
        }
    }

    private fun capture(name: String, phone: Boolean) {
        app.waitForIdle()
        val image = checkNotNull(device.takeScreenshot())
        val width = if (phone) 1080 else 3200
        val height = if (phone) 1920 else 1800
        check(image.width == width && image.height == height) {
            "Expected ${width}×${height}, got ${image.width}×${image.height}."
        }
        try {
            image.setHasAlpha(false)
            File(app.activity.filesDir, name).outputStream().use {
                check(image.compress(Bitmap.CompressFormat.PNG, 100, it))
            }
        } finally {
            image.recycle()
        }
    }
}
