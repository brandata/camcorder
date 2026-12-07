// Dates come from the camera as local wall time with no zone: parse them as such.
export function parseLocal(s: string): Date {
  const [d, t = '00:00:00'] = s.split('T')
  const [y, m, day] = d.split('-').map(Number)
  const [hh, mm, ss] = t.split(':').map(parseFloat)
  return new Date(y, m - 1, day, hh, mm, Math.floor(ss || 0))
}

export const dayKey = (s: string) => s.slice(0, 10)

export function dayLabel(key: string): string {
  return parseLocal(key).toLocaleDateString(undefined, { weekday: 'long', year: 'numeric', month: 'long', day: 'numeric' })
}

export function shortDate(s: string): string {
  return parseLocal(s).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' })
}

export function timeLabel(s: string): string {
  return parseLocal(s).toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })
}

export function duration(ms: number | null | undefined): string {
  if (!ms) return ''
  const s = Math.round(ms / 1000)
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  const sec = String(s % 60).padStart(2, '0')
  return h ? `${h}:${String(m).padStart(2, '0')}:${sec}` : `${m}:${sec}`
}

export function longDuration(ms: number): string {
  const min = Math.round(ms / 60000)
  if (min < 1) return 'under a minute'
  if (min < 60) return `${min} min`
  return `${Math.floor(min / 60)} h ${min % 60} min`
}

export function bytes(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`
  if (n >= 1e6) return `${Math.round(n / 1e6)} MB`
  return `${Math.max(1, Math.round(n / 1e3))} KB`
}

export const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`

/** "Sat, Apr 11, 2026" — compact label for day pickers. */
export function dayOption(key: string): string {
  return parseLocal(key).toLocaleDateString(undefined, { weekday: 'short', year: 'numeric', month: 'short', day: 'numeric' })
}

/** "Apr 11, 2026", "Apr 11 – 14, 2026" or "Dec 30, 2025 – Jan 2, 2026". */
export function rangeName(from: string, to: string): string {
  const a = parseLocal(from)
  const b = parseLocal(to)
  if (from === to) return shortDate(from)
  const md = (d: Date) => d.toLocaleDateString(undefined, { month: 'short', day: 'numeric' })
  if (a.getFullYear() === b.getFullYear()) return `${md(a)} – ${md(b)}, ${b.getFullYear()}`
  return `${shortDate(from)} – ${shortDate(to)}`
}
