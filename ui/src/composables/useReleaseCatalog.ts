import { computed, ref } from 'vue'
import { api, errorMessage } from '@/services/api'
import { runtime } from '@/services/runtime'
import { invokeWindowsUpdater } from '@/services/windows-updater'

export interface ReleaseCatalogAsset { name?: string; url?: string; size?: number }
export interface ReleaseResource {
  id: string
  name: string
  badge?: string
  platform?: string
  arch?: string
  current?: boolean
  version?: string
  tag?: string
  changelog?: string
  publishedAt?: string
  releaseUrl?: string
  githubUrl?: string
  asset?: ReleaseCatalogAsset | null
}
export interface ReleaseCatalogSnapshot {
  schemaVersion?: number
  repo?: string
  fetchedAt?: number
  stale?: boolean
  source?: string
  currentId?: string
  currentVersion?: string
  items: ReleaseResource[]
}

const STORAGE_KEY = 'clash.releaseCatalog.v1'
const REFRESH_TIMEOUT_MS = 12000
const CACHE_TTL_MS = 6 * 60 * 60 * 1000
const REPO_URL = 'https://github.com/Muzixy/Clash-App'

const snapshot = ref<ReleaseCatalogSnapshot>({ items: [], currentVersion: '' })
const loaded = ref(false)
const refreshing = ref(false)
const error = ref('')
let pendingRefresh: Promise<void> | null = null
let pendingInitialize: Promise<void> | null = null
let localVersionResolved = false

function persist() {
  try { localStorage.setItem(STORAGE_KEY, JSON.stringify(snapshot.value)) } catch { /* storage may be unavailable */ }
}

function storedSnapshot(): ReleaseCatalogSnapshot | null {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return null
    const value = JSON.parse(raw) as ReleaseCatalogSnapshot
    return value && Array.isArray(value.items) ? value : null
  } catch {
    return null
  }
}

function platformBadge(): string {
  switch (runtime.value.platform) {
    case 'windows': return 'Windows'
    case 'linux': return 'Linux'
    case 'fnos': return 'fnOS'
    case 'android': return 'Android'
    case 'docker': return 'Docker'
    case 'macos': return 'macOS'
    case 'ios': return 'iOS'
    default: return ''
  }
}

// Fresh installs keep at least the current client row locally so the update
// page renders without waiting for GitHub (or any network at all).
function seedSnapshot(): ReleaseCatalogSnapshot {
  return {
    schemaVersion: 1,
    fetchedAt: 0,
    stale: true,
    source: 'seed',
    currentId: 'current',
    currentVersion: '',
    items: [{ id: 'current', name: 'Clash', badge: platformBadge(), current: true, githubUrl: REPO_URL }],
  }
}

function applyRemote(remote: ReleaseCatalogSnapshot) {
  if (!remote || !Array.isArray(remote.items)) return
  const remoteFetched = remote.fetchedAt || 0
  const localFetched = snapshot.value.fetchedAt || 0
  // A server seed (fetchedAt 0) must not replace a cached live snapshot.
  if (remoteFetched === 0 && localFetched > 0 && snapshot.value.items.some(item => !item.current)) return
  if (remoteFetched < localFetched) return
  snapshot.value = { ...remote, currentVersion: snapshot.value.currentVersion || '' }
  persist()
}

async function resolveLocalVersion() {
  if (localVersionResolved) return
  localVersionResolved = true
  let version = runtime.value.version || ''
  if (runtime.value.platform === 'windows') {
    // Build-time version always matches the installer; package_info can be
    // stale or unavailable when the desktop IPC bridge is not ready yet.
    version = String(import.meta.env.VITE_APP_VERSION || '').trim()
    if (!version) {
      try { version = await invokeWindowsUpdater<string>('get_app_version') } catch { version = '' }
    }
    if (!version.trim()) version = runtime.value.version || ''
  }
  version = version.trim().replace(/^v/i, '')
  if (version && version !== snapshot.value.currentVersion) {
    snapshot.value = { ...snapshot.value, currentVersion: version }
    persist()
  }
}

