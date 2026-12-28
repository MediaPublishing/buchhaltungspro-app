import { ArrowRight, Check, CircleAlert, Download, FileCheck2, FileText, Lightbulb, Minus, Plus, QrCode, RefreshCw, RotateCcw, Split as SplitIcon, Trash2, Undo2, ZoomIn, ZoomOut } from 'lucide-react'
import { forwardRef, useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState } from 'react'
import { errText, useAction, useApp, type Account } from '../app'
import { addDays, date, dateTime, eur, money, plural, satz, spalte, today } from '../fmt'
import { call, reveal, saveFile, SHOW_FILE, type Json } from '../host'
import { AccountPicker, Amount, Button, DateInput, Field, HelpButton, IconButton, Loading, MoneyInput, Segmented, Select, Tag, TaxSelect, TextInput, useIncoming } from '../ui'
import { GiroDialog } from './Pay'

interface Box { page: number; x: number; y: number; w: number; h: number }

const pageCache = new Map<string, string>()

/** Belegbild mit Textmarker auf den erkannten Stellen */
export function Preview({ doc, active }: { doc: Json; active: string }) {
  const [zoom, setZoom] = useState(1)
  const [src, setSrc] = useState<Record<number, string>>({})
  const [failed, setFailed] = useState('')
  const scroll = useRef<HTMLDivElement>(null)
  const { company } = useApp()
  const { run } = useAction()
  const { toast } = useApp()
  useEffect(() => {
    let live = true
    setSrc({}); setFailed('')
    for (const p of doc.pages ?? []) {
      const key = `${company.id}/${doc.file_id}/${p.page}`
      const hit = pageCache.get(key)
      if (hit) { setSrc((s) => ({ ...s, [p.page]: hit })); continue }
      call('doc.page', { file_id: doc.file_id, page: p.page }).then((r) => {
        const url = `data:${r.mime};base64,${r.b64}`
        if (pageCache.size > 40) pageCache.delete(pageCache.keys().next().value!)
        pageCache.set(key, url)
        if (live) setSrc((s) => ({ ...s, [p.page]: url }))
      }, (e) => live && setFailed(errText(e)))
    }
    scroll.current?.scrollTo({ top: 0 })
    return () => { live = false }
  }, [doc.file_id, company.id])

  const boxes: [string, Box][] = useMemo(() => Object.entries(doc.fields?.fields ?? {}).filter(([, f]: any) => f.box).map(([k, f]: any) => [k, f.box]), [doc.fields])
  useEffect(() => {
    const el = scroll.current?.querySelector(`[data-mark="${active}"]`)
    el?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  }, [active])

  const original = () => run(async () => {
    const f = await call('doc.file', { file_id: doc.file_id })
    const path = await saveFile(f)
    if (path) toast('Original gesichert', { action: { label: SHOW_FILE, run: () => reveal(path) } })
  })
  if (!doc.pages?.length) return <div className="preview"><div className="empty"><FileText size={28} /><h3>Kein Belegbild</h3></div></div>
  return (
    <div className="preview">
      <div className="preview-bar">
        <span title={doc.file_name}>{doc.file_name}</span>
        <Tag>{doc.read_method}</Tag>
        <i className="grow" />
        <IconButton label="Kleiner" disabled={zoom <= 0.6} onClick={() => setZoom((z) => Math.max(0.5, z - 0.25))}><ZoomOut size={16} /></IconButton>
        <IconButton label="Größer" disabled={zoom >= 3} onClick={() => setZoom((z) => Math.min(3, z + 0.25))}><ZoomIn size={16} /></IconButton>
        <IconButton label="Original sichern" onClick={original}><Download size={16} /></IconButton>
      </div>
      <div className="preview-scroll" ref={scroll}>
        {doc.pages.map((p: Json) => (
          <div key={p.page} className="sheet" style={{ width: `${zoom * 100}%`, aspectRatio: `${p.width} / ${p.height}` }}>
            {src[p.page] && <img src={src[p.page]} alt={`Seite ${p.page + 1} von ${doc.file_name}`} draggable={false} />}
            {boxes.filter(([, b]) => b.page === p.page).map(([k, b]) => (
              <mark key={k} data-mark={k} className={k === active ? 'on' : ''} style={{ left: `${b.x * 100 - 0.4}%`, top: `${b.y * 100 - 0.25}%`, width: `${b.w * 100 + 0.8}%`, height: `${b.h * 100 + 0.5}%` }} />
            ))}
          </div>
        ))}
        {failed && <p className="notice">{failed}</p>}
        {doc.page_count > doc.pages.length && <p className="notice">Die Vorschau zeigt {doc.pages.length} von {doc.page_count} Seiten. Das Original ist vollständig gespeichert.</p>}
      </div>
    </div>
  )
}

