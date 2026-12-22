import { ref } from 'vue'

export type Theme = 'system' | 'light' | 'dark'
const dark = matchMedia('(prefers-color-scheme: dark)')
const read = (): Theme => { try { return (localStorage.getItem('theme') as Theme) || 'system' } catch { return 'system' } }

export const theme = ref<Theme>(read())
export const isDark = ref(false)

export function applyTheme() {
  isDark.value = theme.value === 'dark' || (theme.value === 'system' && dark.matches)
  document.documentElement.dataset.theme = isDark.value ? 'dark' : 'light'
}
export function setTheme(t: Theme) {
  theme.value = t
  try { localStorage.setItem('theme', t) } catch { /* private mode */ }
  applyTheme()
}
dark.addEventListener('change', applyTheme)
