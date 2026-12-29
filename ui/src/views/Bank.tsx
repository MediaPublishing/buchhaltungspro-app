import { Check, CheckCheck, CreditCard, FileUp, Link2, ListChecks, Pencil, Plus, Search, Send, Undo2, Unplug } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'
import { banking, errText, istBank, isTyping, useAction, useApp, useKeys, useLoad } from '../app'
import { addDays, date, eur, iban, money, plural, today } from '../fmt'
import { call, mod, toB64, type Json } from '../host'
import { AccountPicker, Amount, Button, DateInput, Empty, Field, IconButton, Loading, Modal, MoneyInput, Page, rowProps, SearchInput, Segmented, Select, Tag, TaxSelect, TextInput } from '../ui'
import { SpaltenKnopf } from './Ki'

export function BankDialog({ bank, onClose, onSaved }: { bank?: Json; onClose: () => void; onSaved?: (id: number) => void }) {
  const { bump, toast } = useApp()
  const { run, busy } = useAction()
  const [f, setF] = useState<Json>(bank ?? { name: 'Geschäftskonto', iban: '', opening: 0, opening_date: `${new Date().getFullYear()}-01-01` })
  const save = async () => { if (document.querySelector('.modal [aria-invalid=true]')) return toast('Bitte prüfe das rot markierte Feld.', { error: true }); const r = await run(() => call('bank.save', { id: bank?.id, name: f.name, iban: f.iban, opening: f.opening, opening_date: f.opening_date })); if (r) { bump(); toast('Bankkonto gespeichert.'); onSaved?.(r.id); onClose() } }
  return (
    <Modal title={bank ? 'Bankkonto bearbeiten' : 'Bankkonto anlegen'} onClose={onClose} foot={<><Button onClick={onClose}>Abbrechen</Button><Button kind="primary" busy={busy} onClick={save}>Speichern</Button></>}>
      <div className="grid2">
        <Field wide label="Name">{(id) => <TextInput id={id} live value={f.name} onCommit={(v) => setF((x: Json) => ({ ...x, name: v }))} />}</Field>
        <Field wide label="IBAN" hint="Hilft, Auszüge automatisch dem richtigen Konto zuzuordnen.">{(id) => <TextInput id={id} live value={f.iban} onCommit={(v) => setF((x: Json) => ({ ...x, iban: v }))} />}</Field>
        <Field label="Kontostand zu Beginn" hint="Der Stand vor dem ersten eingelesenen Umsatz, also vom Ende des Vortags.">{(id) => <MoneyInput id={id} value={f.opening} onCommit={(v) => setF((x: Json) => ({ ...x, opening: v }))} />}</Field>
          <Field label="Stand vom" hint="Der Tag, ab dem du Umsätze importierst.">{(id) => <DateInput id={id} value={f.opening_date} onCommit={(v) => setF((x: Json) => ({ ...x, opening_date: v }))} />}</Field>
      </div>
    </Modal>
  )
}

const COLS: [string, string][] = [['date', 'Datum'], ['amount', 'Betrag'], ['name', 'Name'], ['purpose', 'Verwendungszweck'], ['iban', 'IBAN'], ['debit', 'Soll-Spalte'], ['credit', 'Haben-Spalte'], ['sign', 'S/H-Kennzeichen']]

