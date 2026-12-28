import { ArrowRight, CheckCheck, CircleAlert, Download, FolderInput, Inbox as InboxIcon, PartyPopper, Sparkles, Upload } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { errText, isTyping, useAction, useApp, useKeys, useLoad } from '../app'
import { date, eur, plural } from '../fmt'
import { call, keyLabel, mod, reveal, saveFolder, SHOW_FILE, type Json } from '../host'
import { Button, Empty, Loading, Page, rowProps, SearchInput, Segmented, Tag } from '../ui'
import { DocForm, Preview, type DocHandle } from './Document'
import { useSteps } from './Home'
import { AboHinweis, useKi } from './Ki'

export function useSamples() {
  const { toast } = useApp()
  const { run, busy } = useAction()
  return { busy, save: () => run(async () => {
    const files = await call('demo.files')
    const path = await saveFolder('Buchhaltungspro Beispieldateien', files)
    if (path) toast('Beispieldateien gesichert. Zieh sie einfach ins Fenster.', { action: { label: SHOW_FILE, run: () => reveal(path) } })
  }) }
}

export function UploadButton({ kind = 'primary' }: { kind?: 'primary' | 'plain' }) {
  const { upload } = useApp()
  const input = useRef<HTMLInputElement>(null)
  return <>
    <Button kind={kind} icon={<Upload size={15} />} keys="⌘O" onClick={() => input.current?.click()}>Belege hochladen</Button>
    <input ref={input} type="file" hidden multiple accept=".pdf,.xml,.jpg,.jpeg,.png,.heic,.heif,.tif,.tiff" onChange={(e) => { upload([...(e.target.files ?? [])]); e.target.value = '' }} />
  </>
}

export const FolderButton = () => { const { uploadFolder } = useApp(); return <Button icon={<FolderInput size={15} />} title="Liest alle Belege aus einem Ordner und seinen Unterordnern. Die Dateien bleiben dort liegen." onClick={uploadFolder}>Ordner einlesen</Button> }

/** Erklärt den ersten Beleg, bis er gebucht ist */
const Coach = ({ onClose }: { onClose: () => void }) => (
  <div className="coach" role="note"><ol>
    <li><b>Vergleichen</b><span>In der Mitte siehst du das Original. Gelb markiert ist, was ich gelesen habe.</span></li>
    <li><b>Prüfen</b><span>Rechts stehen die Felder. Stimmt etwas nicht, ändere es dort.</span></li>
    <li><b>Buchen</b><span>Alles richtig? Dann unten rechts bestätigen. Du kannst es zurücknehmen.</span></li>
  </ol><Button onClick={onClose}>Verstanden</Button></div>
)

