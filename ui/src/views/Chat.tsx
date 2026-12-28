// Chat für Aufgaben in der App. Was die AI nachsehen will, zeigt die App vor dem Senden. Gebucht wird hier nie, Vorschläge warten unter „Vorschläge“.
import { ArrowRight, Database, Send, Sparkles } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { Antwort } from '../antwort'
import { errText, useApp } from '../app'
import { ki, type Json } from '../host'
import { Button, Empty, Page } from '../ui'
import { AboHinweis, istGrenze, NAMEN, nutzung, useKi, Wortlaut } from './Ki'

const BEREICH: Record<string, string> = { home: 'Übersicht', inbox: 'Belegeingang', tasks: 'Aufgaben', bank: 'Bank', docs: 'Belege', invoices: 'Rechnungen', contacts: 'Kontakte', journal: 'Buchungen', reports: 'Auswertungen', closing: 'Monatsabschluss', vorschlaege: 'Vorschläge' }
const FRAGEN = ['Welche Belege warten noch auf mich?', 'Wofür habe ich diesen Monat am meisten ausgegeben?', 'Welche Rechnungen sind noch offen?']

/** Gespräche je Firma, nur bis die App schließt. Sie stehen in keiner Datei. */
interface Talk { verlauf: Json[]; wartet: Json | null; frei: boolean; fehler: string; laeuft: boolean }
const talks: Record<number, Talk> = {}
const leer = (): Talk => ({ verlauf: [], wartet: null, frei: false, fehler: '', laeuft: false })

