// Zeigt die Antwort einer AI mit Absätzen, Fett, Kursiv, Code, Listen und Tabellen.
// Antworten sind fremde Daten und können Text aus Belegen enthalten. Darum entstehen hier nur React-Elemente aus einer festen Auswahl:
// kein HTML, keine Bilder, keine Links. Was sich nicht sicher lesen lässt, bleibt stehen, wie es kam.
// Jede Zeile wird von vorn nach hinten gelesen, ohne Zurückspringen. Auch absichtlich verschachtelte Antworten brauchen so nur Zeit nach ihrer Länge.
import { Fragment, memo, type ReactNode } from 'react'

/** So viele Teile darf eine Antwort haben, alles danach steht als reiner Text da */
const MAX_TEILE = 10_000
const MAX_SPALTEN = 40
interface Vorrat { teile: number }

const LEER = /\s/, WORT = /[\p{L}\p{N}]/u, BUCHSTABE = /\p{L}/u
// Was vor und nach einer Kursivstelle stehen darf. Rechnungen wie „3 * 4 * 5“ und Dateinamen fallen damit heraus.
const DAVOR = /[\s([{"'„‚“‘«»–—\-:,|>*_]/, DANACH = /[\s)\]}"'“‘”’«»–—\-.,:;!?…|<*_]/

function zeile(s: string, vorrat: Vorrat): ReactNode[] {
  const aus: ReactNode[] = []
  // Höchstens eine offene Stelle je Zeichenfolge, das begrenzt zugleich die Verschachtelung
  const offen: { marke: string; platz: number; ab: number }[] = []
  let roh = 0, keinCode = false
  const dazu = (n: ReactNode) => { aus.push(n); vorrat.teile-- }
  const textBis = (i: number) => { if (i > roh) dazu(s.slice(roh, i)); roh = i }
  const codeEnde = (ab: number) => { for (let j = ab; j < s.length; j++) if (s[j] === '`') { if (s[j + 1] !== '`') return j; while (s[j + 1] === '`') j++ } return -1 }
  for (let i = 0; i < s.length && vorrat.teile > 0;) {
    const c = s[i]
    if (c !== '`' && c !== '*' && c !== '_' && c !== ']' && c !== 'h') { i++; continue }
    // Adressen bleiben Zeichen für Zeichen stehen, auch mit Sternchen darin
    if (c === ']' || c === 'h') {
      let j = i + 1
      if (c === ']' && s[j] === '(') while (j < s.length && s[j] !== ')' && !LEER.test(s[j])) j++
      else if (c === 'h' && (s.startsWith('http://', i) || s.startsWith('https://', i))) { while (j < s.length && !LEER.test(s[j])) j++; while (/[*_)\].,:;!?"'|]/.test(s[j - 1])) j-- }
      i = j; continue
    }
    let n = 1
    while (s[i + n] === c) n++
    if (c === '`') {
      const e = n === 1 && !keinCode ? codeEnde(i + 1) : -1
      if (e < 0) { if (n === 1) keinCode = true; i += n; continue }
      textBis(i); dazu(<code key={aus.length}>{s.slice(i + 1, e)}</code>); i = roh = e + 1; continue
    }
    if (n > 3 || (c === '_' && n > 1)) { i += n; continue }
    const marke = s.slice(i, i + n), vor = s[i - 1] ?? ' ', nach = s[i + n] ?? ' ', fett = n > 1
    // „_entwurf_.pdf“ und „*rechnung*.pdf“ sind Namen, keine Kursivstellen
    const name = (nach === '.' || (c === '_' && nach === '-')) && WORT.test(s[i + n + 1] ?? '')
    const auf = !LEER.test(nach) && (fett ? !WORT.test(vor) : DAVOR.test(vor) && !(c === '_' && vor === '-'))
    const zu = !LEER.test(vor) && (fett ? !WORT.test(nach) : DANACH.test(nach) && !name)
    const k = offen.findIndex((o) => o.marke === marke)
    if (zu && k >= 0 && (fett || BUCHSTABE.test(s.slice(offen[k].ab, i)))) {
      textBis(i); const { platz } = offen[k], innen = aus.splice(platz + 1)
      aus[platz] = n === 1 ? <em key={platz}>{innen}</em> : n === 2 ? <strong key={platz}>{innen}</strong> : <strong key={platz}><em>{innen}</em></strong>
      offen.length = k; roh = i + n
    } else if (zu || auf) {
      if (k >= 0) offen.splice(k, 1)
      // Die Zeichen stehen erst einmal als Text da. Findet sich kein Gegenstück, bleibt es dabei.
      if (auf) { textBis(i); offen.push({ marke, platz: aus.length, ab: i + n }); dazu(marke); roh = i + n }
    }
    i += n
  }
  textBis(s.length)
  return aus
}

/** Zellen einer Tabellenzeile. „\|“ ist ein Strich im Text. */
function zellen(z: string): string[] {
  const t = z.trim(), aus: string[] = []
  let feld = '', ab = t[0] === '|' ? 1 : 0
  for (let i = ab; i < t.length; i++) {
    if (t[i] === '\\' && t[i + 1] === '|') { feld += t.slice(ab, i) + '|'; ab = ++i + 1 } else if (t[i] === '|') { aus.push((feld + t.slice(ab, i)).trim()); feld = ''; ab = i + 1 }
  }
  if (feld || ab < t.length) aus.push((feld + t.slice(ab)).trim())
  return aus
}

/** Beginnt hier eine Tabelle? Dazu gehören nur Zeilen mit genau so vielen Zellen wie der Kopf, sonst stünde ein Betrag in der falschen Spalte. */
function tabelle(z: string[], i: number, vorrat: Vorrat) {
  if (!z[i].includes('|') || !z[i + 1]?.includes('|') || !z[i + 1].includes('-')) return null
  const strich = zellen(z[i + 1]), kopf = zellen(z[i])
  if (kopf.length !== strich.length || kopf.length > MAX_SPALTEN || !strich.every((x) => /^:?-+:?$/.test(x))) return null
  const reihen: string[][] = []
  for (let j = i + 2; j < z.length && z[j].includes('|') && reihen.length * kopf.length < vorrat.teile; j++) {
    const r = zellen(z[j])
    if (r.length !== kopf.length) break
    reihen.push(r)
  }
  return reihen.length ? { kopf, reihen, seite: strich.map((x) => x.endsWith(':') ? (x[0] === ':' ? 'mitte' : 'rechts') : undefined) } : null
}

const PUNKT = /^(?:[-*+]|(0|[1-9]\d{0,2})\.)\s+(\S.*)$/
/** Punkt einer Liste. „- 5,00 €“ allein kann ein Minus sein und bleibt Text. */
const punkt = (z: string) => { const m = PUNKT.exec(z.trim()); return m && (m[1] || !/^(?:CHF\s*)?[\d.,'’\s]+(?:€|EUR|CHF|%)?$/.test(m[2])) ? { nr: m[1], text: m[2] } : null }

const MAX_EBENEN = 3
const einzug = (z: string) => { let n = 0; for (const c of z) if (c === ' ') n++; else if (c === '\t') n += 4; else break; return n }

/** Ein Punkt enthält der Reihe nach Text, Unterlisten und Blöcke wie Tabellen */
interface Teil { liste?: Liste; zeilen?: ReactNode[]; erster?: boolean; block?: ReactNode }
interface Punkt { nr?: string; inhalt: Teil[] }
interface Liste { nummern: boolean; punkte: Punkt[] }

const zeige = (t: Teil, k: number): ReactNode => {
  if (!t.liste) return t.zeilen && !t.erster ? <p key={k}>{t.zeilen}</p> : <Fragment key={k}>{t.zeilen ?? t.block}</Fragment>
  const L = t.liste.nummern ? 'ol' : 'ul'
  // Die Nummer kommt aus der Antwort, „31. Dezember“ zählt nicht einfach weiter
  return <L key={k}>{t.liste.punkte.map((p, n) => <li key={n} value={p.nr ? +p.nr : undefined}>{p.inhalt.map(zeige)}</li>)}</L>
}

function bloecke(text: string): ReactNode[] {
  const z = text.split(/\r?\n/), aus: ReactNode[] = [], vorrat: Vorrat = { teile: MAX_TEILE }
  let absatz: string[] = [], keinZaun = false, i = 0
  const dazu = (n: ReactNode) => aus.push(<Fragment key={aus.length}>{n}</Fragment>)
  const fertig = () => {
    if (absatz.length) dazu(<p>{absatz.map((x, k) => [k ? '\n' : '', ...zeile(x, vorrat)])}</p>)
    absatz = []; vorrat.teile--
  }
  /** Codeblock, Überschrift oder Tabelle ab Zeile i. Geht danach hinter dem Block weiter. */
  const block = (): ReactNode => {
    const t = z[i].trim(), ab = i
    if (t.startsWith('```') && !keinZaun) {
      for (let e = i + 1; e < z.length; e++) if (z[e].trim() === '```') { i = e + 1; return <p>{z.slice(ab, i).join('\n')}</p> }
      keinZaun = true
    }
    const titel = /^#{1,6}\s+(\S.*)$/.exec(t)
    if (titel) { i++; return <p><strong>{zeile(titel[1], vorrat)}</strong></p> }
    const tab = tabelle(z, i, vorrat)
    if (!tab) return null
    i += 2 + tab.reihen.length
    return <div className="breit" tabIndex={0} role="group" aria-label="Tabelle"><table>
      <thead><tr>{tab.kopf.map((x, s) => <th key={s} scope="col" className={tab.seite[s]}>{zeile(x, vorrat)}</th>)}</tr></thead>
      <tbody>{tab.reihen.map((r, k) => <tr key={k}>{r.map((x, s) => <td key={s} className={tab.seite[s]}>{zeile(x, vorrat)}</td>)}</tr>)}</tbody>
    </table></div>
  }
  /** Liste ab Zeile i mit allem, was weiter eingerückt darunter steht */
  const liste = (): Teil[] => {
    const wurzel: Teil[] = [], ebenen: { ein: number; teile: Teil[]; punkt: Punkt }[] = []
    let leer = false
    for (; i < z.length && vorrat.teile > 0; vorrat.teile--) {
      if (!z[i].trim()) { leer = true; i++; continue }
      const p = punkt(z[i]), ein = einzug(z[i])
      if (p) {
        const neu: Punkt = { nr: p.nr, inhalt: [{ zeilen: zeile(p.text, vorrat), erster: true }] }
        while (ebenen.length > 1 && ein < ebenen[ebenen.length - 1].ein) ebenen.pop()
        let e = ebenen[ebenen.length - 1]
        if (!e || (ein >= e.ein + 2 && ebenen.length < MAX_EBENEN)) ebenen.push(e = { ein, teile: e ? e.punkt.inhalt : wurzel, punkt: neu })
        else if (ein < e.ein) e.ein = ein
        const letzte = e.teile[e.teile.length - 1]?.liste
        if (letzte && letzte.nummern === !!p.nr) letzte.punkte.push(neu); else e.teile.push({ liste: { nummern: !!p.nr, punkte: [neu] } })
        e.punkt = neu; i++
      } else {
        if (ein <= ebenen[0].ein) break
        // Nach einer Leerzeile entscheidet die Einrückung, zu welchem Punkt der Text gehört. Sonst ist es der direkt darüber.
        while (leer && ebenen.length > 1 && ein <= ebenen[ebenen.length - 1].ein) ebenen.pop()
        const { inhalt } = ebenen[ebenen.length - 1].punkt, b = block(), davor = inhalt[inhalt.length - 1]
        if (b) inhalt.push({ block: b })
        else {
          const text = zeile(z[i++].trim(), vorrat)
          if (!leer && davor.zeilen) davor.zeilen.push(['\n', ...text]); else inhalt.push({ zeilen: [text] })
        }
      }
      leer = false
    }
    return wurzel
  }
  while (i < z.length) {
    if (vorrat.teile <= absatz.length) { fertig(); dazu(<p>{z.slice(i).join('\n')}</p>); return aus }
    if (!z[i].trim()) { if (absatz.length) fertig(); i++; continue }
    const b = block()
    if (b) { fertig(); dazu(b) } else if (punkt(z[i])) { fertig(); dazu(liste().map(zeige)) } else absatz.push(z[i++])
  }
  fertig()
  return aus
}

export const Antwort = memo(({ text }: { text: string }) => <div className="antwort">{bloecke(text)}</div>)
