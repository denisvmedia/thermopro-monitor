package uk.vojt.denis.thermopro.monitor

import androidx.annotation.DrawableRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject

private val webWarm = Color(0xffff8a4c)
private val webCool = Color(0xff5cc8ff)
private val webGood = Color(0xff6fe0b0)

@Composable
internal fun DashboardStats(
    tiles: List<JSONObject>, serverUnavailable: Boolean, outdoor: JSONObject? = null, openOutdoor: () -> Unit = {},
) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        // Five tiles, with an air monitor, need more room in one row.
        val columns = when {
            maxWidth >= (if (tiles.size > 4) 158 * tiles.size else 630).dp -> maxOf(tiles.size, 4)
            maxWidth >= 630.dp -> 3
            else -> 2
        }
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            tiles.chunked(columns).forEach { row ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    row.forEach { tile ->
                        val weather = outdoor?.takeIf { tile.optString("icon") == "i-cloud" }
                        Row(
                            Modifier.weight(1f).clip(RoundedCornerShape(14.dp))
                                .background(MaterialTheme.colorScheme.surface)
                                .then(if (weather == null) Modifier else Modifier.clickable(
                                    onClickLabel = "Show how it is outside and what to wear", role = Role.Button, onClick = openOutdoor))
                                .padding(horizontal = 12.dp, vertical = 10.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            val icon = tile.optString("icon")
                            val unavailable = serverUnavailable && (icon == "i-signal" || icon == "i-ac")
                            val color = when (if (unavailable) "" else tile.optString("color")) {
                                "var(--warm)" -> webWarm
                                "var(--cool)" -> webCool
                                "var(--ok)" -> webGood
                                "var(--warn)" -> Color(0xffffcf5a)
                                "var(--bad)" -> Color(0xffff5d6c)
                                else -> Color(0xff8ea3bd)
                            }
                            Box(Modifier.size(36.dp).clip(RoundedCornerShape(11.dp))
                                .background(sceneColor(tile.optString("background"))), contentAlignment = Alignment.Center) {
                                Icon(painterResource(statIcon(icon)), contentDescription = null,
                                    tint = color, modifier = Modifier.size(18.dp))
                            }
                            Column(Modifier.weight(1f)) {
                                Text(if (unavailable) "–" else tile.optString("value"), fontSize = 20.sp, lineHeight = 22.sp,
                                    fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                val label = when {
                                    !unavailable -> tile.optString("label")
                                    icon == "i-ac" -> "Air conditioners"
                                    else -> "Live sensors"
                                }
                                Text(label, fontSize = 12.sp, lineHeight = 15.sp,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            weather?.optJSONArray("wear")?.optJSONObject(0)?.let {
                                Icon(painterResource(comfortIcon(it.optString("icon"))), contentDescription = it.optString("title"),
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(16.dp))
                            }
                        }
                    }
                }
            }
        }
    }
}

@DrawableRes
private fun statIcon(icon: String): Int = when (icon) {
    "i-home" -> R.drawable.ic_dashboard_home
    "i-cloud" -> R.drawable.ic_dashboard_cloud
    "i-drop" -> R.drawable.ic_dashboard_humidity
    "i-co2" -> R.drawable.ic_dashboard_co2
    "i-ac" -> R.drawable.ic_dashboard_air_conditioner
    "i-bat" -> R.drawable.ic_dashboard_battery
    else -> R.drawable.ic_dashboard_signal
}

@Composable
internal fun EditPlanButton(open: () -> Unit, enabled: Boolean) {
    IconButton(
        onClick = open,
        enabled = enabled,
        modifier = Modifier.background(MaterialTheme.colorScheme.background, RoundedCornerShape(12.dp)),
    ) {
        Icon(painterResource(R.drawable.ic_dashboard_move), contentDescription = "Edit plan",
            modifier = Modifier.size(19.dp))
    }
}

