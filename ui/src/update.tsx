// Neue Versionen: Suche, Entscheidung und Einspielen. Geprüft, gesichert und ersetzt wird in src/update.rs.
import { CircleAlert, CircleCheck, Download, RefreshCw } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { errText, useAction, useApp } from './app'
import { dateTime } from './fmt'
import { checkUpdate, installUpdate, openPage, restartApp, start, updateStatus, type Found, type UpdateStatus } from './host'
import { Button, Modal } from './ui'

/** Meldet eine gefundene Version an das Fenster. Mit `open` geht gleich die Entscheidung auf. */
const announce = (found: Found, open: boolean) => window.dispatchEvent(new CustomEvent('bp-update', { detail: { found, open } }))

/** Prüfbilder entstehen ohne Frage und Suche. Bedienprüfungen laufen wie bei einem Menschen. */
const still = (start.check && !start.script) || !start.github
/** Ob der Mensch zugestimmt hat und ob heute noch eine Suche fällig ist, entscheidet der Rechenkern. Ohne Internet bleibt sie still. */
const searchAlone = () => checkUpdate(true).then((f) => { if (f) announce(f, false) }, () => undefined)

/** Die tägliche Suche beim Start */
export const checkDaily = () => {
  if (still) return () => undefined
  const t = setTimeout(searchAlone, 8000)
  return () => clearTimeout(t)
}

const ASKED = 'updates-gefragt'

/** Fragt einmal, ob die App von selbst suchen darf. Ohne Antwort fragt sie beim nächsten Start wieder. */
export function UpdateAsk({ store }: { store: (k: string, v: string) => Promise<void> }) {
  const { settings } = useApp()
  const [open, setOpen] = useState(false)
  const [error, setError] = useState('')
  const busy = useRef(false)
  const answered = settings.updates_auto === 'ja' || settings.updates_auto === 'nein'
  useEffect(() => {
    if (still || answered || sessionStorage.getItem(ASKED)) return
    let t = 0, live = true, last = Date.now()
    const active = () => { last = Date.now() }
    // Nie über einem anderen Fenster oder der Einrichtung und nicht mitten in einer Eingabe
    const look = () => {
      if (document.querySelector('.scrim, .start, .menu, .drop-over')) active()
      else if (Date.now() - last > 1500) { clearInterval(t); setOpen(true) }
    }
    updateStatus().then((s) => { if (live && s.ready && s.consent === 'offen') t = window.setInterval(look, 200) }, () => undefined)
    window.addEventListener('keydown', active, true); window.addEventListener('mousedown', active, true)
    return () => { live = false; clearInterval(t); window.removeEventListener('keydown', active, true); window.removeEventListener('mousedown', active, true) }
  }, [answered])
  if (!open) return null
  // Gilt bis zum nächsten Start, auch wenn sich das Fenster zwischendurch neu lädt
  const shut = () => { sessionStorage.setItem(ASKED, '1'); setOpen(false) }
  const answer = async (v: 'ja' | 'nein') => {
    if (busy.current) return
    busy.current = true; setError('')
    try { await store('updates_auto', v); shut(); if (v === 'ja') searchAlone() } catch (e) { setError(errText(e)) } finally { busy.current = false }
  }
  return <Modal title="Nach neuen Versionen suchen" onClose={shut}>
    <div className="update">
      <p>Darf Buchhaltungspro einmal am Tag nach neuen Versionen suchen? GitHub sieht dabei deine Internetadresse, aber nichts aus deiner Buchhaltung.</p>
      {error && <p className="notice bad" role="alert"><CircleAlert size={15} />Deine Antwort ließ sich nicht speichern, deshalb suche ich nicht von selbst. {error}</p>}
      <div className="either"><Button onClick={() => answer('ja')}>Ja, täglich suchen</Button><Button onClick={() => answer('nein')}>Nein, ich suche selbst</Button></div>
      <small>Du kannst das jederzeit in den Einstellungen ändern.</small>
    </div>
  </Modal>
}

