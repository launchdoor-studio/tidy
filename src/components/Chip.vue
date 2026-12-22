<script setup lang="ts">
import { computed } from 'vue'
import { beginDrag, drag, type Target } from '../lib/drag'
import { at, clock, colorOf, moveItem, state, STATUS_TEXT, unschedule } from '../lib/state'
import type { Item } from '../lib/types'
import Glyph from './Glyph.vue'

const p = defineProps<{ item: Item; mode: 'block' | 'line'; short?: boolean; note?: string; fixed?: boolean }>()
const color = computed(() => colorOf.value.get(p.item.calendar_id) ?? 'var(--soft)')
const time = computed(() => (p.item.start && !p.item.all_day ? clock(at(p.item.start)) : ''))
const over = computed(() => ['done', 'skipped', 'succeeded'].includes(p.item.status))
const alarm = computed(() => ['failed', 'missed', 'overdue', 'interrupted', 'running', 'snoozed', 'paused'].includes(p.item.status))
const away = computed(() => drag.value?.item.ref === p.item.ref)

const drop = (t: Target) => void (t.start ? moveItem(p.item, t.start) : unschedule(p.item))
function down(e: PointerEvent) {
  if (!p.fixed) beginDrag(e, p.item, e.currentTarget as HTMLElement, drop)
}
</script>

<template>
  <div
    class="chip" :class="[mode, item.status, { over, away, short, on: state.selected === item.ref }]" :style="{ '--c': color }" :data-ref="item.ref" role="button" tabindex="0"
    :aria-label="`${item.title}, ${time || 'all day'}, ${STATUS_TEXT[item.status]}`" @pointerdown="down" @click.stop="state.selected = item.ref" @keydown.enter.self="state.selected = item.ref"
  >
    <Glyph :item="item" />
    <span class="body">
      <span class="title cut">{{ item.title }}</span>
      <span v-if="mode === 'block' && !short" class="meta cut"><time>{{ time }}</time><span v-if="alarm" class="flag">{{ STATUS_TEXT[item.status] }}</span></span>
    </span>
    <span v-if="note" class="when num">{{ note }}</span>
    <time v-else-if="mode === 'line' && time" class="when">{{ time }}</time>
  </div>
</template>

<style scoped>
.chip {
  display: flex; gap: 6px; padding: 5px 7px; border-radius: 8px; overflow: hidden; touch-action: none; color: var(--ink);
  background: color-mix(in srgb, var(--c) 17%, var(--sheet)); transition: box-shadow 0.15s, opacity 0.15s, background 0.15s;
}
.chip:hover { background: color-mix(in srgb, var(--c) 26%, var(--sheet)); }
.chip.on { box-shadow: inset 0 0 0 1.75px var(--c); }
.body { min-width: 0; flex: 1; line-height: 1.25; }
.title { display: block; font-weight: 570; font-size: 13px; }
.meta { display: flex; gap: 6px; font-size: 12px; color: var(--soft); margin-top: 1px; }
.short { padding: 1px 6px; align-items: center; border-radius: 6px; }
.short .title { font-size: 12px; }
.line { align-items: center; padding: 2px 6px; height: 22px; border-radius: 6px; }
.line .title { font-size: 12.5px; }
.when { font-size: 11.5px; color: var(--soft); white-space: nowrap; }
.over { background: color-mix(in srgb, var(--c) 8%, var(--sheet)); }
.over .title { color: var(--soft); }
.done .title, .skipped .title { text-decoration: line-through; text-decoration-color: color-mix(in srgb, var(--soft) 60%, transparent); }
.failed, .interrupted { box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--coral) 65%, transparent); }
.failed .flag, .interrupted .flag, .overdue .flag { color: var(--coral); font-weight: 550; }
.missed .flag { color: var(--brass); font-weight: 550; }
.away:not(.lifted) { opacity: 0.3; }
</style>
