// AI direkt in der App: Anbieter einrichten, vor dem Senden fragen, Konten und Spalten vorschlagen lassen. Von Haus aus ist alles aus.
import { ExternalLink, KeyRound, Sparkles } from 'lucide-react'
import { useState } from 'react'
import { errText, useAction, useApp, useLoad } from '../app'
import { date, plural } from '../fmt'
import { call, ki, KEYSTORE, kiKey, openPage, type Json } from '../host'
import { openHelp } from '../help'
import { Button, Field, Loading, Segmented, Select, Tag, TextInput } from '../ui'

type Zweck = 'kategorien' | 'tabelle' | 'chat'
const TITEL: Record<Zweck, string> = { kategorien: 'Konten vorschlagen', tabelle: 'Spalten zuordnen', chat: 'Chat' }

/** Die Daten im Wortlaut, so wie sie hinausgehen */
export const Wortlaut = ({ data }: { data: Json[] }) => <pre className="wortlaut" tabIndex={0} aria-label="Daten im Wortlaut">{data.map((d) => JSON.stringify(d, null, 1)).join('\n\n')}</pre>

/** Alles, was jemand wissen muss, bevor zum ersten Mal etwas hinausgeht */
function Vorher({ v, zweck, firma }: { v: Json; zweck: Zweck; firma: string }) {
  const docs: Json[] = v.pakete.flatMap((p: Json) => p.daten.belege ?? [])
  return <div className="vorher">
    <p>{zweck === 'kategorien' ? <>{plural(docs.length, 'Beleg geht', 'Belege gehen')} an <b>{v.anbieter.firma}</b>, dazu dein Kontenrahmen{v.pakete.length > 1 && `, aufgeteilt auf ${v.pakete.length} Anfragen`}. Je Beleg sind das Kontakt, Datum, Betrag und der gelesene Text. Darin stehen oft auch IBAN und Adressen. Das Bild oder die PDF-Datei bleibt hier.</>
      : zweck === 'tabelle' ? <>Die Überschriften und die ersten drei Zeilen deiner Tabelle gehen an <b>{v.anbieter.firma}</b>. Der Rest bleibt hier.</>
      : <>Deine Nachrichten gehen an <b>{v.anbieter.firma}</b>. Möchte {v.anbieter.name} Belege, Konten oder Auswertungen sehen, zeige ich dir die Daten jedes Mal vorher und frage.</>}</p>
    {docs.length > 0 && <table className="list compact"><thead><tr><th>Kontakt</th><th>Datum</th><th className="r">Betrag</th></tr></thead><tbody>{docs.slice(0, 5).map((d) => <tr key={d.beleg} className="static"><td>{d.kontakt || 'Unbekannt'}</td><td className="num">{date(d.datum)}</td><td className="r num">{d.betrag} €</td></tr>)}</tbody></table>}
    {docs.length > 5 && <p className="soft">und {plural(docs.length - 5, 'weiterer', 'weitere')}</p>}
    <h3>Genau diese Daten gehen hinaus, dazu nur eine feste Anweisung von Buchhaltungspro</h3><Wortlaut data={v.pakete.map((p: Json) => p.daten)} />
    <p>{v.anbieter.daten} Prüfe, ob du das mit den Daten deiner Kunden und Lieferanten darfst.</p>
    <p className="soft">Empfänger: {v.anbieter.adresse}, Modell {v.modell}. Deine Zustimmung gilt für {firma} und „{TITEL[zweck]}“. Danach frage ich dafür nicht mehr. Widerrufen kannst du sie unter „Einstellungen“, „AI-Zugriff“.</p>
  </div>
}

