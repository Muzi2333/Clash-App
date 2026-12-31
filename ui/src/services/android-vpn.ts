import { runtime } from '@/services/runtime'

type AndroidVpnBridge = {
  requestVpn?: () => boolean
  stopVpn?: () => void
  restartVpn?: () => void
}

function androidBridge(): AndroidVpnBridge | undefined {
  return (window as unknown as { ClashAndroid?: AndroidVpnBridge }).ClashAndroid
}

/**
 * Android 嵌入式内核：TUN fd 由 VpnService 一次性提供（热重载会关闭旧 fd 且无法复用），
 * 配置变更后必须重启整个 VPN（重新 establish）才能加载新配置。
 * 由 Kotlin 壳实现 restartVpn（stop → 延迟 start，重新授权已通过 appops/用户授权跳过）。
 */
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
