package uk.vojt.denis.thermopro.monitor

import android.app.UiAutomation
import android.content.Context
import android.content.res.Configuration
import android.graphics.Bitmap
import android.os.ParcelFileDescriptor
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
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
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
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
    fun privacyPolicyAndAppLicenseAreAvailableFromSettings() {
        app.onNodeWithText("Settings").performClick()
        app.onNodeWithText("About and licenses").performScrollTo().performClick()
        app.onNodeWithText("Privacy policy").performScrollTo().assertIsDisplayed()
        app.onNodeWithText("PolyForm Strict License 1.0.0").performScrollTo().performClick()
        app.onNodeWithText("Required Notice: Copyright", substring = true).assertExists()
    }

    @Test
    fun appearanceOverridesAndFollowsTheSystemWithoutChangingThePlanLayer() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("heatplanDisposableDeviceData") == "true")
        val originalNightMode = shell("cmd uimode night").substringAfterLast(':').trim()
        val preferences = app.activity.getSharedPreferences("settings", Context.MODE_PRIVATE)
        val originalAppearance = preferences.getString("appearance", null)
        try {
            systemNight(true)
            app.onNodeWithText("Explore the example home").performClick()
            val humidity = app.onNode(hasText("Humidity") and isSelectable())
            app.waitUntil(20_000) {
                app.onAllNodes(hasText("Humidity") and isSelectable()).fetchSemanticsNodes().isNotEmpty()
            }
            humidity.performScrollTo().performClick()
            app.waitUntil(20_000) { app.onAllNodesWithText("80%").fetchSemanticsNodes().isNotEmpty() }

            chooseAppearance("Light")
            assertDashboardBackground(dashboardDay.background.toArgb(), "appearance-light.png")

            systemNight(false)
            chooseAppearance("Dark")
            assertDashboardBackground(dashboardNight.background.toArgb(), "appearance-dark.png")

            chooseAppearance("System")
            assertDashboardBackground(dashboardDay.background.toArgb())
            systemNight(true)
            assertDashboardBackground(dashboardNight.background.toArgb())
            humidity.assertIsSelected()
            assertTrue(app.onAllNodesWithText("80%").fetchSemanticsNodes().isNotEmpty())
        } finally {
            preferences.edit().putString("appearance", originalAppearance).commit()
            shell("cmd uimode night $originalNightMode")
        }
    }

    private fun chooseAppearance(name: String) {
        app.onNodeWithText("Settings").performClick()
        app.onNodeWithText(name).performScrollTo().performClick()
        app.onNodeWithText("Done").performClick()
    }

    @OptIn(ExperimentalTestApi::class)
    private fun assertDashboardBackground(color: Int, screenshotName: String? = null) {
        app.waitForIdle()
        // Check the presented frame without forcing Compose to redraw during a theme change.
        app.waitUntil("dashboard background #${color.toUInt().toString(16)}", timeoutMillis = 20_000) {
            val screenshot = device.takeScreenshot() ?: return@waitUntil false
            val image = if (screenshot.config == Bitmap.Config.HARDWARE) {
                checkNotNull(screenshot.copy(Bitmap.Config.ARGB_8888, false))
            } else screenshot
            try {
                val matches = (15..85 step 5).any { y -> image.getPixel(1, image.height * y / 100) == color }
                if (matches && screenshotName != null) image.savePng(app.activity.filesDir, screenshotName)
                matches
            } finally {
                if (image !== screenshot) image.recycle()
                screenshot.recycle()
            }
        }
    }

    private fun systemNight(enabled: Boolean) {
        shell("cmd uimode night ${if (enabled) "yes" else "no"}")
        app.waitUntil(20_000) {
            val mask = app.activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
            mask == if (enabled) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
        }
    }

    private fun shell(command: String): String =
        ParcelFileDescriptor.AutoCloseInputStream(device.executeShellCommand(command))
            .bufferedReader().use { it.readText() }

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
        val plan = "Floor plan"
        fun waitForPlanZoom(zoom: String) {
            app.waitUntil("the plan is drawn at $zoom", timeoutMillis = 20_000) {
                app.onNodeWithContentDescription(plan).fetchSemanticsNode()
                    .config[SemanticsProperties.StateDescription] == zoom
            }
            app.awaitSystemAccessibilityNode("$plan at $zoom") {
                it.contentDescription?.toString() == plan && it.refresh() && it.stateDescription?.toString() == zoom
            }
        }
        waitForPlanZoom("Zoom 100%")
        app.performSystemAccessibilityAction(plan, "Zoom in on plan")
        waitForPlanZoom("Zoom 150%")
        val kitchen = app.onNodeWithContentDescription("Kitchen (9C0D)", substring = true)
        val xBeforePan = kitchen.fetchSemanticsNode().positionInRoot.x
        app.performSystemAccessibilityAction(plan, "Move plan right")
        app.waitUntil(20_000) { kitchen.fetchSemanticsNode().positionInRoot.x > xBeforePan }
        app.performSystemAccessibilityAction(plan, "Fit plan")
        waitForPlanZoom("Zoom 100%")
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
