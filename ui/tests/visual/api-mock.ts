// 视觉回归测试的固定 API mock：与 /api/* 契约同源，页面在无后端时也能稳定渲染。
// 所有响应都在浏览器端由 page.route 拦截，不发起真实网络请求。
export const runtimeInfo = {
  platform: 'windows',
  displayName: 'Clash',
  version: '1.7.4',
  capabilities: {
    appIcons: false,
    appUpdates: false,
    hostProxyEnvironment: true,
    nativeFolderAuthorization: false,
    externalCore: true,
    tun: true,
    bypassRouter: false,
    installedApps: false,
    foreground: false,
    autoStart: true,
    deepLink: true,
    proxyAuth: true,
    uiLanguage: true,
  },
}

export const authSession = { required: false, authenticated: true }

const status = {
  online: true,
  version: { version: 'v1.19.0' },
  configs: { mode: 'rule', mixedPort: 7890 },
  connections: { count: 2, uploadTotal: 1024, downloadTotal: 2048, memory: 4096 },
}

const proxies = {
  proxies: {
    GLOBAL: { type: 'Selector', now: '节点选择', all: ['节点选择', 'DIRECT'] },
    节点选择: { type: 'Selector', now: '香港 01', all: ['香港 01', '日本 01', 'DIRECT'] },
    '香港 01': { type: 'Shadowsocks', all: ['香港 01'] },
    '日本 01': { type: 'Trojan', all: ['日本 01'] },
    DIRECT: { type: 'Direct', all: ['DIRECT'] },
  },
  groupOrder: ['GLOBAL', '节点选择'],
}

const rules = {
  rules: [
    { type: 'Domain', payload: 'example.com', proxy: '节点选择', enabled: true },
    { type: 'RuleSet', payload: 'geosite:cn', proxy: 'DIRECT', enabled: true },
    { type: 'Match', payload: '', proxy: '节点选择', enabled: true },
  ],
}

const connections = {
  connections: [
    { id: 'c1', metadata: { host: 'example.com', destinationPort: '443', network: 'tcp', type: 'HTTPS' }, upload: 512, download: 1024, chains: ['节点选择', '香港 01'], rule: 'Domain', rulePayload: 'example.com' },
    { id: 'c2', metadata: { host: 'api.example.org', destinationPort: '443', network: 'tcp', type: 'HTTPS' }, upload: 2048, download: 4096, chains: ['DIRECT'], rule: 'Match', rulePayload: '' },
  ],
}

const profiles = {
  items: [
    { id: 'p1', name: '默认订阅', type: 'local', updatedAt: 1767000000 },
    { id: 'p2', name: '备用订阅', type: 'url', url: 'https://example.com/sub', updatedAt: 1767000000 },
  ],
  current: 'p1',
}

const settings = {
  theme: 'system',
  language: 'system',
  bypassPageEnabled: false,
  notifyAppUpdates: true,
  persistSelections: false,
  controller: 'http://127.0.0.1:9090',
  hasSecret: false,
  logDisplayLimit: 500,
}

const networkSettings = {
  settings: {
    controller: { enabled: true, port: 9090, bindAddress: '127.0.0.1' },
    mixed: { enabled: true, port: 7890, bindAddress: '127.0.0.1' },
    socks: { enabled: false, port: 7891, bindAddress: '127.0.0.1' },
    http: { enabled: false, port: 7892, bindAddress: '127.0.0.1' },
    redir: { enabled: false, port: 7893, bindAddress: '127.0.0.1' },
    tproxy: { enabled: false, port: 7894, bindAddress: '127.0.0.1' },
    allowLan: false,
    bindAddress: '*',
    core: { ipv6: false, unifiedDelay: false },
    tun: {
      enabled: false, stack: 'system', congestionController: 'cubic', mtu: 1500,
      routeExcludeAddress: [], autoRoute: true, autoRedirect: true,
      autoDetectInterface: true, dnsHijack: false, strictRoute: false,
    },
    dnsOverrideEnabled: false,
    dnsEnabled: true,
    dns: {
      enable: true, ipv6: false, preferH3: false, respectRules: false, useHosts: false,
      useSystemHosts: false, directNameserverFollowPolicy: false,
      listen: '127.0.0.1:1053', enhancedMode: 'fake-ip', fakeIpRange: '198.18.0.0/16',
      fakeIpRange6: 'fc00::/18', fakeIpFilterMode: 'blacklist', fallbackGeoip: false,
      fallbackGeoipCode: 'CN',
    },
  },
  tunCapability: { supported: true, message: '' },
}

