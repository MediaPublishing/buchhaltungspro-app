// AI direkt in der App: Anbieter einrichten, vor dem Senden fragen, Konten und Spalten vorschlagen lassen. Von Haus aus ist alles aus.
import { ExternalLink, KeyRound, RefreshCw, Sparkles } from 'lucide-react'
import { useState } from 'react'
import { errText, useAction, useApp, useLoad, type ToastOpts } from '../app'
import { date, plural } from '../fmt'
import { aboAbbrechen, call, ki, KEYSTORE, kiKey, openPage, openrouterVerbinden, type Json } from '../host'
import { openHelp } from '../help'
import { Button, Field, Loading, Segmented, Select, Tag, TextInput, Unchecked } from '../ui'

type Zweck = 'kategorien' | 'tabelle' | 'chat'
const TITEL: Record<Zweck, string> = { kategorien: 'Konten vorschlagen', tabelle: 'Spalten zuordnen', chat: 'Chat' }
export const NAMEN: Record<string, string> = { chatgpt: 'ChatGPT', openai: 'OpenAI', claude: 'Claude', gemini: 'Gemini', grok: 'Grok', openrouter: 'OpenRouter' }

/** Die Daten im Wortlaut, so wie sie hinausgehen */
export const Wortlaut = ({ data }: { data: Json[] }) => <pre className="wortlaut" tabIndex={0} aria-label="Daten im Wortlaut">{data.map((d) => JSON.stringify(d, null, 1)).join('\n\n')}</pre>

export const nutzung = () => openPage('nutzung-chatgpt')
/** So beginnt die Meldung des Rechenkerns, siehe GRENZE in core/src/ki.rs */
export const istGrenze = (text: string) => text.startsWith('Die Nutzungsgrenze deines ChatGPT-Abos')

/** Steht überall dort, wo Anfragen über das Abo laufen */
export function AboHinweis() {
  const { settings } = useApp()
  const { run } = useAction()
  if (settings['ki:anbieter'] !== 'chatgpt') return null
  return <span className="abo-hinweis">ChatGPT-Abo wird genutzt <button type="button" className="link" onClick={() => run(nutzung)}>Nutzung verwalten</button></span>
}

/** Alles, was jemand wissen muss, bevor zum ersten Mal etwas hinausgeht */
function Vorher({ v, zweck, firma }: { v: Json; zweck: Zweck; firma: string }) {
  const docs: Json[] = v.pakete.flatMap((p: Json) => p.daten.belege ?? [])
  return <div className="vorher">
    <p>{zweck === 'kategorien' ? <>{plural(docs.length, 'Beleg geht', 'Belege gehen')} an <b>{v.anbieter.firma}</b>, dazu dein Kontenrahmen{v.pakete.length > 1 && `, aufgeteilt auf ${v.pakete.length} Anfragen`}. Je Beleg sind das Kontakt, Datum, Betrag und der gelesene Text. Darin stehen oft auch IBAN und Adressen. Das Bild oder die PDF-Datei bleibt hier.</>
      : zweck === 'tabelle' ? <>Die Überschriften und die ersten drei Zeilen deiner Tabelle gehen an <b>{v.anbieter.firma}</b>. Der Rest bleibt hier.</>
      : <>Deine Nachrichten gehen an <b>{v.anbieter.firma}</b>. Möchte {v.anbieter.name} Belege, Konten oder Auswertungen sehen, zeige ich dir die Daten jedes Mal vorher und frage.</>}</p>
    {v.anbieter.id === 'openrouter' && <p className="notice">{v.anbieter.hinweis}</p>}
    {docs.length > 0 && <table className="list compact"><thead><tr><th>Kontakt</th><th>Datum</th><th className="r">Betrag</th></tr></thead><tbody>{docs.slice(0, 5).map((d) => <tr key={d.beleg} className="static"><td>{d.kontakt || 'Unbekannt'}</td><td className="num">{date(d.datum)}</td><td className="r num">{d.betrag} €</td></tr>)}</tbody></table>}
    {docs.length > 5 && <p className="soft">und {plural(docs.length - 5, 'weiterer', 'weitere')}</p>}
    <h3>Genau diese Daten gehen hinaus, dazu nur eine feste Anweisung von Buchhaltungspro</h3><Wortlaut data={v.pakete.map((p: Json) => p.daten)} />
    <p>{v.anbieter.daten} Prüfe, ob du das mit den Daten deiner Kunden und Lieferanten darfst.</p>
    <p className="soft">Empfänger: {v.anbieter.adresse}, Modell {v.modell}. Deine Zustimmung gilt für {firma}, {v.anbieter.abo ? 'dein ChatGPT-Abo' : `deinen Schlüssel bei ${v.anbieter.name}`} und „{TITEL[zweck]}“. Danach frage ich dafür nicht mehr. Widerrufen kannst du sie unter „Einstellungen“, „AI-Zugriff“.</p>
  </div>
}