export function ImportDialog({ file, onClose }: { file?: File; onClose: () => void }) {
  const { bump, toast, go, land } = useApp()
  const { run, busy } = useAction()
  const { data: banks } = useLoad<Json[]>('bank.list')
  const [name, setName] = useState('')
  const [b64, setB64] = useState('')
  const [pv, setPv] = useState<Json | null>(null)
  const [bank, setBank] = useState('')
  const [error, setError] = useState('')
  const [newBank, setNewBank] = useState(false)
  const input = useRef<HTMLInputElement>(null)
  const read = async (f: File) => {
    try {
      const data = await toB64(f)
      const p = await call('tx.preview', { b64: data })
      setName(f.name); setB64(data); setPv(p); setError(''); if (p.bank_id) setBank(String(p.bank_id))
    } catch (e) { setError(errText(e)); setPv(null) }
  }
  useEffect(() => { if (file) read(file) }, [file])
  useEffect(() => { if (!bank && banks?.length === 1) setBank(String(banks[0].id)) }, [banks, bank])
  const remap = (k: string, v: string) => run(async () => setPv(await call('tx.preview', { b64, mapping: { ...pv!.mapping, [k]: v === '' ? null : +v } })))
  const go2 = async () => {
    const r = await run(() => call('tx.import', { bank_id: +bank, name, b64, mapping: pv?.mapping ?? null }))
    if (!r) return
    bump(); onClose()
    toast(r.added ? `${plural(r.added, 'neuer Umsatz', 'neue Umsätze')}, ${r.matched} automatisch zugeordnet.${r.duplicates ? ` ${r.duplicates} waren schon da.` : ''}` : 'Alle Umsätze waren schon da, nichts doppelt importiert.', r.open ? { action: { label: `${plural(r.open, 'Fall', 'Fälle')} klären`, run: () => go('tasks') } } : undefined)
  }
  if (newBank) return <BankDialog onClose={() => setNewBank(false)} onSaved={(id) => setBank(String(id))} />
  return (
    <Modal size="big" title="Kontoauszug importieren" onClose={onClose} foot={<><Button onClick={onClose}>Abbrechen</Button><Button kind="primary" keys="⌘↩" busy={busy} disabled={!pv?.complete || !pv.count || !bank} onClick={go2}>{pv?.count ? `${plural(pv.count, 'Umsatz', 'Umsätze')} importieren` : 'Importieren'}</Button></>}>
      <input ref={input} type="file" hidden accept=".csv,.xml,.txt,.camt" onChange={(e) => { const f = e.target.files?.[0]; if (f) read(f); e.target.value = '' }} />
      {error && <p className="notice bad">{error}</p>}
      {!pv ? (
        <div className="dropzone small"><Empty icon={<FileUp size={28} />} title="CSV oder CAMT.053" action={<Button kind="primary" onClick={() => input.current?.click()}>Datei wählen</Button>}>Beides lädst du im {banking(land)} deiner Bank herunter. Du kannst die Datei auch direkt ins Fenster ziehen.</Empty></div>
      ) : <>
        <div className="grid2">
          <Field label="Datei">{() => <div className="static"><b>{name}</b> <Tag>{pv.format}</Tag></div>}</Field>
          <Field label="Bankkonto">{(id) => <div className="row"><Select id={id} value={bank} onChange={setBank} options={[...(bank ? [] : [['', 'bitte wählen'] as [string, string]]), ...(banks ?? []).map((b) => [String(b.id), b.name] as [string, string])]} />{!banks?.length && <Button onClick={() => setNewBank(true)}>Anlegen</Button>}</div>}</Field>
        </div>
        {pv.header && <details className="mapping" open={!pv.complete}><summary>Spalten zuordnen{pv.complete ? ' (automatisch erkannt)' : ''}</summary>
          <div className="grid4">{COLS.map(([k, l]) => <Field key={k} label={l}>{(id) => <Select id={id} value={pv.mapping[k] == null ? '' : String(pv.mapping[k])} onChange={(v) => remap(k, v)} options={[['', 'keine'], ...pv.header.map((h: string, i: number) => [String(i), h || `Spalte ${i + 1}`] as [string, string])]} />}</Field>)}</div>
          <p className="soft">Beispielzeile: {pv.rows?.[0]?.join(' | ')}</p><SpaltenKnopf felder={COLS} kopf={pv.header} zeilen={pv.rows ?? []} onResult={(m) => run(async () => setPv(await call('tx.preview', { b64, mapping: { ...pv.mapping, ...m } })))} /></details>}
        {pv.unreadable > 0 && pv.complete && <p className="notice">{plural(pv.unreadable, 'Zeile ließ', 'Zeilen ließen')} sich nicht lesen und {pv.unreadable === 1 ? 'wird' : 'werden'} übersprungen, zum Beispiel Summenzeilen.</p>}
        {pv.pending > 0 && <p className="notice">{plural(pv.pending, 'vorgemerkter Umsatz wird', 'vorgemerkte Umsätze werden')} übersprungen.</p>}
        <table className="list compact"><thead><tr><th>Datum</th><th>Name</th><th>Verwendungszweck</th><th className="r">Betrag</th></tr></thead>
          <tbody>{pv.sample.map((t: Json, i: number) => <tr key={i}><td className="num">{date(t.date)}</td><td>{t.name}</td><td className="soft">{t.purpose}</td><td className="r"><Amount c={t.amount} signed /></td></tr>)}</tbody></table>
        {pv.count > pv.sample.length && <p className="soft">und {pv.count - pv.sample.length} weitere, Summe {eur(pv.sum)}</p>}
      </>}
    </Modal>
  )
}

