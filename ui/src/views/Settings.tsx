import { FolderInput, Plus, Unplug } from 'lucide-react'
import { useState } from 'react'
import { EXEMPT, useAction, useApp, useLoad, vatStatus, type Account } from '../app'
import { dateTime, plural } from '../fmt'
import { call, DEVICE, keyLabel, pickFolder, type Json } from '../host'
import { AccountPicker, Button, Empty, Field, Loading, Modal, Page, rowProps, SearchInput, Segmented, Select, Tag, TextInput, Unchecked } from '../ui'
import { useSamples } from './Inbox'
import { openReport } from '../report'
import { VaultCard } from './Vault'
import { UpdateCard } from '../update'
import { AiAccess } from './Ai'

export const SHORTCUTS: [string, [string, string][]][] = [
  ['Überall', [['⌘K', 'Suchen und springen'], ['⌘1 bis ⌘9', 'Bereich wechseln'], ['⌘O', 'Belege hochladen'], ['⌘I', 'Kontoauszug importieren'], ['⌘N', 'Neue Rechnung'], ['⌘,', 'Einstellungen'], ['⌘Z', 'Letzte Buchung zurücknehmen, solange der Hinweis zu sehen ist'], ['F1', 'Hilfe zum aktuellen Bildschirm'], ['?', 'Diese Übersicht']]],
  ['Belegeingang', [['↑ ↓', 'Beleg wechseln'], ['⌥↑ ⌥↓', 'Beleg wechseln, auch aus einem Feld heraus'], ['↩', 'In die Felder springen'], ['⇥', 'Nächstes Feld'], ['A', 'Konto ändern'], ['⌘↩', 'Buchen und weiter zum nächsten'], ['⌘⌫', 'Beleg verwerfen'], ['Esc', 'Feld verlassen']]],
  ['Aufgaben', [['↑ ↓', 'Zahlung wechseln'], ['↩', 'Obersten Vorschlag annehmen']]],
]
export const Shortcuts = () => <div className="shortcuts">{SHORTCUTS.map(([t, l]) => <section key={t}><h3>{t}</h3><dl>{l.map(([k, d]) => <div key={k}><dt>{keyLabel(k).split(' ').map((x, i) => (x === 'bis' ? ' bis ' : <kbd key={i}>{x}</kbd>))}</dt><dd>{d}</dd></div>)}</dl></section>)}</div>

