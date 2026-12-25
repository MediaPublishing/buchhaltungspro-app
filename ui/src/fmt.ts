const nf = new Intl.NumberFormat('de-DE', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
const nf0 = new Intl.NumberFormat('de-DE', { maximumFractionDigits: 0 })

/** Cent als "1.234,56" */
export const money = (c: number) => nf.format(c / 100).replace('-', '−')
export const eur = (c: number) => `${money(c)} €`
/** Volle Euro für Achsen und Kacheln */
export const eur0 = (c: number) => `${nf0.format(Math.round(c / 100)).replace('-', '−')} €`

export const parseMoney = (s: string): number | null => {
  let t = s.replace(/[\s€']/g, '').replace('−', '-')
  const neg = t.startsWith('-') || t.endsWith('-')
  t = t.replace(/^[-+]|-$/g, '')
  if (!/^[\d.,]+$/.test(t)) return null
  const comma = t.lastIndexOf(','), dot = t.lastIndexOf('.')
  let dec = Math.max(comma, dot)
  if (comma < 0 && dot >= 0 && (t.length - dot - 1 === 3 || t.split('.').length > 2)) dec = -1
  const whole = (dec >= 0 ? t.slice(0, dec) : t).replace(/\D/g, '') || '0'
  const frac = dec >= 0 ? t.slice(dec + 1) : ''
  if (frac.length > 2 || /\D/.test(frac)) return null
  const v = parseInt(whole, 10) * 100 + parseInt(frac.padEnd(2, '0') || '0', 10)
  return neg ? -v : v
}

export const date = (iso: string) => (iso?.length >= 10 ? `${iso.slice(8, 10)}.${iso.slice(5, 7)}.${iso.slice(0, 4)}` : '')
export const dateTime = (iso: string) => `${date(iso)}, ${iso.slice(11, 16)} Uhr`

export const toIso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
export const today = () => toIso(new Date())

/** "3.12.", "03.12.26", "0312", "heute" -> ISO. Leer bleibt leer, Unsinn wird null. */
export const parseDate = (s: string, year = new Date().getFullYear()): string | null => {
  const t = s.trim().toLowerCase()
  if (!t) return ''
  if (t === 'heute') return today()
  if (t === 'gestern') return toIso(new Date(Date.now() - 864e5))
  let m = t.match(/^(\d{1,2})[.,/ -](\d{1,2})(?:[.,/ -](\d{4}|\d{2})?)?$/) ?? t.match(/^(\d{2})(\d{2})(\d{4}|\d{2})?$/)
  let y: number, mo: number, d: number
  if (m) { d = +m[1]; mo = +m[2]; y = m[3] ? +m[3] : year; if (y < 100) y += 2000 }
  else if ((m = t.match(/^(\d{4})-(\d{2})-(\d{2})$/))) { y = +m[1]; mo = +m[2]; d = +m[3] }
  else return null
  const x = new Date(y, mo - 1, d)
  return x.getFullYear() === y && x.getMonth() === mo - 1 && x.getDate() === d ? toIso(x) : null
}

export const addDays = (iso: string, n: number) => { const d = new Date(`${iso}T12:00`); d.setDate(d.getDate() + n); return toIso(d) }

export const MONTHS = ['Januar', 'Februar', 'März', 'April', 'Mai', 'Juni', 'Juli', 'August', 'September', 'Oktober', 'November', 'Dezember']

export interface Period { mode: 'month' | 'quarter' | 'year'; year: number; idx: number }
export const periodRange = (p: Period) => {
  const [a, b] = p.mode === 'year' ? [0, 11] : p.mode === 'quarter' ? [p.idx * 3, p.idx * 3 + 2] : [p.idx, p.idx]
  return { from: toIso(new Date(p.year, a, 1)), to: toIso(new Date(p.year, b + 1, 0)) }
}
export const periodLabel = (p: Period) => (p.mode === 'year' ? `${p.year}` : p.mode === 'quarter' ? `${p.idx + 1}. Quartal ${p.year}` : `${MONTHS[p.idx]} ${p.year}`)

/** "1 Beleg", "3 Belege" */
export const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`
export const iban = (s: string) => s.replace(/(.{4})/g, '$1 ').trim()
