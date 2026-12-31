package com.muzixy.clash

import android.app.Service
import android.content.Context
import android.content.Intent
import android.net.VpnService
import android.os.ParcelFileDescriptor
import android.util.Log

/**
 * Android TUN 入口（09 规划 §4.2）：VpnService.Builder 建立 fd 后注入 Mihomo Tun。
 *
 * S-A1 PoC 验证点：
 * 1. VpnService.prepare() 用户授权后 establish() 成功；
 * 2. detachFd() + ClashCoreController.setVpnFd() 后 Core Probe().Usable == true；
 * 3. 浏览器流量经 VPN 出口可访问外网；
 * 4. onRevoke()/stop 后 clearVpnFd() 并恢复系统网络。
 */
class ClashVpnService : VpnService() {

    private var tunFd: ParcelFileDescriptor? = null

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
        ClashCoreController.initialize(this)
        ClashCoreController.current()?.setVpnFd(fd.detachFd(), MTU)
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
        ClashCoreController.current()?.clearVpnFd()
        runCatching { tunFd?.close() }
        tunFd = null
        ClashForegroundService.start(this, connected = false)
    }

    companion object {
        private const val TAG = "ClashVpnService"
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
