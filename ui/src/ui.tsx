import { ChevronLeft, ChevronRight, CircleAlert, CircleHelp, Search, X } from 'lucide-react'
import { createContext, useContext, useEffect, useId, useMemo, useRef, useState, type ReactNode } from 'react'
import { radioKeys, radioTab, useApp, type Account } from './app'
import { date, eur, MONTHS, money, parseDate, parseMoney, periodLabel, zeichen, type Geld, type Period } from './fmt'
import { keyLabel, mod } from './host'

export const Logo = ({ size = 22 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden><rect width="24" height="24" rx="6" fill="var(--accent)" /><path d="M6 8h12M6 12h12M6 16h7" stroke="var(--on-accent)" strokeWidth="1.8" strokeLinecap="round" /><rect x="11.4" y="10.3" width="7.4" height="3.4" rx="1" fill="var(--marker)" /></svg>
)

export function Button({ children, kind = 'plain', icon, busy, keys, ...p }: { children?: ReactNode; kind?: 'primary' | 'plain' | 'ghost' | 'danger'; icon?: ReactNode; busy?: boolean; keys?: string } & React.ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button type="button" {...p} className={`btn ${kind} ${p.className ?? ''}`} disabled={p.disabled || busy}>
      {icon}{children && <span>{children}</span>}{keys && <kbd>{keyLabel(keys)}</kbd>}
    </button>
  )
}

export const IconButton = ({ label, children, ...p }: { label: string; children: ReactNode } & React.ButtonHTMLAttributes<HTMLButtonElement>) => (
  <button type="button" aria-label={label} title={label} {...p} className={`icon-btn ${p.className ?? ''}`}>{children}</button>
)

/** Öffnet die Hilfe zum aktuellen Bildschirm. Den Dialog zeigt main.tsx. */
export const HelpButton = () => <IconButton className="help-btn" label="Hilfe zu diesem Bildschirm" onClick={() => window.dispatchEvent(new CustomEvent('bp-help', { detail: {} }))}><CircleHelp size={18} /></IconButton>

/** Hinweis, solange kein Prüfbeleg vorliegt. Text und Stand kommen aus dem Rechenkern (pruefstand.rs). */
export function Unchecked({ id }: { id: 'xrechnung' | 'sepa' | 'datev' | 'steuer2027' | 'chatgpt' | 'openrouter' | 'claude-erweiterung' | 'zahlung-ch' }) {
  const c = useApp().checks.find((x) => x.id === id)
  return !c || c.checked ? null : <p className="notice" data-check={id}><CircleAlert size={15} />{c.open}</p>
}

export const Page = ({ title, sub, actions, children, wide }: { title: string; sub?: ReactNode; actions?: ReactNode; children: ReactNode; wide?: boolean }) => (
  <section className={`page ${wide ? 'wide' : ''}`}>
    <header className="page-head" data-tauri-drag-region>
      <div data-tauri-drag-region><h1 data-tauri-drag-region>{title}</h1>{sub && <p className="sub">{sub}</p>}</div>
      <div className="actions">{actions}<HelpButton /></div>
    </header>
    <div className="page-body">{children}</div>
  </section>
)

export const Empty = ({ icon, title, children, action }: { icon?: ReactNode; title: string; children?: ReactNode; action?: ReactNode }) => (
  <div className="empty">{icon}<h3>{title}</h3>{children && <p>{children}</p>}{action}</div>
)

export const Amount = ({ c, signed }: { c: number; signed?: boolean }) => <span className={`num ${signed ? (c < 0 ? 'neg' : 'pos') : ''}`}>{eur(c)}</span>

export const Tag = ({ tone = 'grey', children }: { tone?: 'grey' | 'green' | 'amber' | 'red' | 'blue'; children: ReactNode }) => <span className={`tag ${tone}`}>{children}</span>

export const Loading = ({ error }: { error?: string }) => (error ? <Empty title="Das ließ sich nicht laden">{error}</Empty> : <div className="loading" role="status" aria-label="Lädt"><i /><i /><i /></div>)

