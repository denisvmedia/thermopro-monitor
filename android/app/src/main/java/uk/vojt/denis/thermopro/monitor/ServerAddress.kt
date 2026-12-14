package uk.vojt.denis.thermopro.monitor

import java.net.Inet6Address
import java.net.InetAddress
import java.net.URI
import java.util.Locale

internal fun serverAddress(input: String, allowLocalHttp: Boolean): String {
    val address = input.trim().trimEnd('/')
    val uri = runCatching { URI(address) }.getOrNull()
    val scheme = uri?.scheme?.lowercase(Locale.ROOT)
    val host = uri?.host
    require(scheme == "http" || scheme == "https") { "Use an address starting with https:// or http://." }
    require(uri != null && !host.isNullOrEmpty() && uri.userInfo == null &&
        uri.fragment == null && uri.query == null && (uri.port == -1 || uri.port in 1..65535)
    ) { "Enter a server address without credentials, query parameters, or a fragment." }
    if (scheme == "http") {
        require(allowLocalHttp && localHost(host)) {
            "Use HTTPS, or allow HTTP for a server on your local network."
        }
    }
    return address
}

private fun localHost(host: String): Boolean {
    val name = host.lowercase(Locale.ROOT).trim('[', ']').trimEnd('.')
    if (':' in name) {
        val address = runCatching { InetAddress.getByName(name) }.getOrNull()
        return address is Inet6Address && (
            address.isLoopbackAddress || address.isLinkLocalAddress ||
                (address.address[0].toInt() and 0xfe) == 0xfc
        )
    }
    val parts = name.split('.')
    if (parts.size == 4 && parts.all { it.toIntOrNull()?.let { octet -> octet in 0..255 } == true }) {
        val first = parts[0].toInt()
        val second = parts[1].toInt()
        return first == 10 || first == 127 || (first == 192 && second == 168) ||
            (first == 172 && second in 16..31) || (first == 169 && second == 254) ||
            (first == 100 && second in 64..127)
    }
    return name.endsWith(".local") || name.endsWith(".home.arpa") ||
        (parts.size == 1 && name.any(Char::isLetter))
}