function Company() {
  const { company: c, bump, toast } = useApp()
  const { run } = useAction()
  const update = async (x: Json, done = 'Gespeichert.') => { if (await run(() => call('company.update', x).then(() => true))) { bump(); toast(done) } else setRev((r) => r + 1) }
  const save = (k: string) => (v: unknown) => update({ [k]: v })
  const status = vatStatus(c)
  const setStatus = (v: string) => update(v === 'klein' ? { small_business: true } : v === 'regel' ? { small_business: false, vat_exempt: '' } : { vat_exempt: v }, 'Gespeichert. Vorschläge für offene Belege richten sich jetzt danach.')
  // Abgelehnte Eingaben springen auf den gespeicherten Wert zurück
  const [rev, setRev] = useState(0)
  const text = (k: string, label: string, wide = false, hint?: string) => <Field label={label} wide={wide} hint={hint}>{(id) => <TextInput key={rev} id={id} value={c[k]} onCommit={save(k)} />}</Field>
  const num = (k: string, label: string, hint?: string) => <Field label={label} hint={hint}>{(id) => <TextInput key={rev} id={id} inputMode="numeric" value={String(c[k])} onCommit={(v) => (/^\d+$/.test(v.trim()) ? save(k)(+v) : (toast('Bitte eine ganze Zahl eingeben.', { error: true }), setRev((r) => r + 1)))} />}</Field>
  return <>
    <section className="card"><h2>Firma</h2><div className="grid2">{text('name', 'Name')}{text('legal_form', 'Rechtsform')}{text('owner', 'Inhaber oder Geschäftsführung')}{text('street', 'Straße und Hausnummer')}{text('zip', 'PLZ')}{text('city', 'Ort')}{text('email', 'E-Mail')}{text('phone', 'Telefon')}{text('tax_no', 'Steuernummer')}{text('vat_id', 'USt-IdNr.')}</div></section>
    <section className="card"><h2>Umsatzsteuer</h2><div className="grid2">
      <Field wide label="Umsatzsteuer auf deinen Rechnungen" hint={status === 'regel' ? undefined : 'Du ziehst keine Vorsteuer ab. Bei Leistungen aus dem Ausland buche ich die Steuer, die du dem Finanzamt schuldest.'}>{(id) => <Select key={rev} id={id} value={status === 'befreit' ? c.vat_exempt : status} onChange={setStatus} options={[['regel', 'Ja, 19 % oder 7 %'], ['klein', 'Nein, Kleinunternehmer nach § 19 UStG'], ...EXEMPT.map(([k, l]) => [k, k === 'andere' ? `Nein, steuerfrei: ${l}` : `Nein, steuerfrei nach § 4 UStG: ${l}`] as [string, string])]} />}</Field>
      {status === 'regel' && <Field label="Besteuerung" hint={c.vat_method === 'ist' ? 'Die Steuer wird fällig, wenn der Kunde zahlt.' : 'Die Steuer wird mit der Rechnung fällig.'}>{(id) => <Select id={id} value={c.vat_method} onChange={save('vat_method')} options={[['soll', 'Nach vereinbarten Entgelten (Soll)'], ['ist', 'Nach vereinnahmten Entgelten (Ist)']]} />}</Field>}
      <Field label="Voranmeldung" hint={status === 'regel' ? undefined : 'Nur nötig, wenn du für den Zeitraum Steuer schuldest.'}>{(id) => <Select id={id} value={c.vat_period} onChange={save('vat_period')} options={[['monat', 'Monatlich'], ['quartal', 'Vierteljährlich']]} />}</Field></div></section>
    <section className="card"><h2>Rechnungen</h2><div className="grid2">{text('invoice_prefix', 'Kürzel der Rechnungsnummer', false, `Nächste Nummer: ${c.invoice_prefix}-${new Date().getFullYear()}-${String(c.invoice_next).padStart(4, '0')}`)}{num('invoice_next', 'Nächste laufende Nummer')}{num('payment_days', 'Zahlungsziel in Tagen')}{text('bank_name', 'Bank')}{text('iban', 'IBAN')}{text('bic', 'BIC')}</div></section>
    <section className="card"><h2>Kanzlei</h2><p className="soft">Beide Nummern bekommst du von deiner Steuerberatung. Sie stehen im Kopf der DATEV-Datei.</p><div className="grid2">{text('datev_berater', 'Beraternummer')}{text('datev_mandant', 'Mandantennummer')}</div></section>
  </>
}

