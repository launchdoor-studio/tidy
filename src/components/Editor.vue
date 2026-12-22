<script setup lang="ts">
import { open as pick } from '@tauri-apps/plugin-dialog'
import { FilePlus2, GripVertical, Plus, X } from '@lucide/vue'
import { DateTime } from 'luxon'
import { computed, reactive, ref, watch } from 'vue'
import { api, native } from '../lib/api'
import { parseClock, parseLength } from '../lib/clock'
import { blank, DAY_CODES, describeRepeat, formatRepeat, monthDayOptions, parseRepeat, type Unit } from '../lib/repeat'
import { askScope, attempt, clock, dayName, goTo, refresh, state, toast, tz } from '../lib/state'
import type { Detail, EventData, Kind } from '../lib/types'
import { joinArgs, minutes, seconds, splitArgs } from '../lib/words'
import MiniMonth from './MiniMonth.vue'
import Modal from './Modal.vue'
import Pop from './Pop.vue'
import RichText from './RichText.vue'
import Segments from './Segments.vue'

const src = state.editor!
const old = src.detail?.event
const modal = ref<InstanceType<typeof Modal>>()
const zone = old?.tz ?? tz.value
// Edit a series from its own start, so saving without touching the time moves nothing.
const start0 = old ? old.start : (src.draft?.start ?? null)
const s0 = start0 ? DateTime.fromISO(start0) : null
const nextHour = DateTime.now().setZone(tz.value).plus({ hours: 1 }).startOf('hour')
const usedCalendar = (() => { try { return localStorage.getItem('calendar') } catch { return null } })()

const f = reactive({
  kind: (old?.kind ?? src.draft?.kind ?? 'manual') as Kind,
  title: old?.title ?? src.draft?.title ?? '',
  calendar: old?.calendar_id ?? state.calendars.find((c) => c.id === usedCalendar)?.id ?? state.calendars[0]!.id,
  dated: old ? !!old.start : true,
  date: (s0 ?? nextHour).toISODate()!,
  time: clock(s0 && !old?.all_day ? s0 : nextHour),
  length: minutes(old?.duration || src.draft?.duration || 30),
  allDay: old?.all_day ?? src.draft?.all_day ?? false,
  tz: zone,
  notes: old?.notes ?? '',
  remind: [...(old?.remind ?? [0])],
  checklist: (old?.checklist ?? []).map((c) => ({ ...c })),
  copy: (old?.copy ?? []).map((c) => ({ ...c })),
  links: (old?.links ?? []).map((c) => ({ ...c })),
  files: [...(old?.attachments ?? []).filter((a) => a.exists).map((a) => ({ path: a.path, name: a.name, link: a.linked })), ...(src.files ?? []).map(asFile)],
  run: old?.job?.run ?? '', args: joinArgs(old?.job?.args ?? []), with: old?.job?.with ?? '', cwd: old?.job?.cwd ?? '',
  env: Object.keys(old?.job?.env ?? {}).map((key) => ({ key, value: '', kept: true })),
  timeout: seconds(old?.job?.timeout ?? 3600), retries: old?.job?.retries ?? 0, retryDelay: seconds(old?.job?.retry_delay ?? 30),
  ifMissed: old?.job?.if_missed ?? 'run', grace: seconds(old?.job?.grace ?? 3600),
  notifySuccess: old?.job?.notify_success ?? true, notifyFailure: old?.job?.notify_failure ?? true,
})
function asFile(path: string) { return { path, name: path.split(/[\\/]/).at(-1)!, link: false } }

// ---- repeat ----

const parsed = old?.repeat ? parseRepeat(old.repeat) : null
/** A rule the form can't show is kept exactly as it is unless replaced. */
const keepRule = ref(old?.repeat && !parsed ? old.repeat : '')
const preset = ref<string>(!old?.repeat ? 'none' : keepRule.value ? 'keep' : 'custom')
const rep = reactive(parsed ?? blank())
const presets: Record<string, string> = { hourly: 'FREQ=HOURLY', daily: 'FREQ=DAILY', weekdays: 'FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR', weekly: 'FREQ=WEEKLY', monthly: 'FREQ=MONTHLY', yearly: 'FREQ=YEARLY' }
if (old?.repeat && !keepRule.value) preset.value = Object.entries(presets).find(([, r]) => r === old.repeat)?.[0] ?? 'custom'
const rule = computed(() => (!f.dated || preset.value === 'none' ? null : preset.value === 'keep' ? keepRule.value : preset.value === 'custom' ? formatRepeat(rep) : presets[preset.value]!))
watch(preset, (v, was) => { if (v === 'custom' && presets[was]) Object.assign(rep, parseRepeat(presets[was]!)) })
const units: { value: Unit; label: string }[] = [
  { value: 'MINUTELY', label: 'minutes' }, { value: 'HOURLY', label: 'hours' }, { value: 'DAILY', label: 'days' }, { value: 'WEEKLY', label: 'weeks' }, { value: 'MONTHLY', label: 'months' }, { value: 'YEARLY', label: 'years' },
]
const toggleDay = (d: string) => { rep.days = rep.days.includes(d) ? rep.days.filter((x) => x !== d) : [...rep.days, d] }

