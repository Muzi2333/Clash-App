<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from 'vue'

const props = withDefaults(defineProps<{ open: boolean; title: string; closable?: boolean; cardClass?: string; showHeader?: boolean; inert?: boolean }>(), { closable: true, cardClass: '', showHeader: true, inert: false })
const emit = defineEmits<{ close: [] }>()

const card = ref<HTMLElement | null>(null)
const keyboardInset = ref(0)
let restoreFocus: HTMLElement | null = null
let viewportResizeHandler: (() => void) | undefined
function syncKeyboardInset() {
  const viewport = window.visualViewport
  if (!viewport || window.innerWidth > 768) { keyboardInset.value = 0; return }
  keyboardInset.value = Math.max(0, Math.round(window.innerHeight - viewport.height - viewport.offsetTop))
}
function onVisualViewportResize() { syncKeyboardInset() }

// The app shell is deliberately not made inert: toasts live inside it and must
// stay operable. aria-modal already hides the background from assistive tech.
function focusable(): HTMLElement[] {
  const selector = 'a[href],button:not(:disabled),input:not(:disabled),select:not(:disabled),textarea:not(:disabled),summary,[tabindex]:not([tabindex="-1"])'
  return Array.from(card.value?.querySelectorAll<HTMLElement>(selector) || [])
    .filter(element => element.tabIndex >= 0 && element.getClientRects().length > 0)
}

function onFocusIn(event: FocusEvent) {
  const target = event.target
  if (!(target instanceof HTMLElement) || !target.matches('input:not([type="hidden"]),textarea,select,[contenteditable="true"]')) return
  window.setTimeout(() => {
    if (!props.open || !card.value?.contains(target)) return
    const viewport = window.visualViewport
    const visibleBottom = viewport ? viewport.offsetTop + viewport.height : window.innerHeight
    const rect = target.getBoundingClientRect()
    if (visibleBottom - rect.bottom >= 16) return
    let scroller = target.parentElement
    while (scroller && scroller !== card.value && scroller.scrollHeight <= scroller.clientHeight + 1) scroller = scroller.parentElement
    if (scroller && scroller !== card.value) scroller.scrollBy({ top: rect.bottom - visibleBottom + 28, behavior: 'smooth' })
    else target.scrollIntoView({ block: 'center', behavior: 'smooth' })
  }, 220)
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    if (!props.closable) return
    event.preventDefault()
    event.stopPropagation()
    emit('close')
    return
  }
  if (event.key !== 'Tab') return
  const items = focusable()
  if (!items.length) {
    event.preventDefault()
    card.value?.focus()
    return
  }
  const first = items[0]!
  const last = items[items.length - 1]!
  const active = document.activeElement
  if (event.shiftKey && (active === first || active === card.value)) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && (active === last || active === card.value)) {
    event.preventDefault()
    first.focus()
  }
}

watch(() => props.open, async (open, wasOpen) => {
  if (open) {
    if (!wasOpen) restoreFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null
    await nextTick()
    const preferred = card.value?.querySelector<HTMLElement>('[autofocus]')
    ;(preferred || focusable()[0] || card.value)?.focus()
    if (!viewportResizeHandler) {
      viewportResizeHandler = onVisualViewportResize
      window.visualViewport?.addEventListener('resize', viewportResizeHandler)
      window.visualViewport?.addEventListener('scroll', viewportResizeHandler)
    }
    syncKeyboardInset()
    return
  }
  keyboardInset.value = 0
  if (viewportResizeHandler) {
    window.visualViewport?.removeEventListener('resize', viewportResizeHandler)
    window.visualViewport?.removeEventListener('scroll', viewportResizeHandler)
    viewportResizeHandler = undefined
  }
  if (wasOpen) {
    restoreFocus?.focus?.()
    restoreFocus = null
  }
})

onBeforeUnmount(() => {
  if (viewportResizeHandler) {
    window.visualViewport?.removeEventListener('resize', viewportResizeHandler)
    window.visualViewport?.removeEventListener('scroll', viewportResizeHandler)
    viewportResizeHandler = undefined
  }
  keyboardInset.value = 0
  restoreFocus?.focus?.()
  restoreFocus = null
})
</script>

<template>
  <Teleport to="body">
    <Transition name="modal-motion">
      <div v-if="open" class="modal" role="presentation" :style="{ '--modal-keyboard-inset': `${keyboardInset}px` }" @click.self="props.closable && emit('close')" @keydown="onKeydown" @focusin="onFocusIn">
        <section ref="card" class="modal-card" :class="props.cardClass" role="dialog" aria-modal="true" :aria-label="title" tabindex="-1" :inert="inert || undefined" :aria-hidden="inert || undefined">
          <template v-if="showHeader"><slot name="header"><h3>{{ title }}</h3></slot></template>
          <slot />
        </section>
      </div>
    </Transition>
  </Teleport>
</template>
