import { ArrowLeft, ArrowRight, BookOpenText, Check, CircleAlert, CircleCheck, FileUp, FolderOpen, ReceiptText, Scale, Sparkles, Undo2, Users } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { errText, useAction, useApp, useLoad, type Account } from '../app'
import { date, dateTime, eur, money, plural, satz } from '../fmt'
import { call, reveal, SHOW_FILE, toB64, type Json } from '../host'
import { AccountPicker, Button, DateInput, Empty, Field, Loading, Page, Segmented, Select, Tag, Unchecked } from '../ui'
import { SpaltenKnopf } from './Ki'

/** Leer heißt: Die App erkennt an den Überschriften, was in der Datei steckt */
type Kind = '' | 'kontakte' | 'posten' | 'buchungen' | 'anfangsbestaende'
const KINDS: [Kind, string, string, typeof Users][] = [
  ['', 'Selbst erkennen', 'Ich sehe an den Überschriften, was in der Datei steckt', Sparkles],
  ['kontakte', 'Kontakte', 'Kunden und Lieferanten mit Anschrift, IBAN und Zahlungsziel', Users],
  ['anfangsbestaende', 'Anfangsbestände', 'Salden deiner Konten zum Jahreswechsel, aus der Summen- und Saldenliste', Scale],
  ['posten', 'Offene Posten', 'Rechnungen, die noch nicht bezahlt sind', ReceiptText],
  ['buchungen', 'Buchungen', 'Einzelne Buchungen aus einer Tabelle', BookOpenText],
]
/** Zusatz, wo das Land DATEV-Dateien kennt */
const DATEV: Partial<Record<Kind, string>> = { kontakte: ', auch als DATEV-Stammdaten', buchungen: ' oder einem DATEV-Buchungsstapel' }
interface Source { name: string; b64: string; kind?: Kind }
/** Ein ZIP zerlegt der Rechenkern in seine Tabellen. Auch XLSX ist im Kern ein ZIP und bleibt ganz. */
const packed = (f: Source) => /\.zip$/i.test(f.name) || (f.b64.startsWith('UEsD') && !/\.xlsx$/i.test(f.name))
const ORDER: Kind[] = ['kontakte', 'anfangsbestaende', 'posten', 'buchungen', '']
const STEPS = ['Datei wählen', 'Spalten zuordnen', 'Prüfen', 'Fertig']
const LEVEL: Record<string, [string, 'red' | 'amber' | 'grey']> = { fehler: ['Fehler', 'red'], doppelt: ['schon da', 'grey'], hinweis: ['Hinweis', 'amber'] }