export function Field({ label, children, hint, warn, wide }: { label: string; children: (id: string) => ReactNode; hint?: ReactNode; warn?: boolean; wide?: boolean }) {
  const id = useId()
  const [error, setError] = useState('')
  const ctx = useMemo(() => ({ help: error || hint ? `${id}-hilfe` : undefined, report: setError }), [id, error, !hint])
  return (
    <div className={`field ${wide ? 'wide' : ''} ${warn ? 'warn' : ''}`}>
      <label htmlFor={id}>{label}{warn && <em>prüfen</em>}</label>
      <FieldContext.Provider value={ctx}>{children(id)}</FieldContext.Provider>
      {error ? <small key="fehler" id={ctx.help} className="error" role="alert">{error}</small> : hint && <small id={ctx.help}>{hint}</small>}
    </div>
  )
}

/** Verbindet Eingabe, Hinweis und Fehlermeldung, damit VoiceOver beides zum Feld vorliest */
const FieldContext = createContext<{ help?: string; report?: (error: string) => void }>({})
function useField(error = '') {
  const { help, report } = useContext(FieldContext)
  useEffect(() => report?.(error), [error, report])
  return { 'aria-describedby': help }
}

/** Anklickbare Tabellenzeile: Eingabe- und Leertaste wirken wie ein Klick. Der Hinweistext „zeile“ steht einmal in main.tsx. */
export const rowProps = (run: () => void) => ({
  tabIndex: 0, 'aria-describedby': 'zeile', onClick: run,
  onKeyDown: (e: React.KeyboardEvent) => { if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ') && !mod(e)) { e.preventDefault(); run() } },
})

type InputProps = Omit<React.InputHTMLAttributes<HTMLInputElement>, 'value' | 'onChange'>

/** Übernimmt einen neuen Wert von außen noch beim Zeichnen. Ein Effekt käme später und würde verwerfen, was gerade getippt wurde. */
export function useIncoming<T>(value: T, take: (v: T) => void) {
  const [seen, setSeen] = useState(value)
  if (seen !== value) { setSeen(value); take(value) }
}

/** Übernimmt den Wert beim Verlassen des Feldes oder mit Enter */
export function TextInput({ value, onCommit, live, ...p }: InputProps & { value: string; onCommit: (v: string) => void; live?: boolean }) {
  const [t, setT] = useState(value)
  useIncoming(value, setT)
  const commit = () => { if (t !== value) onCommit(t) }
  return <input {...useField()} {...p} value={t} spellCheck={false} onChange={(e) => { setT(e.target.value); if (live) onCommit(e.target.value) }} onBlur={(e) => { commit(); p.onBlur?.(e) }}
    onKeyDown={(e) => { if (e.key === 'Enter' && !mod(e)) commit(); if (e.key === 'Escape') setT(value); p.onKeyDown?.(e) }} />
}

export function DateInput({ value, onCommit, year, ...p }: InputProps & { value: string; onCommit: (iso: string) => void; year?: number }) {
  const [t, setT] = useState(date(value))
  const [bad, setBad] = useState(false)
  useIncoming(value, (v) => { setT(date(v)); setBad(false) })
  const commit = () => {
    const iso = parseDate(t, year)
    if (iso === null) return setBad(true)
    setBad(false); setT(date(iso))
    if (iso !== value) onCommit(iso)
  }
  const error = bad ? 'Bitte ein Datum wie 03.12.2026 eingeben' : ''
  return <input {...useField(error)} {...p} value={t} placeholder="TT.MM.JJJJ" className={`${p.className ?? ''} ${bad ? 'bad' : ''}`} aria-invalid={bad} title={error || p.title}
    onChange={(e) => setT(e.target.value)} onBlur={(e) => { commit(); p.onBlur?.(e) }} onKeyDown={(e) => { if (e.key === 'Enter' && !mod(e)) commit(); p.onKeyDown?.(e) }} />
}

/** `geld` braucht nur der Einstieg, dort ist die Firma noch nicht geöffnet. `fremd` zeigt eine andere Währung als die der Firma. */
export function MoneyInput({ value, onCommit, geld, fremd, ...p }: InputProps & { value: number; onCommit: (c: number) => void; geld?: Geld; fremd?: string }) {
  const [t, setT] = useState(money(value, geld))
  const [bad, setBad] = useState(false)
  useIncoming(value, (v) => { setT(money(v, geld)); setBad(false) })
  const commit = () => {
    const c = parseMoney(t, geld)
    if (c === null) return setBad(true)
    setBad(false); setT(money(c, geld))
    if (c !== value) onCommit(c)
  }
  const error = bad ? `Bitte einen Betrag wie ${money(123456, geld)} eingeben` : ''
  const cur = fremd ?? geld?.zeichen ?? zeichen()
  return <span className={`money-input ${cur.length > 1 ? 'lang' : ''} ${bad ? 'bad' : ''}`}><input {...useField(error)} {...p} value={t} inputMode="decimal" aria-invalid={bad} title={error || p.title} onFocus={(e) => { e.target.select(); p.onFocus?.(e) }}
    onChange={(e) => setT(e.target.value)} onBlur={(e) => { commit(); p.onBlur?.(e) }} onKeyDown={(e) => { if (e.key === 'Enter' && !mod(e)) commit(); p.onKeyDown?.(e) }} /><i>{cur}</i></span>
}

export const Select = ({ options, onChange, ...p }: { options: [string, string][]; onChange: (v: string) => void } & Omit<React.SelectHTMLAttributes<HTMLSelectElement>, 'onChange'>) => (
  <select {...useField()} {...p} onChange={(e) => onChange(e.target.value)}>{options.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
)

export function TaxSelect({ value, onChange, account, side, ...p }: { value: string; onChange: (v: string) => void; account?: string; side?: 'in' | 'out' } & Omit<React.SelectHTMLAttributes<HTMLSelectElement>, 'onChange' | 'value'>) {
  const { taxes, accounts, company } = useApp()
  const fixed = accounts.find((a) => a.no === account)?.auto
  // Welche Schlüssel zum Steuerstatus passen, sagt der Rechenkern
  const list = taxes.filter((t) => t.code === value || t.code === fixed || t.kind === 'none' || (company.schluessel.includes(t.code) && side !== (['output', 'exempt'].includes(t.kind) ? 'in' : 'out')))
  return <Select {...p} aria-label="Steuerschlüssel" value={fixed || value} disabled={!!fixed || p.disabled} title={fixed ? 'Dieses Konto bringt seine Steuer fest mit' : taxes.find((t) => t.code === value)?.help} options={list.map((t) => [t.code, t.label])} onChange={onChange} />
}

/** Konto per Nummer oder Name suchen, ganz ohne Maus */
export function AccountPicker({ value, onChange, filter, placeholder = 'Konto suchen', ...p }: { value: string; onChange: (a: Account) => void; filter?: (a: Account) => boolean; placeholder?: string } & Omit<InputProps, 'onSelect'>) {
  const { accounts } = useApp()
  const cur = accounts.find((a) => a.no === value)
  const label = cur ? `${cur.no} ${cur.name}` : value
  const [q, setQ] = useState<string | null>(null)
  const [i, setI] = useState(0)
  const list = useRef<HTMLUListElement>(null)
  const lid = useId()
  const box = useRef<HTMLSpanElement>(null)
  const [pos, setPos] = useState<React.CSSProperties>({})
  const hits = useMemo(() => {
    const t = (q ?? '').trim().toLowerCase()
    const ok = accounts.filter((a) => !['forderungen', 'verbindlichkeiten'].includes(a.key) && (!filter || filter(a)))
    if (!t) return [...ok].sort((a, b) => b.used - a.used || a.no.localeCompare(b.no)).slice(0, 40)
    const rank = (a: Account) => (a.no.startsWith(t) ? 0 : a.name.toLowerCase().startsWith(t) ? 1 : 2)
    return ok.filter((a) => a.no.startsWith(t) || a.name.toLowerCase().includes(t)).sort((a, b) => rank(a) - rank(b) || b.used - a.used).slice(0, 40)
  }, [q, accounts, filter])
  useEffect(() => { list.current?.children[i]?.scrollIntoView({ block: 'nearest' }) }, [i])
  const open = q !== null
  useEffect(() => {
    if (!open || !box.current) return
    const r = box.current.getBoundingClientRect()
    const up = window.innerHeight - r.bottom < 260
    setPos({ position: 'fixed', left: Math.min(r.left, window.innerWidth - 350), width: Math.max(r.width, 330), ...(up ? { bottom: window.innerHeight - r.top + 4 } : { top: r.bottom + 4 }) })
  }, [open])
  const pick = (a?: Account) => { if (a) { setQ(null); if (a.no !== value) onChange(a) } }
  return (
    <span className="picker" ref={box}>
      <input {...useField()} {...p} role="combobox" aria-expanded={open} aria-autocomplete="list" aria-controls={open ? lid : undefined} aria-activedescendant={open && hits[i] ? `${lid}-${i}` : undefined} aria-label={p['aria-label'] ?? 'Konto'} value={q ?? label} placeholder={placeholder} spellCheck={false}
        onFocus={(e) => { setQ(''); setI(0); p.onFocus?.(e) }} onBlur={(e) => { setQ(null); p.onBlur?.(e) }} onChange={(e) => { setQ(e.target.value); setI(0) }}
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown') { e.preventDefault(); setI((x) => Math.min(x + 1, hits.length - 1)) }
          else if (e.key === 'ArrowUp') { e.preventDefault(); setI((x) => Math.max(x - 1, 0)) }
          else if (e.key === 'Enter' && !mod(e)) { e.preventDefault(); pick(hits[i]) }
          else if (e.key === 'Escape') { e.stopPropagation(); setQ(null); (e.target as HTMLElement).blur() }
          else if (e.key === 'Tab' && q) pick(hits[i])
        }} />
      {open && q === '' && cur && <span className="picker-current">{label}</span>}
      {open && (
        <ul ref={list} id={lid} className="menu" style={pos} role="listbox">
          {hits.map((a, n) => (
            <li key={a.no} id={`${lid}-${n}`} role="option" aria-selected={n === i} onMouseDown={(e) => { e.preventDefault(); pick(a); (document.activeElement as HTMLElement)?.blur() }} onMouseEnter={() => setI(n)}>
              <b>{a.no}</b><span>{a.name}</span>
            </li>
          ))}
          {!hits.length && <li className="none" role="option" aria-disabled="true" aria-selected="false">Kein Konto gefunden</li>}
        </ul>
      )}
    </span>
  )
}

