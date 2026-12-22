<script setup lang="ts">
import { AlarmClock, CalendarClock, Check as CheckIcon, Copy, Ellipsis, FileWarning, FolderOpen, History, Link as LinkIcon, Pause, Pencil, Play, Repeat, Square, Trash2, Undo2, X } from '@lucide/vue'
import { DateTime } from 'luxon'
import { computed, ref, watch } from 'vue'
import { api, fileUrl } from '../lib/api'
import { describeRepeat } from '../lib/repeat'
import { at, attempt, clock, colorOf, dayName, refresh, removeItem, revision, runNow, setStatus, snooze, state, STATUS_TEXT, toast, tz, unschedule } from '../lib/state'
import type { Attachment, Detail, Run } from '../lib/types'
import { fileSize, joinArgs, minutes, seconds } from '../lib/words'
import Pop from './Pop.vue'
import RichText from './RichText.vue'
import RunRow from './RunRow.vue'
import Tick from './Tick.vue'

const p = defineProps<{ refId: string }>()
const d = ref<Detail>()
const runs = ref<Run[]>([])
const copied = ref('')

async function load() {
  const id = p.refId
  try {
    const got = await api<Detail>('event', { ref: id })
    if (id !== p.refId) return
    d.value = got
    if (got.event.kind === 'job') runs.value = await api<Run[]>('runs', { event: got.event.id, limit: 5 })
  } catch {
    // Deleted from here, the CLI or another window.
    if (id === p.refId) state.selected = null
  }
}
watch([() => p.refId, revision], load, { immediate: true })

const e = computed(() => d.value!.event)
const i = computed(() => d.value!.item)
const when = computed(() => {
  const it = i.value
  if (!it.start) return 'No date yet'
  if (it.all_day) return `${dayName(DateTime.fromISO(it.local!, { zone: tz.value }))}, all day`
  const a = at(it.start)
  return `${dayName(a)}, ${clock(a)}${e.value.duration ? ` to ${clock(a.plus({ minutes: e.value.duration }))}` : ''}`
})
const elsewhere = computed(() => {
  if (!i.value.local || i.value.all_day || e.value.tz === tz.value) return ''
  const l = DateTime.fromISO(i.value.local)
  return `${clock(l)} in ${e.value.tz.split('/').at(-1)!.replaceAll('_', ' ')}`
})
const running = computed(() => runs.value.find((r) => r.status === 'running'))
const reminders = computed(() => e.value.remind.map((m) => (m ? `${minutes(m)} before` : 'at the start')).join(', '))

async function copy(text: string, label: string) {
  await attempt(() => navigator.clipboard.writeText(text))
  copied.value = label
  setTimeout(() => { if (copied.value === label) copied.value = '' }, 1400)
}
async function tick(id: string, on: boolean) {
  i.value.checked = on ? [...i.value.checked, id] : i.value.checked.filter((x) => x !== id)
  await attempt(() => api('check', { id: e.value.id, key: i.value.occurrence, item: id, on }))
}
const kindOf = (a: Attachment) => (/\.(png|jpe?g|gif|webp|avif|svg|heic)$/i.test(a.name) ? 'image' : /\.(mp4|mov|m4v|webm)$/i.test(a.name) ? 'video' : '')
const open = (a: Attachment, reveal: boolean) => attempt(() => api('open_file', { id: e.value.id, file: a.id, reveal }))
async function pause() {
  await attempt(async () => { await api('update', { id: e.value.id, patch: { enabled: !e.value.enabled }, scope: 'all' }); toast({ title: `${e.value.enabled ? 'Paused' : 'Resumed'} ${e.value.title}`, pose: e.value.enabled ? 'sleeping' : 'approve' }); await refresh() })
}
const later = () => {
  const n = DateTime.now().setZone(tz.value)
  const eve = n.set({ hour: 18, minute: 0, second: 0 })
  return [
    { label: '10 minutes', to: n.plus({ minutes: 10 }) }, { label: '1 hour', to: n.plus({ hours: 1 }) }, { label: '3 hours', to: n.plus({ hours: 3 }) },
    ...(eve > n.plus({ minutes: 30 }) ? [{ label: 'This evening', to: eve }] : []),
    { label: 'Tomorrow morning', to: n.plus({ days: 1 }).set({ hour: 9, minute: 0, second: 0 }) },
  ]
}
</script>