const proxyEnvironment = {
  management: {
    active: false,
    mixedPort: 7890,
    settings: {
      enabled: false, followMixedPort: true, port: 7890,
      noProxy: 'localhost,127.0.0.1,::1', targets: { environment: true, profile: true, bashrc: true },
    },
  },
  files: [{ path: '/etc/environment', exists: true, readable: true, variables: [] }],
}

const systemStatus = {
  available: true,
  privileged: true,
  coreMode: 'managed',
  version: { version: 'v1.19.0' },
  bootstrap: { state: 'stopped', mode: 'managed', delivery: 'online' },
}

const trafficHistory = {
  samples: [
    { time: 1767000000, upload: 1024, download: 2048 },
    { time: 1767000005, upload: 2048, download: 4096 },
  ],
}

const logs = { lines: ['info: core started', 'info: rule matched example.com -> 节点选择'], entries: [], total: 2 }
const logSettings = { core: { enabled: true, level: 'info' }, settings: { level: 'info', limit: 500 } }

const emptyProfiles = { items: [], current: '' }
const localDiscovery = { runtime: null, processes: [], candidates: [], authorizedPaths: [] }

const responses = {
  '/api/runtime': runtimeInfo,
  '/api/auth/session': authSession,
  '/api/status': status,
  '/api/system/status': systemStatus,
  '/api/proxies': proxies,
  '/api/providers': { providers: {} },
  '/api/rules': rules,
  '/api/rule-providers': { providers: {} },
  '/api/connections': connections,
  '/api/profiles': profiles,
  '/api/profiles/default-user-agent': { userAgent: 'clash-verge/v2.0.0' },
  '/api/settings': settings,
  '/api/settings/secret': { hasSecret: false },
  '/api/network/settings': networkSettings,
  '/api/network/tun/state': { phase: 'idle', enabled: false, message: '' },
  '/api/system/proxy-environment': proxyEnvironment,
  '/api/traffic-history': trafficHistory,
  '/api/exit-location': { location: '未知', ip: '203.0.113.10' },
  '/api/logs/history': logs,
  '/api/logs/core': logs,
  '/api/logs/settings': logSettings,
  '/api/geo/status': { available: true, status: 'idle', message: '' },
  '/api/geo/settings': { autoUpdate: false },
  '/api/delay-settings': { url: 'https://www.gstatic.com/generate_204', timeout: 5000, concurrency: 8 },
  '/api/config/effective': { content: 'mixed-port: 7890\nmode: rule\n' },
  '/api/config/editor': { content: 'mixed-port: 7890\nmode: rule\n', revision: '1' },
  '/api/health': { status: 'ok' },
  '/api/local-config/discover': localDiscovery,
  '/api/app/update-info': { currentVersion: '1.7.4', sourceConfigured: false, platform: 'x64', delivery: 'installer', updateAvailable: null },
  '/api/app/check-update': { currentVersion: '1.7.4', updateAvailable: false },
  '/api/app/update/status': { stage: 'idle', progress: 0 },
  '/api/core/operation/status': { active: false, stage: 'idle', message: '' },
  '/api/core/bootstrap/status': { state: 'stopped', mode: 'managed', delivery: 'online' },
  '/api/core/download-info': { version: 'v1.19.0', delivery: 'online' },
  '/api/network/settings/status': { state: 'idle', message: '' },
  '/api/network/tun/status': { active: false, enabled: false, stage: 'idle', message: '' },
  '/api/network/bypass/preferences': { enabled: false },
  '/api/network/bypass/csrf': { token: 'test-token' },
  '/api/network/bypass': { supported: true, status: 'idle', message: '' },
  '/api/network/bypass/rules': { rules: [] },
  '/api/rule-providers/update-all': { success: 0, failed: 0, fallback: 0 },
  '/api/providers/update-all': { success: 0, failed: 0 },
}

const prefixes = [
  ['/api/proxies/', { proxies: {}, delay: 0 }],
  ['/api/providers/', {}],
  ['/api/logs/core', logs],
  ['/api/network/tun', { active: false, enabled: false, stage: 'idle', message: '' }],
]

function json(body, status = 200) {
  return {
    status,
    contentType: 'application/json',
    headers: { 'access-control-allow-origin': '*' },
    body: JSON.stringify(body),
  }
}

export async function installApiMock(page) {
  await page.route('**/api/**', route => {
    const url = new URL(route.request().url())
    const path = url.pathname
    if (path.endsWith('/stream')) {
      return route.fulfill({ status: 200, contentType: 'text/event-stream', body: '' })
    }
    if (path in responses) return route.fulfill(json(responses[path]))
    for (const [prefix, body] of prefixes) {
      if (path.startsWith(prefix)) return route.fulfill(json(body))
    }
    return route.fulfill(json({}))
  })
  await page.route('**/api/**/stream', route => route.fulfill({ status: 200, contentType: 'text/event-stream', body: '' }))
}
