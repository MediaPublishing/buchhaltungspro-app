import { CircleAlert, Pencil, Plus, Trash2 } from 'lucide-react'
import { useId, useState } from 'react'
import { useAction, useApp, useLoad } from '../app'
import { date, eur, eur0, today } from '../fmt'
import { call, type Json } from '../host'
import { Amount, Button, DateInput, Empty, Field, IconButton, Loading, Modal, MoneyInput, monthShort, Page, Segmented, Select, Tag, TextInput } from '../ui'
import { everyText } from './Recurring'

const days = (iso: string) => Date.parse(`${iso}T12:00Z`) / 864e5

/** Kontostand als Stufenlinie: Er ändert sich nur an Tagen, an denen etwas gebucht wird */
export function Forecast({ p, small }: { p: Json; small?: boolean }) {
  const [hover, setHover] = useState<number | null>(null)
  const clip = useId()
  const W = 760, H = small ? 120 : 230, L = small ? 0 : 74, R = small ? 4 : 14, T = 14, B = small ? 4 : 26
  const pts: Json[] = p.points, x0 = days(p.today), x1 = Math.max(x0 + 1, days(p.until))
  const vals = pts.map((q) => q.balance), hi = Math.max(0, ...vals), lo = Math.min(0, ...vals)
  const raw = Math.max(100, (hi - lo) / 4), pow = 10 ** Math.floor(Math.log10(raw)), step = [1, 2, 2.5, 5, 10].map((s) => s * pow).find((s) => s >= raw) ?? raw
  const top = Math.ceil(hi / step) * step, bottom = Math.floor(lo / step) * step
  const x = (d: string) => L + ((days(d) - x0) / (x1 - x0)) * (W - L - R), y = (v: number) => T + (H - T - B) * (1 - (v - bottom) / (top - bottom || 1))
  const line = pts.map((q, i) => (i ? `H${x(q.date).toFixed(1)}V${y(q.balance).toFixed(1)}` : `M${x(q.date)} ${y(q.balance)}`)).join('')
  const months: string[] = []
  for (let d = new Date(`${p.today.slice(0, 7)}-01T12:00Z`); ;) { d.setUTCMonth(d.getUTCMonth() + 1); const s = d.toISOString().slice(0, 10); if (s > p.until) break; months.push(s) }
  const at = hover === null ? null : (() => { const day = x0 + ((hover - L) / (W - L - R)) * (x1 - x0); return [...pts].reverse().find((q) => days(q.date) <= day + .5) ?? pts[0] })()
  const mark = at ?? p.lowest
  return (
    <figure className="chart forecast">
      {!small && <figcaption><span>{at ? date(at.date) : 'Tiefster Stand'}</span><span><b className={`num ${mark.balance < 0 ? 'neg' : ''}`}>{eur(mark.balance)}</b>{!at && ` am ${date(mark.date)}`}</span></figcaption>}
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`Voraussichtlicher Kontostand von ${eur(p.start)} heute auf ${eur(p.end)} am ${date(p.until)}, tiefster Stand ${eur(p.lowest.balance)} am ${date(p.lowest.date)}`}
        onMouseMove={small ? undefined : (e) => { const r = e.currentTarget.getBoundingClientRect(), v = ((e.clientX - r.left) / r.width) * W; setHover(v >= L && v <= W - R ? v : null) }} onMouseLeave={() => setHover(null)}>
        {!small && Array.from({ length: Math.round((top - bottom) / step) + 1 }, (_, i) => bottom + i * step).map((v) => <g key={v}><line x1={L} x2={W - R} y1={y(v)} y2={y(v)} className={v === 0 ? 'zero' : 'grid'} /><text x={L - 10} y={y(v) + 4} textAnchor="end">{eur0(v)}</text></g>)}
        {small && <line x1={L} x2={W - R} y1={y(0)} y2={y(0)} className="zero" />}
        {!small && months.map((m) => <text key={m} x={Math.min(x(m), W - 24)} y={H - 6}>{monthShort(m)}</text>)}
        <clipPath id={clip}><rect x={L} y={0} width={W - L} height={H} /></clipPath>
        <g clipPath={`url(#${clip})`}><path d={`${line}V${y(0)}H${x(pts[0].date)}Z`} className="wash" /><path d={line} className="line" /></g>
        {at && <line x1={hover!} x2={hover!} y1={T} y2={H - B} className="cross" />}
        <circle cx={at ? hover! : x(mark.date)} cy={y(mark.balance)} r={small ? 6 : 5} className={mark.balance < 0 ? 'dot low' : 'dot'} />
      </svg>
    </figure>
  )
}

