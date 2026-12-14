package uk.vojt.denis.thermopro.monitor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject

@Composable
internal fun Timeline(timeline: JSONObject, index: Int?, onIndex: (Int?) -> Unit) {
    val n = timeline.optInt("n")
    val series = timeline.optJSONArray("series").numbers()
    if (n < 2 || series.none { it != null }) return
    val selected = (index ?: n - 1).coerceIn(0, n - 1)
    var slider by remember(selected) { mutableFloatStateOf(selected.toFloat()) }
    var playing by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(playing, selected, n) {
        if (playing) {
            delay(550)
            if (selected < n - 1) onIndex(selected + 1)
            else {
                playing = false
                onIndex(null)
            }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween) {
            Text("Inside average", style = MaterialTheme.typography.titleSmall)
            TextButton(onClick = {
                if (!playing && selected == n - 1) onIndex(0)
                playing = !playing
            }) { Text(if (playing) "Pause" else "Play") }
            TextButton(onClick = { playing = false; onIndex(null) }) { Text("Now") }
        }
        val ink = MaterialTheme.colorScheme.primary
        Canvas(Modifier.fillMaxWidth().height(42.dp)) {
            drawSeries(series, timeline.optDouble("lo"), timeline.optDouble("hi"), ink)
            val x = slider / (n - 1) * size.width
            drawLine(ink.copy(alpha = .7f), Offset(x, 0f), Offset(x, size.height), 1.dp.toPx())
        }
        Slider(
            value = slider, valueRange = 0f..(n - 1).toFloat(),
            onValueChange = { playing = false; slider = it },
            onValueChangeFinished = { onIndex(slider.roundToInt().takeIf { it < n - 1 }) },
            modifier = Modifier.semantics { contentDescription = "Floor plan history time" },
        )
        Text(
            if (index == null && slider == (n - 1).toFloat()) "Live"
            else timeText(timeline.optDouble("from") + slider * timeline.optDouble("step")),
            style = MaterialTheme.typography.labelMedium,
        )
    }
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
