/** Splits a command line the way a shell would, without expanding anything. */
export function splitArgs(s: string): string[] {
  const out: string[] = []
  let cur = ''
  let open = false
  let quote = ''
  for (let i = 0; i < s.length; i++) {
    const c = s[i]!
    if (quote) {
      if (c === quote) quote = ''
      else if (c === '\\' && quote === '"' && /["\\]/.test(s[i + 1] ?? '')) cur += s[++i]
      else cur += c
    } else if (c === '"' || c === "'") {
      quote = c
      open = true
    } else if (c === '\\' && i + 1 < s.length) {
      cur += s[++i]
      open = true
    } else if (/\s/.test(c)) {
      if (open) out.push(cur)
      cur = ''
      open = false
    } else {
      cur += c
      open = true
    }
  }
  if (open) out.push(cur)
  return out
}

export const joinArgs = (args: string[]) =>
  args.map((a) => (a && /^[\w@%+=:,./-]+$/.test(a) ? a : `'${a.replaceAll("'", `'\\''`)}'`)).join(' ')

export function fileSize(n: number) {
  if (n < 1000) return `${n} B`
  const units = ['kB', 'MB', 'GB']
  let i = -1
  do { n /= 1000; i++ } while (n >= 1000 && i < 2)
  return `${n < 10 ? n.toFixed(1) : Math.round(n)} ${units[i]}`
}

/** 90 → "1h 30m" */
export function minutes(m: number) {
  if (m >= 1440 && m % 1440 === 0) return `${m / 1440}d`
  const h = Math.floor(m / 60)
  return [h && `${h}h`, m % 60 && `${m % 60}m`].filter(Boolean).join(' ') || '0m'
}

export const seconds = (s: number) => (s % 60 === 0 ? minutes(s / 60) : s < 60 ? `${s}s` : `${minutes(Math.floor(s / 60))} ${s % 60}s`)