const KINDS: Record<string, string> = { aufwand: 'Aufwand', ertrag: 'Ertrag', aktiv: 'Vermögen', passiv: 'Schulden', eigen: 'Eigenkapital' }
function Chart() {
  const { accounts, company, bump, toast, go } = useApp()
  const { run, busy } = useAction()
  const [q, setQ] = useState('')
  const [add, setAdd] = useState<Json | null>(null)
  const list = accounts.filter((a) => `${a.no} ${a.name}`.toLowerCase().includes(q.toLowerCase()))
  const save = async () => { if (await run(() => call('account.add', add!).then(() => true))) { bump(); setAdd(null); toast('Konto angelegt.') } }
  return <>
    {add && <Modal title="Konto anlegen" onClose={() => setAdd(null)} foot={<><Button onClick={() => setAdd(null)}>Abbrechen</Button><Button kind="primary" busy={busy} onClick={save}>Anlegen</Button></>}><div className="grid2">
      <Field label="Nummer">{(id) => <TextInput id={id} live inputMode="numeric" maxLength={4} value={add.no} onCommit={(v) => setAdd((x: Json) => ({ ...x, no: v }))} />}</Field><Field label="Bezeichnung">{(id) => <TextInput id={id} live value={add.name} onCommit={(v) => setAdd((x: Json) => ({ ...x, name: v }))} />}</Field>
      <Field wide label="Ähnlich wie" hint="Das Vorbild bestimmt, wo das neue Konto in EÜR und BWA steht.">{(id) => <AccountPicker id={id} value={add.like} onChange={(a: Account) => setAdd((x: Json) => ({ ...x, like: a.no }))} />}</Field></div></Modal>}
    <Unchecked id="steuer2027" />
    <div className="filters"><SearchInput value={q} onChange={setQ} placeholder="Nummer oder Bezeichnung" /><Tag>{company.chart}</Tag><i className="grow" /><Button icon={<Plus size={15} />} onClick={() => setAdd({ no: '', name: '', like: '' })}>Konto anlegen</Button></div>
    <table className="list"><thead><tr><th>Konto</th><th>Bezeichnung</th><th>Art</th><th>Steuer</th><th className="r">Buchungen</th></tr></thead><tbody>{list.map((a) => <tr key={a.no} {...rowProps(() => go('reports', { id: 'konto', account: a.no }))}><td className="num"><b>{a.no}</b></td><td>{a.name}{a.custom ? <Tag tone="blue">eigenes</Tag> : null}</td><td className="soft">{KINDS[a.kind]}</td><td className="soft">{a.auto ? 'fest hinterlegt' : ''}</td><td className="r num">{a.used || ''}</td></tr>)}</tbody></table>
  </>
}

function Rules() {
  const { data, error } = useLoad<Json[]>('rule.list')
  const { bump } = useApp()
  const { run } = useAction()
  if (!data) return <Loading error={error} />
  if (!data.length) return <Empty title="Noch nichts gelernt">Sobald du einen Vorschlag änderst, merke ich mir dein Konto für diesen Kontakt.</Empty>
  return <>
    <p className="soft">Diese Zuordnungen stammen aus deinen Bestätigungen und Korrekturen. Ausgeschaltete Regeln wende ich nicht mehr an.</p>
    <table className="list"><thead><tr><th>Für</th><th>Gilt für</th><th>Konto</th><th className="r">Bestätigt</th><th>Zuletzt</th><th>Aktiv</th></tr></thead><tbody>{data.map((r) => <tr key={r.id} className={r.active ? 'static' : 'static off'}><td><b>{r.label}</b></td><td className="soft">{r.kind === 'beleg' ? 'Belege' : 'Zahlungen'}</td>
      <td>{r.targets.map((t: Json) => <div key={`${t.account}${t.tax}`}>{t.account} {t.name} <small>{t.tax}</small></div>)}{r.corrected_from && <small>vorher {r.corrected_from}</small>}</td><td className="r num">{r.hits}</td><td className="num soft">{dateTime(r.updated)}</td><td><input type="checkbox" className="switch" role="switch" aria-label={`Regel für ${r.label}`} checked={!!r.active} onChange={(e) => run(() => call('rule.toggle', { id: r.id, active: e.target.checked })).then(bump)} /></td></tr>)}</tbody></table>
  </>
}

