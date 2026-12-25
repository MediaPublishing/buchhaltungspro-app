// Rückmeldungen: Der Mensch schreibt und sieht vorher jede Zeile, die den Rechner verlässt.
// Technische Angaben sind eine feste Liste. Namen, Beträge, Kontonummern, Dateinamen und Meldungstexte gehören nie dazu.
import adressen from '../../adressen.json'
import { Bug, CircleDot, FileDown, GitPullRequest, Lightbulb, MessageCircle, Send } from 'lucide-react'
import { Component, useEffect, useMemo, useState, type ReactNode } from 'react'
import { call, diagnose, forgetCrash, isMac, openPage, saveFile, start, trail, type Json } from './host'
import { Button, Field, Logo, Modal, Segmented, TextInput } from './ui'

export const ENDPOINT = `${adressen.webseite}/api/rueckmeldung`
const VIEWS = ['home', 'inbox', 'tasks', 'bank', 'pay', 'docs', 'doc', 'invoices', 'invoice', 'recurring', 'contacts', 'journal', 'reports', 'cash', 'plan', 'closing', 'export', 'assets', 'audit', 'settings', 'start']
type Kind = 'fehler' | 'idee' | 'frage' | 'absturz'
interface Fault { name: string; place: string }

let view = 'start'
export const seenView = (v: string) => { view = VIEWS.includes(v) ? v : v === 'umstieg' ? 'settings' : 'home' }

/** Aus einem Fehler bleiben nur seine Art und die Stelle im Programm. Der Text könnte Eingaben enthalten. */
export const faultOf = (e: unknown): Fault => {
  const name = e instanceof Error && /^[A-Za-z]{1,40}$/.test(e.name) ? e.name : 'Fehler'
  const at = e instanceof Error ? /([\w.-]{1,60}\.js):(\d{1,7}):(\d{1,7})/.exec(e.stack ?? '') : null
  return { name, place: at ? `${at[1]}:${at[2]}:${at[3]}` : '' }
}

let last: Fault | null = null
export const lastFault = () => last
const bucket = (n: number) => (n === 0 ? '0' : n < 10 ? '1-9' : n < 100 ? '10-99' : n < 1000 ? '100-999' : '1000+')

const technik = async (fault: Fault | null) => {
  const d = await diagnose()
  const c = await call('counts').catch(() => null)
  const system = isMac ? d.os_version : ((await (navigator as Json).userAgentData?.getHighEntropyValues?.(['platformVersion']).catch(() => null))?.platformVersion ?? '')
  return {
    version: d.version, system: isMac ? 'macos' : 'windows', system_version: /^\d{1,4}(\.\d{1,6}){0,3}$/.test(system) ? system : '', prozessor: d.arch, datenbank: d.database,
    ansicht: view, offene_belege: bucket(+(c?.documents ?? 0)), fehler: fault ?? { name: '', place: '' }, verlauf: trail(),
  }
}

export const makeReport = async (kind: Kind, text: string, contact: string, tech: boolean, fault: Fault | null) => ({
  schema: 1, id: crypto.randomUUID(), art: kind, text, kontakt: contact, technik: tech ? await technik(fault) : null,
})

class Refused extends Error {}
export const sendReport = async (r: Json) => {
  // Prüfläufe senden nie etwas
  if (start.check) { ((window as Json).__REPORTS__ ??= []).push(r); return }
  const a = await fetch(ENDPOINT, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(r), credentials: 'omit', cache: 'no-store', redirect: 'error', referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(15000) })
  const j = await a.json().catch(() => null)
  // Eine Absage des Servers im Wortlaut, sonst bleibt nur: nicht bestätigt
  if (!a.ok || j?.id !== r.id) throw new Refused(typeof j?.fehler === 'string' ? j.fehler : '')
}

export const openReport = (kind: Kind = 'fehler', fault: Fault | null = null) => window.dispatchEvent(new CustomEvent('bp-report', { detail: { kind, fault } }))

/** Nur wenn es in den Einstellungen erlaubt ist. Höchstens drei je Programmstart, ohne Text und Kontakt. */
let auto = 0
const automatic = async (fault: Fault) => {
  const on = (await call('bootstrap').catch(() => null))?.settings?.reports_auto === '1'
  if (!on || auto++ >= 3) return false
  return sendReport(await makeReport('absturz', '', '', true, fault)).then(() => true, () => false)
}

const caught = (e: unknown) => {
  const f = faultOf(e)
  // Eigene Meldungen an den Menschen sind Text, keine Programmfehler
  if (!(e instanceof Error) || (last?.name === f.name && last.place === f.place)) return
  last = f
  automatic(f)
}
export const watchFaults = () => {
  window.addEventListener('error', (e) => caught(e.error))
  window.addEventListener('unhandledrejection', (e) => caught(e.reason))
}

/** Ein Absturz im Rechenkern beim letzten Mal: von selbst melden oder einmal fragen */
export const checkCrash = async (ask: (f: Fault) => void) => {
  const c = (await diagnose()).crash
  if (!c) return
  await forgetCrash()
  const f = { name: 'Absturz', place: c }
  if (!(await automatic(f))) ask(f)
}

