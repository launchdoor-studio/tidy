<script setup lang="ts">
import { open as pick, save as pickSave } from '@tauri-apps/plugin-dialog'
import { X } from '@lucide/vue'
import { computed, ref } from 'vue'
import { api, native } from '../lib/api'
import { attempt, confirm, loadSettings, refresh, state, toast } from '../lib/state'
import { setTheme, theme } from '../lib/theme'
import type { Settings } from '../lib/types'
import Modal from './Modal.vue'
import Segments from './Segments.vue'

const s = computed(() => state.settings!)
const zones = Intl.supportedValuesOf('timeZone')
const extra = ref('')
const secrets = ref(false)
const busy = ref(false)
const nice = (z: string) => z.replaceAll('_', ' ')

const set = (op: string, args: Record<string, unknown>) => attempt(async () => { try { await api(op, args) } finally { await loadSettings() } await refresh() })
async function work(fn: () => Promise<void>) { busy.value = true; await attempt(fn); busy.value = false }

const backup = () => work(async () => {
  if (!native) return
  const path = await pickSave({ defaultPath: `Tidy ${new Date().toISOString().slice(0, 10)}.tidybackup`, filters: [{ name: 'Tidy backup', extensions: ['tidybackup'] }] })
  if (!path) return
  const m = await api<{ events: number }>('backup', { path, secrets: secrets.value })
  toast({ title: `Backed up ${m.events} events`, pose: 'files' })
})
const restore = () => work(async () => {
  if (!native) return
  const path = await pick({ filters: [{ name: 'Tidy backup', extensions: ['tidybackup'] }] })
  if (!path || !(await confirm('Restore this backup?', 'It replaces everything in Tidy. Your current data is saved first, so you can go back.', 'Restore'))) return
  const r = await api<{ manifest: { events: number }; previous: string }>('restore', { path })
  state.selected = null
  await loadSettings()
  await refresh()
  toast({ title: `Restored ${r.manifest.events} events`, body: `Your previous data is in ${r.previous}`, pose: 'files' }, 12_000)
})
const importOld = () => work(async () => {
  const r = await api<{ calendars: number; tasks: number; already_there: number }>('import')
  await refresh()
  toast({ title: `Imported ${r.tasks} tasks`, body: r.already_there ? `${r.already_there} were already here.` : 'They\'re in the list of things without a date.', pose: 'files' })
})
const install = () => work(async () => {
  const r = await api<Settings['cli']>('install_cli')
  await loadSettings()
  toast(r.tidy
    ? { title: 'Installed the tidy command', body: 'Open a new terminal and run: tidy guide', pose: 'approve' }
    : { title: 'Installed, with one step left', body: `Put ${r.dir} at the start of your PATH. Until then, use tidyctl or the full path.`, pose: 'puzzled' }, 14_000)
})
</script>

<template>
  <Modal label="Settings" :width="560" @close="state.settingsOpen = false">
    <template #default="{ close }">
      <header class="row"><h2 class="grow">Settings</h2><button class="icon" aria-label="Close" @click="close"><X /></button></header>
      <div class="scroll">
        <div class="set"><span>Appearance</span><Segments :model-value="theme" label="Appearance" :options="[{ value: 'system', label: 'System' }, { value: 'light', label: 'Light' }, { value: 'dark', label: 'Dark' }]" @update:model-value="setTheme" /></div>
        <div class="set"><label for="tz">Timezone</label><select id="tz" class="field" :value="s.timezone" @change="set('set_timezone', { tz: ($event.target as HTMLSelectElement).value })"><option v-for="z in [...new Set([s.timezone, s.system_timezone, ...zones])]" :key="z" :value="z">{{ nice(z) }}</option></select></div>
        <div class="set"><label for="extra">Also show times in</label>
          <div>
            <select id="extra" v-model="extra" class="field" :disabled="s.zones.length > 2" @change="extra && set('set_zones', { zones: [...s.zones, extra] }); extra = ''"><option value="">Add a timezone</option><option v-for="z in zones.filter((x) => x !== s.timezone && !s.zones.includes(x))" :key="z" :value="z">{{ nice(z) }}</option></select>
            <span v-for="z in s.zones" :key="z" class="tag">{{ nice(z) }}<button class="icon" :aria-label="`Remove ${nice(z)}`" @click="set('set_zones', { zones: s.zones.filter((x) => x !== z) })"><X /></button></span>
          </div>
        </div>
        <label class="set"><span>Start Tidy at login<small>Jobs and reminders need Tidy open. Closing the window keeps it running in the menu bar.</small></span><input type="checkbox" class="switch" role="switch" :checked="s.autostart" @change="set('set_autostart', { on: !s.autostart })" /></label>
        <label class="set"><span>Desktop companion<small>The raccoon sits on your desktop and speaks up when something's due.</small></span><input type="checkbox" class="switch" role="switch" :checked="s.companion" @change="set('set_companion', { on: !s.companion })" /></label>
        <div class="set"><span>Command line<small>{{ s.cli.tidy ? 'The tidy command is installed. Ask an agent to run: tidy guide' : s.cli.tidyctl ? 'Installed as tidyctl. Another tidy command comes first on your PATH.' : 'Lets scripts and AI agents add and manage everything here.' }}</small></span><button v-if="s.cli.supported && !s.cli.tidy" class="btn" :disabled="busy" @click="install">Install</button></div>
        <div class="set"><span>Backup<small>Events, files and history in one file.</small></span><div class="row"><button class="btn" :disabled="busy" @click="backup">Back up</button><button class="btn" :disabled="busy" @click="restore">Restore</button></div></div>
        <label class="set sub"><span>Include secret values in backups<small>Off by default. Anyone with the file could read them.</small></span><input v-model="secrets" type="checkbox" class="switch" role="switch" /></label>
        <div v-if="s.old_app" class="set"><span>Old Tidy lists<small>Lists become calendars and tasks go under No date. The old data isn't changed.</small></span><button class="btn" :disabled="busy" @click="importOld">Import</button></div>
        <p class="soft text path">Data is stored in {{ s.home }}</p>
      </div>
    </template>
  </Modal>
</template>

<style scoped>
header { padding: 14px 14px 6px 22px; }
h2 { font-size: 18px; font-weight: 660; }
.scroll { overflow: auto; padding: 0 22px 20px; }
.set { display: flex; align-items: center; justify-content: space-between; gap: 24px; padding: 13px 0; border-top: 1px solid var(--line); }
.set:first-child { border: 0; }
.set > :first-child { font-weight: 550; }
.set select { width: 230px; }
.sub { border-top: 0; padding-top: 0; }
small { display: block; font-size: 13px; font-weight: 400; color: var(--soft); }
.tag { display: flex; align-items: center; justify-content: space-between; padding-left: 10px; margin-top: 4px; }
.switch { appearance: none; -webkit-appearance: none; flex: none; width: 40px; height: 24px; margin: 0; border-radius: 12px; background: color-mix(in srgb, var(--soft) 40%, transparent); position: relative; transition: background 0.2s; }
.switch::after { content: ''; position: absolute; inset: 3px auto 3px 3px; width: 18px; border-radius: 9px; background: #fff; transition: transform 0.35s var(--spring); box-shadow: 0 1px 2px #0003; }
.switch:checked { background: var(--mint-ink); }
.switch:checked::after { transform: translateX(16px); }
[data-theme='dark'] .switch:checked::after { background: var(--navy); }
.path { font-size: 13px; padding-top: 12px; border-top: 1px solid var(--line); overflow-wrap: anywhere; }
</style>
