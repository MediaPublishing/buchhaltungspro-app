import { ArrowRight, Check, Circle, Inbox, ListChecks, Lock, Sparkles } from 'lucide-react'
import { useEffect, useState } from 'react'
import { banking, useApp, useLoad, vatStatus } from '../app'
import { date, dateTime, eur, eur0, MONTHS, periodRange, plural } from '../fmt'
import type { Json } from '../host'
import { Button, Loading, monthShort, Page, PeriodPicker, Tag } from '../ui'
import { UploadButton } from './Inbox'
import { Forecast } from './Plan'

/** Einnahmen und Ausgaben je Monat, ein Klick wählt den Monat */
function Chart({ months, current, onPick }: { months: Json[]; current: string; onPick: (m: string) => void }) {
  const [hover, setHover] = useState<string>('')
  const max = Math.max(100000, ...months.flatMap((m) => [m.income, m.expense]))
  const steps = [1, 2, 2.5, 5, 10]
  const pow = 10 ** Math.floor(Math.log10(max / 3))
  const step = steps.map((s) => s * pow).find((s) => max / s <= 4) ?? max
  const top = Math.ceil(max / step) * step
  // „CHF 10’000“ braucht links mehr Platz als „10.000 €“
  const W = 720, H = 210, L = Math.max(64, 12 + eur0(top).length * 6.4), B = 26, T = 12
  const y = (v: number) => T + (H - T - B) * (1 - Math.max(0, v) / top)
  const w = (W - L) / 12
  const shown = months.find((m) => m.month === (hover || current)) ?? months[0]
  return (
    <figure className="chart">
      <figcaption>
        <span>{MONTHS[+shown.month.slice(5) - 1]} {shown.month.slice(0, 4)}</span>
        <span><i className="dot in" />Einnahmen <b className="num">{eur(shown.income)}</b></span>
        <span><i className="dot out" />Ausgaben <b className="num">{eur(shown.expense)}</b></span>
        <span>Ergebnis <b className={`num ${shown.result < 0 ? 'neg' : 'pos'}`}>{eur(shown.result)}</b></span>
      </figcaption>
      <svg viewBox={`0 0 ${W} ${H}`} role="group" aria-label="Einnahmen und Ausgaben je Monat">
        {Array.from({ length: Math.round(top / step) + 1 }, (_, i) => i * step).map((v) => (
          <g key={v}><line x1={L} x2={W} y1={y(v)} y2={y(v)} className="grid" /><text x={L - 10} y={y(v) + 4} textAnchor="end">{eur0(v)}</text></g>
        ))}
        {months.map((m, i) => {
          const x = L + i * w
          return (
            <g key={m.month} className={`bar ${m.month === current ? 'on' : ''}`} role="button" tabIndex={0} aria-pressed={m.month === current} aria-label={`${MONTHS[i]}: Einnahmen ${eur(m.income)}, Ausgaben ${eur(m.expense)}`} onClick={() => onPick(m.month)} onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onPick(m.month) } }} onFocus={() => setHover(m.month)} onBlur={() => setHover('')} onMouseEnter={() => setHover(m.month)} onMouseLeave={() => setHover('')}>
              <rect className="hit" x={x} y={T - 6} width={w} height={H - T + 4} rx={6} />
              <rect className="in" x={x + w / 2 - 15} y={y(m.income)} width={13} height={H - B - y(m.income)} rx={2} />
              <rect className="out" x={x + w / 2 + 2} y={y(m.expense)} width={13} height={H - B - y(m.expense)} rx={2} />
              <text x={x + w / 2} y={H - 8} textAnchor="middle">{monthShort(m.month)}</text>
            </g>
          )
        })}
      </svg>
    </figure>
  )
}

const AGES: [string, string][] = [['noch nicht fällig', 'a0'], ['bis 30 Tage', 'a1'], ['31 bis 60 Tage', 'a2'], ['über 60 Tage', 'a3']]
function OpenItems({ title, v, onClick }: { title: string; v: Json; onClick: () => void }) {
  const total = v.age.reduce((s: number, a: number) => s + Math.max(0, a), 0) || 1
  return (
    <button type="button" className="open-items" onClick={onClick}>
      <span className="top"><span>{title}</span><b className="num">{eur(v.sum)}</b></span>
      <span className="agebar">{v.age.map((a: number, i: number) => a > 0 && <i key={i} className={AGES[i][1]} style={{ width: `${(a / total) * 100}%` }} title={`${AGES[i][0]}: ${eur(a)}`} />)}</span>
      <small>{v.count ? `${plural(v.count, 'Posten', 'Posten')}${v.overdue ? `, davon ${eur(v.overdue)} überfällig` : ', nichts überfällig'}` : 'Nichts offen'}</small>
    </button>
  )
}

export interface FirstStep { title: string; how: string; ok: boolean; button: string; run?: () => void }

