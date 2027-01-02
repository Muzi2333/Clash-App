import { runtime } from '@/services/runtime'

type AndroidConfigDocument = { status: 'selected'; name: string; content: string } | { status: 'cancelled' } | { status: 'error'; error?: string }
type AndroidVpnBridge = {
  requestVpn?: () => boolean
  stopVpn?: () => void
  restartVpn?: () => void
  pickConfigFile?: () => void
  consumeConfigImportResult?: () => string
}

export type AndroidVpnState = 'connected' | 'disconnected'
export const ANDROID_VPN_STATE_EVENT = 'clash-vpn-state-changed'

export function onAndroidVpnStateChanged(listener: (state: AndroidVpnState) => void): () => void {
  const handle = (event: Event) => {
    const state = (event as CustomEvent<unknown>).detail
    if (state === 'connected' || state === 'disconnected') listener(state)
  }
  window.addEventListener(ANDROID_VPN_STATE_EVENT, handle)
  return () => window.removeEventListener(ANDROID_VPN_STATE_EVENT, handle)
}

function androidBridge(): AndroidVpnBridge | undefined {
  return (window as unknown as { ClashAndroid?: AndroidVpnBridge }).ClashAndroid
}

/**
 * Android 嵌入式内核：TUN fd 由 VpnService 一次性提供（热重载会关闭旧 fd 且无法复用），
 * 配置变更后必须重启整个 VPN（重新 establish）才能加载新配置。
 * 由 Kotlin 壳实现 restartVpn（stop → 延迟 start，重新授权已通过 appops/用户授权跳过）。
 */
export function pickAndroidConfigFile(): Promise<{ name: string; content: string } | null> {
  if (runtime.value.platform !== 'android') return Promise.reject(new Error('Android 文件选择器仅在 Android 平台可用'))
  const bridge = androidBridge()
  if (!bridge?.pickConfigFile) return Promise.reject(new Error('Android 文件选择器尚未就绪'))

  return new Promise((resolve, reject) => {
    let settled = false
    let pollTimer = 0
    const finish = (result: AndroidConfigDocument) => {
      if (settled) return
      settled = true
      window.clearTimeout(timeout)
      window.clearInterval(pollTimer)
      window.removeEventListener('clash-config-file-selected', handle)
      if (result.status === 'selected') resolve({ name: result.name, content: result.content })
      else if (result.status === 'cancelled') resolve(null)
      else reject(new Error(result.error || '读取配置文件失败'))
    }
    const handle = (event: Event) => {
      const detail = (event as CustomEvent<unknown>).detail
      if (!detail || typeof detail !== 'object' || !('status' in detail)) return
      finish(detail as AndroidConfigDocument)
    }
    const timeout = window.setTimeout(() => {
      finish({ status: 'error', error: '文件选择或读取超时，请重试' })
    }, 120_000)
    window.addEventListener('clash-config-file-selected', handle)
    try { bridge.pickConfigFile?.() }
    catch (cause) {
      window.clearTimeout(timeout)
      window.removeEventListener('clash-config-file-selected', handle)
      reject(cause)
    }
    // Activity results can dispatch before the WebView restores this JS execution context.
    // Poll the native handoff until a result arrives or the normal timeout fires.
    pollTimer = window.setInterval(() => {
      try {
        const pending = bridge.consumeConfigImportResult?.()
        if (pending) finish(JSON.parse(pending) as AndroidConfigDocument)
      } catch {
        // The event remains the primary result channel.
      }
    }, 250)
  })
}

export function restartAndroidVpn(): void {
  if (runtime.value.platform !== 'android') return
  const bridge = androidBridge()
  if (bridge?.restartVpn) {
    bridge.restartVpn()
    return
  }
  // 兜底：stop + start 分开调（间隔由壳保证，这里尽力而为）。
  bridge?.stopVpn?.()
  window.setTimeout(() => bridge?.requestVpn?.(), 1500)
}
