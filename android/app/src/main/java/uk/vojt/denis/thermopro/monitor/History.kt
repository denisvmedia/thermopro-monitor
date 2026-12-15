package uk.vojt.denis.thermopro.monitor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject

private val warm = Color(0xffe7793d)
private val humid = Color(0xff429fdd)
private val water = Color(0xff05a886)
private val ranges = linkedMapOf(
    "21600" to "6 hours", "43200" to "12 hours", "86400" to "1 day",
    "604800" to "7 days", "2592000" to "30 days", "all" to "All time",
)

@Composable
internal fun HistoryChart(chart: JSONObject?, range: String, onRange: (String) -> Unit) {
    var menu by remember { mutableStateOf(false) }
    var cursor by rememberSaveable(range) { mutableStateOf<Int?>(null) }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween) {
        Text("History", style = MaterialTheme.typography.titleMedium)
        androidx.compose.foundation.layout.Box {
            OutlinedButton(onClick = { menu = true }) { Text(ranges[range] ?: "1 day") }
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                ranges.forEach { (seconds, label) ->
                    DropdownMenuItem(text = { Text(label) }, onClick = { menu = false; onRange(seconds) })
                }
            }
        }
    }
    val temperature = chart?.optJSONArray("temperature_line").numbers()
    val humidity = chart?.optJSONArray("humidity_line").numbers()
    val moisture = chart?.optJSONArray("water_line").numbers()
    if (chart == null || (temperature.none { it != null } && humidity.none { it != null })) {
        Text("No readings in this range", modifier = Modifier.padding(vertical = 14.dp),
            color = MaterialTheme.colorScheme.onSurfaceVariant)
        return
    }

    val divider = MaterialTheme.colorScheme.outlineVariant
    val current = cursor?.coerceIn(0, temperature.lastIndex.coerceAtLeast(0))
    Canvas(
        Modifier.fillMaxWidth().height(170.dp)
            .semantics { contentDescription = "Temperature and humidity history" }
            .pointerInput(temperature.size, range) {
                detectTapGestures { point ->
                    cursor = ((point.x / size.width) * temperature.lastIndex).roundToInt()
                        .coerceIn(0, temperature.lastIndex)
                }
            },
    ) {
        repeat(5) { line ->
            val y = line * size.height / 4
            drawLine(divider, Offset(0f, y), Offset(size.width, y), strokeWidth = 1.dp.toPx())
        }
        drawSeries(temperature, chart.optDouble("lo"), chart.optDouble("hi"), warm)
        drawSeries(humidity, chart.optDouble("hl"), chart.optDouble("hh"), humid)
        drawSeries(moisture, chart.optDouble("hl"), chart.optDouble("hh"), water, dashed = true)
        if (current != null) {
            val x = current * size.width / temperature.lastIndex.coerceAtLeast(1)
            drawLine(divider, Offset(x, 0f), Offset(x, size.height), strokeWidth = 2.dp.toPx())
        }
    }
    val label = current?.let { index ->
        val fraction = index.toDouble() / temperature.lastIndex.coerceAtLeast(1)
        timeText(chart.optDouble("from") * (1 - fraction) + chart.optDouble("to") * fraction)
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Text(label ?: timeText(chart.optDouble("from")), style = MaterialTheme.typography.labelSmall)
        Text(timeText(chart.optDouble("to")), style = MaterialTheme.typography.labelSmall)
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text("Temperature", color = warm, style = MaterialTheme.typography.labelSmall)
        Text("Humidity", color = humid, style = MaterialTheme.typography.labelSmall)
        Text("Water in air", color = water, style = MaterialTheme.typography.labelSmall)
    }
    val waterRange = chart.optString("water_range").takeIf { it.isNotBlank() }
    if (waterRange != null) Text(waterRange, style = MaterialTheme.typography.labelSmall)
}

internal val historyRanges = linkedMapOf(
    "21600" to "6 hours", "43200" to "12 hours", "86400" to "1 day", "604800" to "7 days",
    "2592000" to "30 days", "7776000" to "3 months", "15552000" to "6 months",
    "31536000" to "1 year", "all" to "All time",
)