/** Fragt den gewählten Anbieter. Vor dem ersten Mal zeigt es die Daten und holt die Zustimmung. */
export function useKi() {
  const { settings, company, ask, toast, bump, go } = useApp()
  const [stand, setStand] = useState('')
  const aktiv = !!settings['ki:anbieter']
  const pruefen = { action: { label: 'Prüfen', run: () => go('vorschlaege') } }
  const fehler = (e: unknown, mehr = '') => {
    const text = errText(e), o: ToastOpts = { error: true }
    if (istGrenze(text)) o.action = { label: 'Nutzung verwalten', run: () => { nutzung().catch((x) => toast(errText(x), { error: true })) } }
    toast(text + mehr, o)
  }
  /** Liefert die Vorschau, wenn gesendet werden darf, sonst null */
  const darf = async (zweck: Zweck, p: Json = {}): Promise<Json | null> => {
    const v = await call('ki.vorschau', { zweck, ...p })
    if (!v.pakete.length || v.erlaubt) return v
    if (!(await ask({ title: `Darf das an ${v.anbieter.name} gehen?`, ok: 'Zustimmen und senden', body: <Vorher v={v} zweck={zweck} firma={company.name} /> }))) return null
    await call('ki.zustimmung', { anbieter: v.anbieter.id, zweck, ja: true })
    return v
  }
  /** Lässt Konten für alle offenen Belege vorschlagen */
  const konten = async () => {
    setStand('Bereite vor')
    let n = 0, ohne = 0
    try {
      const v = await darf('kategorien')
      if (!v) return
      if (!v.pakete.length) return toast('Kein offener Beleg braucht einen Vorschlag. Vielleicht warten schon welche auf dich.', pruefen)
      for (const [i, p] of v.pakete.entries()) {
        setStand(v.pakete.length > 1 ? `Frage ${v.anbieter.name} (${i + 1} von ${v.pakete.length})` : `Frage ${v.anbieter.name}`)
        const r = await ki('kategorien', { belege: p.belege })
        n += r.vorschlaege.length; ohne += r.ohne.length
      }
      toast(n ? `${plural(n, 'Vorschlag wartet', 'Vorschläge warten')} auf dich.${ohne ? ` Zu ${plural(ohne, 'Beleg', 'Belegen')} kam kein brauchbarer.` : ''}` : `${v.anbieter.name} hatte zu keinem Beleg einen brauchbaren Vorschlag.`, n ? pruefen : {})
    } catch (e) { fehler(e, n ? ` ${plural(n, 'Vorschlag', 'Vorschläge')} kamen vorher an.` : '') } finally { setStand(''); bump() }
  }
  /** Lässt Spalten einer Tabelle zuordnen. Liefert nur, was der Anbieter erkannt hat. */
  const spalten = async (felder: [string, string][], kopf: string[], zeilen: string[][]): Promise<Record<string, number> | null> => {
    const p = { felder, kopf, zeilen }
    setStand('Bereite vor')
    try {
      const v = await darf('tabelle', p)
      if (!v) return null
      setStand(`Frage ${v.anbieter.name}`)
      const r = await ki('tabelle', p), m = r.zuordnung as Record<string, number>
      toast(Object.keys(m).length ? `${v.anbieter.name} hat ${plural(Object.keys(m).length, 'Spalte', 'Spalten')} zugeordnet. Bitte prüfe sie.` : `${v.anbieter.name} hat keine passende Spalte gefunden.`)
      return m
    } catch (e) { fehler(e); return null } finally { setStand('') }
  }
  return { aktiv, stand, darf, konten, spalten }
}

/** Knopf für die AI-Hilfe bei Tabellen. Ohne eingerichteten Anbieter gibt es ihn nicht. */
export function SpaltenKnopf({ felder, kopf, zeilen, onResult }: { felder: [string, string][]; kopf: string[]; zeilen: string[][]; onResult: (m: Record<string, number>) => void }) {
  const k = useKi()
  if (!k.aktiv) return null
  return <><Button icon={<Sparkles size={15} />} busy={!!k.stand} onClick={async () => { const m = await k.spalten(felder, kopf, zeilen); if (m && Object.keys(m).length) onResult(m) }}>{k.stand || 'AI ordnet zu'}</Button><AboHinweis /></>
}

