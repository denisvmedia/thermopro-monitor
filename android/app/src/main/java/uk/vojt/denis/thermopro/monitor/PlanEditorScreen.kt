package uk.vojt.denis.thermopro.monitor

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun PlanEditorScreen(
    editor: PlanEditorView, scene: JSONObject?, localHistory: Boolean, model: HeatPlanModel,
) {
    val snapshot = editor.snapshot
    val enabled = snapshot != null && !editor.busy
    val dirty = snapshot?.optBoolean("dirty") == true
    var pendingShape by rememberSaveable { mutableStateOf(false) }
    var discard by rememberSaveable { mutableStateOf(false) }
    val requestClose = {
        if (dirty || pendingShape) discard = true else model.closePlanEditor()
    }
    BackHandler { if (!editor.busy) requestClose() }
    Scaffold(topBar = {
        TopAppBar(
            title = { Text(if (editor.example) "Example plan" else "Edit floor plan") },
            navigationIcon = { TextButton(onClick = requestClose, enabled = !editor.busy) { Text("Close") } },
            actions = {
                TextButton(onClick = model::savePlanEditor, enabled = enabled && dirty && !pendingShape) {
                    Text(if (editor.example) "Apply" else "Save")
                }
            },
        )
    }) { padding ->
        Column(Modifier.fillMaxSize().padding(padding)) {
            editor.error?.let {
                Text(it, Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
                    color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
            }
            if (snapshot == null) {
                if (editor.busy) CircularProgressIndicator(Modifier.padding(20.dp))
            } else {
                val drawing = remember(snapshot, scene) { PlanDrawing.read(snapshot, scene) }
                PlanWorkspace(editor, drawing, snapshot, localHistory, model) { pendingShape = it }
            }
        }
    }
    if (discard) {
        AlertDialog(
            onDismissRequest = { discard = false },
            title = { Text("Discard floor plan changes?") },
            confirmButton = { TextButton(onClick = { discard = false; model.closePlanEditor() }) { Text("Discard") } },
            dismissButton = { TextButton(onClick = { discard = false }) { Text("Keep editing") } },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PlanWorkspace(
    editor: PlanEditorView, drawing: PlanDrawing, snapshot: JSONObject, localHistory: Boolean,
    model: HeatPlanModel, pendingShape: (Boolean) -> Unit,
) {
    var tool by rememberSaveable { mutableStateOf(PlanTool.Select) }
    var room by rememberSaveable { mutableStateOf<String?>(null) }
    var sensor by rememberSaveable { mutableStateOf<String?>(null) }
    var walls by rememberSaveable { mutableStateOf(false) }
    var corner by rememberSaveable { mutableStateOf<Int?>(null) }
    var vertices by rememberSaveable { mutableStateOf(floatArrayOf()) }
    var name by rememberSaveable { mutableStateOf("") }
    var snap by rememberSaveable { mutableStateOf(true) }
    var snapRadius by remember { mutableFloatStateOf(0f) }
    var zoom by rememberSaveable { mutableFloatStateOf(1f) }
    var fit by remember { mutableIntStateOf(0) }
    var opacity by rememberSaveable { mutableFloatStateOf(0.55f) }
    val points = remember(vertices) { vertices.asList().chunked(2).map { Offset(it[0], it[1]) } }
    val pick = PlanPick(room, sensor, walls)
    val choose: (PlanPick, Int?) -> Unit = { target, vertex ->
        room = target.room
        sensor = target.sensor
        walls = target.walls
        corner = vertex
    }
    val enabled = !editor.busy
    val importTrace = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        uri?.let(model::importTrace)
    }
    val polygonTool = tool == PlanTool.Room || tool == PlanTool.Walls
    LaunchedEffect(points.isNotEmpty()) { pendingShape(points.isNotEmpty()) }
    fun selectTool(next: PlanTool) {
        tool = next
        vertices = floatArrayOf()
        if (next == PlanTool.Walls) choose(PlanPick(walls = true), null)
        if (next == PlanTool.Room) choose(PlanPick(), null)
    }

    val canvas: @Composable (Modifier) -> Unit = { modifier ->
        Surface(modifier, shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.surfaceContainer) {
            Column {
                FlowRow(
                    Modifier.padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    TextButton(onClick = model::undoPlan, enabled = enabled && snapshot.optBoolean("can_undo")) { Text("Undo") }
                    TextButton(onClick = model::redoPlan, enabled = enabled && snapshot.optBoolean("can_redo")) { Text("Redo") }
                    TextButton(onClick = { zoom = (zoom / 1.3f).coerceAtLeast(0.5f) },
                        modifier = Modifier.semantics { contentDescription = "Zoom out" }, enabled = zoom > 0.5f) { Text("−") }
                    TextButton(onClick = { zoom = (zoom * 1.3f).coerceAtMost(5f) },
                        modifier = Modifier.semantics { contentDescription = "Zoom in" }, enabled = zoom < 5f) { Text("+") }
                    TextButton(onClick = { zoom = 1f; fit++ }) { Text("Fit") }
                }
                PlanEditorCanvas(drawing, pick, corner, tool, points, editor.trace, opacity, zoom, fit, enabled,
                    onPick = choose,
                    onPoint = { at, radius ->
                        if (polygonTool && points.size < 100) {
                            vertices = vertices + floatArrayOf(at.x, at.y)
                            snapRadius = radius
                        } else if (tool == PlanTool.Thermometer && sensor != null) {
                            model.editPlan(operation("place_sensor", "sensor" to sensor,
                                "at" to at.toPlanPoint(), "snap" to radius.takeIf { snap }?.toDouble()))
                            tool = PlanTool.Select
                        }
                    },
                    onMove = { target, vertex, at, delta, radius ->
                        val tolerance = radius.takeIf { snap }?.toDouble()
                        val edit = when {
                            vertex != null -> operation("move_corner", "room" to target.room,
                                "corner" to vertex, "at" to at.toPlanPoint(), "snap" to tolerance)
                            target.room != null -> operation("move_room", "room" to target.room,
                                "delta" to delta.toPlanPoint(), "snap" to tolerance)
                            target.sensor != null -> operation("place_sensor", "sensor" to target.sensor,
                                "at" to at.toPlanPoint(), "snap" to tolerance)
                            else -> null
                        }
                        edit?.let(model::editPlan)
                    }, modifier = Modifier.fillMaxWidth().weight(1f))
            }
        }
    }
    val inspector: @Composable () -> Unit = {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (polygonTool) {
                Text("Tap each corner in order. Finish to close the shape.", style = MaterialTheme.typography.bodyMedium)
                if (tool == PlanTool.Room) OutlinedTextField(name, { name = it }, Modifier.fillMaxWidth(),
                    label = { Text("New room name") }, singleLine = true)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(
                        onClick = {
                            val edit = operation(if (tool == PlanTool.Room) "add_room" else "set_walls",
                                "points" to JSONArray(points.map(Offset::toPlanPoint)),
                                "snap" to snapRadius.takeIf { snap }?.toDouble())
                            if (tool == PlanTool.Room) edit.put("name", name)
                            model.editPlan(edit) {
                                name = ""
                                selectTool(PlanTool.Select)
                            }
                        },
                        enabled = enabled && points.size >= 3 && (tool != PlanTool.Room || name.isNotBlank()),
                    ) { Text(if (tool == PlanTool.Room) "Finish room" else "Finish walls") }
                    TextButton(onClick = { vertices = vertices.copyOf(vertices.size - 2) },
                        enabled = points.isNotEmpty() && enabled) { Text("Undo point") }
                }
            } else if (tool == PlanTool.Thermometer) {
                Text("Tap where this thermometer belongs.", style = MaterialTheme.typography.bodyMedium)
            } else {
                Text("Tap to select. Drag a room, corner, or thermometer to move it. Drag empty space to pan.",
                    style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            if (!polygonTool) PlanInspector(drawing, pick, corner, enabled, localHistory,
                choose = { choose(it, null); tool = PlanTool.Select },
                place = { tool = PlanTool.Thermometer },
                edit = { model.editPlan(it) },
                deleteHistory = model::deleteLocalHistory)
            HorizontalDivider()
            Text("Trace image", style = MaterialTheme.typography.titleSmall)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(onClick = { importTrace.launch(arrayOf("image/*")) }, enabled = enabled) {
                    Text(if (editor.trace == null) "Choose image" else "Replace image")
                }
                if (editor.trace != null) {
                    TextButton(onClick = model::removeTrace, enabled = enabled) { Text("Remove image") }
                }
            }
            if (editor.trace != null) {
                Text("Image opacity", style = MaterialTheme.typography.labelMedium)
                Slider(value = opacity, onValueChange = { opacity = it },
                    modifier = Modifier.semantics { contentDescription = "Image opacity" })
            }
        }
    }
    Column(Modifier.fillMaxSize().padding(horizontal = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            FilterChip(tool == PlanTool.Select, { selectTool(PlanTool.Select) }, { Text("Select") }, enabled = enabled)
            FilterChip(tool == PlanTool.Room, { selectTool(PlanTool.Room) }, { Text("Draw room") }, enabled = enabled)
            FilterChip(tool == PlanTool.Walls, { selectTool(PlanTool.Walls) }, { Text("Draw walls") }, enabled = enabled)
            FilterChip(snap, { snap = !snap }, { Text("Snap") }, enabled = enabled)
        }
        BoxWithConstraints(Modifier.weight(1f)) {
            if (maxWidth >= 700.dp) {
                Row(Modifier.fillMaxSize().padding(bottom = 12.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    canvas(Modifier.weight(1f).fillMaxSize())
                    Column(Modifier.width(310.dp).verticalScroll(rememberScrollState()).padding(end = 4.dp)) {
                        inspector()
                    }
                }
            } else {
                val canvasHeight = (maxHeight * 0.54f).coerceIn(190.dp, 350.dp)
                Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    canvas(Modifier.fillMaxWidth().height(canvasHeight))
                    inspector()
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PlanInspector(
    drawing: PlanDrawing, pick: PlanPick, corner: Int?, enabled: Boolean, localHistory: Boolean,
    choose: (PlanPick) -> Unit, place: () -> Unit, edit: (JSONObject) -> Unit, deleteHistory: (String) -> Unit,
) {
    val room = drawing.rooms.firstOrNull { it.id == pick.room }
    val sensor = drawing.sensors.firstOrNull { it.id == pick.sensor }
    val corners = drawing.corners(pick)
    var removeHistory by rememberSaveable { mutableStateOf<String?>(null) }

    if (room != null) key(room.id, room.name, room.outside, room.small) {
        var name by rememberSaveable { mutableStateOf(room.name) }
        OutlinedTextField(name, { name = it }, Modifier.fillMaxWidth(), label = { Text("Room name") }, singleLine = true)
        val update: (String, Boolean, Boolean) -> Unit = { next, outside, small ->
            edit(operation("update_room", "room" to room.id, "name" to next, "outside" to outside, "small" to small))
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            TextButton(onClick = { update(name, room.outside, room.small) }, enabled = enabled && name.isNotBlank() && name != room.name) {
                Text("Rename room")
            }
            FilterChip(room.outside, { update(room.name, !room.outside, room.small) }, { Text("Outside") }, enabled = enabled)
            FilterChip(room.small, { update(room.name, room.outside, !room.small) }, { Text("Small label") }, enabled = enabled)
            TextButton(onClick = { edit(operation("remove_room", "room" to room.id)) }, enabled = enabled) { Text("Remove room") }
        }
    }
    if (pick.walls && corners.isNotEmpty()) {
        Text("Outer walls", style = MaterialTheme.typography.titleSmall)
        TextButton(onClick = { edit(operation("clear_walls")) }, enabled = enabled) { Text("Remove outer walls") }
    }
    if (corner != null && corner in corners.indices) {
        Text("Corner ${corner + 1}", style = MaterialTheme.typography.titleSmall)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            TextButton(onClick = { edit(operation("insert_corner", "room" to pick.room, "corner" to corner)) },
                enabled = enabled) { Text("Insert after") }
            TextButton(onClick = { edit(operation("remove_corner", "room" to pick.room, "corner" to corner)) },
                enabled = enabled && corners.size > 3) { Text("Remove corner") }
        }
    }
    if (sensor != null) key(sensor.id, sensor.name) {
        var name by rememberSaveable { mutableStateOf(sensor.name) }
        Text(sensor.id, style = MaterialTheme.typography.titleSmall)
        OutlinedTextField(name, { name = it }, Modifier.fillMaxWidth(),
            label = { Text("Thermometer name") }, singleLine = true)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            TextButton(onClick = { edit(operation("name_sensor", "sensor" to sensor.id, "name" to name)) },
                enabled = enabled && name != sensor.name) { Text("Rename thermometer") }
            TextButton(onClick = place, enabled = enabled) {
                Text(if (sensor.at == null) "Place on plan" else "Move on plan")
            }
            if (sensor.at != null) TextButton(
                onClick = { edit(operation("unplace_sensor", "sensor" to sensor.id)) }, enabled = enabled,
            ) { Text("Remove pin") }
            TextButton(onClick = { edit(operation("ignore_sensor", "sensor" to sensor.id, "ignored" to !sensor.ignored)) },
                enabled = enabled) { Text(if (sensor.ignored) "Stop ignoring" else "Ignore thermometer") }
            TextButton(onClick = { edit(operation("remove_sensor", "sensor" to sensor.id)) }, enabled = enabled) {
                Text("Clear name and placement")
            }
            if (localHistory) TextButton(onClick = { removeHistory = sensor.id }, enabled = enabled) {
                Text("Delete saved readings")
            }
        }
    }

    if (drawing.rooms.isNotEmpty() || drawing.outline.isNotEmpty()) {
        HorizontalDivider()
        Text("Rooms and walls", style = MaterialTheme.typography.titleSmall)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            drawing.rooms.forEach {
                FilterChip(pick.room == it.id, { choose(PlanPick(room = it.id)) }, { Text(it.name) }, enabled = enabled)
            }
            if (drawing.outline.isNotEmpty()) {
                FilterChip(pick.walls, { choose(PlanPick(walls = true)) }, { Text("Outer walls") }, enabled = enabled)
            }
        }
    }
    HorizontalDivider()
    Text("Thermometers", style = MaterialTheme.typography.titleSmall)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        drawing.sensors.forEach {
            val label = if (it.ignored) "${it.name} · ignored" else it.name
            FilterChip(pick.sensor == it.id, { choose(PlanPick(sensor = it.id)) }, { Text(label) }, enabled = enabled)
        }
    }
    var newId by rememberSaveable { mutableStateOf("") }
    val id = newId.trim().uppercase(Locale.ROOT)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(newId, { newId = it }, Modifier.weight(1f), label = { Text("Sensor ID") },
            placeholder = { Text("A1B2") }, singleLine = true)
        TextButton(onClick = {
            edit(operation("name_sensor", "sensor" to id, "name" to id))
            choose(PlanPick(sensor = id))
            newId = ""
        }, enabled = enabled && Regex("[0-9A-F]{4}").matches(id) && drawing.sensors.none { it.id == id }) {
            Text("Add")
        }
    }
    removeHistory?.let { id ->
        AlertDialog(
            onDismissRequest = { removeHistory = null },
            title = { Text("Delete readings for $id?") },
            text = { Text("This permanently deletes this thermometer’s readings stored on this device.") },
            confirmButton = {
                TextButton(onClick = { removeHistory = null; deleteHistory(id) }) { Text("Delete readings") }
            },
            dismissButton = { TextButton(onClick = { removeHistory = null }) { Text("Cancel") } },
        )
    }
}

private fun operation(type: String, vararg fields: Pair<String, Any?>): JSONObject =
    JSONObject().put("edit", type).apply {
        fields.forEach { (key, value) -> if (value != null) put(key, value) }
    }