/** Erste Schritte einer eigenen Firma, in der Reihenfolge, in der sie am leichtesten fallen */
export function useSteps() {
  const { go, openImport, company, land, counts, settings, vault } = useApp()
  const s = counts.setup, { steuernummer, uid } = land.worte
  const nummer = steuernummer ? `deine ${steuernummer} oder ${uid}` : vatStatus(company) === 'keine' ? '' : `deine ${uid}`
  if (company.is_demo || settings[`start_aus_${company.id}`]) return null
  const steps: FirstStep[] = [
    { title: 'Firma einrichten', how: '', ok: true, button: '' },
    { title: 'Ersten Beleg hochladen', how: 'Zieh eine Rechnung als PDF oder Foto irgendwo ins Fenster. Ich lese Lieferant, Datum, Betrag und Steuer aus.', ok: s.doc, button: '' },
    { title: 'Ersten Beleg buchen', how: 'Vergleiche den Vorschlag mit dem Beleg. Passt er, klickst du auf „Buchen“. Du kannst jede Buchung zurücknehmen.', ok: s.booked, button: 'Beleg ansehen', run: () => go('inbox') },
    { title: 'Bankkonto anlegen', how: 'Name und Kontostand genügen. Dann stimmt dein Saldo vom ersten Tag an.', ok: s.bank, button: 'Konto anlegen', run: () => go('bank') },
    { title: 'Kontoauszug einlesen', how: `Öffne im ${banking(land)} deine Umsätze und exportiere sie als CAMT.053 oder CSV. Die Datei ziehst du hier ins Fenster, ich ordne die Zahlungen deinen Belegen zu.`, ok: s.tx, button: 'Datei auswählen', run: () => openImport() },
    { title: nummer ? `Anschrift und ${steuernummer || uid} ergänzen` : 'Anschrift ergänzen', how: `Straße, PLZ${nummer ? `, Ort und ${nummer}` : ' und Ort'} stehen auf jeder Rechnung, die du schreibst.`, ok: s.address, button: 'Jetzt ergänzen', run: () => go('settings') },
    { title: 'Sicherung einrichten', how: 'Buchhaltungspro legt eine verschlüsselte Kopie auf ein Laufwerk oder in einen Ordner deiner Wahl. Eine Cloud ist nicht nötig. Liegt die Kopie auf einem anderen Gerät, ist auch nach einem Geräteschaden alles da.', ok: !!vault.active, button: 'Sicherung einrichten', run: () => go('settings', { tab: 'daten', vault: 'neu' }) },
  ]
  return { steps, next: steps.find((x) => !x.ok), done: steps.filter((x) => x.ok).length }
}

function Setup({ steps, next, done }: NonNullable<ReturnType<typeof useSteps>>) {
  const { company, setSetting, go } = useApp()
  return (
    <section className="card setup span"><header><h2>Deine ersten Schritte</h2><span className="soft">{done} von {steps.length} erledigt</span></header>
      <ol>{steps.map((x) => <li key={x.title} className={x.ok ? 'ok' : x === next ? 'next' : ''}>{x.ok ? <Check size={18} /> : <Circle size={18} />}<div><b>{x.title}</b>{x === next && <><small>{x.how}</small>{x.run ? <Button kind="primary" onClick={x.run}>{x.button}</Button> : <UploadButton />}</>}</div>{!x.ok && x !== next && x.run && x.title !== 'Ersten Beleg buchen' && <Button kind="ghost" onClick={x.run}>Vorziehen</Button>}</li>)}</ol>
      <p>Du kommst von einem anderen Programm? <button type="button" className="link" onClick={() => go('umstieg')}>Daten übernehmen</button></p>
      <p><button type="button" className="link" onClick={() => setSetting(`start_aus_${company.id}`, '1')}>Ich finde mich allein zurecht, Liste ausblenden</button></p>
    </section>
  )
}