async function syncFromServer() {
  try {
    const remote = await api<ReleaseCatalogSnapshot>('/api/app/releases')
    applyRemote(remote)
    if (!remote.fetchedAt || remote.stale) void refresh()
  } catch {
    // Keep the local seed/cache when the local API is unavailable.
  }
}

function initialize() {
  if (pendingInitialize) return pendingInitialize
  pendingInitialize = (async () => {
    if (!loaded.value) {
      const stored = storedSnapshot()
      snapshot.value = stored || seedSnapshot()
      if (!stored) persist()
      loaded.value = true
    }
    await resolveLocalVersion()
    await syncFromServer()
  })().finally(() => { pendingInitialize = null })
  return pendingInitialize
}

function refresh() {
  if (pendingRefresh) return pendingRefresh
  refreshing.value = true
  error.value = ''
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), REFRESH_TIMEOUT_MS)
  pendingRefresh = api<ReleaseCatalogSnapshot>('/api/app/releases/refresh', { method: 'POST', signal: controller.signal })
    .then(result => {
      if (result && Array.isArray(result.items)) {
        snapshot.value = { ...result, currentVersion: snapshot.value.currentVersion || '' }
        persist()
      }
    })
    .catch(cause => { error.value = errorMessage(cause) })
    .finally(() => {
      clearTimeout(timer)
      refreshing.value = false
      pendingRefresh = null
    })
  return pendingRefresh
}

const items = computed<ReleaseResource[]>(() => {
  const list = snapshot.value.items || []
  const current = list.find(item => item.current) || list.find(item => item.id === snapshot.value.currentId)
  if (!current) return list
  return [current, ...list.filter(item => item !== current)]
})
const currentItem = computed(() => items.value.find(item => item.current))
const currentVersion = computed(() => snapshot.value.currentVersion || '')
const fetchedAt = computed(() => snapshot.value.fetchedAt || 0)
const stale = computed(() => fetchedAt.value <= 0 || Date.now() - fetchedAt.value > CACHE_TTL_MS)

function comparePrerelease(left: string, right: string): number {
  if (!left && !right) return 0
  if (!left) return 1
  if (!right) return -1
  const a = left.split('.'), b = right.split('.')
  const length = Math.max(a.length, b.length)
  for (let index = 0; index < length; index++) {
    const x = a[index], y = b[index]
    if (x === undefined) return -1
    if (y === undefined) return 1
    const nx = /^\d+$/.test(x), ny = /^\d+$/.test(y)
    if (nx && ny) { const diff = Number(x) - Number(y); if (diff) return diff > 0 ? 1 : -1; continue }
    if (nx !== ny) return nx ? -1 : 1
    if (x !== y) return x > y ? 1 : -1
  }
  return 0
}

// Compares two versions (with optional leading v and pre-release suffix).
export function compareVersions(left?: string, right?: string): number {
  const parse = (value?: string) => {
    const clean = String(value || '').trim().replace(/^[vV]/, '')
    const dash = clean.indexOf('-')
    const core = (dash >= 0 ? clean.slice(0, dash) : clean).split('.').map(part => Number.parseInt(part, 10) || 0)
    return { core, pre: dash >= 0 ? clean.slice(dash + 1) : '' }
  }
  const a = parse(left), b = parse(right)
  const length = Math.max(a.core.length, b.core.length)
  for (let index = 0; index < length; index++) {
    const diff = (a.core[index] || 0) - (b.core[index] || 0)
    if (diff) return diff > 0 ? 1 : -1
  }
  return comparePrerelease(a.pre, b.pre)
}

export function useReleaseCatalog() {
  return {
    snapshot, loaded, refreshing, error, items, currentItem, currentVersion, fetchedAt, stale,
    initialize, refresh,
  }
}
