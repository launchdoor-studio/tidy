import { DateTime } from 'luxon'

export type Unit = 'MINUTELY' | 'HOURLY' | 'DAILY' | 'WEEKLY' | 'MONTHLY' | 'YEARLY'
export const DAY_CODES = ['MO', 'TU', 'WE', 'TH', 'FR', 'SA', 'SU']
const DAY_NAMES = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday']
const UNIT_NAMES: Record<Unit, string> = { MINUTELY: 'minute', HOURLY: 'hour', DAILY: 'day', WEEKLY: 'week', MONTHLY: 'month', YEARLY: 'year' }
const ORDINALS: Record<string, string> = { '1': 'first', '2': 'second', '3': 'third', '4': 'fourth', '5': 'fifth', '-1': 'last' }

export interface Repeat {
  unit: Unit
  interval: number
  days: string[]
  /** For monthly repeats: "" for the same date, or a code like "2TU" or "-1FR". */
  monthDay: string
  end: 'never' | 'on' | 'after'
  until: string
  count: number
}

export const blank = (unit: Unit = 'WEEKLY'): Repeat => ({ unit, interval: 1, days: [], monthDay: '', end: 'never', until: '', count: 10 })

/** Reads a rule into the form's model, or null if the form can't express it. */
export function parseRepeat(rule: string): Repeat | null {
  const r = blank()
  for (const part of rule.split(';')) {
    const [k, v = ''] = part.split('=')
    if (k === 'FREQ') r.unit = v as Unit
    else if (k === 'INTERVAL') r.interval = +v
    else if (k === 'COUNT') { r.end = 'after'; r.count = +v }
    else if (k === 'UNTIL') { r.end = 'on'; r.until = `${v.slice(0, 4)}-${v.slice(4, 6)}-${v.slice(6, 8)}` }
    else if (k === 'BYDAY') {
      const days = v.split(',')
      if (days.every((d) => DAY_CODES.includes(d))) r.days = days
      else if (days.length === 1) r.monthDay = days[0]!
      else return null
    } else return null
  }
  if (!(r.unit in UNIT_NAMES)) return null
  if (r.days.length && r.unit !== 'WEEKLY') return null
  if (r.monthDay && r.unit !== 'MONTHLY') return null
  return r
}

export function formatRepeat(r: Repeat): string {
  const p = [`FREQ=${r.unit}`]
  if (r.interval > 1) p.push(`INTERVAL=${r.interval}`)
  if (r.unit === 'WEEKLY' && r.days.length) p.push(`BYDAY=${DAY_CODES.filter((d) => r.days.includes(d)).join(',')}`)
  if (r.unit === 'MONTHLY' && r.monthDay) p.push(`BYDAY=${r.monthDay}`)
  if (r.end === 'after') p.push(`COUNT=${r.count}`)
  if (r.end === 'on' && r.until) p.push(`UNTIL=${r.until.replaceAll('-', '')}`)
  return p.join(';')
}

const list = (a: string[]) => (a.length < 2 ? (a[0] ?? '') : `${a.slice(0, -1).join(', ')} and ${a.at(-1)}`)

export function monthDayName(code: string) {
  const m = /^(-?\d)([A-Z]{2})$/.exec(code)
  return m ? `the ${ORDINALS[m[1]!] ?? m[1]} ${DAY_NAMES[DAY_CODES.indexOf(m[2]!)]}` : 'the same date'
}

export function describeRepeat(rule: string): string {
  const r = parseRepeat(rule)
  if (!r) return 'Custom repeat'
  const weekdays = r.days.length === 5 && !r.days.includes('SA') && !r.days.includes('SU')
  let s: string
  if (r.unit === 'WEEKLY' && weekdays && r.interval === 1) s = 'Every weekday'
  else {
    s = r.interval === 1 ? `Every ${UNIT_NAMES[r.unit]}` : `Every ${r.interval} ${UNIT_NAMES[r.unit]}s`
    if (r.days.length) s += ` on ${weekdays ? 'weekdays' : list(DAY_CODES.filter((d) => r.days.includes(d)).map((d) => DAY_NAMES[DAY_CODES.indexOf(d)]!))}`
    if (r.monthDay) s += ` on ${monthDayName(r.monthDay)}`
  }
  if (r.end === 'after') s += `, ${r.count} ${r.count === 1 ? 'time' : 'times'}`
  if (r.end === 'on') s += ` until ${DateTime.fromISO(r.until).setLocale('en-GB').toFormat('d LLL yyyy')}`
  return s
}

/** The choices for a monthly repeat that starts on this date. */
export function monthDayOptions(date: string): { code: string; label: string }[] {
  const d = DateTime.fromISO(date)
  if (!d.isValid) return [{ code: '', label: 'on the same date' }]
  const code = DAY_CODES[d.weekday - 1]!
  const nth = Math.ceil(d.day / 7)
  const out = [{ code: '', label: `on day ${d.day}` }]
  if (nth < 5) out.push({ code: `${nth}${code}`, label: `on ${monthDayName(`${nth}${code}`)}` })
  if (d.day + 7 > d.daysInMonth!) out.push({ code: `-1${code}`, label: `on ${monthDayName(`-1${code}`)}` })
  return out
}
