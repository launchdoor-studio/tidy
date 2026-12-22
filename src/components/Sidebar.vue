<script setup lang="ts">
import { CalendarDays, Ellipsis, Eye, EyeOff, History, Plus, Settings, Trash2 } from '@lucide/vue'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { api } from '../lib/api'
import { beginDrag, drag, register } from '../lib/drag'
import { attempt, colorOf, confirm, goTo, moveItem, overdue, rangeOf, refresh, shown, state, unscheduled } from '../lib/state'
import type { Calendar, Item } from '../lib/types'
import AgendaRow from './AgendaRow.vue'
import Glyph from './Glyph.vue'
import MiniMonth from './MiniMonth.vue'
import Pop from './Pop.vue'

const PALETTE = ['#3E7BD6', '#2FA874', '#8A6FD1', '#E0795A', '#C99317', '#2C9DB5', '#C9568D', '#69738F']
const range = computed(() => (state.view === 'history' ? [] : rangeOf(state.view, state.anchor).map((d) => d.toISODate()!)))
const open = computed(() => unscheduled.value.filter((i) => shown.value(i) && i.status !== 'done' && i.status !== 'skipped'))
const late = computed(() => overdue.value.filter(shown.value))
const adding = ref<string | null>(null)
const renaming = ref<string | null>(null)
const tray = ref<HTMLElement>()

async function add() {
  const name = adding.value?.trim()
  adding.value = null
  if (name) await attempt(async () => { await api('add_calendar', { name, color: null }); await refresh() })
}
const update = (c: Calendar, change: Partial<Calendar>) => attempt(async () => { Object.assign(c, change); try { await api('update_calendar', { id: c.id, ...change }) } finally { await refresh() } })
function rename(c: Calendar, e: Event) {
  const name = (e.target as HTMLInputElement).value.trim()
  renaming.value = null
  if (name && name !== c.name) void update(c, { name })
}
async function remove(c: Calendar) {
  if (await confirm(`Delete "${c.name}"?`, 'Every event in it is deleted too, with its files and history. This can\'t be undone.', 'Delete calendar'))
    await attempt(async () => { await api('delete_calendar', { id: c.id }); await refresh() })
}
const down = (e: PointerEvent, i: Item) => beginDrag(e, i, e.currentTarget as HTMLElement, (t) => { if (t.start) void moveItem(i, t.start) })

let off = () => {}
onMounted(() => {
  off = register({
    locate({ x, y }, item) {
      const b = tray.value?.getBoundingClientRect()
      if (!b || !item.start || x > b.right || x < b.left || y < b.top || y > b.bottom) return null
      return { key: 'tray', start: null, rect: () => new DOMRect(b.left + 8, b.top + 30, b.width - 16, 28) }
    },
  })
})
onUnmounted(() => off())
</script>

<template>
  <nav class="side" aria-label="Sidebar">
    <div class="brand" data-tauri-drag-region><img src="/mascot/logo.webp" alt="" width="30" height="30" draggable="false" /><b>Tidy</b></div>
    <div class="body">
      <MiniMonth :model-value="state.anchor" :from="range[0]" :to="range[1]" @update:model-value="goTo($event, state.view === 'history' ? 'day' : undefined)" />

      <section>
        <h2>Calendars<button class="icon" aria-label="New calendar" title="New calendar" @click="adding = ''"><Plus /></button></h2>
        <div v-for="c in state.calendars" :key="c.id" class="cal" :class="{ hidden: c.hidden }" :style="{ '--c': c.color }">
          <input v-if="renaming === c.id" class="field" :value="c.name" aria-label="Calendar name" autofocus @blur="rename(c, $event)" @keydown.enter="($event.target as HTMLInputElement).blur()" @keydown.esc.stop="renaming = null" />
          <template v-else>
            <button class="name grow" :aria-pressed="!c.hidden" :title="c.hidden ? 'Show' : 'Hide'" @click="update(c, { hidden: !c.hidden })" @dblclick="renaming = c.id"><i /><span class="cut">{{ c.name }}</span></button>
            <Pop :label="`${c.name} options`" :width="190">
              <template #trigger="{ attrs, open: o }"><button class="icon opts" :class="{ on: o }" v-bind="attrs"><Ellipsis /></button></template>
              <template #default="{ close }">
                <div class="swatches"><button v-for="p in PALETTE" :key="p" :style="{ background: p }" :class="{ on: p === c.color }" :aria-label="`Colour ${p}`" @click="update(c, { color: p })" /></div>
                <button class="opt" @click="close(); renaming = c.id">Rename</button>
                <button class="opt" @click="close(); update(c, { hidden: !c.hidden })"><component :is="c.hidden ? Eye : EyeOff" />{{ c.hidden ? 'Show' : 'Hide' }}</button>
                <button v-if="state.calendars.length > 1" class="opt" @click="close(); remove(c)"><Trash2 />Delete</button>
              </template>
            </Pop>
          </template>
        </div>
        <input v-if="adding !== null" v-model="adding" class="field" placeholder="Calendar name" aria-label="Calendar name" autofocus @blur="add" @keydown.enter="add" @keydown.esc.stop="adding = null" />
      </section>

      <section v-if="late.length">
        <h2 class="late">Overdue <span class="num">{{ late.length }}</span></h2>
        <div class="compact"><AgendaRow v-for="i in late.slice(0, 4)" :key="i.ref" :item="i" /></div>
        <button v-if="late.length > 4" class="soft more" @click="goTo(new Date().toISOString().slice(0, 10), 'agenda')">{{ late.length - 4 }} more</button>
      </section>

      <section ref="tray" class="tray" :class="{ target: drag?.target?.key === 'tray' }">
        <h2>No date<button class="icon" aria-label="New task without a date" title="New task without a date" @click="state.editor = { draft: {} }"><Plus /></button></h2>
        <TransitionGroup name="list" tag="div">
          <div
            v-for="i in open" :key="i.ref" class="loose" :class="{ on: state.selected === i.ref, gone: drag?.item.ref === i.ref }" :style="{ '--c': colorOf.get(i.calendar_id) }" role="button" tabindex="0"
            @pointerdown="down($event, i)" @click="state.selected = i.ref" @keydown.enter.self="state.selected = i.ref"
          ><Glyph :item="i" /><span class="cut">{{ i.title }}</span></div>
        </TransitionGroup>
        <p v-if="!open.length" class="soft hint">Drag something here to take it off the calendar.</p>
      </section>
    </div>
    <div class="foot">
      <button class="link" :class="{ on: state.view !== 'history' }" @click="state.view === 'history' && (state.view = 'week')"><CalendarDays />Calendar</button>
      <button class="link" :class="{ on: state.view === 'history' }" @click="state.view = 'history'"><History />History</button>
      <button class="icon" aria-label="Settings" title="Settings" @click="state.settingsOpen = true"><Settings /></button>
    </div>
  </nav>