export const Segmented = ({ value, options, onChange, label }: { value: string; options: [string, ReactNode][]; onChange: (v: string) => void; label: string }) => (
  <div className="segmented" role="radiogroup" aria-label={label} onKeyDown={radioKeys}>
    {options.map(([v, l], i) => <button key={v} type="button" role="radio" aria-checked={v === value} tabIndex={radioTab(v === value, i, options.some((o) => o[0] === value))} className={v === value ? 'on' : ''} onClick={() => onChange(v)}>{l}</button>)}
  </div>
)

export function PeriodPicker({ only }: { only?: Period['mode'][] }) {
  const { period: p, setPeriod } = useApp()
  const LEN = { month: 1, quarter: 3, half: 6, year: 12 }, max = 12 / LEN[p.mode]
  const step = (d: number) => {
    let { idx, year } = p
    idx += d
    if (p.mode === 'year') { year += d; idx = 0 } else if (idx < 0) { idx = max - 1; year-- } else if (idx >= max) { idx = 0; year++ }
    setPeriod({ ...p, idx, year })
  }
  const mode = (m: string) => {
    const month = (p.idx + 1) * LEN[p.mode] - 1
    setPeriod({ mode: m as Period['mode'], year: p.year, idx: Math.floor(month / LEN[m as Period['mode']]) })
  }
  const modes = ([['month', 'Monat'], ['quarter', 'Quartal'], ['half', 'Halbjahr'], ['year', 'Jahr']] as [Period['mode'], string][]).filter((m) => (only ? only.includes(m[0]) : m[0] !== 'half' || p.mode === 'half'))
  return (
    <div className="period">
      {modes.length > 1 && <Segmented label="Zeitraum" value={p.mode} options={modes} onChange={mode} />}
      <div className="stepper">
        <IconButton label="Früher" onClick={() => step(-1)}><ChevronLeft size={16} /></IconButton>
        <span aria-live="polite">{periodLabel(p)}</span>
        <IconButton label="Später" onClick={() => step(1)}><ChevronRight size={16} /></IconButton>
      </div>
    </div>
  )
}

