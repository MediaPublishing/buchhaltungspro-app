// AI: das eigene Abo zuerst, darunter Schlüssel und OpenRouter, dann die eigene AI-App über MCP. Einschalten, verbinden, nachsehen. Standard ist aus.
import { Copy, Puzzle, RefreshCw } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { errText, useAction, useApp, useLoad } from '../app'
import { dateTime } from '../fmt'
import { call, claudeErweiterung, DEVICE, mcpSetup, reveal, SHOW_FILE, type AiApp, type Json } from '../host'
import { openHelp } from '../help'
import { Button, Field, Loading, Select, Tag, Unchecked } from '../ui'
import { AboCards } from './Abo'
import { KiCard } from './Ki'

const TOOL: Record<string, string> = { ki_kategorien: 'Konten vorschlagen', ki_tabelle: 'Spalten zuordnen', ki_chat: 'Chat', ki_modelle: 'Modell-Liste', verbunden: 'Verbindung', firmen_lesen: 'Firmen lesen', konten_lesen: 'Konten lesen', belege_lesen: 'Belege lesen', beleg_lesen: 'Beleg lesen', auswertung_lesen: 'Auswertung lesen', beleg_uebergeben: 'Beleg übergeben', tabelle_uebergeben: 'Tabelle übergeben', buchung_vorschlagen: 'Buchung vorschlagen', unbekannt: 'Unbekannter Aufruf' }

function CopyLine({ text, label }: { text: string; label: string }) {
  const { toast } = useApp()
  const copy = async () => {
    try { await navigator.clipboard.writeText(text); toast('Kopiert.') } catch { toast('Das Kopieren hat nicht geklappt. Markiere den Text und kopiere ihn selbst.', { error: true }) }
  }
  return <div className="copy-line"><code>{text}</code><Button icon={<Copy size={15} />} aria-label={`${label} kopieren`} onClick={copy}>Kopieren</Button></div>
}

const Steps = ({ step }: { step: AiApp }) => <ol>{step.steps.map((x) => <li key={x.text}>{x.text}{x.line && <CopyLine text={x.line} label={`${x.text.replace(/[.:]$/, '')} für ${step.app}`} />}</li>)}</ol>

/** Claude nimmt eine fertige Erweiterung an. Klappt das nicht, stehen die Schritte von Hand darunter. */
function ClaudeDesktop({ step }: { step: AiApp }) {
  const { ask, toast } = useApp()
  const { run, busy } = useAction()
  const [r, setR] = useState<{ datei: string; offen: boolean } | null>(null)
  const [hand, setHand] = useState(false)
  const start = async () => {
    if (!(await ask({ title: 'Erweiterung mit Claude öffnen?', ok: 'Mit Claude öffnen', text: <>
      Buchhaltungspro legt die Datei „Buchhaltungspro.mcpb“ in seinen Datenordner und öffnet sie mit deiner Claude-App. Dort bestätigst du die Installation.<br /><br />
      Darin steckt nur ein kleines Startprogramm, das Buchhaltungspro auf diesem {DEVICE} aufruft. Einstellungen von Claude ändert Buchhaltungspro nicht.</> }))) return
    const x = await run(claudeErweiterung)
    if (!x) return setHand(true)
    setR(x); setHand(!x.offen)
    if (x.offen) toast('Die Erweiterung ist an Claude übergeben. Bestätige dort die Installation.')
  }
  return <><h3>Als Erweiterung</h3><p>Buchhaltungspro stellt eine Erweiterung für Claude zusammen. Sie bleibt auch nach einem Update von Buchhaltungspro gültig.</p>
    <div className="row"><Button kind="primary" icon={<Puzzle size={15} />} busy={busy} onClick={start}>Erweiterung für Claude öffnen</Button>{r && <Button kind="ghost" onClick={() => run(() => reveal(r.datei))}>{SHOW_FILE}</Button>}</div>
    {r?.offen && <p>Hat Claude nach der Installation gefragt? Dann frage dort zum Beispiel: „Welche Belege warten in Buchhaltungspro?“ Ist nichts passiert, nimm den Weg von Hand.</p>}
    {r && !r.offen && <p className="notice" role="alert">Die Claude-App hat die Datei nicht geöffnet. Nimm den Weg von Hand.</p>}
    <Unchecked id="claude-erweiterung" />
    <details className="faq" open={hand} onToggle={(e) => setHand(e.currentTarget.open)}><summary>Von Hand einrichten</summary><Steps step={step} /></details></>
}

