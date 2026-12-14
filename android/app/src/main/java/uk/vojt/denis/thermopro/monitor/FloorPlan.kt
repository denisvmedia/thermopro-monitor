package uk.vojt.denis.thermopro.monitor

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

internal fun JSONArray.objects(): List<JSONObject> = (0 until length()).mapNotNull(::optJSONObject)
internal fun JSONArray.point() = Offset(optDouble(0, 0.0).toFloat(), optDouble(1, 0.0).toFloat())
internal fun JSONArray.points(): List<Offset> = (0 until length()).mapNotNull { optJSONArray(it)?.point() }

internal fun sceneColor(value: String): Color {
    if (value.startsWith("#")) {
        return runCatching { Color(android.graphics.Color.parseColor(value)) }.getOrDefault(Color.Transparent)
    }
    val parts = value.substringAfter('(').substringBefore(')').split(',').map { it.trim().toFloatOrNull() }
    if (parts.size < 3 || parts.take(3).any { it == null }) return Color.Transparent
    return Color(
        (parts[0]!! / 255).coerceIn(0f, 1f),
        (parts[1]!! / 255).coerceIn(0f, 1f),
        (parts[2]!! / 255).coerceIn(0f, 1f),
        (parts.getOrNull(3) ?: 1f).coerceIn(0f, 1f),
    )
}

