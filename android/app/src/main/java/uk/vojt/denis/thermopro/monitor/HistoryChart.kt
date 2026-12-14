package uk.vojt.denis.thermopro.monitor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculateCentroidSize
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DateRangePicker
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDateRangePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import java.time.ZoneId
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.roundToLong
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import org.json.JSONObject

private val warm = Color(0xffe7793d)
private val humid = Color(0xff429fdd)
private val water = Color(0xff05a886)
private val ranges = linkedMapOf(
    "21600" to "6 hours", "43200" to "12 hours", "86400" to "1 day", "604800" to "7 days",
    "2592000" to "30 days", "7776000" to "3 months", "15552000" to "6 months",
    "31536000" to "1 year", "all" to "All time",
)

private class HistoryPlot(private val data: JSONObject) {
    val span = HistorySpan(data.getLong("from"), data.getLong("to"))
    val temperature = data.optJSONArray("temperature").numbers()
    val humidity = data.optJSONArray("humidity").numbers()
    val grams = data.optJSONArray("grams").numbers()
    val temperatureLine = data.optJSONArray("temperature_line").numbers()
    val humidityLine = data.optJSONArray("humidity_line").numbers()
    val waterLine = data.optJSONArray("water_line").numbers()
    val temperatureLow = data.optDouble("lo")
    val temperatureHigh = data.optDouble("hi")
    val humidityLow = data.optDouble("hl")
    val humidityHigh = data.optDouble("hh")
    val waterRange = data.optString("water_range")

    fun slot(at: Long): Int? {
        if (at !in span.from..span.to || temperature.isEmpty()) return null
        return (span.fraction(at.toDouble()) * temperature.lastIndex).roundToInt()
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
internal fun HistoryChart(
    sensor: String, name: String, fahrenheit: Boolean, range: String, onRange: (String) -> Unit,
    load: suspend (String, HistorySpan) -> JSONObject?,
) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    var datePicker by rememberSaveable { mutableStateOf(false) }
    var dateStart by rememberSaveable { mutableStateOf<Long?>(null) }
    var dateEnd by rememberSaveable { mutableStateOf<Long?>(null) }
    var zoomStart by rememberSaveable(range) { mutableStateOf<Long?>(null) }
    var zoomEnd by rememberSaveable(range) { mutableStateOf<Long?>(null) }
    var cursor by rememberSaveable { mutableStateOf<Long?>(null) }
    var preview by remember { mutableStateOf<HistorySpan?>(null) }
    var data by remember(sensor) { mutableStateOf<HistoryPlot?>(null) }
    var restingSpan by remember(sensor) { mutableStateOf<HistorySpan?>(null) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }
    var retry by remember { mutableStateOf(0) }
    val dates = span(dateStart, dateEnd)
    val zoom = span(zoomStart, zoomEnd)

    fun resetZoom() {
        zoomStart = null
        zoomEnd = null
        preview = null
    }

    LaunchedEffect(sensor, range, dates, zoom, retry) {
        do {
            val now = nowSeconds()
            val requested = zoom ?: dates ?: HistorySpan(range.toLongOrNull()?.let { now - it } ?: 0L, now)
            if (data == null) loading = true
            error = null
            try {
                data = load(sensor, requested)?.let(::HistoryPlot)
                restingSpan = when {
                    zoom != null || dates != null -> requested
                    range == "all" -> data?.span
                    else -> requested
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                error = "Could not load history."
            } finally {
                loading = false
            }
            if (zoom == null && dates == null) delay(10_000)
        } while (zoom == null && dates == null)
    }

    val visible = preview ?: zoom ?: dates ?: restingSpan
    val changeWindow: (HistorySpan) -> Unit = {
        preview = null
        zoomStart = it.from
        zoomEnd = it.to
    }
    val content: @Composable (Dp) -> Unit = { height ->
        FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Box {
                OutlinedButton(onClick = { menu = true }) { Text(if (dates != null) "Custom dates" else (ranges[range] ?: "1 day")) }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    ranges.forEach { (seconds, label) ->
                        DropdownMenuItem(text = { Text(label) }, onClick = {
                            menu = false
                            dateStart = null
                            dateEnd = null
                            cursor = null
                            resetZoom()
                            onRange(seconds)
                        })
                    }
                    DropdownMenuItem(text = { Text("Choose dates…") }, onClick = {
                        menu = false
                        datePicker = true
                    })
                }
            }
            if (!expanded) TextButton(onClick = { menu = false; expanded = true }) { Text("Open chart") }
        }
        if (visible != null && (!loading || data != null)) {
            Plot(data, visible, cursor, height, fahrenheit, { preview = it }, changeWindow) { cursor = it }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                TextButton(onClick = { changeWindow(visible.transform(.5, 0.0, 2.0, historyBounds())) },
                    enabled = visible.length > 600) { Text("Zoom in") }
                TextButton(onClick = { changeWindow(visible.transform(.5, 0.0, .5, historyBounds())) },
                    enabled = zoom != null) { Text("Zoom out") }
                if (zoom != null) TextButton(onClick = ::resetZoom) { Text("Reset zoom") }
            }
        }
        if (loading) Text("Loading history…")
        if (!loading && data == null && error == null) Text("No readings in this range")
        if (error != null) {
            Text(error.orEmpty(), color = MaterialTheme.colorScheme.error)
            TextButton(onClick = { retry++ }) { Text("Retry") }
        }
    }

    Text("History", style = MaterialTheme.typography.titleMedium)
    if (expanded) {
        Dialog(
            onDismissRequest = { menu = false; expanded = false },
            properties = DialogProperties(usePlatformDefaultWidth = false),
        ) {
            Surface(Modifier.fillMaxSize()) {
                BoxWithConstraints(Modifier.fillMaxSize()) {
                    val height = (maxHeight - 230.dp).coerceIn(170.dp, 650.dp)
                    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween) {
                            Text("$name history", style = MaterialTheme.typography.titleLarge)
                            TextButton(onClick = { menu = false; expanded = false }) { Text("Done") }
                        }
                        content(height)
                    }
                }
            }
        }
    } else {
        content(170.dp)
    }

    if (datePicker) {
        val state = rememberDateRangePickerState()
        val selected = state.selectedStartDateMillis?.let { start ->
            state.selectedEndDateMillis?.let { end -> historyDates(start, end, ZoneId.systemDefault(), nowSeconds()) }
        }
        DatePickerDialog(
            onDismissRequest = { datePicker = false },
            confirmButton = {
                TextButton(enabled = selected != null, onClick = {
                    selected?.let { dateStart = it.from; dateEnd = it.to }
                    cursor = null
                    resetZoom()
                    datePicker = false
                }) { Text("Show dates") }
            },
            dismissButton = { TextButton(onClick = { datePicker = false }) { Text("Cancel") } },
        ) {
            DateRangePicker(state = state, modifier = Modifier.fillMaxWidth().height(440.dp))
        }
    }
}

