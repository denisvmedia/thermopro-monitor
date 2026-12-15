package uk.vojt.denis.thermopro.monitor

import org.json.JSONArray
import org.json.JSONObject

internal data class AirControls(
    val connected: Boolean,
    val access: String,
    val signedIn: Boolean,
    val signInPage: String?,
    val units: List<AirConditioner>,
) {
    val requiresSignIn get() = access == "sign-in"
    val canChange get() = connected && (access == "open" || requiresSignIn && signedIn)

    companion object {
        fun read(data: JSONObject): AirControls = AirControls(
            connected = data.optBoolean("connected"),
            access = data.optString("control"),
            signedIn = data.optBoolean("signed_in"),
            signInPage = data.optString("sign_in").takeUnless { data.isNull("sign_in") || it.isBlank() },
            units = data.optJSONArray("units")?.objects().orEmpty().filter {
                !it.isNull("name") && it.optString("name").isNotBlank()
            }.map(AirConditioner::read),
        )
    }
}

internal data class AirConditioner(
    val name: String,
    val on: Boolean,
    val temperature: Double?,
    val indoorTemperature: Double?,
    val outdoorTemperature: Double?,
    val energyWh: Double?,
    val mode: String,
    val fan: String,
    val modes: List<String>,
    val fans: List<String>,
    val awaitingConfirmation: Boolean,
) {
    companion object {
        fun read(data: JSONObject): AirConditioner {
            val supported = data.optJSONObject("supported")
            val modes = supported?.optJSONArray("mode")?.strings()
            val fans = supported?.optJSONArray("fan_mode")?.strings().orEmpty()
            return AirConditioner(
                name = data.getString("name"),
                on = data.optString("status") == "ON",
                temperature = data.optDouble("temperature").takeIf(Double::isFinite),
                indoorTemperature = data.optDouble("indoor_temperature").takeIf(Double::isFinite),
                outdoorTemperature = data.optDouble("outdoor_temperature").takeIf(Double::isFinite),
                energyWh = data.optDouble("energy_wh").takeIf { it.isFinite() && it >= 0 },
                mode = data.optString("mode"),
                fan = data.optString("fan_mode"),
                modes = airModes.keys.filter { modes == null || it in modes },
                fans = airFans.keys.filter { it in fans },
                awaitingConfirmation = (data.optJSONArray("pending")?.length() ?: 0) > 0,
            )
        }
    }
}

internal val airModes = linkedMapOf("HEAT" to "Heat", "COOL" to "Cool", "AUTO" to "Auto", "DRY" to "Dry", "FAN" to "Fan")
internal val airFans = linkedMapOf(
    "AUTO" to "Auto", "QUIET" to "Quiet", "LOW" to "Low", "MEDIUM_LOW" to "Medium low",
    "MEDIUM" to "Medium", "MEDIUM_HIGH" to "Medium high", "HIGH" to "High",
)

private fun JSONArray.strings() = (0 until length()).map { optString(it) }