const KIND: Record<string, string> = { kunde: 'Kunde', lieferant: 'Lieferant', abo: 'Wiederkehrend', plan: 'Geplant' }

function ItemDialog({ item, onClose }: { item: Json; onClose: () => void }) {
  const { bump } = useApp()
  const { run, busy } = useAction()
  const [f, setF] = useState<Json>({ ...item, out: item.amount <= 0, amount: Math.abs(item.amount) })
  const set = (x: Json) => setF((o: Json) => ({ ...o, ...x }))
  const save = async () => { if (await run(() => call('plan.save', { id: f.id, label: f.label, date: f.date, every: f.every, end_date: f.end_date, amount: f.out ? -f.amount : f.amount }))) { bump(); onClose() } }
  return (
    <Modal title={f.id ? 'Geplanter Posten' : 'Posten einplanen'} onClose={onClose} foot={<>{f.id && <><Button kind="ghost" icon={<Trash2 size={14} />} onClick={() => run(async () => { await call('plan.delete', { id: f.id }); bump(); onClose() })}>Löschen</Button><i className="grow" /></>}<Button onClick={onClose}>Abbrechen</Button><Button kind="primary" keys="⌘↩" busy={busy} onClick={save}>Speichern</Button></>}>
      <Segmented label="Richtung" value={f.out ? 'aus' : 'ein'} onChange={(v) => set({ out: v === 'aus' })} options={[['aus', 'Ausgabe'], ['ein', 'Einnahme']]} />
      <div className="grid2 gap"><Field wide label="Bezeichnung">{(id) => <TextInput id={id} live value={f.label} placeholder="Zum Beispiel Büromiete" onCommit={(v) => set({ label: v })} />}</Field>
        <Field label="Betrag">{(id) => <MoneyInput id={id} value={f.amount} onCommit={(v) => set({ amount: Math.abs(v) })} />}</Field><Field label="Fällig am">{(id) => <DateInput id={id} value={f.date} onCommit={(v) => set({ date: v })} />}</Field>
        <Field label="Wie oft">{(id) => <Select id={id} value={String(f.every)} onChange={(v) => set({ every: +v })} options={[['0', 'einmalig'], ...[1, 2, 3, 6, 12].map((n) => [String(n), everyText(n)] as [string, string])]} />}</Field>
        {f.every > 0 && <Field label="Endet am" hint="Leer heißt: läuft weiter.">{(id) => <DateInput id={id} value={f.end_date} onCommit={(v) => set({ end_date: v })} />}</Field>}</div>
      <p className="soft gap">Ein geplanter Posten verändert nur die Vorschau. Gebucht wird nichts.</p>
    </Modal>
  )
}

