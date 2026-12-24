package app.w3dev.fleet

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.net.ConnectivityManager
import android.net.Network
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import java.util.concurrent.Executors

/**
 * Foreground service that records a reading every interval, keeps it in
 * [PositionStore] and sends the queue oldest-first whenever it can.
 */
class TrackingService : Service(), LocationListener {

    private lateinit var settings: Settings
    private lateinit var store: PositionStore
    private lateinit var locationManager: LocationManager
    private val worker = Executors.newSingleThreadExecutor()
    private val handler = Handler(Looper.getMainLooper())
    private var lastRecorded = 0L
    private var networkCallback: ConnectivityManager.NetworkCallback? = null

    private val retry = object : Runnable {
        override fun run() {
            flush()
            handler.postDelayed(this, RETRY_MS)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        store = PositionStore.get(this)
        locationManager = getSystemService(Context.LOCATION_SERVICE) as LocationManager
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        settings = Settings.load(this)
        if (!settings.isValid() || !hasLocationPermission(this)) {
            Status.setRunning(this, false)
            stopSelf()
            return START_NOT_STICKY
        }
        startInForeground()
        Status.setRunning(this, true)
        requestUpdates()
        watchNetwork()
        handler.removeCallbacks(retry)
        handler.postDelayed(retry, RETRY_MS)
        return START_STICKY
    }

    override fun onDestroy() {
        handler.removeCallbacks(retry)
        runCatching { locationManager.removeUpdates(this) }
        networkCallback?.let { cb ->
            runCatching { getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(cb) }
        }
        networkCallback = null
        Status.setRunning(this, false)
        worker.shutdown()
        super.onDestroy()
    }

    private fun startInForeground() {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, getString(R.string.notification_channel), NotificationManager.IMPORTANCE_LOW),
        )
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val notification: Notification = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(getString(R.string.notification_title))
            .setContentText(getString(R.string.notification_text, settings.deviceId))
            .setContentIntent(open)
            .setOngoing(true)
            .build()
        val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ServiceInfo.FOREGROUND_SERVICE_TYPE_LOCATION
        } else {
            0
        }
        ServiceCompat.startForeground(this, NOTIFICATION_ID, notification, type)
    }

    private fun requestUpdates() {
        runCatching { locationManager.removeUpdates(this) }
        val provider = when (settings.accuracy) {
            Accuracy.HIGH -> LocationManager.GPS_PROVIDER
            Accuracy.BALANCED, Accuracy.LOW -> LocationManager.NETWORK_PROVIDER
        }
        val available = locationManager.getProviders(true)
        val chosen = when {
            provider in available -> provider
            LocationManager.GPS_PROVIDER in available -> LocationManager.GPS_PROVIDER
            LocationManager.NETWORK_PROVIDER in available -> LocationManager.NETWORK_PROVIDER
            else -> LocationManager.PASSIVE_PROVIDER
        }
        try {
            locationManager.requestLocationUpdates(
                chosen,
                settings.intervalSeconds * 1000L,
                settings.distanceMeters.toFloat(),
                this,
                Looper.getMainLooper(),
            )
        } catch (e: SecurityException) {
            Log.w(TAG, "Location permission was withdrawn", e)
            stopSelf()
        }
    }

    private fun watchNetwork() {
        if (networkCallback != null) return
        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = flush()
        }
        getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(callback)
        networkCallback = callback
    }

    override fun onLocationChanged(location: Location) {
        val now = location.time
        // Android may deliver readings faster than asked; keep one per interval, with 20% slack.
        if (lastRecorded != 0L && now - lastRecorded < settings.intervalSeconds * 800L) return
        lastRecorded = now
        val (battery, charging) = batteryState()
        val fix = Fix(
            time = now,
            latitude = location.latitude,
            longitude = location.longitude,
            altitude = if (location.hasAltitude()) location.altitude else null,
            speedMetersPerSecond = if (location.hasSpeed()) location.speed else null,
            bearing = if (location.hasBearing()) location.bearing else null,
            accuracy = if (location.hasAccuracy()) location.accuracy else null,
            battery = battery,
            charging = charging,
        )
        Status.recordFix(this, now)
        worker.execute {
            store.add(fix)
            sendQueued()
        }
    }

    @Deprecated("Needed for API levels below 29")
    override fun onStatusChanged(provider: String?, status: Int, extras: android.os.Bundle?) = Unit
    override fun onProviderEnabled(provider: String) = Unit
    override fun onProviderDisabled(provider: String) = Unit

    private fun flush() {
        if (!worker.isShutdown) worker.execute { sendQueued() }
    }

    /** Sends queued readings oldest-first and stops at the first failure. Runs on [worker]. */
    private fun sendQueued() {
        var batches = 0
        while (batches++ < 20) {
            val batch = store.oldest(BATCH)
            if (batch.isEmpty()) return
            for (item in batch) {
                val result = Sender.send(settings, item.fix)
                Status.recordSend(this, System.currentTimeMillis(), result.name)
                if (result != SendResult.SENT) return
                store.remove(item.rowId)
            }
        }
    }

    private fun batteryState(): Pair<Int?, Boolean?> {
        val intent = ContextCompat.registerReceiver(
            this, null, IntentFilter(Intent.ACTION_BATTERY_CHANGED), ContextCompat.RECEIVER_NOT_EXPORTED,
        ) ?: return null to null
        val level = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
        val scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, -1)
        val status = intent.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
        val percent = if (level >= 0 && scale > 0) level * 100 / scale else null
        val charging = status == BatteryManager.BATTERY_STATUS_CHARGING || status == BatteryManager.BATTERY_STATUS_FULL
        return percent to charging
    }

    companion object {
        private const val TAG = "FleetTracking"
        private const val CHANNEL_ID = "tracking"
        private const val NOTIFICATION_ID = 1
        private const val RETRY_MS = 60_000L
        private const val BATCH = 50

        fun hasLocationPermission(context: Context): Boolean =
            ContextCompat.checkSelfPermission(context, Manifest.permission.ACCESS_FINE_LOCATION) ==
                PackageManager.PERMISSION_GRANTED ||
                ContextCompat.checkSelfPermission(context, Manifest.permission.ACCESS_COARSE_LOCATION) ==
                PackageManager.PERMISSION_GRANTED

        fun start(context: Context) =
            ContextCompat.startForegroundService(context, Intent(context, TrackingService::class.java))

        fun stop(context: Context) {
            context.stopService(Intent(context, TrackingService::class.java))
            Status.setRunning(context, false)
        }
    }
}
