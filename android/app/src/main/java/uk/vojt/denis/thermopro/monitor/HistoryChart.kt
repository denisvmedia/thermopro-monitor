package uk.vojt.denis.thermopro.monitor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculateCentroidSize
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DateRangePicker
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.style.TextDecoration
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

private val shortRanges = linkedMapOf(
    "21600" to "6h", "43200" to "12h", "86400" to "1d", "604800" to "7d",
    "2592000" to "30d", "7776000" to "3m", "15552000" to "6m", "31536000" to "1y", "all" to "All",
)

private data class ChartColors(val temperature: Color, val humidity: Color, val water: Color, val co2: Color)
private data class ChartVisibility(val temperature: Boolean, val humidity: Boolean, val water: Boolean, val co2: Boolean)

@Composable
private fun chartColors(): ChartColors = if (MaterialTheme.colorScheme.background == dashboardNight.background)
    ChartColors(Color(0xffff8a4c), Color(0xff5cc8ff), Color(0xff6fe0b0), Color(0xffc9a2ff))
else ChartColors(Color(0xffa64a1a), Color(0xff176181), Color(0xff22694f), Color(0xff6b3fa0))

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
    /** Only from an air monitor, on its own scale. */
    val co2 = data.optJSONObject("co2")
    val co2Values = co2?.optJSONArray("values").numbers()
    val co2Line = co2?.optJSONArray("line").numbers()
    val readingTimes = temperature.indices.mapNotNull { slot ->
        if (temperature[slot] == null && humidity.getOrNull(slot) == null && grams.getOrNull(slot) == null) null
        else span.at(slot.toDouble() / temperature.lastIndex.coerceAtLeast(1)).roundToLong()
    }

    fun slot(at: Long): Int? {
        if (at !in span.from..span.to || temperature.isEmpty()) return null
        return (span.fraction(at.toDouble()) * temperature.lastIndex).roundToInt()
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
internal fun HistoryChart(
    sensor: String, name: String, fahrenheit: Boolean, range: String, onRange: (String) -> Unit,
    plotHeight: Dp, load: suspend (String, HistorySpan) -> JSONObject?,
) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    var showTemperature by rememberSaveable { mutableStateOf(true) }
    var showHumidity by rememberSaveable { mutableStateOf(true) }
    var showWater by rememberSaveable { mutableStateOf(true) }
    var showCo2 by rememberSaveable { mutableStateOf(true) }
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
    val colors = chartColors()
    fun changePeriod(seconds: String) {
        dateStart = null
        dateEnd = null
        cursor = null
        resetZoom()
        onRange(seconds)
    }
    val content: @Composable (Dp) -> Unit = { height ->
        val scheme = MaterialTheme.colorScheme
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            HistoryPresets(range.takeIf { dates == null }, ::changePeriod, Modifier.weight(1f, fill = false))
            IconButton(onClick = { datePicker = true }) {
                val ink = if (dates != null) scheme.primary else scheme.onSurfaceVariant
                Icon(painterResource(R.drawable.ic_dashboard_calendar), contentDescription = "Choose history dates",
                    tint = ink, modifier = Modifier.size(18.dp))
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            FlowRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                ChartLegend("Temperature", colors.temperature, showTemperature) { showTemperature = it }
                ChartLegend("Humidity", colors.humidity, showHumidity) { showHumidity = it }
                ChartLegend("Water in air", colors.water, showWater) { showWater = it }
                if (data?.co2 != null) ChartLegend("CO₂", colors.co2, showCo2) { showCo2 = it }
            }
            if (!expanded) IconButton(onClick = { expanded = true }) {
                Icon(painterResource(R.drawable.ic_dashboard_expand), contentDescription = "Open chart",
                    tint = scheme.onSurfaceVariant, modifier = Modifier.size(18.dp))
            }
        }
        if (visible != null && (!loading || data != null)) {
            val series = ChartVisibility(showTemperature, showHumidity, showWater, showCo2)
            Plot(data, visible, cursor, height, fahrenheit, colors, series, { preview = it }, changeWindow) { cursor = it }
            if (expanded || zoom != null) FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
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

    if (expanded) {
        Dialog(
            onDismissRequest = { expanded = false },
            properties = DialogProperties(usePlatformDefaultWidth = false),
        ) {
            Surface(Modifier.fillMaxSize()) {
                BoxWithConstraints(Modifier.fillMaxSize()) {
                    val height = (maxHeight - 255.dp).coerceIn(170.dp, 650.dp)
                    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween) {
                            Text("$name history", style = MaterialTheme.typography.titleLarge)
                            TextButton(onClick = { expanded = false }) { Text("Done") }
                        }
                        content(height)
                    }
                }
            }
        }
    } else {
        Column(Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surfaceContainer, RoundedCornerShape(14.dp))
            .padding(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            content(plotHeight)
        }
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

@Composable
private fun HistoryPresets(active: String?, select: (String) -> Unit, modifier: Modifier) {
    val scheme = MaterialTheme.colorScheme
    val scroll = rememberScrollState()
    val cellWidth = 48.dp
    val cellPixels = with(LocalDensity.current) { cellWidth.roundToPx() }
    LaunchedEffect(active, scroll.maxValue, cellPixels) {
        val index = shortRanges.keys.indexOf(active)
        val overflow = scroll.maxValue
        if (index >= 0 && overflow in 1 until Int.MAX_VALUE) {
            val viewport = cellPixels * shortRanges.size - overflow
            val left = index * cellPixels
            val right = left + cellPixels
            val position = when {
                left < scroll.value -> left
                right > scroll.value + viewport -> right - viewport
                else -> scroll.value
            }
            if (position != scroll.value) scroll.scrollTo(position.coerceIn(0, overflow))
        }
    }
    Row(modifier.clip(RoundedCornerShape(10.dp)).background(scheme.background)
        .padding(2.dp).horizontalScroll(scroll).selectableGroup()) {
        shortRanges.forEach { (seconds, label) ->
            val selected = seconds == active
            Box(Modifier.width(cellWidth).heightIn(min = 48.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(if (selected) scheme.surfaceContainer else Color.Transparent)
                .selectable(selected, role = Role.Tab, onClick = { select(seconds) })
                .semantics { contentDescription = historyRanges.getValue(seconds) }
                .padding(horizontal = 4.dp),
                contentAlignment = Alignment.Center) {
                Text(label, style = MaterialTheme.typography.labelMedium, maxLines = 1,
                    color = if (selected) scheme.onSurface else scheme.onSurfaceVariant)
            }
        }
    }
}

@Composable
private fun ChartLegend(label: String, ink: Color, shown: Boolean, toggle: (Boolean) -> Unit) {
    val color = if (shown) ink else MaterialTheme.colorScheme.onSurfaceVariant
    Row(Modifier.heightIn(min = 48.dp).toggleable(shown, role = Role.Checkbox, onValueChange = toggle)
        .padding(horizontal = 3.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(7.dp).background(color, CircleShape))
        Text(label, color = color, style = MaterialTheme.typography.labelSmall,
            textDecoration = if (shown) TextDecoration.None else TextDecoration.LineThrough)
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
    colors: ChartColors, series: ChartVisibility,
    preview: (HistorySpan) -> Unit, commit: (HistorySpan) -> Unit, inspect: (Long) -> Unit,
) {
    val state by rememberUpdatedState(visible)
    val onPreview by rememberUpdatedState(preview)
    val onCommit by rememberUpdatedState(commit)
    val onInspect by rememberUpdatedState(inspect)
    val guide = MaterialTheme.colorScheme.outlineVariant
    val cursorColor = MaterialTheme.colorScheme.onSurfaceVariant
    val visibleTimes = visible.from..visible.to
    val selectedTime = cursor?.takeIf { it in visibleTimes }
    val readings = remember(data, visible) { data?.readingTimes.orEmpty().filter { it in visibleTimes } }
    // Room above and below the plot for half of an axis label. With CO₂ the
    // labels on the left have two lines.
    val inset = if (data?.co2 != null) 12.dp else 7.dp
    Row(Modifier.fillMaxWidth().height(height), horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        if (data != null) {
            val high = if (fahrenheit) data.temperatureHigh * 1.8 + 32 else data.temperatureHigh
            val low = if (fahrenheit) data.temperatureLow * 1.8 + 32 else data.temperatureLow
            val co2 = data.co2?.takeIf { series.co2 }?.let { co2 ->
                AxisScale(co2.optDouble("hi"), co2.optDouble("lo"), colors.co2) { "${it.roundToInt()}" }
            }
            ChartAxis(Alignment.End, inset,
                listOfNotNull(AxisScale(high, low, colors.temperature) { reading(it, "°") }, co2))
        }
        Canvas(
            Modifier.weight(1f).height(height).padding(vertical = inset)
                .semantics {
                    contentDescription = "Temperature and humidity history"
                    stateDescription = "${timeText(visible.from.toDouble())} to ${timeText(visible.to.toDouble())}"
                    customActions = buildList {
                        val latest = readings.lastOrNull()
                        val previous = selectedTime?.let { time -> readings.lastOrNull { it < time } }
                        val next = selectedTime?.let { time -> readings.firstOrNull { it > time } }
                        val readingActions = listOf(
                            "Latest reading" to latest?.takeUnless { it == selectedTime },
                            "Previous reading" to previous,
                            "Next reading" to next,
                        )
                        for ((label, time) in readingActions) if (time != null) {
                            add(CustomAccessibilityAction(label) {
                                inspect(time)
                                true
                            })
                        }
                        val bounds = historyBounds()
                        val panActions = listOf("Show earlier times" to .75, "Show later times" to -.75)
                        for ((label, pan) in panActions) {
                            val span = visible.transform(.5, pan, 1.0, bounds)
                            if (span != visible) add(CustomAccessibilityAction(label) {
                                commit(span)
                                true
                            })
                        }
                    }
                }
                .pointerInput(Unit) { chartGestures({ state }, { onPreview(it) }, { onCommit(it) }, { onInspect(it) }) },
        ) {
            repeat(5) { line ->
                val y = line * size.height / 4
                drawLine(guide, Offset(0f, y), Offset(size.width, y), strokeWidth = 1.dp.toPx())
                val x = line * size.width / 4
                drawLine(guide, Offset(x, 0f), Offset(x, size.height), strokeWidth = 1.dp.toPx())
            }
            clipRect {
                if (data != null) {
                    val left = (visible.fraction(data.span.from.toDouble()) * size.width).toFloat()
                    val right = (visible.fraction(data.span.to.toDouble()) * size.width).toFloat()
                    if (series.temperature) drawSeries(data.temperatureLine, data.temperatureLow, data.temperatureHigh,
                        colors.temperature, left = left, right = right)
                    if (series.humidity) drawSeries(data.humidityLine, data.humidityLow, data.humidityHigh,
                        colors.humidity, left = left, right = right)
                    if (series.water) drawSeries(data.waterLine, data.humidityLow, data.humidityHigh,
                        colors.water, dashed = true, left = left, right = right)
                    if (series.co2 && data.co2 != null) drawSeries(data.co2Line, data.co2.optDouble("lo"),
                        data.co2.optDouble("hi"), colors.co2, left = left, right = right)
                }
                if (selectedTime != null) {
                    val x = (visible.fraction(selectedTime.toDouble()) * size.width).toFloat()
                    drawLine(cursorColor, Offset(x, 0f), Offset(x, size.height), strokeWidth = 1.5.dp.toPx())
                }
            }
        }
        if (data != null) ChartAxis(Alignment.Start, inset,
            listOf(AxisScale(data.humidityHigh, data.humidityLow, colors.humidity) { "${it.roundToInt()}%" }))
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Text(timeText(visible.from.toDouble()), style = MaterialTheme.typography.labelSmall)
        Text(timeText(visible.to.toDouble()), style = MaterialTheme.typography.labelSmall)
    }
    if (selectedTime != null) {
        val slot = data?.slot(selectedTime)
        val temperature = slot?.let { data?.temperature?.getOrNull(it) }?.let { celsius ->
            if (fahrenheit) reading(celsius * 1.8 + 32, "°F") else reading(celsius, "°C")
        }
        val humidity = slot?.let { data?.humidity?.getOrNull(it) }?.let { reading(it, "%") }
        val grams = slot?.let { data?.grams?.getOrNull(it) }?.let { reading(it, " g/m³") }
        val ppm = slot?.let { data?.co2Values?.getOrNull(it) }?.let { "${it.roundToInt()} ppm" }
        val timestamp = timeText(selectedTime.toDouble())
        val values = listOfNotNull(
            "Temperature ${temperature ?: "–"}" to colors.temperature,
            "Humidity ${humidity ?: "–"}" to colors.humidity,
            "Water in air ${grams ?: "–"}" to colors.water,
            data?.co2?.let { "CO₂ ${ppm ?: "–"}" to colors.co2 },
        )
        Column(Modifier.clearAndSetSemantics {
            contentDescription = (listOf(timestamp) + values.map { it.first }).joinToString(", ")
            liveRegion = LiveRegionMode.Polite
        }) {
            Text(timestamp, style = MaterialTheme.typography.labelMedium)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                values.forEach { (text, color) ->
                    Text(text, color = color, style = MaterialTheme.typography.labelSmall)
                }
            }
        }
    }
    val ranges = listOfNotNull(data?.waterRange, data?.co2?.optString("range")).filter(String::isNotBlank)
    ranges.joinToString(" · ").takeIf(String::isNotBlank)?.let { Text(it, style = MaterialTheme.typography.labelSmall) }
}

private fun reading(value: Double, unit: String) = String.format(Locale.getDefault(), "%.1f%s", value, unit)

private class AxisScale(val high: Double, val low: Double, val ink: Color, val text: (Double) -> String)

/**
 * The values of each scale at the grid lines, one scale under the other. On a
 * low plot or with a large font only every second grid line has them.
 */
@Composable
private fun ChartAxis(align: Alignment.Horizontal, inset: Dp, scales: List<AxisScale>) {
    val shown = scales.filter { it.high.isFinite() && it.low.isFinite() }
    if (shown.isEmpty()) return
    Layout(content = {
        repeat(5) { tick ->
            Column(horizontalAlignment = align) {
                shown.forEach { scale ->
                    Text(scale.text(scale.high - (scale.high - scale.low) * tick / 4), color = scale.ink,
                        style = MaterialTheme.typography.labelSmall.copy(lineHeight = 12.sp), maxLines = 1)
                }
            }
        }
    }) { measurables, constraints ->
        val labels = measurables.map { it.measure(Constraints()) }
        val width = labels.maxOf { it.width }
        val tall = labels.maxOf { it.height }
        val height = constraints.maxHeight
        val top = inset.toPx()
        val grid = (height - 2 * top) / 4
        layout(width, height) {
            for (tick in labels.indices step if (tall <= grid) 1 else 2) {
                val label = labels[tick]
                val y = (top + grid * tick - label.height / 2f).roundToInt()
                    .coerceIn(0, (height - label.height).coerceAtLeast(0))
                label.place(align.align(label.width, width, layoutDirection), y)
            }
        }
    }
}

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
        if (event.changes.none { it.pressed && it.previousPressed }) continue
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
