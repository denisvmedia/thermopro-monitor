package uk.vojt.denis.thermopro.monitor

import android.content.Context
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ApkUpgradeTest {
    @Test
    fun writeStateBeforeUpgrade() = runBlocking(Dispatchers.IO) {
        val app = disposableApp()
        val preferences = app.getSharedPreferences("settings", Context.MODE_PRIVATE)
        val collector = app.bluetooth
        assertTrue(preferences.all.isEmpty())
        assertFalse(collector.config.baseFile.exists())
        assertTrue(preferences.edit().putBoolean("fahrenheit", true).commit())

        collector.monitorLock.withLock {
            collector.config.baseFile.writeText(
                """
                {
                  "title": "Upgrade fixture",
                  "plan": {
                    "view_box": [0, 0, 100, 100],
                    "rooms": [{"id":"test-room","name":"Fixture room","points":[[5,5],[95,5],[95,95],[5,95]]}]
                  },
                  "sensors": {"A1B2":{"name":"Fixture sensor","room":"test-room","x":25,"y":50}}
                }
                """.trimIndent(),
            )
            collector.openMonitor(reload = true).use { monitor ->
                monitor.setAppScanning(true)
                assertTrue(monitor.receiveAdvertisement(
                    "TP358S (A1B2)", "12:34:56:78:A1:B2", 0x1cc2u.toUShort(),
                    byteArrayOf(0, 0x4c, 0x22, 0x1b, 1), -77, System.currentTimeMillis(),
                ))
                monitor.pause()
            }
        }
    }

    @Test
    fun readStateAfterUpgrade() = runBlocking(Dispatchers.IO) {
        val app = disposableApp()
        val preferences = app.getSharedPreferences("settings", Context.MODE_PRIVATE)
        assertTrue(preferences.getBoolean("fahrenheit", false))

        val collector = app.bluetooth
        collector.monitorLock.withLock {
            collector.openMonitor(reload = true).use { monitor ->
                val scene = JSONObject(monitor.scene("""{"sel":"A1B2"}"""))
                assertEquals("Upgrade fixture", scene.getString("title"))
                val details = scene.getJSONObject("panel")
                assertEquals("Fixture room", details.getString("name"))
                val pin = scene.getJSONArray("pins").getJSONObject(0)
                assertEquals("test-room", pin.getString("room"))
                assertEquals(25, pin.getJSONArray("at").getInt(0))
                assertEquals(50, pin.getJSONArray("at").getInt(1))
                assertEquals("2.8", details.getString("temperature"))
                assertEquals("76%", details.getString("humidity"))
                assertTrue(scene.getJSONObject("chart").getJSONArray("temperature").length() > 0)
            }
        }
    }

    private fun disposableApp(): HeatPlanApplication {
        assumeTrue(InstrumentationRegistry.getArguments().getString("heatplanApkUpgrade") == "true")
        return InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as HeatPlanApplication
    }
}
