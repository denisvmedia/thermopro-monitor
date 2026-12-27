package uk.vojt.denis.thermopro.monitor

import android.graphics.BitmapFactory
import androidx.annotation.DrawableRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONArray
import org.json.JSONObject
import uniffi.thermopro_ffi.figurePicture

// How each room feels, as web/index.html draws it (faceSVG, drawComfort, drawCard). The shared core
// decides everything; this only draws it.

/** The card with the tips of the whole home, where a room's card has the room's ID. */
internal const val HomeTips = ""

/** The card about the weather outside. No room has such an ID. */
internal const val OutdoorCard = "\noutdoor"

private val badge = Color(0xdb0a101a)

/** The page's colors for data: the badge is dark in both themes. */
private fun faceColor(level: String) = when (level) {
    "good", "ok" -> Color(0xff6fe0b0)
    "fair", "warn" -> Color(0xffffcf5a)
    "poor", "bad" -> Color(0xffff5d6c)
    "unknown" -> Color(0xff8ea3bd)
    else -> Color.White.copy(alpha = .28f)
}

/** The same for text on a card. */
@Composable
private fun inkColor(level: String): Color {
    val colors = MaterialTheme.colorScheme
    return when (level) {
        "good", "ok" -> colors.secondary
        "fair", "warn" -> if (colors.surface.luminance() > .5f) Color(0xff8a5a00) else Color(0xffffcf5a)
        "poor", "bad" -> colors.error
        else -> colors.onSurfaceVariant
    }
}

@DrawableRes
internal fun comfortIcon(icon: String): Int = when (icon) {
    "i-window" -> R.drawable.ic_dashboard_window
    "i-flame" -> R.drawable.ic_dashboard_flame
    "i-cooler" -> R.drawable.ic_dashboard_cooler
    "i-snow" -> R.drawable.ic_dashboard_snow
    "i-power" -> R.drawable.ic_dashboard_power
    "i-shade" -> R.drawable.ic_dashboard_shade
    "i-mist" -> R.drawable.ic_dashboard_mist
    "i-dry" -> R.drawable.ic_dashboard_dry
    "i-therm" -> R.drawable.ic_dashboard_temperature
    "i-drop" -> R.drawable.ic_dashboard_humidity
    "i-co2" -> R.drawable.ic_dashboard_co2
    "i-cloud" -> R.drawable.ic_dashboard_cloud
    "i-bat" -> R.drawable.ic_dashboard_battery
    "i-shirt" -> R.drawable.ic_dashboard_shirt
    "i-coat" -> R.drawable.ic_dashboard_coat
    "i-umbrella" -> R.drawable.ic_dashboard_umbrella
    "i-wind" -> R.drawable.ic_dashboard_wind
    "i-sun" -> R.drawable.ic_dashboard_sun
    "i-bolt" -> R.drawable.ic_dashboard_bolt
    else -> R.drawable.ic_dashboard_bulb
}

private fun JSONObject.list(name: String): List<JSONObject> = optJSONArray(name)?.objects().orEmpty()
private fun JSONArray?.names(): String = this?.let { (0 until it.length()).joinToString(", ", transform = it::optString) }.orEmpty()

internal fun JSONObject.roomComfort(id: String): JSONObject? =
    list("rooms").firstOrNull { it.optString("id") == id }?.optJSONObject("comfort")

/** The face in a ring: a room's temperature, humidity and CO₂, or the four parts of the weather. */
@Composable
internal fun ComfortFace(comfort: JSONObject, size: Dp) {
    val level = comfort.optString("level")
    val ink = faceColor(level)
    val factors = comfort.list("factors")
    Canvas(Modifier.size(size)) {
        val unit = this.size.minDimension / 22
        translate(center.x, center.y) {
            scale(unit, unit, Offset.Zero) {
                drawCircle(badge, 11f, Offset.Zero)
                val weather = factors.size == 4
                val starts = if (weather) listOf(188f, 278f, 8f, 98f) else listOf(158f, 278f, 38f)
                for ((factor, start) in factors.zip(starts)) {
                    drawArc(faceColor(factor.optString("state")), start, if (weather) 74f else 104f, false,
                        Offset(-8.6f, -8.6f), Size(17.2f, 17.2f), style = Stroke(2.1f, cap = StrokeCap.Round))
                }
                val mouth = Path().apply {
                    when (level) {
                        "good" -> { moveTo(-3.2f, 1.5f); quadraticTo(0f, 5.2f, 3.2f, 1.5f) }
                        "fair" -> { moveTo(-2.8f, 2.7f); lineTo(2.8f, 2.7f) }
                        "poor" -> { moveTo(-3.2f, 4f); quadraticTo(0f, .5f, 3.2f, 4f) }
                        else -> { moveTo(0f, -3f); lineTo(0f, 3f); moveTo(-3f, 0f); lineTo(3f, 0f) }
                    }
                }
                drawPath(mouth, ink, style = Stroke(1.5f, cap = StrokeCap.Round))
                if (level != "unknown") {
                    drawCircle(ink, 1.1f, Offset(-2.5f, -1.8f))
                    drawCircle(ink, 1.1f, Offset(2.5f, -1.8f))
                }
            }
        }
    }
}

