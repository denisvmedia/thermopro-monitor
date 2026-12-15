package uk.vojt.denis.thermopro.monitor

import android.content.Context
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.test.platform.app.InstrumentationRegistry
import java.net.InetAddress
import java.net.ServerSocket
import java.net.SocketException
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test

class ServerAirConditionerTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    @After
    fun forgetTestServer() {
        InstrumentationRegistry.getInstrumentation().targetContext
            .getSharedPreferences("settings", Context.MODE_PRIVATE).edit().remove("source").remove("server").commit()
    }

    @Test
    fun aPlanMarkerControlsAnOpenServerAndHonorsReadOnlyAndSignIn() {
        AirFixture().use { fixture ->
            app.onNodeWithText("Settings").performClick()
            app.onNodeWithText("Server address").performScrollTo().performTextReplacement(fixture.address)
            app.onNodeWithText("Allow HTTP for a local server").performScrollTo().performClick()
            app.onNodeWithText("Connect").performScrollTo().performClick()
            waitForText("Connected to ${fixture.address}")
            app.onNodeWithText("Done").performClick()
            val marker = "Study air conditioner: off"
            app.waitUntil(20_000) {
                app.onAllNodesWithContentDescription(marker).fetchSemanticsNodes().isNotEmpty()
            }
            app.onNodeWithContentDescription(marker).performScrollTo().performClick()
            app.onNodeWithText("Turn on").performClick()
            waitForText("Waiting for the unit to confirm")
            assertEquals("""{"status":"ON"}""", fixture.command.get())
            assertEquals(fixture.address, fixture.origin.get())
            fixture.pending.set(false)
            app.waitUntil(20_000) {
                app.onAllNodesWithText("Waiting for the unit to confirm").fetchSemanticsNodes().isEmpty()
            }
            awaitTurnOffEnabled()
            app.onNode(isDialog()).saveScreenshot(app.activity.filesDir, "server-air-conditioner.png")
            fixture.control.set("off")
            waitForText("This server allows viewing only.")
            app.onNodeWithText("Turn off").assertIsNotEnabled()
            fixture.control.set("sign-in")
            waitForText("An HTTPS server and sign-in page are required to sign in.")
            app.onNodeWithText("Turn off").assertIsNotEnabled()

            fixture.control.set("open")
            awaitTurnOffEnabled()
            fixture.available.set(false)
            waitForText("Server readings unavailable. Showing the last received settings.")
            app.onNodeWithText("Turn off").assertIsNotEnabled()
            fixture.available.set(true)
            awaitTurnOffEnabled()
        }
    }

    private fun awaitTurnOffEnabled() {
        app.waitUntil(20_000) {
            app.onAllNodes(hasText("Turn off") and isEnabled()).fetchSemanticsNodes().isNotEmpty()
        }
    }

    private fun waitForText(text: String) {
        app.waitUntil(20_000) { app.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty() }
    }
}

class ServerSessionStorageTest {
    @Test
    fun aSessionRestoresFromPrivateStorageOnlyForTheSameAddress() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val address = "https://example.test/${UUID.randomUUID()}"
        val stored = ServerSessions(context)
        try {
            stored.save(address, "test-cookie=fixture")
            assertEquals("test-cookie=fixture", ServerSessions(context).read(address))
            assertNull(ServerSessions(context).read("$address/elsewhere"))
        } finally {
            stored.clear(address)
        }
        assertNull(ServerSessions(context).read(address))
    }

    @Test
    fun signInAcceptsHttpsAndComparesTheFullServerOrigin() {
        val base = checkNotNull(httpsEndpoint("https://example.test/app"))
        assertEquals(true, isServerPage(base, checkNotNull(httpsEndpoint("https://example.test:443/done"))))
        assertEquals(false, isServerPage(base, checkNotNull(httpsEndpoint("https://example.test:444/done"))))
        assertEquals(false, isServerPage(base, checkNotNull(httpsEndpoint("https://login.example.test/done"))))
        assertNull(httpsEndpoint("http://example.test/sign-in"))
        assertNull(httpsEndpoint("https://user@example.test/sign-in"))
    }
}

private class AirFixture : AutoCloseable {
    private val listener = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))
    val address = "http://127.0.0.1:${listener.localPort}"
    val control = AtomicReference("open")
    val command = AtomicReference<String>()
    val origin = AtomicReference<String>()
    val pending = AtomicBoolean()
    val available = AtomicBoolean(true)

    init {
        thread(isDaemon = true) {
            try {
                while (!listener.isClosed) listener.accept().use { socket ->
                    socket.soTimeout = 2_000
                    val input = socket.getInputStream().bufferedReader()
                    val path = input.readLine().orEmpty().split(' ').getOrElse(1) { "" }.substringBefore('?')
                    val headers = generateSequence { input.readLine()?.takeUnless(String::isBlank) }
                        .associate { it.substringBefore(':').lowercase() to it.substringAfter(':').trim() }
                    if (!available.get()) return@use
                    if (path == "/api/ac/Study") {
                        val size = headers.getValue("content-length").toInt()
                        command.set(CharArray(size) { input.read().toChar() }.concatToString())
                        origin.set(headers["origin"])
                        pending.set(true)
                    }
                    val body = answer(path).toByteArray()
                    socket.getOutputStream().apply {
                        write(("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n" +
                            "Connection: close\r\nContent-Length: ${body.size}\r\n\r\n").toByteArray())
                        write(body)
                        flush()
                    }
                }
            } catch (_: SocketException) {
                // The test closes the socket after its last request.
            }
        }
    }

    private fun answer(path: String): String = when (path) {
        "/api/config" -> """
            {"title":"Test apartment","control":"${control.get()}","sign_in":"/login",
            "plan":{"view_box":[0,0,300,200],"rooms":[{"id":"study","name":"Study","points":[[0,0],[300,0],[300,200],[0,200]]}]},
            "air_conditioners":{"Study":{"room":"study","x":150,"y":110,"angle":0}}}
        """.trimIndent()
        "/api/sensors" -> """{"now":1000,"sensors":[]}"""
        "/api/timeline" -> """{"from":0,"to":960,"step":10,"sensors":{}}"""
        "/api/ac" -> JSONObject().put("enabled", true).put("connected", true).put("units",
            JSONArray().put(JSONObject().put("name", "Study").put("temperature", 22)
                .put("status", if (command.get() == null) "OFF" else "ON")
                .put("pending", if (pending.get()) JSONArray().put("status") else JSONArray())
                .put("supported", JSONObject("""{"mode":["COOL","HEAT"],"fan_mode":["AUTO","HIGH"]}""")))).toString()
        else -> "{}"
    }

    override fun close() {
        listener.close()
    }
}
