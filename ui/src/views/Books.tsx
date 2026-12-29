import { FileText, Lock, NotebookPen, Pencil, TrendingDown, Undo2 } from 'lucide-react'
import { useEffect, useState } from 'react'
import { istBank, useAction, useApp, useLoad, type Account, type Land } from '../app'
import { addDays, date, dateTime, eur, money, periodLabel, periodRange, plural, spalte, today } from '../fmt'
import { call, type Json } from '../host'
import { AccountPicker, Amount, Button, DateInput, Empty, Field, IconButton, Loading, Modal, MoneyInput, Page, PeriodPicker, rowProps, SearchInput, Segmented, Tag, TaxSelect, TextInput } from '../ui'

const KIND: Record<string, string> = { beleg: 'Beleg', rechnung: 'Rechnung', zahlung: 'Zahlung', bank: 'Bank', manuell: 'Manuell', afa: 'Abschreibung', storno: 'Storno', eroeffnung: 'Eröffnung' }

function ManualDialog({ onClose }: { onClose: () => void }) {
  const { bump, toast, company, accounts } = useApp()
  const { run, busy } = useAction()
  const [f, setF] = useState<Json>({ date: today() > company.locked_until ? today() : addDays(company.locked_until, 1), soll: '', haben: '', amount: 0, tax: 'OHNE', text: '', reference: '' })
  const set = (x: Json) => setF((o: Json) => ({ ...o, ...x }))
  const acc = accounts.find((a) => a.no === f.haben)?.kind === 'ertrag' ? f.haben : f.soll
  const save = async () => { if (await run(() => call('entry.manual', f))) { bump(); toast('Buchung erfasst.'); onClose() } }
  const noBank = (a: Account) => !istBank(a)
  return (
    <Modal title="Buchung von Hand" onClose={onClose} foot={<><Button onClick={onClose}>Abbrechen</Button><Button kind="primary" keys="⌘↩" busy={busy} onClick={save}>Buchen</Button></>}>
      <p className="soft">Für Privatentnahmen, Umbuchungen oder Korrekturen. Belege und Zahlungen buchst du besser über Eingang und Aufgaben.</p>
      <div className="grid2">
        <Field label="Datum">{(id) => <DateInput id={id} value={f.date} onCommit={(v) => set({ date: v })} />}</Field>
        <Field label="Betrag brutto">{(id) => <MoneyInput id={id} value={f.amount} onCommit={(v) => set({ amount: v })} />}</Field>
        <Field wide label="Soll" hint="Wohin fließt der Wert?">{(id) => <AccountPicker id={id} filter={noBank} value={f.soll} onChange={(a) => set({ soll: a.no, tax: a.auto || 'OHNE' })} />}</Field>
        <Field wide label="Haben" hint="Woher kommt der Wert?">{(id) => <AccountPicker id={id} filter={noBank} value={f.haben} onChange={(a) => set({ haben: a.no, ...(a.auto ? { tax: a.auto } : {}) })} />}</Field>
        <Field wide label="Steuer">{(id) => <TaxSelect id={id} account={acc} value={f.tax} onChange={(v) => set({ tax: v })} />}</Field>
        <Field label="Buchungstext">{(id) => <TextInput id={id} live value={f.text} onCommit={(v) => set({ text: v })} />}</Field>
        <Field label="Belegnummer">{(id) => <TextInput id={id} live value={f.reference} onCommit={(v) => set({ reference: v })} />}</Field>
      </div>
    </Modal>
  )
}

