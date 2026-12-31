package com.muzixy.clash

import android.content.Context
import android.util.Log
import com.muzixy.clashcore.mobile.Mobile
import com.muzixy.clashcore.mobile.SocketProtector
import org.json.JSONObject
import java.io.File

/**
 * S-A1 PoC 阶段的 Core 桥接。
 *
 * 方案 A（gomobile AAR）：`gomobile bind -javapkg=com.muzixy.clashcore ./mobile` 生成
 * `com.muzixy.clashcore.mobile.Mobile`（首字母小写静态方法：version/startWeb/setVpnFd…），
 * 这里用强类型直接调用，由编译器校验签名；native 库缺失时在 [initialize] 捕获并降级。
 * 方案 B（本地端口）：同样由 gomobile 进程内启动 HTTP 服务，WebView 加载 127.0.0.1 地址。
 */
object ClashCoreController {

    private const val TAG = "ClashCoreController"
    private var engine: CoreEngine? = null
    private var appContext: Context? = null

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
        fun setSocketProtector(protector: SocketProtector)
        fun clearSocketProtector()
        fun startCore(configPath: String, fd: Int, mtu: Int): Boolean
        fun stopKernel()
        fun kernelRunning(): Boolean
    }

    fun initialize(context: Context): CoreEngine? {
        appContext = context.applicationContext
        if (engine != null) return engine
        val candidate = try {
            MobileCoreEngine(context)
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

    private fun contextFilesDir(): File =
        appContext?.filesDir ?: File("/data/user/0/${BuildConfig.APPLICATION_ID}/files")

    private class MobileCoreEngine(context: Context) : CoreEngine {
        init {
            // 注入 Go 进程环境，让 platform/android.Paths() 与 Kotlin filesDir 对齐
            Mobile.setFilesDir(context.filesDir.absolutePath)
        }

        override fun version(): String = Mobile.version()
        override fun capabilitiesJson(): String = Mobile.capabilitiesJSON()
        override fun pathsJson(): String = Mobile.pathsJSON()
        override fun startWeb(listen: String, publicDir: String): String =
            try {
                Mobile.startWeb(listen, publicDir)
            } catch (error: Exception) {
                Log.w(TAG, "startWeb 失败: ${error.message}")
                ""
            }
        override fun stopWeb() {
            try {
                Mobile.stopWeb()
            } catch (error: Exception) {
                Log.w(TAG, "stopWeb 失败: ${error.message}")
            }
        }
        override fun setVpnFd(fd: Int, mtu: Int) = Mobile.setVpnFd(fd.toLong(), mtu.toLong())
        override fun clearVpnFd() = Mobile.clearVpnFd()
        override fun vpnFd(): Int = Mobile.vpnFd().toInt()
        override fun vpnMtu(): Int = Mobile.vpnMtu().toInt()
        override fun setSocketProtector(protector: SocketProtector) = Mobile.setSocketProtector(protector)
        override fun clearSocketProtector() = Mobile.clearSocketProtector()
        override fun startCore(configPath: String, fd: Int, mtu: Int): Boolean =
            try {
                Mobile.startCore(configPath, fd.toLong(), mtu.toLong())
                true
            } catch (error: Exception) {
                Log.e(TAG, "启动嵌入式内核失败: ${error.message}", error)
                false
            }
        override fun stopKernel() {
            try {
                Mobile.stopKernel()
            } catch (error: Exception) {
                Log.w(TAG, "停止内核失败: ${error.message}")
            }
        }
        override fun kernelRunning(): Boolean = Mobile.kernelRunning()
    }
}
