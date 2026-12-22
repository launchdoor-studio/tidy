import type { DateTime } from 'luxon'
import { nextTick, shallowRef } from 'vue'
import { hold } from './state'
import type { Item } from './types'

export interface Target { key: string; start: DateTime | null; rect: () => DOMRect | null }
export interface Zone {
  /** Resolves a pointer position. `left`/`top` are the lifted card's corner. */
  locate(p: { x: number; y: number; left: number; top: number }, item: Item): Target | null
  scroller?: () => HTMLElement | null
}

const zones = new Set<Zone>()
export function register(z: Zone) { zones.add(z); return () => { zones.delete(z) } }

/** What's being dragged and where it would land. Changes per slot, not per frame. */
export const drag = shallowRef<{ item: Item; target: Target | null } | null>(null)

export const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches

/** A CSS linear() curve sampled from a damped spring. */
export function spring(bounce = 0.18): string {
  const zeta = 1 - bounce
  const w = 9
  const wd = w * Math.sqrt(1 - zeta * zeta)
  const pts = Array.from({ length: 33 }, (_, i) => {
    const t = i / 32
    return i === 32 ? 1 : 1 - Math.exp(-zeta * w * t) * (Math.cos(wd * t) + ((zeta * w) / wd) * Math.sin(wd * t))
  })
  return `linear(${pts.map((p) => +p.toFixed(4)).join(',')})`
}

export function installSprings() {
  const root = document.documentElement.style
  if (!CSS.supports('transition-timing-function', 'linear(0, 1)')) return
  root.setProperty('--spring', spring(0.12))
  root.setProperty('--bounce', spring(0.42))
}

const ease = () => getComputedStyle(document.documentElement).getPropertyValue('--spring').trim() || 'ease-out'
const THRESHOLD = 4

/** Starts following the pointer. Calls `drop` once with the landing slot, after the card settles. */
export function beginDrag(e: PointerEvent, item: Item, el: HTMLElement, drop: (t: Target) => void) {
  if (e.button !== 0) return
  const box = el.getBoundingClientRect()
  const [sx, sy] = [e.clientX, e.clientY]
  let [x, y] = [sx, sy]
  let card: HTMLElement | null = null
  let frame = 0

  const locate = () => {
    const [left, top] = [box.left + x - sx, box.top + y - sy]
    let target: Target | null = null
    for (const z of zones) if ((target = z.locate({ x, y, left, top }, item))) break
    if (target?.key !== drag.value?.target?.key) drag.value = { item, target }
  }
  const tick = () => {
    frame = requestAnimationFrame(tick)
    if (!card) return
    card.style.transform = `translate3d(${box.left + x - sx}px, ${box.top + y - sy}px, 0) scale(1.03)`
    for (const z of zones) {
      const s = z.scroller?.()
      if (!s) continue
      const b = s.getBoundingClientRect()
      if (x <= b.left || x >= b.right || y <= b.top - 20 || y >= b.bottom + 20) continue
      const up = b.top + 44 - y
      const down = y - (b.bottom - 44)
      if (up > 0) s.scrollTop -= Math.min(14, up / 3)
      else if (down > 0) s.scrollTop += Math.min(14, down / 3)
    }
    locate()
  }
  const lift = () => {
    hold.value = true
    card = el.cloneNode(true) as HTMLElement
    card.classList.add('lifted')
    Object.assign(card.style, { width: `${box.width}px`, height: `${Math.min(box.height, 160)}px`, left: '0', top: '0', transform: `translate3d(${box.left}px, ${box.top}px, 0)` })
    document.body.append(card)
    document.body.classList.add('dragging')
    drag.value = { item, target: null }
    tick()
  }
  const move = (m: PointerEvent) => {
    ;[x, y] = [m.clientX, m.clientY]
    if (!card && Math.hypot(x - sx, y - sy) > THRESHOLD) lift()
  }
  const finish = async (cancel: boolean) => {
    window.removeEventListener('pointermove', move)
    window.removeEventListener('pointerup', up)
    window.removeEventListener('pointercancel', stop)
    window.removeEventListener('keydown', key, true)
    cancelAnimationFrame(frame)
    if (!card) return
    // The click that follows a drag shouldn't open the event.
    window.addEventListener('click', swallow, { capture: true, once: true })
    setTimeout(() => window.removeEventListener('click', swallow, true), 50)
    // A quick flick can end between frames, so settle on where the pointer let go.
    if (cancel) drag.value = { item, target: null }
    else locate()
    await nextTick()
    const target = cancel ? null : (drag.value?.target ?? null)
    const to = target?.rect() ?? (el.isConnected ? el.getBoundingClientRect() : box)
    document.body.classList.remove('dragging')
    if (!calm()) {
      await card.animate(
        [{ transform: card.style.transform }, { transform: `translate3d(${to.left}px, ${to.top}px, 0) scale(1)`, width: `${to.width}px`, height: `${to.height}px` }],
        { duration: 240, easing: ease(), fill: 'forwards' },
      ).finished.catch(() => {})
    }
    card.remove()
    drag.value = null
    if (target) drop(target)
    hold.value = false
  }
  const swallow = (c: Event) => { c.stopPropagation(); c.preventDefault() }
  const up = (u: PointerEvent) => { ;[x, y] = [u.clientX, u.clientY]; void finish(false) }
  const stop = () => void finish(true)
  const key = (k: KeyboardEvent) => { if (k.key === 'Escape') { k.stopPropagation(); void finish(true) } }
  window.addEventListener('pointermove', move)
  window.addEventListener('pointerup', up)
  window.addEventListener('pointercancel', stop)
  window.addEventListener('keydown', key, true)
}
