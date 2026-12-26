// AI: ein Anbieter direkt in der App oder die eigene AI-App über MCP. Einschalten, verbinden, nachsehen. Standard ist aus.
import { Copy, RefreshCw } from 'lucide-react'
import { useEffect, useState } from 'react'
import { errText, useAction, useApp, useLoad } from '../app'
import { dateTime } from '../fmt'
import { call, DEVICE, mcpSetup, type AiApp, type Json } from '../host'
import { openHelp } from '../help'
import { Button, Field, Loading, Select, Tag } from '../ui'
import { KiCard } from './Ki'

const TOOL: Record<string, string> = { ki_kategorien: 'Konten vorschlagen', ki_tabelle: 'Spalten zuordnen', ki_chat: 'Chat', ki_modelle: 'Modell-Liste', verbunden: 'Verbindung',firmen_lesen: 'Firmen lesen', konten_lesen: 'Konten lesen', belege_lesen: 'Belege lesen', beleg_lesen: 'Beleg lesen', auswertung_lesen: 'Auswertung lesen', beleg_uebergeben: 'Beleg übergeben', tabelle_uebergeben: 'Tabelle übergeben', buchung_vorschlagen: 'Buchung vorschlagen', unbekannt: 'Unbekannter Aufruf' }

function CopyLine({ text, label }: { text: string; label: string }) {
  const { toast } = useApp()
  const copy = async () => {
    try { await navigator.clipboard.writeText(text); toast('Kopiert.') } catch { toast('Das Kopieren hat nicht geklappt. Markiere den Text und kopiere ihn selbst.', { error: true }) }
  }
  return <div className="copy-line"><code>{text}</code><Button icon={<Copy size={15} />} aria-label={`${label} kopieren`} onClick={copy}>Kopieren</Button></div>
}

function Connect() {
  const [s, setS] = useState<Json | null>(null)
  const [error, setError] = useState('')
  const [app, setApp] = useState('')
  useEffect(() => { mcpSetup().then((x) => { setS(x); setApp(x.steps[0].app) }, (e) => setError(errText(e))) }, [])
  if (!s) return <section className="card"><h2>AI-App verbinden</h2>{error ? <p className="notice bad" role="alert">{error}</p> : <Loading />}</section>
  const step: AiApp | undefined = s.steps.find((x: AiApp) => x.app === app)
  return <section className="card connect"><h2>AI-App verbinden</h2>
    <Field label="Deine AI-App">{(id) => <Select id={id} value={app} onChange={setApp} options={[...s.steps.map((x: AiApp) => [x.app, x.app] as [string, string]), ['andere', 'Andere App']]} />}</Field>
    <p className="notice">Was deine AI-App hier liest, geht an {step ? `${step.to}, den Anbieter von ${app}` : 'den Anbieter dieser App'}.</p>
    {step?.note && <p>{step.note}</p>}
    {step ? <ol>{step.steps.map((x) => <li key={x.text}>{x.text}{x.line && <CopyLine text={x.line} label={`${x.text.replace(/[.:]$/, '')} für ${app}`} />}</li>)}</ol>
      : <><p>Deine App muss lokale MCP-Server starten können. Suche in ihren Einstellungen nach „MCP“ und trage dort diese Angaben ein.</p>
      <h3>Programm</h3><CopyLine text={s.program} label="Programm" /><h3>{s.args.length > 1 ? 'Argumente' : 'Argument'}</h3><CopyLine text={s.args.join(' ')} label="Argumente" /></>}
  </section>
}

export function AiAccess() {
  const { company, bump, toast, ask, go, counts } = useApp()
  const { run, busy } = useAction()
  const { data, error, reload } = useLoad<Json>('mcp.status')
  if (!data) return <Loading error={error} />
  const on = data.read || data.propose
  const set = async (x: Json) => {
    if (x.read && !(await ask({ title: 'Darf deine AI-App lesen?', ok: 'Lesen erlauben', text: <>
      Deine AI-App kann dann Belege mit ihrem Text, Konten und Auswertungen von {company.name} abrufen. Darin stehen Namen, Beträge und oft auch IBAN und Adressen.<br /><br />
      Was sie abruft, schickt sie in der Regel an den Anbieter ihrer AI, der auch im Ausland sitzen kann. Dafür gelten die Bedingungen dieses Anbieters. Prüfe vorher, ob du das mit den Daten deiner Kunden und Lieferanten darfst.<br /><br />
      Buchhaltungspro selbst baut dabei keine Verbindung ins Internet auf.</> }))) return
    await run(async () => { await call('mcp.rechte', x); bump(); toast(Object.values(x)[0] ? 'Eingeschaltet.' : 'Ausgeschaltet. Das gilt sofort.') })
  }
  const row = (k: 'read' | 'propose', title: string, text: string) => <label className="check-line"><input type="checkbox" className="switch" role="switch" checked={data[k]} disabled={busy} onChange={(e) => set({ [k]: e.target.checked })} /><span>{title}<small>{text}</small></span></label>
  return <>
    <KiCard />
    <section className="card"><header className="card-head"><h2>Zugriff für deine AI-App</h2>{on ? <Tag tone="green">an</Tag> : <Tag>aus</Tag>}</header>
      <p>Nutzt du schon eine AI-App auf diesem {DEVICE}, kann sie mit Buchhaltungspro arbeiten. Der Weg heißt MCP. Er läuft nur auf diesem {DEVICE} und ist aus dem Netzwerk nicht erreichbar. <button type="button" className="link" onClick={() => openHelp('mcp')}>Was ist MCP?</button></p>
      {row('read', 'Lesen', 'Belege, Konten und Auswertungen dieser Firma')}
      {row('propose', 'Vorschlagen', 'Belege und Tabellen übergeben, Buchungen vorschlagen. Du prüfst alles, bevor es zählt.')}
      <p className="soft gap">Buchen, ändern und festschreiben kann deine AI-App nie. Die Freigabe gilt nur für {company.name}.</p>
      {counts.proposals > 0 && <Button kind="primary" onClick={() => go('vorschlaege')}>Vorschläge prüfen</Button>}
    </section>
    {on && <Connect />}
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
