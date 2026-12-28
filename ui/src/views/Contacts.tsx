import { FileText, ReceiptText, UserPlus, Users } from 'lucide-react'
import { useState } from 'react'
import { useAction, useApp, useLoad } from '../app'
import { eur } from '../fmt'
import { call, type Json } from '../host'
import { Button, Empty, Field, Loading, Modal, Page, rowProps, SearchInput, Segmented, Tag, TextInput } from '../ui'

const EMPTY = { name: '', is_customer: true, is_supplier: false, street: '', zip: '', city: '', vat_id: '', iban: '', email: '', phone: '', note: '', payment_days: null, buyer_ref: '' }

export function ContactDialog({ contact, onClose, onSaved }: { contact?: Json; onClose: () => void; onSaved?: (id: number) => void }) {
  const { bump, toast, go, land, laender, kann } = useApp()
  const { run, busy } = useAction()
  const [f, setF] = useState<Json>({ ...EMPTY, country: land.id, ...contact })
  const set = (k: string) => (v: unknown) => setF((o: Json) => ({ ...o, [k]: v }))
  const save = async () => { const r = await run(() => call('contact.save', f)); if (r) { bump(); toast('Kontakt gespeichert.'); onSaved?.(r.id); onClose() } }
  const text = (k: string, label: string, wide = false, hint?: string) => <Field label={label} wide={wide} hint={hint}>{(id) => <TextInput id={id} live value={f[k] ?? ''} onCommit={set(k)} />}</Field>
  return (
    <Modal title={contact?.id ? 'Kontakt bearbeiten' : 'Neuer Kontakt'} onClose={onClose} foot={<>
      {contact?.id && <><Button kind="ghost" icon={<FileText size={14} />} onClick={() => { onClose(); go('docs', { contact_id: contact.id, contact: contact.name }) }}>Belege</Button><i className="grow" /></>}
      <Button onClick={onClose}>Abbrechen</Button><Button kind="primary" keys="⌘↩" busy={busy} onClick={save}>Speichern</Button></>}>
      <div className="grid2">
        {text('name', 'Name', true)}
        <div className="field wide checks-row"><label><input type="checkbox" checked={!!f.is_customer} onChange={(e) => set('is_customer')(e.target.checked)} /> Kunde</label><label><input type="checkbox" checked={!!f.is_supplier} onChange={(e) => set('is_supplier')(e.target.checked)} /> Lieferant</label></div>
        {text('street', 'Straße und Hausnummer', true)}{text('zip', 'PLZ')}{text('city', 'Ort')}
        {text('country', 'Land', false, `Kürzel wie ${laender.slice(0, 2).map((l) => l.id).join(' oder ')}`)}{text('vat_id', land.worte.uid)}
        {text('email', 'E-Mail')}{text('phone', 'Telefon')}{text('iban', 'IBAN', true)}
        <Field label="Zahlungsziel in Tagen" hint="Leer heißt: wie in der Firma eingestellt.">{(id) => <TextInput id={id} live inputMode="numeric" value={f.payment_days == null ? '' : String(f.payment_days)} onCommit={(v) => set('payment_days')(/^\d+$/.test(v) ? +v : null)} />}</Field>
        {kann('xrechnung') && text('buyer_ref', 'Käuferreferenz', false, 'Bei Behörden die Leitweg-ID, für E-Rechnungen.')}{text('note', 'Notiz', true)}
      </div>
    </Modal>
  )
}

export function Contacts() {
  const { params, go, land, kann } = useApp()
  const [q, setQ] = useState('')
  const [kind, setKind] = useState('')
  const [edit, setEdit] = useState<number | 'new' | null>(params?.id ?? (params?.new ? 'new' : null))
  const { data, error } = useLoad<Json[]>('contact.list', { q })
  const list = (data ?? []).filter((k) => !kind || k[kind])
  const cur = typeof edit === 'number' ? data?.find((k) => k.id === edit) : undefined
  return (
    <Page title="Kontakte" actions={<Button kind="primary" icon={<UserPlus size={15} />} onClick={() => setEdit('new')}>Neuer Kontakt</Button>}>
      {edit === 'new' && <ContactDialog onClose={() => setEdit(null)} />}
      {cur && <ContactDialog key={cur.id} contact={cur} onClose={() => setEdit(null)} />}
      <div className="filters"><SearchInput value={q} onChange={setQ} placeholder={`Name, Ort, E-Mail oder ${land.worte.uid}`} /><Segmented label="Art" value={kind} onChange={setKind} options={[['', 'Alle'], ['is_customer', 'Kunden'], ['is_supplier', 'Lieferanten']]} /></div>
      {!data ? <Loading error={error} /> : !list.length ? <Empty icon={<Users size={30} />} title={q || kind ? 'Kein Kontakt gefunden' : 'Noch keine Kontakte'}>Lieferanten lege ich beim Buchen eines Belegs automatisch an.</Empty> : (
        <table className="list"><thead><tr><th>Name</th><th>Art</th><th>Ort</th><th>E-Mail</th><th className="r">Belege</th><th className="r">Einnahmen</th><th className="r">Ausgaben</th><th /></tr></thead>
          <tbody>{list.map((k) => <tr key={k.id} {...rowProps(() => setEdit(k.id))}>
            <td><b>{k.name}</b></td><td>{k.is_customer ? <Tag tone="green">Kunde</Tag> : null}{k.is_supplier ? <Tag tone="blue">Lieferant</Tag> : null}</td><td>{k.city}</td><td className="soft">{k.email}</td><td className="r num">{k.docs}</td><td className="r num">{k.earned ? eur(k.earned) : ''}</td><td className="r num">{k.spent ? eur(k.spent) : ''}</td>
            <td className="r">{k.is_customer && kann('rechnungen') ? <Button kind="ghost" icon={<ReceiptText size={14} />} onClick={(e) => { e.stopPropagation(); go('invoice', { kind: 'rechnung', contact_id: k.id }) }}>Rechnung</Button> : null}</td></tr>)}</tbody></table>
      )}
    </Page>
  )
}
