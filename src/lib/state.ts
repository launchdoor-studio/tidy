import { DateTime } from 'luxon'
import { computed, reactive, ref, shallowRef, watch } from 'vue'
import { api, native, on } from './api'
import type { Calendar, Detail, EventData, Item, Notice, Pose, Scope, Settings, Status } from './types'

export type View = 'day' | 'week' | 'month' | 'agenda' | 'history'

const saved = (k: string) => { try { return localStorage.getItem(k) } catch { return null } }

export const state = reactive({
  ready: false,
  view: (saved('view') as View) || 'week',
  /** The date being looked at, as YYYY-MM-DD in the display timezone. */
  anchor: '',
  /** Which way the last navigation went, for the slide direction. */
  dir: 0,
  now: Date.now(),
  calendars: [] as Calendar[],
  kind: 'all' as 'all' | 'manual' | 'job',
  statuses: [] as Status[],
  selected: null as string | null,
  settings: null as Settings | null,
  palette: false,
  settingsOpen: false,
  historyEvent: null as { id: string; title: string } | null,
  editor: null as null | { detail?: Detail; draft?: Partial<Pick<EventData, 'title' | 'start' | 'duration' | 'all_day'>> & { kind?: 'manual' | 'job' }; files?: string[] },
})

export const items = shallowRef<Item[]>([])
/** What's on screen. Follows `state` once its data has arrived, so a view is drawn once, complete. */
export const page = shallowRef<{ view: View; anchor: string }>({ view: state.view, anchor: '' })
export const unscheduled = shallowRef<Item[]>([])
export const overdue = shallowRef<Item[]>([])
export const tz = computed(() => state.settings?.timezone ?? 'local')
export const today = computed(() => DateTime.fromMillis(state.now, { zone: tz.value }).toISODate()!)
export const colorOf = computed(() => new Map(state.calendars.map((c) => [c.id, c.color])))

watch(() => state.view, (v) => { try { localStorage.setItem('view', v) } catch { /* private mode */ } })

// ---- loading ----

export function rangeOf(view: View, anchor: string): [DateTime, DateTime] {
  const d = DateTime.fromISO(anchor, { zone: tz.value })
  if (view === 'day') return [d, d.plus({ days: 1 })]
  if (view === 'week') { const s = d.startOf('week'); return [s, s.plus({ days: 7 })] }
  if (view === 'month') { const s = d.startOf('month').startOf('week'); return [s, s.plus({ days: 42 })] }
  return [d, d.plus({ days: 30 })]
}

const cache = new Map<string, Item[]>()
let generation = 0

async function fetchRange(view: View, anchor: string) {
  const [a, b] = rangeOf(view, anchor)
  const key = `${a.toMillis()}-${b.toMillis()}`
  const hit = cache.get(key)
  if (hit) return hit
  const gen = generation
  const list = await api<Item[]>('items', { from: a.toUTC().toISO(), to: b.toUTC().toISO() })
  if (gen === generation) cache.set(key, list)
  return list
}

export function step(view: View, anchor: string, n: number) {
  const d = DateTime.fromISO(anchor, { zone: tz.value })
  const by = view === 'day' ? { days: n } : view === 'week' ? { weeks: n } : view === 'month' ? { months: n } : { days: 30 * n }
  return d.plus(by).toISODate()!
}

let loadId = 0
let ahead = 0
export async function load() {
  if (!state.settings) return
  const id = ++loadId
  if (state.view === 'history') { page.value = { view: 'history', anchor: state.anchor }; return }
  const { view, anchor } = state
  const list = await fetchRange(view, anchor)
  if (id !== loadId) return
  items.value = list
  if (page.value.view !== view || page.value.anchor !== anchor) page.value = { view, anchor }
  // Neighbours and the other views are ready before anyone asks for them.
  clearTimeout(ahead)
  ahead = window.setTimeout(() => {
    for (const n of [1, -1]) void fetchRange(view, step(view, anchor, n)).catch(() => {})
    for (const v of ['week', 'month', 'day', 'agenda'] as const) if (v !== view) void fetchRange(v, anchor).catch(() => {})
  }, 120)
}

async function loadSide() {
  const [u, o, c] = await Promise.all([api<Item[]>('unscheduled'), api<Item[]>('overdue'), api<Calendar[]>('calendars')])
  unscheduled.value = u
  overdue.value = o
  state.calendars = c
}

export const revision = ref(0)
/** While a drag is in flight, a refresh would pull elements out from under it. */
export const hold = ref(false)
let pending = false
let refreshing: Promise<void> | null = null

export async function refresh(): Promise<void> {
  if (hold.value) { pending = true; return }
  if (refreshing) { pending = true; return refreshing }
  refreshing = (async () => {
    do {
      pending = false
      generation++
      cache.clear()
      await Promise.all([load(), loadSide()])
      revision.value++
    } while (pending && !hold.value)
  })()
  try { await refreshing } finally { refreshing = null }
}

watch(hold, (h) => { if (!h && pending) void attempt(refresh) })

export async function loadSettings() {
  state.settings = await api<Settings>('settings')
}

