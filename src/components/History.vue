<script setup lang="ts">
import { Play, Square, X } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { api } from '../lib/api'
import { attempt, revision, state } from '../lib/state'
import type { Run } from '../lib/types'
import LogView from './LogView.vue'
import Mascot from './Mascot.vue'
import RunRow from './RunRow.vue'
import Segments from './Segments.vue'

const runs = ref<Run[]>([])
const loaded = ref(false)
const picked = ref<string | null>(null)
const show = ref<'all' | 'bad'>('all')
const list = computed(() => runs.value.filter((r) => show.value === 'all' || !['success', 'running'].includes(r.status)))
const run = computed(() => list.value.find((r) => r.id === picked.value) ?? list.value[0])

watch([revision, () => state.historyEvent], async () => {
  const r = await attempt(() => api<Run[]>('runs', { event: state.historyEvent?.id ?? null, limit: 300 }))
  if (r) { runs.value = r; loaded.value = true }
}, { immediate: true })
</script>

<template>
  <div class="history">
    <div class="bar row">
      <Segments v-model="show" label="Runs to show" :options="[{ value: 'all', label: 'All runs' }, { value: 'bad', label: 'Problems' }]" />
      <button v-if="state.historyEvent" class="btn" @click="state.historyEvent = null">{{ state.historyEvent.title }}<X aria-label="Show every job" /></button>
    </div>
    <div v-if="list.length" class="cols">
      <div class="runs"><RunRow v-for="r in list" :key="r.id" :run="r" titled :on="r.id === run?.id" @pick="picked = r.id" /></div>
      <div v-if="run" class="detail">
        <div class="row">
          <div class="grow"><h2 class="cut">{{ run.title }}</h2><p class="soft text">{{ run.error ?? (run.status === 'running' ? 'Running now.' : 'Exited normally.') }}</p></div>
          <button v-if="run.status === 'running'" class="btn danger" @click="attempt(() => api('stop_run', { run: run!.id }))"><Square />Stop</button>
          <button v-else class="btn" @click="attempt(() => api('run_now', { id: run!.event_id, at: null }))"><Play />Run again</button>
          <button class="btn" @click="state.selected = run.event_id">Open event</button>
        </div>
        <LogView :run="run.id" class="grow" />
      </div>
    </div>
    <div v-else-if="loaded" class="empty"><Mascot :pose="show === 'bad' ? 'approve' : 'working'" :size="180" /><p>{{ show === 'bad' ? 'No problems to look at.' : 'Runs show up here once a job has started.' }}</p></div>
  </div>
</template>

<style scoped>
.history { height: 100%; display: flex; flex-direction: column; padding: 0 20px 20px; gap: 12px; }
.cols { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(380px, 5fr) 6fr; gap: 18px; }
.runs { overflow: auto; margin-left: -9px; }
.detail { display: flex; flex-direction: column; gap: 12px; min-width: 0; min-height: 0; }
h2 { font-weight: 640; font-size: 16px; }
.empty { flex: 1; display: grid; place-content: center; justify-items: center; gap: 12px; }
</style>
