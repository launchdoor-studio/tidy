<script setup lang="ts">
import { DateTime } from 'luxon'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { drag, register, type Target } from '../lib/drag'
import { bundle, layoutDay } from '../lib/layout'
import { at, clock, dayOf, goTo, hourLabel, items as loaded, resizeItem, state, today, tz, visible } from '../lib/state'
import type { Item, Pose } from '../lib/types'
import Bundle from './Bundle.vue'
import Chip from './Chip.vue'
import Mascot from './Mascot.vue'

const p = defineProps<{ days: string[] }>()
const scroller = ref<HTMLElement>()
const grid = ref<HTMLElement>()
const top = ref<HTMLElement>()
const HOUR = 56
// The hours in view come first; the rest of a busy week follows a frame later.
const settled = ref(false)
onMounted(() => requestAnimationFrame(() => requestAnimationFrame(() => { settled.value = true })))
const near = (b: { top: number; bottom: number }) => settled.value || (b.bottom > first - 30 && b.top < first + 780)
const zones = computed(() => state.settings?.zones ?? [])
const minuteOf = (iso: string) => { const d = at(iso); return d.hour * 60 + d.minute }

const cols = computed(() => p.days.map((day) => {
  const d = DateTime.fromISO(day, { zone: tz.value })
  const [a, b] = [d.toMillis(), d.plus({ days: 1 }).toMillis()]
  const mine = visible.value.filter((i) => (i.all_day ? i.local!.slice(0, 10) <= day && allDayEnd(i) > day : Date.parse(i.start!) < b && Math.max(Date.parse(i.end!), Date.parse(i.start!) + 1) > a))
  // A run that spills over midnight belongs to the day it started.
  const { single, bundles } = bundle(mine.filter((i) => i.all_day || Date.parse(i.start!) >= a))
  const packed = new Set(bundles.map((x) => x.item.event_id))
  single.push(...mine.filter((i) => !i.all_day && Date.parse(i.start!) < a && !packed.has(i.event_id)))
  const timed = single.filter((i) => !i.all_day).map((item) => {
    const from = Date.parse(item.start!) < a ? 0 : minuteOf(item.start!)
    const to = Date.parse(item.end!) >= b ? 1440 : minuteOf(item.end!)
    // Short blocks still need room for a line of text.
    return { item, from: Math.min(from, 1416), to: Math.min(1440, Math.max(to, from + 24)) }
  })
  return { day, d, blocks: layoutDay(timed), allDay: single.filter((i) => i.all_day), bundles }
}))
function allDayEnd(i: Item) {
  const days = Math.max(1, Math.round((Date.parse(i.end!) - Date.parse(i.start!)) / 86_400_000))
  return DateTime.fromISO(i.local!.slice(0, 10)).plus({ days }).toISODate()!
}

const opening = () => (p.days.includes(today.value) ? Math.max(0, now.value.min - 150) : 450)
const now = computed(() => { const d = DateTime.fromMillis(state.now, { zone: tz.value }); return { min: d.hour * 60 + d.minute, text: clock(d) } })
const first = opening()
const hasToday = computed(() => p.days.includes(today.value))
/** The raccoon on the now line acts out what today looks like. */
const pose = computed<Pose>(() => {
  const l = loaded.value.filter((i) => dayOf(i) === today.value)
  if (l.some((i) => i.status === 'running')) return 'working'
  if (l.some((i) => i.status === 'failed')) return 'failed'
  if (l.some((i) => i.status === 'overdue')) return 'alert'
  if (l.some((i) => ['upcoming', 'snoozed'].includes(i.status))) return 'files'
  return l.some((i) => i.status === 'done' || i.status === 'succeeded') ? 'approve' : 'sleeping'
})

// ---- dropping ----

const minuteAt = (y: number) => ((y - grid.value!.getBoundingClientRect().top) / HOUR) * 60
const ghostRect = () => document.querySelector('[data-ghost]')?.getBoundingClientRect() ?? null
function column(x: number, el: HTMLElement) {
  const b = el.getBoundingClientRect()
  const i = Math.floor(((x - b.left) / b.width) * p.days.length)
  return i >= 0 && i < p.days.length && x >= b.left ? i : -1
}
let off = () => {}
onMounted(() => {
  scroller.value!.scrollTop = first / 60 * HOUR
  off = register({
    scroller: () => scroller.value ?? null,
    locate({ x, y, top: cardTop }, item): Target | null {
      if (!grid.value || !top.value) return null
      if (item.all_day) {
        const b = top.value.getBoundingClientRect()
        const i = y > b.top - 60 && y < b.bottom + 200 ? column(x, top.value) : -1
        return i < 0 ? null : { key: `a${i}`, start: DateTime.fromISO(p.days[i]!, { zone: tz.value }), rect: ghostRect }
      }
      const b = scroller.value!.getBoundingClientRect()
      const i = y < b.top || y > b.bottom ? -1 : column(x, grid.value)
      if (i < 0) return null
      const m = Math.max(0, Math.min(1425, Math.round(minuteAt(item.start ? cardTop : y - 10) / 15) * 15))
      return { key: `${i}:${m}`, start: DateTime.fromISO(p.days[i]!, { zone: tz.value }).set({ hour: Math.floor(m / 60), minute: m % 60 }), rect: ghostRect }
    },
  })
})
onUnmounted(() => off())