function Data() {
  const { toast, company, companies, switchCompany, go } = useApp()
  const { run, busy } = useAction()
  const samples = useSamples()
  const demo = (chart: string) => run(async () => { const r = await call('company.create', { demo: true, chart }); await switchCompany(r.id); toast(`Neue Demo-Firma mit ${chart} angelegt.`) })
  return <>
    <VaultCard />
    <section className="card"><h2>Umstieg von einem anderen Programm</h2><p>Übernimm Kontakte, Anfangsbestände, offene Posten und Buchungen aus CSV, Excel oder einem DATEV-Buchungsstapel. Du siehst vorher alles in einer Vorschau und kannst den Import zurücknehmen.</p><Button icon={<FolderInput size={15} />} onClick={() => go('umstieg')}>Daten übernehmen</Button></section>
    <section className="card"><h2>So gehen wir mit deinen Daten um</h2><ul className="facts">
      <li>Die Buchhaltung liegt in einer Datei auf diesem {DEVICE}. Es gibt kein Konto bei uns und keine Nutzungsstatistik.</li>
      <li>Die Texterkennung läuft lokal. Ohne AI gehen ins Internet nur die verschlüsselte Sicherung und Rückmeldungen, wenn du sie einschaltest oder abschickst, und die Suche nach Updates. Von selbst sucht die App nur, wenn du zugestimmt hast, und höchstens einmal am Tag. Das änderst du unten.</li>
      <li>AI ist von Haus aus aus. Wählst du unter „AI-Zugriff“ einen Anbieter, gehen Daten erst an ihn, wenn du sie gesehen und zugestimmt hast. Verbindest du deine eigene AI-App, kann sie abrufen, was du freigibst, und schickt es in der Regel an ihren Anbieter.</li>
      <li>Sicherungen werden vor dem Ablegen verschlüsselt (XChaCha20-Poly1305, Schlüssel aus deinem Kennwort mit Argon2id).</li>
      <li>Buchungsbelege bewahrst du acht Jahre auf, Bücher und Abschlüsse zehn. Lösche deshalb alte Sicherungen nicht von Hand.</li>
    </ul><p className="soft">Das hilft dir bei der DSGVO, ersetzt aber weder dein Verzeichnis der Verarbeitungen noch den Vertrag mit deinem Cloud-Dienst.</p></section>
    <UpdateCard />
    <Feedback />
    <section className="card"><h2>Ausprobieren</h2><p>Die Beispieldateien sind frei erfunden: Belege, ein Kassenbon als Foto und Kontoauszüge als CSV und CAMT.053.</p><div className="row"><Button busy={samples.busy} onClick={samples.save}>Beispieldateien sichern</Button><Button busy={busy} onClick={() => demo('SKR03')}>Frische Demo mit SKR03</Button><Button busy={busy} onClick={() => demo('SKR04')}>Frische Demo mit SKR04</Button></div><p className="soft">Du hast {companies.length} {companies.length === 1 ? 'Firma' : 'Firmen'}, aktiv ist {company.name}.</p></section>
  </>
}

function Feedback() {
  const { settings, bump } = useApp()
  const { run } = useAction()
  const auto = (on: boolean) => run(async () => { await call('setting.set', { key: 'reports_auto', value: on ? '1' : '' }); bump() })
  return <section className="card"><h2>Rückmeldung und Fehlerberichte</h2>
    <p>Du siehst vor dem Senden jede Zeile. Die technischen Angaben enthalten keine Firma, keine Namen, keine Beträge und keine Belege.</p>
    <label className="check-line"><input type="checkbox" checked={settings.reports_auto === '1'} onChange={(e) => auto(e.target.checked)} /><span>Programmfehler von selbst melden<small>Nur Programmversion, System, Stelle des Fehlers und die letzten Schritte. Ohne Häkchen fragt Buchhaltungspro vorher.</small></span></label>
    <div className="row gap"><Button onClick={() => openReport('fehler')}>Fehler melden</Button><Button onClick={() => openReport('idee')}>Idee vorschlagen</Button></div></section>
}