export function Bank() {
  const { go, openImport, bump, toast, ask, company, params, kann } = useApp()
  const { run } = useAction()
  const { data: banks, error } = useLoad<Json[]>('bank.list')
  const [bank, setBank] = useState(0)
  const [filter, setFilter] = useState('')
  const [q, setQ] = useState<string>(params?.q ?? '')
  const { data: txs } = useLoad<Json[]>('tx.list', { bank_id: bank, filter, q })
  const [edit, setEdit] = useState<Json | true | null>(null)
  const [sel, setSel] = useState<number | null>(params?.id ?? null)
  // Ab dem vierten Konto rücken die Karten zusammen und jeder Umsatz nennt sein Konto
  const viele = (banks?.length ?? 0) > 3
  const reset = async (t: Json) => {
    const locked = company.locked_until && t.date <= company.locked_until
    const d = locked ? await ask({ title: 'Zuordnung lösen?', text: 'Die Buchung ist festgeschrieben. Sie wird mit einer Gegenbuchung storniert, danach ist die Zahlung wieder offen.', ok: 'Zuordnung lösen', danger: true, date: [today(), addDays(company.locked_until, 1)].sort().pop() }) : today()
    if (d) { const r = await run(() => call('tx.reset', { id: t.id, date: d }).then(() => true)); if (r) { bump(); toast('Zuordnung gelöst. Die Zahlung liegt wieder bei den Aufgaben.') } }
  }
  return (
    <Page title="Bank" actions={<>{kann('sepa') && <Button icon={<Send size={15} />} onClick={() => go('pay')}>Rechnungen bezahlen</Button>}<Button icon={<Plus size={15} />} onClick={() => setEdit(true)}>Konto anlegen</Button><Button kind="primary" icon={<FileUp size={15} />} onClick={() => openImport()}>Auszug importieren</Button></>}>
      {edit && <BankDialog bank={edit === true ? undefined : edit} onClose={() => setEdit(null)} />}
      {!banks ? <Loading error={error} /> : !banks.length ? <Empty icon={<CreditCard size={30} />} title="Noch kein Bankkonto" action={<Button kind="primary" onClick={() => setEdit(true)}>Konto anlegen</Button>}>Lege dein Geschäftskonto mit Anfangsbestand an. Danach importierst du Auszüge als CSV oder CAMT.053.</Empty> : <>
        {viele && <button type="button" className={`bank-sum ${bank ? '' : 'on'}`} onClick={() => setBank(0)} aria-pressed={!bank} title="Umsätze aller Konten zeigen"><span>{plural(banks.length, 'Konto', 'Konten')} zusammen</span><b className="num">{eur(banks.reduce((s, b) => s + b.balance, 0))}</b></button>}
        <div className={`bank-cards ${viele ? 'viele' : ''}`}>
          {banks.map((b) => (
            <div key={b.id} className="bank-slot"><button type="button" className={`bank-card ${bank === b.id ? 'on' : ''}`} onClick={() => setBank(bank === b.id ? 0 : b.id)} aria-pressed={bank === b.id} title="Nur Umsätze dieses Kontos zeigen">
              <span>{b.name}<small>{iban(b.iban) || 'ohne IBAN'}</small></span><b className="num">{eur(b.balance)}</b><small>{b.last_date ? `Stand ${date(b.last_date)}` : 'noch kein Auszug'}{b.open ? ` · ${b.open} offen` : ''}</small>
            </button><IconButton label={`${b.name} bearbeiten`} onClick={() => setEdit(b)}><Pencil size={14} /></IconButton></div>
          ))}
          {!viele && <div className="bank-card muted"><span><Unplug size={16} /> Direkte Bankverbindung</span><Tag>noch nicht verbunden</Tag><small>Diese Version arbeitet mit importierten Auszügen.</small></div>}
        </div>
        <div className="filters">
          <SearchInput value={q} onChange={setQ} placeholder="Name, Zweck oder IBAN" />
          <Segmented label="Filter" value={filter} onChange={setFilter} options={[['', 'Alle'], ['offen', 'Offen'], ['ohne', 'Ohne Beleg']]} />
        </div>
        {!txs ? <Loading /> : !txs.length ? <Empty title="Keine Umsätze">{filter || q ? 'Für diese Auswahl gibt es nichts.' : 'Importiere deinen ersten Kontoauszug.'}</Empty> : (
          <table className="list"><thead><tr><th>Datum</th><th>Name und Zweck</th><th>Zuordnung</th><th className="r">Betrag</th></tr></thead>
            <tbody>{txs.map((t) => [
              <tr key={t.id} className={sel === t.id ? 'on' : ''} {...rowProps(() => (t.status === 'offen' ? go('tasks', { id: t.id }) : setSel(sel === t.id ? null : t.id)))}>
                <td className="num">{date(t.date)}</td><td><b>{t.name || t.purpose}</b>{t.name && <small>{t.purpose}</small>}{viele && !bank && <small className="of-bank">{t.bank}</small>}</td>
                <td>{t.status === 'offen' ? <Tag tone="amber">offen</Tag> : t.docs ? <Tag tone="green"><Link2 size={11} />{t.auto ? 'automatisch' : 'Beleg'}</Tag> : <Tag tone="grey">ohne Beleg</Tag>}</td><td className="r"><Amount c={t.amount} signed /></td>
              </tr>,
              sel === t.id && <tr key={`${t.id}x`} className="expand"><td /><td colSpan={3}><p>{t.reason || 'Zugeordnet'}</p><div className="row">
                {(t.docs ?? '').split(',').filter(Boolean).map((d: string, i: number, a: string[]) => <Button key={d} onClick={() => go('doc', { id: +d })}>{a.length > 1 ? `Beleg ${i + 1} öffnen` : 'Beleg öffnen'}</Button>)}
                <Button kind="ghost" icon={<Undo2 size={14} />} onClick={() => reset(t)}>Zuordnung lösen</Button></div></td></tr>,
            ])}</tbody></table>
        )}
      </>}
    </Page>
  )
}

