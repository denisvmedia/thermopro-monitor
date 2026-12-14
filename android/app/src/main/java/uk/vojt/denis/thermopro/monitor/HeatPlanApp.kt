package uk.vojt.denis.thermopro.monitor

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.json.JSONObject

private val daylight = lightColorScheme(primary = Color(0xff205e74), secondary = Color(0xff386967))
private val night = darkColorScheme(primary = Color(0xff8ad1e9), secondary = Color(0xff8ed6cd))
private enum class DashboardPage { Plan, Thermometers, Details }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun HeatPlanApp(
    model: HeatPlanModel,
    askPermission: () -> Unit,
    enableBluetooth: () -> Unit,
    enableLocation: () -> Unit,
    appSettings: () -> Unit,
) {
    val state by model.state.collectAsStateWithLifecycle()
    val view by model.view.collectAsStateWithLifecycle()
    var settings by rememberSaveable { mutableStateOf(false) }
    var page by rememberSaveable { mutableStateOf(DashboardPage.Plan) }
    val dark = when (view.appearance) {
        Appearance.System -> isSystemInDarkTheme()
        Appearance.Light -> false
        Appearance.Dark -> true
    }
    MaterialTheme(colorScheme = if (dark) night else daylight) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = {
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                            Image(painterResource(R.drawable.heatplan), contentDescription = null,
                                modifier = Modifier.size(32.dp).clip(MaterialTheme.shapes.small))
                            Column {
                                Text(state.scene?.optString("title")?.takeIf { it.isNotBlank() } ?: "HeatPlan",
                                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                                val subtitle = if (state.source == DataSource.Demo) "Example home" else
                                    state.scene?.optString("status").orEmpty()
                                if (subtitle.isNotBlank()) Text(subtitle, style = MaterialTheme.typography.labelMedium)
                            }
                        }
                    },
                    actions = { TextButton(onClick = { settings = true }) { Text("Settings") } },
                )
            },
        ) { padding ->
            Column(Modifier.fillMaxSize().padding(padding)) {
                if (state.source == null) {
                    Section(Modifier.padding(16.dp)) {
                        Text("Temperature on your floor plan", style = MaterialTheme.typography.headlineSmall)
                        Text("Read nearby ThermoPro thermometers, connect to your own server, or explore the example home.")
                        Button(onClick = model::useBluetooth, enabled = !state.connecting) { Text("Use this device’s Bluetooth") }
                        TextButton(onClick = { settings = true }) { Text("Connect to a server") }
                        TextButton(onClick = model::showDemo, enabled = !state.connecting) { Text("Explore the example home") }
                        state.connectionError?.let { Problem(it) }
                    }
                } else {
                    if (state.source == DataSource.Bluetooth) ScanNotice(
                        state.scan, askPermission, enableBluetooth, enableLocation, appSettings, model::updateScan,
                    )
                    state.error?.let { Problem(it, Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) }
                    state.scene?.let { scene ->
                        key(state.source, state.address) {
                            DashboardLayout(
                                scene, view, page, setPage = { page = it }, select = model::select,
                                layer = model::layer, timeline = model::timeline, range = model::range,
                                timelineRange = model::timelineRange, loadHistory = model::readHistory,
                            )
                        }
                    } ?: if (state.error == null) {
                        CircularProgressIndicator(Modifier.padding(24.dp).size(28.dp))
                    } else Unit
                }
            }
        }
        if (settings) SettingsDialog(state, view, model, onDismiss = { settings = false })
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DashboardLayout(
    scene: JSONObject, view: PlanView, page: DashboardPage, setPage: (DashboardPage) -> Unit,
    select: (String) -> Unit, layer: (String) -> Unit, timeline: (Int?) -> Unit, range: (String) -> Unit,
    timelineRange: (String) -> Unit, loadHistory: suspend (String, HistorySpan) -> JSONObject?,
) {
    val detailsState = rememberSaveableStateHolder()
    val history: @Composable (String, String) -> Unit = { sensor, name ->
        detailsState.SaveableStateProvider(sensor) {
            HistoryChart(sensor, name, view.fahrenheit, view.chartRange, range, loadHistory)
        }
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        if (maxWidth >= 900.dp) {
            Row(
                Modifier.fillMaxSize().padding(16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Column(Modifier.width(214.dp).verticalScroll(rememberScrollState())) {
                    SensorList(scene, view.selection, select)
                }
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                    PlanContent(scene, view, select, layer, timeline, timelineRange)
                }
                Column(Modifier.width(280.dp).verticalScroll(rememberScrollState())) {
                    Details(scene, view, history)
                }
            }
        } else if (maxWidth >= 650.dp) {
            Row(
                Modifier.fillMaxSize().padding(16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                    PlanContent(scene, view, select, layer, timeline, timelineRange)
                }
                Column(Modifier.width(250.dp).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    SensorList(scene, view.selection, select)
                    Details(scene, view, history)
                }
            }
        } else {
            BackHandler(enabled = page != DashboardPage.Plan) { setPage(DashboardPage.Plan) }
            Column {
                PrimaryTabRow(selectedTabIndex = page.ordinal) {
                    DashboardPage.entries.forEach { choice ->
                        Tab(selected = choice == page, onClick = { setPage(choice) }, text = { Text(choice.name) })
                    }
                }
                Column(
                    Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    when (page) {
                        DashboardPage.Plan -> PlanContent(scene, view, { id ->
                            select(id)
                            setPage(DashboardPage.Details)
                        }, layer, timeline, timelineRange)
                        DashboardPage.Thermometers -> SensorList(scene, view.selection) { id ->
                            select(id)
                            setPage(DashboardPage.Details)
                        }
                        DashboardPage.Details -> Details(scene, view, history)
                    }
                }
            }
        }
    }
}

