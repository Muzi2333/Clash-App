<script setup lang="ts">
import { t, getLocale } from '@/services/i18n'

import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import AppSelect from '@/components/AppSelect.vue'
import AsyncState from '@/components/AsyncState.vue'
import BaseModal from '@/components/BaseModal.vue'
import ConfigErrorNotice from '@/components/ConfigErrorNotice.vue'
import { describeConfigError } from '@/services/config-error'
import ProfileExtensionEditor from '@/components/ProfileExtensionEditor.vue'
import RuleImportModal from '@/components/RuleImportModal.vue'
import { api, errorMessage, isAbortError, jsonRequest } from '@/services/api'
import { formatBytes, formatTime, normalizeSubscriptionInfo } from '@/services/format'
import { pickAndroidConfigFile, restartAndroidVpn } from '@/services/android-vpn'
import { runtime } from '@/services/runtime'
import { streamProfileJob } from '@/services/profile-jobs'
import { dismissConfigErrors, notify } from '@/services/toast'
import { openExternalUrl } from '@/services/external-links'
import { consumePendingSubscription, type DeepLinkSubscription } from '@/services/deep-link'
import type { LocalConfigCandidate, LocalDiscoveryResponse, LocalRuntime, ProfileExtensionKind, ProfileItem, ProfileJob, ProfilesResponse } from '@/types/api'

import { localDiscoveryHint, localImportHint } from '@/services/runtime'
import { useCoreHealth } from '@/composables/useCoreHealth'