<template>
  <aside v-if="d" class="inspector" :aria-label="e.title" :style="{ '--c': colorOf.get(e.calendar_id) }">
    <header>
      <span class="cal"><i />{{ e.calendar }}</span>
      <span class="status" :class="i.status">{{ STATUS_TEXT[i.status] }}<template v-if="i.status === 'snoozed'"> until {{ clock(at(i.snoozed_until!)) }}</template></span>
      <span class="grow" />
      <button class="icon" aria-label="Edit" title="Edit" @click="state.editor = { detail: d }"><Pencil /></button>
      <Pop label="More" align="end" :width="200">
        <template #trigger="{ attrs, open: o }"><button class="icon" :class="{ on: o }" v-bind="attrs"><Ellipsis /></button></template>
        <template #default="{ close }">
          <button class="opt" @click="close(); pause()"><component :is="e.enabled ? Pause : Play" />{{ e.enabled ? (e.kind === 'job' ? 'Pause job' : 'Pause reminders') : 'Resume' }}</button>
          <button v-if="i.start && i.status !== 'skipped'" class="opt" @click="close(); setStatus(i, 'skipped')"><X />Skip{{ i.repeat ? ' this one' : '' }}</button>
          <button v-if="i.start && !i.repeat" class="opt" @click="close(); unschedule(i)"><CalendarClock />Remove date</button>
          <button v-if="e.kind === 'job'" class="opt" @click="close(); state.historyEvent = { id: e.id, title: e.title }; state.view = 'history'; state.selected = null"><History />All runs</button>
          <button class="opt" @click="close(); removeItem(i)"><Trash2 />Delete</button>
        </template>
      </Pop>
      <button class="icon" aria-label="Close" @click="state.selected = null"><X /></button>
    </header>

    <div class="scroll">
      <h2 class="text">{{ e.title }}</h2>
      <p class="when">{{ when }}</p>
      <p v-if="elsewhere" class="soft">{{ elsewhere }}</p>
      <p v-if="e.repeat" class="soft meta"><Repeat :size="14" />{{ describeRepeat(e.repeat) }}{{ i.moved ? '. This one was moved.' : '' }}</p>
      <p v-if="e.kind === 'manual' && e.start && e.remind.length" class="soft meta"><AlarmClock :size="14" />Reminds {{ reminders }}</p>

      <div class="actions">
        <template v-if="e.kind === 'manual'">
          <button v-if="i.status === 'done' || i.status === 'skipped'" class="btn" @click="setStatus(i, 'open')"><Undo2 />Reopen</button>
          <button v-else class="btn main" @click="setStatus(i, 'done')"><CheckIcon />Mark as done</button>
          <Pop v-if="i.start && !['done', 'skipped'].includes(i.status)" label="Snooze" :width="190">
            <template #trigger="{ attrs }"><button class="btn" v-bind="attrs"><AlarmClock />Snooze</button></template>
            <template #default="{ close }"><button v-for="o in later()" :key="o.label" class="opt" @click="close(); snooze(i, o.to)">{{ o.label }}</button></template>
          </Pop>
        </template>
        <template v-else>
          <button v-if="running" class="btn danger" @click="attempt(() => api('stop_run', { run: running!.id }))"><Square />Stop</button>
          <button v-else class="btn main" @click="runNow(i)"><Play />Run now</button>
        </template>
      </div>

      <section v-if="e.notes"><RichText :model-value="e.notes" /></section>

      <section v-if="e.checklist.length">
        <h3>Checklist <span class="soft num">{{ i.checked.length }}/{{ e.checklist.length }}</span></h3>
        <div v-for="c in e.checklist" :key="c.id" class="check" :class="{ off: i.checked.includes(c.id) }" @click="tick(c.id, !i.checked.includes(c.id))">
          <Tick :on="i.checked.includes(c.id)" :label="c.text" @toggle="tick(c.id, !i.checked.includes(c.id))" /><span>{{ c.text }}</span>
        </div>
      </section>

      <section v-if="e.attachments.length">
        <h3>Files</h3>
        <div v-for="a in e.attachments" :key="a.id" class="file">
          <button class="thumb" :aria-label="`Open ${a.name}`" @click="open(a, false)">
            <FileWarning v-if="!a.exists" />
            <img v-else-if="kindOf(a) === 'image'" :src="fileUrl(a.path)" alt="" loading="lazy" />
            <video v-else-if="kindOf(a) === 'video'" :src="`${fileUrl(a.path)}#t=0.5`" preload="metadata" muted playsinline />
            <b v-else>{{ a.name.split('.').at(-1)!.slice(0, 4) }}</b>
          </button>
          <span class="grow"><span class="cut name text">{{ a.name }}</span><span class="soft num">{{ a.exists ? fileSize(a.size) : 'File is missing' }}{{ a.linked ? ', linked' : '' }}</span></span>
          <button class="icon" aria-label="Show in folder" title="Show in folder" @click="open(a, true)"><FolderOpen /></button>
        </div>
      </section>

      <section v-for="c in e.copy" :key="c.label">
        <h3>{{ c.label }}<button class="btn small" @click="copy(c.text, c.label)"><component :is="copied === c.label ? CheckIcon : Copy" />{{ copied === c.label ? 'Copied' : 'Copy' }}</button></h3>
        <p class="snippet text">{{ c.text }}</p>
      </section>

      <section v-if="e.links.length">
        <h3>Links</h3>
        <button v-for="l in e.links" :key="l.url" class="link" :title="l.url" @click="attempt(() => api('open_link', { url: l.url }))"><LinkIcon :size="14" /><span class="cut">{{ l.label || l.url.replace(/^https?:\/\/(www\.)?/, '') }}</span></button>
      </section>

      <section v-if="e.job">
        <h3>Runs</h3>
        <p class="mono text cmd">{{ [e.job.with, joinArgs([e.job.run, ...e.job.args])].filter(Boolean).join(' ') }}</p>
        <p class="soft">
          {{ e.job.timeout ? `Stops after ${seconds(e.job.timeout)}.` : 'No time limit.' }}
          {{ e.job.retries ? `Tries again up to ${e.job.retries} ${e.job.retries === 1 ? 'time' : 'times'}.` : '' }}
          {{ Object.keys(e.job.env).length ? `Sets ${Object.keys(e.job.env).join(', ')}.` : '' }}
        </p>
        <RunRow v-for="r in runs" :key="r.id" :run="r" @pick="state.historyEvent = { id: e.id, title: e.title }; state.view = 'history'; state.selected = null" />
        <p v-if="!runs.length" class="soft">Hasn't run yet.</p>
      </section>
    </div>
  </aside>
