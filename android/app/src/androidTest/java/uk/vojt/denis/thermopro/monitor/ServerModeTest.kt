package uk.vojt.denis.thermopro.monitor

import android.content.Context
import android.view.View
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.net.InetAddress
import java.net.ServerSocket
import java.net.SocketException
import kotlin.concurrent.thread
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.thermopro_ffi.Monitor
import uniffi.thermopro_ffi.checkServer

@RunWith(AndroidJUnit4::class)
class ServerModeTest {
    @Test
    fun sharedClientReadsAnExplicitLocalHttpServer() {
        ServerFixture().use { server ->
            val address = serverAddress(server.address, true)
            assertEquals("Test apartment", checkServer(address).title)
            Monitor.server(address).use {
                val scene = JSONObject(it.scene("""{"sel":"A1B2","range":"3600"}"""))
                assertEquals("22.3", scene.getJSONObject("panel").getString("temperature"))
                assertTrue(scene.getJSONObject("chart").getJSONArray("temperature").length() > 0)
            }
        }
    }
}

class ServerOfflineTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    @After
    fun forgetTestServer() {
        InstrumentationRegistry.getInstrumentation().targetContext
            .getSharedPreferences("settings", Context.MODE_PRIVATE).edit().remove("source").remove("server").commit()
    }

    @Test
    fun marksRetainedServerReadingsUntilFreshReadingsArrive() {
        val announcement = "Server readings unavailable. Showing the last received readings. HeatPlan will try again automatically."
        val banner = app.onNodeWithContentDescription(announcement)
        val live = app.onNodeWithText("Sensors live")
        val pin = app.onNodeWithContentDescription("Kitchen (A1B2)")
        val lastReceived = SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "Last received")
        ServerFixture().use { server ->
            app.onNodeWithText("Settings").performClick()
            app.onNodeWithText("Server address").performScrollTo().performTextReplacement(server.address)
            app.onNodeWithText("Allow HTTP for a local server").performScrollTo().performClick()
            app.onNodeWithText("Connect").performScrollTo().performClick()
            waitForText("Connected to ${server.address}")
            app.onNodeWithText("Done").performClick()
            waitForText("22.3°")
            live.assertExists()
            pin.assert(!lastReceived)

            server.temperature = null
            app.awaitSystemAccessibilityNode("the Android server-outage announcement") {
                it.liveRegion == View.ACCESSIBILITY_LIVE_REGION_POLITE &&
                    it.contentDescription?.toString() == announcement
            }
            assertTrue(app.onAllNodesWithText("22.3°").fetchSemanticsNodes().isNotEmpty())
            app.onNodeWithText("Test apartment").assertExists()
            app.onNodeWithText("error sending request", substring = true).assertDoesNotExist()
            live.assertDoesNotExist()
            pin.assert(lastReceived)
            app.onRoot().saveScreenshot(app.activity.filesDir, "server-offline.png")

            app.onNodeWithText("Settings").performClick()
            app.onNodeWithText("Server unavailable at ${server.address}").assertExists()
            app.onNodeWithText("Connected to ${server.address}").assertDoesNotExist()
            app.onNodeWithText("Done").performClick()

            server.temperature = 25.4
            waitForText("25.4°")
            banner.assertDoesNotExist()
            live.assertExists()
            pin.assert(!lastReceived)
            app.onRoot().saveScreenshot(app.activity.filesDir, "server-recovered.png")
        }
    }

    private fun waitForText(text: String) {
        app.waitUntil(20_000) { app.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty() }
    }
}

private class ServerFixture : AutoCloseable {
    private val listener = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))
    val address = "http://127.0.0.1:${listener.localPort}"
    @Volatile var temperature: Double? = 22.3

    init {
        thread(isDaemon = true) {
            try {
                while (!listener.isClosed) listener.accept().use { socket ->
                    socket.soTimeout = 2_000
                    val request = socket.getInputStream().bufferedReader()
                    val path = request.readLine().orEmpty().split(' ').getOrElse(1) { "" }.substringBefore('?')
                    while (!request.readLine().isNullOrEmpty()) Unit
                    val reading = temperature ?: return@use
                    val body = answer(path, reading)
                    val bytes = (body ?: "{}").toByteArray()
                    val status = if (body == null) "404 Not Found" else "200 OK"
                    socket.getOutputStream().apply {
                        write(("HTTP/1.1 $status\r\nContent-Type: application/json\r\n" +
                            "Connection: close\r\nContent-Length: ${bytes.size}\r\n\r\n").toByteArray())
                        write(bytes)
                        flush()
                    }
                }
            } catch (_: SocketException) {
                // The test closes the listener after its last request.
            }
        }
    }

    private fun answer(path: String, reading: Double): String? {
        val now = System.currentTimeMillis() / 1000
        return when (path) {
            "/api/config" -> """
                {"title":"Test apartment","control":"off",
                "plan":{"view_box":[0,0,100,100],"rooms":[{"id":"kitchen","name":"Kitchen","points":[[5,5],[95,5],[95,95],[5,95]]}]},
                "sensors":{"A1B2":{"name":"Kitchen","room":"kitchen","x":40,"y":50}}}
            """.trimIndent()
            "/api/sensors" -> """
                {"now":$now,"sensors":[{"sensor":"A1B2","name":"Kitchen",
                "reading":{"temperature":$reading,"humidity":45,"battery":100,"rssi":-71,"seen":$now}}]}
            """.trimIndent()
            "/api/timeline" -> """{"from":${now - 86400},"to":$now,"step":900,"sensors":{},"now":$now}"""
            "/api/history" -> """
                {"from":${now - 3600},"to":$now,"step":60,"points":[{"ts":${now - 60},
                "temperature":$reading,"humidity":45,"temperature_min":$reading,"temperature_max":$reading}]}
            """.trimIndent()
            "/api/ac" -> """{"enabled":false,"units":[]}"""
            else -> null
        }
    }

    override fun close() {
        listener.close()
    }
}