export function Inbox() {
  const { params, bump, toast, company, counts, settings, setSetting, go, kann } = useApp()
  const guide = useSteps()
  const coach = settings.einweisung !== 'fertig'
  const { data: list, error } = useLoad<Json[]>('doc.list', { status: 'neu' })
  const [sel, setSel] = useState<number | null>(params?.id ?? null)
  const [doc, setDoc] = useState<Json | null>(null)
  const [field, setField] = useState('')
  const [booked, setBooked] = useState(false)
  // Eine späte Antwort zum vorigen Beleg darf den neuen nicht verdrängen
  const change = useCallback((d: Json) => setDoc((cur: Json | null) => (cur && cur.id !== d.id ? cur : d)), [])
  const form = useRef<DocHandle>(null)
  const side = useRef<HTMLDivElement>(null)
  const { run, busy } = useAction()
  const samples = useSamples()
  const ki = useKi()
  // Nach dem Einlesen eines Ordners führt der Hinweis mit diesem Wunsch hierher
  const asked = useRef(!!params?.ki)
  useEffect(() => { if (asked.current && ki.aktiv) { asked.current = false; ki.konten() } }, [])

  useEffect(() => { if (params?.id) setSel(params.id) }, [params?.id])
  useEffect(() => {
    if (!list) return
    if (!list.length) { setSel(null); setDoc(null) } else if (!list.some((d) => d.id === sel)) setSel(list[0].id)
  }, [list])
  useEffect(() => {
    if (sel === null) return
    let live = true
    call('doc.get', { id: sel }).then((d) => live && setDoc(d), (e) => live && toast(errText(e), { error: true }))
    side.current?.querySelector(`[data-id="${sel}"]`)?.scrollIntoView({ block: 'nearest' })
    return () => { live = false }
  }, [sel, list, toast])

  const move = (d: number) => {
    if (!list?.length) return
    const i = list.findIndex((x) => x.id === sel)
    setSel(list[Math.max(0, Math.min(list.length - 1, i + d))].id)
  }
  const done = () => {
    const i = list?.findIndex((x) => x.id === doc?.id) ?? -1
    const next = list?.[i + 1] ?? list?.[i - 1]
    setSel(next?.id ?? null)
    setBooked(true)
    if (coach) setSetting('einweisung', 'fertig')
  }
  useKeys((e) => {
    if (e.key === 'Enter' && mod(e)) { e.preventDefault(); form.current?.confirm() }
    else if (e.key === 'Backspace' && mod(e) && !isTyping(e)) { e.preventDefault(); form.current?.discard() }
    else if (e.altKey && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); (document.activeElement as HTMLElement)?.blur(); move(e.key === 'ArrowDown' ? 1 : -1) }
    else if (e.key === 'Escape') (document.activeElement as HTMLElement)?.blur()
    else if (!isTyping(e) && !e.metaKey && !e.ctrlKey && !e.altKey) {
      if (e.key === 'ArrowDown' || e.key === 'j') { e.preventDefault(); move(1) }
      else if (e.key === 'ArrowUp' || e.key === 'k') { e.preventDefault(); move(-1) }
      else if (e.key === 'Enter' && !(e.target as HTMLElement)?.closest('button:not(.queue .on)')) { e.preventDefault(); document.querySelector<HTMLInputElement>('.doc-form input')?.focus() }
      else if (e.key === 'a') { e.preventDefault(); document.querySelector<HTMLInputElement>('.doc-form .picker input')?.focus() }
    }
  })

  const safe = list?.filter((d) => d.safe).length ?? 0
  const all = async () => {
    const r = await run(() => call('doc.confirm_safe'))
    if (!r) return
    const left = r.skipped.map((x: Json) => `${x.partner || 'Unbekannt'}: ${x.reason}`).join(' ')
    toast(`${plural(r.count, 'Beleg', 'Belege')} gebucht.${left && ` Nicht gebucht: ${left}`}`, { error: !!left })
    setSel(null); bump()
  }

  return (
    <Page wide title="Belegeingang" sub={list?.length ? `${plural(list.length, 'Beleg wartet', 'Belege warten')} auf deine Prüfung` : 'Alles geprüft'}
      actions={<>{safe > 1 && <Button icon={<CheckCheck size={16} />} busy={busy} onClick={all} title="Bucht alle Belege, bei denen Felder und Konto sicher erkannt sind">{safe} sichere buchen</Button>}{ki.aktiv && !!list?.length && <Button className="eng" aria-label={ki.stand || 'AI fragen'} icon={<Sparkles size={15} />} busy={!!ki.stand} title="Lässt deinen AI-Anbieter Konten für die offenen Belege vorschlagen. Gebucht wird nichts." onClick={ki.konten}>{ki.stand || 'AI fragen'}</Button>}<FolderButton /><UploadButton /></>}>
      {!!list?.length && <AboHinweis />}
      {!!list?.length && coach && <Coach onClose={() => setSetting('einweisung', 'fertig')} />}
      {!list ? <Loading error={error} /> : !list.length && booked && counts.setup.booked && guide?.next ? (
        <div className="dropzone"><Empty icon={<PartyPopper size={34} />} title="Geschafft, dein Beleg ist gebucht" action={<div className="row"><Button kind="primary" icon={<ArrowRight size={15} />} onClick={() => go('home')}>Weiter: {guide.next.title}</Button><UploadButton kind="plain" /></div>}>So funktioniert es mit jedem weiteren Beleg. Konto und Steuer merke ich mir für diesen Lieferanten.</Empty></div>
      ) : !list.length ? (
        <div className="dropzone"><Empty icon={<InboxIcon size={34} />} title="Kein Beleg wartet" action={<div className="row"><UploadButton />{kann('beispiele') && <Button icon={<Download size={15} />} busy={samples.busy} onClick={samples.save}>Beispieldateien sichern</Button>}</div>}>
          Zieh PDF-Dateien oder Fotos ins Fenster. {company.is_demo ? 'Mit den Beispieldateien kannst du es gleich ausprobieren.' : 'Ich lese Lieferant, Datum, Betrag und Steuer aus und schlage ein Konto vor.'}
        </Empty></div>
      ) : (
        <div className="split inbox">
          <div className="queue" ref={side} role="listbox" aria-label="Belege im Eingang">
            {list.map((d) => (
              <button key={d.id} type="button" data-id={d.id} role="option" aria-selected={d.id === sel} tabIndex={d.id === sel ? 0 : -1} className={d.id === sel ? 'on' : ''} onClick={() => setSel(d.id)}>
                <span className="top"><b>{d.partner || 'Unbekannt'}</b><span className="num">{eur(d.gross)}</span></span>
                <span className="bot"><span>{d.unread ? '' : date(d.doc_date) || 'ohne Datum'}</span>{d.unread ? <Tag tone="amber"><CircleAlert size={11} />nicht gelesen</Tag> : d.safe ? <Tag tone="green">sicher</Tag> : <Tag tone="amber"><CircleAlert size={11} />prüfen</Tag>}</span>
              </button>
            ))}
            <p className="keys-hint" aria-hidden><span><kbd>↑</kbd><kbd>↓</kbd> wechseln</span> <span><kbd>{keyLabel('↩')}</kbd> Felder</span> <span><kbd>A</kbd> Konto</span> <span><kbd>{keyLabel('⌘↩')}</kbd> buchen</span></p>
          </div>
          {doc && doc.id === sel ? <><Preview doc={doc} active={field} /><DocForm key={doc.id} ref={form} doc={doc} onChange={change} onField={setField} onDone={done} /></> : <Loading />}
        </div>
      )}
    </Page>
  )
}