/** Umstieg von einem anderen Programm: Datei, Spalten, Prüfung, Übernahme. Die Vorschau bucht im Rechenkern zur Probe, deshalb zeigt sie genau das spätere Ergebnis. */
export function Umstieg() {
  const { bump, toast, go, ask, company, params, land, kann } = useApp()
  const { run, busy } = useAction()
  const [step, setStep] = useState(0)
  const [kind, setKind] = useState<Kind>(params?.kind ?? '')
  const [file, setFile] = useState<Source | null>(null)
  const [queue, setQueue] = useState<Source[]>([])
  const [skipped, setSkipped] = useState<string[]>([])
  const [o, setO] = useState<Json>({ direction: 'ausgang', count: 'zahlung', accounts: {}, skip: false, date: `${new Date().getFullYear() - 1}-12-31` })
  const [pv, setPv] = useState<Json>(null)
  const [done, setDone] = useState<Json>(null)
  const [error, setError] = useState('')
  const [reading, setReading] = useState(false)
  const input = useRef<HTMLInputElement>(null)
  const seq = useRef(0)

  /** Liest die Datei mit den aktuellen Angaben neu. Eine überholte Antwort zählt nicht mehr. */
  const look = useCallback(async (f: Source, k: Kind, x: Json): Promise<Json | null> => {
    const my = ++seq.current
    setReading(true)
    try {
      const v = await call('umstieg.preview', { ...x, kind: k, name: f.name, b64: f.b64 })
      if (my !== seq.current) return null
      setPv(v); setKind(v.kind); setO((x: Json) => ({ ...x, sheet: v.sheet })); setError('')
      return v
    } catch (e) {
      if (my === seq.current) setError(errText(e))
      return null
    } finally { if (my === seq.current) setReading(false) }
  }, [])
  const change = (x: Json) => { const n = { ...o, ...x }; setO(n); if (file) look(file, kind, n) }
  /** Öffnet eine Datei. Zuordnung und Konten gehören zur vorigen und fallen weg. */
  const show = async (f: Source, k: Kind, labels: Json = o.labels) => {
    setPv(null); setError(''); setDone(null); setStep(0)
    const x = { ...o, labels, mapping: undefined, accounts: {}, skip: false, sheet: '' }
    setO(x); setFile(f)
    const v = await look(f, k, x)
    if (v) setStep(v.fields.length ? 1 : 2)
  }
  const load = async (list: File[]) => {
    setReading(true); setError(''); setFile(null); setQueue([]); setSkipped([])
    try {
      const given: Source[] = []
      for (const f of list) given.push({ name: f.name, b64: await toB64(f) })
      if (given.length === 1 && !packed(given[0])) return await show(given[0], kind, {})
      // Mehrere Dateien oder ein ZIP: erst ansehen, dann in der Reihenfolge, in der sie aufeinander aufbauen
      const all: Source[] = [], left: string[] = []
      let labels: Json = {}
      for (const f of given) {
        const v = await call('umstieg.recognize', { name: f.name, b64: f.b64 }).catch((e) => { throw new Error(`${f.name}: ${errText(e)}`) })
        all.push(...v.files.map((x: Source) => ({ ...x, b64: x.b64 || f.b64 })))
        left.push(...v.skipped); labels = { ...labels, ...v.labels }
      }
      if (!all.length) throw new Error('Darin stehen nur Kontenbeschriftungen. Zieh sie zusammen mit dem Buchungsstapel ins Fenster, dann bekommen neue Konten daraus ihren Namen.')
      all.sort((a, b) => ORDER.indexOf(a.kind!) - ORDER.indexOf(b.kind!))
      setQueue(all.slice(1)); setSkipped(left); setKind(all[0].kind!)
      await show(all[0], all[0].kind!, labels)
    } catch (e) { setError(errText(e)) } finally { setReading(false) }
  }
  const forward = () => { const [f, ...rest] = queue; setQueue(rest); setKind(f.kind!); return show(f, f.kind!) }
  const latest = useRef(load)
  latest.current = load
  useEffect(() => { const h = (e: Event) => latest.current((e as CustomEvent).detail); window.addEventListener('bp-umstieg', h); return () => window.removeEventListener('bp-umstieg', h) }, [])

  // Eine Tabelle, die schon ausgewählt ist, zum Beispiel aus einem Vorschlag
  const given = useRef<File[] | undefined>(params?.files)
  useEffect(() => { const l = given.current; given.current = undefined; if (l?.length) latest.current(l) }, [])

  const restart = () => { seq.current++; setQueue([]); setSkipped([]); setKind(''); setReading(false); setStep(0); setFile(null); setPv(null); setDone(null); setError(''); setO((x: Json) => ({ ...x, mapping: undefined, accounts: {}, labels: {}, skip: false, sheet: '' })) }
  const take = async () => {
    const r = await run(() => call('umstieg.import', { ...o, kind, name: file!.name, b64: file!.b64 }))
    if (r) { setDone(r); setStep(3); bump(); toast(`${plural(r.count, 'Zeile', 'Zeilen')} übernommen.`) }
  }

  const missing = !!pv?.blocked?.startsWith('Ordne noch zu')
  const free = pv && !pv.blocked && (!pv.errors || o.skip)
  const names = (l: Source[]) => l.map((f) => `„${f.name}“${f.kind ? ` (${KINDS.find((k) => k[0] === f.kind)![1]})` : ''}`).join(', ')
  const sample = pv && <div className="scroll-x"><table className="list compact"><thead><tr>{pv.sample_head.map((h: string) => <th key={h}>{h}</th>)}</tr></thead><tbody>{pv.sample.slice(0, 12).map((s: Json, i: number) => <tr key={i} className="static">{s.cells.map((c: Json, n: number) => <td key={n} className={typeof c === 'number' ? 'num' : ''}>{typeof c === 'number' ? (c ? money(c) : '') : c}</td>)}</tr>)}</tbody></table></div>

  return (
    <Page title="Umstieg" sub="Daten aus deinem bisherigen Programm übernehmen" actions={step > 0 && step < 3 ? <Button onClick={() => restart()}>Von vorn beginnen</Button> : undefined}>
      <ol className="steps" aria-label="Schritte">{STEPS.map((s, i) => <li key={s} className={i === step ? 'on' : i < step ? 'ok' : ''} aria-current={i === step ? 'step' : undefined}><b>{i < step ? <Check size={13} aria-label="erledigt" /> : i + 1}</b>{s}</li>)}</ol>
      <input ref={input} type="file" hidden multiple accept=".csv,.txt,.xlsx,.zip" onChange={(e) => { const f = [...(e.target.files ?? [])]; if (f.length) load(f); e.target.value = '' }} />

      {step === 0 && <div className="takeover">
        <section className="card"><h2>Dateien aus deinem alten Programm</h2>
          <div className="dropzone small"><Empty icon={<FileUp size={28} />} title={kann('datev') ? 'CSV, Excel, DATEV oder ZIP' : 'CSV, Excel oder ZIP'} action={<Button kind="primary" busy={reading} onClick={() => input.current?.click()}>Dateien wählen</Button>}>Suche im alten Programm nach „Export“. Du kannst mehrere Dateien auf einmal hierher ziehen, ein ZIP öffne ich selbst.</Empty></div>
          {error && <p className="notice bad" role="alert"><CircleAlert size={15} />{file ? `${file.name}: ` : ''}{error}</p>}
          {queue.length > 0 && <div className="row"><Button onClick={forward}>Diese Datei auslassen</Button><small>Danach {names(queue)}</small></div>}
          <p className="soft">Bis zum letzten Schritt ändert sich nichts an deiner Buchhaltung.</p></section>
        <section className="card"><h2>Was steckt darin?</h2>
          <div className="pick" role="group" aria-label="Was steckt darin?">{KINDS.map(([k, l, d, Icon]) => <button key={k} type="button" aria-pressed={kind === k} className={`choice ${kind === k ? 'on' : ''}`} onClick={() => { setKind(k); if (file && error) show(file, k); else setError('') }}><Icon size={18} /><span><b>{l}</b><small>{d}{kann('datev') && DATEV[k]}</small></span></button>)}</div>
          {kind === 'buchungen' && kann('datev') && <Unchecked id="datev" />}
          <p className="soft">Zum Jahreswechsel reichen Kontakte, Anfangsbestände und offene Posten. Übernimmst du stattdessen alle Buchungen des Jahres, stecken die offenen Rechnungen schon darin.</p></section>
      </div>}

      {(step === 1 || step === 2) && pv && <div className="takeover one">
        <section className="card file-line"><b>{file?.name}</b><Tag>{pv.format}</Tag><span className="soft">{plural(pv.total, 'Zeile', 'Zeilen')}</span>
          {pv.format !== 'DATEV' && <Field label="Enthält">{(id) => <Select id={id} value={kind} onChange={(v) => { setKind(v as Kind); setStep(1); const n = { ...o, mapping: undefined, accounts: {}, skip: false }; setO(n); look(file!, v as Kind, n) }} options={KINDS.filter((k) => k[0]).map((k) => [k[0], k[1]])} />}</Field>}
          {pv.sheets.length > 1 && <Field label="Tabellenblatt">{(id) => <Select id={id} value={pv.sheet} onChange={(v) => change({ sheet: v, mapping: undefined })} options={pv.sheets.map((s: string) => [s, s])} />}</Field>}
          {pv.about && <small>„{pv.about.title}“{pv.about.from && ` vom ${date(pv.about.from)} bis ${date(pv.about.to)}`}, Berater {pv.about.berater || 'ohne'}, Mandant {pv.about.mandant || 'ohne'}{pv.about.chart && `, ${pv.about.chart}`}</small>}
          {queue.length > 0 && <small>Danach {names(queue)}</small>}{skipped.length > 0 && <small>Keine Tabelle, bleibt liegen: {skipped.slice(0, 5).join(', ')}{skipped.length > 5 && ` und ${skipped.length - 5} weitere`}</small>}</section>

        {step === 1 && <section className="card"><header className="card-head"><h2>Welche Spalte enthält was?</h2><SpaltenKnopf felder={pv.fields} kopf={pv.header} zeilen={pv.rows} onResult={(m) => change({ mapping: { ...pv.mapping, ...m } })} /></header>
          <p className="soft">Ich habe die Überschriften schon zugeordnet, soweit ich sie erkannt habe. Darunter steht je Feld ein Wert aus deiner Datei.</p>
          <div className="columns">{pv.fields.map(([k, l]: [string, string]) => { const i = pv.mapping[k]; return <Field key={k} label={l} hint={i == null ? undefined : `Beispiel: ${pv.rows.map((r: string[]) => r[i]).find(Boolean) ?? 'leer'}`}>{(id) => <Select id={id} value={i == null ? '' : String(i)} onChange={(v) => change({ mapping: { ...pv.mapping, [k]: v === '' ? null : +v } })} options={[['', 'nicht in der Datei'], ...pv.header.map((h: string, n: number) => [String(n), h || `Spalte ${n + 1}`] as [string, string])]} />}</Field> })}</div>
          {missing && <p className="notice" role="status"><CircleAlert size={15} />{pv.blocked}</p>}
        </section>}

        {step === 2 && <>
          {kind === 'posten' && <section className="card"><h2>Wie sollen die Posten zählen?</h2><div className="grid2">
            <Field wide label="Wofür zählen die Beträge?" hint={o.count === 'vortrag' ? 'Umsatz und Steuer stehen schon in der alten Buchhaltung. Hier verfolge ich nur noch die Zahlung.' : `Umsatz und Steuer zählen, sobald die Zahlung kommt. So brauchst du es für die ${land.worte.ergebnis} und wenn die Steuer erst mit der Zahlung fällig wird.`}>{() => <Segmented label="Wofür zählen die Beträge?" value={o.count} onChange={(v) => change({ count: v })} options={[['zahlung', 'Zählen mit der Zahlung'], ['vortrag', 'Schon im alten Programm gezählt']]} />}</Field>
            {pv.mapping.role == null && <Field label="In der Datei stehen">{(id) => <Select id={id} value={o.direction} onChange={(v) => change({ direction: v })} options={[['ausgang', 'Rechnungen an Kunden'], ['eingang', 'Rechnungen von Lieferanten']]} />}</Field>}
            {pv.mapping.tax == null && <Field label="Steuersatz der Rechnungen">{(id) => <Select id={id} value={o.rate == null ? '' : String(o.rate)} onChange={(v) => change({ rate: v === '' ? null : +v })} options={[['', 'wie in der Firma üblich'], ...land.saetze.map((s) => [String(s), `${satz(s)} %`] as [string, string]), ['0', `ohne ${land.worte.steuer}`]]} />}</Field>}
            {o.count === 'zahlung' && <><Field label="Erlöskonto" hint="Leer lassen für das übliche Konto.">{(id) => <AccountPicker id={id} value={o.income ?? ''} filter={(a) => a.kind === 'ertrag'} placeholder="übliches Erlöskonto" onChange={(a: Account) => change({ income: a.no })} />}</Field>
              <Field label="Aufwandskonto" hint="Leer lassen für das übliche Konto.">{(id) => <AccountPicker id={id} value={o.expense ?? ''} filter={(a) => a.kind === 'aufwand'} placeholder="übliches Aufwandskonto" onChange={(a: Account) => change({ expense: a.no })} />}</Field></>}
          </div></section>}
          {kind === 'kontakte' && pv.ask_role && <section className="card"><h2>Kunden oder Lieferanten?</h2><div className="grid2"><Field label="In der Datei stehen" hint="Die Datei sagt es nicht. Fünfstellige Nummern ordne ich trotzdem selbst zu, Kunden beginnen mit 1 bis 6, Lieferanten mit 7 bis 9.">{(id) => <Select id={id} value={o.direction} onChange={(v) => change({ direction: v })} options={[['ausgang', 'Kunden'], ['eingang', 'Lieferanten'], ['beide', 'Beides']]} />}</Field></div></section>}
          {kind === 'anfangsbestaende' && <section className="card"><h2>Stichtag</h2><div className="grid2"><Field label="Salden am Ende dieses Tages" hint="Meist der 31. Dezember des Vorjahres.">{(id) => <DateInput id={id} value={o.date} onCommit={(v) => { if (v) change({ date: v }) }} />}</Field></div></section>}

          <section className="card" aria-busy={reading}><h2>Ergebnis der Prüfung</h2>
            <div className="verdict"><div><b className="num">{pv.count}</b><small>bereit</small></div><div className={pv.errors ? 'bad' : ''}><b className="num">{pv.errors}</b><small>mit Fehler</small></div><div><b className="num">{pv.duplicates}</b><small>schon da</small></div>
              {kind !== 'kontakte' && kind !== 'posten' && <div className={pv.debit === pv.credit ? 'good' : 'bad'}><b>{pv.debit === pv.credit ? <><CircleCheck size={16} />Soll gleich Haben</> : <><CircleAlert size={16} />Differenz {eur(Math.abs(pv.debit - pv.credit))}</>}</b><small>Soll {eur(pv.debit)}, Haben {eur(pv.credit)}</small></div>}
              {kind === 'posten' && <div><b className="num">{eur(pv.debit)}</b><small>schulden dir Kunden, du schuldest {eur(pv.credit)}</small></div>}</div>
            {pv.blocked && <p className="notice bad" role="alert"><CircleAlert size={15} />{pv.blocked}</p>}
            {pv.issues.length > 0 && <div className="issues" tabIndex={0} role="region" aria-label="Auffällige Zeilen"><table className="list compact"><thead><tr><th>Zeile</th><th>Art</th><th>Was aufgefallen ist</th></tr></thead><tbody>{pv.issues.map((i: Json, n: number) => <tr key={n} className="static"><td className="num">{i.line || ''}</td><td><Tag tone={LEVEL[i.level][1]}>{LEVEL[i.level][0]}</Tag></td><td>{i.text}</td></tr>)}</tbody></table></div>}
            {pv.more_issues > 0 && <p className="soft">und {pv.more_issues} weitere</p>}
            {pv.errors > 0 && !pv.blocked && <label className="check-line"><input type="checkbox" checked={o.skip} onChange={(e) => setO((x: Json) => ({ ...x, skip: e.target.checked }))} /><span>{plural(pv.errors, 'fehlerhafte Zeile', 'fehlerhafte Zeilen')} auslassen<small>Besser ist es, sie im alten Programm zu korrigieren und die Datei neu zu exportieren.</small></span></label>}
          </section>

          {pv.accounts.length > 0 && <section className="card"><h2>{plural(pv.accounts.length, 'neues Konto', 'neue Konten')}</h2><p className="soft">Diese Nummern gibt es hier noch nicht. Ich lege sie an, das Vorbild bestimmt ihren Platz in {land.worte.ergebnis} und BWA. Bitte prüfe es.</p>
            <table className="list compact"><thead><tr><th>Konto</th><th>Bezeichnung</th><th>Verhält sich wie</th><th>Steuer</th><th className="r">Zeilen</th></tr></thead><tbody>{pv.accounts.map((a: Json) => { const set = (x: Json) => change({ accounts: { ...o.accounts, [a.no]: { name: a.name, like: a.like, auto: a.auto, ...o.accounts[a.no], ...x } } }); return <tr key={a.no} className="static"><td className="num"><b>{a.no}</b></td><td>{a.name}</td><td><AccountPicker aria-label={`Vorbild für Konto ${a.no}`} value={a.like} onChange={(x) => set({ like: x.no })} /></td><td><label className="inline-check"><input type="checkbox" checked={a.auto} onChange={(e) => set({ auto: e.target.checked })} />wie beim Vorbild</label></td><td className="r num">{a.count}</td></tr> })}</tbody></table></section>}

          {pv.sample.length > 0 && <section className="card"><h2>So kommt es an</h2>{sample}{pv.count > 12 && <p className="soft">und {pv.count - 12} weitere</p>}</section>}
          {pv.format === 'DATEV' && kind === 'buchungen' && <Unchecked id="datev" />}
        </>}
        {error && <p className="notice bad" role="alert"><CircleAlert size={15} />{error}</p>}
        <footer className="takeover-foot"><Button icon={<ArrowLeft size={15} />} onClick={() => (step === 2 && pv.fields.length ? setStep(1) : restart())}>Zurück</Button><span className="soft">{step === 2 ? 'Vorher lege ich eine Sicherung an. Du kannst alles zurücknehmen, solange nichts davon festgeschrieben ist.' : ''}</span>
          {step === 1 ? <Button kind="primary" icon={<ArrowRight size={15} />} busy={reading} disabled={missing || !!error} onClick={() => setStep(2)}>Weiter zur Prüfung</Button> : <Button kind="primary" icon={<Check size={15} />} busy={busy || reading} disabled={!free || !!error} onClick={take}>{plural(pv.count, 'Zeile', 'Zeilen')} übernehmen</Button>}</footer>
      </div>}

      {step === 3 && done && <section className="card takeover-done"><CircleCheck size={30} /><h2>{done.title} übernommen</h2>
        <p>{plural(done.count, 'Zeile ist', 'Zeilen sind')} jetzt in {company.name}.{done.errors > 0 && ` ${plural(done.errors, 'Zeile habe', 'Zeilen habe')} ich ausgelassen.`}{done.matched > 0 && ` ${plural(done.matched, 'Zahlung passte', 'Zahlungen passten')} zu den neuen Posten und ${done.matched === 1 ? 'ist' : 'sind'} zugeordnet.`}</p>
        {done.backup && <p className="soft">Der Stand davor ist gesichert: <span className="mono">{done.backup.split(/[\\/]/).pop()}</span></p>}
        {queue.length > 0 && <p>Als Nächstes {names(queue)}.</p>}
        <div className="row">{queue.length > 0 && <Button kind="primary" icon={<ArrowRight size={15} />} busy={reading} onClick={forward}>Weiter zur nächsten Datei</Button>}<Button kind={queue.length ? undefined : 'primary'} onClick={() => go(kind === 'kontakte' ? 'contacts' : kind === 'posten' ? 'reports' : kind === 'buchungen' ? 'journal' : 'reports', kind === 'posten' ? { id: 'op' } : kind === 'anfangsbestaende' ? { id: 'susa' } : {})}>Ansehen</Button>{!queue.length && <Button onClick={() => restart()}>Weitere Datei übernehmen</Button>}{done.backup && <Button kind="ghost" icon={<FolderOpen size={15} />} onClick={() => run(() => reveal(done.backup))}>{SHOW_FILE}</Button>}</div></section>}

      <Past ask={ask} />
    </Page>
  )
}