export function ReportDialog({ kind: k0, fault, onClose }: { kind: Kind; fault: Fault | null; onClose: () => void }) {
  const [kind, setKind] = useState<Kind>(k0)
  const [text, setText] = useState('')
  const [contact, setContact] = useState('')
  const [tech, setTech] = useState(true)
  const [report, setReport] = useState<Json>(null)
  const [state, setState] = useState<'' | 'busy' | 'done' | 'error'>('')
  const [why, setWhy] = useState('')
  const problem = kind === 'fehler' || kind === 'absturz'
  const mail = contact.trim()
  const badMail = !!mail && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(mail)
  useEffect(() => { let on = true; makeReport(kind, text.trim(), mail, tech && problem, fault ?? last).then((r) => { if (on) setReport(r) }); return () => { on = false } }, [kind, text, mail, tech, problem, fault])
  const shown = useMemo(() => JSON.stringify(report, null, 2), [report])
  const empty = !text.trim() && kind !== 'absturz'
  const send = async () => { setState('busy'); try { await sendReport(report); setState('done') } catch (e) { setWhy(e instanceof Refused ? e.message : ''); setState('error') } }
  const save = async () => { await saveFile({ name: `Buchhaltungspro Rückmeldung ${report.id.slice(0, 8)}.json`, b64: btoa(unescape(encodeURIComponent(shown))) }) }
  if (state === 'done') return <Modal title="Danke, ist angekommen" onClose={onClose} foot={<Button kind="primary" onClick={onClose}>Fertig</Button>}>
    <p>Deine Rückmeldung hat die Nummer <b className="mono">{report.id.slice(0, 8)}</b>.{mail ? ' Wenn wir etwas wissen müssen, melden wir uns per E-Mail.' : ''}</p></Modal>
  return <Modal title="Rückmeldung geben" onClose={onClose} foot={<><Button icon={<FileDown size={15} />} disabled={!report || empty} onClick={save}>Als Datei sichern</Button><Button kind="primary" icon={<Send size={15} />} busy={state === 'busy'} disabled={!report || empty || badMail} onClick={send}>Senden</Button></>}>
    <div className="feedback">
      <Segmented label="Worum geht es?" value={kind === 'absturz' ? 'fehler' : kind} onChange={(v) => setKind(v as Kind)} options={[['fehler', <><Bug size={14} /> Fehler</>], ['idee', <><Lightbulb size={14} /> Idee</>], ['frage', <><MessageCircle size={14} /> Frage oder Lob</>]]} />
      <Field label={problem ? 'Was ist passiert, und was hast du erwartet?' : kind === 'idee' ? 'Was würde dir helfen?' : 'Deine Nachricht'} hint="Bitte keine Kundennamen, Beträge oder Kontonummern.">{(id) => <textarea id={id} rows={5} maxLength={2000} value={text} onChange={(e) => setText(e.target.value)} />}</Field>
      <Field label="E-Mail für Rückfragen (freiwillig)" hint={badMail ? 'Diese Adresse ist nicht vollständig.' : undefined} warn={badMail}>{(id) => <TextInput id={id} type="email" live value={contact} onCommit={setContact} />}</Field>
      {problem && <label className="check-line"><input type="checkbox" checked={tech} onChange={(e) => setTech(e.target.checked)} /><span>Anonyme technische Angaben mitschicken<small>Programmversion, System, Stelle des Fehlers und die letzten Schritte ohne Inhalte. Keine Firma, keine Namen, keine Belege.</small></span></label>}
      <details><summary>Genau das wird gesendet</summary><pre>{shown}</pre></details>
      {state === 'error' && <p className="notice" role="alert">{why || 'Der Empfang wurde nicht bestätigt. Prüfe deine Internetverbindung und versuche es noch einmal.'} Du kannst die Rückmeldung auch als Datei sichern.</p>}
      <p className="soft">Du programmierst selbst? <button type="button" className="link" onClick={() => openPage('mitmachen')}><GitPullRequest size={13} /> So trägst du etwas bei</button>{start.github && <><br />Du hast ein Konto bei GitHub? <button type="button" className="link" onClick={() => openPage('issues')}><CircleDot size={13} /> Fehler und Ideen auf GitHub</button><br />Beiträge dort sind öffentlich. Schreib nichts aus deiner Buchhaltung hinein, auch nicht auf Bildschirmfotos.</>}<br />Rückmeldungen löschen wir nach 180 Tagen.</p>
    </div>
  </Modal>
}

/** Fängt Fehler beim Zeichnen ab, statt ein leeres Fenster zu zeigen. */
export class Guard extends Component<{ children: ReactNode }, { fault: Fault | null; report: boolean }> {
  state = { fault: null as Fault | null, report: false }
  static getDerivedStateFromError(e: unknown) { return { fault: faultOf(e) } }
  componentDidCatch(e: unknown) { caught(e) }
  render() {
    const { fault, report } = this.state
    if (!fault) return this.props.children
    return <div className="splash"><Logo size={56} /><h1>Hier ist etwas schiefgegangen</h1><p>Deine Buchhaltung ist gespeichert. Lade die Ansicht neu, dann geht es weiter.</p>
      <div className="row"><Button kind="primary" onClick={() => location.reload()}>Neu laden</Button><Button icon={<Bug size={15} />} onClick={() => this.setState({ report: true })}>Fehler melden</Button></div>
      {report && <ReportDialog kind="fehler" fault={fault} onClose={() => this.setState({ report: false })} />}</div>
  }
}
