package app.w3dev.fleet

import android.content.Context

/** What the screen shows: whether tracking is on and how the last fix and send went. */
object Status {
    private const val PREFS = "status"

    fun setRunning(context: Context, running: Boolean) =
        prefs(context).edit().putBoolean("running", running).apply()

    fun isRunning(context: Context): Boolean = prefs(context).getBoolean("running", false)

    /** Whether the person switched tracking on, so it can come back after a reboot. */
    fun setWanted(context: Context, wanted: Boolean) =
        prefs(context).edit().putBoolean("wanted", wanted).apply()

    fun isWanted(context: Context): Boolean = prefs(context).getBoolean("wanted", false)

    fun recordFix(context: Context, time: Long) =
        prefs(context).edit().putLong("lastFix", time).apply()

    fun recordSend(context: Context, time: Long, result: String) =
        prefs(context).edit().putLong("lastSend", time).putString("lastResult", result).apply()

    fun lastFix(context: Context): Long = prefs(context).getLong("lastFix", 0)
    fun lastSend(context: Context): Long = prefs(context).getLong("lastSend", 0)
    fun lastResult(context: Context): String = prefs(context).getString("lastResult", "") ?: ""

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
}
