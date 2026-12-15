package uk.vojt.denis.thermopro.monitor

import android.app.UiAutomation
import android.content.res.Configuration
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performCustomAccessibilityActionWithLabel
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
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
    fun privacyPolicyIsAvailableFromSettings() {
        app.onNodeWithText("Settings").performClick()
        app.onNodeWithText("About and licenses").performScrollTo().performClick()
        app.onNodeWithText("Privacy policy").performScrollTo().assertIsDisplayed()
    }

    @OptIn(ExperimentalTestApi::class)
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
        val layer = app.onNode(hasText("Temperature") and isSelectable())
        layer.assertIsDisplayed()
        app.waitUntil(20_000) {
            app.onAllNodesWithContentDescription("Floor plan history time").fetchSemanticsNodes().isNotEmpty()
        }
        app.onAllNodesWithContentDescription("Floor plan history time")[0].assertIsDisplayed()
        app.onRoot().saveScreenshot(app.activity.filesDir, "temperature-portrait.png")
        val plan = app.onNodeWithContentDescription("Floor plan")
        fun planZoom() = plan.fetchSemanticsNode().config[SemanticsProperties.StateDescription]
        assertEquals("Zoom 100%", planZoom())
        plan.performCustomAccessibilityActionWithLabel("Zoom in on plan")
        assertEquals("Zoom 150%", planZoom())
        val kitchen = app.onNodeWithContentDescription("Kitchen (9C0D)", substring = true)
        val xBeforePan = kitchen.fetchSemanticsNode().positionInRoot.x
        plan.performCustomAccessibilityActionWithLabel("Move plan right")
        assertTrue(kitchen.fetchSemanticsNode().positionInRoot.x > xBeforePan)
        plan.performCustomAccessibilityActionWithLabel("Fit plan")
        assertEquals("Zoom 100%", planZoom())
        val timeline = app.onAllNodesWithContentDescription("Floor plan history time")[0]
        timeline.performTouchInput { click(center) }
        val progress = timeline.fetchSemanticsNode().config[SemanticsProperties.ProgressBarRangeInfo]
        assertTrue(progress.current < progress.range.endInclusive)
        app.onNodeWithText("Now").performClick()
        val picker = app.onNode(hasText("Thermometers") and hasClickAction())
        if (picker.isDisplayed()) {
            picker.performClick()
            app.onNode(hasText("Kitchen") and hasAnyAncestor(isDialog())).performClick()
            app.onNode(isDialog()).assertDoesNotExist()
        }
        app.onNodeWithContentDescription("Kitchen (9C0D)", substring = true).performScrollTo().performClick()
        app.waitUntil(20_000) {
            app.onAllNodesWithContentDescription("Temperature and humidity history")
                .fetchSemanticsNodes().isNotEmpty()
        }
        app.onNodeWithContentDescription("Temperature and humidity history").performScrollTo().assertIsDisplayed()
        app.waitUntil(20_000) {
            app.onAllNodesWithText("water ", substring = true).fetchSemanticsNodes().isNotEmpty()
        }
        app.onNodeWithText("water ", substring = true).performScrollTo()
        app.onRoot().saveScreenshot(app.activity.filesDir, "history-portrait.png")
        app.onNode(hasText("Humidity") and isSelectable()).performScrollTo().performClick()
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
        app.onRoot().saveScreenshot(app.activity.filesDir, "humidity-landscape.png")
    }
}