export function Chat() {
  const { company, go, bump, settings, land, kann } = useApp()
  const k = useKi()
  const id: number = company.id
  const [t, setT] = useState<Talk>(() => talks[id] ?? leer())
  const [text, setText] = useState('')
  const live = useRef(true)
  const end = useRef<HTMLDivElement>(null)
  // Eine Antwort zählt auch, wenn die Ansicht inzwischen gewechselt hat
  const set = (x: Partial<Talk>) => { talks[id] = { ...(talks[id] ?? leer()), ...x }; if (live.current) setT(talks[id]) }
  useEffect(() => { live.current = true; const i = setInterval(() => { if (talks[id] && talks[id] !== t) setT(talks[id]) }, 400); return () => { live.current = false; clearInterval(i) } }, [id, t])
  useEffect(() => { end.current?.scrollIntoView({ block: 'end' }) }, [t])

  const weiter = async (verlauf: Json[], frei: boolean) => {
    set({ verlauf, frei, wartet: null, fehler: '', laeuft: true })
    try {
      const r = await ki('chat', { verlauf, frei })
      // Ein neues Gespräch hat dieses inzwischen ersetzt
      if (talks[id].verlauf !== verlauf) return
      set({ verlauf: [...verlauf, ...r.neu], wartet: r.wartet ?? null, fehler: r.fehler ?? '', laeuft: false })
      if (r.neu.some((e: Json) => e.vorschlag)) bump()
    } catch (e) { if (talks[id].verlauf === verlauf) set({ fehler: errText(e), laeuft: false }) }
  }
  const senden = async (s: string) => {
    const frage = s.trim()
    if (!frage || t.laeuft || t.wartet) return
    const verlauf = [...t.verlauf, { von: 'mensch', text: frage }]
    try {
      if (!(await k.darf('chat', { verlauf }))) return
      setText(''); await weiter(verlauf, t.frei)
    } catch (e) { set({ fehler: errText(e) }) }
  }
  const zeigen = (ja: boolean, frei = false) => weiter([...t.verlauf, ja ? t.wartet : { von: 'app', werkzeug: t.wartet!.werkzeug, titel: 'Nicht gesendet', ergebnis: { abgelehnt: 'Der Mensch möchte diese Daten nicht senden.' } }], frei || t.frei)
  const name = NAMEN[settings['ki:anbieter']] ?? ''

  if (!k.aktiv) return <Page title="AI-Chat"><Empty icon={<Sparkles size={34} />} title="Die AI ist aus" action={<Button kind="primary" onClick={() => go('settings', { tab: 'ai' })}>AI einrichten</Button>}>Mit deinem ChatGPT-Abo kannst du hier Fragen zu deiner Buchhaltung stellen. Es geht auch mit einem API-Schlüssel.</Empty></Page>
  return (
    <Page wide title="AI-Chat" sub={`Mit ${name}. Die AI kann nachsehen und vorschlagen, buchen kannst nur du.`} actions={t.verlauf.length > 0 && <Button onClick={() => { talks[id] = leer(); setT(talks[id]) }}>Neues Gespräch</Button>}>
      <div className="chat">
        <div className="chat-log" role="log" aria-label="Gespräch">
          {!t.verlauf.length && <Empty icon={<Sparkles size={34} />} title="Was möchtest du wissen?" action={<div className="row">{FRAGEN.map((f) => <Button key={f} onClick={() => senden(f)}>{f}</Button>)}</div>}>Antworten einer AI können falsch sein und ersetzen nicht das Gespräch mit {land.worte.mit_berater}. Das Gespräch verschwindet, wenn du die App schließt.</Empty>}
          {t.verlauf.map((e, i) => e.von === 'app' ? <div key={i} className="chat-note">{e.vorschlag ? <><Sparkles size={14} /><span>Vorschlag angelegt. Gebucht ist nichts.</span><Button kind="ghost" icon={<ArrowRight size={14} />} onClick={() => go('vorschlaege')}>Prüfen</Button></> : <><Database size={14} /><span>{e.ergebnis?.fehler ? `Grund an ${name} gesendet: ${e.titel}` : e.ergebnis?.abgelehnt ? e.titel : `${e.titel} und an ${name} gesendet`}</span></>}</div>
            : (e.text || e.oeffnen) && <div key={i} className={`chat-msg ${e.von}`}><small>{e.von === 'mensch' ? 'Du' : name}</small>{e.von === 'mensch' ? <p>{e.text}</p> : <Antwort text={e.text ?? ''} />}{BEREICH[e.oeffnen] && (e.oeffnen !== 'invoices' || kann('rechnungen')) && <Button icon={<ArrowRight size={14} />} onClick={() => go(e.oeffnen)}>{BEREICH[e.oeffnen]} öffnen</Button>}</div>)}
          {t.wartet && <section className="chat-ask" aria-label="Rückfrage"><h3>{t.wartet.ergebnis.fehler ? `Das hat nicht geklappt. Darf ${name} den Grund sehen?` : `${name} möchte das sehen: ${t.wartet.titel.replace(/ gelesen$/, '')}`}</h3>
            <Wortlaut data={[t.wartet.ergebnis]} />
            <div className="row"><Button kind="primary" onClick={() => zeigen(true)}>Senden</Button><Button onClick={() => zeigen(true, true)}>Senden und hier nicht mehr fragen</Button><Button kind="ghost" onClick={() => zeigen(false)}>Nicht senden</Button></div></section>}
          {t.laeuft && <p className="chat-note" role="status"><span className="spinner" />{name} antwortet</p>}
          {t.fehler && <div className="notice bad" role="alert"><span>{t.fehler}</span>{istGrenze(t.fehler) && <Button onClick={() => { nutzung().catch((e) => set({ fehler: errText(e) })) }}>Nutzung verwalten</Button>}{t.verlauf.length > 0 && !t.wartet &&<Button onClick={() => weiter(t.verlauf, t.frei)}>Noch einmal</Button>}</div>}
          <div ref={end} />
        </div>
        <form className="chat-in" onSubmit={(e) => { e.preventDefault(); senden(text) }}>
          <textarea rows={2} aria-label="Nachricht" placeholder={t.wartet ? 'Entscheide zuerst, ob die Daten gesendet werden dürfen.' : 'Frage zu deiner Buchhaltung'} disabled={!!t.wartet} value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); senden(text) } }} />
          <Button kind="primary" icon={<Send size={15} />} disabled={!text.trim() || t.laeuft || !!t.wartet} onClick={() => senden(text)}>Senden</Button>
          <AboHinweis />
        </form>
      </div>
    </Page>
  )
}
