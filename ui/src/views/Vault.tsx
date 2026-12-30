import { CircleAlert, CircleCheck, HardDrive, FileText, FolderOpen, FolderPlus, KeyRound, RefreshCw, RotateCcw, ShieldCheck } from 'lucide-react'
import { useEffect, useState } from 'react'
import { errText, useAction, useApp, useLoad } from '../app'
import { dateTime, plural } from '../fmt'
import { backup, call, DEVICE, isMac, pickBackup, pickFolder, restore, reveal, saveFile, SHOW_FILE, type Json } from '../host'
import { Button, Field, Loading, Modal, Tag, TextInput } from '../ui'

const FOLDER = 'Buchhaltungspro Sicherungen'
const size = (n: number) => (n > 1e6 ? `${(n / 1e6).toLocaleString('de-DE', { maximumFractionDigits: 1 })} MB` : `${Math.max(1, Math.round(n / 1e3))} KB`)

/** Sicherung wählen und zurückspielen. Läuft auch vor der ersten Firma, darf also nichts aus dem App-Kontext benutzen. */
export function RestoreDialog({ onClose, note }: { onClose: () => void; note: string }) {
  const [file, setFile] = useState<Json | null>(null)
  const [pass, setPass] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const work = async (f: () => Promise<void>) => { setBusy(true); setError(''); try { await f() } catch (e) { setError(errText(e)) } finally { setBusy(false) } }
  const pick = () => work(async () => { const f = await pickBackup(); if (f) { setFile(f); setPass('') } })
  // Danach lädt das Fenster neu, damit nirgends alte Daten stehen bleiben
  const go = () => work(async () => { await restore(pass); sessionStorage.setItem('hinweis', note); location.reload() })
  return (
    <Modal title="Sicherung zurückspielen" onClose={() => !busy && onClose()} foot={<><Button onClick={onClose} disabled={busy}>Abbrechen</Button>{file ? <Button kind="danger" icon={<RotateCcw size={15} />} busy={busy || (file.encrypted && !pass.trim())} onClick={go}>Zurückspielen</Button> : <Button kind="primary" icon={<FolderOpen size={15} />} busy={busy} onClick={pick}>Sicherung wählen</Button>}</>}>
      {!file ? <p>Automatische Sicherungen liegen im Ordner „{FOLDER}“ auf dem Laufwerk oder in dem Ordner, den du gewählt hast. Nimm die neueste Datei.</p> : <>
        <p><b>{file.name}</b><br /><span className="soft">{file.created ? `Stand vom ${dateTime(file.created)}` : 'Unverschlüsselte Sicherung'}</span> <button type="button" className="link" onClick={pick}>Andere wählen</button></p>
        {file.encrypted && <Field label="Code oder Kennwort" hint="Es steht auf deinem Notfallblatt. Groß- und Kleinschreibung und Striche sind beim Code egal.">{(id) => <TextInput id={id} live className="mono code-in" autoComplete="off" value={pass} onCommit={setPass} />}</Field>}
        <p className="soft gap">Alle Firmen, Belege und Buchungen in der App werden durch diesen Stand ersetzt. Der jetzige Stand bleibt als eigene Datei im Datenordner liegen.</p>
      </>}
      {error && <p className="notice bad" role="alert">{error}</p>}
    </Modal>
  )
}