function LockDialog({ onClose }: { onClose: () => void }) {
  const { bump, toast, go, period } = useApp()
  const { run, busy } = useAction()
  const [until, setUntil] = useState(periodRange(period).to)
  const { data: d, error } = useLoad('lock.preview', { until })
  const save = async () => { const r = await run(() => call('lock', { until })); if (r) { bump(); toast(`${plural(r.count, 'Buchung', 'Buchungen')} bis ${date(until)} festgeschrieben.`); onClose() } }
  return (
    <Modal title="Zeitraum festschreiben" onClose={onClose} foot={<><Button onClick={onClose}>Abbrechen</Button><Button kind="primary" icon={<Lock size={15} />} busy={busy} disabled={!d} onClick={save}>Festschreiben</Button></>}>
      <p>Festgeschriebene Buchungen bekommen eine fortlaufende Nummer und lassen sich nur noch per Storno ändern. Das ist nicht umkehrbar.</p>
      <Field label="Bis einschließlich">{(id) => <DateInput id={id} value={until} onCommit={setUntil} />}</Field>
      {error && <p className="notice bad">{error}</p>}
      {d && <ul className="checks">
        <li><b>{plural(d.entries, 'Buchung wird', 'Buchungen werden')}</b> festgeschrieben{d.locked_until && `, bisher bis ${date(d.locked_until)}`}.</li>
        {d.documents > 0 && <li className="warn">{plural(d.documents, 'Beleg ist', 'Belege sind')} noch nicht geprüft. <button type="button" className="link" onClick={() => { onClose(); go('inbox') }}>Zum Eingang</button></li>}
        {d.transactions > 0 && <li className="warn">{plural(d.transactions, 'Zahlung ist', 'Zahlungen sind')} noch offen. <button type="button" className="link" onClick={() => { onClose(); go('tasks') }}>Zu den Aufgaben</button></li>}
        {!d.documents && !d.transactions && <li>In diesem Zeitraum ist nichts mehr offen.</li>}
      </ul>}
    </Modal>
  )
}

function EntryRow({ id, onStorno }: { id: number; onStorno: (e: Json) => void }) {
  const { go, taxes } = useApp()
  const { data: e, error } = useLoad('entry.get', { id })
  if (!e) return <Loading error={error} />
  return (
    <div className="entry">
      <table className="booking"><thead><tr><th>Konto</th><th>Steuer</th><th className="r">{spalte('Soll')}</th><th className="r">{spalte('Haben')}</th></tr></thead>
        <tbody>{e.lines.map((l: Json, i: number) => <tr key={i}><td><b>{l.account}</b> {l.name}</td><td className="soft">{l.role === 'base' && l.tax !== 'OHNE' ? taxes.find((t) => t.code === l.tax)?.short : ''}</td><td className="r num">{l.debit ? money(l.debit) : ''}</td><td className="r num">{l.credit ? money(l.credit) : ''}</td></tr>)}</tbody></table>
      <div className="row">
        {e.document_id && <Button icon={<FileText size={14} />} onClick={() => go('doc', { id: e.document_id })}>Beleg öffnen</Button>}
        {!e.storno_of && !e.reversed_by && !['rechnung', 'eroeffnung'].includes(e.kind) && <Button kind="ghost" icon={<Undo2 size={14} />} onClick={() => onStorno(e)}>{e.locked ? 'Stornieren' : 'Zurücknehmen'}</Button>}
        {e.kind === 'rechnung' && !e.reversed_by && <span className="soft">Storno über die Rechnung selbst</span>}
        {e.locked === 1 && <span className="soft"><Lock size={12} /> festgeschrieben am {dateTime(e.locked_at)}</span>}
      </div>
    </div>
  )
}

