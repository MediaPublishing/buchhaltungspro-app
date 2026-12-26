// Mit dem eigenen AI-Abo verbinden: ChatGPT direkt in der App, Claude, Gemini und Grok über deren eigene AI-App.
import { Fragment, useEffect, useRef, useState } from 'react'
import { errText, useAction, useApp, useLoad } from '../app'
import { aboAbbrechen, aboAbmelden, aboAnmelden, aboStatus, call, ki, type AboStand, type Json } from '../host'
import { openHelp } from '../help'
import { Button, Loading, Tag, Unchecked } from '../ui'
import { Modell, NAMEN, nutzung, Wohin, Zustimmungen } from './Ki'

/** Die drei Karten für die eigene AI-App und die App, mit der es dort losgeht */
const APPS: [name: string, app: string, text: string][] = [
  ['Claude', 'Claude Desktop', 'Deine Claude-App liest und schlägt vor, was du freigibst.'],
  ['Gemini', 'Antigravity', 'Geht mit Antigravity, der AI-App von Google.'],
  ['Grok', 'Grok Build', 'Geht mit Grok Build, der AI-App von xAI.'],
]

export function AboCards({ onApp }: { onApp: (app: string) => void }) {
  const { bump, toast, ask, settings, setSetting, tick } = useApp()
  const { run, busy } = useAction()
  const { data } = useLoad<Json>('ki.status')
  const [abo, setAbo] = useState<AboStand | null>(null)
  const [error, setError] = useState('')
  const [wartet, setWartet] = useState(false)
  const da = useRef(true)
  const laden = () => aboStatus().then((s) => { if (da.current) { setAbo(s); setError('') } }, (e) => { if (da.current) setError(errText(e)) })
  useEffect(() => { da.current = true; laden(); return () => { da.current = false } }, [tick])

  const a = data?.liste.find((x: Json) => x.id === 'chatgpt')
  const aktiv = data?.anbieter === 'chatgpt'
  const an = !!abo?.angemeldet

  const nutzen = (ja: boolean) => run(async () => { await call('ki.waehlen', { anbieter: ja ? 'chatgpt' : '' }); bump(); toast(ja ? 'Die AI in Buchhaltungspro nutzt jetzt dein ChatGPT-Abo.' : 'AI ausgeschaltet. Du bleibst angemeldet.') })
  const anmelden = async () => {
    const vorher = NAMEN[data?.anbieter] ?? ''
    setWartet(true)
    try {
      const s = await aboAnmelden()
      if (da.current) setAbo(s)
      if (s.nutzung) {
        await call('ki.waehlen', { anbieter: 'chatgpt' })
        // Ohne Liste gibt es kein Modell. Die Anmeldung steht trotzdem, die Liste lässt sich später laden.
        await ki('modelle', { anbieter: 'chatgpt' }).catch((e) => toast(errText(e), { error: true }))
      }
      bump()
      if (s.nutzung && !settings['abo_erklaert']) {
        setSetting('abo_erklaert', '1')
        await ask({ title: 'ChatGPT ist verbunden', ok: 'Verstanden', nurOk: true, text: <>
          Kontovorschläge, Spalten und Chat laufen ab jetzt über dein ChatGPT-Abo und zählen zu dessen Nutzung. Wie viel du verbraucht hast, siehst du über „Nutzung verwalten“.<br /><br />
          Vor dem ersten Senden zeige ich dir die Daten und frage.{vorher && vorher !== 'ChatGPT' && <><br /><br />Bisher war {vorher} mit Schlüssel gewählt. Der Schlüssel bleibt hinterlegt, du kannst jederzeit zurückwechseln.</>}</> })
      } else toast(s.nutzung ? 'Du bist bei ChatGPT angemeldet.' : 'Angemeldet, aber ohne die Freigabe für dein Abo.', { error: !s.nutzung })
    } catch (e) { toast(errText(e), { error: true }) } finally { if (da.current) setWartet(false) }
  }
  const abmelden = async () => {
    if (!(await ask({ title: 'Von ChatGPT abmelden?', ok: 'Abmelden', danger: true, text: 'Buchhaltungspro gibt den Zugang bei OpenAI zurück und löscht die Anmeldung von diesem Gerät. Danach kannst du dich mit einem anderen Konto anmelden.' }))) return
    run(async () => {
      const ok = await aboAbmelden()
      bump()
      toast(ok ? 'Abgemeldet. OpenAI hat den Zugang widerrufen.' : 'Auf diesem Gerät bist du abgemeldet. OpenAI hat den Widerruf nicht bestätigt. Entferne Buchhaltungspro deshalb auch in den Einstellungen von ChatGPT.', { error: !ok })
    })
  }
  // Der Text des Knopfs steht so in den Vorgaben von OpenAI. Ein Logo zeichnen wir nicht selbst.
  const knopf = wartet
    ? <><p className="soft" role="status"><span className="spinner" /> Bestätige im Browser</p><Button onClick={() => aboAbbrechen()}>Abbrechen</Button></>
    : <Button kind="primary" disabled={!abo} onClick={anmelden}>Continue with ChatGPT</Button>

  return <section className="card abo"><h2>Mit deinem Abo verbinden</h2>
    <p>Hast du schon ein AI-Abo, brauchst du keinen API-Schlüssel. Die AI schlägt vor, du entscheidest. Ohne dein Ja ist alles aus. <button type="button" className="link" onClick={() => openHelp('ai-abo')}>Welcher Weg passt zu mir?</button></p>
    <div className="abos">
      <article data-abo="chatgpt"><header><h3>ChatGPT</h3><small>direkt in der App</small></header>
        {an ? <><p>Angemeldet als <b className="email">{abo?.email ? abo.email.split(/(?=@)/).map((x, i) => <Fragment key={i}>{i > 0 && <wbr />}{x}</Fragment>) : 'unbekannt'}</b></p><div className="row">{aktiv ? <Tag tone="green">in Benutzung</Tag> : <Button kind="primary" busy={busy} disabled={!abo?.nutzung} onClick={() => nutzen(true)}>Benutzen</Button>}<Button kind="ghost" busy={busy} onClick={abmelden}>Abmelden</Button></div></>
          : <><p>Kontovorschläge, Spalten und Chat laufen über dein ChatGPT-Abo.</p><div className="row">{knopf}</div></>}
      </article>
      {APPS.map(([name, app, text]) => <article key={name} data-abo={name.toLowerCase()}><header><h3>{name}</h3><small>über deine AI-App</small></header><p>{text}</p><div className="row"><Button onClick={() => onApp(app)}>{name} verbinden</Button></div></article>)}
    </div>
    {error && <p className="notice bad" role="alert">{error}</p>}
    {abo?.abgelaufen && <p className="notice" role="alert">Deine Anmeldung bei ChatGPT gilt nicht mehr. Melde dich mit demselben Konto neu an. <button type="button" className="link" onClick={abmelden}>Oder ganz abmelden</button></p>}
    {an && !abo?.nutzung && <p className="notice">Bei der Anmeldung fehlte die Freigabe, dein Abo zu nutzen. Melde dich ab und neu an und stimme ihr im Browser zu.</p>}
    <Unchecked id="chatgpt" />
    {an && abo?.nutzung && (a ? <div className="ki-anbieter abo-mehr">
      <h3>ChatGPT in Buchhaltungspro</h3>
      {aktiv && <p className="row"><span>ChatGPT-Abo wird genutzt</span><Button onClick={() => run(nutzung)}>Nutzung verwalten</Button><Button kind="ghost" busy={busy} onClick={() => nutzen(false)}>AI ausschalten</Button></p>}
      <Modell a={a} hint="Die Auswahl kommt von deinem Konto, in dessen Reihenfolge." />
      <p>{a.daten}</p>
      <Zustimmungen a={a} />
      {aktiv && <Wohin />}
    </div> : <Loading />)}
    <p className="soft gap">Claude erlaubt die Anmeldung mit dem Abo in fremden Apps nicht. Bei Gemini und Grok ist der Weg ebenfalls die eigene AI-App. Anmeldedaten anderer Programme liest Buchhaltungspro nie.</p>
  </section>
}
