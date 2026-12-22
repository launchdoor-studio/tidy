<script setup lang="ts">
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { ChevronLeft, ChevronRight, ListFilter, Plus, Search } from '@lucide/vue'
import { DateTime } from 'luxon'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { api, native } from './lib/api'
import Agenda from './components/Agenda.vue'
import Asks from './components/Asks.vue'
import Editor from './components/Editor.vue'
import History from './components/History.vue'
import Inspector from './components/Inspector.vue'
import Mascot from './components/Mascot.vue'
import MonthGrid from './components/MonthGrid.vue'
import Palette from './components/Palette.vue'
import Pop from './components/Pop.vue'
import Segments from './components/Segments.vue'
import SettingsDialog from './components/SettingsDialog.vue'
import Sidebar from './components/Sidebar.vue'
import TimeGrid from './components/TimeGrid.vue'
import Toasts from './components/Toasts.vue'
import { attempt, go, goTo, items, page, rangeOf, refresh, start, state, STATUS_TEXT, toast, today, unscheduled, type View } from './lib/state'
import type { Item, Status } from './lib/types'

const failed = ref('')
const editor = ref<InstanceType<typeof Editor>>()
onMounted(async () => { try { await start() } catch (e) { failed.value = (e as Error).message } })

const views: { value: View; label: string }[] = [{ value: 'day', label: 'Day' }, { value: 'week', label: 'Week' }, { value: 'month', label: 'Month' }, { value: 'agenda', label: 'Agenda' }]
const range = computed(() => rangeOf(page.value.view, page.value.anchor))
const headRange = computed(() => rangeOf(state.view, state.anchor))
const days = computed(() => { const [a, b] = range.value; const n = Math.round(b.diff(a, 'days').days); return Array.from({ length: n }, (_, i) => a.plus({ days: i }).toISODate()!) })
const heading = computed(() => {
  if (state.view === 'history') return 'History'
  const [a, b] = headRange.value
  const d = DateTime.fromISO(state.anchor)
  if (state.view === 'day') return d.toFormat('d LLLL yyyy')
  if (state.view === 'month') return d.toFormat('LLLL yyyy')
  const e = b.minus({ days: 1 })
  return a.month === e.month ? a.toFormat('LLLL yyyy') : `${a.toFormat(a.year === e.year ? 'LLL' : 'LLL yyyy')} – ${e.toFormat('LLL yyyy')}`
})
const slide = computed(() => (state.dir > 0 ? 'next' : state.dir < 0 ? 'prev' : 'swap'))
watch(() => state.view, () => { state.dir = 0 }, { flush: 'sync' })
const pageKey = computed(() => (page.value.view === 'history' ? 'history' : `${page.value.view}${days.value[0]}`))

// The panel opens on the side away from the event, so it never covers it.
const side = ref<'left' | 'right'>('right')
watch(() => state.selected, (r) => {
  if (!r) return
  const b = document.querySelector(`main [data-ref="${CSS.escape(r)}"]`)?.getBoundingClientRect()
  side.value = b && b.left > innerWidth - 390 && state.view !== 'agenda' ? 'left' : 'right'
}, { flush: 'sync' })

const statuses: Status[] = ['upcoming', 'overdue', 'snoozed', 'done', 'succeeded', 'failed', 'missed', 'skipped']
const filtered = computed(() => state.kind !== 'all' || state.statuses.length > 0)
const toggle = (s: Status) => { state.statuses = state.statuses.includes(s) ? state.statuses.filter((x) => x !== s) : [...state.statuses, s] }

function keys(e: KeyboardEvent) {
  if ((e.metaKey || e.ctrlKey) && e.key === 'k') { e.preventDefault(); state.palette = !state.palette; return }
  if ((e.metaKey || e.ctrlKey) && e.key === ',') { e.preventDefault(); state.settingsOpen = true; return }
  const el = e.target as HTMLElement
  if (e.metaKey || e.ctrlKey || e.altKey || document.querySelector('dialog[open], :popover-open:not(.toasts)') || el.closest('input, textarea, select, [contenteditable=true]')) return
  const k = e.key.toLowerCase()
  const map: Record<string, () => void> = {
    n: () => { state.editor = {} }, j: () => { state.editor = { draft: { kind: 'job' } } }, t: () => goTo(today.value),
    d: () => { state.view = 'day' }, w: () => { state.view = 'week' }, m: () => { state.view = 'month' }, a: () => { state.view = 'agenda' }, h: () => { state.view = 'history' },
    arrowleft: () => { if (state.view !== 'history') go(-1) }, arrowright: () => { if (state.view !== 'history') go(1) }, escape: () => { state.selected = null }, '/': () => { state.palette = true },
  }
  if (map[k]) { e.preventDefault(); map[k]!() }
}

// ---- files dropped from the desktop ----

const dropping = ref<string | null>(null)
const under = (p: { x: number; y: number }) => {
  const el = document.elementFromPoint(p.x / devicePixelRatio, p.y / devicePixelRatio)
  const r = el?.closest<HTMLElement>('[data-ref]')?.dataset.ref ?? (el?.closest('.inspector') ? state.selected : null)
  return r ? [...items.value, ...unscheduled.value].find((i: Item) => i.ref === r) : undefined
}
let unlisten = () => {}
onMounted(async () => {
  window.addEventListener('keydown', keys)
  if (!native) return
  unlisten = await getCurrentWebview().onDragDropEvent(({ payload: p }) => {
    if (p.type === 'leave') { dropping.value = null; return }
    if (p.type !== 'drop') { dropping.value = state.editor ? 'Add to this event' : under(p.position) ? `Attach to ${under(p.position)!.title}` : 'New event with these files'; return }
    dropping.value = null
    const i = under(p.position)
    if (state.editor) editor.value?.addFiles(p.paths)
    else if (i) void attempt(async () => { await api('add_files', { id: i.event_id, paths: p.paths, link: false }); toast({ title: `Attached to ${i.title}`, pose: 'files' }); await refresh() })
    else state.editor = { files: p.paths }
  })
})
onUnmounted(() => { window.removeEventListener('keydown', keys); unlisten() })
</script>

