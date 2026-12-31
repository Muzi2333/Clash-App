import { computed, shallowRef } from 'vue'
import { api, APP_PREFIX } from './api'

// RuntimePlatform 与 01 设计文档 §5.3 的平台列一一对应。UI 只允许在本文件读取
// 平台名做文案与网络栈适配；功能显隐一律走 capabilities。
export type RuntimePlatform = 'windows' | 'linux' | 'fnos' | 'docker' | 'android' | 'macos' | 'ios'

// RuntimeCapabilities 与 pkg/api.Capabilities 的 13 个 json 字段保持一致。
export type RuntimeCapabilities = {
  appIcons: boolean
  appUpdates: boolean
  hostProxyEnvironment: boolean
  nativeFolderAuthorization: boolean
  externalCore: boolean
  tun: boolean
  bypassRouter: boolean
  installedApps: boolean
  foreground: boolean
  autoStart: boolean
  deepLink: boolean
  proxyAuth: boolean
  uiLanguage: boolean
}

export type RuntimeInfo = {
  platform: RuntimePlatform
  displayName?: string
  version: string
  capabilities: RuntimeCapabilities
}

const noCapabilities: RuntimeCapabilities = {
  appIcons: false,
  appUpdates: false,
  hostProxyEnvironment: false,
  nativeFolderAuthorization: false,
  externalCore: false,
  tun: false,
  bypassRouter: false,
  installedApps: false,
  foreground: false,
  autoStart: false,
  deepLink: false,
  proxyAuth: false,
  uiLanguage: false,
}

// 首帧能力表：fnOS 原生外壳以 /app/clash-for-fnos 前缀内嵌，主界面会立即挂载，
// 必须立刻按原生能力渲染；独立部署由 LoginGate 先取回 /api/runtime 再挂载主界面，
// 因此这里的默认值只需保守，不会造成功能误判。
const nativeEntry = Boolean(APP_PREFIX)
const initialCapabilities: RuntimeCapabilities = nativeEntry
  ? {
      appIcons: true,
      appUpdates: true,
      hostProxyEnvironment: true,
      nativeFolderAuthorization: true,
      externalCore: true,
      tun: true,
      bypassRouter: true,
      installedApps: true,
      foreground: false,
      autoStart: true,
      deepLink: true,
      proxyAuth: true,
      uiLanguage: true,
    }
  : noCapabilities

export const runtime = shallowRef<RuntimeInfo>({
  platform: nativeEntry ? 'fnos' : 'docker',
  version: '',
  capabilities: initialCapabilities,
})
export const appDisplayName = computed(() => runtime.value.displayName || 'Clash')

// 宿主网关（fnOS）与桌面/移动外壳（Windows、Android）由外部接管登录，界面不显示退出登录。
export const showsLogout = computed(() => !['fnos', 'windows', 'android'].includes(runtime.value.platform))

// fnOS 宿主提供主题与语言 SDK，仅在原生外壳内可用。
export const usesHostSdk = computed(() => runtime.value.platform === 'fnos')

// 系统代理的落地形态：Windows 桌面写注册表，其余平台写环境变量文件。
export const hostProxyStyle = computed<'registry' | 'environment'>(
  () => (runtime.value.platform === 'windows' ? 'registry' : 'environment'),
)

// 设置页「更新」分类的形态：应用内更新、Linux 安装包、容器镜像，或由桌面外壳接管（隐藏）。
export type UpdatePageMode = 'in-app' | 'package' | 'image' | 'none'
export const updatePageMode = computed<UpdatePageMode>(() => {
  switch (runtime.value.platform) {
    case 'windows':
      return 'in-app'
    case 'linux':
      return 'package'
    case 'docker':
      return 'image'
    case 'fnos':
      return 'none'
    default:
      return 'in-app'
  }
})
export const updatePageDescription = computed(() => {
  switch (updatePageMode.value) {
    case 'package':
      return 'Linux 安装包版本与升级方式'
    case 'image':
      return 'Docker 镜像版本与升级方式'
    default:
      return '应用版本、检查更新与更新提示'
  }
})

// —— 以下为部署形态差异带来的文案适配；组件只消费这些键，不再写平台条件分支。
export const tunScopeLabel = computed(() => {
  switch (runtime.value.platform) {
    case 'linux':
      return '接管 Linux 主机流量'
    case 'docker':
      return '接管当前网络范围内的流量'
    case 'fnos':
      return '接管 fnOS 系统流量'
    default:
      return '接管系统流量'
  }
})

