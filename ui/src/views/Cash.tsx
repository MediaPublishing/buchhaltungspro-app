import { Calculator, CircleAlert, Coins, Download, Plus } from 'lucide-react'
import { useState } from 'react'
import { istBank, useAction, useApp, useLoad } from '../app'
import { date, eur, money, periodRange, rund, today } from '../fmt'
import { call, type Json } from '../host'
import { AccountPicker, Amount, Button, DateInput, Empty, Field, Loading, Modal, MoneyInput, Page, PeriodPicker, rowProps, Segmented, Tag, TaxSelect, TextInput } from '../ui'
import { useExport } from './Reports'

const KINDS: [string, string][] = [['einnahme', 'Einnahme'], ['ausgabe', 'Ausgabe'], ['von_bank', 'Von der Bank geholt'], ['zur_bank', 'Zur Bank gebracht'], ['einlage', 'Privat eingelegt'], ['entnahme', 'Privat entnommen']]
const TEXT: Record<string, string> = { einnahme: 'Bareinnahme', ausgabe: 'Barausgabe', von_bank: 'Abhebung für die Kasse', zur_bank: 'Einzahlung auf die Bank', einlage: 'Privateinlage', entnahme: 'Privatentnahme' }

function BookDialog({ onClose }: { onClose: () => void }) {
  const { bump, toast, accounts } = useApp()
  const { run, busy } = useAction()
  const income = accounts.filter((a) => a.kind === 'ertrag').sort((a, b) => b.used - a.used)[0]
  const [f, setF] = useState<Json>({ kind: 'einnahme', date: today(), amount: 0, account: income?.no ?? '', tax: income?.start || 'OHNE', text: '', reference: '' })
  const set = (x: Json) => setF((o: Json) => ({ ...o, ...x }))
  const own = f.kind === 'einnahme' || f.kind === 'ausgabe'
  const kind = (k: string) => set({ kind: k, account: k === 'einnahme' ? income?.no ?? '' : '', tax: k === 'einnahme' ? income?.start || 'OHNE' : 'OHNE' })
  const save = async () => { if (document.querySelector('.modal [aria-invalid=true]')) return toast('Bitte prüfe das rot markierte Feld.', { error: true }); if (await run(() => call('cash.book', { ...f, tax: own ? f.tax : 'OHNE', text: f.text.trim() || TEXT[f.kind] }))) { bump(); toast('In der Kasse gebucht.'); onClose() } }
  return (
    <Modal title="Barbewegung" onClose={onClose} foot={<><Button onClick={onClose}>Abbrechen</Button><Button kind="primary" keys="⌘↩" busy={busy} onClick={save}>Buchen</Button></>}>
      <div className="chips small" role="group" aria-label="Was ist passiert?">{KINDS.map(([k, l]) => <button key={k} type="button" aria-pressed={f.kind === k} className={f.kind === k ? 'on' : ''} onClick={() => kind(k)}>{l}</button>)}</div>
      <div className="grid2">
        <Field label="Datum">{(id) => <DateInput id={id} value={f.date} onCommit={(v) => set({ date: v })} />}</Field>
        <Field label="Betrag brutto">{(id) => <MoneyInput id={id} value={f.amount} onCommit={(v) => set({ amount: v })} />}</Field>
        {own && <><Field label="Konto">{(id) => <AccountPicker id={id} value={f.account} filter={(a) => (f.kind === 'einnahme' ? a.kind === 'ertrag' : ['aufwand', 'aktiv'].includes(a.kind) && !istBank(a) && a.key !== 'kasse')} onChange={(a) => set({ account: a.no, tax: a.start || 'OHNE' })} />}</Field>
          <Field label="Steuer">{(id) => <TaxSelect id={id} account={f.account} side={f.kind === 'einnahme' ? 'out' : 'in'} value={f.tax} onChange={(v) => set({ tax: v })} />}</Field></>}
        <Field label="Text">{(id) => <TextInput id={id} live value={f.text} placeholder={TEXT[f.kind]} onCommit={(v) => set({ text: v })} />}</Field>
        <Field label="Belegnummer">{(id) => <TextInput id={id} live value={f.reference} onCommit={(v) => set({ reference: v })} />}</Field>
      </div>
      {f.kind === 'ausgabe' && <p className="soft gap">Hast du einen Beleg? Dann lade ihn hoch und wähle als Zahlungsweg „bar aus der Kasse bezahlt“. Er erscheint hier von selbst.</p>}
    </Modal>
  )
}

function CountDialog({ onClose }: { onClose: () => void }) {
  const { bump, toast, land } = useApp()
  const { run, busy } = useAction()
  const [day, setDay] = useState(today())
  const [n, setN] = useState<Record<string, number>>({})
  const { data } = useLoad('cash.list', { from: day, to: day })
  const sum = Object.entries(n).reduce((s, [k, v]) => s + +k * v, 0), diff = data ? sum - data.closing : 0
  const save = async () => { const r = await run(() => call('cash.count', { date: day, detail: n })); if (r) { bump(); toast(r.difference ? `Zählung gespeichert. Differenz ${eur(r.difference)}.` : 'Zählung gespeichert. Der Bestand stimmt.'); onClose() } }
  const line = (c: number) => <label key={c}><span>{c >= 100 ? rund(c) : `${c} ${land.kleingeld}`}</span><input inputMode="numeric" value={n[c] || ''} placeholder="0" onChange={(e) => { const v = e.target.value.replace(/\D/g, '').slice(0, 5); setN((o) => ({ ...o, [c]: +v })) }} /><i className="num">{n[c] ? money(c * n[c]) : ''}</i></label>
  return (
    <Modal size="big" title="Kasse zählen" onClose={onClose} foot={<><Button onClick={onClose}>Abbrechen</Button><Button kind="primary" busy={busy} disabled={!data} onClick={save}>Zählung festhalten</Button></>}>
      <Field label="Stand am Ende des Tages">{(id) => <DateInput id={id} value={day} onCommit={(v) => setDay(v || today())} />}</Field>
      <div className="count"><section><h3>Scheine</h3>{land.geldstuecke.filter((c) => c >= land.schein_ab).map(line)}</section><section><h3>Münzen</h3>{land.geldstuecke.filter((c) => c < land.schein_ab).map(line)}</section></div>
      {data && <dl className="count-sum"><dt>Gezählt</dt><dd className="num">{eur(sum)}</dd><dt>Laut {land.worte.kassenbuch}</dt><dd className="num">{eur(data.closing)}</dd><dt><b>Differenz</b></dt><dd className={`num ${diff ? 'neg' : 'pos'}`}><b>{eur(diff)}</b></dd></dl>}
      {diff !== 0 && sum > 0 && <p className="soft">Suche zuerst nach einer vergessenen Buchung. Eine echte Differenz buchst du danach von Hand, die Zählung hält sie nur fest.</p>}
    </Modal>
  )
}