watch(() => [state.view, state.anchor], () => { if (state.ready) void attempt(load) }, { flush: 'sync' })

export async function start() {
  await loadSettings()
  state.anchor = today.value
  await refresh()
  state.ready = true
  let day = today.value
  setInterval(() => {
    state.now = Date.now()
    if (today.value === day) return
    if (state.anchor === day) state.anchor = today.value
    day = today.value
  }, 10_000)
  // Statuses such as overdue depend on the clock, not only on data changes.
  setInterval(() => { if (!document.hidden) void attempt(refresh) }, 60_000)
  on('changed', () => void attempt(refresh))
  on<Notice>('notice', notify)
  on<string>('open-event', (r) => { state.settingsOpen = false; state.selected = r })
  on<string>('problem', (m) => toast({ title: 'The schedule hit a problem', body: m, pose: 'failed' }))
  on<Partial<Settings>>('settings', (s) => { if (state.settings) Object.assign(state.settings, s) })
  if (!native) setInterval(() => void attempt(refresh), 2000)
}

// ---- navigation ----

export function go(n: number) { state.dir = n; state.anchor = step(state.view, state.anchor, n) }
export function goTo(date: string, view?: View) {
  state.dir = Math.sign(Date.parse(date) - Date.parse(state.anchor))
  if (view) state.view = view
  state.anchor = date
}

export const shown = computed(() => {
  const hidden = new Set(state.calendars.filter((c) => c.hidden).map((c) => c.id))
  return (i: Item) => !hidden.has(i.calendar_id) && (state.kind === 'all' || i.kind === state.kind) && (!state.statuses.length || state.statuses.includes(i.status))
})
export const visible = computed(() => items.value.filter(shown.value))

// ---- messages ----

export interface Toast { id: number; title: string; body?: string; pose: Pose; notice?: Notice; undo?: () => void }
export const toasts = ref<Toast[]>([])
let toastId = 0
const timers = new Map<number, number>()

export function toast(t: Omit<Toast, 'id'>, ms = 5000) {
  const id = ++toastId
  toasts.value = [...toasts.value.slice(-2), { id, ...t }]
  timers.set(id, window.setTimeout(() => dismiss(id), ms))
}
export function dismiss(id: number) {
  clearTimeout(timers.get(id))
  timers.delete(id)
  toasts.value = toasts.value.filter((t) => t.id !== id)
}

export const POSES: Record<Notice['kind'], Pose> = { reminder: 'alert', job_ok: 'approve', job_failed: 'failed', missed: 'puzzled', done: 'celebrate' }
export const noticeTitle = (n: Notice) =>
  n.kind === 'job_failed' ? `${n.title} failed` : n.kind === 'missed' ? `${n.title} was missed` : n.kind === 'job_ok' ? `${n.title} finished` : n.title
let quietDone = 0

function notify(n: Notice) {
  // Completing something in this window already showed a message with Undo.
  if (n.kind === 'done' && Date.now() - quietDone < 3000) return
  toast({ title: noticeTitle(n), body: n.body, pose: POSES[n.kind], notice: n }, n.kind === 'reminder' ? 20_000 : 7000)
}

/** Runs an action and shows its error if it fails. */
export async function attempt<T>(fn: () => Promise<T>): Promise<T | undefined> {
  try {
    return await fn()
  } catch (e) {
    const body = e instanceof Error ? e.message : String(e)
    if (!toasts.value.some((t) => t.body === body)) toast({ title: "That didn't work", body, pose: 'failed' }, 8000)
    return undefined
  }
}

// ---- actions ----

export const scopeAsk = ref<null | { title: string; options: Scope[]; resolve: (s: Scope | null) => void }>(null)
export const askScope = (title: string, options: Scope[] = ['this', 'following', 'all']) =>
  new Promise<Scope | null>((resolve) => { scopeAsk.value = { title, options, resolve: (s) => { scopeAsk.value = null; resolve(s) } } })

export const confirmAsk = ref<null | { title: string; body: string; action: string; resolve: (ok: boolean) => void }>(null)
export const confirm = (title: string, body: string, action: string) =>
  new Promise<boolean>((resolve) => { confirmAsk.value = { title, body, action, resolve: (ok) => { confirmAsk.value = null; resolve(ok) } } })

function patchItem(r: string, change: Partial<Item>) {
  const f = (l: Item[]) => l.map((i) => (i.ref === r ? { ...i, ...change } : i))
  items.value = f(items.value)
  unscheduled.value = f(unscheduled.value)
}

export async function setStatus(i: Item, status: 'open' | 'done' | 'skipped') {
  await attempt(async () => {
    const before = i.status
    patchItem(i.ref, { status: status === 'open' ? 'upcoming' : status })
    if (status === 'done') quietDone = Date.now()
    try {
      await api('set_status', { id: i.event_id, key: i.occurrence, status })
    } catch (e) {
      patchItem(i.ref, { status: before })
      throw e
    }
    if (status !== 'open') toast({ title: status === 'done' ? `Done: ${i.title}` : `Skipped ${i.title}`, pose: status === 'done' ? 'celebrate' : 'approve', undo: () => void setStatus(i, 'open') })
    await refresh()
  })
}

