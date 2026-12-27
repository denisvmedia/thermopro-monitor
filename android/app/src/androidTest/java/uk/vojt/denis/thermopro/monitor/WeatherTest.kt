package uk.vojt.denis.thermopro.monitor

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class WeatherTest {
    @get:Rule
    val compose = createComposeRule()

    private val cloud = JSONObject("""{"icon":"i-cloud","background":"#22385a","color":"var(--cool)","value":"-2.5°","label":"Outside, cold"}""")
    private val outdoor = JSONObject("""{"level":"fair","title":"Cold","factors":[],"note":"From the forecast.",
        "wear":[{"icon":"i-coat","title":"A winter coat","text":"","urgent":false,"warm":true}],
        "credit":{"text":"Data by a service","link":"https://weather.example/","license":"CC BY 4.0","license_link":""}}""")

    @Test
    fun outsideTileOpensOnlyWithWeather() {
        var opened = 0
        compose.setContent {
            MaterialTheme {
                Column {
                    DashboardStats(listOf(cloud), false, outdoor) { opened++ }
                    ComfortDetails(JSONObject().put("outdoor", outdoor), OutdoorCard)
                }
            }
        }
        compose.onNode(hasText("Outside, cold") and hasClickAction()).performClick()
        compose.runOnIdle { assertEquals(1, opened) }
        compose.onNodeWithText("A winter coat").assertIsDisplayed()
        compose.onNodeWithText("Data by a service").assertIsDisplayed()
    }

    @Test
    fun outsideTileIsNoButtonWithoutWeather() {
        compose.setContent { MaterialTheme { DashboardStats(listOf(cloud), false) } }
        compose.onNodeWithText("Outside, cold").assertIsDisplayed()
        compose.onNode(hasText("Outside, cold") and hasClickAction()).assertDoesNotExist()
    }

    /**
     * The notice about the service comes before the button that confirms it. With a server there are the
     * same fields.
     */
    @Test
    fun weatherNeedsAnAddressAPlaceAndAConfirmation() {
        val chosen = mutableListOf<Pair<String, String>>()
        compose.setContent {
            MaterialTheme {
                WeatherSettings(WeatherChoice(), true, { "Confirm the terms of $it" },
                    { url, home -> chosen += url to home }, {})
            }
        }
        compose.onNodeWithText("Confirm and turn on").assertIsNotEnabled()
        compose.onNodeWithText("Service address").performTextInput("https://weather.example/forecast ")
        compose.onNodeWithText("Confirm the terms of https://weather.example/forecast ").assertIsDisplayed()
        compose.onNodeWithText("Confirm and turn on").assertIsNotEnabled()
        compose.onNodeWithText("Coordinates of home").performTextInput("59.91, 10.75")
        compose.runOnIdle { assertEquals(emptyList<Any>(), chosen) }
        compose.onNodeWithText("Confirm and turn on").performClick()
        compose.runOnIdle { assertEquals(listOf("https://weather.example/forecast" to "59.91, 10.75"), chosen) }
    }
}
