package uk.vojt.denis.thermopro.monitor

import android.os.Build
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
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
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.launch
import org.json.JSONObject
import uniffi.thermopro_ffi.weatherNotice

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
    val serverUnavailable = state.serverUnavailable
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
                    expandedHeight = 48.dp,
                    colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
                    title = {
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                            Image(painterResource(R.drawable.heatplan), contentDescription = null,
                                modifier = Modifier.size(24.dp).clip(MaterialTheme.shapes.small))
                            Column {
                                Text("HeatPlan",
                                    style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold,
                                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                                val subtitle = when {
                                    state.source == DataSource.Bluetooth && collection.mode == CollectionMode.Running ->
                                        if (collection.scan == ScanState.Scanning) "Collecting in background" else "Collection paused"
                                    else -> ""
                                }
                                if (subtitle.isNotBlank()) Text(subtitle, style = MaterialTheme.typography.labelSmall,
                                    color = if (subtitle == "Collecting in background")
                                        MaterialTheme.colorScheme.secondary else MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                    },
                    actions = {
                        TextButton(onClick = { settings = true },
                            enabled = state.deviceOperation != DeviceOperation.Resetting && !state.resetPending) {
                            Text("Settings")
                        }
                    },
                )
            },
            containerColor = MaterialTheme.colorScheme.background,
        ) { padding ->
            Column(Modifier.fillMaxSize().padding(padding)) {
                if (state.deviceOperation == DeviceOperation.Resetting) {
                    Section(Modifier.padding(16.dp)) { Text("Resetting HeatPlan…") }
                } else if (state.resetPending) {
                    Section(Modifier.padding(16.dp)) {
                        Text("HeatPlan could not finish resetting.")
                        state.connectionError?.let { Problem(it) }
                        Button(onClick = { model.resetDevice() }) { Text("Retry reset") }
                    }
                } else if (state.source == null) {
                    Section(Modifier.padding(16.dp)) {
                        Text("Temperature on your floor plan", style = MaterialTheme.typography.headlineSmall)
                        Text("Read nearby ThermoPro thermometers, connect to your own server, or explore the example home.")
                        Button(onClick = model::useBluetooth, enabled = !state.dataBusy) { Text("Use this device’s Bluetooth") }
                        TextButton(onClick = { settings = true }) { Text("Connect to a server") }
                        TextButton(onClick = model::showDemo, enabled = !state.dataBusy) { Text("Explore the example home") }
                        TextButton(onClick = model::openPlanEditor, enabled = !state.dataBusy) { Text("Draw a floor plan") }
                        state.connectionError?.let { Problem(it) }
                    }
                } else {
                    if (state.source == DataSource.Bluetooth) ScanNotice(
                        collection.scan, askPermission, enableBluetooth, enableLocation, appSettings, model::updateScan,
                    )
                    if (state.source == DataSource.Bluetooth) collection.storageError?.let {
                        Problem(it, Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
                    }
                    if (serverUnavailable) {
                        val title = "Server readings unavailable"
                        val detail = if (state.scene == null) "HeatPlan will try again automatically."
                            else "Showing the last received readings. HeatPlan will try again automatically."
                        Section(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)
                            .clearAndSetSemantics {
                                contentDescription = "$title. $detail"
                                liveRegion = LiveRegionMode.Polite
                            }, spacing = 4.dp) {
                            Problem(title)
                            Text(detail, style = MaterialTheme.typography.bodyMedium)
                        }
                    } else {
                        state.error?.let { Problem(it, Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) }
                    }
                    state.scene?.let { scene ->
                        key(state.source, state.address) {
                            DashboardLayout(
                                scene, view, select = model::select,
                                layer = model::layer, timeline = model::timeline, range = model::range,
                                timelineRange = model::timelineRange, loadHistory = model::readHistory,
                                air = air, openAir = openAir,
                                example = state.source == DataSource.Demo,
                                serverUnavailable = serverUnavailable,
                                editPlan = if (state.source == DataSource.Server) null else model::openPlanEditor,
                                editEnabled = !state.dataBusy,
                            )
                        }
                    } ?: if (state.error == null) {
                        CircularProgressIndicator(Modifier.padding(24.dp).size(28.dp))
                    } else Unit
                }
            }
        }
        if (settings && state.deviceOperation != DeviceOperation.Resetting && !state.resetPending) {
            SettingsDialog(state, view, model, collection, backgroundCollection, notificationSettings,
                onDismiss = { settings = false })
        }
        val unit = air?.units?.firstOrNull { it.name == activeAir }
        if (air != null && unit != null) {
            val page = air.signInPage
            if (signingIn && page != null) {
                ProxySignIn(state.address, page, state.airOperation == AirOperation.SignIn, state.airError,
                    verify = { cookies -> model.verifyAirSignIn(cookies) { signingIn = false } },
                    close = { signingIn = false; model.clearAirError() })
            } else {
                AirControlDialog(unit, air, state.address, view.fahrenheit, !state.connecting, state.airOperation, state.airError,
                    serverUnavailable = serverUnavailable,
                    change = { field, value -> model.changeAirConditioner(unit.name, field, value) },
                    signIn = { model.clearAirError(); signingIn = true },
                    signOut = model::signOutAir,
                    close = { activeAir = null; model.clearAirError() })
            }
        }
    }
}