const ghost = computed(() => {
  const d = drag.value
  if (!d?.target?.start) return null
  const s = d.target.start
  const len = d.item.start && d.item.end ? (Date.parse(d.item.end) - Date.parse(d.item.start)) / 60000 : 30
  return { day: s.toISODate(), min: s.hour * 60 + s.minute, len: Math.max(24, len), allDay: d.item.all_day, text: `${clock(s)}` }
})

// ---- drawing a new event ----

const draw = ref<{ day: number; a: number; b: number } | null>(null)
function startDraw(e: PointerEvent) {
  if (e.button !== 0 || e.target instanceof Element && e.target.closest('.chip')) return
  if (state.selected) { state.selected = null; return }
  const day = column(e.clientX, grid.value!)
  const a = Math.floor(minuteAt(e.clientY) / 15) * 15
  let dragged = false
  const [y0, id] = [e.clientY, e.pointerId]
  const move = (m: PointerEvent) => {
    if (m.pointerId !== id) return
    dragged ||= Math.abs(m.clientY - y0) > 5
    if (!dragged) return
    const c = Math.round(minuteAt(m.clientY) / 15) * 15
    draw.value = { day, a: Math.max(0, Math.min(a, c)), b: Math.min(1440, Math.max(a + 15, c)) }
  }
  const end = (u: PointerEvent) => {
    window.removeEventListener('pointermove', move)
    window.removeEventListener('pointerup', end)
    window.removeEventListener('pointercancel', end)
    if (u.type === 'pointerup') {
      const s = draw.value ?? { day, a, b: a + 30 }
      const at = DateTime.fromISO(p.days[day]!, { zone: tz.value }).set({ hour: Math.floor(s.a / 60), minute: s.a % 60 })
      state.editor = { draft: { start: at.toFormat("yyyy-MM-dd'T'HH:mm:ss"), duration: s.b - s.a } }
    }
    draw.value = null
  }
  window.addEventListener('pointermove', move)
  window.addEventListener('pointerup', end)
  window.addEventListener('pointercancel', end)
}

const stretch = ref<{ ref: string; to: number } | null>(null)
function startStretch(e: PointerEvent, i: Item, from: number) {
  if (e.button !== 0) return
  const move = (m: PointerEvent) => { stretch.value = { ref: i.ref, to: Math.max(from + 15, Math.min(1440, Math.round(minuteAt(m.clientY) / 15) * 15)) } }
  const end = async () => {
    window.removeEventListener('pointermove', move)
    window.removeEventListener('pointerup', end)
    const s = stretch.value
    if (s) await resizeItem(i, s.to - from)
    stretch.value = null
  }
  window.addEventListener('pointermove', move)
  window.addEventListener('pointerup', end)
}
const px = (m: number) => `${(m / 60) * HOUR}px`
const zoneHour = (z: string, h: number) => DateTime.fromISO(p.days[0]!, { zone: tz.value }).set({ hour: h }).setZone(z)
const zoneName = (z: string) => z.split('/').at(-1)!.replaceAll('_', ' ')
</script>

