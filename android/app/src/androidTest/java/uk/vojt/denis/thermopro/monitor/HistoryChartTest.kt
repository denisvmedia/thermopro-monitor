package uk.vojt.denis.thermopro.monitor

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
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
import androidx.compose.ui.test.performCustomAccessibilityActionWithLabel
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
        app.onNodeWithText("Temperature ", substring = true).assertIsDisplayed()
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
        app.onNodeWithText("Temperature ", substring = true).performScrollTo().assertIsDisplayed()
        app.onNodeWithContentDescription("History period").performScrollTo().performClick()
        app.onNodeWithText("Choose dates…").performClick()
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
        val chart = app.onNodeWithContentDescription(chartLabel)
        val cursor = app.onNode(SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Polite))
        fun reading() = cursor.fetchSemanticsNode().config[SemanticsProperties.Text].map { it.text }
        fun period() = chart.fetchSemanticsNode().config[SemanticsProperties.StateDescription]

        chart.performCustomAccessibilityActionWithLabel("Latest reading")
        val latest = reading()
        assertTrue(latest.any { it.startsWith("Temperature ") && it.endsWith("°C") })
        assertTrue(latest.any { it.startsWith("Humidity ") && it.endsWith("%") })
        assertTrue(latest.any { it.startsWith("Water in air ") && it.endsWith("g/m³") })
        chart.performCustomAccessibilityActionWithLabel("Previous reading")
        assertNotEquals(latest.first(), reading().first())
        chart.performCustomAccessibilityActionWithLabel("Next reading")
        assertEquals(latest, reading())

        val initialPeriod = period()
        chart.performCustomAccessibilityActionWithLabel("Show earlier times")
        assertNotEquals(initialPeriod, period())
    }
}
