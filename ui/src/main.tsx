import { Banknote, BookOpenText, Bot, Building2, CalendarCheck, ChartNoAxesColumn, Check, ChevronsUpDown, Coins, Download, FileDown, Files, History, House, Inbox as InboxIcon, ListChecks, Lock, Plus, ReceiptText, Search, Settings as Gear, Sparkles, TrendingDown, TrendingUp, Upload, Users, X, CircleHelp, MessageSquareText } from 'lucide-react'
import { StrictMode, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { AppContext, errText, isTyping, kannLand, useApp, useKeys, type Account, type Ask, type Ctx, type Land, type ToastOpts } from './app'
import { date, eur, plural, setGeld, today, type Period } from './fmt'
import { call, companyId, DEVICE, init, keyLabel, mod, pickFolder, reveal, setCompanyId, SHOW_FILE, start, toB64, viewReady, type Found, type Json } from './host'
import './styles.css'
import { Button, DateInput, Empty, Field, giveBack, IconButton, Logo, Modal, Page } from './ui'
import { Bank, ImportDialog, Tasks } from './views/Bank'
import { Cash } from './views/Cash'
import { Chat } from './views/Chat'
import { Closing } from './views/Closing'
import { Assets, Audit, Journal } from './views/Books'
import { Contacts } from './views/Contacts'
import { DocumentPage } from './views/Document'
import { Home, useSteps } from './views/Home'
import { Documents, Inbox, useSamples } from './views/Inbox'
import { InvoicePage, Invoices } from './views/Invoices'
import { Pay } from './views/Pay'
import { Plan } from './views/Plan'
import { Recurring } from './views/Recurring'
import { Export, Reports } from './views/Reports'
import { Settings, Shortcuts } from './views/Settings'
import { checkCrash, Guard, openReport, ReportDialog, seenView, watchFaults } from './report'
import { Start } from './views/Start'
import { HelpDialog, openHelp, searchFaq } from './help'
import { Umstieg } from './views/Umstieg'
import { Vorschlaege } from './views/Vorschlaege'
import { checkDaily, UpdateAsk, UpdateDialog } from './update'
import { VaultNote } from './views/Vault'

const VIEWS: Record<string, () => React.ReactNode> = { home: Home, inbox: Inbox, tasks: Tasks, bank: Bank, docs: Documents, doc: DocumentPage, invoices: Invoices, invoice: InvoicePage, contacts: Contacts, journal: Journal, reports: Reports, export: Export, assets: Assets, audit: Audit, settings: Settings, cash: Cash, closing: Closing, pay: Pay, plan: Plan, recurring: Recurring, umstieg: Umstieg, vorschlaege: Vorschlaege, chat: Chat }
const NAV: [string, string, typeof House][] = [['home', 'Übersicht', House], ['inbox', 'Belegeingang', InboxIcon], ['tasks', 'Aufgaben', ListChecks], ['bank', 'Bank', Banknote], ['docs', 'Belege', Files], ['invoices', 'Rechnungen', ReceiptText], ['contacts', 'Kontakte', Users], ['journal', 'Buchungen', BookOpenText], ['reports', 'Auswertungen', ChartNoAxesColumn]]
const NAV2: [string, string, typeof House][] = [['cash', 'Kasse', Coins], ['plan', 'Planung', TrendingUp], ['closing', 'Monatsabschluss', CalendarCheck], ['export', 'Export', FileDown], ['assets', 'Anlagen', TrendingDown], ['audit', 'Protokoll', History], ['settings', 'Einstellungen', Gear]]
/** Steht nur in der Leiste, solange Vorschläge warten oder offen sind */
const PROPOSALS: [string, string, typeof House] = ['vorschlaege', 'Vorschläge', Sparkles]
/** Steht nur in der Leiste, wenn ein AI-Anbieter gewählt ist */
const CHAT: [string, string, typeof House] = ['chat', 'AI-Chat', Bot]
/** Bereiche der Leiste im Land der Firma: Was es dort nicht gibt, fehlt, und die Kasse heißt, wie sie dort heißt */
const bereiche = (list: typeof NAV, l: Land) => list.filter(([id]) => id !== 'invoices' || kannLand(l, 'rechnungen')).map(([id, label, Icon]): (typeof NAV)[number] => [id, id === 'cash' ? l.worte.kasse : label, Icon])
/** Funktionen, ohne die ein Bildschirm im Land gesperrt ist. Der Rechenkern sperrt dieselben Aufrufe. */
const NUR_MIT: Record<string, string> = { invoices: 'rechnungen', invoice: 'rechnungen', recurring: 'rechnungen', pay: 'sepa' }
const PARENT: Record<string, string> = { doc: 'docs', invoice: 'invoices', recurring: 'invoices', pay: 'bank', umstieg: 'settings' }

function CompanyMenu() {
  const { company, companies, laender, switchCompany, newCompany } = useApp()
  // Bei Firmen in mehreren Ländern steht das Land dabei
  const rahmen = (c: Json) => { const l = laender.find((x) => x.id === c.land); return l && l.rahmen.length < 2 ? l.name : c.chart }
  const [open, setOpen] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!open) return
    const h = (e: MouseEvent) => { if (!box.current?.contains(e.target as Node)) setOpen(false) }
    window.addEventListener('mousedown', h)
    ;(box.current?.querySelector<HTMLElement>('[aria-checked=true]') ?? box.current?.querySelector<HTMLElement>('[role^=menuitem]'))?.focus()
    return () => window.removeEventListener('mousedown', h)
  }, [open])
  const shut = () => { setOpen(false); box.current?.querySelector('button')?.focus() }
  const keys = (e: React.KeyboardEvent) => {
    if (!open) { if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); e.stopPropagation(); setOpen(true) } return }
    const l = [...box.current!.querySelectorAll<HTMLElement>('[role^=menuitem]')], i = l.indexOf(document.activeElement as HTMLElement)
    const to = e.key === 'ArrowDown' ? (i + 1) % l.length : e.key === 'ArrowUp' ? (i - 1 + l.length) % l.length : e.key === 'Home' ? 0 : e.key === 'End' ? l.length - 1 : -1
    if (to >= 0) { e.preventDefault(); e.stopPropagation(); l[to].focus() }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); shut() }
    else if (e.key === 'Tab') setOpen(false)
  }
  return (
    <div className="company" ref={box} onKeyDown={keys}>
      <button type="button" aria-label={`Firma wechseln, aktuell ${company.name}`} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}><Logo size={28} /><span><b>{company.name}</b><small>{rahmen(company)}{company.is_demo ? ' · Demo' : ''}</small></span><ChevronsUpDown size={14} /></button>
      {open && <ul className="menu" role="menu" aria-label="Firmen">{companies.map((c) => <li key={c.id} role="none"><button type="button" role="menuitemradio" aria-checked={c.id === company.id} tabIndex={-1} onClick={() => { shut(); if (c.id !== company.id) switchCompany(c.id).catch(() => undefined) }}><Building2 size={15} /><span>{c.name}<small>{rahmen(c)}</small></span>{c.id === company.id && <Check size={15} />}</button></li>)}
        <li className="sep" role="none"><button type="button" role="menuitem" tabIndex={-1} onClick={() => { shut(); newCompany() }}><Plus size={15} /><span>Neue Firma</span></button></li></ul>}
    </div>
  )
}

