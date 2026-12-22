<script setup lang="ts">
import { nextTick, onUnmounted, ref, watch } from 'vue'
import { api } from '../lib/api'
import type { Run } from '../lib/types'

const p = defineProps<{ run: string }>()
const text = ref('')
const cut = ref(false)
const run = ref<Run>()
const box = ref<HTMLElement>()
const problem = ref('')
let timer = 0
let next = 0
let current = 0

async function poll(token: number) {
  try {
    const r = await api<{ run: Run; text: string; next: number; cut: boolean }>('log', { run: p.run, from: next })
    if (token !== current) return
    const el = box.value
    const stick = !el || el.scrollHeight - el.scrollTop - el.clientHeight < 30
    next = r.next
    cut.value ||= r.cut
    run.value = r.run
    // Colour codes from terminal programs would show as noise.
    // eslint-disable-next-line no-control-regex
    if (r.text) text.value = (text.value + r.text.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '')).slice(-400_000)
    if (stick && r.text) void nextTick(() => { if (box.value) box.value.scrollTop = box.value.scrollHeight })
    if (r.run.status === 'running') timer = window.setTimeout(() => poll(token), 300)
  } catch (e) { if (token === current) problem.value = (e as Error).message }
}
watch(() => p.run, () => { clearTimeout(timer); next = 0; text.value = ''; cut.value = false; problem.value = ''; void poll(++current) }, { immediate: true })
onUnmounted(() => { current++; clearTimeout(timer) })
</script>

<template>
  <pre ref="box" class="log mono text" tabindex="0" aria-label="Output"><span v-if="cut" class="soft">Showing the end of a long log.
</span>{{ text }}<span v-if="problem" class="err">{{ problem }}</span><span v-else-if="!text && run" class="soft">{{ run.status === 'running' ? 'Waiting for output.' : 'No output.' }}</span></pre>
</template>

<style scoped>
.log { margin: 0; padding: 12px 14px; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.55; background: var(--navy); color: #dfe6f7; border-radius: 10px; }
.log .soft { color: #8e9abd; }
.err { color: #ff9080; }
</style>