</template>

<style scoped>
.inspector { position: absolute; top: 10px; bottom: 10px; width: 364px; z-index: 20; border-radius: 14px; background: var(--raised); box-shadow: var(--shadow), 0 0 0 1px var(--line); display: flex; flex-direction: column; }
header { display: flex; align-items: center; gap: 4px; padding: 10px 10px 4px 18px; }
.cal { display: flex; align-items: center; gap: 7px; font-weight: 550; }
.cal i { width: 10px; height: 10px; border-radius: 4px; background: var(--c); }
.status { margin-left: 6px; color: var(--soft); }
.status.failed, .status.overdue, .status.interrupted { color: var(--coral); }
.status.missed { color: var(--brass); }
.scroll { flex: 1; overflow: auto; padding: 4px 18px 22px; }
h2 { font-size: 20px; font-weight: 660; line-height: 1.25; letter-spacing: -0.01em; overflow-wrap: anywhere; }
.when { margin-top: 6px; font-weight: 550; }
.meta { display: flex; align-items: center; gap: 6px; margin-top: 3px; }
.actions { display: flex; gap: 8px; margin: 14px 0 4px; }
section { margin-top: 20px; }
h3 { display: flex; align-items: center; gap: 8px; min-height: 26px; font-weight: 620; margin-bottom: 4px; }
.btn.small { height: 26px; padding: 0 9px; margin-left: auto; font-size: 13px; }
.check { display: flex; gap: 10px; padding: 5px 0; align-items: flex-start; }
.check .tick { margin-top: 2px; }
.check span { transition: color 0.15s; }
.check.off span { color: var(--soft); text-decoration: line-through; }
.file { display: flex; align-items: center; gap: 10px; padding: 4px 0; }
.file .grow > span { display: block; }
.name { font-weight: 550; }
.thumb { width: 46px; height: 46px; border-radius: 9px; overflow: hidden; background: var(--sunk); display: grid; place-items: center; flex: none; box-shadow: inset 0 0 0 1px var(--line); }
.thumb img, .thumb video { width: 100%; height: 100%; object-fit: cover; }
.thumb b { font-size: 11px; font-weight: 650; color: var(--soft); }
.thumb svg { color: var(--coral); width: 18px; }
.snippet { white-space: pre-wrap; overflow-wrap: anywhere; background: var(--sunk); border-radius: 9px; padding: 9px 11px; max-height: 190px; overflow: auto; }
.link { display: flex; align-items: center; gap: 8px; max-width: 100%; padding: 4px 0; color: var(--mint-ink); font-weight: 550; }
.link:hover { text-decoration: underline; text-underline-offset: 2px; }
.cmd { background: var(--sunk); border-radius: 9px; padding: 8px 11px; margin-bottom: 6px; overflow-wrap: anywhere; }
section .rrow { margin: 4px -9px 0; width: calc(100% + 18px); }
</style>
