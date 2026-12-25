package uk.vojt.denis.thermopro.monitor

import android.graphics.Color
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class FloorPlanRenderingTest {
    @get:Rule val app = createComposeRule()

    @Test
    fun oppositeRoomWindingPreservesMeasuredAndInterpolatedColorsInBothThemes() {
        val temperatureMeasured = "#ffd25a"
        val temperatureEstimated = "#6fe0c0"
        val humidityMeasured = "#4c8cf0"
        val humidityEstimated = "#8fe3b0"
        var scene by mutableStateOf(overlappingRooms(temperatureMeasured, temperatureEstimated))
        var palette by mutableStateOf(dashboardDay)
        app.setContent {
            MaterialTheme(colorScheme = palette) {
                Surface(Modifier.size(200.dp)) {
                    FloorPlan(scene, selection = null, select = {}, maxStageHeight = 200.dp,
                        fillStage = true, openAir = {})
                }
            }
        }

        for (scheme in listOf(dashboardDay, dashboardNight)) {
            app.runOnIdle {
                palette = scheme
                scene = overlappingRooms(temperatureMeasured, temperatureEstimated)
            }
            assertRenderedPlan(temperatureMeasured, temperatureEstimated)
            app.runOnIdle { scene = overlappingRooms(humidityMeasured, humidityEstimated) }
            assertRenderedPlan(humidityMeasured, humidityEstimated)
        }
    }

    @Test
    fun comfortBadgeOpensItsCardWithoutSelectingTheRoom() {
        val scene = overlappingRooms("#ffd25a", "#6fe0c0")
        scene.getJSONArray("rooms").getJSONObject(0).put("name", "Office").put("comfort", JSONObject(
            """
            {
                "level": "fair", "title": "Stuffy", "at": [50, 50], "needs": [],
                "factors": [
                    {"kind":"t","icon":"i-therm","name":"Temperature","state":"ok","value":"22.0°","feel":"comfy","mark":47,"from":35,"to":65},
                    {"kind":"h","icon":"i-drop","name":"Humidity","state":"none","value":"–","feel":"no data","mark":null,"from":37.5,"to":62.5},
                    {"kind":"c","icon":"i-co2","name":"CO₂","state":"warn","value":"1300 ppm","feel":"stuffy","mark":41,"from":0,"to":27}
                ],
                "tips": [{"act":"air","icon":"i-window","title":"Open a window","text":"CO₂ is 1300 ppm.","urgent":false,"warm":false}]
            }
            """.trimIndent(),
        ))
        var card by mutableStateOf<String?>(null)
        val selected = mutableListOf<String>()
        app.setContent {
            MaterialTheme(colorScheme = dashboardNight) {
                Surface(Modifier.size(400.dp)) {
                    FloorPlan(scene, selection = null, select = { selected += it }, maxStageHeight = 400.dp,
                        fillStage = true, openAir = {}, openComfort = { card = it })
                    card?.let { ComfortSheet(scene, it) { card = null } }
                }
            }
        }

        app.onNodeWithContentDescription("Office: Stuffy. Open a window").performClick()
        app.onNodeWithText("Open a window").assertIsDisplayed()
        app.onNodeWithContentDescription("CO₂: 1300 ppm, stuffy").assertIsDisplayed()
        app.runOnIdle { assertEquals(emptyList<String>(), selected) }
    }

    private fun assertRenderedPlan(measured: String, estimated: String) {
        val image = app.onNodeWithContentDescription("Floor plan").captureToImage().asAndroidBitmap()
        val measuredColor = Color.parseColor(measured)
        val estimatedColor = Color.parseColor(estimated)
        // The entire span is inside both rooms, away from their shared borders and pin.
        val overlap = (45..55).map { x -> image.getPixel(image.width * x / 100, image.height / 2) }
        assertTrue("The measured room should win throughout the overlap", overlap.all { it == measuredColor })

        val estimatedSpan = (76..94).map { x -> image.getPixel(image.width * x / 100, image.height / 2) }
        assertEquals(estimatedColor, estimatedSpan.groupingBy { it }.eachCount().maxBy { it.value }.key)
        assertTrue("The interpolated room should also show hatching", estimatedSpan.any { it != estimatedColor })
    }

    private fun overlappingRooms(measured: String, estimated: String): JSONObject {
        val scene = JSONObject(
            """
            {
                "view_box": [0,0,100,100],
                "rooms": [
                    {"id":"measured","points":[[0,0],[70,0],[70,80],[0,80]]},
                    {"id":"interpolated","points":[[30,20],[30,100],[100,100],[100,20]]}
                ],
                "pins": [{"sensor":"A1B2","room":"measured","at":[12,30],"text":"22°"}]
            }
            """.trimIndent(),
        )
        val cells = JSONArray()
        for (y in 0 until 10) {
            for (x in 0 until 10) {
                val cell = when {
                    x < 7 && y < 8 -> JSONObject().put("room", "measured").put("color", measured)
                    x >= 3 && y >= 2 -> JSONObject().put("room", "interpolated").put("color", estimated)
                    else -> JSONObject.NULL
                }
                cells.put(cell)
            }
        }
        return scene.put("heat", JSONObject().put("cols", 10).put("rows", 10).put("cells", cells))
    }
}