const KIND: Record<string, string> = { beleg: 'Beleg', zahlung: 'Zahlung', kontakt: 'Kontakt', rechnung: 'Rechnung', konto: 'Konto', buchung: 'Buchung', aktion: 'Aktion', bereich: 'Gehe zu', hilfe: 'Hilfe' }

function Palette({ onClose, help }: { onClose: () => void; help: () => void }) {
  const { go, openImport, newCompany, setPeriod, uploadFolder, land, kann } = useApp()
  const [q, setQ] = useState('')
  const [hits, setHits] = useState<Json[]>([])
  const [i, setI] = useState(0)
  const ul = useRef<HTMLUListElement>(null)
  // Schon beim ersten Zeichnen merken, denn das Suchfeld holt sich den Fokus sofort
  const prev = useRef(document.activeElement as HTMLElement | null)
  useEffect(() => { const p = prev.current; return () => { giveBack(p) } }, [])
  const actions = useMemo(() => [
    ...bereiche([...NAV, ...NAV2], land).map(([id, l]) => ({ title: l, kind: 'bereich', run: () => go(id) })),
    ...(kann('rechnungen') ? [{ title: 'Neue Rechnung schreiben', run: () => go('invoice', { kind: 'rechnung' }) }, { title: 'Neues Angebot schreiben', run: () => go('invoice', { kind: 'angebot' }) }] : []), { title: 'Kontoauszug importieren', run: () => openImport() },
    ...(kann('sepa') ? [{ title: 'Lieferantenrechnungen bezahlen', run: () => go('pay') }] : []), ...(kann('rechnungen') ? [{ title: 'Wiederkehrende Rechnung anlegen', run: () => go('recurring', { new: true }) }] : []), { title: 'Kasse zählen', run: () => go('cash', { count: true }) }, { title: 'Sicherung einrichten oder prüfen', run: () => go('settings', { tab: 'daten' }) },
    { title: 'Neuer Kontakt', run: () => go('contacts', { new: true }) }, { title: 'Buchung von Hand', run: () => go('journal', { manual: true }) }, { title: 'Zeitraum festschreiben', run: () => go('journal', { lock: true }) },
    ...land.berichte.filter(([id]) => !['journal', 'kasse'].includes(id)).map(([id, l, titel]) => ({ title: id === land.steuerbericht ? land.worte.meldung : ['susa', 'zm'].includes(id) ? titel : l, run: () => go('reports', { id }) })),
    { title: 'Ganzen Ordner mit Belegen einlesen', run: uploadFolder }, { title: 'Vorschläge der AI prüfen', run: () => go('vorschlaege') }, { title: 'AI-Chat öffnen', run: () => go('chat') }, { title: 'AI-Zugriff einrichten', run: () => go('settings', { tab: 'ai' }) },
    { title: 'Umstieg: Daten aus einem anderen Programm übernehmen', run: () => go('umstieg') }, { title: 'Hilfe und häufige Fragen', run: () => openHelp() },
    { title: 'Neue Firma', run: newCompany }, { title: 'Tastaturkürzel anzeigen', run: help }, { title: 'Fehler melden', run: () => openReport('fehler') }, { title: 'Idee vorschlagen', run: () => openReport('idee') },
  ], [go, openImport, newCompany, uploadFolder, help, land, kann])
  useEffect(() => {
    let live = true
    const t = setTimeout(() => { if (q.trim().length > 1) call('search', { q }).then((r) => live && setHits(r), () => live && setHits([])); else setHits([]) }, 120)
    return () => { live = false; clearTimeout(t) }
  }, [q])
  const found = actions.filter((a) => q.trim() && a.title.toLowerCase().includes(q.trim().toLowerCase())).slice(0, 4)
  const faq = q.trim().length > 2 ? searchFaq(q, land).slice(0, 3).map((f) => ({ kind: 'hilfe', id: f.id, title: f.frage, run: () => openHelp(f.id) })) : []
  const rows: Json[] = q.trim() ? [...found.map((a) => ({ kind: 'aktion', ...a })), ...hits, ...faq] : actions.map((a) => ({ kind: 'aktion', ...a }))
  useEffect(() => setI(0), [q, hits])
  useEffect(() => { ul.current?.children[i]?.scrollIntoView({ block: 'nearest' }) }, [i])
  const openHit = (h?: Json) => {
    if (!h) return
    onClose()
    if (h.run) h.run()
    else if (h.kind === 'beleg') go(h.status === 'neu' ? 'inbox' : 'doc', { id: h.id })
    else if (h.kind === 'zahlung') go(h.status === 'offen' ? 'tasks' : 'bank', { id: h.id, q: h.title })
    else if (h.kind === 'kontakt') go('contacts', { id: h.id })
    else if (h.kind === 'rechnung') go('invoice', { id: h.id })
    else if (h.kind === 'konto') go('reports', { id: 'konto', account: h.id })
    else { setPeriod({ mode: 'month', year: +h.date.slice(0, 4), idx: +h.date.slice(5, 7) - 1 }); go('journal', { id: h.id }) }
  }
  return (
    <div className="scrim top" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose() }}>
      <div className="palette" role="dialog" aria-modal="true" aria-label="Suche">
        <div className="palette-in"><Search size={18} /><input autoFocus value={q} aria-label="Suchen" role="combobox" aria-expanded={rows.length > 0} aria-autocomplete="list" aria-controls="treffer" aria-activedescendant={rows[i] ? `treffer-${i}` : undefined} placeholder="Name, Betrag, Rechnungsnummer, Konto oder Aktion" spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => {
          if (e.key === 'Escape') onClose()
          else if (e.key === 'ArrowDown') { e.preventDefault(); setI((x) => Math.min(rows.length - 1, x + 1)) }
          else if (e.key === 'ArrowUp') { e.preventDefault(); setI((x) => Math.max(0, x - 1)) }
          else if (e.key === 'Enter') { e.preventDefault(); openHit(rows[i]) }
          else if (e.key === 'Tab') e.preventDefault()
        }} /></div>
        <p className="sr" role="status">{q.trim() ? plural(rows.length, 'Treffer', 'Treffer') : ''}</p>
        <ul ref={ul} id="treffer" role="listbox" aria-label="Treffer">{rows.map((h, n) => <li key={`${h.kind}${h.id ?? h.title}`} role="none"><button type="button" role="option" id={`treffer-${n}`} aria-selected={n === i} tabIndex={-1} className={n === i ? 'on' : ''} onMouseMove={() => setI(n)} onClick={() => openHit(h)}><small>{KIND[h.kind]}</small><span><b>{h.title.charAt(0).toUpperCase() + h.title.slice(1)}</b>{h.detail && <em>{h.detail}</em>}</span>{h.amount !== undefined && <span className="num">{eur(h.amount)}</span>}</button></li>)}
          {q.trim().length > 1 && !rows.length && <li className="none" role="none">Nichts gefunden zu „{q}“</li>}</ul>
      </div>
    </div>
  )
}

