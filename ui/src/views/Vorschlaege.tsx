// Vorschläge des AI-Anbieters und der eigenen AI-App. Hier entscheidet der Mensch, vorher ändert sich in der Buchhaltung nichts.
import { Check, FileText, Sparkles, Table2, Undo2, X } from 'lucide-react'
import { useEffect, useState } from 'react'
import { useAction, useApp, useLoad } from '../app'
import { date, dateTime, eur, plural } from '../fmt'
import { call, type Json } from '../host'
import { Button, Empty, Loading, Page, Segmented, Tag } from '../ui'

const ART: Record<string, string> = { kontoauszug: 'Kontoauszug', buchungen: 'Buchungen', kontakte: 'Kontakte', posten: 'Offene Posten', anfangsbestaende: 'Anfangsbestände' }
const title = (v: Json) => (v.kind === 'beleg' ? v.document?.partner || 'Beleg ohne Namen' : v.kind === 'tabelle' ? v.payload.name : v.payload.text)

/** Was passieren würde, in den Worten der App. Texte der AI stehen nur als Zitat daneben. */
function What({ v }: { v: Json }) {
  const { taxes } = useApp()
  const tax = (c: string) => taxes.find((t) => t.code === c)?.short ?? c
  if (v.kind === 'tabelle') return <>Tabelle ({ART[v.payload.art]}), {Math.max(1, Math.round(v.payload.size / 1000))} KB</>
  if (v.kind === 'buchung') return <>{v.payload.soll} {v.payload.soll_name} an {v.payload.haben} {v.payload.haben_name}{v.payload.tax && v.payload.tax !== 'OHNE' && `, ${tax(v.payload.tax)}`}</>
  return <>{v.payload.positions.map((p: Json, i: number) => <div key={i}>{p.account} {p.name}, {tax(p.tax)}{v.payload.positions.length > 1 && <span className="num"> {eur(p.gross)}</span>}</div>)}</>
}