@Composable
internal fun Timeline(
    timeline: JSONObject, legend: JSONObject?, index: Int?, range: String,
    onIndex: (Int?) -> Unit, onRange: (String) -> Unit,
) {
    val n = timeline.optInt("n")
    val series = timeline.optJSONArray("series").numbers()
    val hasReadings = n >= 2 && series.any { it != null }
    val selected = (index ?: n - 1).coerceIn(0, (n - 1).coerceAtLeast(0))
    var slider by remember(selected) { mutableFloatStateOf(selected.toFloat()) }
    var playing by rememberSaveable(range) { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    LaunchedEffect(playing, selected, n, hasReadings) {
        if (playing && hasReadings) {
            delay(550)
            if (selected < n - 1) onIndex(selected + 1)
            else {
                playing = false
                onIndex(null)
            }
        }
    }
    val periodPicker: @Composable () -> Unit = {
        Box {
            TextButton(
                onClick = { menu = true },
                modifier = Modifier.background(MaterialTheme.colorScheme.surfaceContainer, RoundedCornerShape(9.dp))
                    .semantics { contentDescription = "Timeline period" },
            ) {
                Text(historyRanges[range] ?: "1 day", style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurface)
            }
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                historyRanges.forEach { (seconds, label) ->
                    DropdownMenuItem(text = { Text(label) }, onClick = {
                        menu = false
                        playing = false
                        onRange(seconds)
                    })
                }
            }
        }
    }
    if (!hasReadings) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("No readings in this period", style = MaterialTheme.typography.labelMedium, modifier = Modifier.weight(1f))
            periodPicker()
        }
        return
    }
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val from = timeline.optDouble("from")
    val step = timeline.optDouble("step")
    val duration = n * step
    val live = slider == (n - 1).toFloat()
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        IconButton(onClick = {
            if (!playing && selected == n - 1) onIndex(0)
            playing = !playing
        }, modifier = Modifier.background(MaterialTheme.colorScheme.surfaceContainer, CircleShape)) {
            val icon = if (playing) R.drawable.ic_dashboard_pause else R.drawable.ic_dashboard_play
            Icon(painterResource(icon), contentDescription = if (playing) "Pause replay" else "Play history",
                modifier = Modifier.size(18.dp))
        }
        periodPicker()
        Column(Modifier.weight(1f)) {
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val badgeWidth = if (live) 34.dp else if (duration > 172800) 108.dp else 52.dp
                val trackWidth = maxWidth
                val x = (trackWidth * ((slider + .5f) / n) - badgeWidth / 2)
                    .coerceIn(0.dp, (trackWidth - badgeWidth).coerceAtLeast(0.dp))
                Text(
                    if (live) "now" else if (duration > 172800) timeText(from + slider * step)
                        else timelineClock(from + slider * step),
                    Modifier.offset(x = x).width(badgeWidth.coerceAtMost(trackWidth))
                        .background(MaterialTheme.colorScheme.onSurface, RoundedCornerShape(6.dp))
                        .padding(vertical = 1.dp),
                    color = MaterialTheme.colorScheme.surface, style = MaterialTheme.typography.labelSmall,
                    textAlign = TextAlign.Center, maxLines = 1,
                )
                val colors = remember(legend) { legendStops(legend) }
                val scaleFrom = legend?.optString("min")?.trimEnd('°', '%')?.toDoubleOrNull()
                val scaleTo = legend?.optString("max")?.trimEnd('°', '%')?.toDoubleOrNull()
                Box(Modifier.padding(top = 18.dp)) {
                    TimelineBars(
                        timeline, series, slider, colors, scaleFrom, scaleTo,
                        onPreview = { playing = false; slider = it },
                        onCommit = { onIndex(slider.roundToInt().takeIf { it < n - 1 }) },
                        onCancel = { slider = selected.toFloat() },
                    )
                }
            }
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween) {
                val start = if (range == "all") timelineDay(from) else timeAgo(duration)
                val halfway = if (range == "all") timelineDay(from + duration / 2) else timeAgo(duration / 2)
                Text(start, style = MaterialTheme.typography.labelSmall, color = muted)
                if (range != "all" && duration.isFinite() && duration < 172800) {
                    Text(halfway, style = MaterialTheme.typography.labelSmall, color = muted)
                }
                Text("Now", Modifier.clickable(enabled = !live || index != null, role = Role.Button) {
                    playing = false
                    onIndex(null)
                }.padding(3.dp), style = MaterialTheme.typography.labelSmall,
                    color = if (live) muted else MaterialTheme.colorScheme.primary)
            }
        }
    }
}