export function Cash() {
  const { period, go, params, land } = useApp()
  const buch = land.worte.kassenbuch
  const range = periodRange(period)
  const { data: d, error } = useLoad('cash.list', range)
  const { save, busy } = useExport()
  const [dialog, setDialog] = useState<'buchen' | 'zählen' | ''>(params?.count ? 'zählen' : '')
  const [tab, setTab] = useState('buch')
  return (
    <Page title={land.worte.kasse} sub={d ? `${eur(d.today)} sollten heute in der Kasse liegen` : undefined} actions={<><PeriodPicker /><Button icon={<Calculator size={15} />} onClick={() => setDialog('zählen')}>Zählen</Button><Button kind="primary" icon={<Plus size={15} />} onClick={() => setDialog('buchen')}>Barbewegung</Button></>}>
      {dialog === 'buchen' && <BookDialog onClose={() => setDialog('')} />}{dialog === 'zählen' && <CountDialog onClose={() => setDialog('')} />}
      {/* Steht immer da, auch bei leerem Buch. Lässt sich nicht wegklicken. */}
      {land.kasse.length > 0 && <div className="notice kasse-hinweis" role="note"><CircleAlert size={15} /><div>{land.kasse.map((x) => <p key={x}>{x}</p>)}</div></div>}
      {!d ? <Loading error={error} /> : !d.used ? <Empty icon={<Coins size={30} />} title="Noch keine Barbewegung" action={<Button kind="primary" onClick={() => setDialog('buchen')}>Erste Bewegung buchen</Button>}>Bar bezahlte Belege erscheinen hier von selbst. Beginne mit dem Geld, das du in die Kasse gelegt hast. {land.texte.kasse_leer}</Empty> : <>
        {d.negative && <p className="notice bad"><CircleAlert size={15} />Am {date(d.negative)} liegt laut {buch} weniger als nichts in der Kasse. Das kann nicht sein, es fehlt eine Einlage oder Einnahme.</p>}
        <div className="filters"><Segmented label="Ansicht" value={tab} onChange={setTab} options={[['buch', buch], ['zählung', 'Zählungen']]} /><i className="grow" /><Button icon={<Download size={15} />} busy={busy} onClick={() => save(() => call('report.pdf', { id: 'kasse', ...range }), 'PDF', buch)}>Als PDF sichern</Button></div>
        {tab === 'buch' ? <table className="list"><thead><tr><th>Datum</th><th>Text</th><th>Gegenkonto</th><th className="r">Einnahme</th><th className="r">Ausgabe</th><th className="r">Bestand</th></tr></thead><tbody>
          <tr className="static sum"><td /><td>Anfangsbestand</td><td /><td /><td /><td className="r num">{eur(d.opening)}</td></tr>
          {d.rows.map((r: Json) => <tr key={r.id} {...rowProps(() => (r.document_id ? go('doc', { id: r.document_id }) : go('journal', { id: r.id })))}><td className="num">{date(r.date)}</td><td><b>{r.text}</b>{r.reference && <small> {r.reference}</small>}{r.storno_of && <Tag>Storno</Tag>}</td><td className="soft">{r.other} {r.other_name}</td><td className="r num">{r.amount > 0 ? eur(r.amount) : ''}</td><td className="r num">{r.amount < 0 ? eur(-r.amount) : ''}</td><td className={`r num ${r.balance < 0 ? 'neg' : ''}`}>{eur(r.balance)}</td></tr>)}
          <tr className="static sum"><td /><td>Endbestand</td><td /><td className="r num">{eur(d.in)}</td><td className="r num">{eur(0 - d.out)}</td><td className="r num">{eur(d.closing)}</td></tr></tbody></table>
          : d.counts.length ? <table className="list"><thead><tr><th>Stichtag</th><th className="r">Gezählt</th><th className="r">Laut {buch}</th><th className="r">Differenz</th></tr></thead><tbody>{d.counts.map((c: Json) => <tr key={c.id} className="static"><td className="num">{date(c.date)}</td><td className="r"><Amount c={c.counted} /></td><td className="r"><Amount c={c.book} /></td><td className={`r num ${c.counted === c.book ? 'pos' : 'neg'}`}>{eur(c.counted - c.book)}</td></tr>)}</tbody></table> : <Empty title="Noch nie gezählt">Zähle am besten jeden Tag, an dem Bargeld geflossen ist.</Empty>}
        {land.texte.kasse_fuss && <p className="soft gap">{land.texte.kasse_fuss}</p>}
      </>}
    </Page>
  )
}
