import { ArrowLeft, CircleAlert, CircleCheck, Download, FileDown, Lock, Unplug } from 'lucide-react'
import { useEffect, useState } from 'react'
import { useAction, useApp, useLoad, type Land } from '../app'
import { date, dateTime, eur, money, periodRange, plural, today } from '../fmt'
import { call, reveal, saveFile, SHOW_FILE, type Json, type OutFile } from '../host'
import { AccountPicker, Button, Empty, Loading, Page, PeriodPicker, rowProps, Segmented, Tag, Unchecked } from '../ui'

/** Datei sichern, im Verlauf vermerken und den Weg dorthin anbieten */
export function useExport() {
  const { toast, bump } = useApp()
  const { run, busy } = useAction()
  return { busy, save: (make: () => Promise<OutFile>, kind: string, detail = '') => run(async () => {
    const f = await make()
    const path = await saveFile(f)
    if (!path) return false
    await call('export.record', { kind, name: f.name, detail })
    toast(`„${f.name}“ gesichert.`, { action: { label: SHOW_FILE, run: () => reveal(path) } })
    bump()
    return true
  }) }
}

/** Reiter in der Reihenfolge des Landes. Das Kontenblatt steht vor dem Journal, das Kassenbuch hat einen eigenen Bereich. */
const tabs = (l: Land) => l.berichte.filter(([id]) => id !== 'kasse').flatMap(([id, reiter]): [string, string][] => (id === 'journal' ? [['konto', 'Kontenblatt'], [id, reiter]] : [[id, reiter]]))

export function Reports() {
  const { params, period, setPeriod, go, company, land, accounts, checks } = useApp()
  const [id, setId] = useState<string>(params?.id ?? land.ergebnisbericht)
  const meldung = id === land.steuerbericht || id === 'zm'
  const halb = company.vat_period === 'halbjahr'
  const [account, setAccount] = useState<string>(params?.account ?? '')
  const [back, setBack] = useState('')
  const { save, busy } = useExport()
  // Das Jahresergebnis ist eine Jahresrechnung, die Steuermeldung nie
  const natural = (v: string) => { if (v === land.ergebnisbericht && period.mode !== 'year') setPeriod({ mode: 'year', year: period.year, idx: 0 }) }
  useEffect(() => natural(params?.year ? land.ergebnisbericht : id), [])
  useEffect(() => {
    // Wer halbjährlich abrechnet, sieht hier nur Halbjahre
    if (!meldung || (period.mode !== 'year' && (period.mode === 'half') === halb)) return
    const last = [company.last_activity || today(), today()].sort()[0]
    const month = period.mode !== 'year' ? +periodRange(period).to.slice(5, 7) - 1 : +last.slice(0, 4) === period.year ? +last.slice(5, 7) - 1 : 11
    const mode = halb ? 'half' : company.vat_period === 'quartal' ? 'quarter' : 'month'
    setPeriod({ mode, year: period.year, idx: Math.floor(month / { half: 6, quarter: 3, month: 1 }[mode]) })
  }, [meldung, halb, period, setPeriod, company])
  useEffect(() => { if (id === 'konto' && !account) setAccount([...accounts].sort((a, b) => b.used - a.used)[0]?.no ?? '') }, [id, account, accounts])
  const range = periodRange(period)
  const p = { id, ...range, account }
  const { data: r, error } = useLoad(id === 'konto' && !account ? null : 'report', p)
  const fresh = r && r.id === id
  const open = (x: Json) => { if (x.document) go('doc', { id: x.document }); else if (x.account) { setBack(id); setAccount(x.account); setId('konto') } }
  return (
    <Page title="Auswertungen" sub={fresh ? r.subtitle : undefined} actions={<><PeriodPicker only={meldung ? (halb ? ['half'] : ['month', 'quarter']) : undefined} /><Button icon={<Download size={15} />} busy={busy} disabled={!fresh} onClick={() => save(() => call('report.pdf', p), 'PDF', r.title)}>Als PDF sichern</Button></>}>
      <div className="filters"><Segmented label="Auswertung" value={id} onChange={(v) => { natural(v); setId(v); setBack('') }} options={tabs(land)} /></div>
      {id === 'konto' && <div className="filters">{back && <Button kind="ghost" icon={<ArrowLeft size={15} />} onClick={() => { setId(back); setBack('') }}>Zurück</Button>}<AccountPicker value={account} onChange={(a) => setAccount(a.no)} /></div>}
      {!fresh ? <Loading error={error} /> : <article className="report">
        <header><h2>{r.title}</h2>
          {meldung && <Tag><Unplug size={11} />{land.worte.portal} {land.hinweis ? '' : 'noch '}nicht verbunden</Tag>}
          {!land.hinweis && range.to >= '2027' && ['euer', 'bwa', 'susa', 'ustva'].includes(id) && checks.some((c) => c.id === 'steuer2027' && !c.checked) && <Tag tone="amber"><CircleAlert size={11} />2027 nicht amtlich geprüft</Tag>}
          {id === 'susa' && (r.meta.balanced ? <Tag tone="green"><CircleCheck size={11} />Soll und Haben sind gleich</Tag> : <Tag tone="red">Soll und Haben weichen ab</Tag>)}
        </header>
        {r.rows.length ? <table className={`report-table ${id}`}>
          <thead><tr>{r.columns.map((c: Json, i: number) => <th key={i} className={c.num ? 'r' : ''}>{c.label}</th>)}</tr></thead>
          <tbody>{r.rows.map((x: Json, i: number) => {
            const link = x.document || x.account
            return <tr key={i} className={`k-${x.kind} ${link ? 'linked' : ''}`} title={link ? (x.document ? 'Beleg öffnen' : 'Kontenblatt öffnen') : undefined} {...(link ? rowProps(() => open(x)) : {})}>
              {x.cells.map((c: Json, n: number) => 'm' in c ? <td key={n} className={`r num ${c.m < 0 ? 'neg' : ''}`}>{money(c.m)}</td> : <td key={n} className={r.columns[n]?.num ? 'r num' : ''}>{c.t}</td>)}
            </tr>
          })}</tbody>
        </table> : <Empty title="Keine Buchungen in diesem Zeitraum">Wähle oben einen anderen Zeitraum.</Empty>}
        {r.notes.map((n: string) => <p key={n} className="soft note">{n}</p>)}
      </article>}
    </Page>
  )
}