@Composable
private fun TimelineBars(
    timeline: JSONObject, series: List<Double?>, position: Float, colors: List<Pair<Float, Color>>,
    scaleFrom: Double?, scaleTo: Double?, onPreview: (Float) -> Unit, onCommit: () -> Unit, onCancel: () -> Unit,
) {
    val last = (timeline.optInt("n") - 1).toFloat()
    val low = timeline.optDouble("lo")
    val span = (timeline.optDouble("hi") - low).takeIf { it.isFinite() && it > 0 } ?: 1.0
    val ink = MaterialTheme.colorScheme.primary
    val marker = MaterialTheme.colorScheme.onSurface
    val preview by rememberUpdatedState(onPreview)
    val commit by rememberUpdatedState(onCommit)
    val cancel by rememberUpdatedState(onCancel)
    fun at(x: Float, width: Int) = (x / width.coerceAtLeast(1) * last).coerceIn(0f, last)
    Canvas(Modifier.fillMaxWidth().height(38.dp)
        .semantics {
            contentDescription = "Floor plan history time"
            progressBarRangeInfo = ProgressBarRangeInfo(position, 0f..last, steps = (last.toInt() - 1).coerceAtLeast(0))
            setProgress { value ->
                preview(value.coerceIn(0f, last))
                commit()
                true
            }
        }
        .pointerInput(last) {
            detectTapGestures { point -> preview(at(point.x, size.width)); commit() }
        }
        .pointerInput(last) {
            detectHorizontalDragGestures(
                onDragStart = { preview(at(it.x, size.width)) }, onDragEnd = { commit() }, onDragCancel = { cancel() },
            ) { change, _ -> preview(at(change.position.x, size.width)) }
        }) {
        val step = size.width / (last + 1)
        val barWidth = (step * .82f).coerceAtLeast(.5f)
        series.forEachIndexed { index, value ->
            if (value != null) {
                val level = ((value - low) / span).takeIf(Double::isFinite)?.coerceIn(0.0, 1.0) ?: 0.0
                val height = size.height * (.13f + .78f * level.toFloat())
                val fraction = if (scaleFrom != null && scaleTo != null && scaleTo > scaleFrom)
                    ((value - scaleFrom) / (scaleTo - scaleFrom)).toFloat().coerceIn(0f, 1f) else null
                val color = fraction?.let { colorAt(colors, it) } ?: ink
                drawRoundRect(color.copy(alpha = if (index <= position) .87f else .32f),
                    Offset(step * index, size.height - height), Size(barWidth, height), CornerRadius(1.dp.toPx()))
            }
        }
        val x = (position + .5f) * step
        drawLine(marker, Offset(x, 0f), Offset(x, size.height), 1.dp.toPx())
    }
}

private fun colorAt(stops: List<Pair<Float, Color>>, position: Float): Color? {
    val next = stops.indexOfFirst { it.first >= position }
    if (next < 0) return stops.lastOrNull()?.second
    if (next == 0) return stops[next].second
    val (left, from) = stops[next - 1]
    val (right, to) = stops[next]
    return lerp(from, to, if (right > left) (position - left) / (right - left) else 0f)
}

internal fun JSONArray?.numbers(): List<Double?> = if (this == null) emptyList() else
    (0 until length()).map { optDouble(it).takeIf(Double::isFinite) }

internal fun DrawScope.drawSeries(
    values: List<Double?>, lo: Double, hi: Double, color: Color, dashed: Boolean = false,
    left: Float = 0f, right: Float = size.width,
) {
    if (!lo.isFinite() || !hi.isFinite()) return
    val denominator = (hi - lo).takeIf { it > 0 } ?: 1.0
    val path = Path()
    var previous = false
    val step = (right - left) / values.lastIndex.coerceAtLeast(1)
    values.forEachIndexed { index, value ->
        if (value == null) previous = false else {
            val x = left + index * step
            val y = size.height * (1 - ((value - lo) / denominator).coerceIn(0.0, 1.0)).toFloat()
            if (previous) path.lineTo(x, y)
            else {
                path.moveTo(x, y)
                if (values.getOrNull(index + 1) == null) drawCircle(color, 2.dp.toPx(), Offset(x, y))
            }
            previous = true
        }
    }
    drawPath(path, color, style = Stroke(
        width = 2.dp.toPx(),
        pathEffect = if (dashed) PathEffect.dashPathEffect(floatArrayOf(7.dp.toPx(), 5.dp.toPx())) else null,
    ))
}

private val timelineDate = DateTimeFormatter.ofPattern("MMM d, HH:mm")

internal fun timeText(seconds: Double): String = if (seconds.isFinite() && seconds > 0)
    Instant.ofEpochSecond(seconds.toLong()).atZone(ZoneId.systemDefault()).format(timelineDate) else "–"

private val axisDay = DateTimeFormatter.ofPattern("MMM d")
private val axisClock = DateTimeFormatter.ofPattern("HH:mm")

private fun timelineDay(seconds: Double): String = if (seconds.isFinite() && seconds > 0)
    Instant.ofEpochSecond(seconds.toLong()).atZone(ZoneId.systemDefault()).format(axisDay) else "–"

private fun timelineClock(seconds: Double): String = if (seconds.isFinite() && seconds > 0)
    Instant.ofEpochSecond(seconds.toLong()).atZone(ZoneId.systemDefault()).format(axisClock) else "–"

private fun timeAgo(seconds: Double): String = when {
    !seconds.isFinite() -> "–"
    seconds >= 172800 -> "${(seconds / 86400).roundToInt()} days ago"
    else -> "${(seconds / 3600).roundToInt()} h ago"
}
