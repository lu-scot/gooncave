package app.gooncave.android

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