function DemoNote() {
  const { newCompany } = useApp()
  const samples = useSamples()
  return <div className="demo-note"><b>Demo-Firma</b><span>Alle Daten sind erfunden. Probiere gefahrlos alles aus.</span><button type="button" className="link" onClick={samples.save}>Beispieldateien sichern</button><button type="button" className="link" onClick={newCompany}>Eigene Firma anlegen</button></div>
}

/** Begleitet eine neue Firma in jedem Bereich, bis alles Wichtige erledigt ist */
function NextStep() {
  const { go } = useApp()
  const s = useSteps()
  if (!s?.next) return null
  return <button type="button" className="next-step" onClick={() => go('home')}><small>Erste Schritte, {s.done} von {s.steps.length}</small><i><b style={{ width: `${(s.done / s.steps.length) * 100}%` }} /></i><span>Als Nächstes: {s.next.title}</span></button>
}

function AskDialog({ a, done }: { a: Ask; done: (r: false | string) => void }) {
  const [d, setD] = useState(a.date ?? '')
  const latest = useRef(d)
  latest.current = d
  // Ein ungültiges Datum bleibt rot stehen und bucht nichts
  const ok = () => { if (!a.date) return done('ok'); setTimeout(() => { if (!document.querySelector('.modal [aria-invalid=true]')) done(latest.current) }, 0) }
  return <Modal size={a.body ? 'big' : ''} title={a.title} onClose={() => done(false)} foot={<>{!a.nurOk && <Button onClick={() => done(false)}>Abbrechen</Button>}<Button kind={a.danger ? 'danger' : 'primary'} onClick={ok}>{a.ok}</Button></>}>{a.text && <p>{a.text}</p>}{a.body}{a.date !== undefined && <Field label="Buchungsdatum" hint={`Vorschlag: ${date(a.date)}`}>{(id) => <DateInput id={id} value={d} onCommit={setD} />}</Field>}</Modal>
}