export function Vorschlaege() {
  const { bump, toast, go, openImport } = useApp()
  const { run, busy } = useAction()
  const [open, setOpen] = useState(true)
  const { data, error } = useLoad<Json[]>('vorschlag.list', { open })
  const [off, setOff] = useState<number[]>([])
  const [why, setWhy] = useState<Record<number, string>>({})
  useEffect(() => { setOff([]); setWhy({}) }, [open])
  const shown = data?.every((v) => (v.status === 'offen') === open) ? data : null
  // Tabellen öffnest du einzeln, sie gehören nicht zur Auswahl
  const can = shown?.filter((v) => v.kind !== 'tabelle') ?? []
  const on = can.filter((v) => !off.includes(v.id))

  const back = (ids: number[]) => run(async () => {
    const r = await call('vorschlag.zurueck', { ids })
    bump()
    toast(r.skipped.length ? `${r.skipped[0].name}: ${r.skipped[0].reason}` : `${plural(r.done.length, 'Vorschlag wartet', 'Vorschläge warten')} wieder auf dich.`, { error: !!r.skipped.length })
  })
  const act = (how: 'annehmen' | 'ablehnen', ids: number[]) => run(async () => {
    const r = await call(`vorschlag.${how}`, { ids })
    setWhy(Object.fromEntries(r.skipped.map((x: Json) => [x.id, x.reason])))
    bump()
    const n = r.done.length, word = how === 'annehmen' ? 'gebucht' : 'abgelehnt'
    if (n) toast(`${plural(n, 'Vorschlag', 'Vorschläge')} ${word}.${r.skipped.length ? ` ${plural(r.skipped.length, 'Vorschlag bleibt', 'Vorschläge bleiben')} offen, der Grund steht dabei.` : ''}`, { action: { label: 'Rückgängig', run: () => back(r.done) } })
    else if (r.skipped.length) toast(r.skipped.length === 1 ? r.skipped[0].reason : 'Diese Vorschläge ließen sich nicht buchen. Der Grund steht jeweils dabei.', { error: true })
  })
  const check = (v: Json) => run(async () => { const r = await call('vorschlag.eintragen', { id: v.id }); bump(); go('inbox', { id: r.document }) })
  const table = (v: Json) => run(async () => {
    const f = await call('vorschlag.tabelle', { id: v.id })
    const file = new File([Uint8Array.from(atob(f.b64), (c) => c.charCodeAt(0))], f.name)
    bump()
    if (f.art === 'kontoauszug') openImport(file); else go('umstieg', { kind: f.art, files: [file] })
  })

  return (
    <Page title="Vorschläge" sub="Von der AI. Gebucht wird erst, wenn du zustimmst."
      actions={open && can.length > 0 && <><Button icon={<X size={15} />} busy={busy} disabled={!on.length} onClick={() => act('ablehnen', on.map((v) => v.id))}>Ablehnen</Button><Button kind="primary" icon={<Check size={15} />} busy={busy} disabled={!on.length} onClick={() => act('annehmen', on.map((v) => v.id))}>{on.length} buchen</Button></>}>
      <div className="filters"><Segmented label="Stand" value={open ? 'offen' : 'fertig'} onChange={(v) => setOpen(v === 'offen')} options={[['offen', 'Zu prüfen'], ['fertig', 'Erledigt']]} /></div>
      {!shown ? <Loading error={error} /> : !shown.length ? <Empty icon={<Sparkles size={34} />} title={open ? 'Kein Vorschlag wartet' : 'Noch nichts erledigt'} action={open ? <Button onClick={() => go('settings', { tab: 'ai' })}>AI-Zugriff einrichten</Button> : undefined}>{open ? 'Fragst du im Belegeingang die AI oder verbindest du deine AI-App, erscheinen die Vorschläge hier.' : 'Hier stehen Vorschläge, die du gebucht oder abgelehnt hast.'}</Empty> : (
        <table className="list proposals"><thead><tr>{open && <th><input type="checkbox" aria-label="Alle auswählen" checked={on.length > 0 && on.length === can.length} onChange={(e) => setOff(e.target.checked ? [] : can.map((v) => v.id))} /></th>}<th>Wofür</th><th>Vorschlag</th><th className="r">Betrag</th><th>{open ? '' : 'Stand'}</th></tr></thead>
          <tbody>{shown.map((v) => (
            <tr key={v.id} className="static" data-id={v.id}>
              {open && <td>{v.kind !== 'tabelle' && <input type="checkbox" aria-label={`${title(v)} auswählen`} checked={!off.includes(v.id)} onChange={(e) => setOff((l) => (e.target.checked ? l.filter((x) => x !== v.id) : [...l, v.id]))} />}</td>}
              <td><b>{title(v)}</b><small>{[v.kind === 'beleg' ? v.document?.number : v.payload.reference, date(v.document?.doc_date ?? v.payload.date ?? '')].filter(Boolean).join(', ')}</small></td>
              <td><What v={v} />{v.reason && <small>{v.origin} schreibt: „{v.reason}“</small>}{!v.reason && <small>von {v.origin}, {dateTime(v.created)}</small>}{why[v.id] && <p className="notice bad" role="alert">{why[v.id]}</p>}</td>
              <td className="r num">{v.kind === 'beleg' ? eur(v.document?.gross ?? 0) : v.kind === 'buchung' ? eur(v.payload.amount) : ''}</td>
              <td className="acts">{v.kind === 'tabelle' ? <Button icon={<Table2 size={15} />} busy={busy} onClick={() => table(v)}>{open ? 'Öffnen und prüfen' : 'Noch einmal öffnen'}</Button> : open ? v.kind === 'beleg' && <Button icon={<FileText size={15} />} busy={busy} title="Trägt die Konten in den Beleg ein und öffnet ihn, ohne zu buchen" onClick={() => check(v)}>Am Beleg prüfen</Button>
                : <><Tag tone={v.status === 'abgelehnt' ? 'grey' : 'green'}>{v.status === 'abgelehnt' ? 'abgelehnt' : v.entry_id ? 'gebucht' : 'eingetragen'}</Tag>{(v.undo || v.status === 'abgelehnt') && <Button kind="ghost" icon={<Undo2 size={15} />} busy={busy} onClick={() => back([v.id])}>Rückgängig</Button>}</>}
                {open && v.kind === 'tabelle' && <Button kind="ghost" busy={busy} onClick={() => act('ablehnen', [v.id])}>Ablehnen</Button>}</td>
            </tr>
          ))}</tbody></table>
      )}
    </Page>
  )
}
