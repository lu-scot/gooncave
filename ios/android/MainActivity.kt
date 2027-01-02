package app.gooncave.android

import android.app.Activity
import android.content.res.Configuration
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
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

internal fun Activity.updateStatusBar(configuration: Configuration) {
    val controller = WindowCompat.getInsetsController(window, window.decorView)
    if (configuration.orientation == Configuration.ORIENTATION_LANDSCAPE) {
        controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        controller.hide(WindowInsetsCompat.Type.statusBars())
    } else {
        controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_DEFAULT
        controller.show(WindowInsetsCompat.Type.statusBars())
    }
}

class MainActivity : TauriActivity() {
    override val handleBackNavigation = true

    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        // Observe the parent so WebView still receives its own safe-area insets.
        val content = findViewById<android.view.View>(android.R.id.content)
        ViewCompat.setOnApplyWindowInsetsListener(content) { _, insets ->
            if (resources.configuration.orientation != Configuration.ORIENTATION_LANDSCAPE) {
                return@setOnApplyWindowInsetsListener insets
            }
            val safe = insets.getInsets(WindowInsetsCompat.Type.displayCutout())
            webView.evaluateJavascript("""
                (() => {
                    const root = document.documentElement
                    if (!root) return
                    root.style.setProperty('--cutout-left', (${safe.left} / devicePixelRatio) + 'px')
                    root.style.setProperty('--cutout-right', (${safe.right} / devicePixelRatio) + 'px')
                })()
            """.trimIndent(), null)
            insets
        }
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
    val notifications = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (!granted) android.util.Log.i("GoonCave", "[developer] Favorites notifications disabled")
    }
    val pickMedia = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        pending.get()?.complete(it)
    }
    val chooseAccount = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        pending.get()?.complete(it)
    }
    val confirmRequest = registerForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) {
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

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        updateLandscape(newConfig)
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
        if (resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE) {
            updateLandscape(resources.configuration)
        }
        SyncJob.monitor(applicationContext)
        SyncJob.schedule(this)
    }

    fun refreshInsets() {
        ViewCompat.requestApplyInsets(findViewById(android.R.id.content))
    }

    private fun updateLandscape(configuration: Configuration) {
        updateStatusBar(configuration)
        refreshInsets()
    }
}