/** `hin` springt hierher, sobald die Schritte da sind */
function Connect({ app, setApp, hin, onHin }: { app: string; setApp: (app: string) => void; hin: boolean; onHin: () => void }) {
  const [s, setS] = useState<Json | null>(null)
  const [error, setError] = useState('')
  const box = useRef<HTMLElement>(null)
  useEffect(() => { mcpSetup().then(setS, (e) => setError(errText(e))) }, [])
  useEffect(() => { if (!hin || !(s || error)) return; box.current?.scrollIntoView({ block: 'start' }); box.current?.focus({ preventScroll: true }); onHin() }, [hin, s, error])
  if (!s) return <section className="card connect" tabIndex={-1} ref={box}><h2>AI-App verbinden</h2>{error ? <p className="notice bad" role="alert">{error}</p> : <Loading />}</section>
  const step: AiApp | undefined = s.steps.find((x: AiApp) => x.app === app)
  return <section className="card connect" tabIndex={-1} ref={box}><h2>AI-App verbinden</h2>
    <Field label="Deine AI-App">{(id) => <Select id={id} value={app} onChange={setApp} options={[...s.steps.map((x: AiApp) => [x.app, x.app] as [string, string]), ['andere', 'Andere App']]} />}</Field>
    <p className="notice">Was deine AI-App hier liest, geht an {step ? `${step.to}, den Anbieter von ${app}` : 'den Anbieter dieser App'}.</p>
    {step?.note && <p>{step.note}</p>}
    {!step ? <><p>Deine App muss lokale MCP-Server starten können. Suche in ihren Einstellungen nach „MCP“ und trage dort diese Angaben ein.</p>
      <h3>Programm</h3><CopyLine text={s.program} label="Programm" /><h3>{s.args.length > 1 ? 'Argumente' : 'Argument'}</h3><CopyLine text={s.args.join(' ')} label="Argumente" /></>
      : app === 'Claude Desktop' ? <ClaudeDesktop step={step} /> : <Steps step={step} />}
  </section>
}

