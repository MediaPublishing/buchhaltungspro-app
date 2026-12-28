import { CircleAlert, FileDown, QrCode, Send, X } from 'lucide-react'
import { useMemo, useState } from 'react'
import { banking, useAction, useApp, useLoad } from '../app'
import { date, dateTime, eur, iban, plural, today } from '../fmt'
import { call, reveal, saveFile, SHOW_FILE, type Json } from '../host'
import { Amount, Button, DateInput, Empty, Field, Loading, Modal, Page, Select, Tag, Unchecked } from '../ui'

/** GiroCode eines offenen Belegs. Immer dunkel auf weiß, damit jede Kamera ihn liest. */
export function GiroDialog({ id, onClose }: { id: number; onClose: () => void }) {
  const { data: g, error } = useLoad('doc.giro', { id })
  const n = g?.rows.length ?? 0
  return (
    <Modal title="Mit dem Telefon bezahlen" onClose={onClose} foot={<Button kind="primary" onClick={onClose}>Fertig</Button>}>
      {!g ? <Loading error={error} /> : <div className="giro">
        <svg viewBox={`-4 -4 ${n + 8} ${n + 8}`} role="img" aria-label="GiroCode" shapeRendering="crispEdges"><rect x={-4} y={-4} width={n + 8} height={n + 8} fill="#fff" /><path fill="#000" d={g.rows.map((r: string, y: number) => [...r].map((c, x) => (c === '1' ? `M${x} ${y}h1v1h-1z` : '')).join('')).join('')} /></svg>
        <div><p>Öffne deine Banking-App, wähle Fotoüberweisung oder GiroCode und halte die Kamera auf den Code.</p><dl><dt>Empfänger</dt><dd>{g.name}</dd><dt>IBAN</dt><dd className="num">{iban(g.iban)}</dd><dt>Betrag</dt><dd>{eur(g.amount)}</dd>{g.purpose && <><dt>Zweck</dt><dd>{g.purpose}</dd></>}</dl><p className="soft">Prüfe Empfänger und Betrag in der App, bevor du freigibst.</p></div>
      </div>}
    </Modal>
  )
}

