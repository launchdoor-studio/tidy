import type { Item, Status } from './types'

export interface Placed<T> { item: T; top: number; bottom: number; col: number; cols: number; span: number }

/** Lays out overlapping blocks side by side; a block widens over empty columns to its right. */
export function layoutDay<T>(blocks: { item: T; from: number; to: number }[]): Placed<T>[] {
  const sorted = [...blocks].sort((a, b) => a.from - b.from || b.to - a.to)
  const out: Placed<T>[] = []
  let group: Placed<T>[] = []
  let end = -1
  const flush = () => {
    const cols = Math.max(0, ...group.map((g) => g.col + 1))
    for (const g of group) {
      g.cols = cols
      while (g.col + g.span < cols && !group.some((o) => o.col === g.col + g.span && o.top < g.bottom && o.bottom > g.top)) g.span++
    }
    out.push(...group)
    group = []
  }
  for (const b of sorted) {
    if (b.from >= end) { flush(); end = -1 }
    let col = 0
    while (group.some((g) => g.col === col && g.bottom > b.from)) col++
    group.push({ item: b.item, top: b.from, bottom: b.to, col, cols: 1, span: 1 })
    end = Math.max(end, b.to)
  }
  flush()
  return out
}

/** A frequent job (every few minutes) becomes one row instead of burying the day. */
export interface Bundle { item: Item; count: number; done: number; status: Status }

export function bundle(items: Item[], limit = 6): { single: Item[]; bundles: Bundle[] } {
  const by = new Map<string, Item[]>()
  for (const i of items) {
    const l = by.get(i.event_id)
    if (l) l.push(i)
    else by.set(i.event_id, [i])
  }
  const single: Item[] = []
  const bundles: Bundle[] = []
  for (const l of by.values()) {
    if (l.length <= limit) { single.push(...l); continue }
    const has = (s: Status) => l.some((i) => i.status === s)
    const status = has('running') ? 'running' : has('failed') ? 'failed' : has('upcoming') ? 'upcoming' : l.at(-1)!.status
    bundles.push({
      item: l.find((i) => i.status === status) ?? l[0]!,
      count: l.length, done: l.filter((i) => i.status === 'succeeded' || i.status === 'done').length, status,
    })
  }
  return { single, bundles }
}