interface Toast extends ToastOpts { id: number; text: string }
interface Boot { companies: Json[]; settings: Record<string, string>; lists: Json; land_vorgabe: string }

/** Zeigt statt des Bildschirms, dass es die Funktion im Land der Firma noch nicht gibt */
function Gesperrt() {
  const { land, go } = useApp()
  return <Page title="Noch nicht verfügbar"><Empty icon={<Lock size={30} />} title={`Für Firmen ${land.ort} gibt es das noch nicht`} action={<Button onClick={() => go('home')}>Zur Übersicht</Button>}>Rechnungen schreibst du vorerst in einem anderen Programm. Lade sie danach als Beleg hoch, dann sind sie gebucht wie jede andere Einnahme.</Empty></Page>
}

/** Eine XML-Datei kann eine E-Rechnung oder ein Kontoauszug sein. Das entscheidet das Wurzelelement. */
const isInvoice = async (f: File) => /\.xml$/i.test(f.name) && /<(\w+:)?(CrossIndustryInvoice|Invoice|CreditNote)[\s>]/.test(await f.slice(0, 8192).text())

const parseView = (s: string): [string, Json] => {
  const [v, qs] = s.split('?')
  return [VIEWS[v] ? v : 'home', Object.fromEntries([...new URLSearchParams(qs ?? '')].map(([k, x]) => [k, /^\d+$/.test(x) && k !== 'account' ? +x : x]))]
}
const lastMonth = (c?: Json): Period => {
  const t = today(), l: string = c?.last_activity && c.last_activity < t ? c.last_activity : t
  return { mode: 'month', year: +l.slice(0, 4), idx: +l.slice(5, 7) - 1 }
}

/** Zeigt, welche Datei gelesen wird, und erklärt eine ungewöhnlich lange Wartezeit */
function Reading({ n, of, name, stop }: { n: number; of: number; name: string; stop?: () => void }) {
  const [slow, setSlow] = useState(false)
  useEffect(() => { const t = setTimeout(() => setSlow(true), 5000); return () => clearTimeout(t) }, [])
  return <div className="toast"><span className="spinner" /><span>Lese {name}{of > 1 && ` (${n} von ${of})`}{slow && '. Manchmal richtet dein ' + DEVICE + ' die Texterkennung erst ein, das kann eine Minute dauern. Du kannst weiterarbeiten.'}</span>{stop && <button type="button" className="link" onClick={stop}>Anhalten</button>}</div>
}

/** Prüfskripte laufen je Laden des Fensters genau einmal */
const runTest = () => { const w = window as Json, t = w.__TEST__; w.__TEST__ = undefined; t?.() }