/** Moves an item to an instant, or to a date for all-day events. */
export async function moveItem(i: Item, to: DateTime) {
  await attempt(async () => {
    const scope: Scope | null = i.repeat ? await askScope(`Move "${i.title}"`) : 'this'
    if (!scope) return
    if (i.start && i.end && !i.all_day) {
      const len = Date.parse(i.end) - Date.parse(i.start)
      patchItem(i.ref, { start: to.toUTC().toISO(), end: to.plus(len).toUTC().toISO() })
    }
    try {
      if (i.all_day) await api('move_day', { id: i.event_id, key: i.occurrence, date: to.toISODate(), scope })
      else await api('move', { id: i.event_id, key: i.occurrence, to: to.toUTC().toISO(), scope })
      // Occurrence keys shift when a whole series moves, so an open panel would point nowhere.
      if (state.selected === i.ref && scope !== 'this') state.selected = null
    } finally {
      await refresh()
    }
  })
}

export async function resizeItem(i: Item, duration: number) {
  await attempt(async () => {
    const scope = i.repeat ? await askScope(`Change how long "${i.title}" takes`, ['following', 'all']) : 'all'
    if (scope) await api('update', { id: i.event_id, patch: { duration }, scope, key: i.occurrence })
    await refresh()
  })
}

export async function unschedule(i: Item) {
  if (i.repeat) { toast({ title: "Repeating events can't be unscheduled", body: 'Turn off the repeat first.', pose: 'puzzled' }); return }
  await attempt(async () => { await api('update', { id: i.event_id, patch: { at: null }, scope: 'all' }); await refresh() })
}

export async function removeItem(i: Item) {
  await attempt(async () => {
    let scope: Scope | null = 'all'
    if (i.repeat) scope = await askScope(`Delete "${i.title}"`)
    else if (!(await confirm(`Delete "${i.title}"?`, 'Its files, history and logs go with it. This can\'t be undone.', 'Delete'))) scope = null
    if (!scope) return
    await api('delete', { id: i.event_id, key: i.occurrence, scope })
    state.selected = null
    toast({ title: `Deleted ${i.title}`, pose: 'approve' })
    await refresh()
  })
}

export async function snooze(i: Pick<Item, 'event_id' | 'occurrence' | 'title'>, until: DateTime) {
  await attempt(async () => {
    await api('snooze', { id: i.event_id, key: i.occurrence, until: until.toUTC().toISO() })
    toast({ title: `Snoozed ${i.title}`, body: `Until ${clock(until.setZone(tz.value))}`, pose: 'sleeping' })
    await refresh()
  })
}

/** Marks a missed or failed occurrence as run; anything else is an extra run. */
export async function runNow(i: Item) {
  const redo = ['missed', 'failed', 'interrupted'].includes(i.status)
  await attempt(async () => { await api('run_now', { id: i.event_id, at: redo ? i.start : null }); toast({ title: `Running ${i.title}`, pose: 'working' }, 3000) })
}

// ---- time text ----

const h12 = new Intl.DateTimeFormat(undefined, { hour: 'numeric' }).resolvedOptions().hour12
export const clock = (d: DateTime) => d.toFormat(h12 ? (d.minute ? 'h:mm a' : 'h a') : 'HH:mm').toLowerCase()
export const hourLabel = (h: number) => (h12 ? `${h % 12 || 12} ${h < 12 ? 'am' : 'pm'}` : `${String(h).padStart(2, '0')}:00`)
// Zone conversion is the costliest part of drawing a busy week, so remember it.
const instants = new Map<string, DateTime>()
watch(tz, () => instants.clear(), { flush: 'sync' })
export function at(iso: string): DateTime {
  const zone = tz.value
  let d = instants.get(iso)
  if (!d) {
    if (instants.size > 20_000) instants.clear()
    instants.set(iso, (d = DateTime.fromISO(iso, { zone })))
  }
  return d
}
export function dayName(d: DateTime) {
  const n = Math.round(d.startOf('day').diff(DateTime.fromISO(today.value, { zone: d.zoneName! }), 'days').days)
  return n === 0 ? 'Today' : n === 1 ? 'Tomorrow' : n === -1 ? 'Yesterday' : d.toFormat(d.hasSame(DateTime.now(), 'year') ? 'ccc d LLL' : 'ccc d LLL yyyy')
}
/** The day an item belongs to. All-day events keep their own date in every timezone. */
export const dayOf = (i: Item) => (i.all_day ? i.local!.slice(0, 10) : at(i.start!).toISODate()!)

export const STATUS_TEXT: Record<Status, string> = {
  unscheduled: 'No date', upcoming: 'Upcoming', snoozed: 'Snoozed', overdue: 'Overdue', done: 'Done', skipped: 'Skipped', paused: 'Paused',
  running: 'Running', succeeded: 'Finished', failed: 'Failed', missed: 'Missed', interrupted: 'Interrupted',
}