// ---- validation ----

const allDay = computed(() => f.kind === 'manual' && f.allDay)
const time = computed(() => parseClock(f.time))
const length = computed(() => parseLength(f.length))
const okDuration = (s: string) => /^(0|(\d+\s*[smhd]\s*)+)$/i.test(s.trim())
const tried = ref(false)
const problem = computed(() => {
  if (!f.title.trim()) return 'Add a title.'
  if (f.dated && !allDay.value && time.value === null) return 'Enter a time like 18:00 or 6pm.'
  if (f.dated && !allDay.value && length.value === null) return 'Enter a length like 30m or 1h.'
  if (f.kind === 'job') {
    if (!f.run.trim()) return 'Choose a script to run.'
    for (const [v, n] of [[f.timeout, 'time limit'], [f.retryDelay, 'wait between tries'], [f.grace, 'late limit']] as const) if (!okDuration(v)) return `Enter the ${n} like 30s, 5m or 1h.`
    if (f.env.some((x) => !x.key.trim() && x.value)) return 'Every variable needs a name.'
  }
  if (rep.end === 'on' && preset.value === 'custom' && f.dated && !rep.until) return 'Choose the last day of the repeat.'
  return ''
})
const saving = ref(false)

async function save() {
  tried.value = true
  if (problem.value || saving.value) return
  saving.value = true
  const local = allDay.value ? `${f.date}T00:00:00` : `${f.date}T${String(Math.floor(time.value! / 60)).padStart(2, '0')}:${String(time.value! % 60).padStart(2, '0')}:00`
  const days = (old?.all_day && old.duration >= 1440 ? old.duration : 1440)
  const patch: Record<string, unknown> = {
    title: f.title.trim(), calendar: f.calendar, notes: f.notes, tz: f.tz, all_day: allDay.value,
    at: f.dated ? local : null, repeat: rule.value, duration: allDay.value ? days : (length.value ?? 30), remind: f.remind,
    checklist: f.checklist.filter((c) => c.text.trim()), copy: f.copy.filter((c) => c.text.trim()).map((c) => ({ label: c.label.trim() || 'Text', text: c.text })),
    links: f.links.filter((l) => l.url.trim()).map((l) => ({ label: l.label.trim(), url: /^[a-z]+:/i.test(l.url.trim()) ? l.url.trim() : `https://${l.url.trim()}` })),
    attach: f.files.map(({ path, link }) => ({ path, link })),
    job: f.kind === 'manual' ? null : {
      run: f.run.trim(), args: splitArgs(f.args), with: f.with.trim() || null, cwd: f.cwd.trim() || null,
      env: Object.fromEntries(f.env.filter((x) => x.key.trim()).map((x) => [x.key.trim(), x.kept && !x.value ? null : x.value])),
      timeout: f.timeout, retries: f.retries, retry_delay: f.retryDelay, if_missed: f.ifMissed, grace: f.grace, notify_success: f.notifySuccess, notify_failure: f.notifyFailure,
    },
  }
  if (old) {
    // Unchanged schedule fields are left out so saving a note never resets the schedule.
    if (patch.at === old.start) delete patch.at
    if (patch.repeat === old.repeat) delete patch.repeat
    if (patch.tz === old.tz) delete patch.tz
  }
  let scope: string | null = 'all'
  const first = src.detail?.item.occurrence.slice(0, 19) === old?.start
  if (old?.repeat && !first && !('at' in patch) && !('repeat' in patch)) scope = await askScope(`Save changes to "${old.title}"`, ['following', 'all'])
  if (scope) {
    const r = await attempt(() => (old ? api<Detail>('update', { id: old.id, patch, scope, key: src.detail!.item.occurrence }) : api<Detail>('create', { patch })))
    if (r) {
      try { localStorage.setItem('calendar', f.calendar) } catch { /* private mode */ }
      await modal.value!.close()
      await refresh()
      if (!old) {
        toast({ title: `Added ${r.event.title}`, body: r.event.start ? undefined : 'It\'s in the list of things without a date.', pose: 'approve' }, 3500)
        if (r.item.start && !r.item.all_day) reveal(DateTime.fromISO(r.item.start, { zone: tz.value }).toISODate()!)
      }
      if (state.selected?.startsWith(old?.id ?? '-')) state.selected = r.item.ref
    }
  }
  saving.value = false
}
function reveal(date: string) {
  if (state.view === 'history') return
  const [a, b] = [DateTime.fromISO(state.anchor), DateTime.fromISO(date)]
  const unit = state.view === 'day' ? 'day' : state.view === 'week' ? 'week' : 'month'
  if (state.view !== 'agenda' && !a.hasSame(b, unit)) goTo(date)
}