function Shell({ boot, first }: { boot: Boot; first: { id: number; accounts: Account[]; counts: Ctx['counts']; vault: Json; view?: string; files?: File[] } }) {
  const [companies, setCompanies] = useState(boot.companies)
  const [settings, setSettings] = useState(boot.settings)
  const [cid, setCid] = useState(first.id)
  const [accounts, setAccounts] = useState(first.accounts)
  const [counts, setCounts] = useState(first.counts)
  const [vault, setVault] = useState(first.vault)
  const company = companies.find((c) => c.id === cid) ?? companies[0]
  const laender = boot.lists.laender as Land[], land = laender.find((l) => l.id === company.land) ?? laender[0]
  // Vor allem anderen, damit jeder Betrag in diesem Durchgang die Währung der Firma trägt
  setGeld(land)
  const kann = useCallback((f: string) => kannLand(land, f), [land])
  const leiste = useMemo(() => [bereiche(NAV, land), bereiche(NAV2, land)], [land])
  const [[view, params, nav], setView] = useState<[string, Json, number]>(() => [...parseView(first.view || start.view || 'home'), 0])
  const [period, setPeriod] = useState<Period>(() => lastMonth(company))
  const [tick, setTick] = useState(0)
  const [toasts, setToasts] = useState<Toast[]>([])
  const [question, setQuestion] = useState<{ a: Ask; done: (r: false | string) => void } | null>(null)
  const [importing, setImporting] = useState<{ file?: File } | null>(null)
  const [overlay, setOverlay] = useState<'palette' | 'help' | 'guide' | 'wizard' | 'update' | ''>(start.view.includes('dialog=palette') ? 'palette' : start.view.includes('dialog=wizard') ? 'wizard' : start.view.includes('dialog=help') ? 'help' : start.view.includes('dialog=guide') ? 'guide' : '')
  const [topic, setTopic] = useState<string | undefined>()
  const [found, setFound] = useState<Found | null>(null)
  const [updated, setUpdated] = useState(false)
  const [reading, setReading] = useState<{ n: number; of: number; name: string; stop?: () => void } | null>(null)
  const stop = useRef(false)
  const [drag, setDrag] = useState(false)
  const seq = useRef(0)
  const viewRef = useRef(view)
  viewRef.current = view
  seenView(view)

  const toast = useCallback((text: string, o: ToastOpts = {}) => {
    const id = ++seq.current
    setToasts((t) => [...t.slice(-2), { id, text, ...o }])
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), o.action ? 9000 : o.error ? 8000 : 4500)
  }, [])
  const go = useCallback((v: string, p: Json = {}) => {
    // Offene Eingaben erst übernehmen, sonst gehen sie mit der Ansicht verloren
    const el = document.activeElement as HTMLElement | null
    if (el?.closest('main')) el.blur()
    setView(([, , n]) => [v, p, n + 1]); setOverlay('')
  }, [])
  const saving = useRef<Promise<void>>(Promise.resolve())
  const refresh = useCallback(async (): Promise<Boot> => {
    // Sonst käme ein Wert zurück, der gerade überschrieben wird
    const before = saving.current
    await before
    const [b, a, c, v] = await Promise.all([call<Boot>('bootstrap'), call<Account[]>('accounts'), call('counts'), call('vault.status')])
    if (saving.current !== before) return refresh()
    setCompanies(b.companies); setSettings(b.settings); setAccounts(a); setCounts(c); setVault(v)
    return b
  }, [])
  const bump = useCallback(() => { setTick((t) => t + 1); refresh().catch((e) => toast(errText(e), { error: true })) }, [refresh, toast])
  // Erst gespeichert, dann angezeigt. Scheitert das Speichern, erfährt es der Aufrufer.
  const store = useCallback((k: string, v: string) => {
    // Nacheinander speichern, damit sich schnelles Umschalten nicht überholt
    const done = saving.current.then(() => call('setting.set', { key: k, value: v })).then(() => setSettings((s) => ({ ...s, [k]: v })))
    saving.current = done.catch(() => undefined)
    return done
  }, [])
  const setSetting = useCallback((k: string, v: string) => store(k, v).catch((e) => toast(`Die Einstellung ließ sich nicht speichern und bleibt, wie sie war. ${errText(e)}`, { error: true })), [store, toast])
  const switchCompany = useCallback(async (id: number) => {
    const before = companyId()
    setCompanyId(id)
    let b: Boot
    // Klappt der Wechsel nicht, arbeitet alles mit der bisherigen Firma weiter
    try { b = await refresh() } catch (e) { setCompanyId(before); toast(errText(e), { error: true }); throw e }
    setCid(id); setPeriod(lastMonth(b.companies.find((c) => c.id === id))); setToasts([]); go('home')
    await call('setting.set', { key: 'company', value: String(id) })
  }, [refresh, go, toast])
  const openImport = useCallback((file?: File) => setImporting({ file }), [])
  const newCompany = useCallback(() => setOverlay('wizard'), [])
  const ask = useCallback((a: Ask) => new Promise<false | string>((done) => setQuestion({ a, done: (r) => { setQuestion(null); done(r) } })), [])

  const ai = !!settings['ki:anbieter']
  /** Liest Belege nacheinander ein. Ein ganzer Ordner lässt sich anhalten und sammelt seine Fehler in einem Hinweis. */
  const intake = useCallback(async (docs: { name: string; send: (company: number) => Promise<Json> }[], folder: boolean) => {
    let firstId = 0, added = 0, dup = 0, dupId = 0, unread = 0
    const failed: string[] = []
    // Alle Dateien gehören zu der Firma, in der sie abgelegt wurden
    const target = companyId()
    stop.current = false
    for (const [i, f] of docs.entries()) {
      if (folder && stop.current) break
      setReading({ n: i + 1, of: docs.length, name: f.name, stop: folder ? () => { stop.current = true } : undefined })
      try {
        const r = await f.send(target)
        if (r.duplicate) { dup++; dupId = r.id } else { added++; firstId ||= r.id; if (r.unread) unread++ }
      } catch (e) { if (folder) failed.push(f.name); else toast(errText(e), { error: true }) }
    }
    setReading(null)
    if (failed.length) toast(`${plural(failed.length, 'Datei ließ', 'Dateien ließen')} sich nicht lesen: ${failed.slice(0, 3).join(', ')}${failed.length > 3 ? ` und ${failed.length - 3} weitere` : ''}.`, { error: true })
    if (companyId() !== target) {
      if (added) toast(`${plural(added, 'Beleg liegt', 'Belege liegen')} in der vorigen Firma im Belegeingang.`)
      return
    }
    if (docs.length && (added || dup)) {
      bump()
      if (added) {
        if (unread) toast(`${plural(unread, 'Beleg ist', 'Belege sind')} gespeichert, aber nicht ganz gelesen. Im Belegeingang startest du das Lesen noch einmal.`, { error: true })
        if (added > unread || dup) toast(`${added > unread ? `${plural(added - unread, 'Beleg gelesen', 'Belege gelesen')}.` : ''}${dup ? ` ${dup} ${dup === 1 ? 'war' : 'waren'} schon da.` : ''}`, ai && added > unread ? { action: { label: 'Konten von AI vorschlagen lassen', run: () => go('inbox', { id: firstId, ki: 1 }) } } : {})
        go('inbox', { id: firstId })
      } else toast(dup === 1 ? 'Diesen Beleg gibt es schon.' : 'Diese Belege gibt es schon.', { action: { label: 'Öffnen', run: () => go('doc', { id: dupId }) } })
    }
  }, [bump, go, toast, ai])
  const upload = useCallback(async (files: File[]) => {
    const bills = await Promise.all(files.map(isInvoice))
    const stmt = files.find((f, i) => /\.(csv|xml|camt|txt)$/i.test(f.name) && !bills[i])
    const docs = files.filter((f, i) => bills[i] || !/\.(csv|xml|camt|txt)$/i.test(f.name))
    await intake(docs.map((f) => ({ name: f.name, send: async (company) => call('doc.import', { company, name: f.name, b64: await toB64(f) }) })), false)
    if (stmt) setImporting({ file: stmt })
  }, [intake])
  const uploadFolder = useCallback(async () => {
    try {
      const path = await pickFolder()
      if (!path) return
      const { files, more } = await call<{ files: string[]; more: boolean }>('ordner.liste', { path })
      if (!files.length) return toast('In diesem Ordner liegen keine Belege. Ich lese PDF, XML, JPG, PNG, HEIC und TIFF.')
      if (more && !(await ask({ title: 'Sehr viele Dateien', text: 'Ich lese die ersten 500 Belege aus diesem Ordner. Lege den Rest danach in einen eigenen Ordner.', ok: '500 einlesen' }))) return
      await intake(files.map((name) => ({ name: name.split('/').pop()!, send: (company) => call('ordner.beleg', { company, path, name }) })), true)
    } catch (e) { toast(errText(e), { error: true }) }
  }, [intake, ask, toast])

  // Belegordner und wiederkehrende Rechnungen arbeiten im Hintergrund und melden sich so
  useEffect(() => {
    window.addEventListener('bp-changed', bump)
    // Der Stand der Sicherung ändert sich auch ohne Zutun
    const t = setInterval(() => call('vault.status').then(setVault, () => undefined), 60000)
    return () => { window.removeEventListener('bp-changed', bump); clearInterval(t) }
  }, [bump])

  useEffect(() => { checkCrash((f) => toast('Beim letzten Mal ist ein Programmfehler passiert. Magst du ihn melden?', { action: { label: 'Melden', run: () => openReport('absturz', f) } })) }, [toast])

  // Neue Version: von selbst nur ein Knopf in der Leiste, nach eigener Suche gleich das Fenster
  useEffect(() => { const h = (e: Event) => { const d = (e as CustomEvent).detail; setFound(d.found); setUpdated(false); if (d.open) setOverlay('update') }; window.addEventListener('bp-update', h); const stop = checkDaily(); return () => { window.removeEventListener('bp-update', h); stop() } }, [])

  // Hilfe aus jedem Bildschirm, aus der Suche mit einer bestimmten Frage
  useEffect(() => { const h = (e: Event) => { setTopic((e as CustomEvent).detail?.faq); setOverlay('guide') }; window.addEventListener('bp-help', h); return () => window.removeEventListener('bp-help', h) }, [])

  // Belege, die schon beim Einrichten gewählt wurden
  const early = useRef(first.files)
  useEffect(() => { const l = early.current; early.current = undefined; if (l?.length) upload(l) }, [upload])

  // Dateien überall ins Fenster ziehen
  useEffect(() => {
    let depth = 0
    const has = (e: DragEvent) => e.dataTransfer?.types.includes('Files')
    const enter = (e: DragEvent) => { if (has(e)) { e.preventDefault(); depth++; setDrag(true) } }
    const over = (e: DragEvent) => { if (has(e)) { e.preventDefault(); e.dataTransfer!.dropEffect = 'copy' } }
    const leave = (e: DragEvent) => { if (has(e) && --depth <= 0) { depth = 0; setDrag(false) } }
    const drop = (e: DragEvent) => { e.preventDefault(); depth = 0; setDrag(false); const f = [...(e.dataTransfer?.files ?? [])]; if (!f.length) return; if (viewRef.current === 'umstieg') window.dispatchEvent(new CustomEvent('bp-umstieg', { detail: f })); else upload(f) }
    window.addEventListener('dragenter', enter); window.addEventListener('dragover', over); window.addEventListener('dragleave', leave); window.addEventListener('drop', drop)
    return () => { window.removeEventListener('dragenter', enter); window.removeEventListener('dragover', over); window.removeEventListener('dragleave', leave); window.removeEventListener('drop', drop) }
  }, [upload])

  const theme = start.theme || settings.theme || 'system'
  useEffect(() => {
    const m = matchMedia('(prefers-color-scheme: dark)')
    const set = () => { document.documentElement.dataset.theme = theme === 'system' ? (m.matches ? 'dark' : 'light') : theme }
    set(); m.addEventListener('change', set)
    return () => m.removeEventListener('change', set)
  }, [theme])

  const picker = useRef<HTMLInputElement>(null)
  useKeys((e) => {
    if (e.key === 'F1') { e.preventDefault(); openHelp() }
    else if (mod(e) && !e.altKey && !(e.metaKey && e.ctrlKey)) {
      const k = e.key.toLowerCase()
      if (k === 'k' || k === 'f') { e.preventDefault(); setOverlay('palette') }
      else if (/^[1-9]$/.test(k)) { e.preventDefault(); const n = leiste[0][+k - 1]; if (n) go(n[0]) }
      else if (k === 'o') { e.preventDefault(); picker.current?.click() }
      else if (k === 'i') { e.preventDefault(); openImport() }
      else if (k === 'n') { e.preventDefault(); if (kann('rechnungen')) go('invoice', { kind: 'rechnung' }) }
      else if (k === ',') { e.preventDefault(); go('settings') }
      else if (k === 'z' && !e.shiftKey && !isTyping(e)) { const t = [...toasts].reverse().find((x) => x.action?.label === 'Rückgängig'); if (t) { e.preventDefault(); setToasts((l) => l.filter((x) => x.id !== t.id)); t.action!.run() } }
    } else if (e.key === '?' && !isTyping(e)) { e.preventDefault(); setOverlay('help') }
  })

  // Prüfbilder: warten, bis nichts mehr lädt
  useEffect(() => {
    if (!start.check || start.script) return
    let calm = 0
    const t = setInterval(() => {
      const busy = document.querySelector('.loading') || [...document.images].some((i) => !i.complete) || [...document.querySelectorAll('.sheet')].some((s) => !s.querySelector('img'))
      calm = busy ? 0 : calm + 1
      if (calm === 5) { clearInterval(t); viewReady() }
    }, 150)
    return () => clearInterval(t)
  }, [])
  useEffect(() => {
    const note = sessionStorage.getItem('hinweis')
    if (note) { sessionStorage.removeItem('hinweis'); toast(note, { action: { label: SHOW_FILE, run: () => reveal() } }) }
    runTest()
  }, [toast])

  const ctx: Ctx = { company, companies, settings, setSetting, accounts, taxes: land.steuer, land, laender, landVorgabe: boot.land_vorgabe, kann, waehrungen: boot.lists.waehrungen, checks: boot.lists.checks, counts, vault, period, setPeriod, view, params, go, bump, tick, toast, ask, switchCompany, upload, uploadFolder, openImport, newCompany }
  const View = NUR_MIT[view] && !kann(NUR_MIT[view]) ? Gesperrt : VIEWS[view] ?? Home
  const item = ([id, label, Icon]: (typeof NAV)[number], n?: number) => {
    const c = id === 'inbox' ? counts.documents : id === 'tasks' ? counts.transactions : id === 'vorschlaege' ? counts.proposals : 0
    const on = (PARENT[view] ?? view) === id
    return <button key={id} type="button" className={on ? 'on' : ''} aria-current={on ? 'page' : undefined} aria-label={c > 0 ? `${label}, ${c} offen` : undefined} title={n ? keyLabel(`⌘${n}`) : id === 'settings' ? keyLabel('⌘,') : undefined} onClick={() => go(id)}><Icon size={17} /><span>{label}</span>{c > 0 && <b>{c}</b>}</button>
  }
  return (
    <AppContext.Provider value={ctx}>
      <div className="app" style={overlay === 'wizard' ? { display: 'none' } : undefined}>
        <aside>
          <div className="drag" data-tauri-drag-region />
          <CompanyMenu />
          <button type="button" className="find" onClick={() => setOverlay('palette')}><Search size={15} /><span>Suchen</span><kbd>{keyLabel('⌘K')}</kbd></button>
          <nav aria-label="Bereiche">{leiste[0].map((n, i) => item(n, i + 1))}{(counts.proposals > 0 || view === 'vorschlaege') && item(PROPOSALS)}{(!!settings['ki:anbieter'] || view === 'chat') && item(CHAT)}<hr />{leiste[1].map((n) => item(n))}</nav>
          <i className="grow" />
          {company.is_demo === 1 ? <DemoNote /> : <NextStep />}
          <VaultNote />
          <div className="foot-row">{found && !updated && <button type="button" className="help new-version" onClick={() => setOverlay('update')}><Download size={15} /><span>Version {found.version} ist da</span></button>}
            <button type="button" className="help" onClick={() => openReport()}><MessageSquareText size={15} /><span>Rückmeldung</span></button>
            <button type="button" className="help" onClick={() => openHelp()}><CircleHelp size={15} /><span>Hilfe</span></button></div>
        </aside>
        <main key={`${cid}/${nav}`} tabIndex={-1}><View /></main>
        <p id="zeile" hidden>Eingabetaste öffnet den Eintrag</p>
      </div>
      <input ref={picker} type="file" hidden multiple accept=".pdf,.xml,.jpg,.jpeg,.png,.heic,.heif,.tif,.tiff" onChange={(e) => { upload([...(e.target.files ?? [])]); e.target.value = '' }} />
      {importing && <ImportDialog file={importing.file} onClose={() => setImporting(null)} />}
      {overlay === 'palette' && <Palette onClose={() => setOverlay('')} help={() => setOverlay('help')} />}
      {overlay === 'help' && <Modal size="big" title="Tastaturkürzel" onClose={() => setOverlay('')}><Shortcuts /></Modal>}
      {overlay === 'guide' && <HelpDialog key={topic} view={view} faq={topic} shortcuts={() => setOverlay('help')} onClose={() => setOverlay('')} />}
      {overlay === 'update' && found && <UpdateDialog found={found} onClose={() => setOverlay('')} onDone={() => setUpdated(true)} />}
      {overlay === 'wizard' && <Start laender={laender} vorgabe={boot.land_vorgabe} onClose={() => setOverlay('')} onDone={async (id, files, demo) => { await switchCompany(id); if (demo) go('inbox'); if (files.length) upload(files) }} />}
      <UpdateAsk store={store} />
      {question && <AskDialog key={question.a.title} a={question.a} done={question.done} />}
      {drag && <div className="drop-over"><div><Upload size={40} /><h2>Hier loslassen</h2><p>{view === 'umstieg' ? 'Ich erkenne, was darin steckt, und zeige dir alles zur Prüfung.' : 'PDF, Fotos und E-Rechnungen landen im Belegeingang, CSV und CAMT.053 beim Bankimport.'}</p></div></div>}
      <div className="toasts" role="status" aria-live="polite">
        {reading && <Reading key={reading.n} {...reading} />}
        {toasts.map((t) => <div key={t.id} role={t.error ? 'alert' : undefined} className={`toast ${t.error ? 'error' : ''}`}><span>{t.text}</span>{t.action && <button type="button" className="link" onClick={() => { setToasts((l) => l.filter((x) => x.id !== t.id)); t.action!.run() }}>{t.action.label}{t.action.label === 'Rückgängig' && <kbd>{keyLabel('⌘Z')}</kbd>}</button>}<IconButton label="Hinweis schließen" onClick={() => setToasts((l) => l.filter((x) => x.id !== t.id))}><X size={14} /></IconButton></div>)}
      </div>
    </AppContext.Provider>
  )
}