/** Einrichten in drei Schritten: Ort, Schlüssel, Notfallblatt und Probe */
function Wizard({ old, onClose }: { old?: Json; onClose: () => void }) {
  const { bump, toast, land } = useApp()
  const { run, busy } = useAction()
  const { data: found } = useLoad<Json[]>('vault.detect')
  const [step, setStep] = useState<'ort' | 'code' | 'fertig'>('ort')
  const [own, setOwn] = useState<Json[]>([])
  const [on, setOn] = useState<string[]>(old?.targets?.map((t: Json) => t.path) ?? [])
  const [code, setCode] = useState('')
  const [mine, setMine] = useState<string | null>(null)
  const [kept, setKept] = useState(false)
  const [typed, setTyped] = useState('')
  const [probe, setProbe] = useState<Json | null>(null)
  useEffect(() => { call('vault.code').then((r) => setCode(r.code), () => undefined) }, [])
  useEffect(() => { if (!old && found?.length) setOn((l) => (l.length ? l : [found[0].path])) }, [found, old])
  const places = [...(found ?? []), ...(old?.targets ?? []), ...own].filter((p, i, l) => l.findIndex((x) => x.path === p.path) === i)
  const pass = mine ?? code
  const add = () => run(async () => { const p = await pickFolder(); if (p) { setOwn((l) => [...l, { name: p.split(/[\\/]/).pop() || p, path: p }]); setOn((l) => [...new Set([...l, p])].slice(-3)) } })
  const start = (withPass: boolean) => run(async () => {
    const r = await call('vault.setup', { pass: withPass ? pass : '', targets: on })
    bump()
    if (r.errors?.length) toast(r.errors[0], { error: true })
    if (withPass) setStep('fertig'); else { toast('Orte gespeichert, neue Sicherung angelegt.'); onClose() }
  })
  const sheet = () => run(async () => { const p = await saveFile(await call('vault.sheet', { pass })); if (p) toast('Notfallblatt gesichert. Druck es aus und lösche die Datei danach.', { action: { label: SHOW_FILE, run: () => reveal(p) } }) })
  const test = () => run(async () => { setProbe(await call('vault.probe', { pass: typed })); bump() })
  if (step === 'ort') return (
    <Modal size="big" title="Wohin soll die Sicherung?" onClose={onClose} foot={<><Button onClick={onClose}>Abbrechen</Button>{old && <Button busy={busy} disabled={!on.length} onClick={() => start(false)}>Nur Orte speichern</Button>}<Button kind="primary" disabled={!on.length} onClick={() => setStep('code')}>{old ? 'Neues Kennwort vergeben' : 'Weiter'}</Button></>}>
      <p>Buchhaltungspro verschlüsselt die Sicherung auf diesem {DEVICE} und legt nur die verschlüsselte Datei ab. Nimm einen USB-Stick, eine externe Platte oder einen anderen Ordner. Eine Cloud ist freiwillig, der Dienst kann die Datei nicht lesen. Bis zu drei Orte sind möglich.{!old && !!found?.length && ' Das Häkchen beim Cloud-Ordner ist nur ein Vorschlag, du kannst es entfernen.'}</p>
      {!found ? <Loading /> : <div className="places">{places.map((p) => <label key={p.path} className={on.includes(p.path) ? 'on' : ''}><input type="checkbox" checked={on.includes(p.path)} disabled={!on.includes(p.path) && on.length > 2} onChange={(e) => setOn((l) => (e.target.checked ? [...l, p.path] : l.filter((x) => x !== p.path)))} /><span><b>{p.name}</b><small>{p.path.replace(/^.*\/Library\/Mobile Documents\/com~apple~CloudDocs/, 'iCloud Drive').replace(/^.*\/Library\/CloudStorage\//, '').replace(/^\/Users\/[^/]+/, '~')}</small></span></label>)}
        {!places.length && <p className="soft">Wähle ein Laufwerk oder einen Ordner. Eine Cloud brauchst du nicht.</p>}</div>}
      <Button kind="ghost" icon={<FolderPlus size={15} />} busy={busy} onClick={add}>Anderen Ordner oder Laufwerk wählen</Button>
      <p className="tip gap">Eine Sicherung auf derselben Platte hilft nicht, wenn dieser {DEVICE} kaputtgeht. {land.texte.speicherort}</p>
    </Modal>
  )
  if (step === 'code') return (
    <Modal size="big" title="Dein Schlüssel" onClose={onClose} foot={<><Button onClick={() => setStep('ort')}>Zurück</Button><Button kind="primary" icon={<ShieldCheck size={15} />} busy={busy} disabled={!kept || !pass.trim()} onClick={() => start(true)}>Sicherung einschalten</Button></>}>
      <p>Nur mit diesem Code lässt sich die Sicherung öffnen. Niemand kann ihn für dich wiederherstellen, auch wir nicht.</p>
      {mine === null ? <p className="code" aria-label="Dein Code">{code}</p> : <Field label="Eigenes Kennwort" hint="Mindestens 12 Zeichen. Nimm eines, das du sonst nirgends benutzt.">{(id) => <TextInput id={id} live autoComplete="off" value={mine} onCommit={setMine} />}</Field>}
      <p><button type="button" className="link" onClick={() => setMine(mine === null ? '' : null)}>{mine === null ? 'Lieber ein eigenes Kennwort wählen' : 'Doch den erzeugten Code nehmen'}</button></p>
      <label className="check-line"><input type="checkbox" checked={kept} onChange={(e) => setKept(e.target.checked)} />Ich habe {mine === null ? 'den Code' : 'das Kennwort'} notiert oder in meinem Passwortmanager gespeichert.</label>
    </Modal>
  )
  return (
    <Modal size="big" title="Die Sicherung läuft" onClose={onClose} foot={<Button kind="primary" onClick={onClose}>Fertig</Button>}>
      <p>Ab jetzt sichert Buchhaltungspro alle 15 Minuten, wenn sich etwas geändert hat, und beim Beenden. Ältere Stände bleiben gestaffelt erhalten, der letzte jedes Jahres zehn Jahre lang.</p>
      <ol className="todo-list">
        <li><b>Notfallblatt drucken</b><span>Darauf stehen dein Schlüssel und die Schritte für den Ernstfall. Lege es getrennt vom {DEVICE} ab.</span><Button icon={<FileText size={15} />} busy={busy} onClick={sheet}>Notfallblatt sichern</Button></li>
        <li><b>Einmal proben</b><span>Tippe den Schlüssel von deiner Notiz ab. Ich öffne damit die neueste Sicherung und zähle nach.</span>
          {probe ? <Probed p={probe} /> : <form className="row" onSubmit={(e) => { e.preventDefault(); test() }}><TextInput live aria-label="Schlüssel zur Probe" className="mono code-in" autoComplete="off" value={typed} onCommit={setTyped} /><Button type="submit" busy={busy} disabled={!typed.trim()}>Prüfen</Button></form>}</li>
      </ol>
    </Modal>
  )
}

const Probed = ({ p }: { p: Json }) => <p className="ok-line"><CircleCheck size={16} />Sicherung vom {dateTime(p.created)} geöffnet: {plural(p.companies, 'Firma', 'Firmen')}, {plural(p.documents, 'Beleg', 'Belege')}, {plural(p.entries, 'Buchung', 'Buchungen')}.</p>

function ProbeDialog({ onClose }: { onClose: () => void }) {
  const { bump } = useApp()
  const { run, busy } = useAction()
  const [pass, setPass] = useState('')
  const [r, setR] = useState<Json | null>(null)
  const sheet = () => run(async () => { const p = await saveFile(await call('vault.sheet', { pass })); if (p) reveal(p) })
  return (
    <Modal title="Sicherung proben" onClose={onClose} foot={r ? <><Button icon={<FileText size={15} />} busy={busy} onClick={sheet}>Notfallblatt sichern</Button><Button kind="primary" onClick={onClose}>Fertig</Button></> : <><Button onClick={onClose}>Abbrechen</Button><Button kind="primary" busy={busy} disabled={!pass.trim()} onClick={() => run(async () => { setR(await call('vault.probe', { pass })); bump() })}>Probe starten</Button></>}>
      <p>Ich öffne die neueste Sicherung mit deinem Schlüssel und zähle nach. An deinen Daten ändert sich nichts.</p>
      {r ? <Probed p={r} /> : <Field label="Code oder Kennwort">{(id) => <TextInput id={id} live className="mono code-in" autoComplete="off" value={pass} onCommit={setPass} />}</Field>}
    </Modal>
  )
}

/** Sicherung in den Einstellungen */
export function VaultCard() {
  const { vault: v, bump, toast, ask, params } = useApp()
  const { run, busy } = useAction()
  const [dialog, setDialog] = useState<'ein' | 'probe' | 'zurück' | ''>(params?.vault === 'neu' && !v.active ? 'ein' : '')
  const now = () => run(async () => { const r = await call('vault.run'); bump(); if (r.errors?.length) toast(r.errors[0], { error: true }); else toast('Sicherung angelegt und nachgeprüft.') })
  const off = async () => { if (await ask({ title: 'Automatische Sicherung abschalten?', text: 'Vorhandene Sicherungen bleiben liegen und lassen sich mit deinem Schlüssel weiter öffnen. Neue Stände kommen nicht mehr dazu.', ok: 'Abschalten', danger: true })) run(async () => { await call('vault.off'); bump() }) }
  const plain = () => run(async () => { const p = await backup(); if (p) toast('Sicherung angelegt.', { action: { label: SHOW_FILE, run: () => reveal(p) } }) })
  return <>
    {dialog === 'ein' && <Wizard old={v.active ? v : undefined} onClose={() => setDialog('')} />}
    {dialog === 'probe' && <ProbeDialog onClose={() => setDialog('')} />}
    {dialog === 'zurück' && <RestoreDialog note="Sicherung zurückgespielt. Der vorherige Stand liegt im Datenordner." onClose={() => setDialog('')} />}
    <section className="card vault"><header className="card-head"><h2>Automatische Sicherung</h2>{v.active ? v.targets.some((t: Json) => t.error) ? <Tag tone="red">bitte prüfen</Tag> : <Tag tone="green"><ShieldCheck size={11} />verschlüsselt</Tag> : <Tag tone="amber">aus</Tag>}</header>
      {v.active ? <>
        <ul className="vault-list">{v.targets.map((t: Json) => <li key={t.path}>{t.error ? <CircleAlert size={18} className="neg" /> : <CircleCheck size={18} className="pos" />}<div><b>{t.name}</b><small>{t.error || (t.last_ok ? `Zuletzt ${dateTime(t.last_ok)}, ${size(t.size)}, ${plural(t.count, 'Stand', 'Stände')}` : 'Noch keine Sicherung')}</small></div>{t.last_file && <Button kind="ghost" icon={<FolderOpen size={14} />} onClick={() => run(() => reveal(`${t.path}/${FOLDER}/${t.last_file}`))}>{isMac ? 'Im Finder' : 'Im Explorer'}</Button>}</li>)}</ul>
        <p className="soft">{v.probed ? `Zuletzt geprobt am ${dateTime(v.probed)}.` : 'Noch nie geprobt. Eine Probe zeigt dir, dass dein Schlüssel passt.'} Nutzt du eine Cloud, siehst du in deren Programm, ob die Datei schon hochgeladen ist.</p>
        <div className="row"><Button kind="primary" icon={<HardDrive size={15} />} busy={busy} onClick={now}>Jetzt sichern</Button><Button icon={<KeyRound size={15} />} onClick={() => setDialog('probe')}>Probe</Button><Button icon={<RefreshCw size={15} />} onClick={() => setDialog('ein')}>Orte oder Kennwort ändern</Button><Button kind="ghost" onClick={off}>Abschalten</Button></div>
      </> : <>
        <p>Freiwillig, aber ratsam: Deine Buchhaltung landet verschlüsselt auf einem USB-Stick, einer externen Platte oder in einem Ordner deiner Wahl. Eine Cloud brauchst du dafür nicht, sie geht aber auch. Verschlüsselt wird auf diesem {DEVICE}, den Schlüssel hast nur du.</p>
        <Button kind="primary" icon={<ShieldCheck size={15} />} onClick={() => setDialog('ein')}>Sicherung einrichten</Button>
      </>}
    </section>
    <section className="card"><h2>Zurückspielen und Einzelkopie</h2><p>Eine Einzelkopie ist nicht verschlüsselt. Nimm sie für ein Laufwerk, das du unter Verschluss hast.</p><div className="row"><Button icon={<RotateCcw size={15} />} onClick={() => setDialog('zurück')}>Sicherung zurückspielen</Button><Button busy={busy} onClick={plain}>Einzelkopie anlegen</Button><Button icon={<FolderOpen size={15} />} onClick={() => run(() => reveal())}>{isMac ? 'Datei im Finder zeigen' : 'Datei im Explorer zeigen'}</Button></div></section>
  </>
}

/** Kleine Zeile in der Seitenleiste */
export function VaultNote() {
  const { vault: v, go, company } = useApp()
  const bad = v.active && v.targets.some((t: Json) => t.error)
  if (!v.active && company.is_demo) return null
  return <button type="button" className={`vault-note ${bad ? 'bad' : v.active ? 'ok' : ''}`} onClick={() => go('settings', { tab: 'daten' })}>{bad ? <CircleAlert size={14} /> : v.active ? <ShieldCheck size={14} /> : <HardDrive size={14} />}<span>{bad ? 'Sicherung prüfen' : v.active ? (v.last_ok ? `Gesichert ${dateTime(v.last_ok).replace(" Uhr", "")}` : 'Sicherung läuft') : 'Noch keine Sicherung'}</span></button>
}
