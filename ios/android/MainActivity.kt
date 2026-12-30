package app.gooncave.android

import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import androidx.activity.result.ActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import java.lang.ref.WeakReference
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import android.webkit.WebView
import androidx.activity.addCallback
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
    override val handleBackNavigation = true

    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        onBackPressedDispatcher.addCallback(this) {
            webView.evaluateJavascript(
                "window.dispatchEvent(new Event('gooncave-back', { cancelable: true }))"
            ) { unhandled ->
                if (unhandled != "false" && !isDestroyed) {
                    // Delegate unclaimed actions to Wry's history and activity fallback.
                    isEnabled = false
                    try {
                        onBackPressedDispatcher.onBackPressed()
                    } finally {
                        isEnabled = true
                    }
                }
            }
        }
    }

    private val pending = AtomicReference<CompletableFuture<ActivityResult>?>()
    val pickMedia = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        pending.get()?.complete(it)
    }
    val chooseAccount = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        pending.get()?.complete(it)
    }
    val authorizeDrive = registerForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) {
        pending.get()?.complete(it)
    }

    fun launch(start: () -> Unit): ActivityResult {
        val result = CompletableFuture<ActivityResult>()
        check(pending.compareAndSet(null, result))
        runOnUiThread {
            try { start() } catch (e: Exception) { result.completeExceptionally(e) }
        }
        return try { result.get(5, TimeUnit.MINUTES) } finally { pending.compareAndSet(result, null) }
    }

    /** Keeps the app lock's content out of the recent apps screen, and leaves screenshots allowed. */
    fun hideInRecents() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) setRecentsScreenshotEnabled(!Vault.enabled())
    }

    override fun onStop() {
        Device.awaySince = SystemClock.elapsedRealtime()
        super.onStop()
    }

    override fun onDestroy() {
        pending.getAndSet(null)?.cancel(false)
        super.onDestroy()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        Device.context = applicationContext
        Device.activity = WeakReference(this)
        hideInRecents()
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        SyncJob.monitor(applicationContext)
        SyncJob.schedule(this)
    }
}
