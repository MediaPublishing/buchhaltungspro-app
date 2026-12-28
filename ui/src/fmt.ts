/** Schreibweise der Beträge. Die Angaben kommen mit dem Land der Firma aus dem Rechenkern (land/mod.rs). */
export interface Geld { waehrung: string; zeichen: string; vorn: boolean; tausend: string; komma: string }
let geld: Geld = { waehrung: 'EUR', zeichen: '€', vorn: false, tausend: '.', komma: ',' }
/** Gilt ab jetzt für jeden Betrag. main.tsx ruft das bei jedem Zeichnen mit dem Land der geöffneten Firma auf. */
export const setGeld = (g: Geld) => { geld = g }

const ganz = (n: number, g: Geld) => String(n).replace(/\B(?=(\d{3})+$)/g, g.tausend)
const mitZeichen = (zahl: string, g: Geld) => (g.vorn ? `${g.zeichen} ${zahl}` : `${zahl} ${g.zeichen}`)
/** Betrag ohne Währung: "1.234,56" oder "1’234.56" */
export const money = (c: number, g = geld) => { const n = Math.abs(c); return `${c < 0 ? '−' : ''}${ganz(Math.floor(n / 100), g)}${g.komma}${String(n % 100).padStart(2, '0')}` }
/** Betrag mit der Währung der Firma */
export const eur = (c: number, g = geld) => mitZeichen(money(c, g), g)
/** Volle Beträge für Achsen und Kacheln */
export const eur0 = (c: number, g = geld) => { const n = Math.round(c / 100); return mitZeichen(`${n < 0 ? '−' : ''}${ganz(Math.abs(n), g)}`, g) }
/** Runde Grenze im Satz: "250 €" oder "CHF 400" */
export const rund = (c: number, g = geld) => (c % 100 ? eur(c, g) : eur0(c, g))
/** Währung für Felder */
export const zeichen = () => geld.zeichen
/** Kopf einer Spalte mit Beträgen ohne Zeichen. Andere Währungen als der Euro stehen dabei. */
export const spalte = (label: string) => (geld.waehrung === 'EUR' ? label : `${label} in ${geld.zeichen}`)
/** Steuersatz mit Komma: "8,1" */
export const satz = (n: number | string) => String(n).replace('.', ',')

/** So schreibt man die Währung neben einen Betrag. Eine fremde bleibt stehen, dann gilt die Eingabe als ungültig. */
const KURZ: Record<string, RegExp> = { EUR: /€|EUR/gi, CHF: /CHF|SFr\.?|Fr\./gi }
export const parseMoney = (s: string, g = geld): number | null => {
  let t = s.replace(KURZ[g.waehrung] ?? '', '').replace(/[\s'’‘`´]/g, '').replace(/\.[-–—]+$/, '').replace('−', '-')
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

/** Das Halbjahr gibt es nur, wo jemand halbjährlich mit dem Amt abrechnet */
export interface Period { mode: 'month' | 'quarter' | 'half' | 'year'; year: number; idx: number }
export const periodRange = (p: Period) => {
  const [a, b] = p.mode === 'year' ? [0, 11] : p.mode === 'half' ? [p.idx * 6, p.idx * 6 + 5] : p.mode === 'quarter' ? [p.idx * 3, p.idx * 3 + 2] : [p.idx, p.idx]
  return { from: toIso(new Date(p.year, a, 1)), to: toIso(new Date(p.year, b + 1, 0)) }
}
export const periodLabel = (p: Period) => (p.mode === 'year' ? `${p.year}` : p.mode === 'half' ? `${p.idx + 1}. Halbjahr ${p.year}` : p.mode === 'quarter' ? `${p.idx + 1}. Quartal ${p.year}` : `${MONTHS[p.idx]} ${p.year}`)

/** "1 Beleg", "3 Belege" */
export const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`
export const iban = (s: string) => s.replace(/(.{4})/g, '$1 ').trim()
