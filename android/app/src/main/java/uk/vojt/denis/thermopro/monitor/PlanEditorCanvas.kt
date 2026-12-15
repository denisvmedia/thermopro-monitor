package uk.vojt.denis.thermopro.monitor

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.ceil
import kotlin.math.roundToInt

internal enum class PlanTool { Select, Room, Walls, Thermometer }

internal data class PlanPick(val room: String? = null, val sensor: String? = null, val walls: Boolean = false) {
    val geometry: Boolean get() = room != null || walls
}

internal data class DrawingRoom(
    val id: String,
    val name: String,
    val corners: List<Offset>,
    val label: Offset,
    val outside: Boolean,
    val small: Boolean,
)

internal data class DrawingSensor(val id: String, val name: String, val at: Offset?, val ignored: Boolean)

internal data class PlanDrawing(
    val origin: Offset,
    val dimensions: Size,
    val grid: Float,
    val outline: List<Offset>,
    val rooms: List<DrawingRoom>,
    val sensors: List<DrawingSensor>,
) {
    companion object {
        fun read(snapshot: JSONObject, scene: JSONObject?): PlanDrawing {
            val doc = snapshot.getJSONObject("document")
            val plan = doc.getJSONObject("plan")
            val box = plan.getJSONArray("view_box")
            val rooms = plan.optJSONArray("rooms").objects().map {
                val corners = it.optJSONArray("points").points()
                val label = it.optJSONArray("label")?.point() ?: corners.reduce(Offset::plus) / corners.size.toFloat()
                DrawingRoom(it.getString("id"), it.getString("name"), corners, label,
                    it.optBoolean("outside"), it.optBoolean("small"))
            }
            val live = scene?.optJSONArray("thermometers").objects().associate { it.getString("id") to it.optString("name") }
            val saved = doc.optJSONObject("sensors") ?: JSONObject()
            val ignored = doc.optJSONArray("ignored")?.let { values ->
                (0 until values.length()).mapTo(mutableSetOf(), values::getString)
            } ?: emptySet()
            val sensors = (live.keys + saved.keys().asSequence().toSet() + ignored).sorted().map { id ->
                val data = saved.optJSONObject(id)
                val point = data?.let {
                    if (it.has("x") && it.has("y")) Offset(it.getDouble("x").toFloat(), it.getDouble("y").toFloat())
                    else null
                }
                DrawingSensor(id, data?.optString("name")?.ifBlank { null } ?: live[id]?.ifBlank { null } ?: id,
                    point, id in ignored)
            }
            return PlanDrawing(Offset(box.getDouble(0).toFloat(), box.getDouble(1).toFloat()),
                Size(box.getDouble(2).toFloat(), box.getDouble(3).toFloat()),
                snapshot.getDouble("grid").toFloat(), plan.optJSONArray("outline").points(), rooms, sensors)
        }
    }

    fun corners(pick: PlanPick): List<Offset> =
        if (pick.walls) outline else rooms.firstOrNull { it.id == pick.room }?.corners.orEmpty()
}

private fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else
    List(length()) { getJSONObject(it) }

private fun JSONArray?.points(): List<Offset> = if (this == null) emptyList() else
    List(length()) { getJSONArray(it).point() }

private fun JSONArray.point() = Offset(getDouble(0).toFloat(), getDouble(1).toFloat())

internal fun Offset.toPlanPoint() = JSONArray().put(x.toDouble()).put(y.toDouble())

private data class DrawingViewport(
    val origin: Offset, val start: Offset, val scale: Float, val room: Size,
) {
    fun world(at: Offset) = (at - start) / scale + origin
    fun screen(at: Offset) = (at - origin) * scale + start
}

private fun PlanDrawing.viewport(size: IntSize, zoom: Float, shift: Offset, margin: Float): DrawingViewport {
    val available = Size((size.width - 2 * margin).coerceAtLeast(1f), (size.height - 2 * margin).coerceAtLeast(1f))
    val scale = minOf(available.width / dimensions.width, available.height / dimensions.height) * zoom
    val space = Size(dimensions.width * scale, dimensions.height * scale)
    return DrawingViewport(origin, Offset((size.width - space.width) / 2, (size.height - space.height) / 2) + shift,
        scale, space)
}

