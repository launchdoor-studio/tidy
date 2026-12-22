<script setup lang="ts">
import { DateTime } from 'luxon'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { drag, register } from '../lib/drag'
import { bundle } from '../lib/layout'
import { at, dayOf, goTo, page, rangeOf, state, today, tz, visible } from '../lib/state'
import type { Item } from '../lib/types'
import Bundle from './Bundle.vue'
import Chip from './Chip.vue'

const grid = ref<HTMLElement>()
const fit = ref(4)
const month = Number(page.value.anchor.slice(5, 7))
const first = rangeOf('month', page.value.anchor)[0]
const days = Array.from({ length: 42 }, (_, i) => first.plus({ days: i }))

const byDay = computed(() => {
  const m = new Map<string, Item[]>()
  for (const i of visible.value) { const d = dayOf(i); const l = m.get(d); if (l) l.push(i); else m.set(d, [i]) }
  return m
})
const cells = computed(() => days.map((d) => {
  const iso = d.toISODate()!
  const { single, bundles } = bundle(byDay.value.get(iso) ?? [], 8)
  single.sort((a, b) => Number(b.all_day) - Number(a.all_day))
  const total = single.length + bundles.length
  const room = total > fit.value ? fit.value - 1 : total
  const b = bundles.slice(0, Math.max(0, room))
  return { d, iso, bundles: b, single: single.slice(0, Math.max(0, room - b.length)), more: total - Math.max(0, room) }
}))

let ro: ResizeObserver
let off = () => {}
const cellAt = (x: number, y: number) => {
  const b = grid.value!.getBoundingClientRect()
  const [c, r] = [Math.floor(((x - b.left) / b.width) * 7), Math.floor(((y - b.top) / b.height) * 6)]
  return c < 0 || c > 6 || r < 0 || r > 5 ? -1 : r * 7 + c
}
onMounted(() => {
  ro = new ResizeObserver(() => { fit.value = Math.max(1, Math.floor((grid.value!.clientHeight / 6 - 34) / 24)) })
  ro.observe(grid.value!)
  off = register({
    locate({ x, y }, item) {
      const n = grid.value ? cellAt(x, y) : -1
      if (n < 0) return null
      const t = item.start && !item.all_day ? at(item.start) : null
      const iso = days[n]!.toISODate()!
      return {
        key: `m${n}`, rect: () => document.querySelector('[data-ghost]')?.getBoundingClientRect() ?? null,
        start: DateTime.fromISO(iso, { zone: tz.value }).set(item.all_day ? {} : { hour: t?.hour ?? 9, minute: t?.minute ?? 0 }),
      }
    },
  })
})
onUnmounted(() => { ro.disconnect(); off() })
const target = computed(() => drag.value?.target?.start?.toISODate())
function create(iso: string) {
  if (state.selected) { state.selected = null; return }
  state.editor = { draft: { start: `${iso}T09:00:00`, duration: 30 } }
}
</script>

<template>
  <div class="month">
    <div class="names"><span v-for="d in days.slice(0, 7)" :key="d.weekday">{{ d.toFormat('ccc') }}</span></div>
    <div ref="grid" class="cells">
      <div v-for="c in cells" :key="c.iso" v-memo="[c, target === c.iso, today]" class="cell" :class="{ out: c.d.month !== month, today: c.iso === today, target: target === c.iso }" @click="create(c.iso)">
        <button class="num day" :aria-label="c.d.toFormat('cccc d LLLL')" @click.stop="goTo(c.iso, 'day')">{{ c.d.day === 1 ? c.d.toFormat('d LLL') : c.d.day }}</button>
        <Bundle v-for="b in c.bundles" :key="b.item.event_id" :bundle="b" />
        <Chip v-for="i in c.single" :key="i.ref" :item="i" mode="line" />
        <button v-if="c.more > 0" class="more" @click.stop="goTo(c.iso, 'day')">{{ c.more }} more</button>
        <div v-if="target === c.iso" class="ghost" data-ghost />
      </div>
    </div>
  </div>
</template>

<style scoped>
.month { height: 100%; display: flex; flex-direction: column; }
.names { display: grid; grid-template-columns: repeat(7, 1fr); color: var(--soft); padding-bottom: 6px; }
.names span { padding-left: 12px; }
.cells { flex: 1; min-height: 0; display: grid; grid-template: repeat(6, minmax(0, 1fr)) / repeat(7, minmax(0, 1fr)); border-top: 1px solid var(--line); }
.cell { position: relative; padding: 4px; border: solid var(--line); border-width: 0 0 1px 1px; min-width: 0; overflow: hidden; display: flex; flex-direction: column; gap: 2px; contain: layout paint; transition: background 0.12s; }
.cell:nth-child(7n + 1) { border-left: 0; }
.cell.out { background: color-mix(in srgb, var(--canvas) 38%, transparent); }
.cell.out .day { color: var(--soft); }
.cell.target { background: color-mix(in srgb, var(--mint) 22%, transparent); }
.day { align-self: flex-start; min-width: 24px; height: 24px; padding: 0 7px; line-height: 24px; text-align: center; border-radius: 8px; font-weight: 570; flex: none; }
.day:hover { background: var(--hover); }
.today .day { background: var(--mint); color: var(--navy); }
.more { font-size: 12px; color: var(--soft); padding: 1px 6px; border-radius: 6px; }
.more:hover { background: var(--hover); color: var(--ink); }
.ghost { position: absolute; left: 4px; right: 4px; bottom: 4px; height: 22px; border-radius: 6px; box-shadow: inset 0 0 0 1.75px var(--mint-ink); pointer-events: none; }
</style>
