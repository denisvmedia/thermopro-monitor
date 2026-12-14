package uk.vojt.denis.thermopro.monitor

import android.content.pm.ActivityInfo
import android.content.res.Configuration
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Rule
import org.junit.Test

class DashboardTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    @Test
    fun examplePlanSwitchesLayerAndRetainsItAfterRotation() {
        app.onNodeWithText("Explore the example home").performClick()
        app.waitUntil(20_000) {
            app.onAllNodesWithText("Temperature").fetchSemanticsNodes().isNotEmpty()
        }
        app.onAllNodesWithText("Temperature")[0].assertIsDisplayed()
        app.onAllNodesWithText("Humidity")[0].performClick()
        app.waitUntil(20_000) {
            app.onAllNodes(hasText("80%")).fetchSemanticsNodes().isNotEmpty()
        }
        app.runOnUiThread { app.activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE }
        app.waitUntil(20_000) {
            app.activity.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
        }
        app.waitUntil(20_000) {
            app.onAllNodes(hasText("80%")).fetchSemanticsNodes().isNotEmpty()
        }
        app.onAllNodesWithText("80%")[0].assertIsDisplayed()
    }
}
