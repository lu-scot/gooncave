package app.gooncave.android

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Intent
import android.content.IntentFilter
import androidx.core.content.ContextCompat
import org.json.JSONObject
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.util.Log
import androidx.annotation.Keep
import java.util.concurrent.TimeUnit

@Keep
class SyncJob : JobService() {
    companion object {
        private const val SYNC = 1
        @JvmStatic private external fun refresh(app: Context, data: String, cache: String, token: Long): Boolean
        @JvmStatic private external fun cancel(token: Long)
        @JvmStatic private external fun networkChanged(unmetered: Boolean)
        private const val CHANNEL = "favorites"
        private const val PROGRESS = 2
        private var receiver: BroadcastReceiver? = null
        private var stop: PendingIntent? = null
        private var last: Int? = null
        @Volatile private var stopped = false

        @Synchronized fun progress(context: Context, input: JSONObject): Boolean {
            val manager = context.getSystemService(NotificationManager::class.java)
            if (!input.has("done") || input.optBoolean("start")) {
                manager.cancel(PROGRESS)
                receiver?.let { context.unregisterReceiver(it) }
                receiver = null
                stop?.cancel()
                stop = null
                stopped = false
                last = null
                if (!input.has("done")) return false
                manager.createNotificationChannel(NotificationChannel(CHANNEL, "Favorites", NotificationManager.IMPORTANCE_LOW))
                if (android.os.Build.VERSION.SDK_INT >= 33 && context.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                    val prefs = context.getSharedPreferences(CHANNEL, Context.MODE_PRIVATE)
                    Device.activity.get()?.let { host ->
                        if (!prefs.getBoolean("asked", false)) host.runOnUiThread {
                            if (!host.isDestroyed && !host.isFinishing) {
                                host.notifications.launch(android.Manifest.permission.POST_NOTIFICATIONS)
                                prefs.edit().putBoolean("asked", true).apply()
                            }
                        }
                    }
                }
            }
            if (stopped || !manager.areNotificationsEnabled()) return stopped
            val done = input.getInt("done")
            if (done == last) return false
            if (receiver == null) {
                val action = context.packageName + ".STOP_FAVORITES." + android.os.SystemClock.elapsedRealtime()
                val listener = object : BroadcastReceiver() {
                    override fun onReceive(c: Context, intent: Intent) {
                        if (intent.action == action && receiver === this) stopped = true
                    }
                }
                ContextCompat.registerReceiver(context, listener, IntentFilter(action), ContextCompat.RECEIVER_NOT_EXPORTED)
                receiver = listener
                stop = PendingIntent.getBroadcast(context, PROGRESS, Intent(action).setPackage(context.packageName), PendingIntent.FLAG_IMMUTABLE)
            }
            val notification = Notification.Builder(context, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_notify_sync)
                .setContentTitle("Syncing favorites")
                .setContentText(if (done > 0) "$done processed" else "Checking favorites")
                .setProgress(0, 0, true)
                .setOngoing(true).setOnlyAlertOnce(true)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .addAction(Notification.Action.Builder(null, "Stop", stop).build())
                .build()
            manager.notify(PROGRESS, notification)
            last = done
            return false
        }

        private var watching = false
        private var sequence = 0L

        @Synchronized fun monitor(context: Context) {
            if (watching) return
            System.loadLibrary("gooncave_ios_lib")
            val manager = context.getSystemService(ConnectivityManager::class.java)
            manager.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
                override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                    networkChanged(caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED))
                }
                override fun onLost(network: Network) { networkChanged(false) }
            })
            networkChanged(!manager.isActiveNetworkMetered)
            watching = true
        }

        fun schedule(context: Context) {
            val scheduler = context.getSystemService(JobScheduler::class.java)
            if (scheduler.getPendingJob(SYNC)?.isPersisted == true) return
            val job = JobInfo.Builder(SYNC, ComponentName(context, SyncJob::class.java))
                .setPeriodic(TimeUnit.MINUTES.toMillis(15))
                .setPersisted(true)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setRequiresStorageNotLow(true)
                .setRequiresBatteryNotLow(true)
                .build()
            if (scheduler.schedule(job) != JobScheduler.RESULT_SUCCESS) {
                Log.w("GoonCave", "Android could not schedule background sync.")
            }
        }
    }

    @Volatile private var running: JobParameters? = null
    private var current = 0L

    override fun onStartJob(params: JobParameters): Boolean {
        if (Device.activity.get()?.hasWindowFocus() == true) return false
        Device.context = applicationContext
        running = params
        val token = ++sequence
        current = token
        Thread {
            val done = try {
                monitor(applicationContext)
                running === params && refresh(applicationContext, dataDir.path, cacheDir.path, token)
            } catch (e: Exception) {
                Log.w("GoonCave", "Android could not start background sync.")
                false
            }
            mainExecutor.execute {
                if (running === params) {
                    running = null
                    jobFinished(params, !done)
                }
            }
        }.start()
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        if (running !== params) return false
        running = null
        System.loadLibrary("gooncave_ios_lib")
        cancel(current)
        return true
    }
}