/** Modell wählen, aus der geladenen Liste oder von Hand. `a` ist ein Eintrag aus ki.status. */
export function Modell({ a, hint }: { a: Json; hint: string }) {
  const { bump, toast } = useApp()
  const { run, busy } = useAction()
  const [hand, setHand] = useState(false)
  const waehlen = (modell: string) => run(async () => { await call('ki.waehlen', { fuer: a.id, modell }); bump(); toast('Modell gewählt.') })
  const laden = () => run(async () => {
    const l = await ki<Json[]>('modelle', { anbieter: a.id })
    setHand(false); bump()
    const fehlt = !!a.modell && !l.some((m) => m.id === a.modell)
    toast(`${plural(l.length, 'Modell', 'Modelle')} geladen.${fehlt ? ` „${a.modell}“ ist nicht dabei, bitte wähle ein anderes.` : ''}`, { error: fehlt })
  })
  // Beim Abo gibt es nur, was das Konto anbietet, also kein Feld von Hand
  const liste: Json[] | null = a.abo ? a.modelle ?? [] : hand ? null : a.modelle
  const fehlt: [string, string][] = !liste || liste.some((m) => m.id === a.modell) ? [] : [[a.modell, a.modell ? `${a.modell} (nicht in der Liste)` : liste.length ? 'Bitte wählen' : 'Zuerst die Liste laden']]
  const text = (m: Json) => (!m.name || m.name === m.id ? m.id : a.abo ? m.name : `${m.name} (${m.id})`)
  return <div className="grid2"><Field label="Modell" hint={hint}>{(f) => liste ? <Select id={f} value={a.modell} disabled={busy || !liste.length} onChange={waehlen} options={[...fehlt, ...liste.map((m) => [m.id, text(m)] as [string, string])]} /> : <TextInput id={f} key={a.modell} value={a.modell} onCommit={(m) => m.trim() && waehlen(m.trim())} />}</Field>
    <Field label="Welche Modelle gibt es?" hint={`Dabei geht nur ${a.abo ? 'deine Anmeldung' : 'dein Schlüssel'} an ${a.firma}, keine Daten aus der Buchhaltung.`}>{() => <div className="row"><Button busy={busy} icon={<RefreshCw size={15} />} onClick={laden}>Liste von {a.name} laden</Button>{liste && !a.abo && <Button kind="ghost" onClick={() => setHand(true)}>Selbst eintragen</Button>}</div>}</Field></div>
}

export function Zustimmungen({ a }: { a: Json }) {
  const { bump, toast } = useApp()
  const { run, busy } = useAction()
  if (!a.erlaubt.length) return <p className="soft">Du hast noch nichts freigegeben. Vor dem Senden zeige ich dir die Daten und frage.</p>
  return <><h3>Du hast zugestimmt</h3><ul className="ja">{a.erlaubt.map((z: Json) => <li key={z.id}><span>{z.name}</span><Button kind="ghost" busy={busy} aria-label={`Zustimmung für ${z.name} widerrufen`} onClick={() => run(async () => { await call('ki.zustimmung', { anbieter: a.id, zweck: z.id, ja: false }); bump(); toast('Widerrufen. Vor dem nächsten Senden frage ich wieder.') })}>Widerrufen</Button></li>)}</ul></>
}

export function Wohin() {
  const { go } = useApp()
  return <div className="row"><Button onClick={() => go('inbox')}>Zum Belegeingang</Button><Button onClick={() => go('chat')}>Chat öffnen</Button></div>
}

/** OpenRouter per Klick im Browser verbinden, dabei auf Wunsch ein Limit setzen */
function MitOpenRouter({ onDone }: { onDone: () => Promise<void> }) {
  const { toast } = useApp()
  const [limit, setLimit] = useState('')
  const [wartet, setWartet] = useState(false)
  const l = limit.trim().replace(',', '.')
  const falsch = !!l && !(Number(l) > 0)
  const verbinden = async () => {
    setWartet(true)
    try { await openrouterVerbinden(l ? Number(l) : null); await onDone() } catch (e) { toast(errText(e), { error: true }) } finally { setWartet(false) }
  }
  return <><Unchecked id="openrouter" />
    <Field label="Limit in US-Dollar, wenn du eines möchtest" hint={falsch ? 'Bitte eine Zahl über 0, zum Beispiel 5.' : 'Mehr als diesen Betrag gibt der Schlüssel nicht aus. Du kannst das Feld leer lassen.'}>{(f) => <div className="row"><TextInput id={f} live inputMode="decimal" placeholder="zum Beispiel 5" value={limit} onCommit={setLimit} disabled={wartet} aria-invalid={falsch} className="kurz" />
      {wartet ? <><span className="soft wartet" role="status"><span className="spinner" />Bestätige im Browser</span><Button onClick={() => aboAbbrechen()}>Abbrechen</Button></> : <Button kind="primary" icon={<ExternalLink size={15} />} disabled={falsch} onClick={verbinden}>Mit OpenRouter verbinden</Button>}</div>}</Field></>
}

