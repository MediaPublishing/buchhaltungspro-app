import { BellRing, CalendarClock, Copy, Download, FileCheck2, FilePlus2, FileText, Plus, ReceiptText, Send, Trash2, Undo2, UserPlus, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { errText, kannLand, saetzeAm, useAction, useApp, useKeys, useLoad, vatStatus, type Land } from '../app'
import { addDays, date, dateTime, eur, plural, satz, today } from '../fmt'
import { call, mod, type Json } from '../host'
import { Amount, Button, DateInput, Empty, Field, IconButton, Loading, Modal, MoneyInput, Page, rowProps, SearchInput, Segmented, Select, Tag, Unchecked } from '../ui'
import { ContactDialog } from './Contacts'
import { useExport } from './Reports'

const TONE: Record<string, 'grey' | 'green' | 'amber' | 'red' | 'blue'> = { entwurf: 'grey', angebot: 'blue', bezahlt: 'green', offen: 'amber', teilbezahlt: 'amber', überfällig: 'red', storniert: 'grey', stornorechnung: 'grey' }
const LEVELS = ['Zahlungserinnerung', '1. Mahnung', '2. Mahnung']

export function Invoices() {
  const { go, params } = useApp()
  const { data, error } = useLoad<Json[]>('invoice.list')
  const [f, setF] = useState(params?.state ?? '')
  const [q, setQ] = useState('')
  const list = (data ?? []).filter((i) => (!f || (f === 'offen' ? ['offen', 'teilbezahlt', 'überfällig'].includes(i.state) : i.state === f)) && `${i.number} ${i.customer ?? ''}`.toLowerCase().includes(q.toLowerCase()))
  const open = (data ?? []).filter((i) => ['offen', 'teilbezahlt', 'überfällig'].includes(i.state)).reduce((s, i) => s + i.open, 0)
  const late = (data ?? []).filter((i) => i.state === 'überfällig').length
  return (
    <Page title="Rechnungen" sub={data ? `${eur(open)} offen${late ? `, ${late} überfällig` : ''}` : undefined} actions={<><Button icon={<CalendarClock size={15} />} onClick={() => go('recurring')}>Wiederkehrend</Button><Button icon={<FilePlus2 size={15} />} onClick={() => go('invoice', { kind: 'angebot' })}>Neues Angebot</Button><Button kind="primary" icon={<Plus size={15} />} keys="⌘N" onClick={() => go('invoice', { kind: 'rechnung' })}>Neue Rechnung</Button></>}>
      <div className="filters"><SearchInput value={q} onChange={setQ} placeholder="Nummer oder Kunde" /><Segmented label="Status" value={f} onChange={setF} options={[['', 'Alle'], ['entwurf', 'Entwürfe'], ['offen', 'Offen'], ['überfällig', 'Überfällig'], ['bezahlt', 'Bezahlt'], ['angebot', 'Angebote']]} /></div>
      {!data ? <Loading error={error} /> : !list.length ? <Empty icon={<ReceiptText size={30} />} title="Nichts gefunden">{data.length ? 'Ändere den Filter.' : 'Schreibe deine erste Rechnung. Beim Stellen bekommt sie eine Nummer, ein PDF und wird automatisch gebucht.'}</Empty> : (
        <table className="list"><thead><tr><th>Nummer</th><th>Kunde</th><th>Datum</th><th>Fällig</th><th>Status</th><th className="r">Betrag</th><th className="r">Offen</th></tr></thead>
          <tbody>{list.map((i) => <tr key={i.id} {...rowProps(() => go('invoice', { id: i.id }))}>
            <td className="num"><b>{i.number || (i.kind === 'angebot' ? 'Angebotsentwurf' : 'Entwurf')}</b></td><td>{i.customer ?? <span className="soft">noch kein Kunde</span>}</td><td className="num">{date(i.date)}</td><td className="num">{date(i.due_date)}</td>
            <td><Tag tone={TONE[i.state]}>{i.state.charAt(0).toUpperCase() + i.state.slice(1)}</Tag>{i.dunning_level > 0 && i.open > 0 && <Tag tone="red">{LEVELS[i.dunning_level - 1]}</Tag>}</td><td className="r"><Amount c={i.gross} /></td><td className="r num">{i.open ? eur(i.open) : ''}</td></tr>)}</tbody></table>
      )}
    </Page>
  )
}

const qtyText = (q: number) => (q / 1000).toLocaleString('de-DE', { maximumFractionDigits: 3 })
function QtyInput({ value, onCommit }: { value: number; onCommit: (v: number) => void }) {
  const [t, setT] = useState(qtyText(value))
  const [bad, setBad] = useState(false)
  useEffect(() => { setT(qtyText(value)); setBad(false) }, [value])
  const commit = () => {
    const s = t.trim().replace(/\.(?=\d{3}(\D|$))/g, '').replace(',', '.')
    if (!/^\d+(\.\d{1,3})?$/.test(s)) return setBad(true)
    setBad(false)
    const n = Math.round(parseFloat(s) * 1000)
    if (n !== value) onCommit(n); else setT(qtyText(value))
  }
  return <input className={`qty ${bad ? 'bad' : ''}`} aria-label="Menge" aria-invalid={bad} title={bad ? 'Bitte eine Menge wie 1,5 eingeben' : undefined} value={t} inputMode="decimal" onFocus={(e) => e.target.select()} onChange={(e) => setT(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === 'Enter' && commit()} />
}

/** Summen wie im Rechenkern: je Position runden, Steuer je Satz */
export const sumOf = (items: Json[], mode: string) => {
  const by: Record<string, number> = {}
  for (const i of items) by[i.rate] = (by[i.rate] ?? 0) + Math.round((i.qty * i.price) / 1000)
  const net = Object.values(by).reduce((s, x) => s + x, 0)
  // Sätze haben höchstens eine Nachkommastelle. Gerechnet wird mit Zehnteln, sonst rundet das Komma falsch.
  const tax = mode === 'regel' ? Object.entries(by).reduce((s, [r, x]) => s + Math.round((x * Math.round(+r * 10)) / 1000), 0) : 0
  return { net, tax, gross: net + tax }
}
/** Steuerfälle, die zum Status der Firma passen. Ein früherer Eintrag bleibt sichtbar. */
export const modeOptions = (l: Land, status: string, cur: string): [string, string][] => l.rechnung.faelle.filter((f) => !f.status.length || f.status.includes(status) || f.id === cur).map((f) => [f.id, f.label])
/** Der übliche Fall für Kunden im Inland */
export const homeMode = (l: Land, status: string) => (l.rechnung.faelle.find((f) => f.status.includes(status)) ?? l.rechnung.faelle[0]).id
/** Vorbelegter Satz einer neuen Position */
export const startSatz = (l: Land, mode: string, tag: string) => (mode === 'regel' ? saetzeAm(l, tag)[0] ?? 0 : 0)
/** Kommt eine Rechnung zu einem Fall mit Steuer, brauchen Positionen ohne Satz einen */
export const modeWechsel = (l: Land, items: Json[], mode: string, tag: string) => (mode === 'regel' && !l.rechnung.null_satz ? items.map((i) => (i.rate ? i : { ...i, rate: startSatz(l, mode, tag) })) : items)

export function ItemsEditor({ items, mode, tag, onChange, sums }: { items: Json[]; mode: string; /** Tag der Leistung, er bestimmt die Sätze */ tag: string; onChange: (items: Json[]) => void; sums: Json }) {
  const { land } = useApp()
  const regel = mode === 'regel'
  const konten = land.rechnung.konten
  const usual = land.rechnung.faelle.find((f) => f.id === mode)?.konto || konten[0]?.[0] || ''
  const rates = (cur: number): [string, string][] => [...saetzeAm(land, tag), ...(land.rechnung.null_satz ? [0] : [])].concat(cur).filter((r, i, l) => l.indexOf(r) === i).map((r) => [String(r), `${satz(r)} %`])
  // Zwei Felder können ihre Werte melden, bevor neu gezeichnet wird. Deshalb zählt immer die jüngste Liste.
  const latest = useRef(items)
  latest.current = items
  const set = (l: Json[]) => { latest.current = l; onChange(l) }
  const item = (i: number, x: Json) => set(latest.current.map((it, n) => (n === i ? { ...it, ...x } : it)))
  const last = items[items.length - 1]
  return (
    <section className="items"><h3>Positionen</h3>
      <datalist id="units">{['Std.', 'Stk.', 'Tag', 'Monat', 'pauschal', 'm²', 'km'].map((u) => <option key={u} value={u} />)}</datalist>
      {items.map((it, i) => (
        <div className="item" key={i}>
          <textarea rows={2} aria-label="Beschreibung" placeholder="Was hast du geleistet?" value={it.text} onChange={(e) => item(i, { text: e.target.value })} />
          <IconButton label="Position entfernen" disabled={items.length === 1} onClick={() => set(items.filter((_, n) => n !== i))}><X size={15} /></IconButton>
          <div className="item-row"><QtyInput value={it.qty} onCommit={(x) => item(i, { qty: x })} /><input className="unit" list="units" aria-label="Einheit" value={it.unit} onChange={(e) => item(i, { unit: e.target.value })} /><MoneyInput aria-label="Einzelpreis netto" value={it.price} onCommit={(x) => item(i, { price: x })} />
            {regel && <Select aria-label="Steuersatz" value={String(it.rate)} onChange={(x) => item(i, { rate: +x })} options={rates(it.rate)} />}<b className="num">{eur(Math.round((it.qty * it.price) / 1000))}</b></div>
          {konten.length > 1 && <label className="item-konto"><span>Erlös aus</span><Select aria-label="Erlöskonto" value={it.konto || usual} onChange={(x) => item(i, { konto: x })} options={konten} /></label>}
        </div>
      ))}
      <Button kind="ghost" icon={<Plus size={15} />} onClick={() => set([...items, { text: '', qty: 1000, unit: last?.unit ?? '', price: 0, rate: last?.rate ?? startSatz(land, mode, tag), ...(last?.konto ? { konto: last.konto } : {}) }])}>Position hinzufügen</Button>
      <dl className="sums"><dt>Netto</dt><dd className="num">{eur(sums.net)}</dd>{regel && <><dt>{land.worte.steuer}</dt><dd className="num">{eur(sums.tax)}</dd></>}<dt><b>{plural(items.length, 'Position', 'Positionen')}, gesamt</b></dt><dd className="num"><b>{eur(sums.gross)}</b></dd></dl>
    </section>
  )
}

/** Was für eine E-Rechnung noch fehlt oder warum es keine gibt */
const EInvoiceHint = ({ e }: { e?: Json }) => !e ? null : !e.possible ? <p className="soft">{e.reason}</p> : e.missing.length ? <div className="notice block"><b>Für die E-Rechnung fehlt noch</b><ul>{e.missing.map((m: string) => <li key={m}>{m}</li>)}</ul></div> : null

function PdfPages({ id, stamp }: { id: number | null; stamp: unknown }) {
  const [pages, setPages] = useState<Json[] | null>(null)
  const [error, setError] = useState('')
  useEffect(() => {
    if (!id) return
    let live = true
    call('invoice.preview', { id }).then((p) => { if (live) { setPages(p); setError('') } }, (e) => live && setError(errText(e)))
    return () => { live = false }
  }, [id, stamp])
  return <div className="preview"><div className="preview-scroll">
    {error && <p className="notice bad">{error}</p>}
    {pages ? pages.map((p, i) => <div key={i} className="sheet" style={{ aspectRatio: `${p.width} / ${p.height}` }}><img src={`data:${p.mime};base64,${p.b64}`} alt={`Seite ${i + 1}`} /></div>) : id ? !error && <Loading /> : <Empty icon={<FileText size={28} />} title="Vorschau">Sobald du etwas einträgst, siehst du hier das fertige Dokument.</Empty>}
  </div></div>
}

/** Mahnung mit Zins und Gebühr, wo das Land beides vorsieht */
function DunDialog({ v, level, onClose, onSave }: { v: Json; level: string; onClose: () => void; onSave: (x: Json) => void }) {
  const { land } = useApp()
  const m = land.rechnung.mahnung!
  const { data } = useLoad<Json>('invoice.zins', { id: v.id })
  const [zins, setZins] = useState(false)
  const [fee, setFee] = useState(m.gebuehr)
  return (
    <Modal title={`${level} zu ${v.number}`} onClose={onClose} foot={<><Button onClick={onClose}>Abbrechen</Button><Button kind="primary" keys="⌘↩" onClick={() => onSave({ zins, gebuehr: fee })}>PDF sichern</Button></>}>
      <p className="soft">Offen sind {eur(v.open)}, fällig seit {date(v.due_date)}. Beides unten ist freiwillig, steht nur im Schreiben und wird nicht gebucht.</p>
      <label className="check-line"><input type="checkbox" checked={zins} disabled={!data?.satz} onChange={(e) => setZins(e.target.checked)} /><span>Verzugszins verlangen{data?.satz ? `: ${eur(data.zins)}` : ''}<small>{data?.satz ? `${data.satz} % im Jahr auf den offenen Betrag, taggenau mit 365 Tagen gerechnet.` : 'Dafür ist kein Zinssatz hinterlegt.'}</small></span></label>
      <div className="gap"><Field label={m.gebuehr_name}>{(id) => <MoneyInput id={id} value={fee} onCommit={setFee} />}</Field></div>
      <p className="soft gap">{m.hinweis}</p>
      <dl className="sums gap"><dt><b>Im Schreiben verlangt</b></dt><dd className="num"><b>{eur(v.open + (zins ? data?.zins ?? 0 : 0) + fee)}</b></dd></dl>
    </Modal>
  )
}

export function InvoicePage() {
  const { params, company, go, bump, toast, ask, land } = useApp()
  const { run, busy } = useAction()
  const { save: exportFile } = useExport()
  const { data: contacts } = useLoad<Json[]>('contact.list')
  const home = homeMode(land, vatStatus(company))
  const tagVon = (x: Json) => x.service_date || x.date || today()
  const [v, setV] = useState<Json | null>(() => params.id ? null : { kind: params.kind ?? 'rechnung', status: 'entwurf', contact_id: params.contact_id ?? null, date: today(), service_date: today(), due_date: addDays(today(), company.payment_days), tax_mode: home, intro: params.kind === 'angebot' ? 'vielen Dank für Ihre Anfrage. Gern bieten wir Ihnen an:' : 'vielen Dank für Ihren Auftrag. Wir berechnen wie vereinbart:', outro: '', items: [{ text: '', qty: 1000, unit: 'Std.', price: 0, rate: startSatz(land, home, today()) }], net: 0, tax: 0, gross: 0 })
  const [error, setError] = useState('')
  const [stamp, setStamp] = useState(0)
  const [saved, setSaved] = useState(true)
  const [dialog, setDialog] = useState<'new' | 'edit' | 'dun' | ''>('')
  const cur = useRef(v)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const chain = useRef<Promise<unknown>>(Promise.resolve())
  const dirty = useRef(false)
  const apply = (n: Json) => { cur.current = n; setV(n) }
  const load = async (id: number) => { try { apply(await call('invoice.get', { id })); setStamp((s) => s + 1) } catch (e) { setError(errText(e)) } }
  useEffect(() => { if (params.id) load(params.id) }, [params.id])

  /** Speichert den Entwurf von selbst, nacheinander und ohne Eingaben zu überschreiben */
  const flush = () => {
    clearTimeout(timer.current)
    if (!dirty.current) return chain.current
    dirty.current = false
    chain.current = chain.current.then(async () => {
      try {
        const r = await call('invoice.save', cur.current!)
        const g = await call('invoice.get', { id: r.id })
        apply({ ...cur.current, id: r.id, net: g.net, tax: g.tax, gross: g.gross, einvoice: g.einvoice })
        setSaved(!dirty.current); setStamp((s) => s + 1)
      } catch (e) { toast(errText(e), { error: true }) }
    })
    return chain.current
  }
  const flushRef = useRef(flush)
  flushRef.current = flush
  useEffect(() => () => { flushRef.current() }, [])
  const change = (x: Json) => { apply({ ...cur.current, ...x }); dirty.current = true; setSaved(false); clearTimeout(timer.current); timer.current = setTimeout(() => flushRef.current(), 500) }

  const issuing = useRef(false)
  const issue = async () => {
    if (issuing.current) return
    issuing.current = true
    try { await finish() } finally { issuing.current = false }
  }
  const finish = async () => {
    (document.activeElement as HTMLElement)?.blur?.()
    await new Promise((r) => setTimeout(r, 0))
    await flush()
    const c = cur.current!
    if (!c.id) return toast('Trage zuerst Kunde und Positionen ein.', { error: true })
    const offer = c.kind === 'angebot'
    const p = await run(() => call('invoice.check', { id: c.id }))
    if (!p) return
    if (p.fehlt.length === 1) return toast(p.fehlt[0], { error: true })
    if (p.fehlt.length) { await ask({ title: offer ? 'Für das Angebot fehlt noch etwas' : 'Für die Rechnung fehlt noch etwas', text: <ul className="bullets">{p.fehlt.map((m: string) => <li key={m}>{m}</li>)}</ul>, ok: 'Verstanden', nurOk: true }); return }
    for (const f of p.fragen) if (!(await ask({ title: 'Trotzdem stellen?', text: f.text, ok: 'Trotzdem stellen' }))) return
    if (!(await ask({ title: offer ? 'Angebot fertigstellen?' : 'Rechnung stellen?', text: offer ? 'Das Angebot bekommt eine Nummer und lässt sich danach nicht mehr ändern.' : 'Die Rechnung bekommt eine fortlaufende Nummer, wird gebucht und lässt sich danach nur noch stornieren.', ok: offer ? 'Fertigstellen' : 'Rechnung stellen' }))) return
    const r = await run(() => call('invoice.issue', { id: c.id, bestaetigt: p.fragen.map((f: Json) => f.id) }))
    if (r) { apply(r); setStamp((s) => s + 1); bump(); toast(`${r.number} ist fertig.`, { action: { label: 'PDF sichern', run: () => pdf(r.id) } }) }
  }
  const pdf = (id: number) => exportFile(() => call('invoice.pdf', { id }), 'Rechnung')
  useKeys((e) => { if (e.key === 'Enter' && mod(e) && cur.current?.status === 'entwurf') { e.preventDefault(); issue() } })

  if (!v) return <Page title="Rechnung"><Loading error={error} /></Page>
  const offer = v.kind === 'angebot'
  const name = offer ? 'Angebot' : v.kind === 'storno' ? 'Stornorechnung' : 'Rechnung'
  const copy = async (kind: string) => { const r = await run(() => call('invoice.duplicate', { id: v.id, kind })); if (r) { bump(); go('invoice', { id: r.id }); toast('Kopie als Entwurf angelegt.') } }

  if (v.status !== 'entwurf') {
    const late = v.open > 0 && v.due_date && v.due_date < today()
    const cancel = async () => {
      const d = await ask({ title: `${v.number} stornieren?`, text: 'Es entsteht eine Stornorechnung mit eigener Nummer und eine Gegenbuchung.', ok: 'Stornieren', danger: true, date: [today(), company.locked_until ? addDays(company.locked_until, 1) : '', v.date].sort().pop() })
      if (d) { const r = await run(() => call('invoice.cancel', { id: v.id, date: d })); if (r) { bump(); go('invoice', { id: r.id }); toast(`Storniert mit ${r.number}.`) } }
    }
    const level = LEVELS[Math.min(2, v.dunning_level)]
    const dun = async (x: Json = {}) => {
      setDialog('')
      let missing: string[] = []
      await exportFile(async () => { const f = await call('invoice.dun', { id: v.id, ...x }); missing = f.fehlt ?? []; return f }, level, v.number)
      if (missing.length) toast(`Ohne Zahlteil erstellt. ${missing.join(' ')}`, { error: true })
      load(v.id)
    }
    return (
      <Page wide title={`${name} ${v.number}`} sub={v.customer} actions={<><Button onClick={() => go('invoices')}>Alle Rechnungen</Button><Button kind="primary" icon={<Download size={15} />} onClick={() => pdf(v.id)}>PDF sichern</Button></>}>
        {dialog === 'dun' && <DunDialog v={v} level={level} onClose={() => setDialog('')} onSave={dun} />}
        <div className="split invoice"><div className="doc-form"><div className="doc-scroll">
          <div className="invoice-sum"><b className="num big">{eur(v.gross)}</b>{v.status === 'storniert' ? <Tag>storniert</Tag> : v.kind === 'rechnung' ? v.open ? <Tag tone={late ? 'red' : 'amber'}>{eur(v.open)} offen</Tag> : <Tag tone="green">bezahlt</Tag> : null}</div>
          <dl><dt>Datum</dt><dd>{date(v.date)}</dd>{v.due_date && v.kind !== 'storno' && <><dt>{offer ? 'Gültig bis' : 'Fällig am'}</dt><dd>{date(v.due_date)}</dd></>}<dt>Netto</dt><dd>{eur(v.net)}</dd>{v.tax_mode !== 'keine' && <><dt>{land.worte.steuer}</dt><dd>{eur(v.tax)}</dd></>}{v.dunning_level > 0 && <><dt>Mahnstand</dt><dd>{LEVELS[v.dunning_level - 1]} am {date(v.dunning_date)}</dd></>}</dl>
          <div className="stack">
            {offer && <Button kind="primary" icon={<ReceiptText size={15} />} busy={busy} onClick={() => copy('rechnung')}>Rechnung daraus machen</Button>}
            {v.einvoice?.possible && <Button icon={<FileCheck2 size={15} />} disabled={v.einvoice.missing.length > 0} onClick={() => exportFile(() => call('invoice.xml', { id: v.id }), 'E-Rechnung', v.number)}>E-Rechnung sichern (XRechnung)</Button>}
            {v.document_id && <Button icon={<FileText size={15} />} onClick={() => go('doc', { id: v.document_id })}>Buchung und Zahlungen</Button>}
            {v.kind !== 'storno' && <Button icon={<Copy size={15} />} busy={busy} onClick={() => copy(v.kind)}>Als neuen Entwurf kopieren</Button>}
            {late && v.status === 'gestellt' && v.kind === 'rechnung' && <Button icon={<BellRing size={15} />} onClick={() => (land.rechnung.mahnung ? setDialog('dun') : dun())}>{level} als PDF</Button>}
            {v.status === 'gestellt' && v.kind === 'rechnung' && <Button kind="ghost" icon={<Undo2 size={15} />} busy={busy} onClick={cancel}>Stornieren</Button>}
          </div>
          {!offer && kannLand(land, 'xrechnung') && <EInvoiceHint e={v.einvoice} />}
          {v.einvoice?.possible && <Unchecked id="xrechnung" />}
          <p className="soft">{v.einvoice?.possible ? 'Firmen in Deutschland schickst du die XRechnung, das PDF gern dazu. ' : ''}Verschicken musst du {kannLand(land, 'xrechnung') ? 'beides' : 'das PDF'} selbst, ein E-Mail-Versand ist noch nicht verbunden.</p>
          {v.history?.length > 0 && <details className="history" open><summary>Verlauf</summary><ol>{v.history.map((h: Json, i: number) => <li key={i}><time>{dateTime(h.at)}</time>{h.summary}</li>)}</ol></details>}
        </div></div><PdfPages id={v.id} stamp={stamp} /></div>
      </Page>
    )
  }

  const contact = contacts?.find((c) => c.id === v.contact_id)
  return (
    <Page wide title={v.id ? (offer ? 'Angebotsentwurf' : 'Rechnungsentwurf') : offer ? 'Neues Angebot' : 'Neue Rechnung'} sub={v.id ? (saved ? 'Entwurf gespeichert' : 'Speichert …') : 'Wird beim Schreiben automatisch gespeichert'}
      actions={<>{v.id && <Button kind="ghost" icon={<Trash2 size={15} />} onClick={async () => { if (await ask({ title: 'Entwurf löschen?', text: 'Er hat noch keine Nummer, es entsteht keine Lücke.', ok: 'Löschen', danger: true })) { clearTimeout(timer.current); dirty.current = false; await chain.current; if (await run(() => call('invoice.delete', { id: v.id }).then(() => true))) { bump(); go('invoices') } } }}>Löschen</Button>}
        <Button kind="primary" icon={<Send size={15} />} keys="⌘↩" busy={busy} onClick={issue}>{offer ? 'Fertigstellen' : 'Rechnung stellen'}</Button></>}>
      {dialog === 'new' && <ContactDialog onClose={() => setDialog('')} onSaved={(id) => change({ contact_id: id })} />}
      {dialog === 'edit' && contact && <ContactDialog contact={contact} onClose={() => setDialog('')} onSaved={() => change({})} />}
      <div className="split invoice"><div className="doc-form"><div className="doc-scroll">
        <div className="grid2">
          <Field wide label="Kunde" hint={contact ? <>{contact.street ? `${contact.street}, ${contact.zip} ${contact.city}` : 'Die Anschrift fehlt noch.'} <button type="button" className="link" onClick={() => setDialog('edit')}>Bearbeiten</button></> : undefined}>{(id) => <div className="row"><Select id={id} value={String(v.contact_id ?? '')} onChange={(x) => change({ contact_id: +x || null })} options={[...(v.contact_id ? [] : [['', 'bitte wählen'] as [string, string]]), ...[...(contacts ?? [])].sort((a, b) => b.is_customer - a.is_customer || a.name.localeCompare(b.name)).map((c) => [String(c.id), c.name] as [string, string])]} /><Button icon={<UserPlus size={15} />} onClick={() => setDialog('new')}>Neu</Button></div>}</Field>
          <Field label={offer ? 'Angebotsdatum' : 'Rechnungsdatum'}>{(id) => <DateInput id={id} value={v.date} onCommit={(x) => change({ date: x })} />}</Field>
          {!offer && <Field label="Leistungsdatum">{(id) => <DateInput id={id} value={v.service_date} onCommit={(x) => change({ service_date: x })} />}</Field>}
          <Field label={offer ? 'Gültig bis' : 'Zahlbar bis'}>{(id) => <DateInput id={id} value={v.due_date} onCommit={(x) => change({ due_date: x })} />}</Field>
          <Field label={land.worte.steuer}>{(id) => <Select id={id} value={v.tax_mode} onChange={(x) => change({ tax_mode: x, items: modeWechsel(land, cur.current!.items, x, tagVon(v)) })} options={modeOptions(land, vatStatus(company), v.tax_mode)} />}</Field>
        </div>
        <Field wide label="Einleitung">{(id) => <textarea id={id} rows={2} value={v.intro} onChange={(e) => change({ intro: e.target.value })} />}</Field>
        <ItemsEditor items={v.items} mode={v.tax_mode} tag={tagVon(v)} onChange={(items) => change({ items })} sums={v} />
        <Field wide label="Schlusstext">{(id) => <textarea id={id} rows={2} value={v.outro} placeholder="Zum Beispiel ein Dank oder ein Hinweis zum Projekt" onChange={(e) => change({ outro: e.target.value })} />}</Field>
        {!offer && v.id && v.contact_id && v.einvoice?.possible && <EInvoiceHint e={v.einvoice} />}
      </div></div><PdfPages id={v.id ?? null} stamp={stamp} /></div>
    </Page>
  )
}