type RemoteForm = { userAgent: string; name: string; url: string; website: string; intervalMinutes: number; autoUpdate: boolean; autoApply: boolean }
const emptyForm = (): RemoteForm => ({ userAgent: '', name: '', url: '', website: '', intervalMinutes: 360, autoUpdate: true, autoApply: false })
// 订阅官网：添加时根据订阅 URL 自动识别域名作为默认值；用户手动填写/清空后不再覆盖。
const websiteTouched = ref(false)
const websiteAuto = ref(false)
function guessWebsiteFromUrl(raw: string) {
  const text = raw.trim()
  if (!text) return ''
  try {
    const candidate = /^[a-zA-Z][\w+.-]*:\/\//.test(text) ? text : `https://${text}`
    const url = new URL(candidate)
    if ((url.protocol !== 'http:' && url.protocol !== 'https:') || !url.hostname) return ''
    // 只取协议 + 主机（含非默认端口），去掉订阅路径与 token。
    return `${url.protocol}//${url.host}`
  } catch { return '' }
}
function normalizedWebsite(raw: string) {
  const text = raw.trim()
  if (!text) return ''
  const candidate = /^[a-zA-Z][\w+.-]*:\/\//.test(text) ? text : `https://${text}`
  try {
    const url = new URL(candidate)
    if ((url.protocol !== 'http:' && url.protocol !== 'https:') || !url.hostname) return null
    return candidate
  } catch { return null }
}
function safeWebsiteUrl(item: ProfileItem) {
  const value = String(item.website || item.profileWebPageUrl || '').trim()
  if (!value) return ''
  try {
    const url = new URL(/^[a-zA-Z][\w+.-]*:\/\//.test(value) ? value : `https://${value}`)
    return url.protocol === 'http:' || url.protocol === 'https:' ? url.href : ''
  } catch { return '' }
}
const defaultBusy = ref(false)
const orderedItems = computed(() => [...items.value].sort((left, right) => Number(Boolean(right.default || right.managed)) - Number(Boolean(left.default || left.managed))))
async function toggleDefaultSubscription(item: ProfileItem) {
  defaultBusy.value = true
  try {
    const enabled = item.enabled === false
    await api(`/api/profiles/${item.id}`, jsonRequest('PATCH', { enabled }))
    notify(enabled ? '默认订阅已启用' : '默认订阅已停用')
    await loadProfiles()
  } catch (cause) { notify(errorMessage(cause), true) }
  finally { defaultBusy.value = false }
}
const loading = ref(true), error = ref(''), localLoading = ref(true), localError = ref(''), modal = ref<'remote' | 'file' | null>(null)
const items = ref<ProfileItem[]>([]), discovery = ref<LocalDiscoveryResponse>({}), editing = ref<ProfileItem | null>(null), busyId = ref('')
const deleteTarget = ref<ProfileItem | null>(null)
const profileJobs = reactive<Record<string, ProfileJob>>({})
const extensionProfile = ref<ProfileItem | null>(null), extensionKind = ref<ProfileExtensionKind | null>(null)
const extensionGlobal = ref(false)
const ruleImportOpen = ref(false), ruleImportProfile = ref<ProfileItem | null>(null)
function openRuleImport(item?: ProfileItem) {
  closeEditMenu()
  ruleImportProfile.value = item || null
  ruleImportOpen.value = true
}
const { health, loading: coreHealthLoading, refresh: refreshCoreHealth } = useCoreHealth()
const vergeFallback = 'clash-verge/v2.5.10'
const defaultUserAgent = ref(vergeFallback)
const uaSelection = ref('default')
const presetUserAgents = computed(() => {
  const version = [health.value?.version?.version, discovery.value.runtime?.binaryVersion]
    .map(value => value?.match(/^v?(\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?)$/)?.[1]).find(Boolean)
  return [
    { value: version ? `mihomo/v${version}` : 'mihomo', disabled: !version },
    { value: 'clash.meta/alpha' },
  ].map(option => ({ ...option, label: option.value }))
})
const userAgentOptions = computed(() => [
  { value: 'default', label: [t('默认'), defaultUserAgent.value].filter(Boolean).join(' · ') },
  ...presetUserAgents.value,
  { value: 'custom', label: t('自定义') },
])

watch(modal, async (current, _, onCleanup) => {
  if (current !== 'remote') return
  if (!coreHealthLoading.value) void refreshCoreHealth().catch(() => {})
  const controller = new AbortController()
  onCleanup(() => controller.abort())
  try {
    const data = await api<{ userAgent: string }>('/api/profiles/default-user-agent', { signal: controller.signal })
    if (!controller.signal.aborted && data.userAgent) defaultUserAgent.value = data.userAgent
  } catch {
    // Keep the last known default when the gateway is unavailable.
  }
})
const openEditMenuId = ref('')
const form = reactive<RemoteForm>(emptyForm()), fileName = ref('本地配置'), selectedFile = ref<File | null>(null)
const importedPaths = computed(() => new Set(items.value.map(item => item.sourcePath).filter(Boolean)))
let alive = true
const jobControllers = new Map<string, AbortController>()

// Preserve a selected literal if a background refresh replaces its preset.
watch(presetUserAgents, options => {
  const selected = uaSelection.value
  if (selected === 'default' || selected === 'custom' || options.some(option => option.value === selected)) return
  form.userAgent = selected
  uaSelection.value = 'custom'
})

async function chooseAndroidConfigFile() {
  if (busyId.value === 'file') return
  try {
    const picked = await pickAndroidConfigFile()
    if (!picked) return
    selectedFile.value = new File([picked.content], picked.name, { type: 'text/yaml' })
    fileName.value = picked.name.replace(/\.(?:ya?ml|txt)$/i, '') || '本地配置'
  } catch (cause) {
    notify(errorMessage(cause), true)
  }
}

function openRemote(item?: ProfileItem) {
  editing.value = item || null
  const savedUA = item?.customUserAgent || ''
  const isPreset = presetUserAgents.value.some(option => !option.disabled && option.value === savedUA)
  uaSelection.value = isPreset ? savedUA : (savedUA ? 'custom' : 'default')
  // 编辑已有订阅时保留原官网（即使为空也不因 URL 触发覆盖）；添加时允许自动识别。
  websiteTouched.value = Boolean(item)
  websiteAuto.value = false
  Object.assign(form, item ? { userAgent: item.customUserAgent || '', name: item.name, url: item.url || '', website: item.website || '', intervalMinutes: item.intervalMinutes ?? 360, autoUpdate: Boolean(item.autoUpdate), autoApply: Boolean(item.autoApply) } : emptyForm())
  modal.value = 'remote'
}

watch(() => form.url, url => {
  if (modal.value !== 'remote' || websiteTouched.value) return
  const guess = guessWebsiteFromUrl(url)
  form.website = guess
  websiteAuto.value = Boolean(guess)
})

function onWebsiteInput() {
  websiteTouched.value = true
  websiteAuto.value = false
}
function toggleEditMenu(item: ProfileItem) {
  openEditMenuId.value = openEditMenuId.value === item.id ? '' : item.id
}
function closeEditMenu() { openEditMenuId.value = '' }
function handlePagePointerDown(event: PointerEvent) {
  if (!(event.target instanceof Element) || !event.target.closest('.profile-edit-menu')) closeEditMenu()
}
function handlePageKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') closeEditMenu()
}
function openExtension(item: ProfileItem, kind: ProfileExtensionKind) {
  closeEditMenu()
  extensionGlobal.value = false
  extensionProfile.value = item
  extensionKind.value = kind
}
function openGlobalExtension(kind: 'rules' | 'override' | 'script') {
  extensionGlobal.value = true
  extensionProfile.value = null
  extensionKind.value = kind
}
function closeExtension() {
  extensionGlobal.value = false
  extensionProfile.value = null
  extensionKind.value = null
}
function downloadText(item: ProfileItem) {
  const info = item.lastDownload
  if (!info) return ''
  const attempts = info.attempts || []
  const summary = attempts.map(a => a.skipped ? `${t(a.label)}: ${t('跳过')}` : a.status ? `${t(a.label)}: HTTP ${a.status}` : `${t(a.label)}: ${t(a.error || '失败')}`).join(getLocale() === 'en-US' ? '; ' : '；')
  const ok = Boolean(info.method && info.method !== 'failed' && ((Number(info.status) >= 200 && Number(info.status) < 300) || Number(info.status) === 304))
  return ok ? `${t('最近下载：')}${t(info.label || info.method)} · ${info.unchanged ? `${t('内容未变化 ·')} ` : `HTTP ${info.status} · `}${Number(info.durationMs || 0)} ms` : `${t('最近下载：')}${t(info.label || '更新失败')}${summary ? ` · ${summary}` : ''}`
}
function quota(item: ProfileItem) {
  const info = normalizeSubscriptionInfo(item.subscriptionInfo)
  if (!info) return null
  const used = info.upload + info.download, remain = info.total > 0 ? Math.max(0, info.total - used) : 0
  const percent = info.total > 0 ? Math.max(0, Math.min(100, used / info.total * 100)) : 0
  if (!info.expire) return { used, remain, total: info.total, percent, expire: '长期有效', className: '' }
  const ms = info.expire > 1e12 ? info.expire : info.expire * 1000, days = Math.ceil((ms - Date.now()) / 86_400_000)
  return { used, remain, total: info.total, percent, expire: days < 0 ? '已过期' : days === 0 ? '今天到期' : `${new Date(ms).toLocaleDateString(getLocale())} · 剩余 ${days} 天`, className: days < 0 ? 'bad' : days <= 7 ? 'warn' : '' }
}
function candidateState(item: LocalConfigCandidate) { return item.readable ? '可读取' : item.permissionDenied || item.exists ? '无读取权限' : '未找到' }
function runtimeTitle(runtime: LocalRuntime) {
  if (runtime.mode === 'managed') return runtime.running ? 'Manager 正在托管 Mihomo Core' : '已选择 Manager 托管模式'
  if (runtime.mode === 'external') return runtime.running ? '本机 Mihomo Core 正在运行' : '已选择本机 Core 模式'
  return runtime.running ? '已检测到 Mihomo Core' : '正在自动检测 Mihomo Core'
}
function runtimeDetail(runtime: LocalRuntime) {
  if (!runtime.running) return t(runtime.message || '当前未检测到运行中的 Core，请到设置页面检查启动状态')
  const identity = [runtime.pid ? `PID ${runtime.pid}` : '', runtime.binaryVersion ? `v${runtime.binaryVersion.replace(/^v/, '')}` : ''].filter(Boolean).join(' · ')
  return [identity, runtime.configPath ? t('配置 {arg0}', { arg0: runtime.configPath }) : runtime.binaryPath].filter(Boolean).join(' · ')
}
function runtimeTag(runtime: LocalRuntime) { return runtime.mode === 'managed' ? '托管模式' : runtime.mode === 'external' ? '本机 Core' : '自动检测' }