export function Journal() {
  const { period, bump, toast, ask, params, company } = useApp()
  const { run } = useAction()
  const [q, setQ] = useState('')
  const [kind, setKind] = useState('')
  const [open, setOpen] = useState<number | null>(params?.id ?? null)
  const [dialog, setDialog] = useState<'manual' | 'lock' | ''>(params?.lock ? 'lock' : params?.manual ? 'manual' : '')
  const { data, error } = useLoad<Json[]>('journal', { ...periodRange(period), q, kind })
  const storno = async (e: Json) => {
    const min = [today(), company.locked_until ? addDays(company.locked_until, 1) : '', e.date].sort().pop()!
    const d = await ask(e.locked ? { title: 'Buchung stornieren?', text: 'Eine Gegenbuchung hebt sie auf. Das Original bleibt sichtbar.', ok: 'Stornieren', danger: true, date: min } : { title: 'Buchung zurücknehmen?', text: 'Sie ist noch nicht festgeschrieben und wird entfernt. Das Änderungsprotokoll hält den Vorgang fest.', ok: 'Zurücknehmen', danger: true })
    if (d && await run(() => call('entry.storno', { id: e.id, date: e.locked ? d : today() }).then(() => true))) { setOpen(null); bump(); toast(e.locked ? 'Storniert.' : 'Zurückgenommen.') }
  }
  return (
    <Page title="Buchungen" sub={company.locked_until ? `Festgeschrieben bis ${date(company.locked_until)}` : 'Noch nichts festgeschrieben'} actions={<><PeriodPicker /><Button icon={<Lock size={15} />} onClick={() => setDialog('lock')}>Festschreiben</Button><Button kind="primary" icon={<NotebookPen size={15} />} onClick={() => setDialog('manual')}>Buchen</Button></>}>
      {dialog === 'manual' && <ManualDialog onClose={() => setDialog('')} />}
      {dialog === 'lock' && <LockDialog onClose={() => setDialog('')} />}
      <div className="filters"><SearchInput value={q} onChange={setQ} placeholder="Text, Belegnummer oder Konto" />
        <Segmented label="Art" value={kind} onChange={setKind} options={[['', 'Alle'], ['beleg', 'Belege'], ['rechnung', 'Rechnungen'], ['zahlung', 'Zahlungen'], ['bank', 'Bank'], ['manuell', 'Manuell'], ['storno', 'Stornos']]} /></div>
      {!data ? <Loading error={error} /> : !data.length ? <Empty title="Keine Buchungen">Im gewählten Zeitraum ({periodLabel(period)}) gibt es keine passenden Buchungen.</Empty> : (
        <table className="list"><thead><tr><th>Nr.</th><th>Datum</th><th>Text</th><th>Belegnummer</th><th>Art</th><th>Konten</th><th className="r">Betrag</th></tr></thead>
          <tbody>{data.map((e) => [
            <tr key={e.id} className={open === e.id ? 'on' : ''} {...rowProps(() => setOpen(open === e.id ? null : e.id))}>
              <td className="num soft">{e.no ?? '–'}</td><td className="num">{date(e.date)}</td><td><b>{e.text}</b></td><td className="nr">{e.reference}</td>
              <td><Tag tone={e.kind === 'storno' ? 'red' : 'grey'}>{KIND[e.kind] ?? e.kind}</Tag>{e.reversed_by && <Tag tone="red">storniert</Tag>}</td><td className="num soft">{e.counter_debit ? e.counter : e.bases} an {e.counter_debit ? e.bases : e.counter}</td><td className="r"><Amount c={e.amount} /></td>
            </tr>,
            open === e.id && <tr key={`${e.id}x`} className="expand"><td colSpan={7}><EntryRow id={e.id} onStorno={storno} /></td></tr>,
          ])}</tbody></table>
      )}
    </Page>
  )
}

