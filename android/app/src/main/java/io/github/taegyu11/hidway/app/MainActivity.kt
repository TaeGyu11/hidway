package io.github.taegyu11.hidway.app

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import rikka.shizuku.Shizuku

/** Hosts the Dashboard web UI (assets/ui) and connects it to the app logic through [Bridge]. */
class MainActivity : Activity(), Bridge.Host {
    override val app: HidwayApp get() = application as HidwayApp
    private lateinit var web: WebView
    private lateinit var root: FrameLayout

    private val permissionListener = Shizuku.OnRequestPermissionResultListener { _, _ -> app.controller.scan() }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        root = FrameLayout(this)
        web = WebView(this)
        root.addView(web)
        setContentView(root)

        // Edge to edge: keep the page clear of the status and navigation bars.
        root.setOnApplyWindowInsetsListener { v, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            WindowInsets.CONSUMED
        }

        web.settings.javaScriptEnabled = true
        web.settings.domStorageEnabled = false
        web.settings.allowFileAccess = false
        web.settings.allowContentAccess = false
        web.addJavascriptInterface(Bridge(this), "HIDwayBridge")
        web.webViewClient = object : WebViewClient() {
            // The UI is local; never navigate anywhere else inside the app.
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true
        }
        web.loadUrl("file:///android_asset/ui/index.html")

        Shizuku.addRequestPermissionResultListener(permissionListener)
        if (Build.VERSION.SDK_INT >= 33 &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
        }
        Thread { app.controller.scan() }.start()
    }

    override fun onDestroy() {
        Shizuku.removeRequestPermissionResultListener(permissionListener)
        web.destroy()
        super.onDestroy()
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        web.evaluateJavascript("window.hidwayBack && window.hidwayBack()") { handled ->
            @Suppress("DEPRECATION")
            if (handled != "true") super.onBackPressed()
        }
    }

    override fun startRelay() = runOnUiThread { RelayService.start(this) }
    override fun stopRelay() = runOnUiThread { RelayService.stop(this) }
    override fun requestShizuku() = runOnUiThread { app.platform.requestPermission() }

    override fun openShizuku() = runOnUiThread {
        val launch = packageManager.getLaunchIntentForPackage(AndroidPlatform.SHIZUKU_PACKAGE)
        val intent = launch ?: Intent(Intent.ACTION_VIEW, Uri.parse("https://shizuku.rikka.app/download/"))
        try { startActivity(intent) } catch (_: Exception) { }
    }

    override fun copy(text: String) = runOnUiThread {
        getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("HIDway", text))
    }

    override fun isSystemDark(): Boolean =
        (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES

    override fun applyTheme(dark: Boolean, background: String) = runOnUiThread {
        val color = try { Color.parseColor(background) } catch (_: Exception) { if (dark) Color.BLACK else Color.WHITE }
        root.setBackgroundColor(color)
        web.setBackgroundColor(color)
        val light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        window.insetsController?.setSystemBarsAppearance(if (dark) 0 else light, light)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        web.evaluateJavascript("window.hidwayThemeChanged && window.hidwayThemeChanged()", null)
    }
}
