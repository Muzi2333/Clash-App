package com.muzixy.clash

import android.app.Application
import android.util.Log
import java.io.File

/**
 * Android 应用入口：
 * 1. 把 APK 内置的共享 SPA（assets/public）解压到 filesDir/public，Core 本地 HTTP 服务以此为静态目录；
 *    revision.txt 与版本号 + dist 时间戳一致时跳过，避免每次启动重复拷贝。
 * 2. 尽早初始化 Core（加载 gomobile AAR 并注入 filesDir）。
 */
class ClashApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        CrashReporter.install(this)
        syncWebAssets()
        ClashCoreController.initialize(this)
    }

    private fun syncWebAssets() {
        val target = File(filesDir, "public")
        val revision = runCatching {
            assets.open("public/revision.txt").bufferedReader().use { it.readText().trim() }
        }.getOrDefault("")
        val marker = File(target, "revision.txt")
        if (revision.isNotEmpty() && marker.exists() && marker.readText().trim() == revision) return
        try {
            target.deleteRecursively()
            copyAssetDir("public", target)
            marker.writeText(revision)
        } catch (error: Exception) {
            Log.w("ClashApplication", "同步 Web 资源失败: ${error.message}")
        }
    }

    private fun copyAssetDir(path: String, dest: File) {
        val entries = assets.list(path) ?: return
        if (entries.isEmpty()) {
            dest.parentFile?.mkdirs()
            assets.open(path).use { input -> dest.outputStream().use { output -> input.copyTo(output) } }
            return
        }
        dest.mkdirs()
        for (name in entries) copyAssetDir("$path/$name", File(dest, name))
    }
}
