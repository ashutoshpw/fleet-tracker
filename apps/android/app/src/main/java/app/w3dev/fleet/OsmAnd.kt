package app.w3dev.fleet

import java.net.URLEncoder
import java.util.Locale

/** One location reading, in the units Android reports them. */
data class Fix(
    val time: Long, // milliseconds since the epoch
    val latitude: Double,
    val longitude: Double,
    val altitude: Double? = null,
    val speedMetersPerSecond: Float? = null,
    val bearing: Float? = null,
    val accuracy: Float? = null,
    val battery: Int? = null,
    val charging: Boolean? = null,
)

/**
 * Builds requests in Traccar's OsmAnd format: the fields go in the query
 * string of a POST to the server address. Speed is sent in knots and the
 * timestamp in Unix seconds, which is what Traccar's decoder expects.
 */
object OsmAnd {
    private const val KNOTS_PER_METER_PER_SECOND = 1.943844

    fun query(deviceId: String, fix: Fix): String {
        val fields = linkedMapOf(
            "id" to deviceId,
            "timestamp" to (fix.time / 1000).toString(),
            "lat" to format(fix.latitude),
            "lon" to format(fix.longitude),
        )
        fix.speedMetersPerSecond?.let { fields["speed"] = format(it * KNOTS_PER_METER_PER_SECOND) }
        fix.bearing?.let { fields["bearing"] = format(it.toDouble()) }
        fix.altitude?.let { fields["altitude"] = format(it) }
        fix.accuracy?.let { fields["accuracy"] = format(it.toDouble()) }
        fix.battery?.let { fields["batt"] = it.toString() }
        fix.charging?.let { fields["charge"] = it.toString() }
        return fields.entries.joinToString("&") { (key, value) ->
            "$key=${URLEncoder.encode(value, "UTF-8")}"
        }
    }

    /** Returns the request URL, or null when the server address can't be used. */
    fun url(server: String, deviceId: String, fix: Fix): String? {
        val base = server.trim()
        if (!isValidServer(base)) return null
        return "$base?${query(deviceId, fix)}"
    }

    fun isValidServer(server: String): Boolean {
        val s = server.trim()
        return (s.startsWith("http://") || s.startsWith("https://")) &&
            s.length > "https://".length && !s.contains('?') && !s.contains(' ')
    }

    private fun format(value: Double): String =
        String.format(Locale.US, "%.6f", value).trimEnd('0').trimEnd('.')
}
