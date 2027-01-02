package com.muzixy.clash

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.net.VpnService
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.core.app.NotificationCompat
import com.muzixy.clashcore.mobile.SocketProtector
import java.io.File

/**
 * Android TUN 入口（09 规划 §4.2 + A-C4②③）：VpnService 建立 fd 后注入嵌入式 Mihomo 内核。
 *
 * 关键约束：本服务经 startForegroundService 启动，必须**立即**调用 startForeground()，
 * 否则系统 5 秒后强制结束服务（表现为 VPN 一闪即退）。连接通知与「停止」动作内聚在本服务。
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
            // VpnService remains bound by Android while its VPN interface is active;
            // stopSelf() alone may not invoke onDestroy(), leaving the TUN and kernel alive.
            cleanup()
            stopSelf()
            return START_NOT_STICKY
        }
        // 必须先进入前台（系统对 startForegroundService 的硬性要求）。
        startForeground(NOTIFICATION_ID, buildNotification(connected = false))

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
        // 更新为「已连接」通知（同 ID 覆盖）。
        startForeground(NOTIFICATION_ID, buildNotification(connected = true))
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
            // 把自身应用排除出 VPN 路由（CMFA 同款防回环思路）：
            // 1) 壳自身的流量（订阅/Geo 资产下载等）直接走物理网络，不依赖内核 DNS；
            // 2) 内核（同进程）的代理出站也因此天然走底层网络，防止回环。
            addDisallowedApplication(packageName)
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
        stopForeground(STOP_FOREGROUND_REMOVE)
    }

    private fun ensureChannel() {
        if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.O) return
        val manager = getSystemService(NotificationManager::class.java) ?: return
        val channel = NotificationChannel(
            CHANNEL_ID,
            getString(R.string.notification_channel_name),
            NotificationManager.IMPORTANCE_LOW,
        )
        manager.createNotificationChannel(channel)
    }

    private fun buildNotification(connected: Boolean): Notification {
        ensureChannel()
        val launch = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val stop = PendingIntent.getService(
            this, 1, Intent(this, ClashVpnService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_vpn)
            .setContentTitle(getString(R.string.notification_connected))
            .setContentText(getString(R.string.notification_connected_hint))
            .setContentIntent(launch)
            .addAction(R.drawable.ic_stat_vpn, getString(R.string.notification_stop), stop)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .build()
    }

    companion object {
        private const val TAG = "ClashVpnService"
        // 与内核 tun.mtu 默认值一致（mihomo tun 默认 9000）。
        private const val MTU = 9000
        private const val CHANNEL_ID = "clash_vpn"
        private const val NOTIFICATION_ID = 2026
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
