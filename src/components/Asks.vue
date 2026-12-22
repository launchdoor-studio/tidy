<script setup lang="ts">
import { ref } from 'vue'
import { confirmAsk, scopeAsk } from '../lib/state'
import type { Scope } from '../lib/types'
import Modal from './Modal.vue'

const names: Record<Scope, string> = { this: 'Only this one', following: 'This and later ones', all: 'All of them' }
let choice: Scope | null = null
let yes = false
const a = ref<InstanceType<typeof Modal>>()
const b = ref<InstanceType<typeof Modal>>()
function scope(s: Scope) { choice = s; void a.value!.close() }
function closeScope() { const c = choice; choice = null; scopeAsk.value?.resolve(c) }
function closeConfirm() { const y = yes; yes = false; confirmAsk.value?.resolve(y) }
</script>

<template>
  <Modal v-if="scopeAsk" ref="a" :label="scopeAsk.title" :width="340" @close="closeScope">
    <div class="ask"><h2>{{ scopeAsk.title }}</h2><p class="soft">This event repeats. Which ones should change?</p><button v-for="o in scopeAsk.options" :key="o" class="btn" @click="scope(o)">{{ names[o] }}</button></div>
  </Modal>
  <Modal v-if="confirmAsk" ref="b" :label="confirmAsk.title" :width="380" @close="closeConfirm">
    <div class="ask"><h2>{{ confirmAsk.title }}</h2><p class="soft">{{ confirmAsk.body }}</p><div class="row"><button class="btn grow" @click="b!.close()">Cancel</button><button class="btn danger grow" @click="yes = true; b!.close()">{{ confirmAsk.action }}</button></div></div>
  </Modal>
</template>

<style scoped>
.ask { padding: 20px; display: grid; gap: 8px; }
h2 { font-size: 16px; font-weight: 650; overflow-wrap: anywhere; }
p { margin-bottom: 8px; }
.btn { height: 36px; }
</style>