/** Länder zur Auswahl für den Lieferanten. Die drei Buchungsländer stehen vorn. */
const STAATEN = ['BE', 'BG', 'CZ', 'DK', 'EE', 'ES', 'FI', 'FR', 'GB', 'GR', 'HR', 'HU', 'IE', 'IT', 'LI', 'LT', 'LU', 'LV', 'MT', 'NL', 'NO', 'PL', 'PT', 'RO', 'SE', 'SI', 'SK', 'TR', 'US', 'CN', 'JP', 'CA', 'AU']
const staat = new Intl.DisplayNames(['de'], { type: 'region' })

export interface DocHandle { confirm: () => Promise<boolean>; discard: () => void }

/** Felder, Buchungsvorschlag und Aktionen eines Belegs */
export const DocForm = forwardRef<DocHandle, { doc: Json; onChange: (d: Json) => void; onField: (k: string) => void; onDone?: (r: Json) => void }>(function DocForm({ doc, onChange, onField, onDone }, ref) {
  const { toast, bump, ask, company, taxes, land, laender, kann, waehrungen, go } = useApp()
  const { run, busy } = useAction()
  const pending = useRef<Promise<unknown>>(Promise.resolve())
  const editable = doc.status === 'neu'
  const incoming = doc.direction === 'eingang'
  const [focus, setFocus] = useState('')
  const [giro, setGiro] = useState(false)
  const er = doc.fields?.einvoice
  useEffect(() => setFocus(''), [doc.id])

  const patch = useCallback((p: Json) => {
    // Nacheinander speichern, damit sich schnelle Eingaben nicht überholen
    pending.current = pending.current.then(async () => {
      try { onChange(await call('doc.update', { id: doc.id, patch: p })) } catch (e) { toast(errText(e), { error: true }); await call('doc.get', { id: doc.id }).then((d) => onChange({ ...d }), () => undefined) }
    })
    return pending.current
  }, [doc.id, onChange, toast])

  const [reading, setReading] = useState(false)
  const reread = async () => {
    setReading(true)
    await pending.current
    const r = await run(() => call('doc.reread', { id: doc.id }))
    setReading(false)
    if (!r) return
    onChange(r); bump()
    if (r.fields?.unread) toast('Das Lesen hat wieder nicht geklappt. Trage die Felder selbst ein oder versuche es nach einem Neustart von Buchhaltungspro noch einmal. Mehr dazu steht in der Hilfe unter „nicht gelesen“.', { error: true })
    else toast('Beleg gelesen. Was du schon eingetragen hattest, ist geblieben.')
  }
  const sending = useRef(false)
  const confirm = async () => {
    if (sending.current) return false
    sending.current = true
    try { return await book() } finally { sending.current = false }
  }
  const book = async () => {
    ;(document.activeElement as HTMLElement)?.blur?.()
    await new Promise((r) => setTimeout(r, 0))
    await pending.current
    const r = await run(() => call('doc.confirm', { id: doc.id }))
    if (!r) return false
    const bits = [`Gebucht auf ${r.account} ${r.account_name}.`]
    if (r.learned) bits.push(r.updated ? `Gemerkt und bei ${plural(r.updated, 'weiteren Beleg', 'weiteren Belegen')} angewendet.` : 'Für diesen Kontakt gemerkt.')
    if (r.matched_this) bits.push('Zahlung gefunden und zugeordnet.')
    toast(bits.join(' '), { action: r.matched_this || doc.paid_by !== 'offen' ? { label: 'Ansehen', run: () => go('doc', { id: doc.id }) } : { label: 'Rückgängig', run: () => call('doc.unbook', { id: doc.id }).then(() => { bump(); go('inbox', { id: doc.id }) }, (e) => toast(errText(e), { error: true })) } })
    onDone?.(r)
    bump()
    return true
  }

  const f = doc.fields?.fields ?? {}
  const low = (k: string) => editable && (!f[k] || f[k].confidence < 80)
  const hint = (k: string) => (focus === k && f[k] ? `${f[k].hint} · Sicherheit ${f[k].confidence} %` : undefined)
  const on = (k: string) => ({ onFocus: () => { setFocus(k); onField(k) }, onBlur: () => { setFocus(''); onField('') }, disabled: !editable })
  const year = +(doc.doc_date?.slice(0, 4) || new Date().getFullYear())

  // Nach dem Land des Lieferanten fragt die App, wo der Beleg fremde Steuer ausweist. Die Frage bleibt stehen, damit sich die Antwort ändern lässt.
  const [herkunft, setHerkunft] = useState(0)
  if (doc.fremde_steuer && herkunft !== doc.id) setHerkunft(doc.id)
  const fragtLand = incoming && (herkunft === doc.id || !!land.hinweis)
  const fragtWaehrung = !!doc.currency || (!!land.hinweis && editable)
  // Nur Sätze, die am Tag der Leistung gelten
  const tag = doc.service_date || doc.doc_date || today()
  const saetze = land.saetze.filter((s) => taxes.some((t) => t.kind === 'input' && t.rate === s && (!t.ab || tag >= t.ab) && (!t.bis || tag <= t.bis))).map(String)
  const steuerAus = (brutto: number, s: string) => { const z = Math.round(+s * 10); return Math.round((brutto * z) / (1000 + z)) }

  const pos: Json[] = doc.positions ?? []
  const setPos = (p: Json[]) => patch({ positions: p })
  const change = (i: number, x: Json) => setPos(pos.map((p, n) => (n === i ? { ...p, ...x } : p)))
  const pick = (i: number, a: Account) => {
    const cur = taxes.find((t) => t.code === pos[i].tax)
    // Steuersatz des Belegs behalten, nur die Richtung an das Konto anpassen
    change(i, { account: a.no, tax: a.auto || (cur ? cur.code : a.start) })
  }
  const split = () => {
    const last = pos[pos.length - 1]
    if (!last) return
    const half = Math.trunc(last.gross / 2)
    if (!half) return
    setPos([...pos.slice(0, -1), { ...last, gross: last.gross - half }, { ...last, gross: half, text: '' }])
  }
  const sum = pos.reduce((s, p) => s + p.gross, 0)
  const sg = doc.suggestion ?? {}
  const touched = JSON.stringify((sg.positions ?? []).map((p: Json) => [p.account, p.tax, p.gross])) !== JSON.stringify(pos.map((p) => [p.account, p.tax, p.gross]))

  const status = async (to: string, text: string) => {
    const r = await run(() => call('doc.status', { id: doc.id, to }))
    if (!r) return
    onChange(r); bump()
    toast(text, to === 'verworfen' ? { action: { label: 'Rückgängig', run: () => call('doc.status', { id: doc.id, to: 'neu' }).then(bump, (e) => toast(errText(e), { error: true })) } } : undefined)
  }
  useImperativeHandle(ref, () => ({ confirm, discard: () => { if (editable) status('verworfen', 'Beleg verworfen.') } }))
  const minDate = () => { const t = today(), l = company.locked_until ? addDays(company.locked_until, 1) : ''; const m = [t, l, doc.doc_date].sort().pop()!; return m }
  const paid = doc.open !== doc.gross
  const storno = async () => {
    const d = await ask({ title: 'Buchung stornieren?', text: `Eine Gegenbuchung hebt die Buchung auf. Das Original bleibt im Journal stehen. ${paid ? 'Die zugeordnete Zahlung wird gelöst und liegt danach wieder bei den Aufgaben.' : 'Danach kannst du den Beleg neu buchen.'}`, ok: 'Stornieren', danger: true, date: minDate() })
    if (d) { const r = await run(() => call('doc.storno', { id: doc.id, date: d, release: paid })); if (r) { onChange(r); bump(); toast('Storniert.') } }
  }
  const unbook = async () => {
    // Barzahlungen gehen mit dem Beleg, Bankzahlungen werden wieder offen
    const bank = paid && doc.paid_by === 'offen'
    if (bank && !(await ask({ title: 'Buchung zurücknehmen?', text: 'Die zugeordnete Zahlung wird gelöst und liegt danach wieder bei den Aufgaben.', ok: 'Zurücknehmen' }))) return
    const r = await run(() => call('doc.unbook', { id: doc.id, release: bank })); if (r) { bump(); toast('Buchung zurückgenommen. Der Beleg liegt wieder im Eingang.'); go('inbox', { id: doc.id }) } }
  const unsettle = async (p: Json) => {
    const d = p.locked ? await ask({ title: 'Zahlung lösen?', text: 'Die Zahlung ist festgeschrieben. Sie wird mit einer Gegenbuchung storniert.', ok: 'Zahlung lösen', danger: true, date: minDate() }) : today()
    if (d) { const r = await run(() => call('doc.unsettle', { id: doc.id, entry_id: p.entry_id, date: d })); if (r) { onChange(r); bump(); toast('Zahlung gelöst.') } }
  }

  return (
    <div className="doc-form">
      {giro && <GiroDialog id={doc.id} onClose={() => setGiro(false)} />}
      <div className="doc-scroll">
        {editable && doc.fields?.unread && <section className="unread" role="status"><p><CircleAlert size={15} />{doc.fields.unread}</p>
          <Button icon={<RefreshCw size={15} />} busy={reading} onClick={reread}>{reading ? 'Ich lese noch einmal' : 'Noch einmal lesen'}</Button></section>}
        {er && <section className="einvoice"><header><FileCheck2 size={16} /><h3>E-Rechnung</h3><Tag tone={er.problems?.length ? 'amber' : 'green'}>{er.format}</Tag></header>
          <p className="soft">Die Werte stammen aus den Daten der Datei, nicht aus der Texterkennung.</p>
          {er.lines?.length > 0 && <details><summary>{plural(er.lines.length, 'Position', 'Positionen')}</summary><table className="booking"><thead><tr><th>Leistung</th><th className="r">Menge</th><th className="r">Netto</th></tr></thead><tbody>{er.lines.map((l: Json, i: number) => <tr key={i}><td>{l.text}</td><td className="r num">{String(l.qty).replace(/(\.\d*?)0+$/, '$1').replace(/\.$/, '').replace('.', ',')}</td><td className="r num">{money(l.net)}</td></tr>)}</tbody></table></details>}
        </section>}
        {!editable && (
          <div className="doc-state">
            <Tag tone={doc.status === 'gebucht' ? 'green' : 'grey'}>{{ gebucht: doc.entry_locked ? 'Gebucht und festgeschrieben' : 'Gebucht', storniert: 'Storniert', verworfen: 'Verworfen' }[doc.status as string]}</Tag>
            {doc.status === 'gebucht' && (doc.open ? <Tag tone="amber">{eur(doc.open)} offen</Tag> : <Tag tone="green">Bezahlt</Tag>)}
            {doc.invoice_id && <Button kind="ghost" onClick={() => go('invoice', { id: doc.invoice_id })}>Zur Rechnung</Button>}
            {kann('giro') && doc.status === 'gebucht' && incoming && doc.open > 0 && (doc.iban || doc.contact_id) && <Button kind="ghost" icon={<QrCode size={14} />} onClick={() => setGiro(true)}>Bezahlen</Button>}
          </div>
        )}
        <div className="grid2">
          <Field wide label={incoming ? 'Lieferant' : 'Kunde'} warn={low('partner')} hint={hint('partner')}>{(id) => <TextInput id={id} value={doc.partner} onCommit={(v) => patch({ partner: v.trim() })} {...on('partner')} />}</Field>
          <Field label="Rechnungsnummer" warn={low('number') && doc.gross > land.kleinbetrag} hint={hint('number')}>{(id) => <TextInput id={id} value={doc.number} onCommit={(v) => patch({ number: v.trim() })} {...on('number')} />}</Field>
          <Field label="Rechnungsdatum" warn={low('doc_date')} hint={hint('doc_date')}>{(id) => <DateInput id={id} value={doc.doc_date} onCommit={(v) => patch({ doc_date: v })} {...on('doc_date')} />}</Field>
          <Field label="Leistungsdatum" hint={hint('service_date')}>{(id) => <DateInput id={id} value={doc.service_date ?? ''} year={year} onCommit={(v) => patch({ service_date: v })} {...on('service_date')} />}</Field>
          <Field label="Fällig am" hint={hint('due_date')}>{(id) => <DateInput id={id} value={doc.due_date} year={year} onCommit={(v) => patch({ due_date: v })} {...on('due_date')} />}</Field>
          {fragtLand && <Field label="Land des Lieferanten" warn={editable && doc.origin === '?'}>{(id) => <Select id={id} value={doc.origin} options={[...(['', '?'].includes(doc.origin) ? [[doc.origin, doc.origin ? 'bitte wählen' : 'nicht erkannt'] as [string, string]] : []), ...laender.map((l): [string, string] => [l.id, l.name]), ...[...new Set([...STAATEN, doc.origin])].filter((s) => /^[A-Z]{2}$/.test(s) && !laender.some((l) => l.id === s)).map((s): [string, string] => [s, staat.of(s) ?? s]).sort((a, b) => a[1].localeCompare(b[1], 'de'))]} onChange={(v) => patch({ origin: v })} disabled={!editable} />}</Field>}
          {fragtWaehrung && <Field label="Währung auf dem Beleg" warn={editable && doc.currency === '?'} hint={doc.currency && doc.original_gross ? `Auf dem Beleg: ${doc.currency === '?' ? '' : `${doc.currency} `}${money(doc.original_gross)}${doc.kurs ? `. Daraus ergibt sich ${doc.kurs}.` : ''}` : undefined}>{(id) => <Select id={id} value={doc.currency || land.waehrung} options={[...(doc.currency === '?' ? [['?', 'bitte wählen'] as [string, string]] : []), ...waehrungen.map((w): [string, string] => [w, w])]} onChange={(v) => patch({ currency: v })} disabled={!editable} />}</Field>}
          <Field label={doc.currency ? `Betrag brutto in ${land.waehrung}` : 'Betrag brutto'} warn={doc.currency ? editable && !doc.amount_ok : low('gross')} hint={hint('gross')}>{(id) => <MoneyInput id={id} value={doc.gross} onCommit={(v) => patch({ gross: v })} {...on('gross')} />}</Field>
          <Field label="Steuersatz" warn={low('tax_rate')} hint={hint('tax_rate')}>{(id) => (
            <Select id={id} value={doc.tax_rate} options={[...([...saetze, '0'].includes(doc.tax_rate) ? [] : [[doc.tax_rate, doc.tax_rate ? doc.tax_rate.split('+').map((r: string) => `${satz(r)} %`).join(' und ') : 'bitte wählen'] as [string, string]]), ...saetze.map((s): [string, string] => [s, `${satz(s)} %`]), ['0', 'Keine Steuer']]}
              onChange={(v) => patch({ tax_rate: v, tax_amount: v.includes('+') ? doc.tax_amount : steuerAus(doc.gross, v), reset_positions: true })} {...on('tax_rate')} />
          )}</Field>
          <Field wide label="Zahlungsweg">{(id) => <Select id={id} value={doc.paid_by} options={[['offen', 'Bankkonto, Zahlung folgt mit dem Auszug'], ['kasse', 'bar aus der Kasse bezahlt'], ['privat', 'privat ausgelegt']]} onChange={(v) => patch({ paid_by: v })} {...on('paid_by')} />}</Field>
          {kann('qrrechnung') && incoming && doc.status !== 'verworfen' && <Field wide label="Zahlungsreferenz" hint={focus === 'pay_ref' ? 'QR-Referenz mit 27 Ziffern oder Referenz mit RF am Anfang. Steht auf der QR-Rechnung.' : undefined}>{(id) => <TextInput key={doc.pay_ref} id={id} value={doc.pay_ref} onCommit={(v) => patch({ pay_ref: v })} {...on('pay_ref')} disabled={false} />}</Field>}
          {editable && <Field wide label="Belegart">{() => (
            <Segmented label="Belegart" value={doc.direction} options={[['eingang', 'Eingangsbeleg'], ['ausgang', 'Ausgangsrechnung']]} onChange={(v) => { if (doc.direction !== v) patch({ direction: v, reset_positions: true }) }} />
          )}</Field>}
        </div>

        <section className={`proposal ${sg.source}`}>
          <header><Lightbulb size={16} /><h3>{editable ? (touched ? 'Deine Kontierung' : 'Buchungsvorschlag') : 'Kontierung'}</h3>
            {editable && !touched && sg.confidence > 0 && <Tag tone={sg.confidence >= 76 ? 'green' : 'amber'}>{sg.source === 'gelernt' ? 'gelernt' : sg.confidence >= 76 ? 'sicher' : 'bitte prüfen'}</Tag>}
            {editable && touched && (sg.positions ?? []).length > 0 && <Button kind="ghost" icon={<RotateCcw size={14} />} onClick={() => patch({ reset_positions: true })}>Vorschlag</Button>}
          </header>
          {editable && !touched && <ul className="reasons">{(sg.reasons ?? []).map((r: string) => <li key={r}>{r}</li>)}</ul>}
          {editable && touched && <p className="reasons">Beim Bestätigen merke ich mir das für {doc.partner || 'diesen Kontakt'}.</p>}
          <div className="positions">
            {pos.map((p, i) => (
              <div className="position" key={i}>
                <AccountPicker value={p.account} disabled={!editable} onChange={(a) => pick(i, a)} filter={incoming ? (a) => ['aufwand', 'aktiv', 'eigen', 'passiv'].includes(a.kind) && !a.key.match(/^bank\d?$/) : (a) => a.kind === 'ertrag' || a.kind === 'passiv'} />
                <TaxSelect value={p.tax} account={p.account} side={incoming ? 'in' : 'out'} disabled={!editable} onChange={(v) => change(i, { tax: v })} />
                <MoneyInput aria-label="Betrag der Zeile" value={p.gross} disabled={!editable} onCommit={(v) => change(i, { gross: v })} />
                {editable && pos.length > 1 && <IconButton label="Zeile entfernen" onClick={() => { const rest = pos.filter((_, n) => n !== i); rest[rest.length - 1] = { ...rest[rest.length - 1], gross: rest[rest.length - 1].gross + p.gross }; setPos(rest) }}><Minus size={15} /></IconButton>}
                {p.text && <small>{p.text}</small>}
              </div>
            ))}
            {editable && <div className="position-foot"><Button kind="ghost" icon={pos.length ? <SplitIcon size={14} /> : <Plus size={14} />} onClick={() => (pos.length ? split() : setPos([{ account: '', tax: 'OHNE', gross: doc.gross, text: '' }]))}>{pos.length ? 'Aufteilen' : 'Konto wählen'}</Button>
              {sum !== doc.gross && <span className="neg">Rest {eur(doc.gross - sum)}</span>}</div>}
          </div>
          {doc.lines && (
            <table className="booking"><thead><tr><th>Buchungssatz</th><th className="r">{spalte('Soll')}</th><th className="r">{spalte('Haben')}</th></tr></thead>
              <tbody>{doc.lines.map((l: Json, i: number) => <tr key={i}><td><b>{l.account}</b> {l.name}</td><td className="r num">{l.debit ? money(l.debit) : ''}</td><td className="r num">{l.credit ? money(l.credit) : ''}</td></tr>)}</tbody></table>
          )}
        </section>

        {doc.warnings?.length > 0 && <ul className="warnings">{doc.warnings.map((w: string) => <li key={w}><CircleAlert size={15} />{w}</li>)}</ul>}

        {doc.payments?.length > 0 && (
          <section className="payments"><h3>Zahlungen</h3>
            {doc.payments.map((p: Json) => <div key={p.id} className="payment"><div><b>{date(p.date)}</b> {p.kind === 'storno' ? 'Storno der Zahlung' : p.name || (p.tx_id ? p.purpose : 'Ohne Bankbewegung')}{p.reason && <small>{p.reason}</small>}</div><Amount c={p.amount} />{p.kind !== 'storno' && doc.open !== doc.gross && <Button kind="ghost" icon={<Undo2 size={14} />} onClick={() => unsettle(p)}>Lösen</Button>}</div>)}
          </section>
        )}
        <Field wide label="Notiz" hint={undefined}>{(id) => <NoteInput id={id} value={doc.note} onCommit={(v) => patch({ note: v })} />}</Field>
        {doc.history?.length > 0 && <details className="history"><summary>Verlauf ({doc.history.length})</summary><ol>{doc.history.map((h: Json, i: number) => <li key={i}><time>{dateTime(h.at)}</time>{h.summary}</li>)}</ol></details>}
      </div>
      <footer className="doc-foot">
        {editable ? <>
          <Button kind="ghost" icon={<Trash2 size={15} />} onClick={() => status('verworfen', 'Beleg verworfen.')}>Verwerfen</Button><i className="grow" />
          <Button kind="primary" icon={<Check size={16} />} busy={busy} keys="⌘↩" onClick={confirm}>Buchen</Button>
        </> : <>
          {doc.status === 'gebucht' && !doc.invoice_id && (doc.entry_locked || doc.read_method === 'umstieg' ? <Button icon={<Undo2 size={15} />} busy={busy} onClick={storno}>Stornieren</Button> : <Button icon={<Undo2 size={15} />} busy={busy} onClick={unbook}>Buchung zurücknehmen</Button>)}
          {doc.status === 'verworfen' && <Button icon={<RotateCcw size={15} />} busy={busy} onClick={() => status('neu', 'Beleg liegt wieder im Eingang.')}>Wiederherstellen</Button>}
          {doc.status === 'storniert' && !doc.invoice_id && <Button icon={<ArrowRight size={15} />} busy={busy} onClick={async () => { await status('neu', 'Du kannst den Beleg jetzt neu buchen.'); go('inbox', { id: doc.id }) }}>Neu buchen</Button>}
        </>}
      </footer>
    </div>
  )
})

