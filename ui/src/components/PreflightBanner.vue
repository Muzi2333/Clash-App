<script setup lang="ts">
import { t } from '@/services/i18n'

import { computed, onMounted, ref, watch } from 'vue'
import { errorMessage } from '@/services/api'
import { applyPreflightStrategy, fetchPreflight, type PreflightListener, type PreflightReport } from '@/services/preflight'
import { notify } from '@/services/toast'

const props = defineProps<{ refreshToken?: number }>()
const emit = defineEmits<{ updated: [] }>()
const report = ref<PreflightReport | null>(null)
const busy = ref('')

const isExternal = computed(() => report.value?.effectiveMode === 'external')
const show = computed(() => Boolean(report.value) && (isExternal.value || (report.value?.conflicts.length ?? 0) > 0))
// replace / wait-release 是第二阶段能力；attach-external 在独立部署（Windows 桌面 /
// Linux / Docker）会被后端以 409 拒绝，这里与后端保持一致，不渲染必然失败的按钮。
const options = computed(() => report.value?.options.filter(option => option !== 'replace' && option !== 'wait-release' && option !== 'attach-external') ?? [])

const hint = computed(() => isExternal.value
  ? '订阅编辑、配置切换与 TUN 以本应用托管内核为准；请退出旧版客户端，或只读查看当前节点。'
  : '以下监听端口被其他程序占用，可在退出占用程序后重试，或自动更换端口。')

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

async function apply(strategy: string) {
  if (busy.value) return
  busy.value = strategy
  try {
    await applyPreflightStrategy(strategy)
    notify(strategy === 'reassign' ? '已更换冲突端口并启动托管内核' : '已应用启动策略')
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
      <button class="ghost small" type="button" :disabled="Boolean(busy)" @click="load">{{ t('重新检测') }}</button>
    </div>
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
</style>
