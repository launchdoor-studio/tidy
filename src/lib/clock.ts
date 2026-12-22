/** Reads "9", "9am", "9:30 pm", "1830" or "18:30" as minutes after midnight. */
export function parseClock(s: string): number | null {
  const m = /^\s*(\d{1,2})(?:[:. ]?(\d{2}))?\s*(a|p)?\.?m?\.?\s*$/i.exec(s)
  if (!m) return null
  let h = +m[1]!
  const min = +(m[2] ?? 0)
  const half = m[3]?.toLowerCase()
  if (min > 59 || (half ? h < 1 || h > 12 : h > 23)) return null
  if (half) h = (h % 12) + (half === 'p' ? 12 : 0)
  return h * 60 + min
}

/** Reads "45", "45m", "1h", "1h 30m", "1.5h" or "2d" as minutes. */
export function parseLength(s: string): number | null {
  const t = s.trim().toLowerCase()
  if (/^\d+$/.test(t)) return +t
  if (!/^(\d+(\.\d+)?\s*(m|min|h|d)\s*)+$/.test(t)) return null
  let n = 0
  for (const [, v, , u] of t.matchAll(/(\d+(\.\d+)?)\s*(min|m|h|d)/g)) n += +v! * (u === 'd' ? 1440 : u === 'h' ? 60 : 1)
  return Math.round(n)
}