/** Einstellungen für alle, die mit Schlüssel und Guthaben bezahlen: Anbieter, Schlüssel, Modell, Zustimmungen */
export function KiCard() {
  const { bump, toast, ask } = useApp()
  const { run, busy } = useAction()
  const { data, error } = useLoad<Json>('ki.status')
  const [wahl, setWahl] = useState<string | null>(null)
  const [neu, setNeu] = useState('')
  if (!data) return <Loading error={error} />
  const liste: Json[] = data.liste.filter((x: Json) => !x.abo)
  const aktiv = liste.some((x) => x.id === data.anbieter) ? data.anbieter : ''
  const id = wahl ?? aktiv
  const a = liste.find((x) => x.id === id)
  const waehlen = (p: Json, text: string) => run(async () => { await call('ki.waehlen', p); bump(); toast(text) })
  const fertig = async (text: string) => { await call('ki.waehlen', { anbieter: id }); bump(); toast(text) }
  const merken = () => run(async () => { await kiKey(id, neu); setNeu(''); await fertig(`Schlüssel hinterlegt. ${a!.name} ist gewählt.`) })
  const weg = async () => {
    if (!(await ask({ title: `Schlüssel für ${a!.name} entfernen?`, ok: 'Entfernen', danger: true, text: `Er verschwindet von diesem Gerät. Im Konto bei ${a!.firma} bleibt er gültig, bis du ihn dort löschst.` }))) return
    run(async () => { await kiKey(id, ''); bump(); toast('Schlüssel entfernt.') })
  }
  const pick = (v: string) => {
    setNeu(''); setWahl(v)
    const x = liste.find((y) => y.id === v)
    // „Aus“ gilt nur für die Schlüssel. Läuft das ChatGPT-Abo, bleibt es an.
    if (!v && aktiv) waehlen({ anbieter: '' }, 'AI ausgeschaltet. Der Schlüssel bleibt hinterlegt.')
    else if (x?.schluessel && v !== data.anbieter) waehlen({ anbieter: v }, `${x.name} ist gewählt.`)
  }
  return <div className="ki"><p>Mit einem API-Schlüssel bezahlst du jede Anfrage einzeln beim Anbieter. Ein Abo zählt dabei nicht mit. <button type="button" className="link" onClick={() => openHelp('ai-eingebaut')}>Wie geht das?</button></p>
    <Segmented label="Anbieter" value={id} onChange={pick} options={[['', 'Aus'], ...liste.map((x) => [x.id, x.name] as [string, string])]} />
    {a && <div className="ki-anbieter">
      {a.hinweis && <p className="notice">{a.hinweis}</p>}
      {!a.schluessel ? <>
        {id === 'openrouter' ? <><MitOpenRouter onDone={async () => { await fertig('OpenRouter ist verbunden. Wähle jetzt ein Modell.'); await ki('modelle', { anbieter: id }).finally(bump) }} /><p>Oder trage einen vorhandenen Schlüssel von Hand ein.</p></> : <p>Dafür brauchst du einen eigenen API-Schlüssel von {a.firma}. {a.firma} rechnet die Nutzung mit dir ab, unabhängig von einem Abo.</p>}
        <div className="row"><Button icon={<ExternalLink size={15} />} onClick={() => run(() => openPage(`schluessel-${id}`))}>Schlüssel bei {a.firma} anlegen</Button></div>
        <Field label={`Schlüssel für ${a.name}`} hint={`Er liegt nur ${KEYSTORE}, nie in der Buchhaltung, einer Sicherung oder einer Rückmeldung.`}>{(f) => <div className="row"><TextInput id={f} key={id} live type="password" autoComplete="off" value={neu} onCommit={setNeu} /><Button kind={id === 'openrouter' ? 'plain' : 'primary'} icon={<KeyRound size={15} />} busy={busy} disabled={!neu.trim()} onClick={merken}>Hinterlegen</Button></div>}</Field></>
      : <><p className="row"><Tag tone="green">Schlüssel hinterlegt</Tag><Button kind="ghost" busy={busy} onClick={weg}>Schlüssel entfernen</Button></p>
        <Modell key={id} a={a} hint={id === 'openrouter' ? 'Es stehen nur Modelle da, die strukturierte Antworten können.' : id === 'grok' ? `Vorschlag: ${a.standard}` : `${a.standard} ist günstig und reicht meistens. ${a.stark} kann mehr und kostet mehr.`} />
        <p>{a.daten}</p>
        <Zustimmungen a={a} />
        {data.anbieter === id && <Wohin />}</>}
    </div>}
  </div>
}
