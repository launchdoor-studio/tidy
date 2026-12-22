<script setup lang="ts">
import type { Bundle } from '../lib/layout'
import { computed } from 'vue'
import Chip from './Chip.vue'

const p = defineProps<{ bundle: Bundle }>()
const item = computed(() => ({ ...p.bundle.item, status: p.bundle.status }))
</script>

<template><Chip :item="item" mode="line" fixed :note="`${bundle.count} runs`" /></template>
