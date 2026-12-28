// Hilfe je Bildschirm und häufige Fragen. Die Texte stehen in hilfe/hilfe.json. Was in einem Land anders ist, steht in hilfe/at.json und hilfe/ch.json.
import { useEffect, useMemo, useState } from 'react'
import texts from '../../hilfe/hilfe.json'
import at from '../../hilfe/at.json'
import ch from '../../hilfe/ch.json'
import { useApp, type Land } from './app'
import { openReport } from './report'
import { Button, Modal, SearchInput } from './ui'

export interface Faq { id: string; thema: string; frage: string; antwort: string[]; suche: string }
interface Screen { titel: string; kurz: string; schritte: string[]; faq: string[] }
interface Abweichung { ohne: string[]; bildschirme: Record<string, Partial<Screen>>; faq: Faq[] }
const ABWEICHUNG: Record<string, Abweichung> = { AT: at, CH: ch }

/** Hilfe für ein Land: gemeinsame Texte, dann ersetzt oder ergänzt, was dort anders ist. Dieselben Regeln prüft core/tests/hilfe.rs. */
const fertig: Record<string, { faq: Faq[]; screens: Record<string, Screen> }> = {}
const hilfe = (l: Land) => (fertig[l.id] ??= (() => {
  const basis = texts.bildschirme as Record<string, Screen>, x = ABWEICHUNG[l.id]
  if (!x) return { faq: texts.faq as Faq[], screens: basis }
  const w = (s: string) => s.replaceAll('deiner Steuerberatung', l.worte.mit_berater).replaceAll('deine Steuerberatung', l.worte.den_berater)
  const neu = new Map(x.faq.map((f) => [f.id, f]))
  const faq = (texts.faq as Faq[]).filter((f) => !x.ohne.includes(f.id)).map((f) => neu.get(f.id) ?? { ...f, antwort: f.antwort.map(w) })
  return {
    faq: [...faq, ...x.faq.filter((f) => !faq.some((g) => g.id === f.id))],
    screens: Object.fromEntries(Object.entries(basis).map(([k, s]) => { const v = { ...s, ...x.bildschirme[k] }; return [k, { ...v, kurz: w(v.kurz), schritte: v.schritte.map(w) }] })),
  }
})())

/** Umlaute und Groß- und Kleinschreibung spielen bei der Suche keine Rolle */
const plain = (s: string) => s.toLowerCase().replaceAll('ä', 'ae').replaceAll('ö', 'oe').replaceAll('ü', 'ue').replaceAll('ß', 'ss')
const FILL = new Set(['wie', 'was', 'ich', 'ist', 'der', 'die', 'das', 'ein', 'eine', 'einen', 'mein', 'meine', 'und', 'oder', 'zu', 'in', 'mit', 'von', 'kann', 'mache', 'es', 'man'])
/** Jedes gesuchte Wort muss vorkommen. Treffer in der Frage stehen vor Treffern in der Antwort. */
export const searchFaq = (q: string, land: Land): Faq[] => {
  const liste = hilfe(land).faq
  const all = plain(q).split(/[^a-z0-9§.]+/).filter(Boolean)
  const words = all.filter((w) => !FILL.has(w))
  if (!words.length) return all.length ? [] : liste
  return liste.map((f) => {
    const [head, more, body] = [plain(f.frage), plain(`${f.suche} ${f.thema}`), plain(f.antwort.join(' '))]
    const points = words.map((w) => (head.includes(w) ? 4 : more.includes(w) ? 2 : body.includes(w) ? 1 : 0) as number)
    return [f, points.includes(0) ? 0 : points.reduce((a, b) => a + b, 0)] as const
  }).filter((x) => x[1] > 0).sort((a, b) => b[1] - a[1]).map((x) => x[0])
}

export const openHelp = (faq?: string) => window.dispatchEvent(new CustomEvent('bp-help', { detail: { faq } }))

const Question = ({ f, open }: { f: Faq; open?: boolean }) => <details className="faq" open={open}><summary>{f.frage}</summary>{f.antwort.map((p) => <p key={p}>{p}</p>)}</details>

export function HelpDialog({ view, faq, shortcuts, onClose }: { view: string; faq?: string; shortcuts: () => void; onClose: () => void }) {
  const [q, setQ] = useState('')
  const { land } = useApp()
  const { screens, faq: alle } = hilfe(land)
  const s = screens[view] ?? screens.home
  const hits = useMemo(() => searchFaq(q, land), [q, land])
  const themes = [...new Set(hits.map((f) => f.thema))]
  const found = q.trim() !== ''
  useEffect(() => { if (faq) document.querySelector('.help-dialog details[open]')?.scrollIntoView({ block: 'center' }) }, [faq])
  return <Modal size="big" title="Hilfe" onClose={onClose} foot={<><Button kind="ghost" onClick={shortcuts}>Tastaturkürzel</Button><Button onClick={() => { onClose(); openReport('frage') }}>Frage stellen</Button><Button kind="primary" onClick={onClose}>Schließen</Button></>}>
    <div className="help-dialog">
      <SearchInput value={q} onChange={setQ} placeholder="In den häufigen Fragen suchen" />
      <p className="sr" role="status">{found ? `${hits.length} Treffer` : ''}</p>
      {!found && !faq && <section className="help-screen"><h3>{s.titel}</h3><p>{s.kurz}</p><ul>{s.schritte.map((x) => <li key={x}>{x}</li>)}</ul>
        <h4>Dazu wird oft gefragt</h4>{s.faq.map((id) => alle.find((f) => f.id === id)).map((f) => f && <Question key={f.id} f={f} />)}</section>}
      {land.id in ABWEICHUNG && <p className="notice">Du siehst die Hilfe für Firmen {land.ort}. Was die App dort nicht kann, steht unter „Land“.</p>}
      {!found && <h3 className="all">Alle häufigen Fragen</h3>}
      {found ? hits.map((f, i) => <Question key={f.id} f={f} open={i === 0} />) : themes.map((t) => <section key={t}><h4>{t}</h4>{hits.filter((f) => f.thema === t).map((f) => <Question key={f.id} f={f} open={f.id === faq} />)}</section>)}
      {found && !hits.length && <p className="soft">Dazu habe ich nichts gefunden. Versuche ein anderes Wort oder stelle deine Frage über den Knopf unten.</p>}
    </div>
  </Modal>
}