/** Eine offene Zahlung klären: Beleg zuordnen oder direkt auf ein Konto buchen */
function Resolve({ tx, onDone }: { tx: Json; onDone: () => void }) {
  const { bump, toast, go, accounts, taxes } = useApp()
  const { run, busy } = useAction()
  const best = tx.candidates[0]
  const sg = tx.account_suggestion
  const [mode, setMode] = useState(best ? 'beleg' : 'konto')
  const [chosen, setChosen] = useState<Record<number, number>>({})
  const [q, setQ] = useState('')
  const [acc, setAcc] = useState<string>(sg?.positions?.[0]?.account ?? '')
  const [tax, setTax] = useState<string>(sg?.positions?.[0]?.tax ?? 'OHNE')
  const [text, setText] = useState('')
  const [rest, setRest] = useState('')
  const { data: open } = useLoad<Json[]>('tx.openitems')
  const sign = (o: Json) => (o.direction === 'ausgang' ? 1 : -1)
  const sum = Object.entries(chosen).reduce((s, [id, a]) => { const o = open?.find((x) => x.id === +id); return s + (o ? sign(o) * a : 0) }, 0)
  const left = tx.amount - sum
  const finish = (msg: string) => { toast(msg, { action: { label: 'Rückgängig', run: () => call('tx.reset', { id: tx.id }).then(bump, (e) => toast(errText(e), { error: true })) } }); onDone(); bump() }
  const assign = (parts: Json[], reason = '', restSplit?: Json) => run(async () => { await call('tx.assign', { id: tx.id, parts, reason, rest: restSplit ?? null }); finish('Zahlung zugeordnet.') })
  const book = () => run(async () => {
    const same = sg && sg.positions[0].account === acc && sg.positions.length > 1
    const r = await call('tx.book', { id: tx.id, text, splits: same ? sg.positions : [{ account: acc, tax, gross: Math.abs(tx.amount), text: '' }] })
    finish(r.learned ? 'Gebucht und für das nächste Mal gemerkt.' : 'Gebucht.')
  })
  const accept = () => { if (busy) return; if (mode === 'beleg' && best && !best.pending) assign(best.parts, best.reasons.join(' · ')); else if (mode === 'konto' && acc) book() }
  useKeys((e) => { if (e.key === 'Enter' && (mod(e) || (!isTyping(e) && !(e.target as HTMLElement).closest('button:not(.queue .on)')))) { e.preventDefault(); accept() } })
  const list = useMemo(() => (open ?? []).filter((o) => `${o.partner} ${o.number} ${money(o.open)}`.toLowerCase().includes(q.toLowerCase())).sort((a, b) => Math.abs(sign(a) * a.open - tx.amount) - Math.abs(sign(b) * b.open - tx.amount)), [open, q, tx.amount])
  const toggle = (o: Json) => setChosen((c) => {
    const n = { ...c }
    if (o.id in n) { delete n[o.id]; return n }
    // Höchstens so viel zuordnen, wie von der Zahlung übrig ist
    const free = left * sign(o)
    n[o.id] = free > 0 && o.open > 0 ? Math.min(o.open, free) : o.open
    return n
  })
  const isAsset = accounts.find((a) => a.no === acc)
  return (
    <div className="resolve">
      <header><div><h2>{tx.name || tx.purpose}</h2><p>{[date(tx.date), tx.name && tx.purpose].filter(Boolean).join(' · ')}</p>{tx.iban && <small>{iban(tx.iban)}</small>}</div><b className={`num big ${tx.amount < 0 ? 'neg' : 'pos'}`}>{eur(tx.amount)}</b></header>
      <Segmented label="Art der Zuordnung" value={mode} onChange={setMode} options={[['beleg', 'Zu einem Beleg'], ['konto', 'Ohne Beleg buchen']]} />
      {mode === 'beleg' ? <>
        {tx.candidates.map((c: Json, i: number) => (
          <article key={i} className={`candidate ${i === 0 ? 'best' : ''}`}>
            <div><h3>{c.title}</h3><ul>{c.reasons.map((r: string) => <li key={r}>{r}</li>)}</ul></div>
            {c.pending ? <Button onClick={() => go('inbox', { id: c.parts[0].document_id })}>Beleg prüfen</Button> : c.kind === 'ueber' ? <Button onClick={() => setChosen({ [c.parts[0].document_id]: c.parts[0].amount })}>Auswählen</Button>
              : <Button kind={i === 0 ? 'primary' : 'plain'} icon={<Check size={15} />} keys={i === 0 ? '↩' : undefined} busy={busy} onClick={() => assign(c.parts, c.reasons.join(' · '))}>{{ teil: 'Teilzahlung buchen', skonto: 'Mit Skonto buchen' }[c.kind as string] ?? 'Zuordnen'}</Button>}
          </article>
        ))}
        <section className="pick-docs">
          <h3>{best ? 'Oder selbst wählen' : 'Offene Belege'}</h3>
          <span className="search"><Search size={15} /><input value={q} aria-label="Offene Belege durchsuchen" placeholder="Name, Nummer oder Betrag" onChange={(e) => setQ(e.target.value)} /></span>
          {!list.length && <p className="soft">{open?.length ? 'Kein offener Beleg passt zur Suche.' : 'Es gibt keine offenen Belege.'} Lade den Beleg hoch oder buche ohne Beleg.</p>}
          <ul>{list.slice(0, 30).map((o) => (
            <li key={o.id}><label><input type="checkbox" checked={o.id in chosen} onChange={() => toggle(o)} /><span><b>{o.partner}</b> {o.number}<small>{date(o.date)} · {o.direction === 'ausgang' ? 'Forderung' : 'Verbindlichkeit'}</small></span><span className="num">{eur(o.open)}</span></label>
              {o.id in chosen && <div className="part"><span>davon jetzt</span><MoneyInput aria-label={`Betrag für ${o.partner}`} value={chosen[o.id]} onCommit={(v) => setChosen((c) => ({ ...c, [o.id]: v }))} /></div>}</li>
          ))}</ul>
          {Object.keys(chosen).length > 0 && <div className="sumbar">
            <span>{left === 0 ? 'Betrag geht auf' : <>Rest <b className="num">{eur(left)}</b></>}</span>
            {left !== 0 && <AccountPicker value={rest} placeholder="Konto für den Rest" onChange={(a) => setRest(a.no)} />}
            <Button kind="primary" busy={busy} disabled={left !== 0 && !rest} onClick={() => assign(Object.entries(chosen).map(([id, a]) => ({ document_id: +id, amount: a, skonto: 0 })), 'Von Hand zugeordnet', left !== 0 ? { account: rest, tax: 'OHNE', gross: Math.abs(left), text: 'Rest' } : undefined)}>Zuordnen</Button>
          </div>}
        </section>
      </> : (
        <div className="direct">
          {sg ? <ul className="reasons">{sg.reasons.map((r: string) => <li key={r}>{r}</li>)}</ul> : <p className="reasons">Für diese Zahlung habe ich noch keinen Vorschlag. Wähle ein Konto, ich merke es mir für das nächste Mal.</p>}
          <div className="grid2">
            <Field label="Konto">{(id) => <AccountPicker id={id} value={acc} filter={(a) => !istBank(a)} onChange={(a) => { setAcc(a.no); setTax(a.auto || 'OHNE') }} />}</Field>
            <Field label="Steuer">{(id) => <TaxSelect id={id} value={tax} account={acc} side={tx.amount < 0 ? 'in' : 'out'} onChange={setTax} />}</Field>
            <Field wide label="Buchungstext">{(id) => <TextInput id={id} live value={text} placeholder={tx.name || tx.purpose} onCommit={setText} />}</Field>
          </div>
          {taxes.find((t) => t.code === tax)?.kind === 'input' && <p className="notice">Für den Vorsteuerabzug brauchst du eine Rechnung. Lade sie besser hoch und ordne die Zahlung dann zu.</p>}
          {isAsset?.kind === 'aufwand' && tax === 'OHNE' && !sg && <p className="notice">Ohne Beleg fehlt dir später ein Nachweis für diese Ausgabe.</p>}
          <Button kind="primary" icon={<Check size={15} />} keys="↩" busy={busy} disabled={!acc} onClick={book}>Buchen</Button>
        </div>
      )}
    </div>
  )
}