function NoteInput({ value, onCommit, id }: { value: string; onCommit: (v: string) => void; id: string }) {
  const [t, setT] = useState(value)
  useIncoming(value, setT)
  return <textarea id={id} rows={2} value={t} placeholder="Zum Beispiel Anlass und Teilnehmer der Bewirtung" onChange={(e) => setT(e.target.value)} onBlur={() => t !== value && onCommit(t)} />
}

/** Einzelner Beleg als eigene Seite */
export function DocumentPage() {
  const { params, tick, go } = useApp()
  const [doc, setDoc] = useState<Json | null>(null)
  const [error, setError] = useState('')
  const [field, setField] = useState('')
  useEffect(() => { call('doc.get', { id: params.id }).then(setDoc, (e) => setError(errText(e))) }, [params.id, tick])
  if (!doc) return <Loading error={error} />
  return (
    <section className="page wide">
      <header className="page-head" data-tauri-drag-region><div data-tauri-drag-region><h1 data-tauri-drag-region>{doc.partner || 'Beleg'}</h1><p className="sub">{[doc.number, date(doc.doc_date), eur(doc.gross)].filter(Boolean).join(' · ')}</p></div><div className="actions"><Button onClick={() => go('docs')}>Alle Belege</Button><HelpButton /></div></header>
      <div className="split doc-page"><Preview doc={doc} active={field} /><DocForm doc={doc} onChange={setDoc} onField={setField} onDone={() => undefined} /></div>
    </section>
  )
}