/** Ordner, aus dem Belege von selbst in den Eingang kommen */
function InboxFolder() {
  const { settings, company, bump, toast } = useApp()
  const { run, busy } = useAction()
  const dir = settings[`inbox:${company.id}`] ?? ''
  const scan = async () => { const r = await call('inbox.scan'); bump(); toast(r.failed?.length ? `${r.failed[0].name}: ${r.failed[0].reason}` : r.added ? `${plural(r.added, 'Beleg', 'Belege')} übernommen.${r.unread ? ` ${r.unread} davon nicht ganz gelesen, das startest du im Belegeingang noch einmal.` : ''}` : 'Nichts Neues im Belegordner.', { error: !!r.failed?.length || r.unread > 0 }) }
  const pick = () => run(async () => { const path = await pickFolder(); if (path) { await call('inbox.set', { path }); await scan() } })
  return <section className="card"><header className="card-head"><h2>Belegordner</h2>{dir ? <Tag tone="green">aktiv</Tag> : <Tag>aus</Tag>}</header>
    <p>Lege Belege in einen Ordner und sie erscheinen im Eingang. Liegt der Ordner in deinem Cloud-Dienst, kannst du sie vom Telefon aus dort speichern. Übernommene Dateien wandern in den Unterordner „Übernommen“.</p>
    {dir && <p className="mono">{dir}</p>}
    <div className="row"><Button kind={dir ? 'plain' : 'primary'} icon={<FolderInput size={15} />} busy={busy} onClick={pick}>{dir ? 'Anderen Ordner wählen' : 'Ordner wählen'}</Button>{dir && <><Button busy={busy} onClick={() => run(scan)}>Jetzt nachsehen</Button><Button kind="ghost" onClick={() => run(async () => { await call('inbox.set', { path: '' }); bump() })}>Abschalten</Button></>}</div></section>
}

function Look() {
  const { settings, setSetting } = useApp()
  return <><section className="card"><h2>Darstellung</h2><Segmented label="Farbschema" value={settings.theme ?? 'system'} onChange={(v) => setSetting('theme', v)} options={[['system', `Wie der ${DEVICE}`], ['light', 'Hell'], ['dark', 'Dunkel']]} /></section><section className="card"><h2>Tastaturkürzel</h2><Shortcuts /></section></>
}

const LINKS: [string, string][] = [['Bankverbindung', 'Umsätze kommen bisher über importierte Auszüge (CSV oder CAMT.053).'], ['ELSTER', 'Die Voranmeldung ist eine Vorschau. Die Werte überträgst du selbst.'], ['Überweisungen', 'Zahlungen gibst du im Online-Banking frei, per SEPA-Datei oder GiroCode.'], ['DATEV', 'Du sicherst den Buchungsstapel als Datei und gibst sie deiner Kanzlei.'], ['E-Mail', 'Rechnungen, E-Rechnungen und Mahnungen sicherst du als Datei und verschickst sie selbst.']]

export function Settings() {
  const { params, company } = useApp()
  const [tab, setTab] = useState<string>(params?.tab ?? 'firma')
  return (
    <Page title="Einstellungen" sub={company.name}>
      <div className="filters"><Segmented label="Bereich" value={tab} onChange={setTab} options={[['firma', 'Firma'], ['konten', 'Kontenrahmen'], ['regeln', 'Gelernte Regeln'], ['links', 'Verbindungen'], ['ai', 'AI-Zugriff'], ['look', 'Darstellung'], ['daten', 'Sicherung und Daten']]} /></div>
      <div className="settings">
        {tab === 'firma' && <Company />}{tab === 'konten' && <Chart />}{tab === 'regeln' && <Rules />}{tab === 'ai' && <AiAccess />}{tab === 'look' && <Look />}{tab === 'daten' && <Data />}
        {tab === 'links' && <><InboxFolder /><ul className="links">{LINKS.map(([t, d]) => <li key={t}><Unplug size={18} /><div><b>{t}</b><small>{d}</small></div><Tag>noch nicht verbunden</Tag></li>)}</ul>
          <p className="soft note">Buchhaltungspro hilft dir beim Sortieren und Vorbereiten. Die App ist nicht nach GoBD zertifiziert und ersetzt keine Steuerberatung.</p></>}
      </div>
    </Page>
  )
}
