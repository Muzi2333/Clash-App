import { beforeEach, describe, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({ api: vi.fn(), installApk: vi.fn() }))

vi.mock('@/services/api', () => ({
  api: mocks.api,
  APP_PREFIX: '',
  errorMessage: (cause: unknown) => (cause instanceof Error ? cause.message : String(cause)),
}))
vi.mock('@/composables/useApkUpdate', () => ({
  useApkUpdate: () => ({
    progress: { value: { stage: 'idle' } },
    installing: { value: false },
    percent: { value: -1 },
    stageLabel: { value: '' },
    detail: { value: '' },
    errorText: { value: '' },
    install: mocks.installApk,
  }),
}))

const androidRelease = {
  currentVersion: '0.1.12',
  sourceConfigured: true,
  updateAvailable: true,
  latest: { tag: 'v0.1.13', asset: { name: 'Clash-Android-0.1.13.apk', url: 'https://github.com/Muzixy/Clash-App/releases/download/v0.1.13/Clash-Android-0.1.13.apk' } },
}

describe('android in-app update flow', () => {
  beforeEach(() => {
    vi.resetModules()
    mocks.api.mockReset()
    mocks.installApk.mockReset().mockResolvedValue(undefined)
  })

  it('fetches release info on demand before starting the apk download', async () => {
    const { runtime } = await import('@/services/runtime')
    runtime.value = {
      platform: 'android',
      version: '0.1.12',
      capabilities: { appIcons: false, appUpdates: true, hostProxyEnvironment: false, nativeFolderAuthorization: false, externalCore: false, tun: true, bypassRouter: false, installedApps: false, foreground: false, autoStart: false, deepLink: false, proxyAuth: false, uiLanguage: false },
    }
    mocks.api.mockImplementation(async (path: string) => path === '/api/app/check-update' ? androidRelease : {})
    const { useAppUpdateFlow } = await import('./useAppUpdateFlow')
    const flow = useAppUpdateFlow()

    // 设置页“立即更新”在启动检查完成前打开弹窗：此时 info.latest 为空。
    expect(flow.latestVersion.value).toBe('')
    await flow.confirmUpdate()

    expect(mocks.api).toHaveBeenCalledWith('/api/app/check-update', expect.anything())
    expect(mocks.installApk).toHaveBeenCalledWith(androidRelease.latest.asset.url)
    expect(flow.latestVersion.value).toBe('0.1.13')
  })

  it('opens the modal with version info by checking when latest is unknown', async () => {
    const { runtime } = await import('@/services/runtime')
    runtime.value = {
      platform: 'android',
      version: '0.1.12',
      capabilities: { appIcons: false, appUpdates: true, hostProxyEnvironment: false, nativeFolderAuthorization: false, externalCore: false, tun: true, bypassRouter: false, installedApps: false, foreground: false, autoStart: false, deepLink: false, proxyAuth: false, uiLanguage: false },
    }
    mocks.api.mockImplementation(async (path: string) => path === '/api/app/check-update' ? androidRelease : {})
    const { useAppUpdateFlow } = await import('./useAppUpdateFlow')
    const flow = useAppUpdateFlow()
    flow.openUpdateModal()
    await Promise.resolve()
    await Promise.resolve()
    expect(mocks.api).toHaveBeenCalledWith('/api/app/check-update', expect.anything())
    expect(flow.latestVersion.value).toBe('0.1.13')
  })
})
