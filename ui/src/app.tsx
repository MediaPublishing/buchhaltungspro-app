import { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react'
import { call, mod, type Json } from './host'
import type { Period } from './fmt'
import { faultOf, openReport } from './report'

export interface Account { no: string; name: string; kind: string; key: string; auto: string; usual: string; custom: number; used: number }
export interface Tax { code: string; label: string; short: string; rate: number; kind: string; help: string }
export interface ToastOpts { action?: { label: string; run: () => void }; error?: boolean }
/** `body` steht unter dem Text und braucht ein breites Fenster, zum Beispiel für die Daten vor dem Senden */
export interface Ask { title: string; text?: React.ReactNode; body?: React.ReactNode; ok: string; danger?: boolean; date?: string; /** Nur eine Erklärung, es gibt nichts abzulehnen */ nurOk?: boolean }

/** Erledigte erste Schritte einer Firma */
export interface Setup { bank: boolean; tx: boolean; doc: boolean; address: boolean; booked: boolean }

export interface Ctx {
  company: Json
  companies: Json[]
  settings: Record<string, string>
  /** Erst gespeichert, dann angezeigt. Meldet Fehler selbst. */
  setSetting: (k: string, v: string) => Promise<void>
  accounts: Account[]
  taxes: Tax[]
  /** Was amtlich geprüft ist und was nicht, siehe core/src/pruefstand.rs */
  checks: Json[]
  counts: { documents: number; transactions: number; proposals: number; setup: Setup }
  /** Stand der automatischen Sicherung */
  vault: Json
  period: Period
  setPeriod: (p: Period) => void
  view: string
  params: Json
  go: (view: string, params?: Json) => void
  /** Nach jeder Änderung: Zähler, Konten und Firmendaten neu laden */
  bump: () => void
  tick: number
  toast: (text: string, o?: ToastOpts) => void
  /** Rückfrage. Liefert false, true oder das gewählte Datum. */
  ask: (a: Ask) => Promise<false | string>
  switchCompany: (id: number) => Promise<void>
  upload: (files: File[]) => void
  /** Lässt einen Ordner wählen und liest alle Belege darin ein */
  uploadFolder: () => void
  openImport: (f?: File) => void
  newCompany: () => void
}

export const AppContext = createContext<Ctx>(null as unknown as Ctx)
export const useApp = () => useContext(AppContext)

/** Ein Fehler im Programm, kein Hinweis zur Eingabe */
const isBug = (e: unknown) => e instanceof Error || (typeof e === 'string' && e.startsWith('Programmfehler'))
export const errText = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : 'Das hat nicht geklappt.')

/** Daten laden, neu bei Änderungen. Alte Daten bleiben stehen, bis neue da sind. */
export function useLoad<T = Json>(method: string | null, params: Record<string, unknown> = {}) {
  const { tick, company } = useApp()
  const [data, setData] = useState<T | null>(null)
  const [error, setError] = useState('')
  const [n, setN] = useState(0)
  const key = JSON.stringify([method, params])
  const seq = useRef(0)
  const lastKey = useRef('')
  useEffect(() => {
    if (!method) { setData(null); return }
    const my = ++seq.current
    if (lastKey.current.split(',')[0] !== key.split(',')[0]) setData(null)
    lastKey.current = key
    call<T>(method, params).then(
      (d) => { if (my === seq.current) { setData(d); setError('') } },
      (e) => { if (my === seq.current) setError(errText(e)) },
    )
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, tick, n, company.id])
  return { data, error, reload: useCallback(() => setN((x) => x + 1), []), setData }
}

/** Aktion mit Fehlermeldung als Hinweis */
export function useAction() {
  const { toast } = useApp()
  const [busy, setBusy] = useState(false)
  const run = useCallback(async <T,>(f: () => Promise<T>): Promise<T | undefined> => {
    setBusy(true)
    try { return await f() } catch (e) { toast(errText(e), { error: true, action: isBug(e) ? { label: 'Fehler melden', run: () => openReport('fehler', e instanceof Error ? faultOf(e) : null) } : undefined }); return undefined } finally { setBusy(false) }
  }, [toast])
  return { run, busy }
}

/** Befreiungen nach § 4 UStG ohne Vorsteuerabzug. Die Nummern kennt auch der Rechenkern, siehe EXEMPTIONS in tax.rs. */
export const EXEMPT: [string, string][] = [
  ['14', 'Heilberuf, zum Beispiel Arztpraxis oder Physiotherapie (Nr. 14)'], ['21', 'Unterricht und Bildung (Nr. 21)'], ['11', 'Versicherungen oder Bausparen vermitteln (Nr. 11)'], ['16', 'Pflege und Betreuung (Nr. 16)'],
  ['12', 'Vermietung von Wohnungen oder Grundstücken (Nr. 12)'], ['20', 'Kultur, zum Beispiel Theater oder Orchester (Nr. 20)'], ['8', 'Kredite und Finanzgeschäfte (Nr. 8)'], ['andere', 'Andere Befreiung nach § 4 UStG'],
]
/** Umsatzsteuer-Status einer Firma */
export const vatStatus = (c: Json): 'regel' | 'klein' | 'befreit' => (c.small_business === 1 ? 'klein' : c.vat_exempt ? 'befreit' : 'regel')

/** Pfeiltasten in Auswahlgruppen: Sie wählen die nächste Antwort, wie bei jedem Auswahlknopf auf dem Mac */
export const radioKeys = (e: React.KeyboardEvent<HTMLElement>) => {
  const d = ['ArrowDown', 'ArrowRight'].includes(e.key) ? 1 : ['ArrowUp', 'ArrowLeft'].includes(e.key) ? -1 : 0
  if (!d || e.altKey || mod(e)) return
  const l = [...e.currentTarget.querySelectorAll<HTMLElement>('[role=radio]')], i = l.indexOf(document.activeElement as HTMLElement)
  if (i < 0) return
  e.preventDefault(); e.stopPropagation()
  const next = l[(i + d + l.length) % l.length]
  next.focus(); next.click()
}
/** Von einer Auswahlgruppe ist nur die gewählte Antwort mit der Tabulatortaste erreichbar, ohne Wahl die erste */
export const radioTab = (on: boolean, i: number, any: boolean) => (on || (!any && i === 0) ? 0 : -1)

export const isTyping = (e: KeyboardEvent) => {
  const t = e.target as HTMLElement
  return t?.tagName === 'INPUT' || t?.tagName === 'TEXTAREA' || t?.tagName === 'SELECT'
}

export function useKeys(handler: (e: KeyboardEvent) => void) {
  const ref = useRef(handler)
  ref.current = handler
  useEffect(() => {
    const h = (e: KeyboardEvent) => { if (!document.querySelector('.scrim, .start')) ref.current(e) }
    window.addEventListener('keydown', h)
    return () => window.removeEventListener('keydown', h)
  }, [])
}
