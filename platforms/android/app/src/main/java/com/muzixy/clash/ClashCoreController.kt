package com.muzixy.clash

import android.content.Context
import android.util.Log
import org.json.JSONObject
import java.io.File

/**
 * S-A1 PoC 阶段的 Core 桥接抽象。
 *
 * 方案 A（gomobile AAR）：生成 com.muzixy.clashcore.Mobile 后由 [GomobileCoreEngine] 调用；
 * 方案 B（本地端口）：同样由 gomobile 进程内启动 HTTP 服务，WebView 加载 127.0.0.1 地址。
 * AAR 尚未放入 app/libs 时仅记录警告，便于 Gradle 工程先行编译与 UI 基线验证。
 */
object ClashCoreController {

    private const val TAG = "ClashCoreController"
    private var engine: CoreEngine? = null

    interface CoreEngine {
        fun version(): String
        fun capabilitiesJson(): String
        fun pathsJson(): String
        fun startWeb(listen: String, publicDir: String): String
        fun stopWeb()
        fun setVpnFd(fd: Int, mtu: Int)
        fun clearVpnFd()
        fun vpnFd(): Int
        fun vpnMtu(): Int
    }

    fun initialize(context: Context): CoreEngine? {
        appContext = context.applicationContext
        if (engine != null) return engine
        val candidate = try {
            GomobileCoreEngine(context)
        } catch (error: Throwable) {
            Log.w(TAG, "Core AAR 未就绪，S-A1 壳以无内核模式启动: ${error.message}")
            null
        }
        engine = candidate
        return candidate
    }

    fun current(): CoreEngine? = engine

    fun infoJson(): String {
        val result = JSONObject()
        result.put("appVersion", BuildConfig.CORE_VERSION)
        val active = engine
        if (active == null) {
            result.put("coreReady", false)
            return result.toString()
        }
        result.put("coreReady", true)
        result.put("coreVersion", active.version())
        result.put("listenAddr", active.startWeb("127.0.0.1:17890", File(contextFilesDir(), "public").absolutePath))
        result.put("capabilities", JSONObject(active.capabilitiesJson()))
        result.put("paths", JSONObject(active.pathsJson()))
        return result.toString()
    }

    private var appContext: Context? = null

    private fun contextFilesDir(): File =
        appContext?.filesDir ?: File("/data/user/0/${BuildConfig.APPLICATION_ID}/files")

    private class GomobileCoreEngine(context: Context) : CoreEngine {
        private val mobileClass = Class.forName("com.muzixy.clashcore.Mobile")

        init {
            // 注入 Go 进程环境，让 platform/android.Paths() 与 Kotlin filesDir 对齐
            runCatching { callStatic("SetFilesDir", context.filesDir.absolutePath) }
        }

        private fun callStatic(name: String, vararg args: Any?): Any? {
            val types = args.map { arg ->
                when (arg) {
                    is String -> String::class.java
                    is Int -> Int::class.javaPrimitiveType!!
                    else -> Any::class.java
                }
            }.toTypedArray()
            return mobileClass.getMethod(name, *types).invoke(null, *args)
        }

        override fun version(): String = callStatic("Version") as? String ?: ""
        override fun capabilitiesJson(): String = callStatic("CapabilitiesJSON") as? String ?: "{}"
        override fun pathsJson(): String = callStatic("PathsJSON") as? String ?: "{}"
        override fun startWeb(listen: String, publicDir: String): String =
            runCatching { callStatic("StartWeb", listen, publicDir) as? String }.getOrNull() ?: ""
        override fun stopWeb() { runCatching { callStatic("StopWeb") } }
        override fun setVpnFd(fd: Int, mtu: Int) { runCatching { callStatic("SetVpnFd", fd, mtu) } }
        override fun clearVpnFd() { runCatching { callStatic("ClearVpnFd") } }
        override fun vpnFd(): Int = callStatic("VpnFd") as? Int ?: -1
        override fun vpnMtu(): Int = callStatic("VpnMtu") as? Int ?: 0
    }
}
