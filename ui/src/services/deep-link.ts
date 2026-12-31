/**
 * Windows 桌面壳的 `clash://` 深链解析与分发。
 * 非 Tauri 环境下自动成为空操作，不影响 fnOS / Web 部署。
 */

type TauriInternals = {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>
}

export type DeepLinkSubscription = { url: string; name: string }

const DEEP_LINK_EVENT = 'clash-deep-link'
const OPEN_SUBSCRIBE_EVENT = 'clash-open-subscribe'
let pending: DeepLinkSubscription | null = null

function internals(): TauriInternals | undefined {
  const candidate = (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
  if (!candidate || typeof candidate !== 'object') return undefined
  const invoke = (candidate as { invoke?: unknown }).invoke
  return typeof invoke === 'function' ? { invoke: invoke as TauriInternals['invoke'] } : undefined
}

function decodeBase64Utf8(input: string): string {
  const binary = atob(input)
  const bytes = Uint8Array.from(binary, char => char.charCodeAt(0))
  return new TextDecoder().decode(bytes)
}

/** 解析 Clash 系订阅深链，只接受 http(s) 订阅 URL，避免执行任意协议。 */
export function parseSubscriptionDeepLink(raw: string): DeepLinkSubscription | null {
  let parsed: URL
  try { parsed = new URL(raw) } catch { return null }
  if (parsed.protocol !== 'clash:') return null

  let target = ''
  let name = parsed.searchParams.get('name') || ''
  const queryUrl = parsed.searchParams.get('url') || parsed.searchParams.get('target')
  if (queryUrl) {
    target = queryUrl
  } else {
    // 兼容 clash://<base64> 形式（Clash for Windows 常用）。
    const payload = parsed.hostname + parsed.pathname.replace(/^\/+/, '')
    if (payload) {
      try { target = decodeBase64Utf8(payload) } catch { return null }
    }
  }
  if (!target) return null

  let subscription: URL
  try { subscription = new URL(target) } catch { return null }
  if (subscription.protocol !== 'http:' && subscription.protocol !== 'https:') return null
  return { url: subscription.toString(), name: name || subscription.hostname }
}

/** 消费尚未被「订阅配置」页处理的深链订阅（页面挂载时调用）。 */
export function consumePendingSubscription(): DeepLinkSubscription | null {
  const value = pending
  pending = null
  return value
}

function deliver(sub: DeepLinkSubscription) {
  pending = sub
  window.dispatchEvent(new CustomEvent(OPEN_SUBSCRIBE_EVENT, { detail: sub }))
}

/** 监听外壳派发的 clash-deep-link 事件，并补拉一次启动 URL 兜底冷启动时序。 */
export function initDeepLinkListener(onSubscription: (sub: DeepLinkSubscription) => void): () => void {
  const seen = new Set<string>()
  const handle = (raw: string) => {
    const sub = parseSubscriptionDeepLink(raw)
    if (!sub || seen.has(sub.url)) return
    seen.add(sub.url)
    onSubscription(sub)
  }
  const handleEvent = (event: Event) => {
    const detail = (event as CustomEvent<unknown>).detail
    if (Array.isArray(detail)) {
      detail.forEach(item => { if (typeof item === 'string') handle(item) })
    } else if (typeof detail === 'string') {
      handle(detail)
    }
  }
  // 外壳（Tauri 或 Android WebView JS Bridge）统一派发 clash-deep-link 事件，
  // 桌面/移动端共用同一份订阅解析与预填逻辑。
  window.addEventListener(DEEP_LINK_EVENT, handleEvent)

  // 冷启动时 Rust 的 eval 可能早于页面就绪，这里主动拉取一次 getCurrent。
  const bridge = internals()
  if (bridge) void bridge.invoke('plugin:deep-link|get_current').then(result => {
    if (Array.isArray(result)) {
      result.forEach(item => { if (typeof item === 'string') handle(item) })
    }
  }).catch(() => {})

  // Android 外壳：冷启动时 WebView 事件可能早于页面监听器，主动向 JS Bridge 拉取一次。
  const android = (window as unknown as { ClashAndroid?: { consumeDeepLink?: () => string } }).ClashAndroid
  if (android?.consumeDeepLink) {
    try {
      const raw = android.consumeDeepLink()
      if (raw) handle(raw)
    } catch {
      // 桥接不可用时忽略
    }
  }

  return () => window.removeEventListener(DEEP_LINK_EVENT, handleEvent)
}
