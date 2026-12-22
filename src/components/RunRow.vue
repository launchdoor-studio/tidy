<script setup lang="ts">
import { computed, onUnmounted, ref } from 'vue'
import { at, clock, dayName } from '../lib/state'
import type { Run, Status } from '../lib/types'
import { seconds } from '../lib/words'
import Glyph from './Glyph.vue'
import type { Item } from '../lib/types'

const p = defineProps<{ run: Run; titled?: boolean; on?: boolean }>()
defineEmits<{ pick: [] }>()
const map: Record<Run['status'], Status> = { running: 'running', success: 'succeeded', failed: 'failed', timeout: 'failed', interrupted: 'interrupted', stopped: 'interrupted', missed: 'missed' }
const names: Record<Run['status'], string> = { running: 'Running', success: 'Finished', failed: 'Failed', timeout: 'Timed out', interrupted: 'Interrupted', stopped: 'Stopped', missed: 'Missed' }
const item = computed(() => ({ kind: 'job', status: map[p.run.status] }) as Item)
const now = ref(Date.now())
const timer = setInterval(() => { if (p.run.status === 'running') now.value = Date.now() }, 1000)
onUnmounted(() => clearInterval(timer))
const took = computed(() => {
  if (p.run.status === 'missed') return ''
  const ms = (p.run.finished_at ? Date.parse(p.run.finished_at) : now.value) - Date.parse(p.run.started_at)
  return ms < 950 ? '<1s' : seconds(Math.max(1, Math.round(ms / 1000)))
})
const d = computed(() => at(p.run.started_at))
</script>

<template>
  <button class="rrow" :class="[item.status, { on }]" :aria-pressed="on" @click="$emit('pick')">
    <Glyph :item="item" still :style="{ '--c': 'var(--mint-ink)' }" />
    <span v-if="titled" class="grow cut title">{{ run.title }}</span>
    <span class="soft num" :class="{ grow: !titled }">{{ dayName(d) }}, {{ clock(d) }}</span>
    <span v-if="run.attempt > 1" class="soft">Try {{ run.attempt }}</span>
    <span class="status">{{ names[run.status] }}</span>
    <span class="soft num took">{{ took }}</span>
  </button>
</template>

<style scoped>
.rrow { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 32px; padding: 0 9px; border-radius: 8px; transition: background 0.12s; }
.rrow:hover { background: var(--hover); }
.rrow.on { background: color-mix(in srgb, var(--mint) 22%, transparent); }
.title { font-weight: 550; }
.status { width: 74px; }
.took { width: 52px; text-align: right; }
.failed .status, .interrupted .status { color: var(--coral); }
.missed .status { color: var(--brass); }
</style>