export function Pay() {
  const { bump, toast, go, ask, kann, land } = useApp()
  // In der Schweiz gelten eigene Regeln: Referenz und Anschrift gehören zur Zahlung, einen GiroCode gibt es nicht
  const ch = kann('qrrechnung')
  const { run, busy } = useAction()
  const { data: d, error } = useLoad('sepa.list')
  const { data: banks } = useLoad<Json[]>('bank.list')
  const [sel, setSel] = useState<number[]>([])
  const [bank, setBank] = useState('')
  const [day, setDay] = useState(today())
  const [giro, setGiro] = useState<number | null>(null)
  const from = bank || String(banks?.find((b) => b.iban)?.id ?? banks?.[0]?.id ?? '')
  const list = useMemo(() => (d?.items ?? []).filter((x: Json) => sel.includes(x.id)), [d, sel])
  const sum = list.reduce((s: number, x: Json) => s + x.open, 0)
  const free = (x: Json) => x.iban_ok && !x.sperre && !x.in_file && !x.iban_changed
  const due = (d?.items ?? []).filter((x: Json) => free(x) && x.due_date && x.due_date <= day).map((x: Json) => x.id)
  const make = async () => {
    const changed = list.filter((x: Json) => x.iban_changed), again = list.filter((x: Json) => x.in_file)
    if (changed.length && !(await ask({ title: 'IBAN hat sich geändert', text: `Bei ${changed.map((x: Json) => x.partner).join(', ')} steht auf der Rechnung eine andere IBAN als bisher. So sehen auch gefälschte Rechnungen aus. Hast du beim Lieferanten unter der bekannten Nummer nachgefragt?`, ok: 'Ja, IBAN stimmt', danger: true }))) return
    if (again.length && !(await ask({ title: 'Schon in einer Datei', text: `${again.map((x: Json) => x.partner).join(', ')} steht bereits in einer Zahlungsdatei. Bezahlst du sie jetzt, geht das Geld vielleicht zweimal raus.`, ok: 'Trotzdem aufnehmen', danger: true }))) return
    await run(async () => {
      const f = await call('sepa.create', { bank_id: +from, date: day, ids: sel, trust: changed.length > 0, again: again.length > 0 })
      const p = await saveFile(f)
      setSel([]); bump()
      if (p) toast(`Zahlungsdatei gesichert. Lade sie jetzt im ${banking(land)} hoch und gib sie dort frei.`, { action: { label: SHOW_FILE, run: () => reveal(p) } })
      else toast('Nicht gesichert. Du kannst die Datei unten verwerfen und neu anlegen.', { error: true })
    })
  }
  const discard = async (r: Json) => { if (await ask({ title: 'Datei verwerfen?', text: `Nur wenn du sie nicht im ${banking(land)} hochgeladen hast. Die Rechnungen stehen danach wieder zur Auswahl.`, ok: 'Verwerfen', danger: true })) run(async () => { await call('sepa.discard', { id: r.id }); bump() }) }
  return (
    <Page title="Rechnungen bezahlen" sub={d ? `${eur(d.items.reduce((s: number, x: Json) => s + x.open, 0))} offen bei Lieferanten` : undefined} actions={<Button onClick={() => go('bank')}>Zur Bank</Button>}>
      {giro !== null && <GiroDialog id={giro} onClose={() => setGiro(null)} />}
      {!d ? <Loading error={error} /> : !d.items.length ? <Empty icon={<Send size={30} />} title="Nichts zu bezahlen">Hier stehen gebuchte Lieferantenrechnungen, sobald eine offen ist.</Empty> : <>
        <section className="card pay-bar"><Field label="Zahlen von">{(id) => <Select id={id} value={from} onChange={setBank} options={(banks ?? []).map((b) => [String(b.id), `${b.name}${b.iban ? '' : ' (IBAN fehlt)'}`])} />}</Field><Field label="Ausführen am">{(id) => <DateInput id={id} value={day} onCommit={(v) => setDay(v || today())} />}</Field>
          <div className="pay-sum" aria-live="polite"><small>{plural(sel.length, 'Rechnung', 'Rechnungen')}</small><b className="num">{eur(sum)}</b></div>
          <Button kind="primary" icon={<FileDown size={16} />} busy={busy} disabled={!sel.length || !from} onClick={make}>Zahlungsdatei sichern</Button></section>
        <p className="soft gap">Buchhaltungspro überweist nichts. Du bekommst eine {ch ? 'Zahlungsdatei' : 'SEPA-Datei'} (pain.001), lädst sie im {banking(land)} hoch und gibst sie dort frei. {ch && 'Sie geht nur für Rechnungen in Franken an Konten in der Schweiz und in Liechtenstein. '}{due.length > 0 && <button type="button" className="link" onClick={() => setSel(due)}>{plural(due.length, 'fällige Rechnung', 'fällige Rechnungen')} auswählen</button>}</p>
        <Unchecked id={ch ? 'zahlung-ch' : 'sepa'} />
        <table className="list"><thead><tr><th /><th>Lieferant</th><th>Rechnung</th><th>Fällig</th><th>IBAN</th><th className="r">Offen</th><th /></tr></thead>
          <tbody>{d.items.map((x: Json) => <tr key={x.id} className={`static ${sel.includes(x.id) ? 'on' : ''}`}>
            <td><input type="checkbox" aria-label={`${x.partner} ${x.number} auswählen`} checked={sel.includes(x.id)} disabled={!x.iban_ok || !!x.sperre} onChange={(e) => setSel((l) => (e.target.checked ? [...l, x.id] : l.filter((i) => i !== x.id)))} /></td>
            <td><button type="button" className="link plain" onClick={() => go('doc', { id: x.id })}><b>{x.partner}</b></button></td><td>{x.number}</td><td className="num">{date(x.due_date)}{x.due_date && x.due_date < today() && <>{' '}<Tag tone="red">überfällig</Tag></>}</td>
            <td className="num">{x.iban_ok ? iban(x.iban) : <span className="soft">{x.iban ? 'IBAN ungültig' : 'IBAN fehlt'}</span>}{x.iban_changed && <Tag tone="red"><CircleAlert size={11} />geändert</Tag>}{x.in_file && <Tag tone="blue">in Datei zum {date(x.in_file)}</Tag>}{x.sperre ? <small className="sperre">{x.sperre}</small> : ch && x.pay_ref && <small className="soft">{x.pay_ref.startsWith('RF') ? 'Creditor Reference' : 'QR-Referenz'} {x.pay_ref}</small>}</td>
            <td className="r"><Amount c={x.open} /></td><td className="r">{kann('giro') && x.iban_ok && <Button kind="ghost" icon={<QrCode size={14} />} onClick={() => setGiro(x.id)}>GiroCode</Button>}</td></tr>)}</tbody></table>
        {d.runs.length > 0 && <section className="gap"><h3>Bisherige Zahlungsdateien</h3><table className="list compact"><thead><tr><th>Angelegt</th><th>Ausführung</th><th>Konto</th><th className="r">Überweisungen</th><th className="r">Summe</th><th /></tr></thead><tbody>{d.runs.map((r: Json) => <tr key={r.id} className="static"><td className="num">{dateTime(r.created)}</td><td className="num">{date(r.date)}</td><td>{r.bank}</td><td className="r num">{r.count}</td><td className="r"><Amount c={r.total} /></td><td className="r"><Button kind="ghost" icon={<X size={14} />} onClick={() => discard(r)}>Nicht verwendet</Button></td></tr>)}</tbody></table></section>}
      </>}
    </Page>
  )
}