@Composable
private fun PlanContent(
    scene: JSONObject, view: PlanView, select: (String) -> Unit,
    layer: (String) -> Unit, timeline: (Int?) -> Unit, timelineRange: (String) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        scene.optJSONArray("top")?.objects().orEmpty().chunked(2).forEach { row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { tile ->
                    Card(Modifier.weight(1f)) {
                        Column(Modifier.padding(12.dp)) {
                            Text(tile.optString("value"), style = MaterialTheme.typography.titleLarge)
                            Text(tile.optString("label"), style = MaterialTheme.typography.labelMedium)
                        }
                    }
                }
            }
        }
        Section {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(view.layer == "t", { layer("t") }, { Text("Temperature") })
                FilterChip(view.layer == "h", { layer("h") }, { Text("Humidity") })
            }
            if ((scene.optJSONArray("rooms")?.length() ?: 0) > 0) {
                FloorPlan(scene, view.selection, select)
            } else {
                Text("The floor plan appears when readings are available.")
            }
        }
        scene.optJSONObject("timeline")?.let { item ->
            Section { Timeline(item, view.timelineIndex, view.timelineRange, timeline, timelineRange) }
        }
    }
}

@Composable
private fun SensorList(scene: JSONObject, selected: String?, select: (String) -> Unit) {
    val pins = scene.optJSONArray("pins")?.objects().orEmpty().associateBy { it.optString("sensor") }
    val names = scene.optJSONArray("thermometers")?.objects().orEmpty()
    val entries = if (names.isEmpty()) pins.mapValues { (_, pin) -> pin.optString("title") }
        else names.associate { it.optString("id") to it.optString("name") }
    Section {
        Text("Thermometers", style = MaterialTheme.typography.titleMedium)
        if (entries.isEmpty()) Text("No thermometers have been heard yet.")
        entries.forEach { (id, name) ->
            val pin = pins[id]
            Row(
                Modifier.fillMaxWidth().clip(MaterialTheme.shapes.small)
                    .background(if (id == selected) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent)
                    .clickable { select(id) }.padding(vertical = 8.dp, horizontal = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(name.ifBlank { id }, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        if (pin?.optBoolean("stale") == true) "$id · Offline" else id,
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                pin?.let {
                    Text("${it.optString("text")}  ${it.optString("sub")}", style = MaterialTheme.typography.labelLarge)
                }
            }
        }
    }
}

@Composable
private fun Details(scene: JSONObject, view: PlanView, history: @Composable (String, String) -> Unit) {
    val panel = scene.optJSONObject("panel")
    if (panel == null) {
        Section { Text("Select a room or thermometer.") }
        return
    }
    Section {
        Text(panel.optString("name", "Thermometer"), style = MaterialTheme.typography.titleLarge)
        if (panel.isNull("sensor")) {
            Text("This room has no assigned thermometer.")
            return@Section
        }
        val seen = panel.optString("seen")
        if (seen.isNotBlank()) Text(
            if (panel.optBoolean("silent")) "Offline · $seen" else seen,
            style = MaterialTheme.typography.labelMedium,
        )
        val unit = if (view.fahrenheit) "°F" else "°C"
        Text("${panel.optString("temperature", "–")}$unit · ${panel.optString("humidity", "–")}",
            style = MaterialTheme.typography.headlineSmall)
        val fields = listOf(
            "Battery" to if (panel.isNull("battery")) "–" else "${panel.optInt("battery")}%",
            "Signal" to if (panel.isNull("rssi")) "–" else "${panel.optInt("rssi")} dBm",
            "Dew point" to panel.optString("dew_point", "–"),
            "Water in air" to panel.optString("water", "–"),
        )
        fields.forEach { (label, value) ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(label, style = MaterialTheme.typography.bodyMedium)
                Text(value, style = MaterialTheme.typography.bodyMedium)
            }
        }
        history(panel.getString("sensor"), panel.optString("name", "Thermometer"))
    }
}

@Composable
private fun ScanNotice(
    state: ScanState, ask: () -> Unit, bluetooth: () -> Unit, location: () -> Unit,
    settings: () -> Unit, retry: () -> Unit,
) {
    if (state == ScanState.Scanning || state == ScanState.Stopped) return
    Section(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) {
        when (state) {
            ScanState.PermissionRequired -> {
                Text("Allow nearby-device access to read ThermoPro thermometers.")
                Row {
                    TextButton(onClick = ask) { Text("Allow Bluetooth") }
                    TextButton(onClick = settings) { Text("App permissions") }
                }
            }
            ScanState.BluetoothOff -> {
                Text("Bluetooth is off.")
                TextButton(onClick = bluetooth) { Text("Turn on Bluetooth") }
            }
            ScanState.LocationOff -> {
                Text("This version of Android requires Location to be on for Bluetooth discovery.")
                TextButton(onClick = location) { Text("Location settings") }
            }
            ScanState.Unavailable -> Text("Bluetooth LE is unavailable on this device. You can connect to a server.")
            ScanState.Failed -> {
                Text("Android stopped the Bluetooth scan.")
                TextButton(onClick = retry) { Text("Retry scan") }
            }
            else -> Unit
        }
    }
}

@Composable
private fun SettingsDialog(state: Dashboard, view: PlanView, model: HeatPlanModel, onDismiss: () -> Unit) {
    var address by rememberSaveable { mutableStateOf(state.address) }
    var localHttp by rememberSaveable { mutableStateOf(state.allowLocalHttp) }
    var showLicenses by rememberSaveable { mutableStateOf(false) }
    val importPlan = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        it?.let(model::importPlan)
    }
    val exportPlan = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) {
        it?.let(model::exportPlan)
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Settings") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Readings from", style = MaterialTheme.typography.titleSmall)
                TextButton(onClick = { model.useBluetooth(); onDismiss() }, enabled = !state.connecting) {
                    Text("This device’s Bluetooth")
                }
                OutlinedTextField(
                    value = address, onValueChange = { address = it }, label = { Text("Server address") },
                    singleLine = true, modifier = Modifier.fillMaxWidth(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                )
                Toggle("Allow HTTP for a local server", localHttp) { localHttp = it }
                Button(onClick = { model.connect(address, localHttp) }, enabled = !state.connecting && address.isNotBlank()) {
                    Text(if (state.connecting) "Checking server…" else "Connect")
                }
                state.connectionError?.let { Problem(it) }
                if (state.source == DataSource.Server && state.address.isNotBlank()) {
                    Text("Connected to ${state.address}", style = MaterialTheme.typography.bodySmall)
                }
                if (state.source != DataSource.Server) {
                    Text("Floor plan", style = MaterialTheme.typography.titleSmall)
                    Row {
                        TextButton(onClick = { importPlan.launch(arrayOf("application/json", "text/plain")) },
                            enabled = !state.connecting) { Text("Import JSON") }
                        TextButton(onClick = { exportPlan.launch("HeatPlan.json") },
                            enabled = !state.connecting) { Text("Export JSON") }
                    }
                    state.fileMessage?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                }
                Text("Appearance", style = MaterialTheme.typography.titleSmall)
                Appearance.entries.forEach { choice ->
                    Row(verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth().clickable { model.appearance(choice) }) {
                        RadioButton(selected = view.appearance == choice, onClick = { model.appearance(choice) })
                        Text(choice.name)
                    }
                }
                Toggle("Show Fahrenheit", view.fahrenheit, model::fahrenheit)
                Text("Keep HeatPlan in front for Bluetooth collection. For continuous history, connect to an always-on server.",
                    style = MaterialTheme.typography.bodySmall)
                TextButton(onClick = { model.showDemo(); onDismiss() }, enabled = !state.connecting) {
                    Text("Explore the example home")
                }
                TextButton(onClick = { showLicenses = true }) { Text("About and licenses") }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Done") } },
    )
    if (showLicenses) Licenses { showLicenses = false }
}