</template>

<style scoped>
.side { width: 248px; flex: none; display: flex; flex-direction: column; min-height: 0; }
.brand { height: 56px; display: flex; align-items: center; gap: 8px; padding: 0 16px; font-size: 16px; }
.brand b { font-weight: 680; pointer-events: none; }
.brand img { pointer-events: none; }
.body { flex: 1; overflow: hidden auto; padding: 4px 12px 16px; }
section { margin-top: 18px; position: relative; }
h2 { display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 2px 0 7px; font-weight: 620; }
h2 .icon { margin-left: auto; width: 26px; height: 26px; }
.late { color: var(--coral); }
.cal { display: flex; align-items: center; height: 30px; border-radius: 8px; padding-left: 7px; }
.cal:hover { background: var(--hover); }
.name { display: flex; align-items: center; gap: 9px; height: 100%; }
.name i { width: 13px; height: 13px; border-radius: 5px; background: var(--c); flex: none; transition: background 0.15s, box-shadow 0.15s; box-shadow: inset 0 0 0 2px var(--c); }
.hidden .name i { background: transparent; }
.hidden .name span { color: var(--soft); }
.opts { opacity: 0; width: 26px; height: 26px; }
.cal:hover .opts, .opts:focus-visible, .opts.on { opacity: 1; }
.swatches { display: grid; grid-template-columns: repeat(4, 1fr); gap: 7px; padding: 7px; justify-items: center; }
.swatches button { width: 24px; height: 24px; border-radius: 8px; transition: transform 0.25s var(--spring); }
.swatches button:hover { transform: scale(1.12); }
.swatches .on { box-shadow: 0 0 0 2px var(--raised), 0 0 0 4px var(--soft); }
.compact :deep(.arow) { height: 30px; padding: 0 7px; gap: 9px; }
.compact :deep(time), .compact :deep(.cal), .compact :deep(.status), .compact :deep(.soft) { display: none; }
.more { padding: 4px 7px; }
.tray { border-radius: 10px; min-height: 90px; transition: background 0.15s; }
.tray.target { background: color-mix(in srgb, var(--mint) 28%, transparent); }
.loose { display: flex; align-items: center; gap: 9px; height: 30px; padding: 0 7px; border-radius: 8px; touch-action: none; width: 100%; font-weight: 520; transition: background 0.12s, opacity 0.12s; }
.loose:hover, .loose.on { background: var(--hover); }
.gone { opacity: 0.3; }
.hint { padding: 0 7px; }
.foot { display: flex; align-items: center; gap: 2px; padding: 8px 12px 12px; }
.link { flex: 1; display: flex; align-items: center; gap: 7px; height: 30px; padding: 0 8px; border-radius: 8px; font-weight: 550; color: var(--soft); transition: color 0.12s, background 0.12s; }
.link:hover { background: var(--hover); }
.link.on { color: var(--ink); }
.link svg { width: 16px; }
</style>