async function loadProfiles() {
  try { const data = await api<ProfilesResponse>('/api/profiles'); if (alive) { items.value = data.items || []; error.value = '' } }
  catch (cause) { if (alive) error.value = errorMessage(cause) }
  finally { if (alive) loading.value = false }
}
async function scan() {
  localLoading.value = true
  try { discovery.value = await api<LocalDiscoveryResponse>('/api/local-config/discover'); localError.value = '' }
  catch (cause) { localError.value = errorMessage(cause) }
  finally { localLoading.value = false }
}
async function saveRemote() {
  if (!form.name.trim()) return notify('请输入订阅名称', true)
  if (!form.url.trim()) return notify('请输入订阅 URL', true)
  if (!Number.isFinite(form.intervalMinutes) || form.intervalMinutes < 5) return notify('更新间隔不能小于 5 分钟', true)
  const website = normalizedWebsite(form.website)
  if (website === null) return notify('订阅官网必须是有效的 http/https 地址，留空则不显示官网入口', true)
  busyId.value = 'remote'
  try {
    const selectedUA = uaSelection.value === 'custom' ? form.userAgent.trim()
      : uaSelection.value === 'default' ? '' : uaSelection.value
    const payload = { ...form, userAgent: selectedUA, name: form.name.trim(), url: form.url.trim(), website }
    await api(editing.value ? `/api/profiles/${editing.value.id}` : '/api/profiles', jsonRequest(editing.value ? 'PATCH' : 'POST', payload))
    notify(editing.value ? '订阅设置已保存' : '订阅已添加'); modal.value = null; await loadProfiles()
  } catch (cause) { notify(errorMessage(cause), true) }
  finally { busyId.value = '' }
}
async function importFile() {
  if (!selectedFile.value) return notify('请选择文件', true)
  busyId.value = 'file'
  try { await api('/api/profiles/import', jsonRequest('POST', { name: fileName.value.trim() || '本地配置', content: await selectedFile.value.text() })); modal.value = null; notify('已导入'); selectedFile.value = null; fileName.value = '本地配置'; await loadProfiles() }
  catch (cause) { notify(errorMessage(cause), true) }
  finally { busyId.value = '' }
}
async function importNas(candidate: LocalConfigCandidate, apply: boolean) {
  if (!candidate.token) return
  busyId.value = `local-${candidate.token}-${apply}`
  try { const result = await api<{ sourcePath?: string }>('/api/local-config/import', jsonRequest('POST', { token: candidate.token, apply })); notify(`${apply ? '已导入并应用' : '已导入'}：${result.sourcePath || candidate.path}`); await Promise.all([loadProfiles(), scan()]) }
  catch (cause) { notify(errorMessage(cause), true) }
  finally { busyId.value = '' }
}
async function runProfileJob(item: ProfileItem, operation: 'update' | 'activate') {
  busyId.value = `${operation}-${item.id}`
  try {
    let job = await api<ProfileJob>(`/api/profiles/${item.id}/${operation}`, { method: 'POST' })
    if (!job.jobId) throw new Error('未获取到后台任务')
    profileJobs[item.id] = job
    const controller = new AbortController()
    jobControllers.set(item.id, controller)
    job = await streamProfileJob(job.jobId, next => { if (alive) profileJobs[item.id] = next }, controller.signal)
    if (job.state === 'failed') {
      profileJobs[item.id] = { ...job, message: job.error ? `${job.message || '操作失败'}：${job.error}` : job.message }
      throw new Error(job.error || (operation === 'update' ? '订阅更新失败' : '配置应用失败'))
    }
    if (operation === 'update') {
      const dl = job.result?.lastDownload
      notify(dl?.unchanged ? `订阅没有变化 · ${Number(dl.durationMs || 0)} ms` : dl?.label ? `订阅更新完成 · ${dl.label} · ${Number(dl.durationMs || 0)} ms` : '订阅配置已安全更新')
    } else {
      dismissConfigErrors()
      notify(job.result?.unchanged ? '配置内容没有变化，已跳过重复应用' : `配置已应用并同步到 ${job.result?.target || '启动配置'} · ${Number(job.result?.durationMs || 0)} ms`)
      // Android 嵌入式内核：TUN fd 一次性，配置变更后由壳重启 VPN 加载新配置。
      if (runtime.value.platform === 'android' && job.result?.activation?.method === 'deferred-restart') {
        notify('正在重启 VPN 以加载新配置…')
        window.setTimeout(() => { restartAndroidVpn() }, 600)
      }
    }
    window.setTimeout(() => { if (profileJobs[item.id]?.jobId === job.jobId) delete profileJobs[item.id] }, 1800)
  } catch (cause) { if (!isAbortError(cause)) notify(errorMessage(cause), true) }
  finally { jobControllers.delete(item.id); busyId.value = ''; await loadProfiles() }
}
async function extensionSaved() {
  const id = extensionGlobal.value ? items.value.find(item => item.current)?.id : extensionProfile.value?.id
  if (id) delete profileJobs[id]
  await loadProfiles()
}
function update(item: ProfileItem) { return runProfileJob(item, 'update') }
function activate(item: ProfileItem) { return runProfileJob(item, 'activate') }
async function remove(item: ProfileItem) {
  deleteTarget.value = item
}
async function confirmRemove() {
  const item = deleteTarget.value
  if (!item) return
  deleteTarget.value = null
  try { await api(`/api/profiles/${item.id}`, { method: 'DELETE' }); notify('已删除'); await loadProfiles() }
  catch (cause) { notify(errorMessage(cause), true) }
}
function applyDeepLinkSubscription(sub: DeepLinkSubscription) {
  openRemote()
  Object.assign(form, { name: sub.name, url: sub.url })
}
function onDeepLinkSubscribe() {
  const sub = consumePendingSubscription()
  if (sub) applyDeepLinkSubscription(sub)
}
onMounted(() => {
  window.addEventListener('pointerdown', handlePagePointerDown)
  window.addEventListener('keydown', handlePageKeydown)
  window.addEventListener('clash-open-subscribe', onDeepLinkSubscribe)
  const pending = consumePendingSubscription()
  if (pending) applyDeepLinkSubscription(pending)
  return Promise.all([loadProfiles(), scan()])
})
onBeforeUnmount(() => {
  alive = false
  window.removeEventListener('pointerdown', handlePagePointerDown)
  window.removeEventListener('keydown', handlePageKeydown)
  window.removeEventListener('clash-open-subscribe', onDeepLinkSubscribe)
  jobControllers.forEach(controller => controller.abort())
  jobControllers.clear()
})
// 页面刷新入口：供 App 的 refreshActivePage() 调用，避免通过 refreshKey 重建组件
// 导致打开的导入对话框与已选文件状态被重置（Android 回到前台时 onWindowFocusChanged 会触发刷新）。
defineExpose({ refreshPage: async () => { await Promise.all([loadProfiles(), scan()]) } })
</script>