export function UpdateCard() {
  const { settings, setSetting, toast } = useApp()
  const { run, busy } = useAction()
  const [s, setS] = useState<UpdateStatus | null>(null)
  const [fresh, setFresh] = useState(false)
  useEffect(() => { updateStatus().then(setS, () => undefined) }, [settings.updates_auto, fresh])
  if (!s) return null
  const look = () => run(async () => { const f = await checkUpdate(false); setFresh((x) => !x); if (f) announce(f, true); else toast(`Du hast die neueste Version ${s.version}.`) })
  return <section className="card" id="updates"><h2>Updates</h2>
    <p>Du nutzt Version {s.version}.{s.ready && s.last ? ` Zuletzt gesucht am ${dateTime(s.last)}.` : ''}</p>
    {!s.ready && <p className="notice"><CircleAlert size={15} />{s.why}</p>}
    {start.github && <>
      <label className="check-line"><input type="checkbox" checked={settings.updates_auto === 'ja'} onChange={(e) => setSetting('updates_auto', e.target.checked ? 'ja' : 'nein')} /><span>Einmal am Tag nach Updates suchen<small>Dabei fragt die App bei GitHub nach der neuesten Version. GitHub sieht deine Internetadresse, aber nichts aus deiner Buchhaltung. Ohne Häkchen sucht sie nie von selbst.{s.ready ? '' : ' Bis Updates eingerichtet sind, fragt sie nicht.'}</small></span></label>
      <div className="row gap">{s.ready && <Button icon={<RefreshCw size={15} />} busy={busy} onClick={look}>Jetzt suchen</Button>}<Button kind="ghost" onClick={() => openPage('versionen')}>Alle Versionen ansehen</Button></div></>}
  </section>
}

export function UpdateDialog({ found, onClose, onDone }: { found: Found; onClose: () => void; onDone: () => void }) {
  const [state, setState] = useState<'' | 'busy' | 'done'>('')
  const [part, setPart] = useState(0)
  const [error, setError] = useState('')
  const [kept, setKept] = useState('')
  useEffect(() => { const h = (e: Event) => setPart((e as CustomEvent).detail); window.addEventListener('bp-update-progress', h); return () => window.removeEventListener('bp-update-progress', h) }, [])
  const install = async () => {
    setState('busy'); setError(''); setPart(0)
    try { setKept((await installUpdate()).split(/[\\/]/).pop() ?? ''); setState('done'); onDone() } catch (e) { setError(errText(e)); setState('') }
  }
  if (state === 'done') return <Modal title={`Version ${found.version} ist da`} onClose={onClose} foot={<><Button onClick={onClose}>Später neu starten</Button><Button kind="primary" onClick={() => restartApp()}>Jetzt neu starten</Button></>}>
    <div className="update"><p className="notice good"><CircleCheck size={15} />Das Update ist eingespielt. Es gilt ab dem nächsten Start.</p><p className="soft">Deine Buchhaltung von vorher liegt im Datenordner: <span className="mono">{kept}</span></p></div></Modal>
  const busy = state === 'busy'
  return <Modal title={`Neue Version ${found.version}`} onClose={() => { if (!busy) onClose() }} foot={<><Button disabled={busy} onClick={onClose}>Später</Button><Button kind="primary" icon={<Download size={15} />} busy={busy} onClick={install}>{error ? 'Noch einmal versuchen' : 'Jetzt aktualisieren'}</Button></>}>
    <div className="update">
      <p>Du nutzt gerade {found.current}. Vor dem Einspielen prüfe ich die Signatur und sichere deine Buchhaltung.</p>
      {found.notes && <><h3>Das ist neu</h3><p className="notes">{found.notes}</p></>}
      {busy && <div role="status"><progress max={100} value={part} aria-label="Fortschritt" /><small>{part < 100 ? `${part} % geladen` : 'Ich prüfe, sichere und spiele ein.'}</small></div>}
      {error && <p className="notice bad" role="alert"><CircleAlert size={15} />{error}</p>}
    </div>
  </Modal>
}