export function Plan() {
  const { go, bump, company, toast, land } = useApp()
  const { run } = useAction()
  const [months, setMonths] = useState('6')
  const { data: p, error } = useLoad('plan', { months: +months })
  const [edit, setEdit] = useState<Json | null>(null)
  const blank = { label: '', amount: 0, date: today(), every: 1, end_date: '' }
  const pct = (v: string) => { const n = +v.replace(/\D/g, ''); if (n > 60) return toast('Möglich sind 0 bis 60 Prozent.', { error: true }); run(async () => { await call('company.update', { tax_reserve: n }); bump() }) }
  return (
    <Page title="Planung" sub="Was dir gehört und was schon verplant ist" actions={<><Segmented label="Zeitraum" value={months} onChange={setMonths} options={[['3', '3 Monate'], ['6', '6 Monate'], ['12', '12 Monate']]} /><Button kind="primary" icon={<Plus size={15} />} onClick={() => setEdit(blank)}>Posten einplanen</Button></>}>
      {edit && <ItemDialog item={edit} onClose={() => setEdit(null)} />}
      {!p ? <Loading error={error} /> : <div className="plan-grid">
        <section className="card span"><h2>Voraussichtlicher Kontostand</h2>{p.lowest.balance < 0 && <p className="notice bad"><CircleAlert size={15} />Am {date(p.lowest.date)} fehlen dir voraussichtlich {eur(-p.lowest.balance)}.</p>}<Forecast p={p} /></section>
        <section className="card free"><h2>Davon ist frei</h2>
          <dl><dt>Bank und Kasse heute</dt><dd>{eur(p.start)}</dd><dt>{land.worte.steuer}</dt><dd>{eur(-p.vat)}</dd><dt>Offene Rechnungen, 30 Tage</dt><dd>{eur(-p.bills)}</dd>{p.reserve.previous.amount > 0 && <><dt>Rücklage Steuern {p.reserve.previous.year}</dt><dd>{eur(-p.reserve.previous.amount)}</dd></>}<dt>Rücklage Steuern {p.reserve.year}</dt><dd>{eur(-p.reserve.current)}</dd></dl>
          <p className="free-sum"><span>Frei verfügbar</span><b className={`num big ${p.free < 0 ? 'neg' : ''}`}>{eur(p.free)}</b></p>
          <Field label="Rücklage in Prozent vom Gewinn" hint={`Gewinn ${p.today.slice(0, 4)} bisher ${eur(p.reserve.profit)}, schon gezahlt ${eur(p.reserve.paid)}. ${land.texte.ruecklage[company.kapital ? 1 : 0]} Frag nach deinem Satz bei ${land.worte.mit_berater}.`}>{(id) => <TextInput id={id} inputMode="numeric" value={String(p.reserve.percent)} onCommit={pct} />}</Field>
          {p.reserve.previous.needed && <p className="soft note">{p.reserve.previous.done ? `Die Steuer für ${p.reserve.previous.year} gilt als bezahlt.` : `Für ${p.reserve.previous.year} rechne ich mit ${eur(p.reserve.previous.profit)} Gewinn, bis die Steuer bezahlt ist.`} <button type="button" className="link" onClick={() => run(async () => { await call('setting.set', { key: `steuer:fertig:${company.id}:${p.reserve.previous.year}`, value: p.reserve.previous.done ? '' : '1' }); bump() })}>{p.reserve.previous.done ? 'Doch noch offen' : 'Schon bezahlt'}</button></p>}</section>
        <section className="card span"><h2>Was kommt und was geht</h2>
          {p.events.length ? <table className="list compact"><thead><tr><th>Datum</th><th>Was</th><th>Art</th><th className="r">Betrag</th><th className="r">Stand danach</th></tr></thead><tbody>{p.events.map((e: Json, i: number) => <tr key={i} className="static"><td className="num">{date(e.date)}</td><td>{e.document ? <button type="button" className="link plain" onClick={() => go('doc', { id: e.document })}>{e.label}</button> : e.label}{e.late && <Tag tone="red">überfällig</Tag>}</td><td className="soft">{KIND[e.kind] ?? land.worte.amt}</td><td className="r"><Amount c={e.amount} signed /></td><td className={`r num ${e.balance < 0 ? 'neg' : ''}`}>{eur(e.balance)}</td></tr>)}</tbody></table> : <Empty title="Noch nichts absehbar">Plane Miete, Versicherungen oder andere feste Kosten ein.</Empty>}
          {p.notes.map((n: string) => <p key={n} className="soft note">{n}</p>)}</section>
        <section className="card"><h2>Eingeplant</h2>{p.plan.length ? <ul className="plan-items">{p.plan.map((i: Json) => <li key={i.id}><div><b>{i.label}</b><small>{i.every ? `${everyText(i.every)} ab ${date(i.date)}` : date(i.date)}</small></div><Amount c={i.amount} signed /><IconButton label={`${i.label} bearbeiten`} onClick={() => setEdit(i)}><Pencil size={14} /></IconButton></li>)}</ul> : <p className="soft">Feste Kosten wie Miete oder Gehälter trägst du hier einmal ein, dann rechnet die Vorschau mit ihnen.</p>}</section>
      </div>}
    </Page>
  )
}
