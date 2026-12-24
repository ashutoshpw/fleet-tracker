package app.w3dev.fleet

import java.net.HttpURLConnection
import java.net.URL

enum class SendResult { SENT, UNKNOWN_DEVICE, BAD_SETTINGS, FAILED }

/** Sends one reading to the server. Runs on a background thread. */
object Sender {
    private const val TIMEOUT_MS = 15_000

    fun send(settings: Settings, fix: Fix): SendResult {
        val url = OsmAnd.url(settings.serverUrl, settings.deviceId, fix) ?: return SendResult.BAD_SETTINGS
        return try {
            val connection = URL(url).openConnection() as HttpURLConnection
            try {
                connection.requestMethod = "POST"
                connection.connectTimeout = TIMEOUT_MS
                connection.readTimeout = TIMEOUT_MS
                connection.doOutput = true
                connection.setFixedLengthStreamingMode(0)
                connection.outputStream.close()
                when (connection.responseCode) {
                    HttpURLConnection.HTTP_OK -> SendResult.SENT
                    HttpURLConnection.HTTP_BAD_REQUEST -> SendResult.UNKNOWN_DEVICE
                    else -> SendResult.FAILED
                }
            } finally {
                connection.disconnect()
            }
        } catch (e: Exception) {
            SendResult.FAILED
        }
    }
}