export function Tasks() {
  const { params, go, bump, toast } = useApp()
  const { data, error } = useLoad('tasks')
  const [sel, setSel] = useState<number | null>(params?.id ?? null)
  const { run, busy } = useAction()
  const txs: Json[] = data?.transactions ?? []
  useEffect(() => { if (params?.id) setSel(params.id) }, [params?.id])
  useEffect(() => { if (data && !txs.some((t) => t.id === sel)) setSel(txs[0]?.id ?? null) }, [data, sel, txs])
  const cur = txs.find((t) => t.id === sel)
  const move = (d: number) => { const i = txs.findIndex((t) => t.id === sel); const n = txs[Math.max(0, Math.min(txs.length - 1, i + d))]; if (n) setSel(n.id) }
  useKeys((e) => { if (isTyping(e) && !e.altKey) return; if (e.key === 'ArrowDown' || e.key === 'j') { e.preventDefault(); move(1) } else if (e.key === 'ArrowUp' || e.key === 'k') { e.preventDefault(); move(-1) } })
  // Nur gelernte und klare Fälle, keine Teilzahlungen
  const clear = txs.filter((t) => !t.candidates.length && t.account_suggestion?.confidence >= 80)
  const all = () => run(async () => { for (const t of clear) await call('tx.book', { id: t.id, text: '', splits: t.account_suggestion.positions }); toast(`${plural(clear.length, 'Zahlung', 'Zahlungen')} gebucht.`); bump() })
  if (!data) return <Page title="Aufgaben"><Loading error={error} /></Page>
  const docs: Json[] = data.documents, late: Json[] = data.overdue
  const n = txs.length + docs.length + late.length
  return (
    <Page wide title="Aufgaben" sub={n ? `${plural(n, 'offener Fall', 'offene Fälle')}` : 'Nichts offen'} actions={clear.length > 1 && <Button icon={<CheckCheck size={16} />} busy={busy} onClick={all} title="Bucht alle Zahlungen ohne Beleg, für die ein sicherer Kontovorschlag vorliegt">{clear.length} klare Zahlungen buchen</Button>}>
      {!n ? <Empty icon={<ListChecks size={34} />} title="Alles erledigt">Jede Zahlung ist zugeordnet, jeder Beleg geprüft und keine Rechnung überfällig.</Empty> : (
        <div className="split tasks">
          <div className="queue">
            {txs.length > 0 && <h3>Zahlungen klären</h3>}
            {txs.map((t) => (
              <button key={t.id} type="button" className={sel === t.id ? 'on' : ''} onClick={() => setSel(t.id)}>
                <span className="top"><b>{t.name || t.purpose}</b><span className={`num ${t.amount < 0 ? '' : 'pos'}`}>{eur(t.amount)}</span></span>
                <span className="bot"><span>{date(t.date)}</span>{t.candidates.length ? <Tag tone="green">{t.candidates[0].pending ? 'Beleg im Eingang' : 'Beleg gefunden'}</Tag> : t.account_suggestion ? <Tag tone="blue">Kontovorschlag</Tag> : <Tag tone="amber">Beleg fehlt</Tag>}</span>
              </button>
            ))}
            {docs.length > 0 && <><h3>Belege prüfen</h3><button type="button" onClick={() => go('inbox')}><span className="top"><b>{plural(docs.length, 'Beleg', 'Belege')} im Eingang</b><span>→</span></span></button></>}
            {late.length > 0 && <h3>Überfällig</h3>}
            {late.map((d) => (
              <button key={`d${d.id}`} type="button" onClick={() => (d.invoice_id ? go('invoice', { id: d.invoice_id }) : go('doc', { id: d.id }))}>
                <span className="top"><b>{d.partner}</b><span className="num">{eur(d.open)}</span></span>
                <span className="bot"><span>{d.number}</span><Tag tone="red">{d.days} {d.days === 1 ? 'Tag' : 'Tage'}</Tag>{d.direction === 'ausgang' ? <Tag>Kunde</Tag> : <Tag>Lieferant</Tag>}</span>
              </button>
            ))}
          </div>
          {cur ? <Resolve key={cur.id} tx={cur} onDone={() => { const i = txs.findIndex((t) => t.id === cur.id); setSel(txs[i + 1]?.id ?? txs[i - 1]?.id ?? null) }} /> : <Empty icon={<ListChecks size={30} />} title="Alle Zahlungen sind zugeordnet">Links siehst du, was sonst noch offen ist.</Empty>}
        </div>
      )}
    </Page>
  )
}
