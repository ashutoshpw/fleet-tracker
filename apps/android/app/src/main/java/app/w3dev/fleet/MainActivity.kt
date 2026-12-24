package app.w3dev.fleet

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings as AndroidSettings
import android.view.View
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import java.text.DateFormat
import java.util.Date
import java.util.concurrent.Executors

class MainActivity : AppCompatActivity() {

    private lateinit var serverUrl: EditText
    private lateinit var deviceId: EditText
    private lateinit var interval: EditText
    private lateinit var distance: EditText
    private lateinit var accuracy: Spinner
    private lateinit var toggle: Button
    private lateinit var backgroundButton: Button
    private lateinit var status: TextView
    private val handler = Handler(Looper.getMainLooper())
    private val io = Executors.newSingleThreadExecutor()

    private val refresh = object : Runnable {
        override fun run() {
            showStatus()
            handler.postDelayed(this, 2_000)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        serverUrl = findViewById(R.id.serverUrl)
        deviceId = findViewById(R.id.deviceId)
        interval = findViewById(R.id.interval)
        distance = findViewById(R.id.distance)
        accuracy = findViewById(R.id.accuracy)
        toggle = findViewById(R.id.toggle)
        backgroundButton = findViewById(R.id.backgroundPermission)
        status = findViewById(R.id.status)

        accuracy.adapter = ArrayAdapter(
            this, android.R.layout.simple_spinner_dropdown_item,
            Accuracy.entries.map { it.name.lowercase().replaceFirstChar(Char::uppercase) },
        )

        val saved = Settings.load(this)
        serverUrl.setText(saved.serverUrl)
        deviceId.setText(saved.deviceId)
        interval.setText(saved.intervalSeconds.toString())
        distance.setText(saved.distanceMeters.toString())
        accuracy.setSelection(saved.accuracy.ordinal)

        toggle.setOnClickListener { if (Status.isRunning(this)) stopTracking() else startTracking() }
        backgroundButton.setOnClickListener { requestBackground() }
    }

    override fun onResume() {
        super.onResume()
        handler.post(refresh)
    }

    override fun onPause() {
        handler.removeCallbacks(refresh)
        super.onPause()
    }

    override fun onDestroy() {
        io.shutdown()
        super.onDestroy()
    }

    private fun readForm(): Settings = Settings(
        serverUrl = serverUrl.text.toString().trim(),
        deviceId = deviceId.text.toString().trim(),
        intervalSeconds = interval.text.toString().toIntOrNull() ?: -1,
        distanceMeters = distance.text.toString().toIntOrNull() ?: -1,
        accuracy = Accuracy.entries[accuracy.selectedItemPosition.coerceIn(0, Accuracy.entries.size - 1)],
    )

    private fun startTracking() {
        val form = readForm()
        if (!form.isValid()) {
            Toast.makeText(this, R.string.invalid_settings, Toast.LENGTH_LONG).show()
            return
        }
        Settings.save(this, form)
        val needed = mutableListOf<String>()
        if (!TrackingService.hasLocationPermission(this)) {
            needed += Manifest.permission.ACCESS_FINE_LOCATION
            needed += Manifest.permission.ACCESS_COARSE_LOCATION
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            needed += Manifest.permission.POST_NOTIFICATIONS
        }
        if (needed.isNotEmpty()) {
            ActivityCompat.requestPermissions(this, needed.toTypedArray(), REQUEST_START)
            return
        }
        Status.setWanted(this, true)
        TrackingService.start(this)
        handler.postDelayed({ showStatus() }, 500)
    }

    private fun stopTracking() {
        Status.setWanted(this, false)
        TrackingService.stop(this)
        showStatus()
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode != REQUEST_START) return
        if (TrackingService.hasLocationPermission(this)) {
            startTracking()
        } else {
            Toast.makeText(this, R.string.permission_needed, Toast.LENGTH_LONG).show()
        }
    }

    /** Android 11+ only grants "all the time" from the system settings page. */
    private fun requestBackground() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
        if (Build.VERSION.SDK_INT == Build.VERSION_CODES.Q) {
            ActivityCompat.requestPermissions(this, arrayOf(Manifest.permission.ACCESS_BACKGROUND_LOCATION), REQUEST_BACKGROUND)
        } else {
            startActivity(
                Intent(AndroidSettings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)),
            )
        }
    }

    private fun hasBackground(): Boolean =
        Build.VERSION.SDK_INT < Build.VERSION_CODES.Q ||
            ContextCompat.checkSelfPermission(this, Manifest.permission.ACCESS_BACKGROUND_LOCATION) ==
            PackageManager.PERMISSION_GRANTED

    private fun showStatus() {
        val running = Status.isRunning(this)
        toggle.setText(if (running) R.string.stop else R.string.start)
        backgroundButton.visibility = if (hasBackground()) View.GONE else View.VISIBLE
        val lastFix = Status.lastFix(this)
        val lastSend = Status.lastSend(this)
        val result = Status.lastResult(this)
        val app = applicationContext
        io.execute {
            val queued = PositionStore.get(app).count()
            runOnUiThread {
                status.text = buildString {
                    appendLine("Tracking: ${if (running) "on" else "off"}")
                    appendLine("Last fix: ${time(lastFix)}")
                    appendLine("Last send: ${time(lastSend)} ${describe(result)}")
                    append("Waiting to send: $queued")
                }
            }
        }
    }

    private fun time(ms: Long) = if (ms == 0L) "none yet" else DateFormat.getTimeInstance().format(Date(ms))

    private fun describe(result: String) = when (result) {
        SendResult.SENT.name -> "(sent)"
        SendResult.UNKNOWN_DEVICE.name -> "(server doesn't know this device ID; add it in Traccar)"
        SendResult.BAD_SETTINGS.name -> "(check the server address)"
        SendResult.FAILED.name -> "(couldn't reach the server, will retry)"
        else -> ""
    }

    companion object {
        private const val REQUEST_START = 1
        private const val REQUEST_BACKGROUND = 2
    }
}