export function Home() {
  const { period, setPeriod, go, company, land, counts } = useApp()
  const w = land.worte
  const guide = useSteps()
  useEffect(() => { if (period.mode !== 'month') setPeriod({ mode: 'month', year: period.year, idx: +periodRange(period).to.slice(5, 7) - 1 }) }, [period, setPeriod])
  const month = periodRange(period).to.slice(0, 7)
  const { data: d, error } = useLoad('dashboard', { month })
  const { data: plan } = useLoad('plan', { months: 3 })
  if (!d) return <Page title="Übersicht" actions={<PeriodPicker only={['month']} />}><Loading error={error} /></Page>
  const cash = d.banks.reduce((s: number, b: Json) => s + b.balance, 0)
  // Ohne Belege und Umsätze wären Diagramme und Listen nur leere Flächen
  const empty = !counts.setup.doc && !counts.setup.tx && !!guide?.next
  const t = d.tasks
  const maxCost = Math.max(1, ...d.top_costs.map((c: Json) => c.v))
  const label = MONTHS[+month.slice(5) - 1]
  return (
    <Page title="Übersicht" sub={company.name} actions={<PeriodPicker only={['month']} />}>
      {d.hinweise.map((h: string) => <p key={h} className="notice">{h}</p>)}
      {!empty && guide?.next && <Setup {...guide} />}
      {!empty && <div className="today">
        <button type="button" onClick={() => go('inbox')}><Inbox size={20} /><span><b>{t.documents ? plural(t.documents, 'Beleg prüfen', 'Belege prüfen') : 'Belegeingang leer'}</b><small>{t.safe ? `${t.safe} davon sicher erkannt` : t.documents ? 'Bitte einzeln ansehen' : 'Alles gebucht'}</small></span><ArrowRight size={16} /></button>
        <button type="button" onClick={() => go('tasks')}><ListChecks size={20} /><span><b>{t.transactions ? plural(t.transactions, 'Zahlung klären', 'Zahlungen klären') : 'Alle Zahlungen zugeordnet'}</b><small>{t.transactions ? 'Hier fehlt ein Beleg oder ein Konto' : 'Bank und Belege passen zusammen'}</small></span><ArrowRight size={16} /></button>
        <button type="button" onClick={() => go('closing')}><Lock size={20} /><span><b>{d.locked_until ? `Festgeschrieben bis ${date(d.locked_until)}` : 'Noch nichts festgeschrieben'}</b><small>{d.locked_until ? 'Änderungen dort nur noch per Storno' : 'Schütze fertige Monate vor Änderungen'}</small></span><ArrowRight size={16} /></button>
      </div>}
      <div className="home-grid">
        {empty ? <Setup {...guide!} /> : <section className="card span"><h2>Einnahmen und Ausgaben {month.slice(0, 4)}</h2><Chart months={d.months} current={month} onPick={(m) => setPeriod({ mode: 'month', year: +m.slice(0, 4), idx: +m.slice(5) - 1 })} /></section>}
        <section className="card figures">
          <button type="button" onClick={() => go('bank')}><small>Auf der Bank</small><b className="num">{eur(cash)}</b><span>{d.banks.length ? plural(d.banks.length, 'Konto', 'Konten') : 'noch kein Konto'}</span></button>
          <button type="button" onClick={() => go('reports', { id: land.ergebnisbericht, year: true })}><small>Gewinn {month.slice(0, 4)} bis Ende {label}</small><b className={`num ${d.cash_profit < 0 ? 'neg' : ''}`}>{eur(d.cash_profit)}</b><span>{land.texte.gewinn[company.kapital ? 1 : 0]}</span></button>
          {!d.vat.needed ? <button type="button" onClick={() => go('reports', { id: land.steuerbericht })}><small>{w.steuer}</small><b>keine</b><span>{land.texte.keine_steuer.find(([k]) => k === vatStatus(company))?.[1]}</span></button> : <button type="button" onClick={() => go('reports', { id: land.steuerbericht })}><small>{w.steuer}, {d.vat.due < 0 ? 'Erstattung' : 'Zahllast'}</small><b className="num">{eur(Math.abs(d.vat.due))}</b><span>fällig am {date(d.vat.deadline) || d.vat.deadline} <Tag>Vorschau</Tag></span></button>}
        </section>
        {!empty && <><section className="card"><h2>Offene Posten</h2>
          <OpenItems title="Kunden schulden dir" v={d.open.ausgang} onClick={() => go('reports', { id: 'op' })} />
          <OpenItems title="Du schuldest Lieferanten" v={d.open.eingang} onClick={() => go('reports', { id: 'op' })} />
        </section>
        <section className="card outlook"><h2>Die nächsten drei Monate</h2>{plan ? <button type="button" onClick={() => go('plan')}>
          <Forecast p={plan} small /><span><small>Frei verfügbar</small><b className={`num ${plan.free < 0 ? 'neg' : ''}`}>{eur(plan.free)}</b></span><span><small>Tiefster Stand am {date(plan.lowest.date)}</small><b className={`num ${plan.lowest.balance < 0 ? 'neg' : ''}`}>{eur(plan.lowest.balance)}</b></span></button> : <Loading />}</section>
        <section className="card"><h2>Größte Kosten {month.slice(0, 4)}</h2>
          {d.top_costs.length ? <ul className="costs">{d.top_costs.map((c: Json) => <li key={c.no}><button type="button" onClick={() => go('reports', { id: 'konto', account: c.no, year: true })}><span>{c.name}</span><b className="num">{eur(c.v)}</b><i style={{ width: `${(c.v / maxCost) * 100}%` }} /></button></li>)}</ul> : <p className="soft">Noch keine Ausgaben gebucht.</p>}
        </section>
        <section className="card recent"><h2>Zuletzt passiert</h2>
          {d.recent.length ? <ul className="recent">{d.recent.slice(0, 4).map((r: Json, i: number) => <li key={i}><span>{r.summary}</span><time>{dateTime(r.at)}</time></li>)}</ul> : <p className="soft"><Sparkles size={14} /> Hier erscheint, was du zuletzt gemacht hast.</p>}
        </section></>}
      </div>
    </Page>
  )
}
