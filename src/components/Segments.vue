<script setup lang="ts" generic="T extends string">
defineProps<{ options: { value: T; label: string }[]; label: string }>()
const model = defineModel<T>({ required: true })
</script>

<template>
  <div class="seg" role="radiogroup" :aria-label="label" :style="{ '--n': options.length, '--i': options.findIndex((o) => o.value === model) }">
    <span v-if="options.some((o) => o.value === model)" class="thumb" />
    <button v-for="o in options" :key="o.value" type="button" role="radio" :aria-checked="o.value === model" @click="model = o.value">{{ o.label }}</button>
  </div>
</template>

<style scoped>
.seg { position: relative; display: grid; grid-template-columns: repeat(var(--n), 1fr); padding: 3px; border-radius: 10px; background: var(--sunk); box-shadow: inset 0 0 0 1px var(--line); }
.thumb { position: absolute; inset: 3px auto 3px 3px; width: calc((100% - 6px) / var(--n)); border-radius: 7px; background: var(--raised); box-shadow: 0 1px 3px #0b173626; transform: translateX(calc(var(--i) * 100%)); transition: transform 0.4s var(--spring); }
button { position: relative; height: 26px; padding: 0 12px; text-align: center; font-weight: 550; color: var(--soft); border-radius: 7px; transition: color 0.15s; }
button[aria-checked='true'] { color: var(--ink); }
</style>
