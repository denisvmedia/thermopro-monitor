package uk.vojt.denis.thermopro.monitor

import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.pinch
import androidx.compose.ui.test.swipeRight
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class HistoryChartTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    @Test
    fun expandedChartSharesZoomAndCursorWithTheSensorCard() {
        app.onNodeWithText("Explore the example home").performClick()
        app.waitUntil(20_000) { app.onAllNodesWithText("Kitchen").fetchSemanticsNodes().isNotEmpty() }
        val timeline = app.onNodeWithContentDescription("Timeline period")
        timeline.performScrollTo().performClick()
        app.onNodeWithText("7 days").performClick()
        timeline.assertTextEquals("7 days")
        app.onNodeWithContentDescription("Kitchen (9C0D)", substring = true).performScrollTo().performClick()
        val chartLabel = "Temperature and humidity history"
        app.waitUntil(20_000) { app.onAllNodesWithContentDescription(chartLabel).fetchSemanticsNodes().isNotEmpty() }
        app.onNodeWithContentDescription("Open chart").performScrollTo().performClick()
        app.onNodeWithText("Kitchen history").assertIsDisplayed()
        val chart = app.onNodeWithContentDescription(chartLabel)
        fun period() = chart.fetchSemanticsNode().config[SemanticsProperties.StateDescription]
        val initialPeriod = period()
        app.onNodeWithContentDescription("6 hours").performClick().assertIsSelected()
        app.waitUntil(20_000) { period() != initialPeriod }
        val shortPeriod = period()
        app.onNodeWithText("Zoom in").performClick()
        assertNotEquals(shortPeriod, period())
        val zoomedPeriod = period()
        chart.performTouchInput { swipeRight() }
        assertNotEquals(zoomedPeriod, period())
        chart.performTouchInput { click(center) }
        app.onNodeWithContentDescription("Temperature ", substring = true).assertIsDisplayed()
        val beforePinch = period()
        chart.performTouchInput {
            pinch(
                Offset(centerX - width * .12f, centerY), Offset(centerX - width * .34f, centerY),
                Offset(centerX + width * .12f, centerY), Offset(centerX + width * .34f, centerY),
            )
        }
        val selectedPeriod = period()
        assertNotEquals(beforePinch, selectedPeriod)
        app.onNode(isDialog()).saveScreenshot(app.activity.filesDir, "history-expanded.png")
        app.onNodeWithText("Done").performClick()
        assertEquals(selectedPeriod, period())
        app.onNodeWithContentDescription("Temperature ", substring = true).performScrollTo().assertIsDisplayed()
        app.onNodeWithContentDescription("Choose history dates").performScrollTo().performClick()
        app.onNodeWithText("Show dates").assertIsDisplayed()
        app.onNodeWithText("Cancel").performClick()

        val water = app.onNode(hasText("Water in air") and isToggleable())
        water.performScrollTo().assertIsOn().performClick().assertIsOff()
        app.onNodeWithContentDescription("Open chart").performScrollTo().performClick()
        water.assertIsOff().performClick().assertIsOn()
        val year = app.onNodeWithContentDescription("1 year")
        year.performScrollTo().assertIsDisplayed().performClick().assertIsSelected()
    }

    @OptIn(ExperimentalTestApi::class)
    @Test
    fun historyActionsReadActualSamplesAndMoveThroughTime() {
        app.onNodeWithText("Explore the example home").performClick()
        val chartLabel = "Temperature and humidity history"
        app.waitUntil(20_000) { app.onAllNodesWithContentDescription(chartLabel).fetchSemanticsNodes().isNotEmpty() }
        app.onNodeWithContentDescription("Open chart").performScrollTo().performClick()
        fun readout(node: AccessibilityNodeInfo) =
            (node.contentDescription ?: node.text)?.toString().orEmpty()
        fun reading(description: String, expected: (String) -> Boolean = { true }): String {
            val node = app.awaitSystemAccessibilityNode(description) {
                it.liveRegion == View.ACCESSIBILITY_LIVE_REGION_POLITE && it.refresh() && expected(readout(it))
            }
            return readout(node)
        }
        val chart = app.awaitSystemAccessibilityNode("the Android chart and its date range") {
            it.contentDescription?.toString() == chartLabel && !it.stateDescription.isNullOrBlank()
        }
        val initialPeriod = chart.stateDescription.toString()

        app.performSystemAccessibilityAction(chartLabel, "Latest reading")
        val latest = reading("the latest reading in an Android polite live region")
        assertTrue("Android live region should provide all three values: $latest",
            listOf("Temperature [^,]+°C", "Humidity [^,]+%", "Water in air [^,]+g/m³")
                .all { latest.contains(Regex(it)) })
        app.performSystemAccessibilityAction(chartLabel, "Previous reading")
        reading("the previous reading") { it != latest }
        app.performSystemAccessibilityAction(chartLabel, "Next reading")
        reading("the latest reading again") { it == latest }

        app.performSystemAccessibilityAction(chartLabel, "Show earlier times")
        app.awaitSystemAccessibilityNode("the earlier date range") {
            it.contentDescription?.toString() == chartLabel && it.refresh() &&
                !it.stateDescription.isNullOrBlank() && it.stateDescription.toString() != initialPeriod
        }
    }
}