@Composable
internal fun MapLayerControl(layer: String, onSelected: (String) -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp))
            .background(MaterialTheme.colorScheme.background).padding(3.dp).selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        listOf("t" to "Temperature", "h" to "Humidity").forEach { (id, label) ->
            val selected = id == layer
            val icon = if (id == "t") R.drawable.ic_dashboard_temperature else R.drawable.ic_dashboard_humidity
            val ink = if (selected) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant
            Row(Modifier.weight(1f).clip(RoundedCornerShape(9.dp))
                .background(if (selected) MaterialTheme.colorScheme.surfaceContainer else Color.Transparent)
                .selectable(selected, role = Role.Tab, onClick = { onSelected(id) }).padding(vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp, Alignment.CenterHorizontally)) {
                Icon(painterResource(icon), contentDescription = null, modifier = Modifier.size(17.dp), tint = ink)
                Text(label, color = ink, style = MaterialTheme.typography.labelLarge, maxLines = 1,
                    overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

@Composable
internal fun SensorHeading(panel: JSONObject, modifier: Modifier, serverUnavailable: Boolean) {
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(panel.optString("name", "Thermometer"), Modifier.weight(1f),
            fontSize = 20.sp, fontWeight = FontWeight.SemiBold,
            maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (!panel.isNull("sensor")) {
            val offline = panel.optBoolean("silent")
            val seen = panel.optString("seen")
            val scheme = MaterialTheme.colorScheme
            val dot = if (offline || serverUnavailable) scheme.outline else scheme.secondary
            Box(Modifier.size(8.dp).background(dot, CircleShape))
            val status = when {
                serverUnavailable -> "Last received"
                offline -> "Offline"
                seen.isNotBlank() -> seen
                else -> ""
            }
            Text(listOf(panel.getString("sensor"), status).filter(String::isNotBlank).joinToString(" · "),
                color = scheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
internal fun SensorMetrics(panel: JSONObject, fahrenheit: Boolean, compact: Boolean) {
    val percent = panel.optString("humidity", "–")
    val humidity = percent.removeSuffix("%").toIntOrNull()
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        MetricCard("Temperature", R.drawable.ic_dashboard_temperature, Modifier.weight(1.25f).fillMaxHeight()) {
            val reading = panel.optString("temperature", "–")
            val unit = if (fahrenheit) "°F" else "°C"
            Row(verticalAlignment = Alignment.Bottom) {
                Text(reading, fontSize = 34.sp, lineHeight = 37.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                if (reading != "–") Text(unit, Modifier.padding(bottom = 2.dp), fontSize = 16.sp,
                    fontWeight = FontWeight.SemiBold, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            panel.optJSONObject("delta")?.optString("text")?.takeIf(String::isNotBlank)?.let {
                val direction = if (panel.optJSONObject("delta")?.optBoolean("up") == true) "↗" else "↘"
                Text("$direction $it", style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        MetricCard("Humidity", R.drawable.ic_dashboard_humidity, Modifier.weight(1f).fillMaxHeight()) {
            HumidityGauge(percent, humidity, panel.optString("feel"))
        }
    }
    val metrics = listOf(
        Triple("Battery", R.drawable.ic_dashboard_battery,
            if (panel.isNull("battery")) "–" else "${panel.optInt("battery")}%"),
        Triple("Signal", R.drawable.ic_dashboard_signal,
            if (panel.isNull("rssi")) "–" else "${panel.optInt("rssi")} dBm"),
        Triple("Dew point", R.drawable.ic_dashboard_humidity, panel.optString("dew_point", "–")),
        Triple("Water in air", R.drawable.ic_dashboard_humidity, panel.optString("water", "–")),
    ) + listOfNotNull(panel.optJSONObject("co2")?.let {
        Triple("CO₂", R.drawable.ic_dashboard_cloud, "${it.optString("text")}, ${it.optString("feel")}")
    })
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val inline = compact && maxWidth >= 350.dp && LocalDensity.current.fontScale <= 1.15f
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            metrics.chunked(2).forEach { row ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    row.forEach { (label, icon, value) ->
                        val colors = MaterialTheme.colorScheme
                        val ink = when (label) {
                            "Battery" -> if (panel.optDouble("battery") <= 1) colors.error else colors.secondary
                            "Signal" -> colors.primary
                            "Water in air" -> colors.secondary
                            "CO₂" -> when (panel.optJSONObject("co2")?.optString("feel")) {
                                "fresh" -> colors.secondary
                                "bad" -> colors.error
                                else -> colors.tertiary
                            }
                            else -> colors.onSurface
                        }
                        MetricCard(label, null, Modifier.weight(1f), inline = inline) {
                            CompositionLocalProvider(LocalContentColor provides ink) {
                                Row(verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                    Icon(painterResource(icon), contentDescription = null, modifier = Modifier.size(16.dp))
                                    Text(value, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Bold)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun HumidityGauge(percent: String, humidity: Int?, feel: String) {
    val theme = MaterialTheme.colorScheme
    val progress = if (humidity != null && humidity in 40..60) theme.secondary else Color(0xffffcf5a)
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
        Box(Modifier.size(72.dp), contentAlignment = Alignment.Center) {
            Canvas(Modifier.matchParentSize()) {
                val stroke = Stroke(width = 6.dp.toPx(), cap = StrokeCap.Round)
                val inset = Offset(stroke.width / 2, stroke.width / 2)
                val diameter = Size(size.width - stroke.width, size.height - stroke.width)
                drawArc(theme.outlineVariant, -90f, 360f, false, inset, diameter, style = stroke)
                drawArc(theme.secondary.copy(alpha = .3f), 54f, 72f, false, inset, diameter, style = stroke)
                if (humidity != null && humidity > 0) {
                    drawArc(progress, -90f, 3.6f * humidity.coerceAtMost(100), false, inset, diameter, style = stroke)
                }
            }
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(percent, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, maxLines = 1)
                if (feel.isNotBlank()) Text(feel, style = MaterialTheme.typography.labelSmall,
                    color = theme.onSurfaceVariant, maxLines = 1)
            }
        }
    }
}

@Composable
private fun MetricCard(
    label: String, @DrawableRes icon: Int?, modifier: Modifier, inline: Boolean = false,
    content: @Composable () -> Unit,
) {
    val card = modifier.clip(RoundedCornerShape(14.dp))
        .background(MaterialTheme.colorScheme.surfaceContainer).padding(9.dp)
    val caption: @Composable (Modifier) -> Unit = { labelModifier ->
        Row(labelModifier, verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            val ink = MaterialTheme.colorScheme.onSurfaceVariant
            icon?.let { Icon(painterResource(it), contentDescription = null, modifier = Modifier.size(14.dp), tint = ink) }
            Text(label, color = ink, style = MaterialTheme.typography.labelSmall, maxLines = 1,
                overflow = TextOverflow.Ellipsis)
        }
    }
    if (inline) {
        Row(card, verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            caption(Modifier.weight(1f))
            content()
        }
    } else {
        Column(card, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            caption(Modifier)
            content()
        }
    }
}