async function choose(what: 'files' | 'script' | 'folder') {
  if (!native) return
  const r = await attempt(() => pick({ multiple: what === 'files', directory: what === 'folder' }))
  if (!r) return
  const l = Array.isArray(r) ? r : [r]
  if (what === 'files') addFiles(l)
  else if (what === 'script') { f.run = l[0]!; if (!f.title) f.title = l[0]!.split(/[\\/]/).at(-1)!.replace(/\.\w+$/, '').replace(/[-_]+/g, ' ') }
  else f.cwd = l[0]!
}
const addFiles = (paths: string[]) => { for (const p of paths) if (!f.files.some((x) => x.path === p)) f.files.push(asFile(p)) }
defineExpose({ addFiles })

const zonesAll = Intl.supportedValuesOf('timeZone')
if (!zonesAll.includes(f.tz)) zonesAll.unshift(f.tz)
const remindOptions = [0, 5, 10, 30, 60, 180, 1440, 2880, 10080]
const remindText = (m: number) => (m ? `${minutes(m)} before` : 'At the start')
function addCheck(at = f.checklist.length) {
  f.checklist.splice(at, 0, { id: '', text: '' })
  setTimeout(() => document.querySelectorAll<HTMLInputElement>('[data-check]')[at]?.focus())
}
/** Pasting a list makes one item per line. */
function pasteCheck(ev: ClipboardEvent, n: number) {
  const lines = ev.clipboardData?.getData('text').split(/\r?\n/).map((l) => l.replace(/^\s*(?:[-*•]|\d+[.)])?\s*(?:\[[ x]\])?\s*/i, '')).filter(Boolean) ?? []
  if (lines.length < 2) return
  ev.preventDefault()
  f.checklist.splice(n, f.checklist[n]!.text ? 0 : 1, ...lines.map((text) => ({ id: '', text })))
}
const title = old ? 'Edit event' : 'New event'
type Section = keyof Pick<EventData, 'checklist' | 'copy' | 'links'>
const add = (k: Section) => { if (k === 'checklist') addCheck(); else if (k === 'copy') f.copy.push({ label: f.copy.length ? '' : 'Caption', text: '' }); else f.links.push({ label: '', url: '' }) }
</script>