/** Buchungen als CSV und Excel für Länder ohne DATEV-Stapel */
function Buchungsliste() {
  const { period, setPeriod, go, company, land } = useApp()
  const [only, setOnly] = useState('1')
  const umfang = { ...periodRange(period), locked_only: only === '1' }
  const { data: d, error } = useLoad('buchungsliste.preview', umfang)
  const { save, busy } = useExport()
  const sichern = (format: string, art: string) => save(() => call('buchungsliste.export', { ...umfang, format }), art, `${d.period}, ${d.count} Zeilen`)
  return <section className="card span">
    <header className="card-head"><h2>Buchungen als Tabelle</h2><Tag>{land.name}, {land.waehrung}</Tag></header>
    <p>Eine Zeile je Buchung mit Konto, Gegenkonto, Steuerschlüssel und Beleg. Du gibst die Datei selbst weiter, die App überträgt nichts.</p>
    <p className="notice"><CircleAlert size={15} />Das ist ein eigenes Format, keines einer Kanzlei-Software. Bitte {land.worte.den_berater}, sich die Datei vorher anzusehen.</p>
    <div className="filters"><Segmented label="Umfang" value={only} onChange={setOnly} options={[['1', 'Nur festgeschriebene'], ['', 'Alle Buchungen']]} /></div>
    {!d ? <Loading error={error} /> : <>
      {d.warnings.length > 0 && <ul className="warnings">{d.warnings.map((w: string) => <li key={w}><CircleAlert size={15} />{w}</li>)}</ul>}
      {d.count ? <>
        <div className="export-line"><div><b>{plural(d.count, 'Zeile', 'Zeilen')}</b><small>{d.period} · Summe {eur(d.sum)}</small><small className="mono">{d.file_name}</small>{d.checked && <small className="checked"><CircleCheck size={13} />Konto für Konto gegen das Journal gerechnet, keine Abweichung</small>}</div>
          <div className="row"><Button icon={<FileDown size={16} />} busy={busy} disabled={!d.checked} onClick={() => sichern('csv', 'Buchungen CSV')}>CSV sichern</Button><Button kind="primary" icon={<FileDown size={16} />} busy={busy} disabled={!d.checked} onClick={() => sichern('xlsx', 'Buchungen Excel')}>Excel sichern</Button></div></div>
        <div className="scroll-x"><table className="list compact"><thead><tr><th>Datum</th><th>Konto</th><th>S/H</th><th className="r">Betrag</th><th>Gegenkonto</th><th>Steuer</th><th>Beleg</th><th>Buchungstext</th><th /></tr></thead>
          <tbody>{d.records.map((r: Json, i: number) => <tr key={i}><td className="num">{date(r.date)}</td><td className="num" title={r.account_name}>{r.account}</td><td>{r.side}</td><td className="r num">{money(r.amount)}</td><td className="num" title={r.counter_name}>{r.counter}</td><td title={r.tax_label}>{r.tax}</td><td>{r.reference}</td><td className="soft">{r.text}</td><td>{r.locked && <Lock size={12} aria-label="festgeschrieben" />}</td></tr>)}</tbody></table></div>
        {d.count > d.records.length && <p className="soft">und {d.count - d.records.length} weitere</p>}
      </> : <Empty title={only ? 'Nichts festgeschrieben in diesem Zeitraum' : 'Keine Buchungen in diesem Zeitraum'} action={<div className="row">{company.locked_until && only && <Button onClick={() => setPeriod({ mode: 'month', year: +company.locked_until.slice(0, 4), idx: +company.locked_until.slice(5, 7) - 1 })}>Letzten festen Monat zeigen</Button>}<Button onClick={() => go('journal', { lock: true })}>Zeitraum festschreiben</Button></div>}>{only ? 'Schreibe den Zeitraum fest oder wähle „Alle Buchungen“ für einen Probelauf.' : 'Wähle oben einen anderen Zeitraum.'}</Empty>}
    </>}
  </section>
}

