import type { AppUpdateInfo } from '@/types/api'
import { runtime } from '@/services/runtime'

type TauriCore = { invoke<T>(command: string): Promise<T> }
declare global {
  interface Window { __TAURI_INTERNALS__?: { invoke<T>(command: string): Promise<T> } }
}

export function invokeWindowsUpdater<T>(command: 'check_app_update' | 'install_app_update' | 'get_app_version'): Promise<T> {
  if (runtime.value.platform !== 'windows') return Promise.reject(new Error('Windows 更新器仅适用于 Windows 桌面版'))
  const invoke = window.__TAURI_INTERNALS__?.invoke as TauriCore['invoke'] | undefined
  if (!invoke) return Promise.reject(new Error('Windows 桌面更新器不可用'))
  return invoke<T>(command)
}

export async function checkWindowsAppUpdate(): Promise<AppUpdateInfo> {
  return invokeWindowsUpdater<AppUpdateInfo>('check_app_update')
}
