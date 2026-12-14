package uk.vojt.denis.thermopro.monitor

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class ServerAddressTest {
    @Test
    fun httpsDoesNotNeedAnException() {
        assertEquals("https://climate.example.com/heat", serverAddress(" https://climate.example.com/heat/ ", false))
        assertThrows(IllegalArgumentException::class.java) {
            serverAddress("https://user:password@climate.example.com", true)
        }
    }

    @Test
    fun cleartextNeedsAnExplicitLocalAddress() {
        listOf("127.0.0.1", "10.0.2.2", "192.168.10.1", "172.20.2.4", "climate.local", "climate", "[fd00::1]").forEach {
            assertEquals("http://$it:8080", serverAddress("http://$it:8080", true))
            assertThrows(IllegalArgumentException::class.java) { serverAddress("http://$it:8080", false) }
        }
        assertThrows(IllegalArgumentException::class.java) { serverAddress("http://climate.example.com", true) }
        assertThrows(IllegalArgumentException::class.java) { serverAddress("http://172.32.0.1", true) }
    }
}
