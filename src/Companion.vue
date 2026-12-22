<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import { DateTime } from 'luxon'
import { computed, onMounted, ref, watch } from 'vue'
import Glyph from './components/Glyph.vue'
import Mascot from './components/Mascot.vue'
import { api, native, on } from './lib/api'
import { clock, colorOf, dayName, loadSettings, noticeTitle, POSES, state, tz } from './lib/state'
import type { Calendar, Item, Notice, Pose } from './lib/types'

const next = ref<Item[]>([])
const running = ref(false)
const notice = ref<Notice | null>(null)
const open = ref(false)
const pose = computed<Pose>(() => (notice.value ? POSES[notice.value.kind] : running.value ? 'working' : next.value.some((i) => dayName(when(i)) === 'Today') ? 'files' : 'sleeping'))
const when = (i: Item) => DateTime.fromISO(i.start!, { zone: tz.value })
let timer = 0

async function load() {
  const now = DateTime.now()
  const [l, c] = await Promise.all([api<Item[]>('items', { from: now.minus({ hours: 12 }).toUTC().toISO(), to: now.plus({ days: 7 }).toUTC().toISO() }), api<Calendar[]>('calendars')])
  state.calendars = c
  running.value = l.some((i) => i.status === 'running')
  next.value = l.filter((i) => ['upcoming', 'snoozed', 'overdue'].includes(i.status)).slice(0, 3)
}
const safe = () => void load().catch(() => {})
onMounted(async () => {
  await loadSettings()
  safe()
  setInterval(() => { state.now = Date.now(); safe() }, 60_000)
  on('changed', safe)
  on<Notice>('notice', (n) => {
    notice.value = n
    open.value = true
    clearTimeout(timer)
    timer = window.setTimeout(shut, n.kind === 'reminder' ? 30_000 : 8000)
  })
})
function shut() { open.value = false; setTimeout(() => { if (!open.value) notice.value = null }, 200) }
watch(open, (o) => { if (o) void api('size_companion', { w: 316, h: 300 }) })
// Shrink only once the bubble has gone, or it would be clipped mid-animation.
const shrunk = () => { if (!open.value) void api('size_companion', { w: 148, h: 148 }) }

function down(e: PointerEvent) {
  const [x, y] = [e.screenX, e.screenY]
  const move = (m: PointerEvent) => { if (Math.hypot(m.screenX - x, m.screenY - y) > 4) { stop(); if (native) void getCurrentWindow().startDragging() } }
  const up = () => { stop(); if (open.value) shut(); else open.value = true }
  const stop = () => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up) }
  window.addEventListener('pointermove', move)
  window.addEventListener('pointerup', up)
}
const show = (r: string | null) => { shut(); void api('open_main', { ref: r }) }
const refOf = (n: Notice) => (n.event_id && n.occurrence && n.occurrence !== 'once' ? `${n.event_id}@${n.occurrence}` : n.event_id)
async function act(kind: 'done' | 'snooze') {
  const n = notice.value!
  if (kind === 'done') await api('set_status', { id: n.event_id, key: n.occurrence, status: 'done' })
  else await api('snooze', { id: n.event_id, key: n.occurrence, until: DateTime.now().plus({ minutes: 10 }).toUTC().toISO() })
  if (kind === 'snooze') shut()
}
</script>

<template>
  <div class="comp">
    <Transition name="bubble" @after-leave="shrunk">
      <div v-if="open" class="bubble">
        <template v-if="notice">
          <b>{{ noticeTitle(notice) }}</b><p class="soft">{{ notice.body }}</p>
          <div class="row acts"><template v-if="notice.kind === 'reminder' && notice.event_id"><button @click="act('done')">Done</button><button @click="act('snooze')">Snooze 10 min</button></template><button v-if="notice.kind !== 'done'" @click="show(refOf(notice))">Open</button></div>
        </template>
        <template v-else>
          <b>{{ next.length ? 'Coming up' : 'Nothing in the next 7 days' }}</b>
          <button v-for="i in next" :key="i.ref" class="item" :style="{ '--c': colorOf.get(i.calendar_id) }" @click="show(i.ref)"><Glyph :item="i" still /><span class="grow cut">{{ i.title }}</span><time class="soft">{{ dayName(when(i)) === 'Today' ? (i.all_day ? 'Today' : clock(when(i))) : dayName(when(i)).split(' ')[0] }}</time></button>
          <div class="row acts"><button @click="show(null)">Open Tidy</button></div>
        </template>
      </div>
    </Transition>
    <button class="pet" aria-label="Show what's coming up" @pointerdown.left="down" @keydown.enter="open = !open"><Mascot :pose="pose" :size="136" sticker /></button>
  </div>
</template>

<style scoped>
.comp { position: fixed; inset: 0; overflow: hidden; }
.pet { position: absolute; right: 6px; bottom: 6px; transition: transform 0.3s var(--spring); }
.pet:hover { transform: scale(1.04); }
.pet:active { transform: scale(0.96); }
.bubble { position: absolute; right: 12px; bottom: 146px; width: 284px; padding: 12px 14px; border-radius: 16px 16px 5px 16px; background: var(--raised); box-shadow: 0 0 0 1.75px var(--navy), 0 6px 16px -4px #0b173655; transform-origin: 85% 100%; }
[data-theme='dark'] .bubble { box-shadow: 0 0 0 1.75px #fff, 0 6px 16px -4px #000a; }
.item { display: flex; align-items: center; gap: 8px; width: 100%; height: 28px; }
.item:hover .cut { text-decoration: underline; text-underline-offset: 3px; }
.acts { gap: 14px; margin-top: 5px; }
.acts button { color: var(--mint-ink); font-weight: 600; }
.bubble-enter-active { transition: transform 0.45s var(--bounce), opacity 0.1s; }
.bubble-leave-active { transition: transform 0.12s ease-in, opacity 0.12s; }
.bubble-enter-from, .bubble-leave-to { opacity: 0; transform: scale(0.7); }
</style>
