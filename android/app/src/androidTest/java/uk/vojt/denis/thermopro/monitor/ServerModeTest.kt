package uk.vojt.denis.thermopro.monitor

import androidx.test.ext.junit.runners.AndroidJUnit4
import java.net.InetAddress
import java.net.ServerSocket
import kotlin.concurrent.thread
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.thermopro_ffi.Monitor
import uniffi.thermopro_ffi.checkServer

@RunWith(AndroidJUnit4::class)
class ServerModeTest {
    @Test
    fun sharedClientReadsAnExplicitLocalHttpServer() {
        val loopback = InetAddress.getByName("127.0.0.1")
        ServerSocket(0, 8, loopback).use { server ->
            val to = System.currentTimeMillis() / 1000
            val fixtures = mapOf(
                "/api/config" to """{"title":"Test apartment","control":"off"}""",
                "/api/sensors" to """{"now":$to,"sensors":[{"sensor":"A1B2","name":"Kitchen","reading":{"temperature":22.3,"humidity":45,"battery":100,"rssi":-71,"seen":$to}}]}""",
                "/api/timeline" to """{"from":${to - 86400},"to":$to,"step":900,"sensors":{},"now":$to}""",
                "/api/history" to """{"from":${to - 3600},"to":$to,"step":60,"points":[{"ts":${to - 60},"temperature":22.3,"humidity":45,"temperature_min":22.3,"temperature_max":22.3}]}""",
                "/api/ac" to """{"enabled":false,"units":[]}""",
            )
            thread(isDaemon = true) {
                try {
                    while (!server.isClosed) {
                        server.accept().use { socket ->
                            socket.soTimeout = 2_000
                            val request = socket.getInputStream().bufferedReader()
                            val path = request.readLine().orEmpty().split(' ').getOrElse(1) { "" }
                                .substringBefore('?')
                            while (!request.readLine().isNullOrEmpty()) Unit
                            val body = fixtures[path]
                            val bytes = (body ?: "{}").toByteArray()
                            val status = if (body == null) "404 Not Found" else "200 OK"
                            socket.getOutputStream().apply {
                                write(("HTTP/1.1 $status\r\nContent-Type: application/json\r\n" +
                                    "Connection: close\r\nContent-Length: ${bytes.size}\r\n\r\n").toByteArray())
                                write(bytes)
                                flush()
                            }
                        }
                    }
                } catch (_: java.net.SocketException) {
                    // The test closes the socket after the last request.
                }
            }

            val address = serverAddress("http://127.0.0.1:${server.localPort}", true)
            assertEquals("Test apartment", checkServer(address).title)
            Monitor.server(address).use {
                val scene = JSONObject(it.scene("""{"sel":"A1B2","range":"3600"}"""))
                assertEquals("22.3", scene.getJSONObject("panel").getString("temperature"))
                assertTrue(scene.getJSONObject("chart").getJSONArray("temperature").length() > 0)
            }
        }
    }
}
