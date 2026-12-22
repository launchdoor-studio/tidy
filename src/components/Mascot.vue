<script setup lang="ts">
import { computed } from 'vue'
import { isDark } from '../lib/theme'
import type { Pose } from '../lib/types'

const p = withDefaults(defineProps<{ pose: Pose; size?: number; sticker?: boolean; still?: boolean }>(), { size: 120 })
// The navy question mark and zzz disappear on dark, so those get the die-cut outline.
const src = computed(() => `/mascot/${p.pose}${p.sticker || isDark.value ? '-sticker' : ''}.webp`)
</script>

<template>
  <span class="mascot" :class="[pose, { still }]" :style="{ width: `${size}px`, height: `${size}px` }" aria-hidden="true">
    <Transition name="swap"><img :key="src" :src="src" alt="" draggable="false" /></Transition>
  </span>
</template>

<style scoped>
.mascot { position: relative; display: inline-block; flex: none; transform-origin: 50% 90%; }
img { position: absolute; inset: 0; width: 100%; height: 100%; }
.swap-enter-active { transition: transform 0.5s var(--bounce), opacity 0.1s; }
.swap-leave-active { transition: opacity 0.1s; }
.swap-enter-from { opacity: 0; transform: scale(0.8) translateY(6%); }
.swap-leave-to { opacity: 0; }
.alert:not(.still) { animation: ring 0.5s 3; }
.celebrate:not(.still) { animation: hop 0.55s var(--spring) 2; }
.sleeping:not(.still) { animation: breathe 3.6s ease-in-out infinite; }
@keyframes ring { 25% { transform: rotate(-5deg); } 75% { transform: rotate(5deg); } }
@keyframes hop { 40% { transform: translateY(-9%); } }
@keyframes breathe { 50% { transform: scale(1.02, 0.98); } }
</style>
