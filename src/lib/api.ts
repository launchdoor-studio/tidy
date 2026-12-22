import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export const native = '__TAURI_INTERNALS__' in window
const BRIDGE = 'http://127.0.0.1:5184'

/** Calls the Rust core. In a plain browser during development it goes through the debug bridge. */
export async function api<T = null>(op: string, args: Record<string, unknown> = {}): Promise<T> {
  const call = { op, ...args }
  if (native) {
    try {
      return await invoke<T>('api', { call })
    } catch (e) {
      throw new Error(String(e))
    }
  }
  if (import.meta.env.DEV) {
    const r = await fetch(BRIDGE, { method: 'POST', body: JSON.stringify(call) })
    const v = await r.json()
    if (!r.ok) throw new Error(v)
    return v
  }
  throw new Error('Tidy runs as a desktop app.')
}

export function on<T>(event: string, fn: (payload: T) => void) {
  if (native) void listen<T>(event, (e) => fn(e.payload))
}

export const fileUrl = (path: string) => (native ? convertFileSrc(path) : '')
