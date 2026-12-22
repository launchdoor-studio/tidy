<script setup lang="ts">
import { CalendarDays, CalendarPlus, Columns3, History, List, Moon, Search, Settings, Square, Terminal } from '@lucide/vue'
import { computed, nextTick, ref, watch } from 'vue'
import { api } from '../lib/api'
import { at, attempt, dayName, dayOf, goTo, state, today, type View } from '../lib/state'
import { isDark, setTheme } from '../lib/theme'
import type { Item } from '../lib/types'
import AgendaRow from './AgendaRow.vue'
import Modal from './Modal.vue'

const modal = ref<InstanceType<typeof Modal>>()
const q = ref('')
const found = ref<Item[]>([])
const active = ref(0)
const list = ref<HTMLElement>()
const view = (v: View) => () => { state.view = v }

const commands = [
  { label: 'New task', keys: 'N', icon: CalendarPlus, run: () => { state.editor = { draft: { title: '' } } } },
  { label: 'New job', keys: 'J', icon: Terminal, run: () => { state.editor = { draft: { kind: 'job' } } } },
  { label: 'Go to today', keys: 'T', icon: CalendarDays, run: () => goTo(today.value) },
  { label: 'Day view', keys: 'D', icon: Square, run: view('day') }, { label: 'Week view', keys: 'W', icon: Columns3, run: view('week') },
  { label: 'Month view', keys: 'M', icon: CalendarDays, run: view('month') }, { label: 'Agenda view', keys: 'A', icon: List, run: view('agenda') },
  { label: 'Job history', keys: 'H', icon: History, run: view('history') },
  { label: 'Switch between light and dark', keys: '', icon: Moon, run: () => setTheme(isDark.value ? 'light' : 'dark') },
  { label: 'Settings', keys: '', icon: Settings, run: () => { state.settingsOpen = true } },
]
const matching = computed(() => { const w = q.value.toLowerCase().trim(); return w ? commands.filter((c) => c.label.toLowerCase().includes(w)) : commands })
const total = computed(() => found.value.length + matching.value.length)

let n = 0
watch(q, async (v) => {
  active.value = 0
  const id = ++n
  const r = v.trim() ? await attempt(() => api<Item[]>('search', { query: v })) : []
  if (id === n && r) found.value = r.slice(0, 30)
})
async function choose(i: number) {
  const item = found.value[i]
  const cmd = matching.value[i - found.value.length]
  await modal.value!.close()
  if (item) {
    if (item.start) goTo(dayOf(item), state.view === 'history' ? 'week' : undefined)
    state.selected = item.ref
  } else cmd?.run()
}
function move(d: number) {
  active.value = (active.value + d + total.value) % Math.max(1, total.value)
  void nextTick(() => list.value?.querySelector('.active')?.scrollIntoView({ block: 'nearest' }))
}
const note = (i: Item) => (i.start ? dayName(at(i.start)) : 'No date')
</script>

<template>
  <Modal ref="modal" label="Search and commands" :width="580" top @close="state.palette = false">
    <div class="row search"><Search :size="18" class="soft" /><input v-model="q" class="text" placeholder="Search events or type a command" aria-label="Search" autofocus autocomplete="off" @keydown.down.prevent="move(1)" @keydown.up.prevent="move(-1)" @keydown.enter.prevent="choose(active)" /></div>
    <div ref="list" class="results">
      <div v-for="(i, k) in found" :key="i.ref" class="hit" :class="{ active: k === active }" @pointermove="active = k" @click.capture.stop="choose(k)"><AgendaRow :item="i" class="grow" /><span class="soft date">{{ note(i) }}</span></div>
      <button v-for="(c, k) in matching" :key="c.label" class="cmd" :class="{ active: found.length + k === active }" @pointermove="active = found.length + k" @click="choose(found.length + k)"><component :is="c.icon" :size="16" class="soft" /><span class="grow">{{ c.label }}</span><kbd v-if="c.keys">{{ c.keys }}</kbd></button>
      <p v-if="!total" class="soft none">Nothing matches "{{ q }}".</p>
    </div>
  </Modal>
</template>

<style scoped>
.search { padding: 0 18px; height: 54px; border-bottom: 1px solid var(--line); }
input { flex: 1; border: 0; background: none; font-size: 16px; height: 100%; }
input:focus { outline: none; }
.results { overflow: auto; padding: 8px; max-height: 420px; }
.hit { display: flex; align-items: center; border-radius: 9px; }
.hit :deep(.arow:hover) { background: none; }
.hit :deep(time), .hit :deep(.cal) { display: none; }
.date { padding-right: 12px; }
.cmd { display: flex; align-items: center; gap: 12px; width: 100%; height: 36px; padding: 0 10px; border-radius: 9px; }
.active { background: var(--hover); }
kbd { font: inherit; font-size: 12px; color: var(--soft); background: var(--sunk); border-radius: 5px; padding: 1px 7px; box-shadow: inset 0 0 0 1px var(--line); }
.none { padding: 14px; }
</style>
