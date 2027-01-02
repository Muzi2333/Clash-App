package com.muzixy.clash

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/**
 * A-U2 应用内更新：下载 GitHub Release 的 APK 资产到私有目录，
 * 边下载边计算 SHA-256（优先与 `${url}.sha256` sidecar 比对），
 * 完成后通过 FileProvider 拉起系统安装器。
 *
 * 状态通过 [notify] 回调 JSON 字符串：
 * { stage, downloaded, total, percent, error? }
 * stage ∈ idle | downloading | verifying | installing | success | error
 * MainActivity 负责把该 JSON 转成 `clash-apk-update` WebView 事件；
 * 前端同时可通过 consumeApkUpdateState() 轮询兜底。
 */
class ApkUpdateManager(
    private val context: Context,
    private val notify: (String) -> Unit,
) {
    @Volatile private var active = false
    @Volatile private var lastState: JSONObject? = null
    @Volatile private var lastTarget: File? = null

    fun start(url: String) {
        val clean = url.trim()
        if (clean.isEmpty()) {
            publish(state("error", error = "更新下载地址为空"))
            return
        }
        if (!clean.startsWith("https://")) {
            publish(state("error", error = "仅支持 https 下载地址"))
            return
        }
        if (active) {
            publish(currentState())
            return
        }
        active = true
        publish(state("downloading", downloaded = 0, total = null, percent = 0))
        Thread({ download(clean) }, "clash-apk-update").start()
    }

    /** 供前端轮询的最近一次状态快照（JSON 字符串，无状态时为空串）。 */
    fun stateJson(): String = lastState?.toString() ?: ""

    private fun download(url: String) {
        try {
            val dir = File(context.filesDir, "apk-update").apply { mkdirs() }
            val target = File(dir, "clash-update.apk")
            lastTarget = target
            if (!target.delete() && target.exists()) throw IOException("无法清理旧的更新包")

            val connection = URL(url).openConnection() as HttpURLConnection
            connection.connectTimeout = 15_000
            connection.readTimeout = 30_000
            connection.instanceFollowRedirects = true
            try {
                connection.connect()
                if (connection.responseCode !in 200..299) {
                    throw IOException("下载失败：HTTP ${connection.responseCode}")
                }
                val total = connection.contentLengthLong
                val digest = MessageDigest.getInstance("SHA-256")
                var downloaded = 0L
                var lastPercent = -1
                connection.inputStream.use { input ->
                    FileOutputStream(target).use { output ->
                        val buffer = ByteArray(64 * 1024)
                        while (true) {
                            val count = input.read(buffer)
                            if (count < 0) break
                            output.write(buffer, 0, count)
                            digest.update(buffer, 0, count)
                            downloaded += count
                            val percent = if (total > 0) ((downloaded * 100) / total).toInt() else -1
                            if (percent >= 0 && percent != lastPercent) {
                                lastPercent = percent
                                publish(state("downloading", downloaded, total, percent))
                            }
                        }
                    }
                }
                val localSha = digest.digest().joinToString("") { "%02x".format(it) }
                publish(state("verifying", downloaded, total, 100))
                val sidecar = fetchSidecarSha256(url)
                if (sidecar != null && !sidecar.equals(localSha, ignoreCase = true)) {
                    target.delete()
                    throw IOException("SHA-256 校验失败，已删除下载的更新包")
                }
                publish(state("installing", downloaded, total, 100))
                install(target)
                publish(state("success", downloaded, total, 100))
            } finally {
                connection.disconnect()
            }
        } catch (error: Exception) {
            lastTarget?.delete()
            publish(state("error", error = error.message ?: "更新下载失败"))
        } finally {
            active = false
        }
    }

    /** GitHub Release 通常随包提供 `${asset}.sha256` sidecar；缺失时跳过校验（安装器仍会校验签名）。 */
    private fun fetchSidecarSha256(url: String): String? {
        return try {
            val connection = URL("$url.sha256").openConnection() as HttpURLConnection
            connection.connectTimeout = 10_000
            connection.readTimeout = 10_000
            try {
                if (connection.responseCode !in 200..299) return null
                val text = connection.inputStream.use { it.readBytes().toString(Charsets.UTF_8) }
                // 常见格式："<hex>  <filename>" 或纯 hex
                val hex = text.trim().split(Regex("\\s+")).firstOrNull { it.matches(Regex("[0-9a-fA-F]{64}")) }
                hex
            } finally {
                connection.disconnect()
            }
        } catch (error: Exception) {
            null
        }
    }

    private fun install(apk: File) {
        if (!apk.exists() || apk.length() == 0L) throw IOException("更新包不存在或为空")
        val uri: Uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", apk)
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
    }

    private fun state(stage: String, downloaded: Long = 0, total: Long? = null, percent: Int = -1, error: String? = null): JSONObject {
        val json = JSONObject()
        json.put("stage", stage)
        json.put("downloaded", downloaded)
        if (total != null && total > 0) json.put("total", total)
        json.put("percent", percent)
        if (!error.isNullOrEmpty()) json.put("error", error)
        return json
    }

    private fun currentState(): JSONObject =
        lastState ?: state("idle")

    private fun publish(value: JSONObject) {
        lastState = value
        notify(value.toString())
    }
}