<template>
  <div v-if="failed" class="broken"><Mascot pose="failed" :size="180" /><h1>Tidy couldn't open its data</h1><p class="soft text">{{ failed }}</p></div>
  <div v-else-if="state.ready" class="app">
    <Sidebar />
    <main>
      <header data-tauri-drag-region>
        <h1 data-tauri-drag-region>{{ heading }}</h1>
        <template v-if="state.view !== 'history'">
          <button class="icon" aria-label="Previous" @click="go(-1)"><ChevronLeft /></button><button class="btn" @click="goTo(today)">Today</button><button class="icon" aria-label="Next" @click="go(1)"><ChevronRight /></button>
        </template>
        <span class="grow" data-tauri-drag-region />
        <template v-if="state.view !== 'history'">
          <Segments v-model="state.view" label="View" :options="views" />
          <Pop label="Filter" align="end" :width="220">
            <template #trigger="{ attrs }"><button class="icon" :class="{ on: filtered, filtered }" v-bind="attrs" title="Filter"><ListFilter /></button></template>
            <Segments v-model="state.kind" label="Kind" :options="[{ value: 'all', label: 'All' }, { value: 'manual', label: 'Tasks' }, { value: 'job', label: 'Jobs' }]" />
            <label v-for="s in statuses" :key="s" class="opt"><input type="checkbox" :checked="state.statuses.includes(s)" @change="toggle(s)" />{{ STATUS_TEXT[s] }}</label>
            <button v-if="filtered" class="opt" @click="state.kind = 'all'; state.statuses = []">Clear filters</button>
          </Pop>
        </template>
        <button class="icon" aria-label="Search" title="Search (⌘K)" @click="state.palette = true"><Search /></button>
        <button class="btn main" @click="state.editor = {}"><Plus />New</button>
      </header>
      <div class="stage">
        <Transition :name="slide">
          <div :key="pageKey" class="page">
            <History v-if="page.view === 'history'" /><MonthGrid v-else-if="page.view === 'month'" /><Agenda v-else-if="page.view === 'agenda'" /><TimeGrid v-else :days="days" />
          </div>
        </Transition>
        <Transition :name="`panel-${side}`"><Inspector v-if="state.selected" :ref-id="state.selected" :class="side" /></Transition>
      </div>
    </main>
    <Editor v-if="state.editor" ref="editor" />
    <Palette v-if="state.palette" />
    <SettingsDialog v-if="state.settingsOpen" />
    <Asks />
    <Transition name="fade"><div v-if="dropping" class="dropping"><Mascot pose="files" :size="150" /><b>{{ dropping }}</b></div></Transition>
  </div>
  <Toasts />
</template>

<style scoped>
.app { display: flex; height: 100%; }
main { flex: 1; min-width: 0; margin: 8px 8px 8px 0; border-radius: 14px; background: var(--sheet); box-shadow: 0 0 0 1px var(--line); display: flex; flex-direction: column; overflow: hidden; }
header { display: flex; align-items: center; gap: 6px; padding: 12px 14px 10px 20px; }
h1 { font-size: 22px; font-weight: 680; letter-spacing: -0.015em; margin-right: 10px; white-space: nowrap; min-width: 190px; }
header .seg { width: 280px; margin-right: 4px; }
header .btn.main { margin-left: 4px; }
.icon.filtered { background: color-mix(in srgb, var(--mint) 40%, transparent); color: var(--ink); }
.opt input { accent-color: var(--mint-ink); margin: 0; }
.stage { position: relative; flex: 1; min-height: 0; overflow: hidden; }
.page { position: absolute; inset: 0; }
.next-enter-active, .prev-enter-active { transition: transform 0.42s var(--spring), opacity 0.16s; will-change: transform; }
.next-leave-active, .prev-leave-active { transition: transform 0.2s ease-in, opacity 0.12s; pointer-events: none; }
.next-enter-from, .prev-leave-to { transform: translate3d(48px, 0, 0); opacity: 0; }
.prev-enter-from, .next-leave-to { transform: translate3d(-48px, 0, 0); opacity: 0; }
.swap-enter-active { transition: transform 0.34s var(--spring), opacity 0.15s; }
.swap-leave-active { transition: opacity 0.1s; pointer-events: none; }
.swap-enter-from { opacity: 0; transform: scale(0.985); }
.swap-leave-to { opacity: 0; }
.right { right: 12px; }
.left { left: 12px; }
.panel-right-enter-active, .panel-left-enter-active { transition: transform 0.42s var(--spring), opacity 0.12s; }
.panel-right-leave-active, .panel-left-leave-active { transition: transform 0.16s ease-in, opacity 0.16s; }
.panel-right-enter-from, .panel-right-leave-to { transform: translate3d(40px, 0, 0); opacity: 0; }
.panel-left-enter-from, .panel-left-leave-to { transform: translate3d(-40px, 0, 0); opacity: 0; }
.dropping { position: fixed; inset: 0; z-index: 90; display: grid; place-content: center; justify-items: center; gap: 10px; font-size: 17px; background: color-mix(in srgb, var(--canvas) 82%, transparent); pointer-events: none; }
.broken { height: 100%; display: grid; place-content: center; justify-items: center; gap: 8px; text-align: center; padding: 40px; }
</style>
