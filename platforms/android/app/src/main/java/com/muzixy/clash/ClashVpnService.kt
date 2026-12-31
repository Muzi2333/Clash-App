package com.muzixy.clash

import android.app.Service
import android.content.Context
import android.content.Intent
import android.net.VpnService
import android.os.ParcelFileDescriptor
import android.util.Log
import com.muzixy.clashcore.mobile.SocketProtector
import java.io.File

/**
 * Android TUN 入口（09 规划 §4.2 + A-C4②）：VpnService 建立 fd 后注入嵌入式 Mihomo 内核。
 *
 * 流程：
 * 1. VpnService.prepare() 用户授权后 establish() 成功；
 * 2. detachFd() + setVpnFd() 把 tun fd 交给 Go 侧；
 * 3. 注册 SocketProtector（内核出站 socket 经 VpnService.protect 保护，防回环）；
 * 4. startCore(files/etc/config.yaml, fd, mtu) 以库形态启动内核（A-C4②）；
 * 5. onRevoke()/stop 时 stopKernel() → clearVpnFd() 并恢复系统网络。
 */
class ClashVpnService : VpnService(), SocketProtector {

    private var tunFd: ParcelFileDescriptor? = null

    /** gomobile 绑定接口：内核出站 socket 保护（与 CMFA 的 protect 语义一致）。 */
    override fun protect(fd: Long): Boolean = try {
        this.protect(fd.toInt())
    } catch (error: Exception) {
        Log.w(TAG, "protect($fd) 失败: ${error.message}")
        false
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        if (tunFd != null) return START_STICKY

        val fd = establishTun()
        if (fd == null) {
            Log.e(TAG, "VpnService 建立 tun fd 失败")
            stopSelf()
            return START_NOT_STICKY
        }
        tunFd = fd
        val engine = ClashCoreController.initialize(this)
        if (engine == null) {
            Log.e(TAG, "Core AAR 未就绪，无法启动内核")
            stopSelf()
            return START_NOT_STICKY
        }
        val rawFd = fd.detachFd()
        engine.setVpnFd(rawFd, MTU)
        engine.setSocketProtector(this)
        val configPath = File(filesDir, "etc/config.yaml").absolutePath
        if (!engine.startCore(configPath, rawFd, MTU)) {
            Log.e(TAG, "嵌入式内核启动失败，恢复系统网络")
            cleanup()
            stopSelf()
            return START_NOT_STICKY
        }
        Log.i(TAG, "内核已启动：config=$configPath fd=$rawFd mtu=$MTU")
        ClashForegroundService.start(this, connected = true)
        return START_STICKY
    }

    private fun establishTun(): ParcelFileDescriptor? = try {
        Builder().apply {
            setSession(getString(R.string.vpn_session_name))
            setMtu(MTU)
            addAddress("10.89.0.2", 32)
            addDnsServer("1.1.1.1")
            addDnsServer("223.5.5.5")
            addRoute("0.0.0.0", 0)
            addRoute("::", 0)
        }.establish()
    } catch (error: Exception) {
        Log.e(TAG, "establish() 异常: ${error.message}", error)
        null
    }

    override fun onRevoke() {
        cleanup()
        super.onRevoke()
    }

    override fun onDestroy() {
        cleanup()
        super.onDestroy()
    }

    private fun cleanup() {
        ClashCoreController.current()?.let { engine ->
            engine.stopKernel()
            engine.clearVpnFd()
            engine.clearSocketProtector()
        }
        runCatching { tunFd?.close() }
        tunFd = null
        ClashForegroundService.start(this, connected = false)
    }

    companion object {
        private const val TAG = "ClashVpnService"
        // 与内核 tun.mtu 默认值一致（mihomo tun 默认 9000）。
        private const val MTU = 9000
        const val ACTION_STOP = "com.muzixy.clash.STOP_VPN"

        fun prepare(context: Context): Intent? = VpnService.prepare(context)

        fun start(context: Context) {
            val intent = Intent(context, ClashVpnService::class.java)
            context.startForegroundService(intent)
        }

        fun stop(context: Context) {
            val intent = Intent(context, ClashVpnService::class.java).setAction(ACTION_STOP)
            context.startService(intent)
        }
    }
}
