package uk.vojt.denis.thermopro.monitor

import android.content.SharedPreferences
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

private const val WEATHER_URL = "weather_url"
private const val WEATHER_HOME = "weather_home"
private const val WEATHER_GUIDE = "https://github.com/denisvmedia/thermopro-monitor/blob/main/docs/weather.md"

/** The weather service that the person chose. Empty: the app asks no service. */
internal data class WeatherChoice(
    val url: String = "",
    val home: String = "",
    val checking: Boolean = false,
    val error: String? = null,
) {
    companion object {
        fun read(from: SharedPreferences) =
            WeatherChoice(from.getString(WEATHER_URL, "").orEmpty(), from.getString(WEATHER_HOME, "").orEmpty())
    }

    fun write(to: SharedPreferences) = to.edit().putString(WEATHER_URL, url).putString(WEATHER_HOME, home).apply()
}

/**
 * The address and the place are kept only after the person has read the [notice] and the service has
 * answered.
 */
@Composable
internal fun WeatherSettings(
    choice: WeatherChoice, fromServer: Boolean, notice: (String) -> String,
    turnOn: (String, String) -> Unit, turnOff: () -> Unit,
) {
    val uriHandler = LocalUriHandler.current
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Weather", style = MaterialTheme.typography.titleSmall)
        if (fromServer) {
            Text("The server asks the weather service. Its address is in the server’s config file.",
                style = MaterialTheme.typography.bodySmall)
        } else {
            var url by rememberSaveable(choice.url) { mutableStateOf(choice.url) }
            var home by rememberSaveable(choice.home) { mutableStateOf(choice.home) }
            val on = choice.url.isNotEmpty()
            Text("With a weather service HeatPlan shows how it is outside and what to wear. It works without a thermometer too.",
                style = MaterialTheme.typography.bodySmall)
            OutlinedTextField(
                value = url, onValueChange = { url = it }, label = { Text("Service address") },
                placeholder = { Text("https://") }, singleLine = true, enabled = !choice.checking,
                modifier = Modifier.fillMaxWidth(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
            )
            OutlinedTextField(
                value = home, onValueChange = { home = it }, label = { Text("Coordinates of home") },
                placeholder = { Text("59.91, 10.75") }, singleLine = true, enabled = !choice.checking,
                modifier = Modifier.fillMaxWidth(),
            )
            // The person reads it before the button that confirms it.
            if (url.isNotBlank()) Text(notice(url),
                Modifier.fillMaxWidth().border(1.dp, Color(0xffffb020), RoundedCornerShape(12.dp)).padding(12.dp),
                style = MaterialTheme.typography.bodyMedium)
            choice.error?.let {
                Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error)
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (on && url == choice.url && home == choice.home) {
                    Text("On", color = MaterialTheme.colorScheme.secondary)
                } else {
                    Button(onClick = { turnOn(url.trim(), home.trim()) },
                        enabled = !choice.checking && url.isNotBlank() && home.isNotBlank()) {
                        Text(if (choice.checking) "Asking the service…" else "Confirm and turn on")
                    }
                }
                if (on) TextButton(onClick = turnOff, enabled = !choice.checking) { Text("Turn off") }
            }
        }
        TextButton(onClick = { runCatching { uriHandler.openUri(WEATHER_GUIDE) } }) { Text("How to choose a service") }
    }
}
