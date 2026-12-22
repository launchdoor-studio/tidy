import { describe, expect, it } from 'vitest'
import { bundle, layoutDay } from './layout'
import { describeRepeat, formatRepeat, monthDayOptions, parseRepeat } from './repeat'
import type { Item } from './types'
import { fileSize, joinArgs, minutes, seconds, splitArgs } from './words'

describe('arguments', () => {
  it('splits like a shell', () => {
    expect(splitArgs(`--a 'b c' "d \\"e\\"" f\\ g ""  h='i j'`)).toEqual(['--a', 'b c', 'd "e"', 'f g', '', 'h=i j'])
    expect(splitArgs('  ')).toEqual([])
    expect(splitArgs(String.raw`"C:\new"`)).toEqual([String.raw`C:\new`])
  })
  it('round-trips anything', () => {
    for (const a of [['x'], ['', "it's", '$HOME', 'a b', '"', '\\', 'new\nline', 'é']]) expect(splitArgs(joinArgs(a))).toEqual(a)
  })
})

describe('repeat rules', () => {
  it('round-trips what the form can express', () => {
    for (const r of ['FREQ=DAILY', 'FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH', 'FREQ=MONTHLY;BYDAY=-1FR', 'FREQ=YEARLY;COUNT=3', 'FREQ=DAILY;UNTIL=20261231', 'FREQ=MINUTELY;INTERVAL=15'])
      expect(formatRepeat(parseRepeat(r)!)).toBe(r)
  })
  it('refuses what it would lose', () => {
    for (const r of ['FREQ=MONTHLY;BYDAY=MO,TU;BYSETPOS=-1', 'FREQ=MONTHLY;BYMONTHDAY=1,15', 'FREQ=DAILY;BYDAY=MO', 'FREQ=MONTHLY;BYDAY=1MO,2TU']) expect(parseRepeat(r)).toBeNull()
  })
  it('reads naturally', () => {
    expect(describeRepeat('FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR')).toBe('Every weekday')
    expect(describeRepeat('FREQ=WEEKLY;INTERVAL=2;BYDAY=WE,MO')).toBe('Every 2 weeks on Monday and Wednesday')
    expect(describeRepeat('FREQ=MONTHLY;BYDAY=2TU;COUNT=1')).toBe('Every month on the second Tuesday, 1 time')
    expect(describeRepeat('FREQ=DAILY;UNTIL=20261231T235959')).toBe('Every day until 31 Dec 2026')
  })
  it('offers the monthly choices that fit the date', () => {
    expect(monthDayOptions('2026-12-24').map((o) => o.code)).toEqual(['', '4TH'])
    expect(monthDayOptions('2026-12-29').map((o) => o.code)).toEqual(['', '-1TU'])
    expect(monthDayOptions('2026-02-24').map((o) => o.code)).toEqual(['', '4TU', '-1TU'])
  })
})

describe('day layout', () => {
  const lay = (b: [number, number][]) => layoutDay(b.map(([from, to], i) => ({ item: i, from, to }))).sort((a, b) => a.item - b.item)
  it('never overlaps two blocks', () => {
    let seed = 7
    const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647
    const b = Array.from({ length: 150 }, () => { const f = Math.floor(rnd() * 1300); return [f, f + 15 + Math.floor(rnd() * 120)] as [number, number] })
    const p = lay(b)
    expect(p).toHaveLength(150)
    for (const x of p) for (const y of p) {
      if (x === y || x.top >= y.bottom || y.top >= x.bottom) continue
      const [l1, r1, l2, r2] = [x.col / x.cols, (x.col + x.span) / x.cols, y.col / y.cols, (y.col + y.span) / y.cols]
      expect(r1 <= l2 + 1e-9 || r2 <= l1 + 1e-9).toBe(true)
    }
  })
  it('gives lone blocks the full width', () => {
    expect(lay([[0, 30], [30, 60]]).map((p) => p.cols)).toEqual([1, 1])
    expect(lay([[0, 60], [0, 30], [0, 30], [40, 60]]).at(3)).toMatchObject({ col: 1, span: 2, cols: 3 })
  })
})

it('bundles frequent jobs only', () => {
  const mk = (id: string, n: number, status: string) => Array.from({ length: n }, () => ({ event_id: id, status }) as Item)
  const r = bundle([...mk('a', 3, 'upcoming'), ...mk('b', 40, 'succeeded'), ...mk('b', 1, 'failed')])
  expect(r.single).toHaveLength(3)
  expect(r.bundles).toMatchObject([{ count: 41, done: 40, status: 'failed' }])
})

it('formats sizes and durations', () => {
  expect([fileSize(12), fileSize(1500), fileSize(48_300_000)]).toEqual(['12 B', '1.5 kB', '48 MB'])
  expect([minutes(0), minutes(90), minutes(2880), seconds(45), seconds(90), seconds(3600)]).toEqual(['0m', '1h 30m', '2d', '45s', '1m 30s', '1h'])
})

it('reads clock times and lengths', async () => {
  const { parseClock, parseLength } = await import('./clock')
  expect(['9', '9am', '9:30 PM', '1830', '18:30', '12am', '12 pm', '0:05'].map(parseClock)).toEqual([540, 540, 1290, 1110, 1110, 0, 720, 5])
  expect(['', '25', '13pm', '9:75', 'noon'].map(parseClock)).toEqual([null, null, null, null, null])
  expect(['45', '1h 30m', '1.5h', '2d', '20 min', 'x', '1h x'].map(parseLength)).toEqual([45, 90, 90, 2880, 20, null, null])
})
