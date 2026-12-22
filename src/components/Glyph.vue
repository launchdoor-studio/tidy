<script setup lang="ts">
import type { Item } from '../lib/types'
import { setStatus } from '../lib/state'
import Tick from './Tick.vue'

defineProps<{ item: Item; still?: boolean }>()
</script>

<template>
  <Tick v-if="item.kind === 'manual' && !still" :on="item.status === 'done'" :label="`Mark ${item.title} as done`" @toggle="setStatus(item, item.status === 'done' ? 'open' : 'done')" />
  <!-- Round means a person does it; square means Tidy runs it. -->
  <svg v-else-if="item.kind === 'manual'" class="job" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6.6" class="box" /></svg>
  <svg v-else class="job" :class="item.status" viewBox="0 0 16 16" aria-hidden="true">
    <rect x="1.4" y="1.4" width="13.2" height="13.2" rx="4" class="box" />
    <path v-if="item.status === 'succeeded'" d="m5 8.3 2.1 2.1L11.2 6" />
    <path v-else-if="item.status === 'failed' || item.status === 'interrupted'" d="m5.6 5.6 4.8 4.8m0-4.8-4.8 4.8" />
    <path v-else-if="item.status === 'missed'" d="M8 4.6v4m0 2.6v.1" />
    <path v-else-if="item.status === 'paused'" d="M6.3 5.6v4.8m3.4-4.8v4.8" />
    <path v-else-if="item.status === 'running'" class="spin" d="M8 4.6A3.4 3.4 0 1 1 4.6 8" />
    <path v-else d="M6.6 5.4v5.2L10.8 8z" class="play" />
  </svg>
</template>

<style scoped>
.job { width: 16px; height: 16px; flex: none; fill: none; stroke: var(--sheet); stroke-width: 1.9; stroke-linecap: round; stroke-linejoin: round; }
.box { fill: var(--c, var(--soft)); stroke: none; }
circle.box { fill: none; stroke: var(--c, var(--soft)); stroke-width: 1.7; }
.play { fill: var(--sheet); stroke-width: 1.2; }
.failed .box, .interrupted .box { fill: var(--coral); }
.missed .box { fill: var(--brass); }
.paused .box, .skipped .box { fill: var(--soft); }
.spin { transform-origin: 8px 8px; animation: spin 0.9s linear infinite; }
@keyframes spin { to { transform: rotate(1turn); } }
</style>