@Composable
private fun Licenses(close: () -> Unit) {
    val context = LocalContext.current
    val licenses = remember {
        runCatching { context.assets.open("licenses.json").bufferedReader().use { JSONObject(it.readText()) } }.getOrNull()
    }
    AlertDialog(
        onDismissRequest = close,
        title = { Text("HeatPlan ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("HeatPlan is an independent app. ThermoPro is a trademark of its owner.")
                Text("AndroidX, Kotlin, and JNA are available under the Apache 2.0 license.")
                licenses?.optJSONArray("components")?.objects()?.forEach { component ->
                    Text("${component.optString("name")} ${component.optString("version")} · ${component.optString("license")}",
                        style = MaterialTheme.typography.labelMedium)
                    Text(licenses.optJSONArray("texts")?.optString(component.optInt("text")).orEmpty(),
                        style = MaterialTheme.typography.bodySmall)
                }
            }
        },
        confirmButton = { TextButton(onClick = close) { Text("Done") } },
    )
}

@Composable
private fun Toggle(label: String, enabled: Boolean, change: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f))
        Switch(checked = enabled, onCheckedChange = change)
    }
}

@Composable
private fun Section(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Card(modifier.fillMaxWidth()) {
        Column(Modifier.fillMaxWidth().padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp), content = content)
    }
}

@Composable
private fun Problem(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error)
}