<template>
  <div class="card section"><div class="actions"><button class="small" @click="openRemote()">{{ t("添加订阅") }}</button><button class="ghost small" @click="modal = 'file'">{{ t("从当前电脑导入 YAML") }}</button><button class="ghost small" @click="openRuleImport()">{{ t('导入规则集') }}</button></div><p class="profile-source-note">{{ t("订阅可包含节点、代理组和分流规则。软件默认不会额外添加代理组或分流规则；你设置的订阅增强和全局增强也会参与生成最终配置。") }}</p></div>
  <div class="card section">
    <div class="section-head"><div><h2>{{ t("配置列表") }}</h2></div></div>
    <AsyncState :loading="loading" :error="t(error)">
      <div v-if="items.length" class="profile-list">
        <div v-for="item in orderedItems" :key="item.id" class="profile" :class="{ current: item.current, disabled: item.enabled === false }">
          <div>
            <div class="profile-title-line">
              <span v-if="item.default || item.managed" class="profile-default-badge">{{ t("默认") }}</span><div class="profile-name">{{ item.name }}</div><span v-if="item.current" class="profile-current-badge">{{ t("当前使用") }}</span><span v-if="item.enabled === false" class="profile-disabled-badge">{{ t("已停用") }}</span>
            </div>
            <div class="profile-meta">{{ t(item.type === 'remote' ? '远程订阅' : '本地配置') }} {{ t("· 更新：") }}{{ t(formatTime(item.updatedAt)) }}</div>
            <a v-if="safeWebsiteUrl(item)" class="profile-website-link" :href="safeWebsiteUrl(item)" target="_blank" rel="noopener noreferrer" :title="t('订阅充值官网')" @click.prevent="openExternalUrl(safeWebsiteUrl(item))">{{ t("订阅充值官网") }}<span aria-hidden="true">↗</span></a>
            <div v-if="downloadText(item)" class="download-info" :class="item.lastDownload?.method === 'failed' ? 'bad' : 'good'">{{ downloadText(item) }}</div>
          </div>
          <div class="profile-details">
            <template v-if="item.type === 'remote'">
              <template v-for="q in [quota(item)]" :key="item.id">
                <div v-if="q" class="subscription-info">
                  <template v-if="q.total">
                    <div class="quota-line"><span>{{ t("已用") }} {{ t(formatBytes(q.used)) }}</span><span>{{ t("剩余") }} <strong>{{ t(formatBytes(q.remain)) }}</strong> / {{ t(formatBytes(q.total)) }}</span></div>
                    <div class="quota-track"><span :style="{ width: `${q.percent}%` }" /></div>
                  </template>
                  <div class="quota-expire" :class="q.className">{{ t(q.expire) }}</div>
                </div>
              </template>
            </template>
            <div v-else class="profile-url" :title="item.sourcePath || ''">{{ item.sourcePath || t('本地导入') }}</div>
          </div>
          <div class="actions">
            <button v-if="item.type === 'remote'" class="ghost small" :disabled="Boolean(busyId) || item.enabled === false" @click="update(item)">{{ t(busyId === `update-${item.id}` ? '处理中…' : '更新') }}</button>
            <button class="success small" :disabled="Boolean(busyId) || item.enabled === false" @click="activate(item)">{{ t(busyId === `activate-${item.id}` ? '应用中…' : item.current ? '重新应用' : '应用') }}</button>
            <div class="profile-edit-menu">
              <button type="button" class="ghost small profile-edit-trigger" :aria-label="t('更多操作 · {arg0}', { arg0: item.name })" aria-haspopup="menu" :aria-expanded="openEditMenuId === item.id" @click="toggleEditMenu(item)">
                <span>{{ t("更多") }}</span><svg viewBox="0 0 16 16" aria-hidden="true"><path d="m5 6 3 3 3-3" /></svg>
              </button>
              <div v-if="openEditMenuId === item.id" class="profile-edit-popover" role="menu">
                <button type="button" role="menuitem" @click="openExtension(item, 'rules')">{{ t("编辑规则") }}</button>
                <button type="button" role="menuitem" @click="openRuleImport(item)">{{ t('导入规则集') }}</button>
                <button type="button" role="menuitem" @click="openExtension(item, 'proxies')">{{ t("编辑节点") }}</button>
                <button type="button" role="menuitem" @click="openExtension(item, 'groups')">{{ t("编辑代理组") }}</button>
                <button type="button" role="menuitem" @click="openExtension(item, 'override')">{{ t("扩展覆写配置") }}</button>
                <button type="button" role="menuitem" @click="openExtension(item, 'script')">{{ t("扩展脚本") }}</button>
                <button v-if="item.type === 'remote'" type="button" role="menuitem" @click="closeEditMenu(); openRemote(item)">{{ t("订阅信息") }}</button>
                <hr class="profile-menu-divider">
                <button v-if="item.default || item.managed" type="button" role="menuitem" class="profile-menu-toggle" :disabled="Boolean(busyId) || defaultBusy" @click="closeEditMenu(); toggleDefaultSubscription(item)">{{ t(item.enabled === false ? '启用' : '停用') }}</button>
                <button v-else type="button" role="menuitem" class="profile-menu-delete" :disabled="Boolean(busyId)" @click="closeEditMenu(); remove(item)">{{ t("删除") }}</button>
              </div>
            </div>
          </div>
          <ConfigErrorNotice v-if="item.lastError" class="profile-operation-row error-text" :message="item.lastError" />
          <template v-for="job in [profileJobs[item.id]]" :key="job?.jobId || item.id">
            <div v-if="job" class="profile-operation-status profile-operation-row" :class="job.state" role="status" aria-live="polite">
              <span v-if="job.state === 'running'" class="profile-operation-spinner" />
              <ConfigErrorNotice v-if="job.state === 'failed' && !item.lastError" :message="job.error || job.message" />
              <span v-else>{{ t(job.state === 'failed' && describeConfigError(job.error) ? '配置校验失败' : job.message) }}</span>
            </div>
          </template>
        </div>
      </div>
      <div v-else class="empty">{{ t("还没有配置") }}</div>
    </AsyncState>
    <details class="profile-advanced"><summary>{{ t("高级选项") }}<span>{{ t("全局规则、覆写与脚本") }}</span></summary><div class="global-extension-grid">
      <div class="global-extension-card">
        <span class="global-extension-icon" aria-hidden="true">R</span>
        <span class="global-extension-copy"><strong>{{ t("全局规则") }}</strong><small>{{ t("所有订阅共用，支持前置、后置与排除") }}</small></span>
        <span class="global-extension-actions"><button type="button" class="ghost small global-extension-edit" :aria-label="t('编辑全局规则')" @click="openGlobalExtension('rules')">{{ t("编辑") }}</button></span>
      </div>
      <div class="global-extension-card">
        <span class="global-extension-icon" aria-hidden="true">M</span>
        <span class="global-extension-copy"><strong>{{ t("全局扩展覆写配置") }}</strong><small>{{ t("应用到所有配置，先递归合并") }}</small></span>
        <span class="global-extension-actions"><span class="tag">Merge</span><button type="button" class="ghost small global-extension-edit" :aria-label="t('编辑全局扩展覆写配置')" @click="openGlobalExtension('override')">{{ t("编辑") }}</button></span>
      </div>
      <div class="global-extension-card">
        <span class="global-extension-icon script" aria-hidden="true">JS</span>
        <span class="global-extension-copy"><strong>{{ t("全局扩展脚本") }}</strong><small>{{ t("全局覆写后、单配置增强前执行") }}</small></span>
        <span class="global-extension-actions"><span class="tag">Script</span><button type="button" class="ghost small global-extension-edit" :aria-label="t('编辑全局扩展脚本')" @click="openGlobalExtension('script')">{{ t("编辑") }}</button></span>
      </div>
    </div></details>
  </div>
  <div class="card section local-discovery-card"><div class="section-head"><div><h2>{{ t("本机 Mihomo 配置") }}</h2><p>{{ t(localDiscoveryHint) }}</p></div><button class="ghost small" @click="scan">{{ t("重新扫描") }}</button></div><AsyncState :loading="localLoading" :error="t(localError)"><div v-if="discovery.error" class="local-warning">{{ t("扫描失败：") }}{{ t(discovery.error) }}</div><div class="local-access-summary" :class="discovery.authorizedPaths?.length ? 'active' : 'warn'"><strong>{{ t(discovery.authorizedPaths?.length ? `已授权 ${discovery.authorizedPaths.length} 个文件夹` : '尚未授权用户文件夹') }}</strong><span v-if="discovery.authorizedPaths?.length"><span v-for="path in discovery.authorizedPaths" :key="path" class="mono">{{ path }}</span></span><span v-else>{{ t(localImportHint) }}</span></div><div class="local-processes"><div v-if="discovery.runtime" class="local-process" :class="{ managed: discovery.runtime.mode === 'managed' && discovery.runtime.running, none: !discovery.runtime.running }"><div class="local-process-dot" :class="{ off: !discovery.runtime.running }" /><div class="local-process-main"><strong>{{ t(runtimeTitle(discovery.runtime)) }}</strong><div class="mono muted local-process-args" :title="runtimeDetail(discovery.runtime)">{{ runtimeDetail(discovery.runtime) }}</div></div><span class="tag">{{ t(runtimeTag(discovery.runtime)) }}</span></div><template v-else><div v-for="process in discovery.processes || []" :key="process.pid" class="local-process"><div class="local-process-dot" /><div class="local-process-main"><strong>PID {{ t(process.pid) }} · {{ process.exe || 'mihomo' }}</strong><div class="mono muted local-process-args">{{ (process.args || []).join(' ') }}</div></div><span class="tag">{{ t(process.containerized ? '容器进程' : '主机进程') }}</span></div><div v-if="!discovery.processes?.length" class="local-process none"><div class="local-process-dot off" /><div><strong>{{ t("未获取到 Mihomo 运行状态") }}</strong><div class="muted">{{ t("仍会继续检查常见 config.yaml 路径") }}</div></div></div></template></div><div v-if="discovery.candidates?.length" class="local-config-list"><div v-for="candidate in discovery.candidates" :key="candidate.path" class="local-config-row"><div class="local-config-icon">Y</div><div class="local-config-main"><div class="local-config-path mono" :title="candidate.path">{{ candidate.path }}</div><div class="local-config-meta"><span>{{ t(candidate.source || '检测') }}</span><span v-if="candidate.namespace === 'process-root'">{{ t("进程根目录") }}</span><span v-if="candidate.size">{{ t(formatBytes(candidate.size)) }}</span><span v-if="candidate.mtime">{{ t(formatTime(candidate.mtime)) }}</span></div></div><div class="local-config-state" :class="candidate.readable ? 'good' : candidate.exists ? 'bad' : 'muted'"><span v-if="importedPaths.has(candidate.path)" class="local-imported">{{ t("已导入") }}</span> {{ t(candidateState(candidate)) }}</div><div class="actions local-config-actions"><template v-if="candidate.readable && candidate.token"><button class="ghost small" :disabled="Boolean(busyId)" @click="importNas(candidate, false)">{{ t("导入") }}</button><button class="success small" :disabled="Boolean(busyId)" @click="importNas(candidate, true)">{{ t("导入并应用") }}</button></template><button v-else class="ghost small" disabled>{{ t(candidateState(candidate)) }}</button></div></div></div></AsyncState></div>
  <BaseModal :open="modal === 'remote'" card-class="remote-profile-modal" :title="t(editing ? '编辑订阅' : '添加远程订阅')" @close="modal = null">
    <div class="remote-fields">
      <label for="profile-remote-name">{{ t("名称") }}</label>
      <input id="profile-remote-name" v-model="form.name" :placeholder="t('例如：机场订阅')">
      <label for="profile-remote-interval">{{ t("更新间隔（分钟）") }}</label>
      <input id="profile-remote-interval" v-model.number="form.intervalMinutes" type="number" min="5">
      <label for="profile-remote-url">{{ t("订阅 URL") }}</label>
      <input id="profile-remote-url" v-model="form.url" class="remote-wide" placeholder="https://...">
      <label for="profile-remote-website">{{ t("订阅官网") }}</label>
      <div class="remote-wide remote-website-field">
        <input id="profile-remote-website" :value="form.website" :placeholder="t('可选，例如：https://example.com')" inputmode="url" spellcheck="false" autocapitalize="none" @input="form.website = ($event.target as HTMLInputElement).value; onWebsiteInput()">
        <p v-if="websiteAuto" class="profile-website-hint" role="status"><span aria-hidden="true">!</span>{{ t("已根据订阅地址自动识别，请确认官网地址") }}</p>
        <p v-else class="remote-field-help">{{ t("填写后会在配置列表显示“订阅充值官网”入口；可留空或随时修改。") }}</p>
      </div>
      <label for="profile-remote-ua-choice">User-Agent</label>
      <div class="remote-wide remote-ua-controls">
        <AppSelect id="profile-remote-ua-choice" v-model="uaSelection" label="User-Agent" single-line :options="userAgentOptions" />
        <template v-if="uaSelection === 'custom'">
          <label for="profile-remote-ua">{{ t("自定义值") }}</label>
          <input id="profile-remote-ua" v-model="form.userAgent" :placeholder="t('留空使用默认值')" spellcheck="false" autocapitalize="none">
        </template>
      </div>
    </div>
    <div class="remote-options">
      <div class="remote-check">
        <input id="profile-auto-update" v-model="form.autoUpdate" type="checkbox">
        <label for="profile-auto-update">{{ t("自动更新") }}</label>
      </div>
      <div class="remote-check">
        <input id="profile-auto-apply" v-model="form.autoApply" type="checkbox">
        <label for="profile-auto-apply">{{ t("当前配置更新后自动应用") }}</label>
      </div>
    </div>
    <div class="actions remote-actions">
      <button class="ghost small" @click="modal = null">{{ t("取消") }}</button>
      <button class="small" :disabled="busyId === 'remote'" @click="saveRemote">{{ t(busyId === 'remote' ? '处理中…' : editing ? '保存修改' : '添加订阅') }}</button>
    </div>
  </BaseModal>
  <BaseModal :open="modal === 'file'" :title="t(runtime.platform === 'android' ? '从 Android 设备导入 YAML' : '从当前电脑导入 YAML')" @close="modal = null"><div class="hint" style="margin-bottom:12px">{{ t(runtime.platform === 'android' ? '从 Android 文件选择器选择配置文件；文件内容仅用于导入到当前 Clash 配置列表。' : '这里选择的是当前浏览器所在电脑上的文件；服务端本机配置请使用页面底部的自动扫描。') }}</div><div class="field"><label for="profile-file-name">{{ t("名称") }}</label><input id="profile-file-name" v-model="fileName"></div><div class="field" style="margin-top:10px"><label for="profile-file-input">{{ t("选择文件") }}</label><div v-if="runtime.platform === 'android'" class="actions"><button type="button" class="ghost" :disabled="busyId === 'file'" @click="chooseAndroidConfigFile">{{ t(selectedFile ? selectedFile.name : '浏览 Android 文件') }}</button><span v-if="selectedFile" class="muted">{{ t(formatBytes(selectedFile.size)) }}</span></div><input v-else id="profile-file-input" type="file" accept=".yaml,.yml,.txt" @change="selectedFile = ($event.target as HTMLInputElement).files?.[0] || null"></div><div class="actions" style="margin-top:16px"><button :disabled="busyId === 'file' || !selectedFile" @click="importFile">{{ t(busyId === 'file' ? '处理中…' : '导入') }}</button><button class="ghost" @click="modal = null">{{ t("取消") }}</button></div></BaseModal>
  <ProfileExtensionEditor :open="Boolean(extensionKind && (extensionGlobal || extensionProfile))" :profile="extensionProfile" :kind="extensionKind" :global="extensionGlobal" @saved="extensionSaved" @close="closeExtension" />
  <RuleImportModal :open="ruleImportOpen" :profile="ruleImportProfile" @close="ruleImportOpen = false" @saved="loadProfiles" />
  <BaseModal :open="Boolean(deleteTarget)" :title="t('确认删除')" card-class="confirm-action-modal" @close="deleteTarget = null">
    <p class="hint">{{ t('确定删除这个配置吗？') }}<template v-if="deleteTarget"> · {{ deleteTarget.name }}</template></p>
    <div class="actions confirm-action-buttons">
      <button class="ghost" @click="deleteTarget = null">{{ t('取消') }}</button>
      <button class="danger" @click="confirmRemove">{{ t('删除') }}</button>
    </div>
  </BaseModal>
