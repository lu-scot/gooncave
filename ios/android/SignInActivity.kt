package app.gooncave.android

import android.app.Activity
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Bundle
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.WebResourceRequest
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import org.json.JSONObject
import org.json.JSONTokener
import java.util.concurrent.TimeUnit

class SignInActivity : Activity() {
    private companion object {
        // This activity runs in its own process. Never clear the app WebView's cookies.
        val profile = WebView.setDataDirectorySuffix("login")
    }

    private lateinit var page: WebView
    private val timeout = Runnable { finish() }

    @Suppress("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        updateStatusBar(resources.configuration)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        val site = JSONObject(requireNotNull(intent.getStringExtra("site")))
        val hosts = site.getJSONArray("hosts")
        val allowed = List(hosts.length()) { hosts.getString(it) }
        fun trusted(uri: Uri) = uri.scheme == "https" && uri.encodedAuthority in allowed
        val names = site.getJSONArray("cookies")
        val jar = CookieManager.getInstance()
        page = WebView(this)
        page.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
        }
        page.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) =
                request.isForMainFrame && !trusted(request.url)

            override fun onPageFinished(view: WebView, url: String) {
                if (isFinishing || isDestroyed || url != view.url || !trusted(Uri.parse(url))) return
                val pairs = jar.getCookie(url)?.split(';')?.associate {
                    it.substringBefore('=').trim() to it.substringAfter('=', "")
                } ?: return
                val cookies = JSONObject()
                for (i in 0 until names.length()) {
                    val name = names.getString(i)
                    val value = pairs[name]?.takeIf { it.isNotBlank() } ?: return
                    cookies.put(name, value)
                }
                fun complete(username: String?) {
                    if (isFinishing || isDestroyed || view.url != url) return
                    val result = JSONObject().put("cookies", cookies).put("username", username)
                    setResult(RESULT_OK, Intent().putExtra("session", result.toString()))
                    finish()
                }
                if (!site.isNull("account")) complete(null)
                else view.evaluateJavascript("(function(){${site.getString("username")}})()") {
                    complete(it?.let { text -> JSONTokener(text).nextValue() as? String })
                }
            }
        }
        setContentView(page)
        page.postDelayed(timeout, TimeUnit.MINUTES.toMillis(5))
        jar.removeAllCookies {
            if (!isFinishing && !isDestroyed) {
                page.loadUrl("https://${allowed.first()}${site.getString("path")}")
            }
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        updateStatusBar(newConfig)
    }

    override fun onDestroy() {
        page.removeCallbacks(timeout)
        page.stopLoading()
        page.clearCache(true)
        (page.parent as? android.view.ViewGroup)?.removeView(page)
        page.destroy()
        CookieManager.getInstance().removeAllCookies(null)
        WebStorage.getInstance().deleteAllData()
        super.onDestroy()
    }
}