private fun span(from: Long?, to: Long?): HistorySpan? =
    if (from != null && to != null && from < to) HistorySpan(from, to) else null

private fun nowSeconds(): Long = System.currentTimeMillis() / 1000 + 1

private fun historyBounds() = HistorySpan(0, nowSeconds())

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Plot(
    data: HistoryPlot?, visible: HistorySpan, cursor: Long?, height: Dp, fahrenheit: Boolean,
    preview: (HistorySpan) -> Unit, commit: (HistorySpan) -> Unit, inspect: (Long) -> Unit,
) {
    val state by rememberUpdatedState(visible)
    val onPreview by rememberUpdatedState(preview)
    val onCommit by rememberUpdatedState(commit)
    val onInspect by rememberUpdatedState(inspect)
    val guide = MaterialTheme.colorScheme.outlineVariant
    val cursorColor = MaterialTheme.colorScheme.onSurfaceVariant
    Canvas(
        Modifier.fillMaxWidth().height(height)
            .semantics {
                contentDescription = "Temperature and humidity history"
                stateDescription = "${timeText(visible.from.toDouble())} to ${timeText(visible.to.toDouble())}"
                customActions = listOf(-1 to "Earlier on chart", 1 to "Later on chart").map { (direction, label) ->
                    CustomAccessibilityAction(label) {
                        val current = cursor ?: visible.from
                        val step = (visible.length / 20).coerceAtLeast(1)
                        inspect((current + direction * step).coerceIn(visible.from, visible.to))
                        true
                    }
                }
            }
            .pointerInput(Unit) { chartGestures({ state }, { onPreview(it) }, { onCommit(it) }, { onInspect(it) }) },
    ) {
        repeat(5) { line ->
            val y = line * size.height / 4
            drawLine(guide, Offset(0f, y), Offset(size.width, y), strokeWidth = 1.dp.toPx())
        }
        clipRect {
            if (data != null) {
                val left = (visible.fraction(data.span.from.toDouble()) * size.width).toFloat()
                val right = (visible.fraction(data.span.to.toDouble()) * size.width).toFloat()
                drawSeries(data.temperatureLine, data.temperatureLow, data.temperatureHigh, warm, left = left, right = right)
                drawSeries(data.humidityLine, data.humidityLow, data.humidityHigh, humid, left = left, right = right)
                drawSeries(data.waterLine, data.humidityLow, data.humidityHigh, water, dashed = true, left = left, right = right)
            }
            if (cursor != null && cursor in visible.from..visible.to) {
                val x = (visible.fraction(cursor.toDouble()) * size.width).toFloat()
                drawLine(cursorColor, Offset(x, 0f), Offset(x, size.height), strokeWidth = 1.5.dp.toPx())
            }
        }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Text(timeText(visible.from.toDouble()), style = MaterialTheme.typography.labelSmall)
        Text(timeText(visible.to.toDouble()), style = MaterialTheme.typography.labelSmall)
    }
    if (cursor != null && cursor in visible.from..visible.to) {
        Text(timeText(cursor.toDouble()), style = MaterialTheme.typography.labelMedium)
    }
    val slot = cursor?.takeIf { it in visible.from..visible.to }?.let { data?.slot(it) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        val temperature = slot?.let { data?.temperature?.getOrNull(it) }?.let { celsius ->
            if (fahrenheit) reading(celsius * 1.8 + 32, "°F") else reading(celsius, "°C")
        }
        val humidity = slot?.let { data?.humidity?.getOrNull(it) }?.let { reading(it, "%") }
        val grams = slot?.let { data?.grams?.getOrNull(it) }?.let { reading(it, " g/m³") }
        val showingValue = cursor != null && cursor in visible.from..visible.to
        Text(legend("Temperature", temperature, showingValue), color = warm, style = MaterialTheme.typography.labelSmall)
        Text(legend("Humidity", humidity, showingValue), color = humid, style = MaterialTheme.typography.labelSmall)
        Text(legend("Water in air", grams, showingValue), color = water, style = MaterialTheme.typography.labelSmall)
    }
    data?.waterRange?.takeIf(String::isNotBlank)?.let { Text(it, style = MaterialTheme.typography.labelSmall) }
}

