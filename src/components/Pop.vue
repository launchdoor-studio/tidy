<script setup lang="ts">
import { ref, useId } from 'vue'

const p = defineProps<{ label?: string; align?: 'start' | 'end'; width?: number }>()
const id = useId()
const box = ref<HTMLElement>()
const panel = ref<HTMLElement>()
const open = ref(false)

function place(e: Event) {
  open.value = (e as ToggleEvent).newState === 'open'
  if (!open.value) return
  const a = box.value!.getBoundingClientRect()
  const b = panel.value!.getBoundingClientRect()
  const x = p.align === 'end' ? a.right - panel.value!.offsetWidth : a.left
  const below = a.bottom + 6 + b.height < innerHeight - 8
  panel.value!.style.left = `${Math.max(8, Math.min(x, innerWidth - panel.value!.offsetWidth - 8))}px`
  panel.value!.style.top = `${below ? a.bottom + 6 : Math.max(8, a.top - 6 - panel.value!.offsetHeight)}px`
}
const close = () => panel.value?.hidePopover()
defineExpose({ close })
</script>

<template>
  <span ref="box" class="pop">
    <slot name="trigger" :attrs="{ popovertarget: id, 'aria-label': label, 'aria-expanded': open }" :open="open" />
    <div :id="id" ref="panel" popover="auto" :style="{ width: width ? `${width}px` : undefined }" @toggle="place"><slot v-if="open" :close="close" /></div>
  </span>
</template>

<style scoped>
.pop { display: inline-flex; min-width: 0; }
[popover] { position: fixed; inset: auto; margin: 0; padding: 6px; border: 0; border-radius: 12px; background: var(--raised); color: var(--ink); box-shadow: var(--shadow), 0 0 0 1px var(--line); max-height: 60vh; overflow: auto; }
[popover]:popover-open { animation: in 0.28s var(--spring); }
@keyframes in { from { opacity: 0; transform: translateY(-5px) scale(0.98); } }
[popover] :deep(.opt) { display: flex; align-items: center; gap: 9px; width: 100%; padding: 6px 9px; border-radius: 7px; min-height: 30px; }
[popover] :deep(.opt:hover), [popover] :deep(.opt:focus-visible) { background: var(--hover); }
[popover] :deep(.opt svg) { width: 16px; height: 16px; color: var(--soft); }
</style>