/** A room's badge on the plan: the face, and the sign of the first tip. */
@Composable
internal fun ComfortBadge(room: String, comfort: JSONObject, height: Dp, modifier: Modifier, open: () -> Unit) {
    val tip = comfort.list("tips").firstOrNull()
    val title = "$room: ${comfort.optString("title")}" + tip?.let { ". ${it.optString("title")}" }.orEmpty()
    Row(
        modifier.height(height).clip(CircleShape).background(badge)
            .clickable(onClickLabel = "Show how the room feels", role = Role.Button, onClick = open)
            .semantics { contentDescription = title },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ComfortFace(comfort, height)
        tip?.let {
            Icon(painterResource(comfortIcon(it.optString("icon"))), contentDescription = null,
                modifier = Modifier.padding(end = height * .16f).size(height * .55f),
                tint = faceColor(comfort.optString("level")))
        }
    }
}

/** Opens the tips of the whole home; the number says how many there are now. */
@Composable
internal fun HomeTipsButton(count: Int, open: () -> Unit) {
    Box {
        IconButton(onClick = open,
            modifier = Modifier.background(MaterialTheme.colorScheme.background, RoundedCornerShape(12.dp))) {
            Icon(painterResource(R.drawable.ic_dashboard_bulb),
                contentDescription = if (count == 0) "Tips" else "Tips: $count", modifier = Modifier.size(19.dp))
        }
        if (count > 0) Box(
            Modifier.align(Alignment.TopEnd).size(17.dp).background(Color(0xffffcf5a), CircleShape)
                .clearAndSetSemantics {},
            contentAlignment = Alignment.Center,
        ) {
            Text("$count", color = Color(0xff1b1404), fontSize = 10.sp, lineHeight = 12.sp, fontWeight = FontWeight.Bold)
        }
    }
}

/** How the chosen room feels and what to do, in its panel. */
@Composable
internal fun ComfortSummary(comfort: JSONObject, open: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp))
            .background(MaterialTheme.colorScheme.surfaceContainer)
            .clickable(onClickLabel = "Show how the room feels", role = Role.Button, onClick = open).padding(8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        ComfortFace(comfort, 34.dp)
        Text(comfort.optString("title"), Modifier.weight(1f), color = inkColor(comfort.optString("level")),
            style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
        Text("›", color = MaterialTheme.colorScheme.onSurfaceVariant, fontSize = 20.sp,
            modifier = Modifier.padding(end = 6.dp).clearAndSetSemantics {})
    }
    comfort.list("tips").forEach { Advice(it) }
}

/** A room's card, or the tips of the whole home for [HomeTips]. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ComfortSheet(scene: JSONObject, card: String, close: () -> Unit) {
    ModalBottomSheet(onDismissRequest = close, containerColor = MaterialTheme.colorScheme.surface) {
        ComfortDetails(scene, card, Modifier.verticalScroll(rememberScrollState())
            .padding(start = 18.dp, end = 18.dp, bottom = 24.dp))
    }
}

@Composable
internal fun ComfortDetails(scene: JSONObject, card: String, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (card == HomeTips) {
            val home = scene.optJSONObject("tips") ?: JSONObject()
            val tips = home.list("tips")
            Text("Tips for now", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold)
            if (tips.isEmpty()) Text("Nothing to do: every room with a sensor is comfortable.")
            tips.forEach { Advice(it) }
            Needs(home.list("needs"))
            return@Column
        }
        if (card == OutdoorCard) {
            Outdoor(scene.optJSONObject("outdoor"))
            return@Column
        }
        val comfort = scene.roomComfort(card)
        if (comfort == null) {
            Text("This room is no longer on the plan.")
            return@Column
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            ComfortFace(comfort, 46.dp)
            Column {
                Text(scene.list("rooms").first { it.optString("id") == card }.optString("name"),
                    Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold)
                Text(comfort.optString("title"), color = inkColor(comfort.optString("level")),
                    style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
            }
        }
        if (comfort.optString("level") != "unknown") comfort.list("factors").forEach { FactorRow(it) }
        val tips = comfort.list("tips")
        if (tips.isNotEmpty()) {
            Heading("What to do")
            tips.forEach { Advice(it) }
        }
        Needs(comfort.list("needs"))
    }
}

@Composable
private fun Outdoor(outdoor: JSONObject?) {
    if (outdoor == null) {
        Text("There is no forecast now.")
        return
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        ComfortFace(outdoor, 46.dp)
        Column {
            Text("Outside", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold)
            Text(outdoor.optString("title"), color = inkColor(outdoor.optString("level")),
                style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
        }
    }
    outdoor.list("factors").forEach { FactorRow(it) }
    val wear = outdoor.list("wear")
    if (wear.isNotEmpty()) {
        Heading("What to wear")
        Figure(outdoor.optString("figure"))
        wear.forEach { Advice(it, word = "careful") }
    }
    Text(outdoor.optString("note"), color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall)
    // The credit of the weather data, as its license asks.
    outdoor.optJSONObject("credit")?.let {
        Column {
            Source(it.optString("text"), it.optString("link"))
            Source(it.optString("license"), it.optString("license_link"))
        }
    }
}

/** A girl and a boy dressed for the weather. The advice below it says the same, so TalkBack leaves it out. */
@Composable
private fun Figure(name: String) {
    val picture = remember(name) {
        runCatching { figurePicture(name)?.let { BitmapFactory.decodeByteArray(it, 0, it.size) } }.getOrNull()?.asImageBitmap()
    } ?: return
    Box(
        Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surfaceContainer, RoundedCornerShape(12.dp))
            .padding(start = 10.dp, top = 10.dp, end = 10.dp, bottom = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Image(picture, contentDescription = null, modifier = Modifier.width(150.dp), contentScale = ContentScale.FillWidth)
    }
}

