package app.w3dev.fleet

import android.content.Context
import kotlin.random.Random

enum class Accuracy { HIGH, BALANCED, LOW }

data class Settings(
    val serverUrl: String,
    val deviceId: String,
    val intervalSeconds: Int,
    val distanceMeters: Int,
    val accuracy: Accuracy,
) {
    fun isValid(): Boolean =
        OsmAnd.isValidServer(serverUrl) && deviceId.isNotBlank() &&
            intervalSeconds in 1..86_400 && distanceMeters in 0..100_000

    companion object {
        const val DEFAULT_INTERVAL = 30
        private const val PREFS = "settings"

        fun load(context: Context): Settings {
            val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            var id = prefs.getString("deviceId", null)
            if (id.isNullOrBlank()) {
                id = newDeviceId()
                prefs.edit().putString("deviceId", id).apply()
            }
            return Settings(
                serverUrl = prefs.getString("serverUrl", "") ?: "",
                deviceId = id,
                intervalSeconds = prefs.getInt("interval", DEFAULT_INTERVAL),
                distanceMeters = prefs.getInt("distance", 0),
                accuracy = runCatching {
                    Accuracy.valueOf(prefs.getString("accuracy", Accuracy.HIGH.name) ?: "")
                }.getOrDefault(Accuracy.HIGH),
            )
        }

        fun save(context: Context, settings: Settings) {
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
                .putString("serverUrl", settings.serverUrl.trim())
                .putString("deviceId", settings.deviceId.trim())
                .putInt("interval", settings.intervalSeconds)
                .putInt("distance", settings.distanceMeters)
                .putString("accuracy", settings.accuracy.name)
                .apply()
        }

        /** A random 10-digit ID, like the ones Traccar's own client makes. */
        fun newDeviceId(random: Random = Random.Default): String =
            (1..10).joinToString("") { i -> (if (i == 1) random.nextInt(1, 10) else random.nextInt(0, 10)).toString() }
    }
}
