<script setup lang="ts">
import { X } from '@lucide/vue'
import { DateTime } from 'luxon'
import { nextTick, ref, watch } from 'vue'
import { api } from '../lib/api'
import { attempt, dismiss, refresh, snooze, state, toasts, type Toast } from '../lib/state'
import Mascot from './Mascot.vue'

const el = ref<HTMLElement>()
// Re-showing the popover keeps messages above any open dialog.
watch(() => toasts.value.length, async (n, was) => {
  await nextTick()
  if (n > (was ?? 0)) { try { el.value?.hidePopover() } catch { /* not open yet */ } el.value?.showPopover() }
})
const target = (t: Toast) => ({ event_id: t.notice!.event_id!, occurrence: t.notice!.occurrence!, title: t.notice!.title })
async function done(t: Toast) {
  dismiss(t.id)
  await attempt(async () => { await api('set_status', { id: t.notice!.event_id, key: t.notice!.occurrence, status: 'done' }); await refresh() })
}
function open(t: Toast) {
  const n = t.notice
  if (!n?.event_id) return
  dismiss(t.id)
  state.selected = n.occurrence && n.occurrence !== 'once' ? `${n.event_id}@${n.occurrence}` : n.event_id
}
</script>

<template>
  <div ref="el" popover="manual" class="toasts" role="status">
    <TransitionGroup name="toast">
      <div v-for="t in toasts" :key="t.id" class="toast">
        <Mascot :pose="t.pose" :size="64" />
        <div class="grow">
          <p class="title">{{ t.title }}</p><p v-if="t.body" class="soft text">{{ t.body }}</p>
          <div v-if="t.undo || t.notice?.event_id" class="row acts">
            <button v-if="t.undo" @click="t.undo(); dismiss(t.id)">Undo</button>
            <template v-if="t.notice?.kind === 'reminder'"><button @click="done(t)">Done</button><button @click="snooze(target(t), DateTime.now().plus({ minutes: 10 })); dismiss(t.id)">Snooze 10 min</button></template>
            <button v-if="t.notice?.event_id" @click="open(t)">Open</button>
          </div>
        </div>
        <button class="icon" aria-label="Dismiss" @click="dismiss(t.id)"><X /></button>
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped>
.toasts { position: fixed; inset: auto 18px 18px auto; margin: 0; padding: 0; border: 0; background: none; overflow: visible; width: 350px; color: var(--ink); }
.toast { display: flex; align-items: center; gap: 10px; padding: 8px 8px 8px 10px; margin-top: 10px; width: 350px; border-radius: 16px; background: var(--raised); box-shadow: var(--shadow), 0 0 0 1px var(--line); }
.toast .icon { align-self: flex-start; }
.title { font-weight: 620; overflow-wrap: anywhere; }
.toast .soft { overflow-wrap: anywhere; font-size: 13px; }
.acts { gap: 14px; margin-top: 4px; }
.acts button { color: var(--mint-ink); font-weight: 600; border-radius: 4px; }
.acts button:hover { text-decoration: underline; text-underline-offset: 3px; }
.toast-enter-active { transition: transform 0.55s var(--spring), opacity 0.15s; }
.toast-leave-active { transition: transform 0.18s ease-in, opacity 0.18s; position: absolute; bottom: 0; }
.toast-move { transition: transform 0.45s var(--spring); }
.toast-enter-from { opacity: 0; transform: translateY(40px) scale(0.94); }
.toast-leave-to { opacity: 0; transform: translateX(30px); }
</style>