export function Assets() {
  const { period, bump, toast, go, land } = useApp()
  const { run, busy } = useAction()
  const [year, setYear] = useState(period.year)
  const { data, error } = useLoad<Json[]>('assets', { year })
  const [edit, setEdit] = useState<Json | null>(null)
  const [plan, setPlan] = useState<number | null>(null)
  const sum = (data ?? []).reduce((s, a) => s + a.year_amount, 0)
  const open = (data ?? []).filter((a) => a.year_amount && !a.booked).length
  const book = async () => { const r = await run(() => call('asset.depreciate', { year })); if (r) { bump(); toast(`Abschreibung ${year} für ${plural(r.count, 'Anlage', 'Anlagen')} zum 31.12. gebucht.`) } }
  const save = async () => { if (await run(() => call('asset.save', edit!).then(() => true))) { bump(); setEdit(null); toast('Anlage gespeichert.') } }
  return (
    <Page title="Anlagen" sub={`Abschreibung ${year}: ${eur(sum)}`} actions={<><Segmented label="Jahr" value={String(year)} onChange={(v) => setYear(+v)} options={[-1, 0, 1].map((d) => [String(period.year + d), String(period.year + d)])} /><Button kind="primary" icon={<TrendingDown size={15} />} busy={busy} disabled={!open} onClick={book}>Abschreibung {year} buchen</Button></>}>
      {edit && <Modal title="Anlage bearbeiten" onClose={() => setEdit(null)} foot={<><Button onClick={() => setEdit(null)}>Abbrechen</Button><Button kind="primary" busy={busy} onClick={save}>Speichern</Button></>}>
        <div className="grid2"><Field wide label="Bezeichnung">{(id) => <TextInput id={id} live value={edit.name} onCommit={(v) => setEdit({ ...edit, name: v })} />}</Field>
          <Field label="Nutzungsdauer in Monaten" hint={land.texte.nutzungsdauer}>{(id) => <TextInput id={id} live inputMode="numeric" value={String(edit.months)} onCommit={(v) => setEdit({ ...edit, months: parseInt(v, 10) || 0 })} />}</Field></div></Modal>}
      {!data ? <Loading error={error} /> : !data.length ? <Empty icon={<TrendingDown size={30} />} title="Noch keine Anlagen">Buche einen Beleg auf ein Anlagekonto, zum Beispiel Büroeinrichtung oder Computer. Die Anlage erscheint dann hier mit ihrem Abschreibungsplan.</Empty> : (
        <table className="list"><thead><tr><th>Anlage</th><th>Konto</th><th>Gekauft</th><th>Dauer</th><th className="r">Anschaffung</th><th className="r">Abschreibung {year}</th><th className="r">Restwert</th><th /></tr></thead>
          <tbody>{data.map((a) => [
            <tr key={a.id} className={plan === a.id ? 'on' : ''} {...rowProps(() => setPlan(plan === a.id ? null : a.id))}><td><b>{a.name}</b></td><td className="soft">{a.account} {a.account_name}</td><td className="num">{date(a.date)}</td><td className="num">{a.months === 1 ? 'sofort' : `${a.months} Monate`}</td><td className="r"><Amount c={a.cost} /></td><td className="r"><Amount c={a.year_amount} /> {a.year_amount > 0 && (a.booked ? <Tag tone="green">gebucht</Tag> : <Tag tone="amber">offen</Tag>)}</td><td className="r"><Amount c={a.rest} /></td><td><IconButton label="Anlage bearbeiten" onClick={(e) => { e.stopPropagation(); setEdit(a) }}><Pencil size={14} /></IconButton></td></tr>,
            plan === a.id && <tr key={`${a.id}x`} className="expand"><td colSpan={8}><div className="plan">{a.plan.map((p: Json) => <div key={p.year}><small>{p.year}</small><b className="num">{eur(p.amount)}</b></div>)}</div>{a.document_id && <Button icon={<FileText size={14} />} onClick={() => go('doc', { id: a.document_id })}>Beleg öffnen</Button>}</td></tr>,
          ])}</tbody></table>
      )}
      <p className="soft note">{land.texte.anlagen_fuss}</p>
    </Page>
  )
}

