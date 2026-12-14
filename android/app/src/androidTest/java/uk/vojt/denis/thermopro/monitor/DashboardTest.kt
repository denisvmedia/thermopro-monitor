package uk.vojt.denis.thermopro.monitor

import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.graphics.Bitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import java.io.File
import org.junit.Rule
import org.junit.Test

class DashboardTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    @Test
    fun examplePlanSwitchesLayerAndRetainsItAfterRotation() {
        app.runOnUiThread { app.activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT }
        app.waitUntil(20_000) {
            app.activity.resources.configuration.orientation == Configuration.ORIENTATION_PORTRAIT
        }
        app.onNodeWithText("Explore the example home").performClick()
        app.waitUntil(20_000) {
            app.onAllNodesWithText("Temperature").fetchSemanticsNodes().isNotEmpty()
        }
        app.onAllNodesWithText("Temperature")[0].assertIsDisplayed()
        capture("temperature-portrait.png")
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
        capture("humidity-landscape.png")
    }

    private fun capture(name: String) {
        val image = app.onRoot().captureToImage().asAndroidBitmap()
        File(app.activity.filesDir, name).outputStream().use {
            check(image.compress(Bitmap.CompressFormat.PNG, 100, it))
        }
    }
}