@Composable
internal fun FloorPlan(scene: JSONObject, selection: String?, select: (String) -> Unit, modifier: Modifier = Modifier) {
    val box = scene.optJSONArray("view_box") ?: return
    val planWidth = max(1f, box.optDouble(2, 1.0).toFloat())
    val planHeight = max(1f, box.optDouble(3, 1.0).toFloat())
    val planCenter = box.point() + Offset(planWidth / 2, planHeight / 2)
    val rooms = scene.optJSONArray("rooms")?.objects().orEmpty()
    val outline = scene.optJSONArray("outline")?.points().orEmpty()
    val pins = scene.optJSONArray("pins")?.objects().orEmpty()
    val coloredRooms = remember(scene) {
        scene.optJSONObject("heat")?.optJSONArray("cells")?.objects()
            ?.mapTo(mutableSetOf()) { it.optString("room") }.orEmpty()
    }
    val heat = remember(scene) {
        val grid = scene.optJSONObject("heat") ?: return@remember null
        val cols = grid.optInt("cols")
        val rows = grid.optInt("rows")
        val cells = grid.optJSONArray("cells") ?: return@remember null
        if (cols <= 0 || rows <= 0 || cells.length() != cols * rows) return@remember null
        val colors = IntArray(cells.length()) { i ->
            sceneColor(cells.optJSONObject(i)?.optString("color").orEmpty()).toArgb()
        }
        Bitmap.createBitmap(colors, cols, rows, Bitmap.Config.ARGB_8888).asImageBitmap()
    }
    var zoom by rememberSaveable { mutableFloatStateOf(1f) }
    var panX by rememberSaveable { mutableFloatStateOf(0f) }
    var panY by rememberSaveable { mutableFloatStateOf(0f) }
    val transform = rememberTransformableState { zoomChange, pan, _ ->
        zoom = (zoom * zoomChange).coerceIn(1f, 5f)
        if (zoom == 1f) {
            panX = 0f
            panY = 0f
        } else {
            panX += pan.x
            panY += pan.y
        }
    }
    val boundary = MaterialTheme.colorScheme.onSurface
    val emptyRoom = MaterialTheme.colorScheme.surfaceVariant
    val selectedOutline = MaterialTheme.colorScheme.primary

    Column(modifier) {
        BoxWithConstraints(
            Modifier.fillMaxWidth().height(330.dp).clipToBounds()
                .transformable(transform, canPan = { zoom > 1f }),
        ) {
            val width = constraints.maxWidth.toFloat()
            val height = constraints.maxHeight.toFloat()
            val center = Offset(width / 2 + panX, height / 2 + panY)
            val fit = min(width * .86f / planWidth, height * .88f / planHeight)
            val scale = fit * zoom
            fun position(point: Offset) = center + (point - planCenter) * scale
            fun polygon(points: List<Offset>): Path = Path().apply {
                points.firstOrNull()?.let { position(it).let { p -> moveTo(p.x, p.y) } }
                points.drop(1).forEach { position(it).let { p -> lineTo(p.x, p.y) } }
                close()
            }
            val combined = Path()
            val paths = rooms.map { room ->
                val points = room.optJSONArray("points")?.points().orEmpty()
                val path = polygon(points)
                combined.addPath(path)
                path
            }
            val origin = position(box.point())
            Canvas(
                Modifier.fillMaxSize().pointerInput(rooms, center, scale) {
                    detectTapGestures { tap ->
                        val point = planCenter + (tap - center) / scale
                        rooms.firstOrNull { inside(point, it.optJSONArray("points")?.points().orEmpty()) }
                            ?.optString("id")?.takeIf(String::isNotEmpty)?.let(select)
                    }
                },
            ) {
                paths.forEach { drawPath(it, emptyRoom) }
                if (heat != null && scale > 0) clipPath(combined) {
                    drawImage(
                        heat,
                        dstOffset = IntOffset(origin.x.roundToInt(), origin.y.roundToInt()),
                        dstSize = IntSize((planWidth * scale).roundToInt(), (planHeight * scale).roundToInt()),
                        filterQuality = FilterQuality.Low,
                    )
                }
                paths.forEachIndexed { index, path ->
                    val selected = rooms[index].optBoolean("selected")
                    drawPath(path, if (selected) selectedOutline else boundary.copy(alpha = .8f),
                        style = Stroke(if (selected) 2.5.dp.toPx() else 1.dp.toPx()))
                }
                if (outline.size >= 3) drawPath(polygon(outline), boundary, style = Stroke(2.dp.toPx()))
                scene.optJSONArray("air_conditioners")?.objects().orEmpty().forEach { unit ->
                    val marker = unit.optJSONArray("at")?.point()?.let(::position) ?: return@forEach
                    drawCircle(if (unit.optBoolean("on")) Color(0xff32a7de) else boundary, 4.dp.toPx(), marker)
                }
            }

            val density = LocalDensity.current
            rooms.forEach { room ->
                val label = room.optJSONArray("label")?.point()?.let(::position) ?: return@forEach
                val id = room.optString("id")
                val name = room.optString("name")
                if (name.isNotBlank()) {
                    val yOffset = if (pins.any { it.optString("room") == id }) 31.dp else 9.dp
                    Text(
                        name,
                        Modifier.offset {
                            IntOffset((label.x - with(density) { 43.dp.toPx() }).roundToInt(),
                                (label.y - with(density) { yOffset.toPx() }).roundToInt())
                        }.width(86.dp).clickable { select(id) },
                        color = if (id in coloredRooms) Color(0xff1d262a) else boundary,
                        style = MaterialTheme.typography.labelSmall,
                        textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            pins.forEach { pin ->
                val anchor = pin.optJSONArray("at")?.point()?.let(::position) ?: return@forEach
                val id = pin.optString("sensor")
                Surface(
                    onClick = { select(id) },
                    modifier = Modifier.offset {
                        IntOffset((anchor.x - 33.dp.toPx()).roundToInt(), (anchor.y - 20.dp.toPx()).roundToInt())
                    }.widthIn(min = 66.dp),
                    shape = CircleShape,
                    color = if (selection == id) MaterialTheme.colorScheme.primaryContainer
                        else MaterialTheme.colorScheme.inverseSurface,
                    contentColor = if (selection == id) MaterialTheme.colorScheme.onPrimaryContainer
                        else MaterialTheme.colorScheme.inverseOnSurface,
                ) {
                    Row(
                        Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                        horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Canvas(Modifier.size(7.dp)) { drawCircle(sceneColor(pin.optString("dot"))) }
                        Spacer(Modifier.width(5.dp))
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            Text(pin.optString("text"), style = MaterialTheme.typography.labelLarge)
                            Text(pin.optString("sub"), style = MaterialTheme.typography.labelSmall)
                        }
                    }
                }
            }
            if (zoom > 1f) TextButton(
                onClick = { zoom = 1f; panX = 0f; panY = 0f },
                modifier = Modifier.align(Alignment.TopEnd),
            ) { Text("Fit plan") }
        }
        val legend = scene.optJSONObject("legend")
        val stops = legend?.optJSONArray("stops")
        if (stops != null && stops.length() >= 2) {
            val colors = (0 until stops.length()).mapNotNull { index ->
                stops.optJSONArray(index)?.let { it.optDouble(0).toFloat() / 100f to sceneColor(it.optString(1)) }
            }
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(legend.optString("min"), style = MaterialTheme.typography.labelSmall)
                Canvas(Modifier.weight(1f).height(7.dp)) {
                    drawRoundRect(Brush.horizontalGradient(*colors.toTypedArray()), cornerRadius =
                        androidx.compose.ui.geometry.CornerRadius(size.height / 2))
                }
                Text(legend.optString("max"), style = MaterialTheme.typography.labelSmall)
            }
        }
    }
}

private fun inside(point: Offset, corners: List<Offset>): Boolean {
    if (corners.size < 3) return false
    var found = false
    var previous = corners.last()
    for (next in corners) {
        if ((previous.y > point.y) != (next.y > point.y) &&
            point.x < (next.x - previous.x) * (point.y - previous.y) / (next.y - previous.y) + previous.x
        ) found = !found
        previous = next
    }
    return found
}
