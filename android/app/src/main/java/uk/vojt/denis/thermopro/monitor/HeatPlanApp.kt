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
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.json.JSONObject

private enum class DashboardPage { Plan, Thermometers, Details }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun HeatPlanApp(
    model: HeatPlanModel,
    askPermission: () -> Unit,
    enableBluetooth: () -> Unit,
    enableLocation: () -> Unit,
    backgroundCollection: (Boolean) -> Unit,
    notificationSettings: () -> Unit,
    appSettings: () -> Unit,
    updateSystemBars: (Boolean) -> Unit,
) {
    val state by model.state.collectAsStateWithLifecycle()
    val view by model.view.collectAsStateWithLifecycle()
    val editor by model.editor.collectAsStateWithLifecycle()
    val collection by model.collection.collectAsStateWithLifecycle()
    var settings by rememberSaveable { mutableStateOf(false) }
    var activeAir by rememberSaveable(state.address) { mutableStateOf<String?>(null) }
    var signingIn by rememberSaveable(state.address) { mutableStateOf(false) }
    val air = remember(state.scene) {
        state.scene?.optJSONObject("ac_controls")?.let(AirControls::read)
    }
    val openAir: (String) -> Unit = {
        model.clearAirError()
        activeAir = it
    }
    var page by rememberSaveable { mutableStateOf(DashboardPage.Plan) }
    val dark = when (view.appearance) {
        Appearance.System -> isSystemInDarkTheme()
        Appearance.Light -> false
        Appearance.Dark -> true
    }
    SideEffect { updateSystemBars(dark) }
    MaterialTheme(colorScheme = if (dark) dashboardNight else dashboardDay) {
        editor?.let {
            PlanEditorScreen(it, state.scene, state.source == DataSource.Bluetooth, model)
            return@MaterialTheme
        }
        Scaffold(
            topBar = {
                TopAppBar(
                    title = {
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                            Image(painterResource(R.drawable.heatplan), contentDescription = null,
                                modifier = Modifier.size(32.dp).clip(MaterialTheme.shapes.small))
                            Column {
                                Text(state.scene?.optString("title")?.takeIf { it.isNotBlank() } ?: "HeatPlan",
                                    style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold,
                                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                                val subtitle = when {
                                    state.source == DataSource.Demo -> "Example home"
                                    state.source == DataSource.Bluetooth && collection.mode == CollectionMode.Running ->
                                        if (collection.scan == ScanState.Scanning) "Collecting in background" else "Collection paused"
                                    else -> state.scene?.optString("status").orEmpty()
                                }
                                if (subtitle.isNotBlank()) Text(subtitle, style = MaterialTheme.typography.labelSmall,
                                    color = if (state.source == DataSource.Demo || subtitle == "Live" ||
                                        subtitle == "Collecting in background")
                                        MaterialTheme.colorScheme.secondary else MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                    },
                    actions = {
                        if (state.source != null && state.source != DataSource.Server) {
                            TextButton(onClick = model::openPlanEditor, enabled = !state.connecting) {
                                Text("Edit plan")
                            }
                        }
                        TextButton(onClick = { settings = true }) { Text("Settings") }
                    },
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
                        TextButton(onClick = model::openPlanEditor, enabled = !state.connecting) { Text("Draw a floor plan") }
                        state.connectionError?.let { Problem(it) }
                    }
                } else {
                    if (state.source == DataSource.Bluetooth) ScanNotice(
                        collection.scan, askPermission, enableBluetooth, enableLocation, appSettings, model::updateScan,
                    )
                    if (state.source == DataSource.Bluetooth) collection.storageError?.let {
                        Problem(it, Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
                    }
                    state.error?.let { Problem(it, Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) }
                    state.scene?.let { scene ->
                        key(state.source, state.address) {
                            DashboardLayout(
                                scene, view, page, setPage = { page = it }, select = model::select,
                                layer = model::layer, timeline = model::timeline, range = model::range,
                                timelineRange = model::timelineRange, loadHistory = model::readHistory,
                                air = air, openAir = openAir,
                            )
                        }
                    } ?: if (state.error == null) {
                        CircularProgressIndicator(Modifier.padding(24.dp).size(28.dp))
                    } else Unit
                }
            }
        }
        if (settings) SettingsDialog(state, view, model, collection, backgroundCollection, notificationSettings,
            onDismiss = { settings = false })
        val unit = air?.units?.firstOrNull { it.name == activeAir }
        if (air != null && unit != null) {
            val page = air.signInPage
            if (signingIn && page != null) {
                ProxySignIn(state.address, page, state.airOperation == AirOperation.SignIn, state.airError,
                    verify = { cookies -> model.verifyAirSignIn(cookies) { signingIn = false } },
                    close = { signingIn = false; model.clearAirError() })
            } else {
                AirControlDialog(unit, air, state.address, view.fahrenheit, !state.connecting, state.airOperation, state.airError,
                    change = { field, value -> model.changeAirConditioner(unit.name, field, value) },
                    signIn = { model.clearAirError(); signingIn = true },
                    signOut = model::signOutAir,
                    close = { activeAir = null; model.clearAirError() })
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DashboardLayout(
    scene: JSONObject, view: PlanView, page: DashboardPage, setPage: (DashboardPage) -> Unit,
    select: (String) -> Unit, layer: (String) -> Unit, timeline: (Int?) -> Unit, range: (String) -> Unit,
    timelineRange: (String) -> Unit, loadHistory: suspend (String, HistorySpan) -> JSONObject?,
    air: AirControls?, openAir: (String) -> Unit,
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
                    PlanContent(scene, view, select, layer, timeline, timelineRange, air, openAir)
                }
                Column(Modifier.width(280.dp).verticalScroll(rememberScrollState())) {
                    Details(scene, view, history, air, openAir)
                }
            }
        } else if (maxWidth >= 650.dp) {
            Row(
                Modifier.fillMaxSize().padding(16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                    PlanContent(scene, view, select, layer, timeline, timelineRange, air, openAir)
                }
                Column(Modifier.width(250.dp).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    SensorList(scene, view.selection, select)
                    Details(scene, view, history, air, openAir)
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
                        }, layer, timeline, timelineRange, air, openAir)
                        DashboardPage.Thermometers -> SensorList(scene, view.selection) { id ->
                            select(id)
                            setPage(DashboardPage.Details)
                        }
                        DashboardPage.Details -> Details(scene, view, history, air, openAir)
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
    air: AirControls?, openAir: (String) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        DashboardStats(scene.optJSONArray("top")?.objects().orEmpty())
        Section {
            MapLayerControl(view.layer, layer)
            if ((scene.optJSONArray("rooms")?.length() ?: 0) > 0) {
                FloorPlan(scene, view.selection, select, openAir = openAir)
            } else {
                Text("The floor plan appears when readings are available.")
            }
            scene.optJSONObject("timeline")?.let { item ->
                Timeline(item, scene.optJSONObject("legend"), view.timelineIndex, view.timelineRange, timeline, timelineRange)
            }
            PlanLegend(scene)
        }
        air?.let {
            Section {
                Text("Air conditioners", style = MaterialTheme.typography.titleMedium)
                if (!it.connected) Text("The air conditioner service is offline.")
                it.units.forEach { unit -> AirUnitLink(unit, view.fahrenheit, openAir) }
            }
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
private fun Details(
    scene: JSONObject, view: PlanView, history: @Composable (String, String) -> Unit,
    air: AirControls?, openAir: (String) -> Unit,
) {
    val panel = scene.optJSONObject("panel")
    if (panel == null) {
        Section { Text("Select a room or thermometer.") }
        return
    }
    Section {
        Text(panel.optString("name", "Thermometer"), style = MaterialTheme.typography.titleLarge)
        val names = panel.optJSONArray("air_conditioners")
        air?.units?.filter { unit ->
            names != null && (0 until names.length()).any { names.optString(it) == unit.name }
        }?.forEach { AirUnitLink(it, view.fahrenheit, openAir) }
        if (panel.isNull("sensor")) {
            Text("This room has no assigned thermometer.")
            return@Section
        }
        val seen = panel.optString("seen")
        if (seen.isNotBlank()) Text(
            if (panel.optBoolean("silent")) "Offline · $seen" else seen,
            style = MaterialTheme.typography.labelMedium,
        )
        SensorMetrics(panel, view.fahrenheit)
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
private fun SettingsDialog(
    state: Dashboard, view: PlanView, model: HeatPlanModel, collection: CollectionStatus,
    backgroundCollection: (Boolean) -> Unit, notificationSettings: () -> Unit, onDismiss: () -> Unit,
) {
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
                Toggle("Allow HTTP for a local server", localHttp, { localHttp = it })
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
                if (state.source == DataSource.Bluetooth) {
                    if (model.supportsBackgroundCollection) {
                        Toggle("Collect in background", collection.mode == CollectionMode.Running ||
                            collection.mode == CollectionMode.Starting, backgroundCollection, canChange = !state.connecting &&
                            (collection.mode == CollectionMode.Running ||
                                collection.mode == CollectionMode.Off && collection.scan == ScanState.Scanning))
                        Text("HeatPlan posts a notification while it collects. You can stop collection from that notification.",
                            style = MaterialTheme.typography.bodySmall)
                        collection.notice?.let { Problem(it) }
                        if (collection.notificationsBlocked) {
                            TextButton(onClick = notificationSettings) { Text("Notification settings") }
                        }
                    } else {
                        Text("Keep HeatPlan open to collect Bluetooth readings on this version of Android.",
                            style = MaterialTheme.typography.bodySmall)
                    }
                    Text("Connect to an always-on server for continuous history.", style = MaterialTheme.typography.bodySmall)
                }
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
private fun Toggle(label: String, checked: Boolean, change: (Boolean) -> Unit, canChange: Boolean = true) {
    Row(Modifier.fillMaxWidth().toggleable(value = checked, enabled = canChange, role = Role.Switch, onValueChange = change),
        verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = null, enabled = canChange)
    }
}

@Composable
private fun Section(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Card(modifier.fillMaxWidth(), shape = RoundedCornerShape(18.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface)) {
        Column(Modifier.fillMaxWidth().padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp), content = content)
    }
}

@Composable
private fun Problem(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error)
}