export function AiAccess() {
  const { company, bump, toast, ask, go, counts, settings } = useApp()
  const { run, busy } = useAction()
  const { data, error, reload } = useLoad<Json>('mcp.status')
  const [app, setApp] = useState('Claude Desktop')
  const [hin, setHin] = useState(false)
  // Wer schon einen Schlüssel nutzt, sieht seine Einrichtung sofort
  const anbieter = settings['ki:anbieter'] ?? ''
  const [schluessel, setSchluessel] = useState(!!anbieter && anbieter !== 'chatgpt')
  if (!data) return <Loading error={error} />
  const on = data.read || data.propose
  const set = async (x: Json) => {
    if (x.read && !(await ask({ title: 'Darf deine AI-App lesen?', ok: 'Lesen erlauben', text: <>
      Deine AI-App kann dann Belege mit ihrem Text, Konten und Auswertungen von {company.name} abrufen. Darin stehen Namen, Beträge und oft auch IBAN und Adressen.<br /><br />
      Was sie abruft, schickt sie in der Regel an den Anbieter ihrer AI, der auch im Ausland sitzen kann. Dafür gelten die Bedingungen dieses Anbieters. Prüfe vorher, ob du das mit den Daten deiner Kunden und Lieferanten darfst.<br /><br />
      Buchhaltungspro selbst baut dabei keine Verbindung ins Internet auf.</> }))) return false
    return !!(await run(async () => { await call('mcp.rechte', x); bump(); toast(Object.values(x)[0] ? 'Eingeschaltet.' : 'Ausgeschaltet. Das gilt sofort.'); return true }))
  }
  // Ohne Zugriff hätte die AI-App nichts zu lesen. Deshalb kommt zuerst dieselbe Rückfrage wie am Schalter.
  const verbinden = async (a: string) => {
    if (!on && !(await set({ read: true }))) return
    setApp(a); setHin(true)
  }
  const row = (k: 'read' | 'propose', title: string, text: string) => <label className="check-line"><input type="checkbox" className="switch" role="switch" checked={data[k]} disabled={busy} onChange={(e) => set({ [k]: e.target.checked })} /><span>{title}<small>{text}</small></span></label>
  return <>
    <AboCards onApp={verbinden} />
    <details className="card schluessel" open={schluessel} onToggle={(e) => setSchluessel(e.currentTarget.open)}><summary><h2>API-Schlüssel oder OpenRouter</h2></summary><KiCard /></details>
    <section className="card"><header className="card-head"><h2>Zugriff für deine AI-App</h2>{on ? <Tag tone="green">an</Tag> : <Tag>aus</Tag>}</header>
      <p>Claude, Gemini, Grok und andere AI-Apps auf diesem {DEVICE} können mit Buchhaltungspro arbeiten. Der Weg heißt MCP. Er läuft nur auf diesem {DEVICE} und ist aus dem Netzwerk nicht erreichbar. <button type="button" className="link" onClick={() => openHelp('mcp')}>Was ist MCP?</button></p>
      {row('read', 'Lesen', 'Belege, Konten und Auswertungen dieser Firma')}
      {row('propose', 'Vorschlagen', 'Belege und Tabellen übergeben, Buchungen vorschlagen. Du prüfst alles, bevor es zählt.')}
      <p className="soft gap">Buchen, ändern und festschreiben kann deine AI-App nie. Die Freigabe gilt nur für {company.name}.</p>
      {counts.proposals > 0 && <Button kind="primary" onClick={() => go('vorschlaege')}>Vorschläge prüfen</Button>}
    </section>
    {on && <Connect app={app} setApp={setApp} hin={hin} onHin={() => setHin(false)} />}
    <section className="card"><header className="card-head"><h2>Zugriffe</h2><Button icon={<RefreshCw size={15} />} onClick={reload}>Aktualisieren</Button></header>
      <Log first={data.log} /></section>
  </>
}

function Log({ first }: { first: Json[] }) {
  const { run, busy } = useAction()
  const [more, setMore] = useState<Json[]>([])
  const [end, setEnd] = useState(false)
  useEffect(() => { setMore([]); setEnd(false) }, [first])
  const all = [...first, ...more]
  if (!all.length) return <p className="soft">Noch kein Zugriff. Hier steht später mit Zeitpunkt, was an einen AI-Anbieter ging und was deine AI-App aufgerufen hat.</p>
  const older = () => run(async () => { const r = await call<Json[]>('mcp.protokoll', { before: all[all.length - 1].id }); setMore((m) => [...m, ...r]); setEnd(r.length < 50) })
  return <><table className="list compact access"><thead><tr><th>Zeitpunkt</th><th>AI</th><th>Aufruf</th><th>Ergebnis</th></tr></thead><tbody>{all.map((l) => <tr key={l.id} className="static"><td className="num soft">{dateTime(l.at)}</td><td>{l.client}</td><td>{TOOL[l.tool] ?? l.tool}</td><td>{l.ok ? l.detail : <Tag tone="amber">{l.detail}</Tag>}</td></tr>)}</tbody></table>
    {!end && all.length >= 50 && <Button busy={busy} onClick={older}>Ältere anzeigen</Button>}</>
}