private data class DrawingHit(val pick: PlanPick, val corner: Int? = null)

private fun hitTest(drawing: PlanDrawing, selected: PlanPick, world: Offset, radius: Float): DrawingHit {
    val corners = drawing.corners(selected)
    val corner = corners.indices.minByOrNull { (corners[it] - world).getDistance() }
    if (corner != null && (corners[corner] - world).getDistance() <= radius) {
        return DrawingHit(selected, corner)
    }
    val sensor = drawing.sensors.firstOrNull { it.at != null && (it.at - world).getDistance() <= radius }
    if (sensor != null) return DrawingHit(PlanPick(sensor = sensor.id))
    val room = drawing.rooms.asReversed().firstOrNull { inside(world, it.corners) }
    return DrawingHit(PlanPick(room = room?.id))
}

private data class DrawingDrag(val hit: DrawingHit, val start: Offset, val delta: Offset = Offset.Zero) {
    val movesGeometry = hit.pick.room != null || hit.corner != null
}

private fun shape(points: List<Offset>, closed: Boolean): Path = Path().apply {
    points.firstOrNull()?.let { moveTo(it.x, it.y) }
    points.drop(1).forEach { lineTo(it.x, it.y) }
    if (closed) close()
}

@Composable
internal fun PlanEditorCanvas(
    drawing: PlanDrawing, selected: PlanPick, corner: Int?, tool: PlanTool,
    points: List<Offset>, trace: Bitmap?, traceOpacity: Float, zoom: Float, fitCount: Int, enabled: Boolean,
    onPick: (PlanPick, Int?) -> Unit,
    onPoint: (Offset, Float) -> Unit,
    onMove: (PlanPick, Int?, Offset, Offset, Float) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    val measurer = rememberTextMeasurer()
    val image = remember(trace) { trace?.asImageBitmap() }
    var sizePx by remember { mutableStateOf(IntSize.Zero) }
    var shift by remember(fitCount) { mutableStateOf(Offset.Zero) }
    var drag by remember { mutableStateOf<DrawingDrag?>(null) }
    val viewport by rememberUpdatedState(drawing.viewport(sizePx, zoom, shift, 18f))
    val activeDrawing by rememberUpdatedState(drawing)
    val activePick by rememberUpdatedState(selected)
    val activeTool by rememberUpdatedState(tool)
    val pick by rememberUpdatedState(onPick)
    val point by rememberUpdatedState(onPoint)
    val move by rememberUpdatedState(onMove)

    Canvas(modifier.clipToBounds().onSizeChanged { sizePx = it }.semantics { contentDescription = "Plan drawing" }
        .pointerInput(enabled) {
            if (!enabled) return@pointerInput
            detectTapGestures { screen ->
                val world = viewport.world(screen)
                val radius = 16.sp.toPx() / viewport.scale
                if (activeTool == PlanTool.Select) {
                    val hit = hitTest(activeDrawing, activePick, world, radius)
                    pick(hit.pick, hit.corner)
                } else {
                    point(world, radius)
                }
            }
        }
        .pointerInput(enabled) {
            if (!enabled) return@pointerInput
            detectDragGestures(
                onDragStart = { screen ->
                    val world = viewport.world(screen)
                    val hit = if (activeTool == PlanTool.Select)
                        hitTest(activeDrawing, activePick, world, 16.sp.toPx() / viewport.scale)
                    else DrawingHit(PlanPick())
                    drag = DrawingDrag(hit, world)
                    if (hit.pick.geometry || hit.pick.sensor != null) pick(hit.pick, hit.corner)
                },
                onDragCancel = { drag = null },
                onDragEnd = {
                    drag?.let {
                        if (it.movesGeometry || it.hit.pick.sensor != null) {
                            move(it.hit.pick, it.hit.corner, it.start + it.delta, it.delta, 16.sp.toPx() / viewport.scale)
                        }
                    }
                    drag = null
                },
            ) { change, delta ->
                change.consume()
                val current = drag ?: return@detectDragGestures
                if (current.movesGeometry || current.hit.pick.sensor != null) {
                    drag = current.copy(delta = current.delta + delta / viewport.scale)
                } else {
                    shift += delta
                }
            }
        }) {
        drawRect(colors.surfaceContainerLowest)
        val view = viewport
        if (image != null) {
            val factor = minOf(view.room.width / image.width, view.room.height / image.height)
            val width = (image.width * factor).roundToInt()
            val height = (image.height * factor).roundToInt()
            drawImage(image, dstOffset = IntOffset(
                (view.start.x + (view.room.width - width) / 2).roundToInt(),
                (view.start.y + (view.room.height - height) / 2).roundToInt(),
            ), dstSize = IntSize(width, height), alpha = traceOpacity)
        }
        val step = (drawing.grid * view.scale).coerceAtLeast(6f)
        fun gridStart(start: Float): Float = start + ceil(-start / step) * step
        var line = gridStart(view.start.x)
        while (line <= size.width) {
            drawLine(colors.outlineVariant.copy(alpha = 0.42f), Offset(line, 0f), Offset(line, size.height))
            line += step
        }
        line = gridStart(view.start.y)
        while (line <= size.height) {
            drawLine(colors.outlineVariant.copy(alpha = 0.42f), Offset(0f, line), Offset(size.width, line))
            line += step
        }

        val current = drag
        fun preview(original: List<Offset>, target: PlanPick): List<Offset> {
            val moving = current ?: return original
            if (moving.hit.pick != target || !moving.movesGeometry) return original
            return original.mapIndexed { index, at ->
                if (moving.hit.corner == null || moving.hit.corner == index) at + moving.delta else at
            }
        }
        for (room in drawing.rooms) {
            val target = PlanPick(room = room.id)
            val path = shape(preview(room.corners, target).map(view::screen), closed = true)
            drawPath(path, (if (room.outside) colors.tertiary else colors.primary).copy(alpha = 0.15f))
            drawPath(path, if (target == selected) colors.primary else colors.outline, style = Stroke(1.5.dp.toPx()))
            val label = if (current?.hit?.pick == target && current.hit.corner == null) room.label + current.delta else room.label
            val layout = measurer.measure(room.name, TextStyle(color = colors.onSurface,
                fontSize = if (room.small) 9.sp else 11.sp), maxLines = 1)
            drawText(layout, topLeft = view.screen(label) - Offset(layout.size.width / 2f, layout.size.height / 2f))
        }
        if (drawing.outline.isNotEmpty()) {
            drawPath(shape(preview(drawing.outline, PlanPick(walls = true)).map(view::screen), closed = true),
                if (selected.walls) colors.primary else colors.onSurface, style = Stroke(2.5.dp.toPx()))
        }
        for (sensor in drawing.sensors) {
            val at = sensor.at ?: continue
            val moving = current?.takeIf { it.hit.pick.sensor == sensor.id }
            val center = view.screen(at + (moving?.delta ?: Offset.Zero))
            val fill = if (sensor.ignored) colors.outline else colors.secondary
            drawCircle(colors.surfaceContainerLowest, 8.dp.toPx(), center)
            drawCircle(fill, (if (sensor.id == selected.sensor) 6.dp else 4.dp).toPx(), center)
        }
        preview(drawing.corners(selected), selected).forEachIndexed { index, at ->
            val center = view.screen(at)
            drawCircle(colors.surfaceContainerLowest, 6.dp.toPx(), center)
            drawCircle(colors.primary, (if (index == corner) 4.5.dp else 3.dp).toPx(), center)
        }
        if (points.isNotEmpty()) {
            val screenPoints = points.map(view::screen)
            drawPath(shape(screenPoints, closed = points.size >= 3), colors.primary, style = Stroke(2.dp.toPx()))
            screenPoints.forEach { drawCircle(colors.primary, 4.dp.toPx(), it) }
        }
    }
}