/** Fragt den gewählten Anbieter. Vor dem ersten Mal zeigt es die Daten und holt die Zustimmung. */
export function useKi() {
  const { settings, company, ask, toast, bump, go } = useApp()
  const [stand, setStand] = useState('')
  const aktiv = !!settings['ki:anbieter']
  const pruefen = { action: { label: 'Prüfen', run: () => go('vorschlaege') } }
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
    } catch (e) { toast(`${errText(e)}${n ? ` ${plural(n, 'Vorschlag', 'Vorschläge')} kamen vorher an.` : ''}`, { error: true }) } finally { setStand(''); bump() }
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
    } catch (e) { toast(errText(e), { error: true }); return null } finally { setStand('') }
  }
  return { aktiv, stand, darf, konten, spalten }
}

/** Knopf für die AI-Hilfe bei Tabellen. Ohne eingerichteten Anbieter gibt es ihn nicht. */
export function SpaltenKnopf({ felder, kopf, zeilen, onResult }: { felder: [string, string][]; kopf: string[]; zeilen: string[][]; onResult: (m: Record<string, number>) => void }) {
  const k = useKi()
  if (!k.aktiv) return null
  return <Button icon={<Sparkles size={15} />} busy={!!k.stand} onClick={async () => { const m = await k.spalten(felder, kopf, zeilen); if (m && Object.keys(m).length) onResult(m) }}>{k.stand || 'AI ordnet zu'}</Button>
}

