<script setup lang="ts">
import { DateTime } from 'luxon'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { bundle } from '../lib/layout'
import { dayName, dayOf, overdue, page, shown, state, today, tz, visible } from '../lib/state'
import type { Item } from '../lib/types'
import AgendaRow from './AgendaRow.vue'
import Mascot from './Mascot.vue'

const late = computed(() => (page.value.anchor === today.value ? overdue.value.filter((i) => shown.value(i) && dayOf(i) < today.value) : []))
const groups = computed(() => {
  const m = new Map<string, Item[]>()
  for (const i of visible.value) { const d = dayOf(i) < page.value.anchor ? page.value.anchor : dayOf(i); const l = m.get(d); if (l) l.push(i); else m.set(d, [i]) }
  return [...m].sort(([a], [b]) => (a < b ? -1 : 1)).map(([day, l]) => ({ day, d: DateTime.fromISO(day, { zone: tz.value }), ...bundle(l, 4) }))
})

// Draw the first screens now and the rest in small steps, so switching here never stutters.
const drawn = ref(4)
let frame = 0
const more = () => { if (drawn.value < 40) { drawn.value += 2; frame = requestAnimationFrame(more) } }
onMounted(() => { frame = requestAnimationFrame(more) })
onUnmounted(() => cancelAnimationFrame(frame))
</script>

<template>
  <div class="agenda">
    <section v-if="late.length">
      <h2 class="late">Overdue</h2>
      <div><AgendaRow v-for="i in late" :key="i.ref" :item="i" dated /></div>
    </section>
    <section v-for="g in groups.slice(0, drawn)" :key="g.day">
      <h2 :class="{ today: g.day === today }">{{ dayName(g.d) }}</h2>
      <div>
        <AgendaRow v-for="b in g.bundles" :key="b.item.event_id" :item="{ ...b.item, status: b.status }" :count="b.count" />
        <AgendaRow v-for="i in g.single" :key="i.ref" :item="i" />
      </div>
    </section>
    <div v-if="!groups.length && !late.length" class="empty">
      <Mascot pose="sleeping" :size="190" />
      <p>Nothing in these 30 days.</p>
      <button class="btn main" @click="state.editor = {}">New event</button>
    </div>
  </div>
</template>

<style scoped>
.agenda { height: 100%; overflow: auto; padding: 4px 28px 60px; }
section { display: grid; grid-template-columns: 132px minmax(0, 720px); gap: 12px; padding: 14px 0; border-top: 1px solid var(--line); }
section:first-child { border: 0; }
h2 { font-weight: 620; padding-top: 7px; }
.today { color: var(--mint-ink); }
.late { color: var(--coral); }
.empty { height: 100%; display: grid; place-content: center; justify-items: center; gap: 12px; }
</style>