export const SearchInput = ({ value, onChange, placeholder }: { value: string; onChange: (v: string) => void; placeholder: string }) => (
  <span className="search"><Search size={15} /><input type="search" value={value} placeholder={placeholder} aria-label={placeholder} onChange={(e) => onChange(e.target.value)} /></span>
)

/** Fokus nach dem Schließen zurückgeben. Gibt es die alte Stelle nicht mehr, beginnt er im Hauptbereich. */
export const giveBack = (prev: HTMLElement | null) => setTimeout(() => {
  if (document.activeElement && document.activeElement !== document.body) return
  (prev?.isConnected && prev !== document.body ? prev : document.querySelector<HTMLElement>('main'))?.focus()
}, 0)

export function Modal({ title, children, onClose, foot, size = '' }: { title: string; children: ReactNode; onClose: () => void; foot?: ReactNode; size?: 'big' | '' }) {
  const ref = useRef<HTMLDivElement>(null)
  const close = useRef(onClose)
  close.current = onClose
  useEffect(() => {
    const prev = document.activeElement as HTMLElement
    const first = ref.current?.querySelector<HTMLElement>('.modal-body input:not([type=file]), .modal-body select, .modal-body textarea, .modal-foot .primary')
    // Ohne Eingabe und Hauptknopf ist nichts vorausgewählt, die Tabulatortaste beginnt trotzdem im Fenster
    ;(first ?? ref.current)?.focus()
    const key = (e: KeyboardEvent) => {
      // Liegt eine Rückfrage über diesem Fenster, gehören ihr die Tasten
      if ([...document.querySelectorAll('.modal')].pop() !== ref.current) return
      if (e.key === 'Escape') { e.preventDefault(); close.current() }
      if (e.key === 'Enter' && mod(e)) { (document.activeElement as HTMLElement)?.blur(); setTimeout(() => ref.current?.querySelector<HTMLButtonElement>('.modal-foot .primary, .modal-foot .danger')?.click(), 30) }
      if (e.key === 'Tab') {
        const f = [...ref.current!.querySelectorAll<HTMLElement>('button,input,select,textarea,summary')].filter((x) => !x.hasAttribute('disabled') && x.offsetParent)
        const at = f.indexOf(document.activeElement as HTMLElement)
        if (e.shiftKey && at <= 0) { e.preventDefault(); f[f.length - 1]?.focus() } else if (!e.shiftKey && at === f.length - 1) { e.preventDefault(); f[0]?.focus() }
        // Der Mac überspringt Knöpfe, solange die Tastaturnavigation im System aus ist
        else if (!e.defaultPrevented) { const to = f[at + (e.shiftKey ? -1 : 1)]; if (to?.tagName === 'BUTTON' && to.tabIndex >= 0) { e.preventDefault(); to.focus() } }
      }
    }
    window.addEventListener('keydown', key)
    return () => { window.removeEventListener('keydown', key); giveBack(prev) }
  }, [])
  return (
    <div className="scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose() }}>
      <div className={`modal ${size}`} role="dialog" aria-modal="true" aria-label={title} tabIndex={-1} ref={ref}>
        <header><h2>{title}</h2><IconButton label="Schließen" onClick={onClose}><X size={17} /></IconButton></header>
        <div className="modal-body">{children}</div>
        {foot && <footer className="modal-foot">{foot}</footer>}
      </div>
    </div>
  )
}

/** Auswahl eines Monats für kompakte Beschriftungen */
export const monthShort = (iso: string) => MONTHS[parseInt(iso.slice(5, 7), 10) - 1].slice(0, 3)
