import { CalendarClock, Pause, Play, Plus, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { useAction, useApp, useLoad, vatStatus } from '../app'
import { date, eur, plural, today } from '../fmt'
import { call, type Json } from '../host'
import { Amount, Button, DateInput, Empty, Field, Loading, Modal, Page, rowProps, Select, Tag, TextInput } from '../ui'
import { homeMode, ItemsEditor, modeOptions, modeWechsel, startSatz, sumOf } from './Invoices'

const EVERY: [string, string][] = [['1', 'jeden Monat'], ['2', 'alle 2 Monate'], ['3', 'jedes Quartal'], ['6', 'jedes Halbjahr'], ['12', 'jedes Jahr']]
export const everyText = (n: number) => EVERY.find(([k]) => +k === n)?.[1] ?? `alle ${n} Monate`

function Dialog({ r, onClose }: { r: Json; onClose: () => void }) {
  const { bump, toast, company, go, ask, land } = useApp()
  const { run, busy } = useAction()
  const { data: contacts } = useLoad<Json[]>('contact.list')
  const [f, setF] = useState<Json>(r)
  const set = (x: Json) => setF((o: Json) => ({ ...o, ...x }))
  const save = async () => {
    if (document.querySelector('.modal [aria-invalid=true]')) return toast('Bitte prüfe das rot markierte Feld.', { error: true })
    if (!(await run(() => call('recurring.save', f)))) return
    const made = await run(() => call('recurring.run'))
    bump(); onClose()
    const n = (made?.drafts ?? 0) + (made?.issued ?? 0)
    toast(n ? `Gespeichert. ${plural(n, 'fällige Rechnung', 'fällige Rechnungen')} angelegt.` : `Gespeichert. Die nächste Rechnung entsteht am ${date(f.next_date)}.`, n ? { action: { label: 'Ansehen', run: () => go('invoices') } } : undefined)
  }
  const del = async () => { if (await ask({ title: `„${f.label}“ löschen?`, text: 'Es entstehen keine neuen Rechnungen mehr. Vorhandene bleiben.', ok: 'Löschen', danger: true })) { await run(() => call('recurring.delete', { id: f.id })); bump(); onClose() } }
  return (
    <Modal size="big" title={f.id ? 'Wiederkehrende Rechnung' : 'Neue wiederkehrende Rechnung'} onClose={onClose} foot={<>{f.id && <><Button kind="ghost" icon={<Trash2 size={14} />} onClick={del}>Löschen</Button><i className="grow" /></>}<Button onClick={onClose}>Abbrechen</Button><Button kind="primary" keys="⌘↩" busy={busy} onClick={save}>Speichern</Button></>}>
      <div className="grid2">
        <Field label="Kunde">{(id) => <Select id={id} value={String(f.contact_id ?? '')} onChange={(x) => set({ contact_id: +x || null })} options={[...(f.contact_id ? [] : [['', 'bitte wählen'] as [string, string]]), ...[...(contacts ?? [])].sort((a, b) => b.is_customer - a.is_customer || a.name.localeCompare(b.name)).map((c) => [String(c.id), c.name] as [string, string])]} />}</Field>
        <Field label="Bezeichnung für dich">{(id) => <TextInput id={id} live value={f.label} placeholder="Zum Beispiel Wartung" onCommit={(v) => set({ label: v })} />}</Field>
        <Field label="Wie oft">{(id) => <Select id={id} value={String(f.every)} onChange={(v) => set({ every: +v })} options={EVERY.some(([k]) => +k === f.every) ? EVERY : [...EVERY, [String(f.every), everyText(f.every)]]} />}</Field>
        <Field label="Nächste Rechnung am">{(id) => <DateInput id={id} value={f.next_date} onCommit={(v) => set({ next_date: v })} />}</Field>
        <Field label="Berechnet wird">{(id) => <Select id={id} value={f.arrears ? '1' : ''} onChange={(v) => set({ arrears: !!v })} options={[['', 'im Voraus'], ['1', 'nach Ablauf']]} />}</Field>
        <Field label="Endet am" hint="Leer heißt: läuft weiter.">{(id) => <DateInput id={id} value={f.end_date} onCommit={(v) => set({ end_date: v })} />}</Field>
        <Field wide label={land.worte.steuer}>{(id) => <Select id={id} value={f.tax_mode} onChange={(x) => set({ tax_mode: x, items: modeWechsel(land, f.items, x, f.next_date || today()) })} options={modeOptions(land, vatStatus(company), f.tax_mode)} />}</Field>
        <Field wide label="Einleitung" hint="{MONAT}, {JAHR}, {QUARTAL} und {ZEITRAUM} werden bei jeder Rechnung eingesetzt, auch in den Positionen.">{(id) => <textarea id={id} rows={2} value={f.intro} onChange={(e) => set({ intro: e.target.value })} />}</Field>
      </div>
      <ItemsEditor items={f.items} mode={f.tax_mode} tag={f.next_date || today()} onChange={(items) => set({ items })} sums={sumOf(f.items, f.tax_mode)} />
      <label className="check-line"><input type="checkbox" checked={!!f.auto} onChange={(e) => set({ auto: e.target.checked })} /><span>Rechnung gleich stellen und buchen<small>Sonst liegt sie als Entwurf bereit und du stellst sie selbst. Verschicken musst du sie in beiden Fällen.</small></span></label>
    </Modal>
  )
}

export function Recurring() {
  const { bump, go, company, params, land } = useApp()
  const { run } = useAction()
  const { data, error } = useLoad<Json[]>('recurring.list')
  const home = homeMode(land, vatStatus(company))
  const blank = { label: '', contact_id: null, tax_mode: home, intro: 'wir berechnen für {MONAT} {JAHR}:', outro: '', items: [{ text: '', qty: 1000, unit: 'Monat', price: 0, rate: startSatz(land, home, today()) }], every: 1, next_date: today(), end_date: '', arrears: false, auto: false }
  const [edit, setEdit] = useState<Json | null>(params?.new ? blank : null)
  const live = (data ?? []).filter((r) => r.active && !r.done)
  const month = Math.round(live.reduce((s, r) => s + r.gross / r.every, 0))
  return (
    <Page title="Wiederkehrende Rechnungen" sub={live.length ? `${eur(month)} im Monatsschnitt` : undefined} actions={<><Button onClick={() => go('invoices')}>Alle Rechnungen</Button><Button kind="primary" icon={<Plus size={15} />} onClick={() => setEdit(blank)}>Neue Vorlage</Button></>}>
      {edit && <Dialog r={edit} onClose={() => setEdit(null)} />}
      {!data ? <Loading error={error} /> : !data.length ? <Empty icon={<CalendarClock size={30} />} title="Noch keine Vorlage" action={<Button kind="primary" onClick={() => setEdit(blank)}>Vorlage anlegen</Button>}>Für Wartung, Miete, Abos oder feste Pauschalen. Zum Termin entsteht die Rechnung von selbst, solange die App offen ist. Verpasste Termine holt sie beim nächsten Start nach.</Empty> : (
        <table className="list"><thead><tr><th>Bezeichnung</th><th>Kunde</th><th>Rhythmus</th><th>Nächste Rechnung</th><th className="r">Betrag</th><th className="r">Bisher</th><th /></tr></thead>
          <tbody>{data.map((r) => <tr key={r.id} className={r.active && !r.done ? '' : 'off'} {...rowProps(() => setEdit(r))}>
            <td><b>{r.label}</b>{r.auto ? <Tag tone="blue">stellt selbst</Tag> : null}{r.last_error && <small className="neg">{r.last_error}</small>}</td><td>{r.customer}</td><td>{everyText(r.every)}</td><td className="num">{r.done ? 'beendet' : r.active ? date(r.next_date) : 'angehalten'}</td><td className="r"><Amount c={r.gross} /></td><td className="r num">{r.made || ''}</td>
            <td className="r">{!r.done && <Button kind="ghost" icon={r.active ? <Pause size={14} /> : <Play size={14} />} onClick={(e) => { e.stopPropagation(); run(() => call('recurring.active', { id: r.id, active: !r.active }).then(bump)) }}>{r.active ? 'Anhalten' : 'Fortsetzen'}</Button>}</td></tr>)}</tbody></table>
      )}
    </Page>
  )
}
