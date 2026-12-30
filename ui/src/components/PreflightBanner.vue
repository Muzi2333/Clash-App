<script setup lang="ts">
import { t } from '@/services/i18n'

import { computed, onMounted, ref, watch } from 'vue'
import { errorMessage } from '@/services/api'
import BaseModal from '@/components/BaseModal.vue'
import { applyPreflightStrategy, fetchPreflight, savePreflightPreferences, type PreflightListener, type PreflightReport } from '@/services/preflight'
import { notify } from '@/services/toast'

const props = defineProps<{ refreshToken?: number }>()
const emit = defineEmits<{ updated: [] }>()
const report = ref<PreflightReport | null>(null)
const busy = ref('')

const isExternal = computed(() => report.value?.effectiveMode === 'external')
const show = computed(() => Boolean(report.value) && (isExternal.value || (report.value?.conflicts.length ?? 0) > 0))
// replace 需要二次确认，单独走确认弹窗；wait-release 属阶段三能力，后端会拒绝。
const options = computed(() => report.value?.options.filter(option => option !== 'replace' && option !== 'wait-release' && option !== 'reassign') ?? [])
const canReplace = computed(() => (report.value?.options ?? []).includes('replace'))
const replaceTargets = computed(() => {
  const out: Array<{ pid: number; name: string; exe?: string; kind: string; ports: number[] }> = []
  for (const conflict of report.value?.conflicts ?? []) {
    const occupant = conflict.occupant
    if (!occupant?.pid || !occupant.terminatable) continue
    if (occupant.kind !== 'previous-client' && occupant.kind !== 'third-party') continue
    let target = out.find(item => item.pid === occupant.pid)
    if (!target) {
      target = { pid: occupant.pid, name: occupant.name || String(occupant.pid), exe: occupant.exe, kind: occupant.kind, ports: [] }
      out.push(target)
    }
    if (!target.ports.includes(conflict.port)) target.ports.push(conflict.port)
  }
  return out
})
const replaceDialog = ref(false)
const replaceConfirmed = ref(false)
const rememberChoice = ref(false)

const hint = computed(() => isExternal.value
  ? '订阅编辑、配置切换与 TUN 以本应用托管内核为准；请退出旧版客户端，或只读查看当前节点。'
  : '以下监听端口被其他程序占用；请退出占用程序后重新检测。')

function optionLabel(option: string): string {
  switch (option) {
    case 'attach-external': return '连接现有内核（只读）'
    case 'exit-and-start': return '退出旧客户端后启用托管'
    case 'reassign': return '自动更换冲突端口'
    case 'managed': return '重新检测并启用托管'
    default: return option
  }
}

function occupantLabel(item: PreflightListener): string {
  switch (item.occupant?.kind) {
    case 'managed': return '本应用托管内核'
    case 'previous-client': return '旧版客户端'
    case 'third-party': return '第三方代理内核'
    case 'system-service': return '系统关键进程'
    case 'unrelated': return '非代理程序'
    default: return '未知占用进程'
  }
}

async function load() {
  try {
    report.value = await fetchPreflight()
  } catch {
    report.value = null
  }
}

async function apply(strategy: string, temporary = false) {
  if (busy.value) return
  busy.value = strategy
  try {
    const result = await applyPreflightStrategy(strategy, temporary)
    if (rememberChoice.value) {
      try { await savePreflightPreferences({ strategy, ports: result.portChanges as Record<string, number> | undefined }) } catch { /* 记忆失败不影响主流程 */ }
    }
    notify(strategy === 'reassign'
      ? (temporary ? '已临时更换冲突端口（重启后恢复原端口）并启动托管内核' : '已更换冲突端口并启动托管内核')
      : '已应用启动策略')
    emit('updated')
    await load()
  } catch (cause) {
    notify(errorMessage(cause), true)
  } finally {
    busy.value = ''
  }
}

async function confirmReplace() {
  if (!replaceConfirmed.value || busy.value) return
  busy.value = 'replace'
  try {
    await applyPreflightStrategy('replace', false, true)
    notify('已强制顶替占用进程并启动托管内核')
    replaceDialog.value = false
    replaceConfirmed.value = false
    emit('updated')
    await load()
  } catch (cause) {
    notify(errorMessage(cause), true)
  } finally {
    busy.value = ''
  }
}