export function Export() {
  const { period, setPeriod, go, company, land, kann } = useApp()
  const [only, setOnly] = useState('1')
  const range = periodRange(period)
  const { data: d, error } = useLoad(kann('datev') ? 'datev.preview' : null, { ...range, locked_only: only === '1' })
  const { data: list } = useLoad<Json[]>('export.list')
  const { save, busy } = useExport()
  return (
    <Page title="Export" sub={`Für ${land.worte.den_berater} oder dein Archiv`} actions={<PeriodPicker />}>
      <div className="export-grid">
        {kann('datev') && <section className="card span">
          <header className="card-head"><h2>DATEV-Buchungsstapel</h2><Tag><Unplug size={11} />DATEV noch nicht verbunden</Tag></header>
          <p>Du bekommst eine CSV-Datei, die deine Kanzlei importieren kann. Es wird nichts automatisch übertragen.</p>
          <Unchecked id="datev" />
          <div className="filters"><Segmented label="Umfang" value={only} onChange={setOnly} options={[['1', 'Nur festgeschriebene'], ['', 'Alle Buchungen']]} /></div>
          {!d ? <Loading error={error} /> : <>
            {d.warnings.length > 0 && <ul className="warnings">{d.warnings.map((w: string) => <li key={w}><CircleAlert size={15} />{w}</li>)}</ul>}
            {d.count ? <>
              <div className="export-line"><div><b>{plural(d.count, 'Buchungssatz', 'Buchungssätze')}</b><small>{d.period} · Umsatz {eur(d.sum)}</small><small className="mono">{d.file_name}</small>{d.checked && <small className="checked"><CircleCheck size={13} />Konto für Konto gegen das Journal gerechnet, keine Abweichung</small>}</div>
                <Button kind="primary" icon={<FileDown size={16} />} busy={busy} disabled={!d.checked} onClick={() => save(() => call('datev.export', { ...range, locked_only: only === '1' }), 'DATEV-Buchungsstapel', `${d.period}, ${d.count} Buchungssätze`)}>CSV sichern</Button></div>
              <table className="list compact"><thead><tr><th>Datum</th><th className="r">Umsatz</th><th>S/H</th><th>Konto</th><th>Gegenkonto</th><th>BU</th><th>Belegfeld 1</th><th>Buchungstext</th><th /></tr></thead>
                <tbody>{d.records.slice(0, 60).map((r: Json, i: number) => <tr key={i}><td className="num">{date(r.date)}</td><td className="r num">{money(r.amount)}</td><td>{r.side}</td><td className="num">{r.account}</td><td className="num">{r.counter}</td><td className="num">{r.bu}</td><td>{r.reference}</td><td className="soft">{r.text}</td><td>{r.locked && <Lock size={12} aria-label="festgeschrieben" />}</td></tr>)}</tbody></table>
              {d.count > 60 && <p className="soft">und {d.count - 60} weitere</p>}
            </> : <Empty title={only ? 'Nichts festgeschrieben in diesem Zeitraum' : 'Keine Buchungen in diesem Zeitraum'} action={<div className="row">{company.locked_until && only && <Button onClick={() => setPeriod({ mode: 'month', year: +company.locked_until.slice(0, 4), idx: +company.locked_until.slice(5, 7) - 1 })}>Letzten festen Monat zeigen</Button>}<Button onClick={() => go('journal', { lock: true })}>Zeitraum festschreiben</Button></div>}>{only ? 'Schreibe den Zeitraum fest oder wähle „Alle Buchungen“ für einen Probelauf.' : 'Wähle oben einen anderen Zeitraum.'}</Empty>}
          </>}
        </section>}
        {kann('buchungsliste') && <Buchungsliste />}
        <section className="card"><h2>Auswertungen als PDF</h2><ul className="pdfs">{land.berichte.map(([id, , l]) => <li key={id}><span>{l}</span><Button kind="ghost" icon={<Download size={14} />} busy={busy} onClick={() => save(() => call('report.pdf', { id, ...range }), 'PDF', l)}>PDF sichern</Button></li>)}</ul></section>
        <section className="card"><h2>Bisherige Exporte</h2>{list?.length ? <ul className="recent">{list.map((x) => <li key={x.id}><span><b>{x.kind}</b> {x.name}</span><time>{dateTime(x.created)}</time></li>)}</ul> : <p className="soft">Noch nichts exportiert.</p>}</section>
      </div>
    </Page>
  )
}
