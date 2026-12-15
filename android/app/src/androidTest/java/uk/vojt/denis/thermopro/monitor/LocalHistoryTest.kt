package uk.vojt.denis.thermopro.monitor

import android.database.sqlite.SQLiteDatabase
import android.os.SystemClock
import android.util.Log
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

    @Test
    fun loadsAYearOfLocalHistoryWithBoundedChartAndTimeline() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val directory = java.nio.file.Files.createTempDirectory(context.cacheDir.toPath(), "heatplan-year").toFile()
        try {
            val database = File(directory, "history.db").absolutePath
            val end = System.currentTimeMillis() / 60_000L * 60L
            val minutes = 365 * 24 * 60
            val start = end - minutes * 60L
            // Create the real Rust schema, then fill it with two minute-resolution sensor histories.
            Monitor.localWithAppScanner(null, database).use { }
            SQLiteDatabase.openDatabase(database, null, SQLiteDatabase.OPEN_READWRITE).use { sqlite ->
                sqlite.execSQL(
                    """
                    WITH RECURSIVE ticks(minute) AS (
                        VALUES (0) UNION ALL SELECT minute + 1 FROM ticks WHERE minute + 1 < ?
                    ), sensors(id) AS (VALUES ('A1B2'), ('C3D4'))
                    INSERT INTO samples (sensor, ts, temperature, humidity, source, observed_at)
                    SELECT id, ? + minute * 60,
                           CASE WHEN id = 'C3D4' THEN 10.0 WHEN minute < ? THEN 16.0 ELSE 22.0 END,
                           45.0, 'live', ? + minute * 60 + 0.5
                    FROM sensors CROSS JOIN ticks
                    WHERE id = 'C3D4' OR minute < 100 * 1440 OR minute >= 107 * 1440
                    """.trimIndent(),
                    arrayOf<Any>(minutes, start, minutes / 2, start),
                )
                sqlite.rawQuery("SELECT count(*) FROM samples", null).use { rows ->
                    assertTrue(rows.moveToFirst())
                    assertEquals(1_041_120L, rows.getLong(0))
                }
            }

            Monitor.localWithAppScanner(null, database).use { monitor ->
                val chartStarted = SystemClock.elapsedRealtime()
                val chart = JSONObject(monitor.chart("A1B2", 0L, end, 300L))
                val chartMs = SystemClock.elapsedRealtime() - chartStarted
                assertEquals(start, chart.getLong("from"))
                assertEquals(end, chart.getLong("to"))
                assertEquals(16.0, chart.getDouble("lo"), 0.001)
                assertEquals(22.0, chart.getDouble("hi"), 0.001)
                val values = chart.getJSONArray("temperature")
                assertEquals(chart.getInt("n"), values.length())
                assertTrue(values.length() in 290..300)
                assertTrue((1 until values.length() - 1).any(values::isNull))

                val all = """{"sel":"A1B2","span":"all","chart":false}"""
                val sceneStarted = SystemClock.elapsedRealtime()
                val scene = JSONObject(monitor.scene(all))
                val allMs = SystemClock.elapsedRealtime() - sceneStarted
                assertEquals("22.0", scene.getJSONObject("panel").getString("temperature"))
                val timeline = scene.getJSONObject("timeline")
                assertEquals(96, timeline.getJSONArray("series").length())
                val cachedStarted = SystemClock.elapsedRealtime()
                val next = JSONObject(monitor.scene(all)).getJSONObject("timeline")
                val cachedMs = SystemClock.elapsedRealtime() - cachedStarted
                assertEquals(timeline.toString(), next.toString())
                val recent = JSONObject(monitor.scene("""{"sel":"A1B2","span":"86400","chart":false}"""))
                    .getJSONObject("timeline")
                assertTrue(recent.getLong("step") < timeline.getLong("step"))
                Log.i(
                    "HeatPlanHistoryTest",
                    "1041120 samples, year chart ${chartMs}ms, all-history scene ${allMs}ms, cached scene ${cachedMs}ms",
                )
            }
        } finally {
            directory.deleteRecursively()
        }
    }
}
