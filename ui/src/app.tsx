import { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react'
import { call, mod, type Json } from './host'
import type { Geld, Period } from './fmt'
import { faultOf, openReport } from './report'

/** `start` ist der Steuerschlüssel, mit dem eine Buchung auf diesem Konto beginnt, passend zum Steuerstatus */
export interface Account { no: string; name: string; kind: string; key: string; auto: string; usual: string; start: string; custom: number; used: number }
/** `ab` und `bis` begrenzen, wann der Satz gilt. Leer heißt ohne Grenze. */
export interface Tax { code: string; label: string; short: string; rate: number; kind: string; help: string; ab: string; bis: string }
export interface Wahl { id: string; label: string; text: string }
/** Regeln eines Landes. Alles davon steht im Rechenkern in land/, hier gibt es keine zweite Liste. */
export interface Land extends Geld {
  id: string; name: string; ort: string
  rahmen: [string, string][]; saetze: number[]; steuer: Tax[]
  status: Wahl[]; methoden: Wahl[]; perioden: [string, string][]; befreiungen: [string, string][]; formen: [string, string][]
  vorgabe_methode: string; vorgabe_periode: string
  /** Kennung, Reiter und voller Name jeder Auswertung */
  berichte: [string, string, string][];steuerbericht: string; ergebnisbericht: string
  funktionen: string[]
  geldstuecke: number[]; schein_ab: number; kleingeld: string; kasse: string[]
  hinweis: string; anlagen_hinweis: string; gwg: number | null; kleinbetrag: number
  /** Sätze für eigene Rechnungen mit ihrer Gültigkeit am Tag der Leistung */
  verkaufssaetze: { satz: number; ab: string; bis: string }[]
  rechnung: {
    faelle: { id: string; label: string; status: string[]; konto: string }[]; null_satz: boolean
    /** Erlöskonten zur Auswahl je Position, leer wo der Steuersatz das Konto bestimmt */
    konten: [string, string][]
    mahnung: { gebuehr: number; gebuehr_name: string; hinweis: string } | null
  }
  worte: Record<'steuer' | 'steuer_kurz' | 'uid' | 'uid_muster' | 'steuernummer' | 'meldung' | 'meldung_kurz' | 'kennzahl' | 'amt' | 'an_amt' | 'vom_amt' | 'dem_amt' | 'berater' | 'mit_berater' | 'den_berater' | 'kasse' | 'wohin' | 'empfaengersteuer' | 'anlage_klein' | 'kassenbuch' | 'portal' | 'ergebnis' | 'befreiung', string>
  texte: {
    steuer_frage: string; steuer_hilfe: string[]; melde_frage: string; melde_text: string; melde_hilfe: string[]; haken: [string, string] | null; formen: [string, string][]; iban: string
    status: [string, string][]; ziffer: string; ziffer_hilfe: string; ohne_abzug: string; keine_steuer: [string, string][]; schutz: string; aufbewahrung: string; datenschutz: string; speicherort: string
    kasse_leer: string; kasse_fuss: string; ruecklage: [string, string]; anlagen_fuss: string; nutzungsdauer: string; gewinn: [string, string]
  }
}
/** Bankkonten bucht der Kontoauszug, deshalb stehen sie nicht zur Wahl. Siehe `ist_bank` im Rechenkern. */
export const istBank = (a: { key: string }) => /^bank\d*$/.test(a.key)
/** Gibt es diese Funktion im Land? Dieselbe Liste sperrt auch der Rechenkern. */
export const kannLand = (l: Land, funktion: string) => l.funktionen.includes(funktion)
/** So nennen Banken im Land ihren Zugang im Netz */
export const banking = (l: Land) => (l.id === 'CH' ? 'E-Banking' : 'Online-Banking')
/** Steuersätze für eigene Rechnungen an diesem Tag, der Normalsatz zuerst */
export const saetzeAm = (l: Land, tag: string) => l.verkaufssaetze.filter((s) => (!s.ab || tag >= s.ab) && (!s.bis || tag <= s.bis)).map((s) => s.satz)
/** Hinweis zu einer Rechtsform */
export const formHinweis = (l: Land, form: string) => l.texte.formen.find(([f]) => form.startsWith(f))?.[1] ?? ''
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
  /** Steuerschlüssel im Land der Firma */
  taxes: Tax[]
  /** Buchungsland der Firma, nicht ihre Anschrift */
  land: Land
  laender: Land[]
  /** Region aus dem Betriebssystem, Vorgabe für neue Firmen */
  landVorgabe: string
  kann: (funktion: string) => boolean
  /** Währungen, die ein Beleg tragen kann */
  waehrungen: string[]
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

/** Umsatzsteuer-Status einer Firma, siehe `status` im Rechenkern (db.rs) */
export const vatStatus = (c: Json): 'regel' | 'klein' | 'befreit' | 'saldo' | 'keine' => c.status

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
