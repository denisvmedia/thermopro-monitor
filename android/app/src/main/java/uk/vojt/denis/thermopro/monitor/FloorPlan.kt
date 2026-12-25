package uk.vojt.denis.thermopro.monitor

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

private const val MaxPlanZoom = 5f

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
internal fun FloorPlan(
    scene: JSONObject, selection: String?, select: (String) -> Unit, modifier: Modifier = Modifier,
    maxStageHeight: Dp, fillStage: Boolean, openAir: (String) -> Unit, serverUnavailable: Boolean = false,
    openComfort: (String) -> Unit = {},
) {
    val box = scene.optJSONArray("view_box") ?: return
    val planWidth = max(1f, box.optDouble(2, 1.0).toFloat())
    val planHeight = max(1f, box.optDouble(3, 1.0).toFloat())
    val planCenter = box.point() + Offset(planWidth / 2, planHeight / 2)
    val rooms = scene.optJSONArray("rooms")?.objects().orEmpty()
    val outline = scene.optJSONArray("outline")?.points().orEmpty()
    val pins = scene.optJSONArray("pins")?.objects().orEmpty()
    val measuredRooms = pins.filter { !it.isNull("room") && it.optString("text") != "–" }
        .mapTo(mutableSetOf()) { it.optString("room") }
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
    fun fitPlan() {
        zoom = 1f
        panX = 0f
        panY = 0f
    }

    fun movePlan(targetZoom: Float, pan: Offset = Offset.Zero) {
        zoom = targetZoom.coerceIn(1f, MaxPlanZoom)
        if (zoom == 1f) {
            fitPlan()
        } else {
            panX += pan.x
            panY += pan.y
        }
    }
    val transform = rememberTransformableState { zoomChange, pan, _ ->
        movePlan(zoom * zoomChange, pan)
    }
    val wall = Color(0xff0b121b)
    val emptyRoom = MaterialTheme.colorScheme.surfaceVariant

    BoxWithConstraints(modifier.fillMaxWidth()) {
        val naturalHeight = maxWidth * (planHeight / planWidth)
        val stageHeight = if (fillStage) maxStageHeight else naturalHeight.coerceIn(112.dp, maxStageHeight)
        BoxWithConstraints(
            Modifier.fillMaxWidth().height(stageHeight).clipToBounds()
                .transformable(transform, canPan = { zoom > 1f }),
        ) {
            val width = constraints.maxWidth.toFloat()
            val height = constraints.maxHeight.toFloat()
            val center = Offset(width / 2 + panX, height / 2 + panY)
            val density = LocalDensity.current
            val edge = with(density) { 4.dp.toPx() }
            val fit = min((width - edge) / planWidth, (height - edge) / planHeight).coerceAtLeast(.001f)
            val scale = fit * zoom
            // Scale the scene decorations like the web plan, with a readable floor for mobile type.
            val planUnit = sqrt(planWidth * planHeight / (440f * 528f))
            val unitDp = with(density) { (fit * planUnit).toDp().value }
            fun position(point: Offset) = center + (point - planCenter) * scale
            fun polygon(points: List<Offset>): Path = Path().apply {
                fillType = PathFillType.EvenOdd
                points.firstOrNull()?.let { position(it).let { p -> moveTo(p.x, p.y) } }
                points.drop(1).forEach { position(it).let { p -> lineTo(p.x, p.y) } }
                close()
            }
            val paths = rooms.map { room ->
                polygon(room.optJSONArray("points")?.points().orEmpty())
            }
            val origin = position(box.point())
            val heatOffset = IntOffset(origin.x.roundToInt(), origin.y.roundToInt())
            val heatSize = IntSize((planWidth * scale).roundToInt(), (planHeight * scale).roundToInt())
            Canvas(
                Modifier.fillMaxSize().semantics {
                    contentDescription = "Floor plan"
                    stateDescription = "Zoom ${(zoom * 100).roundToInt()}%"
                    customActions = buildList {
                        if (zoom < MaxPlanZoom) add(CustomAccessibilityAction("Zoom in on plan") {
                            movePlan(zoom * 1.5f)
                            true
                        })
                        if (zoom > 1f) {
                            add(CustomAccessibilityAction("Zoom out on plan") {
                                movePlan(zoom / 1.5f)
                                true
                            })
                            add(CustomAccessibilityAction("Fit plan") {
                                fitPlan()
                                true
                            })
                            val moves = listOf(
                                "Move plan left" to Offset(-width / 5, 0f),
                                "Move plan right" to Offset(width / 5, 0f),
                                "Move plan up" to Offset(0f, -height / 5),
                                "Move plan down" to Offset(0f, height / 5),
                            )
                            for ((label, offset) in moves) add(CustomAccessibilityAction(label) {
                                movePlan(zoom, offset)
                                true
                            })
                        }
                    }
                }.pointerInput(rooms, center, scale) {
                    detectTapGestures { tap ->
                        val point = planCenter + (tap - center) / scale
                        rooms.firstOrNull { inside(point, it.optJSONArray("points")?.points().orEmpty()) }
                            ?.optString("id")?.takeIf(String::isNotEmpty)?.let(select)
                    }
                },
            ) {
                // The shared scene and room hit testing give the first room priority in an overlap.
                for (index in paths.indices.reversed()) {
                    val path = paths[index]
                    val room = rooms[index]
                    drawPath(path, emptyRoom)
                    clipPath(path) {
                        if (heat != null) {
                            drawImage(heat, dstOffset = heatOffset, dstSize = heatSize, filterQuality = FilterQuality.Low)
                        }
                        if (room.optString("id") !in measuredRooms) {
                            val spacing = 7.dp.toPx()
                            val bounds = path.getBounds()
                            var x = kotlin.math.floor((bounds.left + bounds.top) / spacing) * spacing
                            while (x <= bounds.right + bounds.bottom) {
                                drawLine(Color.White.copy(alpha = .14f), Offset(x - bounds.top, bounds.top),
                                    Offset(x - bounds.bottom, bounds.bottom), 1.5.dp.toPx())
                                x += spacing
                            }
                        }
                        if (room.optBoolean("selected")) drawPath(path, Color.White.copy(alpha = .08f))
                    }
                }
                for (path in paths) {
                    drawPath(path, wall, style = Stroke((2.4f * planUnit * scale).coerceAtLeast(1.dp.toPx())))
                }
                if (outline.size >= 3) drawPath(polygon(outline), wall,
                    style = Stroke((6f * planUnit * scale).coerceAtLeast(2.dp.toPx())))
            }

            val labels = rooms.filter { it.optString("name").isNotBlank() && it.optJSONArray("label") != null }
            Layout(
                modifier = Modifier.matchParentSize(),
                content = {
                    labels.forEach { room ->
                        val id = room.optString("id")
                        val color = when {
                            room.optBoolean("outside") && id in coloredRooms -> Color(0xffebf0ff)
                            id in coloredRooms -> Color(0xff172332)
                            else -> MaterialTheme.colorScheme.onSurfaceVariant
                        }
                        val size = if (room.optBoolean("small")) (7 * unitDp).coerceIn(7f, 11f)
                            else (9 * unitDp).coerceIn(8f, 14f)
                        Text(room.optString("name"),
                            Modifier.rotate(room.optDouble("label_angle", 0.0).toFloat())
                                .clickable(onClickLabel = "Show room details") { select(id) },
                            color = color, fontSize = size.sp, fontWeight = FontWeight.SemiBold,
                            maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                },
            ) { measurables, constraints ->
                val maxLabelWidth = (112 * unitDp).coerceIn(64f, 135f).dp.roundToPx()
                    .coerceAtMost(constraints.maxWidth)
                val children = measurables.map { it.measure(Constraints(maxWidth = maxLabelWidth)) }
                layout(constraints.maxWidth, constraints.maxHeight) {
                    children.forEachIndexed { index, child ->
                        val at = position(labels[index].getJSONArray("label").point())
                        val baseline = child[FirstBaseline].takeUnless { it == Int.MIN_VALUE } ?: child.height
                        child.place((at.x - child.width / 2f).roundToInt(), (at.y - baseline).roundToInt())
                    }
                }
            }
            scene.optJSONArray("air_conditioners")?.objects().orEmpty().forEach { unit ->
                val marker = unit.optJSONArray("at")?.point()?.let(::position) ?: return@forEach
                val name = unit.optString("name")
                val active = unit.optBoolean("on")
                val past = unit.optBoolean("past")
                val tint = when {
                    past -> MaterialTheme.colorScheme.onSurfaceVariant
                    active && unit.optBoolean("cool") -> MaterialTheme.colorScheme.primary
                    active -> Color(0xfffd995a)
                    else -> MaterialTheme.colorScheme.onSurface
                }
                val size = 28.dp
                Box(Modifier.absoluteOffset {
                    val half = size.toPx() / 2
                    IntOffset((marker.x - half).roundToInt(), (marker.y - half).roundToInt())
                }.size(size).clip(MaterialTheme.shapes.small)
                    .background(MaterialTheme.colorScheme.surfaceContainer)
                    .clickable(enabled = !past && name.isNotBlank()) { openAir(name) },
                    contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.ic_dashboard_air_conditioner),
                        contentDescription = if (past) "$name air conditioner" else unit.optString("title"),
                        modifier = Modifier.size(19.dp).rotate(unit.optDouble("angle", 0.0).toFloat()),
                        tint = tint)
                }
            }

            // How a room feels follows from what is measured now, so not from the last received readings.
            if (!serverUnavailable) rooms.forEach { room ->
                val comfort = room.optJSONObject("comfort") ?: return@forEach
                val spot = comfort.optJSONArray("at")?.point()?.let(::position) ?: return@forEach
                val height = (22 * unitDp).coerceIn(19f, 32f)
                // On a small plan the badge and the name are larger than drawn, so they need more room.
                val label = room.optJSONArray("label")?.point()?.let(::position) ?: spot
                val away = spot - label
                val grown = max(0f, (height - 22 * unitDp) / 2) + max(0f, 8 * density.fontScale - 9 * unitDp)
                val anchor = if (away == Offset.Zero) spot
                    else spot + away / away.getDistance() * with(density) { grown.dp.toPx() }
                Layout(modifier = Modifier.matchParentSize(), content = {
                    ComfortBadge(room.optString("name"), comfort, height.dp, Modifier) {
                        openComfort(room.optString("id"))
                    }
                }) { measurables, constraints ->
                    val child = measurables.single().measure(Constraints())
                    layout(constraints.maxWidth, constraints.maxHeight) {
                        child.place((anchor.x - child.width / 2f).roundToInt(), (anchor.y - child.height / 2f).roundToInt())
                    }
                }
            }
            pins.forEach { pin ->
                val anchor = pin.optJSONArray("at")?.point()?.let(::position) ?: return@forEach
                val id = pin.optString("sensor")
                val chosen = selection == id || selection == pin.optString("room") ||
                    (selection == null && rooms.any { it.optBoolean("selected") && it.optString("id") == pin.optString("room") })
                val stale = serverUnavailable || pin.optBoolean("stale")
                val badgeWidth = (56 * unitDp).coerceIn(42f, 76f).dp
                val badgeHeight = (28 * unitDp).coerceIn(24f, 38f).dp
                val shape = RoundedCornerShape((9 * unitDp).coerceIn(6f, 11f).dp)
                val background = when {
                    chosen -> Color.White
                    stale -> Color(0xff28303c)
                    else -> Color(0xdb0a101a)
                }
                Box(Modifier.absoluteOffset {
                    IntOffset((anchor.x - badgeWidth.toPx() / 2).roundToInt(),
                        (anchor.y - badgeHeight.toPx() / 2).roundToInt())
                }.size(badgeWidth, badgeHeight).clip(shape).background(background)
                    .clickable(onClickLabel = "Show thermometer details") { select(id) }
                    .semantics {
                        contentDescription = pin.optString("title")
                        if (serverUnavailable) stateDescription = "Last received"
                        selected = chosen
                    }) {
                    Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.Center) {
                        Canvas(Modifier.size(5.dp)) { drawCircle(sceneColor(pin.optString("dot"))) }
                        Spacer(Modifier.width(3.dp))
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            val primary = (12 * unitDp).coerceIn(9f, 15f)
                            val secondary = (7.5f * unitDp).coerceIn(7f, 10f)
                            Text(pin.optString("text"), fontSize = primary.sp, lineHeight = (primary + 1).sp,
                                fontWeight = FontWeight.Bold, maxLines = 1,
                                color = if (chosen) Color(0xff0e1622) else if (stale) Color(0xff8ea3bd) else Color.White)
                            Text(pin.optString("sub"), fontSize = secondary.sp, lineHeight = (secondary + 1).sp,
                                fontWeight = FontWeight.SemiBold, maxLines = 1,
                                color = if (chosen) Color(0xff4b5d73) else Color(0xff9fb3cb))
                        }
                    }
                    if (pin.optBoolean("low_battery")) Canvas(Modifier.align(Alignment.TopEnd).padding(2.dp).size(5.dp)) {
                        drawCircle(Color(0xffff5d6c))
                    }
                }
            }
            if (zoom > 1f) TextButton(
                onClick = ::fitPlan,
                modifier = Modifier.align(Alignment.TopEnd),
            ) { Text("Fit plan") }
        }
    }
}

@Composable
internal fun PlanLegend(scene: JSONObject) {
    val legend = scene.optJSONObject("legend")
    val colors = legendStops(legend)
    if (legend != null && colors.size >= 2) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val ink = MaterialTheme.colorScheme.onSurfaceVariant
            Text(legend.optString("min"), style = MaterialTheme.typography.labelSmall, color = ink)
            Canvas(Modifier.weight(1f).height(7.dp)) {
                drawRoundRect(Brush.horizontalGradient(*colors.toTypedArray()), cornerRadius =
                    androidx.compose.ui.geometry.CornerRadius(size.height / 2))
            }
            Text(legend.optString("max"), style = MaterialTheme.typography.labelSmall, color = ink)
        }
    }
}

internal fun legendStops(legend: JSONObject?): List<Pair<Float, Color>> {
    val stops = legend?.optJSONArray("stops") ?: return emptyList()
    return (0 until stops.length()).mapNotNull { index ->
        stops.optJSONArray(index)?.let { it.optDouble(0).toFloat() / 100f to sceneColor(it.optString(1)) }
    }
}

internal fun inside(point: Offset, corners: List<Offset>): Boolean {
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