private fun reading(value: Double, unit: String) = String.format(Locale.getDefault(), "%.1f%s", value, unit)

private fun legend(label: String, value: String?, showingValue: Boolean) =
    if (showingValue) "$label ${value ?: "–"}" else label

private suspend fun PointerInputScope.chartGestures(
    visible: () -> HistorySpan, preview: (HistorySpan) -> Unit, commit: (HistorySpan) -> Unit,
    inspect: (Long) -> Unit,
) = awaitEachGesture {
    val down = awaitFirstDown(requireUnconsumed = false)
    val original = visible()
    var window = original
    var pan = Offset.Zero
    var zoom = 1f
    var transforming = false
    var canceled = false
    do {
        val event = awaitPointerEvent()
        if (event.changes.any { it.isConsumed }) {
            canceled = true
            break
        }
        if (event.changes.none { it.pressed }) break
        val movement = event.calculatePan()
        val scale = event.calculateZoom()
        pan += movement
        zoom *= scale
        val centroid = event.calculateCentroid(useCurrent = false)
        val width = size.width.coerceAtLeast(1).toDouble()
        val slop = viewConfiguration.touchSlop
        val pinch = abs(zoom - 1f) * event.calculateCentroidSize(useCurrent = false)
        if (!transforming && pinch <= slop && abs(pan.y) > slop && abs(pan.y) > abs(pan.x)) {
            canceled = true
            break
        }
        if (!transforming && (pinch > slop || abs(pan.x) > slop)) {
            transforming = true
            window = window.transform((centroid.x / width).coerceIn(0.0, 1.0), pan.x / width,
                zoom.toDouble(), historyBounds())
        } else if (transforming) {
            window = window.transform((centroid.x / width).coerceIn(0.0, 1.0), movement.x / width,
                scale.toDouble(), historyBounds())
        }
        if (transforming) {
            preview(window)
            event.changes.filter { it.positionChanged() }.forEach { it.consume() }
        }
    } while (true)
    if (transforming) commit(window)
    else if (!canceled) {
        val fraction = (down.position.x / size.width.coerceAtLeast(1)).toDouble().coerceIn(0.0, 1.0)
        inspect(original.at(fraction).roundToLong())
    }
}
