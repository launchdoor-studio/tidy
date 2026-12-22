<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { calm } from '../lib/drag'

const p = defineProps<{ label: string; width?: number; top?: boolean }>()
const emit = defineEmits<{ close: [] }>()
const el = ref<HTMLDialogElement>()
let closing = false

async function close() {
  if (closing || !el.value) return
  closing = true
  if (!calm()) await el.value.animate([{}, { opacity: 0, transform: 'scale(0.975)' }], { duration: 110, easing: 'ease-in', fill: 'forwards' }).finished.catch(() => {})
  el.value?.close()
  emit('close')
}
let downOutside = false as boolean
const outside = (e: MouseEvent) => {
  if (e.target !== el.value) return false
  const b = el.value!.getBoundingClientRect()
  return e.clientX < b.left || e.clientX > b.right || e.clientY < b.top || e.clientY > b.bottom
}
const clicked = (e: MouseEvent) => { if (downOutside && outside(e)) void close() }
onMounted(() => el.value!.showModal())
defineExpose({ close })
</script>

<template>
  <dialog ref="el" :aria-label="label" :class="{ top: p.top }" :style="{ width: `${width ?? 460}px` }" @cancel.prevent="close" @pointerdown="downOutside = outside($event)" @click="clicked">
    <slot :close="close" />
  </dialog>
</template>

<style scoped>
dialog { border: 0; padding: 0; margin: auto; max-width: calc(100vw - 32px); max-height: calc(100vh - 48px); border-radius: 16px; background: var(--sheet); color: var(--ink); box-shadow: var(--shadow), 0 0 0 1px var(--line); overflow: hidden; }
dialog[open] { display: flex; flex-direction: column; animation: pop 0.38s var(--spring); }
dialog.top { margin-top: 13vh; }
dialog::backdrop { background: #0b173647; animation: dim 0.18s; }
@keyframes pop { from { opacity: 0; transform: scale(0.95) translateY(10px); } }
@keyframes dim { from { opacity: 0; } }
</style>
