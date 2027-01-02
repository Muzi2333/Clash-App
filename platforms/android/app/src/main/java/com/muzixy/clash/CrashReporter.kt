package com.muzixy.clash

import android.app.Application
import android.content.Context
import android.util.Log
import java.io.File
import java.io.PrintWriter
import java.io.StringWriter
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * A-S1：本地崩溃日志（脱敏）。
 *
 * P2 阶段不做崩溃上报：崩溃栈写入 `filesDir/crash/`，保留最近 5 份，
 * 用户可在"关于/诊断"里手动导出。写入前统一经过 [sanitize]：
 * - 剥离订阅/下载 URL 的查询串（token、key、secret 等参数值）；
 * - 屏蔽 Bearer/Basic 凭据与常见 `key=value` 形态的敏感值；
 * - 不输出 SharedPreferences 内容、粘贴板或网络包体。
 */
object CrashReporter {
    private const val TAG = "CrashReporter"
    private const val MAX_FILES = 5
    private const val SENSITIVE_KEYS = "(?i)(token|secret|key|password|passwd|authorization|cookie|subscribe|sub-url|url)"

    private val timestamp = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US)

    /** 脱敏：URL 查询串取值、凭据头与敏感键值统一替换为 `***`。 */
    fun sanitize(text: String): String {
        // 1) URL 查询串整体脱敏（clash://install?url=... 与 https://...?token=...）
        var output = text.replace(Regex("([?&][A-Za-z0-9_\\-]+)=([^&\\s\"']+)", RegexOption.IGNORE_CASE)) { match ->
            val key = match.groupValues[1]
            if (key.lowercase(Locale.US).contains("url") && key.lowercase(Locale.US) != "url") {
                match.value
            } else {
                "$key=***"
            }
        }
        // 2) Bearer/Basic 凭据
        output = output.replace(Regex("(?i)(bearer|basic)\\s+[A-Za-z0-9._\\-]+"), "$1 ***")
        // 3) 键值形态的敏感字段（"password": "x" / password=x / password: x）
        output = output.replace(Regex("($SENSITIVE_KEYS)\\s*[:=]\\s*(\"[^\"]*\"|'[^']*'|[^\\s,;}\"']+)", RegexOption.IGNORE_CASE)) { match ->
            "${match.groupValues[1]}=***"
        }
        return output
    }

    fun install(context: Context) {
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, throwable ->
            try {
                write(context, throwable)
            } catch (error: Exception) {
                Log.w(TAG, "崩溃日志写入失败: ${error.message}")
            } finally {
                previous?.uncaughtException(thread, throwable)
            }
        }
    }

    private fun write(context: Context, throwable: Throwable) {
        val dir = File(context.filesDir, "crash").apply { mkdirs() }
        // 只保留最近 MAX_FILES 份
        val existing = dir.listFiles { file -> file.isFile && file.name.endsWith(".txt") }?.sortedBy { it.name } ?: emptyList()
        if (existing.size >= MAX_FILES) {
            existing.take(existing.size - MAX_FILES + 1).forEach { it.delete() }
        }
        val stack = StringWriter().also { throwable.printStackTrace(PrintWriter(it)) }.toString()
        val body = buildString {
            appendLine("time: ${timestamp.format(Date())}")
            appendLine("thread: ${threadName()}")
            appendLine("version: ${BuildConfig.VERSION_NAME} (core ${BuildConfig.CORE_VERSION})")
            appendLine("android: ${android.os.Build.VERSION.RELEASE} (api ${android.os.Build.VERSION.SDK_INT})")
            appendLine("device: ${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL}")
            appendLine()
            appendLine(sanitize(stack))
        }
        val stamp = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date())
        File(dir, "crash-$stamp.txt").writeText(body)
    }

    private fun threadName(): String = Thread.currentThread().name
}