@Composable
private fun DashboardLayout(
    scene: JSONObject, view: PlanView, select: (String) -> Unit, layer: (String) -> Unit,
    timeline: (Int?) -> Unit, range: (String) -> Unit,
    timelineRange: (String) -> Unit, loadHistory: suspend (String, HistorySpan) -> JSONObject?,
    air: AirControls?, openAir: (String) -> Unit,
    example: Boolean, serverUnavailable: Boolean, editPlan: (() -> Unit)?, editEnabled: Boolean,
) {
    val paneState = rememberSaveableStateHolder()
    // Keep the active panes composed when resizing moves them between columns.
    val movePlan = remember { movableContentOf<@Composable () -> Unit> { it() } }
    val moveHistory = remember { movableContentOf<@Composable () -> Unit> { it() } }
    BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        val twoPanes = maxWidth >= 720.dp
        val showSensorList = maxWidth >= 1120.dp
        val shortTwoPanes = twoPanes && maxHeight < 650.dp
        val compactMetrics = maxHeight < 760.dp
        val history: @Composable (String, String) -> Unit = { sensor, name ->
            moveHistory {
                paneState.SaveableStateProvider("history:$sensor") {
                    val plotHeight = if (shortTwoPanes) 104.dp else 138.dp
                    HistoryChart(sensor, name, view.fahrenheit, view.chartRange, range, plotHeight, loadHistory)
                }
            }
        }
        val dashboardWidth = maxWidth.coerceAtMost(1360.dp)
        val detailWidth = (dashboardWidth * if (showSensorList) .34f else .38f).coerceIn(310.dp, 520.dp)
        val outer = Modifier.widthIn(max = dashboardWidth).fillMaxSize().padding(horizontal = 14.dp)
        val detailHeader = remember { BringIntoViewRequester() }
        val scope = rememberCoroutineScope()
        var showThermometers by rememberSaveable { mutableStateOf(false) }
        var card by rememberSaveable { mutableStateOf<String?>(null) }
        val openComfort: (String) -> Unit = { card = it }
        LaunchedEffect(showSensorList) {
            if (showSensorList) showThermometers = false
        }
        val showReading: (String) -> Unit = { id ->
            select(id)
            if (!twoPanes) scope.launch { detailHeader.bringIntoView() }
        }
        val plan: @Composable (Dp, Boolean) -> Unit = { stageHeight, fillStage ->
            movePlan {
                paneState.SaveableStateProvider("plan") {
                    PlanContent(scene, view, showReading, layer, timeline, timelineRange, openAir,
                        example, serverUnavailable, editPlan, editEnabled, stageHeight, fillStage, openComfort,
                        openThermometers = if (showSensorList) null else ({ showThermometers = true }))
                }
            }
        }
        val tiles = scene.optJSONArray("top")?.objects().orEmpty()
        val outdoor = scene.optJSONObject("outdoor")?.takeUnless { serverUnavailable }
        val openOutdoor = { card = OutdoorCard }
        if (twoPanes) {
            Column(outer.padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                DashboardStats(tiles, serverUnavailable, outdoor, openOutdoor)
                Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    if (showSensorList) {
                        Section(Modifier.width(208.dp), radius = 22.dp, inset = 10.dp) {
                            Text("Thermometers", Modifier.padding(horizontal = 5.dp),
                                style = MaterialTheme.typography.titleSmall)
                            Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
                                SensorRows(scene, view.selection, serverUnavailable, showReading)
                            }
                        }
                    }
                    BoxWithConstraints(Modifier.weight(1f)) {
                        // Leave space for the title, controls, timeline, and legend in the same card.
                        val stageHeight = (maxHeight - 240.dp).coerceAtLeast(144.dp)
                        Column(Modifier.verticalScroll(rememberScrollState()),
                            verticalArrangement = Arrangement.spacedBy(14.dp)) {
                            plan(stageHeight, true)
                            AirUnitList(air, view.fahrenheit, openAir)
                        }
                    }
                    Column(Modifier.width(detailWidth).verticalScroll(rememberScrollState())) {
                        Details(scene, view, history, air, openAir, serverUnavailable, openComfort, compactMetrics = compactMetrics)
                    }
                }
            }
        } else {
            Column(
                outer.verticalScroll(rememberScrollState()).padding(top = 8.dp, bottom = 20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                DashboardStats(tiles, serverUnavailable, outdoor, openOutdoor)
                plan(380.dp, false)
                Details(scene, view, history, air, openAir, serverUnavailable, openComfort, Modifier.bringIntoViewRequester(detailHeader))
                AirUnitList(air, view.fahrenheit, openAir)
            }
        }
        card?.takeUnless { serverUnavailable }?.let { ComfortSheet(scene, it) { card = null } }
        if (showThermometers && !showSensorList) {
            AlertDialog(
                onDismissRequest = { showThermometers = false },
                title = { Text("Thermometers") },
                text = {
                    Column(Modifier.verticalScroll(rememberScrollState())) {
                            SensorRows(scene, view.selection, serverUnavailable) { id ->
                            showThermometers = false
                            showReading(id)
                        }
                    }
                },
                confirmButton = {
                    TextButton(onClick = { showThermometers = false }) { Text("Done") }
                },
            )
        }
    }
}

