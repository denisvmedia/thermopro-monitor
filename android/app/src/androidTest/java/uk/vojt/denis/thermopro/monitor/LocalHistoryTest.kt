package uk.vojt.denis.thermopro.monitor

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.thermopro_ffi.Monitor

@RunWith(AndroidJUnit4::class)
class LocalHistoryTest {
    @Test
    fun kotlinAdvertisementsSurviveReopeningTheNativeMonitor() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val directory = java.nio.file.Files.createTempDirectory(context.cacheDir.toPath(), "heatplan-ble").toFile()
        try {
            val database = File(directory, "history.db").absolutePath
            Monitor.localWithAppScanner(null, database).use { monitor ->
                monitor.setAppScanning(true)
                assertTrue(monitor.receiveAdvertisement(
                    "TP358S (A1B2)", "12:34:56:78:A1:B2", 0x1cc2u.toUShort(),
                    byteArrayOf(0, 0x4c, 0x22, 0x1b, 1), -77, System.currentTimeMillis(),
                ))
                monitor.pause()
            }
            Monitor.localWithAppScanner(null, database).use { restarted ->
                val scene = JSONObject(restarted.scene("""{"sel":"A1B2"}"""))
                val details = scene.getJSONObject("panel")
                assertEquals("2.8", details.getString("temperature"))
                assertEquals("76%", details.getString("humidity"))
                assertEquals(-77, details.getInt("rssi"))
                assertTrue(scene.getJSONObject("chart").getJSONArray("temperature").length() > 0)
            }
        } finally {
            directory.deleteRecursively()
        }
    }
}
