package com.muzixy.clash

import android.annotation.SuppressLint
import android.content.Intent
import android.graphics.Typeface
import android.net.Uri
import android.os.Bundle
import android.util.Log
import android.view.Gravity
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.LinearLayout
import androidx.appcompat.app.AppCompatActivity
import org.json.JSONObject

/**
 * Android 壳主界面：系统 WebView 加载 Core 本机 HTTP 服务提供的共享 SPA。
 * 外链统一交给系统浏览器，深链统一派发 clash-deep-link 事件（与 09 规划 §2 #4/#10 对齐）。
 *
 * A-C4② 期间在 WebView 顶部叠加一个临时的原生「连接 / 断开」控制条，
 * 用于真机验证 VPN + 嵌入式内核链路；A-U1 时由共享 SPA 的移动端 UI 取代。
 */
class MainActivity : AppCompatActivity() {

    private lateinit var webView: WebView
    private lateinit var vpnButton: Button
    private var coreListenHost = "127.0.0.1"
    private var coreListenPort = 17890

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        ClashCoreController.initialize(this)
        webView = WebView(this).apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.allowFileAccess = false
            settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            settings.useWideViewPort = true
            settings.loadWithOverviewMode = false
            addJavascriptInterface(ClashAndroidBridge(), "ClashAndroid")
            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                    val uri = request.url
                    if (uri.scheme == "http" || uri.scheme == "https") {
                        if (isCoreLocal(uri.host, uri.port)) return false
                        openSystemBrowser(uri.toString())
                        return true
                    }
                    return true
                }
            }
        }
        vpnButton = Button(this).apply {
            textSize = 14f
            setTypeface(typeface, Typeface.BOLD)
            setOnClickListener { onVpnButtonClicked() }
        }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            // 让内容避开状态栏，避免顶部连接按钮被任务栏遮挡。
            fitsSystemWindows = true
            addView(
                vpnButton.apply { setPadding(paddingLeft, paddingTop + 12, paddingRight, paddingBottom + 12) },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT),
            )
            addView(
                webView,
                LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT,
                ),
            )
        }
        setContentView(root)
        loadCorePage()
        handleDeepLink(intent)
        // 调试通道：adb shell am start ... --ez auto-connect true 可触发与按钮一致的连接流程。
        if (intent?.getBooleanExtra("auto-connect", false) == true) {
            vpnButton.postDelayed({ onVpnButtonClicked() }, 600)
        }
    }

    private fun onVpnButtonClicked() {
        val engine = ClashCoreController.current()
        if (engine != null && engine.kernelRunning()) {
            ClashVpnService.stop(this)
            vpnButton.postDelayed({ refreshVpnButton() }, 800)
            return
        }
        val prepare = ClashVpnService.prepare(this)
        if (prepare != null) {
            startActivityForResult(prepare, REQUEST_VPN)
            return
        }
        ClashVpnService.start(this)
        vpnButton.postDelayed({ refreshVpnButton() }, 800)
    }

    private fun refreshVpnButton() {
        val running = ClashCoreController.current()?.kernelRunning() == true
        vpnButton.text = if (running) "■ 断开 VPN（内核运行中）" else "▶ 连接 VPN"
        vpnButton.gravity = Gravity.CENTER
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) refreshVpnButton()
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQUEST_VPN && resultCode == RESULT_OK) {
            ClashVpnService.start(this)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleDeepLink(intent)
        if (intent.getBooleanExtra("auto-connect", false)) {
            vpnButton.postDelayed({ onVpnButtonClicked() }, 600)
        }
    }

    override fun onDestroy() {
        webView.destroy()
        super.onDestroy()
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (webView.canGoBack()) webView.goBack() else super.onBackPressed()
    }

    private fun loadCorePage() {
        val engine = ClashCoreController.current()
        if (engine == null) {
            Log.w(TAG, "Core AAR 未就绪，无法加载本地 SPA；请先按 S-A1 文档生成 clash-core.aar")
            webView.loadData(
                "<html><body style='font-family:sans-serif;padding:24px;color:#ddd;background:#111'>" +
                    "<h3>Clash Core 尚未就绪</h3><p>请先将 gomobile 生成的 clash-core.aar 放入 app/libs/ 并启用依赖。</p></body></html>",
                "text/html; charset=utf-8", "UTF-8",
            )
            return
        }
        val addr = engine.startWeb("127.0.0.1:17890", "${filesDir.absolutePath}/public")
        parseListenAddr(addr)
        webView.loadUrl("http://$coreListenHost:$coreListenPort/")
    }

    private fun parseListenAddr(addr: String) {
        val parts = addr.split(":")
        if (parts.size == 2) {
            coreListenHost = parts[0]
            coreListenPort = parts[1].toIntOrNull() ?: 17890
        }
    }

    private fun isCoreLocal(host: String?, port: Int): Boolean =
        (host == coreListenHost || host == "localhost") && port == coreListenPort

    private fun openSystemBrowser(url: String) {
        try {
            val parsed = Uri.parse(url)
            if (parsed.scheme != "http" && parsed.scheme != "https") return
            startActivity(Intent(Intent.ACTION_VIEW, parsed))
        } catch (error: Exception) {
            Log.w(TAG, "打开系统浏览器失败: ${error.message}")
        }
    }

    private var pendingDeepLink: String? = null

    private fun handleDeepLink(intent: Intent?) {
        val raw = intent?.data?.toString() ?: return
        if (!raw.startsWith("clash:")) return
        pendingDeepLink = raw
        // 直接派发原始 URL 字符串，与前端 services/deep-link.ts 的 parseSubscriptionDeepLink 对齐；
        // JSONObject.quote 负责转义，避免 URL 中的引号破坏脚本。
        val quoted = JSONObject.quote(raw)
        webView.evaluateJavascript(
            "window.dispatchEvent(new CustomEvent('clash-deep-link', { detail: $quoted }));",
            null,
        )
    }

    private inner class ClashAndroidBridge {
        @JavascriptInterface
        fun openExternalUrl(url: String) = openSystemBrowser(url)

        @JavascriptInterface
        fun getCoreInfo(): String = ClashCoreController.infoJson()

        @JavascriptInterface
        fun getVersion(): String = BuildConfig.CORE_VERSION

        @JavascriptInterface
        fun requestVpn(): Boolean {
            val prepare = ClashVpnService.prepare(this@MainActivity)
            if (prepare != null) {
                startActivityForResult(prepare, REQUEST_VPN)
                return false
            }
            ClashVpnService.start(this@MainActivity)
            return true
        }

        @JavascriptInterface
        fun stopVpn() = ClashVpnService.stop(this@MainActivity)

        /** 配置变更后重启 VPN：TUN fd 一次性，stop（释放 fd）→ 延迟重新 establish 加载新配置。 */
        @JavascriptInterface
        fun restartVpn() {
            ClashVpnService.stop(this@MainActivity)
            android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({
                ClashVpnService.start(this@MainActivity)
            }, 1500)
        }

        @JavascriptInterface
        fun consumeDeepLink(): String {
            val value = pendingDeepLink ?: return ""
            pendingDeepLink = null
            return value
        }
    }

    companion object {
        private const val TAG = "MainActivity"
        private const val REQUEST_VPN = 3001
    }
}