<template>
  <Modal ref="modal" :label="title" :width="640" @close="state.editor = null">
    <form class="editor" @submit.prevent="save" @keydown.meta.enter.prevent="save" @keydown.ctrl.enter.prevent="save">
      <div class="scroll">
        <div class="row head">
          <Segments v-model="f.kind" label="Kind of event" :options="[{ value: 'manual', label: 'I\'ll do it' }, { value: 'job', label: 'Run a script' }]" />
          <span class="grow" />
          <select v-model="f.calendar" class="field cal" aria-label="Calendar"><option v-for="c in state.calendars" :key="c.id" :value="c.id">{{ c.name }}</option></select>
        </div>
        <input v-model="f.title" class="title text" placeholder="Title" aria-label="Title" autofocus autocomplete="off" />

        <div v-if="f.kind === 'job'" class="group">
          <label class="lab" for="script">Script</label>
          <div class="row"><input id="script" v-model="f.run" class="field mono" placeholder="/path/to/script.py or a program name" autocomplete="off" spellcheck="false" /><button type="button" class="btn" @click="choose('script')">Choose</button></div>
          <label class="lab" for="args">Arguments</label>
          <input id="args" v-model="f.args" class="field mono" placeholder="--account patterns" autocomplete="off" spellcheck="false" />
        </div>

        <div class="group">
          <span class="lab">When</span>
          <div v-if="f.dated" class="row wrap">
            <Pop label="Date" :width="244">
              <template #trigger="{ attrs }"><button type="button" class="btn" v-bind="attrs">{{ dayName(DateTime.fromISO(f.date, { zone: tz })) }}</button></template>
              <template #default="{ close }"><MiniMonth v-model="f.date" @update:model-value="close()" /></template>
            </Pop>
            <template v-if="!allDay">
              <input v-model="f.time" class="field num" :class="{ bad: time === null }" style="width: 88px" aria-label="Time" autocomplete="off" @blur="time !== null && (f.time = clock(DateTime.fromObject({ hour: Math.floor(time / 60), minute: time % 60 })))" />
              <span class="soft">for</span><input v-model="f.length" class="field num" :class="{ bad: length === null }" style="width: 78px" aria-label="Length" autocomplete="off" />
            </template>
            <label v-if="f.kind === 'manual'" class="row"><input v-model="f.allDay" type="checkbox" />All day</label>
            <button type="button" class="icon" aria-label="Remove date" title="Remove date" @click="f.dated = false"><X /></button>
            <select v-if="!allDay" v-model="f.tz" class="field zone" aria-label="Timezone"><option v-for="z in zonesAll" :key="z" :value="z">{{ z.replaceAll('_', ' ') }}</option></select>
          </div>
          <div v-else class="row"><span class="soft">No date</span><button type="button" class="btn" @click="f.dated = true">Add a date</button></div>

          <template v-if="f.dated">
            <label class="lab" for="repeat">Repeats</label>
            <div>
              <select id="repeat" v-model="preset" class="field" style="width: 210px">
                <option value="none">Doesn't repeat</option><option v-if="f.kind === 'job'" value="hourly">Every hour</option><option value="daily">Every day</option><option value="weekdays">Every weekday</option>
                <option value="weekly">Every week</option><option value="monthly">Every month</option><option value="yearly">Every year</option><option v-if="keepRule" value="keep">Keep current rule</option><option value="custom">Custom</option>
              </select>
              <p v-if="preset === 'keep'" class="mono soft rule text">{{ keepRule }}</p>
              <div v-if="preset === 'custom'" class="custom">
                <div class="row wrap">Every <input v-model.number="rep.interval" type="number" min="1" max="999" class="field num" style="width: 64px" aria-label="Interval" />
                  <select v-model="rep.unit" class="field" style="width: 104px" aria-label="Unit"><option v-for="u in units" :key="u.value" :value="u.value">{{ u.label }}</option></select>
                  <select v-if="rep.unit === 'MONTHLY'" v-model="rep.monthDay" class="field" style="width: 210px" aria-label="Day of the month"><option v-for="o in monthDayOptions(f.date)" :key="o.code" :value="o.code">{{ o.label }}</option><option v-if="rep.monthDay && !monthDayOptions(f.date).some((o) => o.code === rep.monthDay)" :value="rep.monthDay">{{ describeRepeat(`FREQ=MONTHLY;BYDAY=${rep.monthDay}`).replace('Every month ', '') }}</option></select>
                </div>
                <div v-if="rep.unit === 'WEEKLY'" class="row days"><button v-for="d in DAY_CODES" :key="d" type="button" :aria-pressed="rep.days.includes(d)" @click="toggleDay(d)">{{ DateTime.fromObject({ weekday: (DAY_CODES.indexOf(d) + 1) as 1 }).toFormat('ccc') }}</button></div>
                <div class="row wrap">Ends
                  <select v-model="rep.end" class="field" style="width: 104px" aria-label="Ends"><option value="never">never</option><option value="on">on</option><option value="after">after</option></select>
                  <Pop v-if="rep.end === 'on'" label="Last day" :width="244"><template #trigger="{ attrs }"><button type="button" class="btn" v-bind="attrs">{{ rep.until ? DateTime.fromISO(rep.until).toFormat('d LLL yyyy') : 'Choose a day' }}</button></template><template #default="{ close }"><MiniMonth :model-value="rep.until || f.date" @update:model-value="rep.until = $event; close()" /></template></Pop>
                  <template v-if="rep.end === 'after'"><input v-model.number="rep.count" type="number" min="1" class="field num" style="width: 72px" aria-label="Times" /> times</template>
                </div>
              </div>
            </div>
          </template>

          <template v-if="f.kind === 'manual' && f.dated">
            <span class="lab">Remind</span>
            <div class="row wrap">
              <span v-for="m in f.remind" :key="m" class="tag">{{ remindText(m) }}<button type="button" :aria-label="`Remove reminder ${remindText(m)}`" @click="f.remind = f.remind.filter((x) => x !== m)"><X :size="13" /></button></span>
              <Pop v-if="remindOptions.some((m) => !f.remind.includes(m))" label="Add reminder" :width="170"><template #trigger="{ attrs }"><button type="button" class="icon" v-bind="attrs"><Plus /></button></template><template #default="{ close }"><button v-for="m in remindOptions.filter((x) => !f.remind.includes(x))" :key="m" type="button" class="opt" @click="f.remind = [...f.remind, m].sort((a, b) => a - b); close()">{{ remindText(m) }}</button></template></Pop>
            </div>
          </template>
        </div>

        <RichText v-model="f.notes" editable placeholder="Notes" />

        <div v-if="f.files.length" class="block">
          <h3>Files</h3>
          <div v-for="(x, n) in f.files" :key="x.path" class="row item"><span class="grow cut" :title="x.path">{{ x.name }}</span><label class="row soft" title="Use the file where it is instead of copying it into Tidy"><input v-model="x.link" type="checkbox" />Link only</label><button type="button" class="icon" :aria-label="`Remove ${x.name}`" @click="f.files.splice(n, 1)"><X /></button></div>
        </div>
        <div v-if="f.checklist.length" class="block">
          <h3>Checklist</h3>
          <div v-for="(c, n) in f.checklist" :key="n" class="row item"><GripVertical :size="14" class="soft" /><input v-model="c.text" data-check class="field" :aria-label="`Item ${n + 1}`" @keydown.enter.exact.prevent="addCheck(n + 1)" @keydown.backspace="!c.text && ($event.preventDefault(), f.checklist.splice(n, 1))" @paste="pasteCheck($event, n)" /><button type="button" class="icon" aria-label="Remove item" @click="f.checklist.splice(n, 1)"><X /></button></div>
        </div>
        <div v-if="f.copy.length" class="block">
          <h3>Text to copy</h3>
          <div v-for="(c, n) in f.copy" :key="n" class="row item top"><input v-model="c.label" class="field" style="width: 130px" placeholder="Label" aria-label="Label" /><textarea v-model="c.text" class="field grow" rows="3" placeholder="Text" aria-label="Text" /><button type="button" class="icon" aria-label="Remove text" @click="f.copy.splice(n, 1)"><X /></button></div>
        </div>
        <div v-if="f.links.length" class="block">
          <h3>Links</h3>
          <div v-for="(l, n) in f.links" :key="n" class="row item"><input v-model="l.label" class="field" style="width: 130px" placeholder="Label" aria-label="Label" /><input v-model="l.url" class="field grow" placeholder="https://" aria-label="Address" autocomplete="off" /><button type="button" class="icon" aria-label="Remove link" @click="f.links.splice(n, 1)"><X /></button></div>
        </div>
        <div class="row wrap adders">
          <button type="button" class="btn" @click="choose('files')"><FilePlus2 />Files</button>
          <button type="button" class="btn" @click="add('checklist')"><Plus />Checklist item</button>
          <button type="button" class="btn" @click="add('copy')"><Plus />Text to copy</button>
          <button type="button" class="btn" @click="add('links')"><Plus />Link</button>
        </div>

        <details v-if="f.kind === 'job'" class="more" :open="!!f.env.length">
          <summary>How it runs</summary>
          <div class="group">
            <label class="lab" for="with">Run with</label><input id="with" v-model="f.with" class="field mono" placeholder="Chosen by file type" autocomplete="off" spellcheck="false" />
            <label class="lab" for="cwd">Folder</label><div class="row"><input id="cwd" v-model="f.cwd" class="field mono" placeholder="The script's folder" autocomplete="off" spellcheck="false" /><button type="button" class="btn" @click="choose('folder')">Choose</button></div>
            <span class="lab">Variables</span>
            <div>
              <div v-for="(x, n) in f.env" :key="n" class="row item"><input v-model="x.key" class="field mono" style="width: 170px" placeholder="NAME" aria-label="Variable name" :readonly="x.kept" autocomplete="off" spellcheck="false" /><input v-model="x.value" type="password" class="field mono" :placeholder="x.kept ? 'Saved, type to replace' : 'Value'" aria-label="Value" autocomplete="off" /><button type="button" class="icon" aria-label="Remove variable" @click="f.env.splice(n, 1)"><X /></button></div>
              <button type="button" class="btn" @click="f.env.push({ key: '', value: '', kept: false })"><Plus />Variable</button>
            </div>
            <label class="lab" for="timeout">Stop after</label><div class="row"><input id="timeout" v-model="f.timeout" class="field num" style="width: 90px" /><span class="soft">0 for no limit</span></div>
            <label class="lab" for="retries">If it fails</label><div class="row wrap">try <input id="retries" v-model.number="f.retries" type="number" min="0" max="20" class="field num" style="width: 62px" /> more times, <input v-model="f.retryDelay" class="field num" style="width: 78px" aria-label="Wait between tries" /> apart</div>
            <label class="lab" for="missed">If missed</label><div class="row wrap"><select id="missed" v-model="f.ifMissed" class="field" style="width: 240px"><option value="run">Run once if it isn't too late</option><option value="always">Run once, however late</option><option value="skip">Don't run late</option></select><template v-if="f.ifMissed === 'run'"><span class="soft">up to</span><input v-model="f.grace" class="field num" style="width: 78px" aria-label="Late limit" /><span class="soft">late</span></template></div>
            <span class="lab">Notify me</span><div class="row"><label class="row"><input v-model="f.notifySuccess" type="checkbox" />when it finishes</label><label class="row"><input v-model="f.notifyFailure" type="checkbox" />when it fails</label></div>
          </div>
        </details>
      </div>
      <footer class="row"><span class="grow problem" role="alert">{{ tried ? problem : '' }}</span><button type="button" class="btn" @click="modal!.close()">Cancel</button><button class="btn main" :disabled="saving">{{ old ? 'Save changes' : f.kind === 'job' ? 'Add job' : 'Add task' }}</button></footer>
    </form>
  </Modal>
