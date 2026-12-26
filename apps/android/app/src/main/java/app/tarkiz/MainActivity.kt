package app.tarkiz

import android.app.Activity
import android.content.pm.ApplicationInfo
import android.os.Bundle
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.os.Build
import android.view.WindowInsets
import androidx.webkit.WebViewAssetLoader

class MainActivity : Activity() {

    private lateinit var webView: WebView
    private lateinit var db: TarkizDb

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        db = TarkizDb.get(this)

        webView = WebView(this)
        webView.settings.javaScriptEnabled = true
        webView.settings.domStorageEnabled = true
        webView.settings.allowFileAccess = true
        webView.settings.allowContentAccess = true
        webView.settings.useWideViewPort = true
        webView.settings.loadWithOverviewMode = true
        webView.settings.setSupportZoom(false)
        webView.webChromeClient = WebChromeClient()
        // Serve assets/web/** from a secure origin so Chromium does not
        // CORS-block the JS/CSS when loading from file://.
        val assetLoader = WebViewAssetLoader.Builder()
            .addPathHandler("/assets/", WebViewAssetLoader.AssetsPathHandler(this))
            .build()
        webView.webViewClient = object : WebViewClient() {
            override fun shouldInterceptRequest(
                view: WebView?,
                request: WebResourceRequest?
            ): WebResourceResponse? {
                return if (request?.url != null) assetLoader.shouldInterceptRequest(request.url) else null
            }
        }
        webView.addJavascriptInterface(Bridge(this, db), "AndroidBridge")

        if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) {
            WebView.setWebContentsDebuggingEnabled(true)
        }

        // Edge-to-edge (enforced on targetSdk 35): pad a container around the
        // WebView by system-bar insets (WebView itself ignores padding).
        val sbRes = resources.getIdentifier("status_bar_height", "dimen", "android")
        val sbHeight = if (sbRes > 0) resources.getDimensionPixelSize(sbRes) else 0
        val container = android.widget.FrameLayout(this)
        container.setBackgroundColor(android.graphics.Color.parseColor("#F4F6F3"))
        container.addView(
            webView,
            android.widget.FrameLayout.LayoutParams(
                android.view.ViewGroup.LayoutParams.MATCH_PARENT,
                android.view.ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        container.setPadding(0, sbHeight, 0, 0)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.decorView.setOnApplyWindowInsetsListener { _, insets ->
                val sys = insets.getInsets(WindowInsets.Type.systemBars())
                container.setPadding(sys.left, maxOf(sys.top, sbHeight), sys.right, sys.bottom)
                insets
            }
        }

        setContentView(container)
        webView.loadUrl("https://appassets.androidplatform.net/assets/web/index.html")

        // Tracking service (needs Usage Access granted by the user; the UI
        // shows an onboarding banner when it is missing).
        TrackerService.start(this)
    }

    @Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
    override fun onBackPressed() {
        if (::webView.isInitialized && webView.canGoBack()) {
            webView.goBack()
        } else {
            super.onBackPressed()
        }
    }

    override fun onDestroy() {
        try { webView.destroy() } catch (e: Exception) { }
        super.onDestroy()
    }
}