const STATUS: Record<string, [string, 'green' | 'grey' | 'amber' | 'red']> = { neu: ['zu prüfen', 'amber'], gebucht: ['gebucht', 'green'], storniert: ['storniert', 'grey'], verworfen: ['verworfen', 'grey'] }

export function Documents() {
  const { go, params, accounts } = useApp()
  const [q, setQ] = useState('')
  const [dir, setDir] = useState(params?.direction ?? '')
  const [status, setStatus] = useState(params?.status ?? '')
  const { data, error } = useLoad<Json[]>('doc.list', { q, direction: dir, status, contact_id: params?.contact_id ?? 0 })
  return (
    <Page title="Belege" sub={params?.contact ? `Nur ${params.contact}` : undefined} actions={<UploadButton />}>
      <div className="filters">
        <SearchInput value={q} onChange={setQ} placeholder="Name, Nummer oder Text im Beleg" />
        <Segmented label="Richtung" value={dir} onChange={setDir} options={[['', 'Alle'], ['eingang', 'Eingang'], ['ausgang', 'Ausgang']]} />
        <Segmented label="Status" value={status} onChange={setStatus} options={[['', 'Jeder Status'], ['neu', 'Zu prüfen'], ['gebucht', 'Gebucht'], ['storniert', 'Storniert'], ['verworfen', 'Verworfen']]} />
        {params?.contact && <Button kind="ghost" onClick={() => go('docs')}>Filter aufheben</Button>}
      </div>
      {!data ? <Loading error={error} /> : !data.length ? <Empty title="Keine Belege gefunden">Ändere die Filter oder lade einen Beleg hoch.</Empty> : (
        <table className="list"><thead><tr><th>Datum</th><th>Kontakt</th><th>Nummer</th><th>Konto</th><th>Status</th><th className="r">Betrag</th><th className="r">Offen</th></tr></thead>
          <tbody>{data.map((d) => {
            const [l, tone] = STATUS[d.status]
            const p = d.positions?.[0]
            return (
              <tr key={d.id} {...rowProps(() => go(d.status === 'neu' ? 'inbox' : 'doc', { id: d.id }))}>
                <td className="num">{date(d.doc_date)}</td><td><b>{d.partner || 'Unbekannt'}</b></td><td className="nr">{d.number}</td>
                <td className="soft">{p ? `${p.account} ${accounts.find((a) => a.no === p.account)?.name ?? ''}` : ''}{d.positions?.length > 1 ? ` +${d.positions.length - 1}` : ''}</td>
                <td><Tag tone={tone}>{l}</Tag></td><td className={`r num ${d.direction === 'ausgang' ? 'pos' : ''}`}>{eur(d.gross)}</td><td className="r num">{d.open ? eur(d.open) : ''}</td>
              </tr>
            )
          })}</tbody></table>
      )}
    </Page>
  )
}