@Composable
private fun PlanContent(
    scene: JSONObject, view: PlanView, select: (String) -> Unit,
    layer: (String) -> Unit, timeline: (Int?) -> Unit, timelineRange: (String) -> Unit,
    openAir: (String) -> Unit,
    example: Boolean, serverUnavailable: Boolean, editPlan: (() -> Unit)?, editEnabled: Boolean,
    stageHeight: Dp, fillStage: Boolean, openComfort: (String) -> Unit,
    openThermometers: (() -> Unit)?,
) {
    Section(radius = 22.dp, spacing = 6.dp) {
        val title: @Composable (Modifier) -> Unit = { modifier ->
            val status = when {
                serverUnavailable -> "Last received"
                example -> "Example"
                else -> scene.optString("status")
            }
            Row(modifier, verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                Text(scene.optString("title").ifBlank { "Floor plan" },
                    Modifier.weight(1f, fill = false), fontSize = 17.sp, fontWeight = FontWeight.SemiBold,
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (status.isNotBlank()) Text(status, style = MaterialTheme.typography.labelSmall,
                    color = if (example || status == "Live") MaterialTheme.colorScheme.secondary
                        else MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        val controls: @Composable (Modifier) -> Unit = { modifier ->
            Row(modifier, horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically) {
                val home = scene.optJSONObject("tips")
                val tips = home?.optJSONArray("tips")?.length() ?: 0
                // Tips follow from what is measured now, so not from the last received readings.
                if (!serverUnavailable && (tips > 0 || (home?.optJSONArray("needs")?.length() ?: 0) > 0)) {
                    HomeTipsButton(tips) { openComfort(HomeTips) }
                }
                editPlan?.let { EditPlanButton(it, editEnabled) }
                MapLayerControl(view.layer, layer, Modifier.weight(1f))
            }
        }
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            if (maxWidth >= 500.dp && openThermometers == null) {
                Row(verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    title(Modifier.weight(1f))
                    controls(Modifier.width(310.dp))
                }
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        title(Modifier.weight(1f))
                        openThermometers?.let { open ->
                            TextButton(onClick = open) {
                                Text("Thermometers", style = MaterialTheme.typography.labelMedium)
                            }
                        }
                    }
                    controls(Modifier.fillMaxWidth())
                }
            }
        }
        if ((scene.optJSONArray("rooms")?.length() ?: 0) > 0) {
            FloorPlan(scene, view.selection, select, maxStageHeight = stageHeight, fillStage = fillStage,
                openAir = openAir, serverUnavailable = serverUnavailable, openComfort = openComfort)
        } else {
            Text("The floor plan appears when readings are available.")
        }
        scene.optJSONObject("timeline")?.let { item ->
            Timeline(item, scene.optJSONObject("legend"), view.timelineIndex, view.timelineRange, timeline, timelineRange)
        }
        PlanLegend(scene)
    }
}

@Composable
private fun AirUnitList(air: AirControls?, fahrenheit: Boolean, openAir: (String) -> Unit, modifier: Modifier = Modifier) {
    if (air == null) return
    Section(modifier) {
        Text("Air conditioners", style = MaterialTheme.typography.titleMedium)
        if (!air.connected) Text("The air conditioner service is offline.")
        air.units.forEach { unit -> AirUnitLink(unit, fahrenheit, openAir) }
    }
}

@Composable
private fun SensorRows(scene: JSONObject, selected: String?, serverUnavailable: Boolean, select: (String) -> Unit) {
    val pins = scene.optJSONArray("pins")?.objects().orEmpty().associateBy { it.optString("sensor") }
    val names = scene.optJSONArray("thermometers")?.objects().orEmpty()
    val entries = if (names.isEmpty()) pins.mapValues { (_, pin) -> pin.optString("title") }
        else names.associate { it.optString("id") to it.optString("name") }
    Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (entries.isEmpty()) Text("No thermometers have been heard yet.")
        entries.forEach { (id, name) ->
            val pin = pins[id]
            Row(
                Modifier.fillMaxWidth().clip(MaterialTheme.shapes.small)
                    .background(if (id == selected) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent)
                    .selectable(selected = id == selected, onClick = { select(id) })
                    .padding(vertical = 8.dp, horizontal = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Column(Modifier.weight(1f)) {
                    Text(name.ifBlank { id }, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        when {
                            serverUnavailable && pin != null -> "$id · Last received"
                            pin?.optBoolean("stale") == true -> "$id · Offline"
                            else -> id
                        },
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                pin?.let {
                    Text("${it.optString("text")}  ${it.optString("sub")}",
                        style = MaterialTheme.typography.labelMedium, maxLines = 1)
                }
            }
        }
    }
}

@Composable
private fun Details(
    scene: JSONObject, view: PlanView, history: @Composable (String, String) -> Unit,
    air: AirControls?, openAir: (String) -> Unit, serverUnavailable: Boolean, openComfort: (String) -> Unit, headerModifier: Modifier = Modifier,
    compactMetrics: Boolean = false,
) {
    val panel = scene.optJSONObject("panel")
    if (panel == null) {
        Section { Text("Select a room or thermometer.", headerModifier) }
        return
    }
    Section(radius = 22.dp, inset = 16.dp, spacing = 10.dp) {
        SensorHeading(panel, headerModifier, serverUnavailable)
        val room = panel.optString("room")
        scene.roomComfort(room)?.takeUnless { serverUnavailable }?.let { ComfortSummary(it) { openComfort(room) } }
        if (panel.isNull("sensor")) {
            Text("This room has no assigned thermometer.")
        } else {
            SensorMetrics(panel, view.fahrenheit, compactMetrics)
            history(panel.getString("sensor"), panel.optString("name", "Thermometer"))
        }
        val names = panel.optJSONArray("air_conditioners")
        air?.units?.filter { unit ->
            names != null && (0 until names.length()).any { names.optString(it) == unit.name }
        }?.forEach { AirUnitLink(it, view.fahrenheit, openAir) }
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
                val nearbyDevices = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
                Text(
                    if (nearbyDevices) "Allow Nearby devices access to read ThermoPro thermometers."
                    else "This version of Android requires Location permission to find Bluetooth thermometers.",
                )
                Row {
                    TextButton(onClick = ask) { Text(if (nearbyDevices) "Allow Bluetooth" else "Allow Location") }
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
    var confirmReset by rememberSaveable { mutableStateOf(false) }
    var eraseHistory by rememberSaveable { mutableStateOf(false) }
    val importPlan = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        it?.let(model::importPlan)
    }
    val exportPlan = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) {
        it?.let(model::exportPlan)
    }
    val exportHistory = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) {
        it?.let(model::exportHistory)
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Settings") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Readings from", style = MaterialTheme.typography.titleSmall)
                TextButton(onClick = { model.useBluetooth(); onDismiss() }, enabled = !state.dataBusy) {
                    Text("This device’s Bluetooth")
                }
                OutlinedTextField(
                    value = address, onValueChange = { address = it }, label = { Text("Server address") },
                    singleLine = true, modifier = Modifier.fillMaxWidth(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                )
                Toggle("Allow HTTP for a local server", localHttp, { localHttp = it })
                Button(onClick = { model.connect(address, localHttp) }, enabled = !state.dataBusy && address.isNotBlank()) {
                    Text(if (state.connecting) "Checking server…" else "Connect")
                }
                state.connectionError?.let { Problem(it) }
                if (state.source == DataSource.Server && state.address.isNotBlank()) {
                    Text(
                        if (state.serverUnavailable) "Server unavailable at ${state.address}"
                        else "Connected to ${state.address}",
                        style = MaterialTheme.typography.bodySmall,
                    )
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
                            collection.mode == CollectionMode.Starting, backgroundCollection, canChange = !state.dataBusy &&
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
                if (state.source != DataSource.Demo) {
                    val weather by model.weather.collectAsStateWithLifecycle()
                    WeatherSettings(weather, state.source == DataSource.Server, ::weatherNotice,
                        model::useWeather) { model.useWeather("", "") }
                }
                Text("Local data", style = MaterialTheme.typography.titleSmall)
                if (state.source != DataSource.Server) {
                    Row {
                        TextButton(onClick = { importPlan.launch(arrayOf("application/json", "text/plain")) },
                            enabled = !state.dataBusy) { Text("Import plan") }
                        TextButton(onClick = { exportPlan.launch("HeatPlan.json") },
                            enabled = !state.dataBusy) { Text("Export plan") }
                    }
                }
                TextButton(onClick = { exportHistory.launch("HeatPlan history.csv") }, enabled = !state.dataBusy) {
                    Text(if (state.deviceOperation == DeviceOperation.Exporting) "Exporting…" else "Export local history as CSV")
                }
                state.fileMessage?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                TextButton(
                    onClick = { eraseHistory = false; confirmReset = true },
                    enabled = !state.dataBusy && state.airOperation == null,
                ) { Text("Reset HeatPlan…", color = MaterialTheme.colorScheme.error) }
                TextButton(onClick = { model.showDemo(); onDismiss() }, enabled = !state.dataBusy) {
                    Text("Explore the example home")
                }
                TextButton(onClick = { showLicenses = true }) { Text("About and licenses") }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Done") } },
    )
    if (showLicenses) Licenses { showLicenses = false }
    if (confirmReset) {
        AlertDialog(
            onDismissRequest = { confirmReset = false },
            title = { Text("Reset HeatPlan?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("This clears the saved plan, trace image, preferences, and server sign-ins on this device.")
                    Toggle("Also delete local history", eraseHistory, { eraseHistory = it })
                    if (eraseHistory) Text("Deleting local readings cannot be undone.")
                }
            },
            dismissButton = { TextButton(onClick = { confirmReset = false }) { Text("Cancel") } },
            confirmButton = {
                TextButton(onClick = {
                    confirmReset = false
                    model.resetDevice(eraseHistory)
                    onDismiss()
                }) {
                    Text(if (eraseHistory) "Reset and delete history" else "Reset",
                        color = MaterialTheme.colorScheme.error)
                }
            },
        )
    }
}

@Composable
private fun Licenses(close: () -> Unit) {
    val context = LocalContext.current
    val uriHandler = LocalUriHandler.current
    var privacyLinkUnavailable by remember { mutableStateOf(false) }
    var showAppLicense by rememberSaveable { mutableStateOf(false) }
    val privacyUrl = "https://github.com/denisvmedia/thermopro-monitor/blob/main/docs/privacy.md"
    val appLicense = remember {
        runCatching { context.assets.open("heatplan-license.txt").bufferedReader().use { it.readText() } }.getOrNull()
    }
    val licenses = remember {
        runCatching { context.assets.open("licenses.json").bufferedReader().use { JSONObject(it.readText()) } }.getOrNull()
    }
    AlertDialog(
        onDismissRequest = close,
        title = { Text("HeatPlan ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("HeatPlan is an independent app. ThermoPro is a trademark of its owner.")
                TextButton(onClick = {
                    try {
                        uriHandler.openUri(privacyUrl)
                    } catch (_: IllegalArgumentException) {
                        privacyLinkUnavailable = true
                    }
                }) { Text("Privacy policy") }
                if (privacyLinkUnavailable) Text(privacyUrl, style = MaterialTheme.typography.bodySmall)
                TextButton(onClick = { showAppLicense = !showAppLicense }) {
                    Text(if (showAppLicense) "Hide HeatPlan license" else "PolyForm Strict License 1.0.0")
                }
                if (showAppLicense) Text(
                    appLicense ?: "The HeatPlan license text is unavailable.",
                    style = MaterialTheme.typography.bodySmall,
                )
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
private fun Section(
    modifier: Modifier = Modifier,
    radius: Dp = 18.dp,
    inset: Dp = 12.dp,
    spacing: Dp = 8.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    Card(modifier.fillMaxWidth(), shape = RoundedCornerShape(radius),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface)) {
        Column(Modifier.fillMaxWidth().padding(inset), verticalArrangement = Arrangement.spacedBy(spacing), content = content)
    }
}

@Composable
private fun Problem(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error)
}