/** Einstellungen: Anbieter, Schlüssel, Modell, Zustimmungen */
export function KiCard() {
  const { bump, toast, ask, go } = useApp()
  const { run, busy } = useAction()
  const { data, error } = useLoad<Json>('ki.status')
  const [wahl, setWahl] = useState<string | null>(null)
  const [neu, setNeu] = useState('')
  const [modelle, setModelle] = useState<Record<string, Json[]>>({})
  if (!data) return <Loading error={error} />
  const id = wahl ?? data.anbieter
  const a = data.liste.find((x: Json) => x.id === id)
  const an = data.anbieter !== ''
  const waehlen = (p: Json, text: string) => run(async () => { await call('ki.waehlen', p); bump(); toast(text) })
  const laden = () => run(async () => {
    const l = await ki<Json[]>('modelle', { anbieter: id })
    setModelle((m) => ({ ...m, [id]: l }))
    toast(l.some((m) => m.id === a.modell) ? `${plural(l.length, 'Modell', 'Modelle')} geladen.` : `${plural(l.length, 'Modell', 'Modelle')} geladen. „${a.modell}“ ist nicht dabei, bitte wähle ein anderes.`, { error: !l.some((m) => m.id === a.modell) })
  })
  const merken = () => run(async () => {
    await kiKey(id, neu); setNeu('')
    await call('ki.waehlen', { anbieter: id }); bump()
    toast(`Schlüssel hinterlegt. ${a.name} ist gewählt.`)
  })
  const weg = async () => {
    if (!(await ask({ title: `Schlüssel für ${a.name} entfernen?`, ok: 'Entfernen', danger: true, text: `Er verschwindet von diesem Gerät. Im Konto bei ${a.firma} bleibt er gültig, bis du ihn dort löschst.` }))) return
    run(async () => { await kiKey(id, ''); bump(); toast('Schlüssel entfernt.') })
  }
  const liste = modelle[id]
  return <section className="card ki"><header className="card-head"><h2>AI in Buchhaltungspro</h2>{an ? <Tag tone="green">an</Tag> : <Tag>aus</Tag>}</header>
    <p>Auf Wunsch schlägt eine AI Konten vor, ordnet Spalten in Tabellen zu und hilft im Chat. Sie bucht nie etwas. Alles in Buchhaltungspro funktioniert auch ohne sie. <button type="button" className="link" onClick={() => openHelp('ai-eingebaut')}>Wie geht das?</button></p>
    <Segmented label="Anbieter" value={id} onChange={(v) => { setNeu(''); setWahl(v); if (!v && an) waehlen({ anbieter: '' }, 'AI ausgeschaltet. Der Schlüssel bleibt hinterlegt.'); else if (v && v !== data.anbieter && data.liste.find((x: Json) => x.id === v)?.schluessel) waehlen({ anbieter: v }, `${data.liste.find((x: Json) => x.id === v).name} ist gewählt.`) }} options={[['', 'Aus'], ...data.liste.map((x: Json) => [x.id, x.name] as [string, string])]} />
    {a && <div className="ki-anbieter">
      {a.hinweis && <p className="notice">{a.hinweis}</p>}
      {!a.schluessel ? <><p>Dafür brauchst du einen eigenen API-Schlüssel von {a.firma}. {a.firma} rechnet die Nutzung mit dir ab, unabhängig von einem Abo.</p>
        <div className="row"><Button icon={<ExternalLink size={15} />} onClick={() => run(() => openPage(`schluessel-${id}`))}>Schlüssel bei {a.firma} anlegen</Button></div>
        <Field label={`Schlüssel für ${a.name}`} hint={`Er liegt nur ${KEYSTORE}, nie in der Buchhaltung, einer Sicherung oder einer Rückmeldung.`}>{(f) => <div className="row"><TextInput id={f} key={id} live type="password" autoComplete="off" value={neu} onCommit={setNeu} /><Button kind="primary" icon={<KeyRound size={15} />} busy={busy} disabled={!neu.trim()} onClick={merken}>Hinterlegen</Button></div>}</Field></>
      : <><p className="row"><Tag tone="green">Schlüssel hinterlegt</Tag><Button kind="ghost" busy={busy} onClick={weg}>Schlüssel entfernen</Button></p>
        <div className="grid2"><Field label="Modell" hint={id === 'grok' ? `Vorschlag: ${a.standard}` : `${a.standard} ist günstig und reicht meistens. ${a.stark} kann mehr und kostet mehr.`}>{(f) => liste ? <Select id={f} value={a.modell} onChange={(m) => waehlen({ fuer: id, modell: m }, 'Modell gewählt.')} options={[...(liste.some((m) => m.id === a.modell) ? [] : [[a.modell, `${a.modell} (nicht in der Liste)`] as [string, string]]), ...liste.map((m) => [m.id, m.name && m.name !== m.id ? `${m.name} (${m.id})` : m.id] as [string, string])]} /> : <TextInput id={f} key={a.modell} value={a.modell} onCommit={(m) => waehlen({ fuer: id, modell: m.trim() }, 'Modell gewählt.')} />}</Field>
          <Field label="Welche Modelle gibt es?" hint={`Dabei geht nur dein Schlüssel an ${a.firma}, keine Daten aus der Buchhaltung.`}>{() => <div className="row"><Button busy={busy} onClick={laden}>Liste von {a.name} laden</Button>{liste && <Button kind="ghost" onClick={() => setModelle((m) => { const { [id]: _, ...r } = m; return r })}>Selbst eintragen</Button>}</div>}</Field></div>
        <p>{a.daten}</p>
        {a.erlaubt.length > 0 ? <><h3>Du hast zugestimmt</h3><ul className="ja">{a.erlaubt.map((z: Json) => <li key={z.id}><span>{z.name}</span><Button kind="ghost" busy={busy} aria-label={`Zustimmung für ${z.name} widerrufen`} onClick={() => run(async () => { await call('ki.zustimmung', { anbieter: id, zweck: z.id, ja: false }); bump(); toast('Widerrufen. Vor dem nächsten Senden frage ich wieder.') })}>Widerrufen</Button></li>)}</ul></>
          : <p className="soft">Du hast noch nichts freigegeben. Vor dem Senden zeige ich dir die Daten und frage.</p>}
        {data.anbieter === id && <div className="row"><Button onClick={() => go('inbox')}>Zum Belegeingang</Button><Button onClick={() => go('chat')}>Chat öffnen</Button></div>}</>}
    </div>}
    <p className="soft gap">Hast du ein Abo wie Claude Pro, ChatGPT Plus, Google AI Pro oder SuperGrok? Hier in der App lässt es sich nicht nutzen. Verbinde stattdessen unten deine eigene AI-App, dann arbeitet sie mit deinem Abo.</p>
  </section>
}
