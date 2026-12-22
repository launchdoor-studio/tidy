<script setup lang="ts">
import { computed } from 'vue'
import { Paperclip } from '@lucide/vue'
import { at, clock, colorOf, dayName, state, STATUS_TEXT } from '../lib/state'
import type { Item } from '../lib/types'
import Glyph from './Glyph.vue'

const p = defineProps<{ item: Item; dated?: boolean; count?: number }>()
const when = computed(() => {
  const i = p.item
  if (p.count) return `${p.count} runs`
  if (!i.start) return ''
  const t = i.all_day ? 'All day' : clock(at(i.start))
  return p.dated ? `${dayName(at(i.start))}${i.all_day ? '' : `, ${t}`}` : t
})
const quiet = computed(() => p.item.status === 'upcoming' || p.item.status === 'unscheduled')
</script>

<template>
  <div class="arow" :class="[item.status, { on: state.selected === item.ref }]" :style="{ '--c': colorOf.get(item.calendar_id) }" :data-ref="item.ref" role="button" tabindex="0" @click="state.selected = item.ref" @keydown.enter.self="state.selected = item.ref">
    <Glyph :item="item" :still="!!count" />
    <time :class="{ wide: dated }">{{ when }}</time>
    <span class="grow cut title">{{ item.title }}</span>
    <span v-if="item.attachments" class="soft row num" :aria-label="`${item.attachments} files`"><Paperclip :size="13" />{{ item.attachments }}</span>
    <span v-if="item.checklist_total" class="soft num">{{ item.checked.length }}/{{ item.checklist_total }}</span>
    <span v-if="!quiet" class="status">{{ STATUS_TEXT[item.status] }}</span>
    <span class="soft cal cut">{{ item.calendar }}</span>
  </div>
</template>

<style scoped>
.arow { display: flex; align-items: center; gap: 12px; height: 36px; padding: 0 10px; border-radius: 9px; transition: background 0.12s; }
.arow:hover { background: var(--hover); }
.arow.on { background: color-mix(in srgb, var(--c) 16%, transparent); }
time { width: 66px; color: var(--soft); }
time.wide { width: 150px; }
.title { font-weight: 550; }
.row { gap: 3px; }
.cal { width: 96px; text-align: right; }
.done .title, .skipped .title { color: var(--soft); text-decoration: line-through; }
.succeeded .title { color: var(--soft); }
.status { color: var(--soft); }
.failed .status, .overdue .status, .interrupted .status { color: var(--coral); font-weight: 550; }
.missed .status { color: var(--brass); font-weight: 550; }
</style>
