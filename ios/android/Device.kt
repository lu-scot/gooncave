package app.gooncave.android

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.IntentFilter
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.os.SystemClock
import android.view.HapticFeedbackConstants
import android.webkit.MimeTypeMap
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.File
import java.lang.ref.WeakReference
import java.util.concurrent.TimeUnit

object Device {
    lateinit var context: Context
    @Volatile var activity = WeakReference<MainActivity>(null)
    @Volatile var awaySince = 0L

    fun call(request: String): String = try {
        val input = JSONObject(request)
        val output = JSONObject()
        when (val action = input.getString("action")) {
            "seal", "open" -> output.put("value", Vault.credential(action, input.getString("value")))
            "worker" -> android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_DEFAULT)
            "away" -> output.put("away", if (awaySince == 0L) 0L else (SystemClock.elapsedRealtime() - awaySince) / 1000)
            "insets" -> activity.get()?.let { host -> host.runOnUiThread { host.refreshInsets() } }
            "charging" -> output.put("charging", context.getSystemService(android.os.BatteryManager::class.java).isCharging)
            "favoritesProgress" -> output.put("stop", SyncJob.progress(context, input))
            "pick" -> Imports.pick(output)
            "canDelete" -> output.put("available", android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R)
            "deletePicked" -> Imports.deletePicked(input.getJSONArray("ids"), output)
            "signIn" -> {
                val host = requireNotNull(activity.get())
                val login = Intent(host, SignInActivity::class.java).putExtra("site", request)
                val response = host.launch { host.chooseAccount.launch(login) }
                if (response.resultCode == android.app.Activity.RESULT_OK) {
                    val session = JSONObject(requireNotNull(response.data?.getStringExtra("session")))
                    output.put("cookies", session.getJSONObject("cookies"))
                    output.put("username", session.optString("username"))
                } else output.put("cancelled", true)
            }
            "backup" -> {
                val host = requireNotNull(activity.get())
                val save = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                    type = "application/gzip"
                    addCategory(Intent.CATEGORY_OPENABLE)
                    putExtra(Intent.EXTRA_TITLE, "gooncave-backup-${java.time.LocalDate.now()}.json.gz")
                }
                val response = host.launch { host.pickMedia.launch(save) }
                val uri = response.data?.data
                val accepted = response.resultCode == android.app.Activity.RESULT_OK && uri != null
                if (accepted) {
                    requireNotNull(host.contentResolver.openOutputStream(requireNotNull(uri), "wt")).use { out ->
                        File(input.getString("file")).inputStream().use { it.copyTo(out) }
                    }
                }
                output.put("shared", accepted)
            }
            "drive" -> Drive.authorize(input, output)
            "updates" -> {
                @Suppress("DEPRECATION")
                val play = context.packageManager.getInstallerPackageName(context.packageName) == "com.android.vending"
                output.put("play", play)
                if (play) {
                    val updates = com.google.android.play.core.appupdate.AppUpdateManagerFactory.create(context)
                    val info = com.google.android.gms.tasks.Tasks.await(updates.appUpdateInfo, 10, TimeUnit.SECONDS)
                    output.put("available", if (info.updateAvailability() == com.google.android.play.core.install.model.UpdateAvailability.UPDATE_AVAILABLE) info.availableVersionCode() else 0)
                }
            }
            "share" -> share(input, output)
            "haptic" -> {
                val host = requireNotNull(activity.get())
                host.runOnUiThread { host.window.decorView.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY) }
            }
            else -> Vault.lock(input, output)
        }
        output.toString()
    } catch (e: Exception) {
        JSONObject().put("error", "Android could not complete this action. Check access and try again.").toString()
    }

    private fun share(input: JSONObject, result: JSONObject) {
        val host = requireNotNull(activity.get())
        val send = Intent(Intent.ACTION_SEND)
        if (input.has("file")) {
            val source = File(input.getString("file"))
            val folder = File(host.cacheDir, "outgoing")
            folder.listFiles()?.filter { it.lastModified() < System.currentTimeMillis() - TimeUnit.DAYS.toMillis(1) }?.forEach { it.deleteRecursively() }
            val file = source.copyTo(File(File(folder, java.util.UUID.randomUUID().toString()), source.name))
            val uri = FileProvider.getUriForFile(host, host.packageName + ".fileprovider", file)
            send.type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "application/octet-stream"
            send.putExtra(Intent.EXTRA_STREAM, uri)
            send.clipData = ClipData.newUri(host.contentResolver, "GoonCave", uri)
            send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        } else {
            send.type = "text/plain"
            send.putExtra(Intent.EXTRA_TEXT, input.getString("link"))
        }
        val action = "${host.packageName}.share.${java.util.UUID.randomUUID()}"
        val selected = object : BroadcastReceiver() {
            @Volatile var chosen = false
            override fun onReceive(context: Context, intent: Intent) {
                chosen = true
            }
        }
        val callback = PendingIntent.getBroadcast(host, 0, Intent(action).setPackage(host.packageName),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_ONE_SHOT)
        ContextCompat.registerReceiver(host, selected, IntentFilter(action), ContextCompat.RECEIVER_NOT_EXPORTED)
        try {
            val chooser = Intent.createChooser(send, null, callback.intentSender)
            host.launch { host.pickMedia.launch(chooser) }
            result.put("shared", selected.chosen)
        } finally {
            callback.cancel()
            host.unregisterReceiver(selected)
        }
    }
}
