import { runtime } from '@/services/runtime'
import { invokeWindowsUpdater } from '@/services/windows-updater'

// Windows WebView2 不会把 target="_blank" 的外链自动交给系统浏览器；
// 桌面版显式调用 Rust 命令打开默认浏览器，网页版回退到 window.open。
type AndroidExternalBridge = { openExternalUrl?: (url: string) => void }

export async function openExternalUrl(raw: string): Promise<void> {
  const value = String(raw || '').trim()
  if (!/^https?:\/\//i.test(value)) return
  if (runtime.value.platform === 'android') {
    const bridge = (window as unknown as { ClashAndroid?: AndroidExternalBridge }).ClashAndroid
    if (bridge?.openExternalUrl) {
      bridge.openExternalUrl(value)
      return
    }
  }
  if (runtime.value.platform === 'windows') {
    try {
      await invokeWindowsUpdater<void>('open_external_url', { url: value })
      return
    } catch {
      // 命令不可用时回退到浏览器窗口打开
    }
  }
  const popup = window.open(value, '_blank', 'noopener,noreferrer')
  if (!popup) window.location.href = value
}
