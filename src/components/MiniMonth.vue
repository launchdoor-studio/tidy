<script setup lang="ts">
import { ChevronLeft, ChevronRight } from '@lucide/vue'
import { DateTime } from 'luxon'
import { computed, ref, watch } from 'vue'
import { today } from '../lib/state'

const p = defineProps<{ modelValue: string; from?: string; to?: string }>()
defineEmits<{ 'update:modelValue': [string] }>()
const shown = ref(DateTime.fromISO(p.modelValue).startOf('month'))
watch(() => p.modelValue, (v) => { const d = DateTime.fromISO(v); if (d.isValid) shown.value = d.startOf('month') })
const days = computed(() => { const f = shown.value.startOf('week'); return Array.from({ length: 42 }, (_, i) => f.plus({ days: i })) })
</script>

<template>
  <div class="mini">
    <div class="row">
      <b class="grow">{{ shown.toFormat('LLLL yyyy') }}</b>
      <button type="button" class="icon" aria-label="Previous month" @click="shown = shown.minus({ months: 1 })"><ChevronLeft /></button>
      <button type="button" class="icon" aria-label="Next month" @click="shown = shown.plus({ months: 1 })"><ChevronRight /></button>
    </div>
    <div class="cells num">
      <span v-for="d in days.slice(0, 7)" :key="d.weekday" class="soft">{{ d.toFormat('ccccc') }}</span>
      <button
        v-for="d in days" :key="d.toISODate()!" type="button" :aria-label="d.toFormat('d LLLL yyyy')" :class="{ out: d.month !== shown.month, today: d.toISODate() === today, on: d.toISODate() === modelValue, in: from && to && d.toISODate()! >= from && d.toISODate()! < to }"
        @click="$emit('update:modelValue', d.toISODate()!)"
      >{{ d.day }}</button>
    </div>
  </div>
</template>

<style scoped>
.row { gap: 0; padding-left: 7px; }
.row b { font-weight: 600; }
.icon { width: 26px; height: 26px; }
.cells { display: grid; grid-template-columns: repeat(7, 1fr); font-size: 12px; text-align: center; margin-top: 4px; }
.cells > * { height: 26px; line-height: 26px; text-align: center; }
button { border-radius: 8px; transition: background 0.12s; }
.cells button:hover { background: var(--hover); }
.out { color: color-mix(in srgb, var(--soft) 65%, transparent); }
.in { background: var(--hover); border-radius: 0; }
.cells button.on { box-shadow: inset 0 0 0 1.5px var(--soft); border-radius: 8px; }
.cells button.today { background: var(--mint); color: var(--navy); font-weight: 650; border-radius: 8px; }
</style>