/** Die Rückmeldung funktioniert überall, auch vor der ersten Firma und nach einem Fehler */
function ReportHost() {
  const [open, setOpen] = useState<Json | null>(null)
  useEffect(() => { const f = (e: Event) => setOpen((e as CustomEvent).detail); window.addEventListener('bp-report', f); return () => window.removeEventListener('bp-report', f) }, [])
  return open && <ReportDialog kind={open.kind} fault={open.fault} onClose={() => setOpen(null)} />
}
const Whole = () => <><Guard><Root /></Guard><ReportHost /></>
watchFaults()

function Root() {
  const [ready, setReady] = useState<Json | null>(null)
  const [error, setError] = useState('')
  const [slow, setSlow] = useState(false)
  const [fresh, setFresh] = useState<Boot | null>(null)
  const open = useCallback(async (want?: number, view?: string, files?: File[]) => {
    if (want) await call('setting.set', { key: 'company', value: String(want) })
    const boot = await call<Boot>('bootstrap')
    if (!boot.companies.length) return setFresh(boot)
    const id = boot.companies.find((c) => String(c.id) === boot.settings.company)?.id ?? boot.companies[0].id
    setCompanyId(id)
    const [accounts, counts, vault] = await Promise.all([call<Account[]>('accounts'), call('counts'), call('vault.status')])
    setReady({ boot, first: { id, accounts, counts, vault, view, files } })
  }, [])
  useEffect(() => {
    document.documentElement.dataset.theme = start.theme || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')
    const t = setTimeout(() => setSlow(true), 700)
    init().then(() => open()).catch((e) => setError(errText(e)))
    return () => clearTimeout(t)
  }, [open])
  useEffect(() => { if (fresh) { runTest(); if (start.check && !start.script) setTimeout(viewReady, 400) } }, [fresh])
  if (ready) return <Shell {...ready} />
  if (fresh) return <Start first laender={fresh.lists.laender} vorgabe={fresh.land_vorgabe} onDone={(id, files, demo) => open(id, demo ? 'inbox' : 'home', files)} />
  return <div className="splash" data-tauri-drag-region><Logo size={56} />{error ? <><h1>Der Start hat nicht geklappt</h1><p>{error}</p><Button onClick={() => openReport('fehler')}>Fehler melden</Button></> : slow && <><h1>Einen Moment</h1><p>Ich öffne deine Buchhaltung.</p></>}</div>
}

createRoot(document.getElementById('root')!).render(start.check ? <Whole /> : <StrictMode><Whole /></StrictMode>)