@Composable
private fun Source(text: String, link: String) {
    val uriHandler = LocalUriHandler.current
    val open = if (link.startsWith("https://")) Modifier.clickable(role = Role.Button) {
        runCatching { uriHandler.openUri(link) }
    } else Modifier
    Text(text, open.padding(vertical = 3.dp), color = MaterialTheme.colorScheme.primary,
        style = MaterialTheme.typography.bodySmall)
}

@Composable
private fun Heading(text: String) = Text(text, Modifier.semantics { heading() },
    color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelMedium)

@Composable
private fun Needs(needs: List<JSONObject>) {
    if (needs.isEmpty()) return
    Heading("To know more")
    needs.forEach { Advice(it, missing = true) }
}

/** A value with its bar: the green part is what is fine. */
@Composable
private fun FactorRow(factor: JSONObject) {
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val ink = inkColor(factor.optString("state"))
    val track = MaterialTheme.colorScheme.surfaceContainer
    val fine = MaterialTheme.colorScheme.secondary.copy(alpha = .45f)
    val name = factor.optString("name")
    val value = factor.optString("value")
    val feel = factor.optString("feel")
    Column(Modifier.clearAndSetSemantics { contentDescription = "$name: $value, $feel" },
        verticalArrangement = Arrangement.spacedBy(5.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(painterResource(comfortIcon(factor.optString("icon"))), contentDescription = null,
                modifier = Modifier.size(18.dp), tint = muted)
            Text(name, Modifier.weight(1f), color = muted, style = MaterialTheme.typography.bodyMedium)
            Text(value, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Bold)
            Text(feel, Modifier.widthIn(min = 64.dp), color = ink, style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold, textAlign = TextAlign.End)
        }
        Canvas(Modifier.padding(start = 26.dp).fillMaxWidth().height(11.dp)) {
            val bar = 5.dp.toPx()
            val top = (size.height - bar) / 2
            fun at(name: String) = (factor.optDouble(name, 0.0) / 100 * size.width).toFloat()
            drawRoundRect(track, Offset(0f, top), Size(size.width, bar), CornerRadius(bar / 2))
            drawRoundRect(fine, Offset(at("from"), top), Size(at("to") - at("from"), bar), CornerRadius(bar / 2))
            if (!factor.isNull("mark")) {
                val width = 4.dp.toPx()
                drawRoundRect(ink, Offset((at("mark") - width / 2).coerceIn(0f, size.width - width), 0f),
                    Size(width, size.height), CornerRadius(width / 2))
            }
        }
    }
}

/** One thing to do, or a sensor that is missing. */
@Composable
private fun Advice(item: JSONObject, missing: Boolean = false, word: String = "now") {
    val colors = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(12.dp)
    val ink = when {
        missing -> colors.onSurfaceVariant
        item.optBoolean("warm") -> Color(0xfffd8a4c)
        else -> colors.primary
    }
    Row(
        Modifier.fillMaxWidth().clip(shape)
            .then(if (missing) Modifier.border(1.dp, colors.outlineVariant, shape) else Modifier.background(colors.surfaceContainer))
            .padding(10.dp).semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.size(34.dp).background(ink.copy(alpha = .14f), RoundedCornerShape(10.dp)), contentAlignment = Alignment.Center) {
            Icon(painterResource(comfortIcon(item.optString("icon"))), contentDescription = null,
                modifier = Modifier.size(18.dp), tint = ink)
        }
        Column(Modifier.weight(1f)) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(item.optString("title"), Modifier.weight(1f, fill = false), style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.SemiBold)
                if (item.optBoolean("urgent")) Text(word, color = colors.error, style = MaterialTheme.typography.labelMedium,
                    fontWeight = FontWeight.Bold)
            }
            val rooms = item.optJSONArray("rooms").names()
            if (rooms.isNotEmpty()) Text(rooms, style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.SemiBold)
            val text = item.optString("text")
            if (text.isNotEmpty()) Text(text, color = colors.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
        }
    }
}