onMounted(load)
watch(() => props.refreshToken, load)
</script>

<template>
  <section v-if="show && report" class="preflight-banner" role="status">
    <div class="preflight-head">
      <strong>{{ t(isExternal ? '当前连接外部内核（只读模式）' : '检测到端口冲突') }}</strong>
      <span class="hint">{{ t(hint) }}</span>
    </div>
    <ul v-if="report.conflicts.length" class="preflight-list">
      <li v-for="item in report.conflicts" :key="`${item.key}-${item.network}`">
        <span class="preflight-port">{{ t(item.label) }} <code>{{ item.network.toUpperCase() }} {{ item.address }}</code></span>
        <span class="preflight-owner">{{ t(occupantLabel(item)) }}<template v-if="item.occupant?.pid"> · PID {{ item.occupant.pid }}</template><template v-if="item.occupant?.name"> · {{ item.occupant.name }}</template></span>
      </li>
    </ul>
    <div class="preflight-actions">
      <button v-for="option in options" :key="option" type="button" :disabled="Boolean(busy)" @click="apply(option)">{{ t(busy === option ? '处理中…' : optionLabel(option)) }}</button>
      <button v-if="options.includes('reassign')" type="button" class="ghost" :disabled="Boolean(busy)" @click="apply('reassign', true)">{{ t('仅本次临时更换端口') }}</button>
      <button v-if="canReplace && replaceTargets.length" type="button" class="danger" :disabled="Boolean(busy)" @click="replaceDialog = true; replaceConfirmed = false">{{ t('强制顶替占用内核') }}</button>
      <button class="ghost small" type="button" :disabled="Boolean(busy)" @click="load">{{ t('重新检测') }}</button>
      <label class="replace-confirm"><input v-model="rememberChoice" type="checkbox" :disabled="Boolean(busy)"> {{ t('记住我的选择') }}</label>
    </div>
    <BaseModal :open="replaceDialog" :title="t('强制顶替占用内核')" :closable="!busy" @close="replaceDialog = false">
      <p class="hint">{{ t('将先尝试优雅退出，等待端口释放；仍占用时再强制终止。该操作只针对代理内核进程，系统服务或其他程序一律拒绝。') }}</p>
      <ul class="preflight-list">
        <li v-for="item in replaceTargets" :key="item.pid">
          <span class="preflight-port">{{ item.name }} <code>PID {{ item.pid }}</code></span>
          <span class="preflight-owner">{{ item.kind === 'previous-client' ? t('旧版客户端') : t('第三方代理内核') }} · {{ item.ports.map(port => `${port}`).join(' / ') }}</span>
        </li>
      </ul>
      <label class="replace-confirm"><input v-model="replaceConfirmed" type="checkbox" :disabled="Boolean(busy)"> {{ t('我确认强制终止以上进程（可能导致对方客户端断网或丢失未保存设置）') }}</label>
      <div class="preflight-actions">
        <button class="ghost" :disabled="Boolean(busy)" @click="replaceDialog = false">{{ t('取消') }}</button>
        <button class="danger" :disabled="Boolean(busy) || !replaceConfirmed" @click="confirmReplace">{{ t(busy === 'replace' ? '处理中…' : '确认顶替') }}</button>
      </div>
    </BaseModal>
  </section>
</template>

<style scoped>
.preflight-banner{margin:0 18px 12px;padding:12px 14px;border:1px solid var(--line);border-radius:10px;background:var(--panel2)}
.preflight-head{display:flex;flex-wrap:wrap;align-items:baseline;gap:8px}
.preflight-head strong{font-size:13px}
.preflight-head .hint{margin:0;flex:1;min-width:220px}
.preflight-list{list-style:none;margin:10px 0 0;padding:0;display:grid;gap:6px}
.preflight-list li{display:flex;flex-wrap:wrap;justify-content:space-between;gap:8px;font-size:12px;line-height:1.5}
.preflight-port{display:flex;flex-wrap:wrap;gap:6px;align-items:center}
.preflight-owner{color:var(--muted)}
.preflight-actions{display:flex;flex-wrap:wrap;gap:8px;margin-top:12px}
.replace-confirm{display:flex;align-items:flex-start;gap:6px;font-size:12px;line-height:1.5;margin-top:10px}
</style>