/** Bisherige Importe mit Rücknahme */
function Past({ ask }: { ask: ReturnType<typeof useApp>['ask'] }) {
  const { bump, toast } = useApp()
  const { run, busy } = useAction()
  const { data, error } = useLoad<Json[]>('umstieg.list')
  const undo = async (t: Json) => {
    const pays = t.payments ? ` ${plural(t.payments, 'Zahlung wird', 'Zahlungen werden')} dabei gelöst und ${t.payments === 1 ? 'liegt' : 'liegen'} danach wieder bei den Aufgaben.` : ''
    if (!(await ask({ title: 'Import rückgängig machen?', text: `${plural(t.count, 'Zeile', 'Zeilen')} aus „${t.name}“ ${t.count === 1 ? 'verschwindet' : 'verschwinden'} wieder.${pays}`, ok: 'Rückgängig machen', danger: true }))) return
    const r = await run(() => call('umstieg.undo', { id: t.id }))
    if (r) { bump(); toast(r.kept.length ? `Zurückgenommen. Geblieben ist, was du inzwischen anderswo verwendest: ${r.kept.slice(0, 3).join(', ')}${r.kept.length > 3 ? ` und ${r.kept.length - 3} weitere` : ''}.` : 'Import vollständig zurückgenommen.') }
  }
  if (!data) return error ? <Loading error={error} /> : null
  if (!data.length) return null
  return <section className="gap past"><h3>Bisherige Importe</h3><table className="list"><thead><tr><th>Wann</th><th>Was</th><th>Datei</th><th className="r">Zeilen</th><th /></tr></thead><tbody>{data.map((t) => <tr key={t.id} className={`static ${t.undone ? 'off' : ''}`}><td className="num">{dateTime(t.created)}</td><td><b>{t.title}</b></td><td className="soft">{t.name} <Tag>{t.format}</Tag></td><td className="r num">{t.count}</td>
    <td className="r">{t.undone ? <span className="soft">zurückgenommen am {date(t.undone)}</span> : t.stuck ? <span className="soft">{t.stuck}</span> : <Button kind="ghost" icon={<Undo2 size={14} />} busy={busy} onClick={() => undo(t)}>Rückgängig machen</Button>}</td></tr>)}</tbody></table></section>
}
