<script setup lang="ts">
import { computed, ref } from 'vue'
import { t } from '@/services/i18n'
import { parseKeywords } from '@/services/profile-sequences'

const props = withDefaults(defineProps<{ modelValue: string[]; label: string; disabled?: boolean }>(), { disabled: false })
const emit = defineEmits<{ 'update:modelValue': [value: string[]] }>()
const draft = ref('')
const input = ref<HTMLInputElement | null>(null)
const values = computed(() => props.modelValue || [])
function commit(raw: string) {
  const additions = parseKeywords(raw.replace(/,/g, '\n'))
  const next = [...values.value, ...additions.filter(item => !values.value.includes(item))]
  draft.value = ''
  if (next.length !== values.value.length) emit('update:modelValue', next)
}
function remove(item: string) { emit('update:modelValue', values.value.filter(value => value !== item)) }
function keydown(event: KeyboardEvent) {
  if (event.key === 'Enter' || event.key === ',') { event.preventDefault(); commit(draft.value) }
  else if (event.key === 'Backspace' && !draft.value && values.value.length) { event.preventDefault(); remove(values.value[values.value.length - 1]!) }
}
function paste(event: ClipboardEvent) {
  const text = event.clipboardData?.getData('text') || ''
  if (!/[\r\n,]/.test(text)) return
  event.preventDefault()
  commit([draft.value, text].filter(Boolean).join('\n'))
}
</script>

<template>
  <label class="proxy-keyword-label">{{ t(label) }}
    <div class="proxy-keyword-input" @click="input?.focus()">
      <button v-for="item in values" :key="item" type="button" class="proxy-keyword-chip" :disabled="disabled" :aria-label="t('移除关键词 {arg0}', { arg0: item })" @click.stop="remove(item)">{{ item }}<span aria-hidden="true">×</span></button>
      <input ref="input" v-model="draft" :disabled="disabled" :aria-label="t('添加{arg0}', { arg0: t(label) })" :placeholder="values.length ? t('输入关键词后按回车') : t('输入关键词后按回车添加')" @keydown="keydown" @paste="paste" @blur="commit(draft)" />
    </div>
  </label>
</template>