const FIELD: Record<string, string> = {
  partner: 'Kontakt', number: 'Rechnungsnummer', doc_date: 'Rechnungsdatum', service_date: 'Leistungsdatum', due_date: 'Fällig am', gross: 'Betrag', tax_amount: 'Steuer', tax_rate: 'Steuersatz', direction: 'Belegart', paid_by: 'Bezahlt', note: 'Notiz', positions: 'Kontierung',
  name: 'Name', legal_form: 'Rechtsform', owner: 'Inhaber', street: 'Straße', zip: 'PLZ', city: 'Ort', tax_no: 'Steuernummer', vat_method: 'Versteuerung', vat_mode: 'Steuerstatus', small_business: 'Kleinunternehmer', gwg_limit: 'Grenze für Kleingeräte', saldo: 'Saldosteuersätze', land: 'Land', chart: 'Kontenrahmen', waehrung: 'Währung', payment_days: 'Zahlungsziel in Tagen', invoice_next: 'Nächste Rechnungsnummer', invoice_prefix: 'Kürzel der Rechnungsnummer', email: 'E-Mail', phone: 'Telefon', bank_name: 'Bank', iban: 'IBAN', bic: 'BIC', datev_berater: 'DATEV-Beraternummer', datev_mandant: 'DATEV-Mandantennummer',
}

/** Feldnamen, die je Land anders heißen */
const feld = (k: string, l: Land) => ({ vat_id: l.worte.uid, vat_period: l.worte.meldung_kurz, vat_exempt: l.worte.befreiung } as Record<string, string>)[k] ?? FIELD[k] ?? k

const show = (v: Json): string => {
  if (v === null || v === undefined || v === '') return 'leer'
  if (typeof v === 'number') return Math.abs(v) >= 100 ? eur(v) : String(v)
  if (Array.isArray(v)) return v.map((p) => `${p.account ?? ''} ${p.tax ?? ''} ${p.gross !== undefined ? eur(p.gross) : ''}`.trim()).join(', ') || 'leer'
  return /^\d{4}-\d{2}-\d{2}$/.test(v) ? date(v) : String(v)
}

export function Audit() {
  const [q, setQ] = useState('')
  const [object, setObject] = useState('')
  const [more, setMore] = useState<Json[]>([])
  const [end, setEnd] = useState(false)
  const { tick, land } = useApp()
  const { run, busy } = useAction()
  const { data, error } = useLoad<Json[]>('audit', { q, object })
  useEffect(() => { setMore([]); setEnd(false) }, [q, object, tick])
  const all = [...(data ?? []), ...more]
  const older = async () => { const r = await run(() => call<Json[]>('audit', { q, object, before: all[all.length - 1].id })); if (r) { setMore((m) => [...m, ...r]); setEnd(r.length < 100) } }
  return (
    <Page title="Änderungsprotokoll" sub="Jede Änderung mit Zeitpunkt. Einträge lassen sich in der App nicht bearbeiten oder löschen.">
      <div className="filters"><SearchInput value={q} onChange={setQ} placeholder="Im Protokoll suchen" />
        <Segmented label="Bereich" value={object} onChange={setObject} options={[['', 'Alles'], ['beleg', 'Belege'], ['zahlung', 'Zahlungen'], ['buchung', 'Buchungen'], ['rechnung', 'Rechnungen'], ['kontakt', 'Kontakte'], ['firma', 'Firma']]} /></div>
      {!data ? <Loading error={error} /> : !all.length ? <Empty title="Keine Einträge">Für diese Auswahl gibt es nichts.</Empty> : <>
        <table className="list audit"><thead><tr><th>Zeitpunkt</th><th>Vorgang</th><th>Was ist passiert</th></tr></thead>
          <tbody>{all.map((a) => <tr key={a.id}><td className="num soft">{dateTime(a.at)}</td><td><Tag tone={['storniert', 'gelöscht', 'entfernt', 'verworfen'].includes(a.action) ? 'red' : ['gebucht', 'gestellt', 'bezahlt', 'festgeschrieben'].includes(a.action) ? 'green' : 'grey'}>{a.action}</Tag></td>
            <td>{a.summary}{Array.isArray(a.detail) && a.detail[0]?.field && <small>{a.detail.map((c: Json) => `${feld(c.field, land)}: ${show(c.from)} → ${show(c.to)}`).join(' · ')}</small>}</td></tr>)}</tbody></table>
        {!end && all.length >= 100 && <Button busy={busy} onClick={older}>Ältere anzeigen</Button>}
      </>}
    </Page>
  )
}
