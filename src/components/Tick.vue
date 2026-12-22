<script setup lang="ts">
defineProps<{ on: boolean; label: string }>()
defineEmits<{ toggle: [] }>()
</script>

<template>
  <button type="button" class="tick" role="checkbox" :aria-checked="on" :aria-label="label" @click.stop="$emit('toggle')" @pointerdown.stop>
    <svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.6" /><path d="m5 8.3 2.1 2.1L11.2 6" /></svg>
  </button>
</template>

<style scoped>
.tick { position: relative; width: 16px; height: 16px; flex: none; border-radius: 50%; }
.tick::after { content: ''; position: absolute; inset: -5px; }
svg { display: block; width: 100%; height: 100%; fill: none; stroke: var(--c, var(--soft)); stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; }
circle { transition: fill 0.15s; }
.tick:hover circle { fill: color-mix(in srgb, var(--c, var(--soft)) 25%, transparent); }
path { stroke: var(--sheet); stroke-width: 2; stroke-dasharray: 10; stroke-dashoffset: 10; transition: stroke-dashoffset 0.22s 0.05s ease-out; }
[aria-checked='true'] circle { fill: var(--c, var(--soft)); }
[aria-checked='true'] path { stroke-dashoffset: 0; }
[aria-checked='true'] svg { animation: pop 0.45s var(--bounce); }
@keyframes pop { from { transform: scale(0.7); } }
</style>