</template>

<style scoped>
:global(.modal-card.remote-profile-modal) { padding-top: 18px; }
:global(.remote-profile-modal > h3) { margin: 0 0 14px; }
.remote-fields {
  display: grid;
  grid-template-columns: fit-content(8rem) minmax(0, 1fr) auto minmax(70px, .45fr);
  align-items: center;
  gap: 12px 8px;
}
.remote-fields > label, .remote-ua-controls > label {
  text-align: end;
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
}
.remote-fields label[for="profile-remote-interval"] { margin-inline-start: 28px; }
.remote-fields input { min-width: 0; }
.remote-wide { grid-column: 2 / -1; }
.remote-ua-controls { display: flex; align-items: center; gap: 8px; }
.remote-ua-controls > .app-select { width: 148px; max-width: 100%; flex: none; }
.remote-ua-controls > .app-select:only-child { width: auto; min-width: 175px; }
.remote-ua-controls > label { flex: none; margin-inline-start: 28px; }
.remote-ua-controls > input { flex: 1; }
.remote-options {
  display: flex;
  flex-wrap: wrap;
  gap: 12px 28px;
  margin-top: 16px;
  padding-top: 14px;
  border-top: 1px solid var(--line);
}
.remote-check { display: flex; align-items: center; gap: 8px; font-size: 13px; }
.remote-check label, .remote-check input { cursor: pointer; }
.remote-check input[type="checkbox"] {
  width: 16px;
  height: 16px;
  min-height: 0;
  margin: 0;
  padding: 0;
  box-shadow: none;
  accent-color: var(--accent);
}
.remote-check input:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.remote-actions { justify-content: flex-end; margin-top: 18px; }
@media (max-width: 700px) {
  .remote-fields { grid-template-columns: fit-content(7rem) minmax(0, 1fr); }
  .remote-ua-controls { display: contents; }
  .remote-ua-controls > .app-select, .remote-ua-controls > .app-select:only-child { width: 100%; min-width: 0; }
  .remote-fields label[for="profile-remote-interval"], .remote-ua-controls > label { margin-inline-start: 0; }
}
</style>
