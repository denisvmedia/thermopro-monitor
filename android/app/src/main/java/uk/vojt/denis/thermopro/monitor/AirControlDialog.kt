package uk.vojt.denis.thermopro.monitor

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import java.text.NumberFormat

private const val MIN_SETPOINT = 5.0
private const val MAX_SETPOINT = 30.0

private fun temperature(celsius: Double, fahrenheit: Boolean): String {
    val value = if (fahrenheit) celsius * 9 / 5 + 32 else celsius
    val formatted = NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 }.format(value)
    return "$formatted°${if (fahrenheit) "F" else "C"}"
}

@Composable
internal fun AirUnitLink(unit: AirConditioner, fahrenheit: Boolean, open: (String) -> Unit) {
    TextButton(onClick = { open(unit.name) }) {
        Icon(painterResource(R.drawable.ic_dashboard_air_conditioner), contentDescription = null)
        Spacer(Modifier.width(8.dp))
        Column {
            Text("${unit.name} air conditioner")
            val status = when {
                unit.awaitingConfirmation -> "Waiting for the unit to confirm"
                !unit.on -> "Off"
                else -> listOfNotNull(airModes[unit.mode], unit.temperature?.let { temperature(it, fahrenheit) })
                    .joinToString(" · ").ifEmpty { "On" }
            }
            Text(status, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun AirControlDialog(
    unit: AirConditioner, controls: AirControls, address: String, fahrenheit: Boolean,
    ready: Boolean, busy: AirOperation?, error: String?, serverUnavailable: Boolean, change: (String, Any) -> Unit,
    signIn: () -> Unit, signOut: () -> Unit, close: () -> Unit,
) {
    val enabled = controls.canChange && ready && busy == null && !serverUnavailable
    val target = unit.temperature ?: 22.0
    val signInAvailable = httpsEndpoint(address) != null && controls.signInPage?.let(::httpsEndpoint) != null
    AlertDialog(
        onDismissRequest = close,
        title = { Text("${unit.name} air conditioner") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                if (serverUnavailable) Text("Server readings unavailable. Showing the last received settings.")
                else if (!controls.connected) Text("The air conditioner service is offline.")
                when {
                    controls.requiresSignIn && !controls.signedIn -> {
                        if (signInAvailable) {
                            TextButton(onClick = signIn, enabled = ready && busy == null && !serverUnavailable) {
                                Text("Sign in to change")
                            }
                        } else {
                            Text("An HTTPS server and sign-in page are required to sign in.")
                        }
                    }
                    controls.requiresSignIn && controls.signedIn -> {
                        TextButton(onClick = signOut, enabled = ready && busy == null) { Text("Sign out of HeatPlan") }
                    }
                    controls.access != "open" -> Text("This server allows viewing only.")
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(if (unit.on) "On" else "Off", style = MaterialTheme.typography.titleMedium)
                    OutlinedButton(onClick = { change("status", if (unit.on) "OFF" else "ON") }, enabled = enabled) {
                        Text(if (unit.on) "Turn off" else "Turn on")
                    }
                }
                Text("Target temperature", style = MaterialTheme.typography.titleSmall)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically) {
                    OutlinedButton(onClick = { change("temperature", (target - 1).coerceAtLeast(MIN_SETPOINT)) },
                        enabled = enabled && target > MIN_SETPOINT,
                        modifier = Modifier.semantics { contentDescription = "Lower target temperature" }) { Text("−") }
                    Text(temperature(target, fahrenheit), style = MaterialTheme.typography.headlineSmall)
                    OutlinedButton(onClick = { change("temperature", (target + 1).coerceAtMost(MAX_SETPOINT)) },
                        enabled = enabled && target < MAX_SETPOINT,
                        modifier = Modifier.semantics { contentDescription = "Raise target temperature" }) { Text("+") }
                }
                val readings = listOfNotNull(
                    unit.indoorTemperature?.let { "Inside ${temperature(it, fahrenheit)}" },
                    unit.outdoorTemperature?.let { "Outside ${temperature(it, fahrenheit)}" },
                    unit.energyWh?.let {
                        val energy = NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 }.format(it / 1000)
                        "$energy kWh this year"
                    },
                )
                if (readings.isNotEmpty()) Text(readings.joinToString(" · "), style = MaterialTheme.typography.bodySmall)
                if (unit.modes.isNotEmpty()) {
                    Text("Mode", style = MaterialTheme.typography.titleSmall)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        unit.modes.forEach { mode ->
                            FilterChip(
                                selected = unit.mode == mode,
                                onClick = { change("mode", mode) },
                                enabled = enabled && unit.mode != mode,
                                label = { Text(airModes.getValue(mode)) },
                            )
                        }
                    }
                }
                if (unit.fans.isNotEmpty()) {
                    Text("Fan", style = MaterialTheme.typography.titleSmall)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        unit.fans.forEach { fan ->
                            FilterChip(
                                selected = unit.fan == fan,
                                onClick = { change("fan_mode", fan) },
                                enabled = enabled && unit.fan != fan,
                                label = { Text(airFans.getValue(fan)) },
                            )
                        }
                    }
                }
                when {
                    busy == AirOperation.Command -> Text("Sending change…", color = MaterialTheme.colorScheme.secondary)
                    unit.awaitingConfirmation -> Text("Waiting for the unit to confirm", color = MaterialTheme.colorScheme.secondary)
                }
                error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = { TextButton(onClick = close) { Text("Done") } },
    )
}