export const tunScopeHint = computed(() => {
  switch (runtime.value.platform) {
    case 'linux':
      return '接管 Linux 主机流量；首页可以快速开关'
    case 'docker':
      return '接管当前部署网络范围内的流量；首页可以快速开关'
    case 'fnos':
      return '接管 NAS 系统流量；首页可以快速开关，这里配置完整参数'
    default:
      return '接管系统流量；首页可以快速开关，这里配置完整参数'
  }
})

export const tunRouteNotice = computed(() => {
  switch (runtime.value.platform) {
    case 'linux':
      return 'TUN 会修改 Linux 主机的系统路由与 DNS 流向。'
    case 'docker':
      return 'TUN 修改所在网络命名空间的路由。Host 网络下作用于宿主；Bridge 网络下作用于容器。'
    case 'fnos':
      return 'TUN 会修改 fnOS 的系统路由与 DNS 流向。'
    default:
      return 'TUN 会修改系统的路由与 DNS 流向。'
  }
})

export const systemHostsLabel = computed(() => {
  switch (runtime.value.platform) {
    case 'linux':
      return '读取 Linux 主机的 hosts 文件'
    case 'docker':
      return '读取容器内 hosts 文件'
    case 'fnos':
      return '读取 fnOS 的系统 hosts 文件'
    default:
      return '读取系统的 hosts 文件'
  }
})

export const coreLaunchHint = computed(() => {
  switch (runtime.value.platform) {
    case 'linux':
      return '由应用管理 Linux 主机上的 Mihomo 启动、停止和更新。'
    case 'docker':
      return '由应用管理容器内 Mihomo 的启动、停止和更新。'
    case 'fnos':
      return '托管：由应用管理内核启停。外部：连接本机已有 Mihomo，并停止托管内核。'
    default:
      return '由应用管理本机 Mihomo 的启动、停止和更新。'
  }
})

export const controllerAddressHint = computed(() => {
  switch (runtime.value.platform) {
    case 'linux':
      return '填写 Linux 主机可访问的地址，保存后再测试连接。'
    case 'docker':
      return '填写容器内可访问的地址，保存后再测试连接。'
    case 'fnos':
      return '填写 fnOS 主机可访问的地址，保存后再测试连接。'
    default:
      return '填写可访问的地址，保存后再测试连接。'
  }
})

export const localDiscoveryHint = computed(() => {
  switch (runtime.value.platform) {
    case 'linux':
      return '读取托管 Mihomo 配置和 APP_IMPORT_PATHS 指定的导入目录'
    case 'docker':
      return '读取容器内 Mihomo 配置和明确挂载的导入目录'
    default:
      return '自动读取当前 Mihomo 配置；用户文件仅从授权目录读取'
  }
})

export const localImportHint = computed(() => {
  switch (runtime.value.platform) {
    case 'linux':
      return '请通过 APP_IMPORT_PATHS 指定 YAML 导入目录；也可以直接上传配置文件。'
    case 'docker':
      return '请将 YAML 目录挂载到容器，并通过 APP_IMPORT_PATHS 指定；也可以直接上传配置文件。'
    default:
      return runtime.value.capabilities.nativeFolderAuthorization
        ? '如需从共享目录导入 YAML，请先授权访问目录；也可以直接上传配置文件。'
        : '如需导入 YAML，请先授权访问目录；也可以直接上传配置文件。'
  }
})

export const proxyEnableLabel = computed(() =>
  hostProxyStyle.value === 'registry' ? '启用 Windows 系统代理' : '启用代理环境变量',
)

export const proxyBypassHint = computed(() =>
  hostProxyStyle.value === 'registry'
    ? '保存为 Windows 代理绕过列表（ProxyOverride）；多个条目以英文逗号分隔。'
    : '保存为 NO_PROXY；多个条目会以英文逗号分隔。',
)

export const proxyScopeNotice = computed(() =>
  hostProxyStyle.value === 'registry'
    ? 'Windows 会将代理写入当前用户的 Internet Settings 注册表（ProxyEnable / ProxyServer / ProxyOverride），并通知系统刷新；大多数桌面程序会立即生效。'
    : '应用使用 HTTP_PROXY、HTTPS_PROXY、ALL_PROXY 和 NO_PROXY 环境变量；修改主要对新启动的进程与新登录会话生效。',
)

// The shell watches this to keep "page · application" in the window title.
export const activePageTitle = shallowRef('')
export function setDocumentTitle(page: string): void {
  activePageTitle.value = page
  document.title = page ? `${page} · ${appDisplayName.value}` : appDisplayName.value
}
export async function loadRuntime(signal?: AbortSignal) {
  const info = await api<RuntimeInfo>('/api/runtime', { signal })
  if (signal?.aborted) throw signal.reason
  runtime.value = info
  setDocumentTitle(activePageTitle.value)
}