</template>

<style scoped>
.editor { display: flex; flex-direction: column; min-height: 0; max-height: calc(100vh - 48px); }
.scroll { overflow: auto; padding: 18px 22px; display: flex; flex-direction: column; gap: 16px; }
.cal { width: 160px; }
.title { border: 0; background: none; font-size: 23px; font-weight: 660; letter-spacing: -0.01em; padding: 0; width: 100%; }
.title:focus { outline: none; }
.title::placeholder { color: color-mix(in srgb, var(--soft) 60%, transparent); }
.group { display: grid; grid-template-columns: 82px minmax(0, 1fr); gap: 10px 12px; }
.lab { color: var(--soft); line-height: 34px; }
.wrap { flex-wrap: wrap; }
.group .btn { height: 34px; }
.zone { width: 210px; }
.custom { margin-top: 10px; display: grid; gap: 10px; }
.rule { margin-top: 6px; }
.days { gap: 4px; }
.days button { height: 30px; padding: 0 10px; border-radius: 8px; box-shadow: inset 0 0 0 1px var(--line); font-weight: 550; color: var(--soft); transition: background 0.15s, color 0.15s; }
.days [aria-pressed='true'] { background: var(--mint); color: var(--navy); }
.tag { display: inline-flex; align-items: center; gap: 5px; height: 30px; padding: 0 6px 0 11px; border-radius: 8px; background: var(--sunk); box-shadow: inset 0 0 0 1px var(--line); }
.tag button { display: grid; place-items: center; width: 18px; height: 18px; border-radius: 5px; color: var(--soft); }
.tag button:hover { background: var(--hover); color: var(--ink); }
h3 { font-weight: 620; margin-bottom: 6px; }
.item { margin-bottom: 6px; }
.top { align-items: flex-start; }
input[type='checkbox'] { accent-color: var(--mint-ink); margin: 0; width: 15px; height: 15px; }
.more summary { font-weight: 620; padding: 4px 0; border-radius: 6px; }
.more .group { margin-top: 10px; }
footer { padding: 12px 22px; border-top: 1px solid var(--line); }
.problem { color: var(--coral); }
</style>
