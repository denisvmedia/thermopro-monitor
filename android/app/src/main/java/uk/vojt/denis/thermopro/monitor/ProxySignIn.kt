package uk.vojt.denis.thermopro.monitor

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.webkit.CookieManager
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import java.net.URI
import java.util.concurrent.atomic.AtomicBoolean

internal fun httpsEndpoint(address: String): URI? {
    val uri = runCatching { URI(address) }.getOrNull() ?: return null
    return uri.takeIf {
        it.scheme.equals("https", ignoreCase = true) && !it.host.isNullOrBlank() &&
            it.userInfo == null && (it.port == -1 || it.port in 1..65535)
    }
}

internal fun isServerPage(server: URI, page: URI): Boolean {
    fun port(uri: URI) = if (uri.port == -1) 443 else uri.port
    return server.scheme.equals(page.scheme, ignoreCase = true) &&
        server.host.equals(page.host, ignoreCase = true) && port(server) == port(page)
}

// The server's HTTPS login needs JavaScript. No app interfaces are exposed to the page.
@SuppressLint("SetJavaScriptEnabled")
@Composable
internal fun ProxySignIn(
    address: String, page: String, checking: Boolean, error: String?,
    verify: (String) -> Unit, close: () -> Unit,
) {
    val server = httpsEndpoint(address) ?: return
    val start = httpsEndpoint(page) ?: return
    val cookieUrl = "$address/api/ac"
    val verifyCurrent by rememberUpdatedState(verify)
    var host by remember { mutableStateOf(start.host.toString()) }
    var pageError by remember { mutableStateOf<String?>(null) }
    var attempted by remember { mutableStateOf<String?>(null) }
    var webPage by remember { mutableStateOf<String?>(null) }
    val cookies = remember { CookieManager.getInstance() }
    val active = remember { AtomicBoolean(true) }
    val checkCookie: (Boolean) -> Unit = { force ->
        val here = webPage?.let(::httpsEndpoint)
        if (here != null && isServerPage(server, here)) {
            val candidate = cookies.getCookie(cookieUrl)
            if (!candidate.isNullOrBlank() && (force || attempted != candidate)) {
                attempted = candidate
                verifyCurrent(candidate)
            } else if (force && candidate.isNullOrBlank()) {
                pageError = "Complete sign-in on the server’s page first."
            }
        } else if (force) {
            pageError = "Finish sign-in and return to ${server.host}."
        }
    }

    Dialog(onDismissRequest = { if (!checking) close() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.padding(12.dp).widthIn(max = 570.dp).fillMaxHeight(0.94f),
            shape = MaterialTheme.shapes.large) {
            Column {
                Column(Modifier.fillMaxWidth().padding(14.dp)) {
                    Text("Sign in to change the air conditioners", style = MaterialTheme.typography.titleMedium)
                    Text(host, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                (error ?: pageError)?.let {
                    Text(it, Modifier.padding(horizontal = 14.dp, vertical = 6.dp),
                        color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
                }
                AndroidView(
                    modifier = Modifier.fillMaxWidth().weight(1f),
                    factory = { context ->
                        WebView(context).also { web ->
                            web.settings.apply {
                                javaScriptEnabled = true
                                domStorageEnabled = true
                                allowFileAccess = false
                                allowContentAccess = false
                                mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                            }
                            cookies.setAcceptThirdPartyCookies(web, false)
                            web.webViewClient = object : WebViewClient() {
                                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                                    val allowed = httpsEndpoint(request.url.toString()) != null
                                    if (!allowed && request.isForMainFrame) {
                                        pageError = "The sign-in page tried to open a non-HTTPS address."
                                    }
                                    return !allowed
                                }

                                override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
                                    val endpoint = httpsEndpoint(url)
                                    if (endpoint == null) {
                                        view.stopLoading()
                                        return
                                    }
                                    host = endpoint.host
                                    webPage = null
                                    pageError = null
                                }

                                override fun onPageFinished(view: WebView, url: String) {
                                    webPage = url
                                    checkCookie(false)
                                }

                                override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                                    if (request.isForMainFrame) pageError = "Could not load the sign-in page."
                                }
                            }
                            cookies.removeAllCookies {
                                web.post { if (active.get()) web.loadUrl(start.toString()) }
                            }
                        }
                    },
                    onRelease = { web ->
                        active.set(false)
                        web.stopLoading()
                        web.destroy()
                        cookies.removeAllCookies(null)
                        WebStorage.getInstance().deleteAllData()
                    },
                )
                Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp),
                    horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
                    TextButton(onClick = close, enabled = !checking) { Text("Cancel") }
                    TextButton(onClick = { checkCookie(true) }, enabled = !checking && webPage != null) {
                        Text(if (checking) "Checking…" else "Check sign-in")
                    }
                }
            }
        }
    }
}