<template>
  <div class="timegrid" :style="{ '--n': days.length, '--z': zones.length }">
    <div class="head">
      <div class="gutter names"><span v-for="z in zones" :key="z" class="cut" :title="z">{{ zoneName(z) }}</span><span v-if="zones.length" class="cut">{{ zoneName(tz) }}</span></div>
      <div class="days">
        <button v-for="c in cols" :key="c.day" class="dayname" :class="{ today: c.day === today }" @click="goTo(c.day, 'day')">
          <span class="soft">{{ c.d.toFormat(days.length === 1 ? 'cccc' : 'ccc') }}</span> <b class="num">{{ c.d.day }}</b>
        </button>
      </div>
    </div>
    <div class="head allday">
      <div class="gutter" />
      <div ref="top" class="days">
        <div v-for="c in cols" :key="c.day" class="tops">
          <Chip v-for="i in c.allDay" :key="i.ref" :item="i" mode="line" />
          <Bundle v-for="b in c.bundles" :key="b.item.event_id" :bundle="b" />
          <div v-if="ghost?.allDay && ghost.day === c.day" class="ghost line" data-ghost />
        </div>
      </div>
    </div>
    <div ref="scroller" class="scroller">
      <div class="inner">
        <div class="gutter hours" aria-hidden="true">
          <div v-for="h in 23" :key="h" class="hour" :class="{ hide: hasToday && Math.abs(h * 60 - now.min) < 48 }" :style="{ top: px(h * 60) }">
            <time v-for="z in zones" :key="z">{{ clock(zoneHour(z, h)) }}</time><time>{{ hourLabel(h) }}</time>
          </div>
          <div v-if="hasToday" class="nowtag" :style="{ transform: `translateY(${px(now.min)})` }"><Mascot :pose="pose" :size="46" still /><time>{{ now.text }}</time></div>
        </div>
        <div ref="grid" class="days cols" @pointerdown="startDraw">
          <div v-for="(c, n) in cols" :key="c.day" class="col" :class="{ past: c.day < today, today: c.day === today }">
            <div v-if="c.day === today" class="shade" :style="{ height: px(now.min) }" />
            <div
              v-for="b in c.blocks.filter(near)" :key="b.item.ref" v-memo="[b, stretch?.ref === b.item.ref && stretch.to]" class="slot"
              :style="{ top: px(b.top), height: `calc(${px((stretch?.ref === b.item.ref ? stretch.to : b.bottom) - b.top)} - 2px)`, left: `${(b.col / b.cols) * 100}%`, width: `calc(${(b.span / b.cols) * 100}% - 3px)` }"
            >
              <Chip :item="b.item" mode="block" :short="b.bottom - b.top < 38" />
              <div v-if="b.bottom < 1440" class="handle" @pointerdown.stop="startStretch($event, b.item, b.top)" />
            </div>
            <div v-if="ghost && !ghost.allDay && ghost.day === c.day" class="ghost" data-ghost :style="{ top: px(ghost.min), height: px(ghost.len) }"><time>{{ ghost.text }}</time></div>
            <div v-if="draw?.day === n" class="ghost" :style="{ top: px(draw.a), height: px(draw.b - draw.a) }"><time>{{ hourLabel(Math.floor(draw.a / 60)).replace(/00|(?= )/, (m) => m === '00' ? String(draw!.a % 60).padStart(2, '0') : draw!.a % 60 ? `:${draw!.a % 60}` : '') }}</time></div>
            <div v-if="c.day === today" class="nowline" :style="{ transform: `translateY(${px(now.min)})` }" />
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.timegrid { display: flex; flex-direction: column; height: 100%; --gut: calc(64px + var(--z) * 54px); }
.head { display: flex; flex: none; padding-right: 10px; }
.gutter { width: var(--gut); flex: none; }
.names { display: flex; align-items: end; justify-content: flex-end; gap: 6px; padding: 0 10px 6px 0; font-size: 11px; color: var(--soft); }
.names span { width: 48px; text-align: right; }
.days { flex: 1; min-width: 0; display: grid; grid-template-columns: repeat(var(--n), minmax(0, 1fr)); }
.dayname { padding: 4px 0 8px 8px; font-size: 14px; }
.dayname b { font-weight: 650; font-size: 17px; margin-left: 2px; padding: 1px 7px; border-radius: 9px; }
.dayname:hover b { background: var(--hover); }
.dayname.today b { background: var(--mint); color: var(--navy); }
.allday { border-bottom: 1px solid var(--line); min-height: 6px; max-height: 118px; overflow: hidden auto; }
.tops { padding: 0 3px 4px 1px; display: flex; flex-direction: column; gap: 2px; min-width: 0; }
.scroller { flex: 1; min-height: 0; overflow: hidden scroll; overscroll-behavior: contain; }
.inner { display: flex; height: 1344px; position: relative; }
.hours { position: relative; }
.hour { position: absolute; right: 10px; display: flex; gap: 6px; transform: translateY(-50%); font-size: 11.5px; color: var(--soft); }
.hour time { width: 48px; text-align: right; }
.hour.hide time:last-child { visibility: hidden; }
.nowtag { position: absolute; right: 6px; top: 0; z-index: 3; width: 52px; display: grid; justify-items: center; margin-top: -45px; transition: transform 0.6s var(--spring); }
.nowtag time { margin-top: 1px; font-size: 11.5px; font-weight: 650; color: var(--coral); white-space: nowrap; }
.cols { background: repeating-linear-gradient(to bottom, transparent 0 55px, var(--line) 55px 56px); touch-action: pan-y; }
.col { position: relative; border-left: 1px solid var(--line); min-width: 0; }
.col.past, .shade { background: color-mix(in srgb, var(--canvas) 38%, transparent); }
.shade { position: absolute; inset: 0 0 auto; pointer-events: none; }
.slot { position: absolute; contain: layout; }
.slot .chip { height: 100%; }
.handle { position: absolute; inset: auto 6px 0; height: 7px; cursor: ns-resize; }
.handle::after { content: ''; position: absolute; left: 50%; bottom: 2px; width: 18px; height: 3px; margin-left: -9px; border-radius: 3px; background: var(--soft); opacity: 0; transition: opacity 0.12s; }
.slot:hover .handle::after { opacity: 0.5; }
.ghost { position: absolute; left: 0; right: 3px; border-radius: 8px; pointer-events: none; z-index: 2; background: color-mix(in srgb, var(--mint) 35%, transparent); box-shadow: inset 0 0 0 1.75px var(--mint-ink); padding: 3px 8px; font-size: 12px; font-weight: 600; color: var(--mint-ink); }
.ghost.line { position: static; height: 22px; }
.nowline { position: absolute; left: -1px; right: 0; top: 0; height: 2px; margin-top: -1px; background: var(--coral); z-index: 1; pointer-events: none; transition: transform 0.6s var(--spring); }
</style>
