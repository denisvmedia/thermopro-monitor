package uk.vojt.denis.thermopro.monitor

import androidx.annotation.DrawableRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.json.JSONObject

private val webWarm = Color(0xffff8a4c)
private val webCool = Color(0xff5cc8ff)
private val webGood = Color(0xff6fe0b0)

@Composable
internal fun DashboardStats(tiles: List<JSONObject>) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val columns = if (maxWidth >= 630.dp) 4 else 2
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            tiles.chunked(columns).forEach { row ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    row.forEach { tile ->
                        Row(
                            Modifier.weight(1f).clip(RoundedCornerShape(14.dp))
                                .background(MaterialTheme.colorScheme.surface).padding(10.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            val color = when (tile.optString("color")) {
                                "var(--warm)" -> webWarm
                                "var(--cool)" -> webCool
                                "var(--ok)" -> webGood
                                "var(--warn)" -> Color(0xffffcf5a)
                                "var(--bad)" -> Color(0xffff5d6c)
                                else -> Color(0xff8ea3bd)
                            }
                            Box(Modifier.size(33.dp).clip(RoundedCornerShape(9.dp))
                                .background(sceneColor(tile.optString("background"))), contentAlignment = Alignment.Center) {
                                Icon(painterResource(statIcon(tile.optString("icon"))), contentDescription = null,
                                    tint = color, modifier = Modifier.size(18.dp))
                            }
                            Column {
                                Text(tile.optString("value"), style = MaterialTheme.typography.titleMedium,
                                    fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(tile.optString("label"), style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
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
    "i-ac" -> R.drawable.ic_dashboard_air_conditioner
    "i-bat" -> R.drawable.ic_dashboard_battery
    else -> R.drawable.ic_dashboard_signal
}

@Composable
internal fun MapLayerControl(layer: String, onSelected: (String) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp))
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
internal fun SensorMetrics(panel: JSONObject, fahrenheit: Boolean) {
    val percent = panel.optString("humidity", "–")
    val humidity = percent.removeSuffix("%").toIntOrNull()
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        MetricCard("Temperature", R.drawable.ic_dashboard_temperature, Modifier.weight(1f).fillMaxHeight()) {
            val reading = panel.optString("temperature", "–")
            val unit = if (fahrenheit) "°F" else "°C"
            Text(if (reading == "–") reading else "$reading$unit", style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold, maxLines = 1)
            panel.optJSONObject("delta")?.optString("text")?.takeIf(String::isNotBlank)?.let {
                Text(it, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        MetricCard("Humidity", R.drawable.ic_dashboard_humidity, Modifier.weight(1f).fillMaxHeight()) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                if (humidity != null) {
                    val accent = if (humidity in 40..60) MaterialTheme.colorScheme.secondary else MaterialTheme.colorScheme.primary
                    val track = MaterialTheme.colorScheme.outlineVariant
                    Canvas(Modifier.size(23.dp)) {
                        val stroke = Stroke(width = 3.dp.toPx(), cap = StrokeCap.Round)
                        val inset = stroke.width / 2
                        val diameter = androidx.compose.ui.geometry.Size(size.width - 2 * inset, size.height - 2 * inset)
                        drawArc(track, -90f, 360f, false, Offset(inset, inset), diameter, style = stroke)
                        drawArc(accent, -90f, 3.6f * humidity.coerceIn(0, 100), false,
                            Offset(inset, inset), diameter, style = stroke)
                    }
                }
                Text(percent, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, maxLines = 1)
            }
        }
    }
    val metrics = listOf(
        Triple("Battery", R.drawable.ic_dashboard_battery,
            if (panel.isNull("battery")) "–" else "${panel.optInt("battery")}%"),
        Triple("Signal", R.drawable.ic_dashboard_signal,
            if (panel.isNull("rssi")) "–" else "${panel.optInt("rssi")} dBm"),
        Triple("Dew point", R.drawable.ic_dashboard_humidity, panel.optString("dew_point", "–")),
        Triple("Water in air", R.drawable.ic_dashboard_humidity, panel.optString("water", "–")),
    )
    metrics.chunked(2).forEach { row ->
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            row.forEach { (label, icon, value) ->
                MetricCard(label, icon, Modifier.weight(1f)) {
                    Text(value, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Bold)
                }
            }
        }
    }
}

@Composable
private fun MetricCard(
    label: String, @DrawableRes icon: Int, modifier: Modifier, content: @Composable () -> Unit,
) {
    Column(modifier.clip(RoundedCornerShape(14.dp)).background(MaterialTheme.colorScheme.surfaceContainer).padding(9.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            val ink = MaterialTheme.colorScheme.onSurfaceVariant
            Icon(painterResource(icon), contentDescription = null, modifier = Modifier.size(14.dp), tint = ink)
            Text(label, color = ink, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        content()
    }
}
