import { runtime } from '@/services/runtime'

/**
 * A-U2：Android 平台设置桥接。
 * 提供电池优化白名单、通知权限状态查询与系统设置跳转；
 * 状态由 Kotlin `getPlatformStatus()` 返回 JSON。
 */
export type AndroidPlatformStatus = {
  batteryExempt?: boolean
  notificationsGranted?: boolean
}

type AndroidPlatformBridge = {
  getPlatformStatus?: () => string
  openBatteryOptimizationSettings?: () => void
  openNotificationSettings?: () => void
}

function platformBridge(): AndroidPlatformBridge | undefined {
  return (window as unknown as { ClashAndroid?: AndroidPlatformBridge }).ClashAndroid
}

export function androidPlatformSupported(): boolean {
  return runtime.value.platform === 'android' && Boolean(platformBridge()?.getPlatformStatus)
}

export function readAndroidPlatformStatus(): AndroidPlatformStatus | null {
  const raw = platformBridge()?.getPlatformStatus?.() || ''
  if (!raw) return null
  try {
    const parsed = JSON.parse(raw) as AndroidPlatformStatus
    return parsed && typeof parsed === 'object' ? parsed : null
  } catch {
    return null
  }
}

export function openAndroidBatteryOptimizationSettings(): void {
  platformBridge()?.openBatteryOptimizationSettings?.()
}

export function openAndroidNotificationSettings(): void {
  platformBridge()?.openNotificationSettings?.()
}
