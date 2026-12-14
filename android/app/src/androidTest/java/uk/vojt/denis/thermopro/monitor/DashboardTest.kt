package uk.vojt.denis.thermopro.monitor

import android.app.UiAutomation
import android.content.res.Configuration
import android.graphics.Bitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class DashboardTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    private val device get() = InstrumentationRegistry.getInstrumentation().uiAutomation

    @After
    fun restoreRotation() {
        device.setRotation(UiAutomation.ROTATION_UNFREEZE)
    }

    @Test
    fun examplePlanSwitchesLayerAndRetainsItAfterRotation() {
        check(device.setRotation(UiAutomation.ROTATION_FREEZE_0))
        app.waitUntil(20_000) {
            app.activity.resources.configuration.orientation == Configuration.ORIENTATION_PORTRAIT
        }
        app.onNodeWithText("Explore the example home").performClick()
        app.waitUntil(20_000) {
            app.onAllNodesWithText("Temperature").fetchSemanticsNodes().isNotEmpty()
        }
        app.onAllNodesWithText("Temperature")[0].assertIsDisplayed()
        app.waitUntil(20_000) {
            app.onAllNodesWithContentDescription("Floor plan history time").fetchSemanticsNodes().isNotEmpty()
        }
        app.onAllNodesWithContentDescription("Floor plan history time")[0].assertIsDisplayed()
        capture("temperature-portrait.png")
        val timeline = app.onAllNodesWithContentDescription("Floor plan history time")[0]
        timeline.performTouchInput { click(center) }
        val progress = timeline.fetchSemanticsNode().config[SemanticsProperties.ProgressBarRangeInfo]
        assertTrue(progress.current < progress.range.endInclusive)
        app.onNodeWithText("Now").performClick()
        val compact = app.onAllNodesWithText("Plan").fetchSemanticsNodes().isNotEmpty()
        app.onAllNodesWithText("Kitchen")[0].performClick()
        app.waitUntil(20_000) {
            app.onAllNodesWithContentDescription("Temperature and humidity history")
                .fetchSemanticsNodes().isNotEmpty()
        }
        capture("history-portrait.png")
        if (compact) app.onNodeWithText("Plan").performClick()
        app.onAllNodesWithText("Humidity")[0].performClick()
        app.waitUntil(20_000) {
            app.onAllNodes(hasText("80%")).fetchSemanticsNodes().isNotEmpty()
        }
        check(device.setRotation(UiAutomation.ROTATION_FREEZE_90))
        app.waitUntil(20_000) {
            app.activity.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
        }
        app.waitUntil(20_000) {
            app.onAllNodes(hasText("80%")).fetchSemanticsNodes().isNotEmpty()
        }
        app.onAllNodesWithText("80%")[0].assertExists()
        capture("humidity-landscape.png")
    }

    private fun capture(name: String) {
        val image = app.onRoot().captureToImage().asAndroidBitmap()
        File(app.activity.filesDir, name).outputStream().use {
            check(image.compress(Bitmap.CompressFormat.PNG, 100, it))
        }
    }
}
