import { FolderInput, ImagePlus, Plus, Unplug } from 'lucide-react'
import { useRef, useState } from 'react'
import { formHinweis, kannLand, useAction, useApp, useLoad, vatStatus, type Account, type Land } from '../app'
import { dateTime, plural, satz } from '../fmt'
import { saldoListe } from './Start'
import { call, DEVICE, keyLabel, pickFolder, toB64, type Json } from '../host'
import { AccountPicker, Button, Empty, Field, Loading, Modal, MoneyInput, Page, rowProps, SearchInput, Segmented, Select, Tag, TextInput, Unchecked } from '../ui'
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
export const Shortcuts = () => {
  const { kann } = useApp()
  return <div className="shortcuts">{SHORTCUTS.map(([t, l]) => <section key={t}><h3>{t}</h3><dl>{l.filter(([k]) => k !== '⌘N' || kann('rechnungen')).map(([k, d]) => <div key={k}><dt>{keyLabel(k).split(' ').map((x, i) => (x === 'bis' ? ' bis ' : <kbd key={i}>{x}</kbd>))}</dt><dd>{d}</dd></div>)}</dl></section>)}</div>
}

/** Buchungsland. Es lässt sich nur ändern, solange die Firma leer ist, das entscheidet der Rechenkern. */
function LandCard() {
  const { company, land, laender, bump, toast, ask, go, newCompany } = useApp()
  const { run, busy } = useAction()
  const { data, error } = useLoad('land.vorschau', { land: land.id })
  const change = (ziel: string) => run(async () => {
    const v = await call('land.vorschau', { land: ziel }), name = laender.find((l) => l.id === ziel)!.name
    if (v.sperre) return void toast(v.sperre, { error: true })
    if (!(await ask({ title: `Land auf ${name} ändern?`, text: v.text, ok: 'Land ändern' }))) return
    await call('land.wechseln', { land: ziel })
    bump(); toast(`${company.name} wird jetzt mit den Regeln für ${name} geführt.`); go('settings')
  })
  return <section className="card"><h2>Land</h2>
    <Field label="Land der Buchhaltung" hint={data?.sperre ? undefined : 'Danach richten sich Währung, Konten und Steuer. Das Land in der Anschrift hat darauf keinen Einfluss.'}>{(id) => <Select id={id} value={land.id} disabled={!data || !!data.sperre || busy} onChange={change} options={laender.map((l) => [l.id, `${l.name} (${l.waehrung})`])} />}</Field>
    {error && <p className="notice">{error}</p>}
    {data?.sperre && <><p className="soft gap">{data.sperre}</p><Button icon={<Plus size={15} />} onClick={newCompany}>Neue Firma anlegen</Button></>}
    {land.hinweis && <p className="notice gap">{land.hinweis}</p>}</section>
}

/** Bewilligte Saldosteuersätze. Bei mehreren gehört zu jedem Erlöskonto einer. */
function Saldo({ update }: { update: (x: Json) => void }) {
  const { company, accounts } = useApp()
  const saetze: string[] = company.saldo?.saetze ?? [], konten: Record<string, string> = company.saldo?.konten ?? {}
  const erloese = accounts.filter((a) => a.kind === 'ertrag' && (a.used > 0 || a.usual !== 'OHNE' || konten[a.no]))
  return <section className="card"><h2>Saldosteuersatz</h2><div className="grid2">
    <Field wide label="Bewilligter Saldosteuersatz in Prozent" hint="So, wie er in der Bewilligung der ESTV steht. Mehrere Sätze trennst du mit einem Strichpunkt.">{(id) => <TextInput id={id} value={saetze.map(satz).join('; ')} placeholder="Zum Beispiel 6,2" onCommit={(v) => update({ saldo: { saetze: saldoListe(v), konten } })} />}</Field></div>
    {saetze.length > 1 && <><h3>Welcher Satz gilt für welches Erlöskonto?</h3><p className="soft">Ohne Zuordnung rechnet die App für dieses Konto keine Steuer und sagt das in der Abrechnung.</p><div className="grid2">{erloese.map((a) => <Field key={a.no} label={`${a.no} ${a.name}`}>{(id) => <Select id={id} value={konten[a.no] ?? ''} onChange={(v) => update({ saldo: { saetze, konten: { ...konten, [a.no]: v } } })} options={[['', 'noch nicht zugeordnet'], ...saetze.map((s): [string, string] => [s, `${satz(s)} %`])]} />}</Field>)}</div></>}
  </section>
}

/** Firmenlogo. Der Rechenkern prüft das Bild und liefert zurück, was er davon behält, samt Größe auf dem Papier. */
function LogoCard() {
  const { company, bump, toast, ask } = useApp()
  const { run, busy } = useAction()
  const { data: logo, error } = useLoad<Json | null>('logo.get')
  const input = useRef<HTMLInputElement>(null)
  const set = (f: File) => run(async () => {
    if (f.size > 10_000_000) throw 'Die Datei ist größer als 10 MB. Nimm eine kleinere Fassung deines Logos.'
    await call('logo.set', { b64: await toB64(f) })
    bump(); toast('Logo gespeichert. Neue Rechnungen, Angebote und Mahnungen tragen es ab jetzt.')
  })
  const remove = () => run(async () => {
    if (!(await ask({ title: 'Logo entfernen?', text: 'Neue Schreiben entstehen dann ohne Logo. Was du schon gestellt hast, bleibt unverändert.', ok: 'Entfernen', danger: true }))) return
    await call('logo.remove'); bump(); toast('Logo entfernt.')
  })
  return <section className="card logo-card"><h2>Logo</h2>
    <p className="soft">Es steht oben rechts auf Rechnungen, Angeboten, Stornorechnungen und Mahnungen. Schon gestellte Rechnungen ändern sich nicht.</p>
    {error && <p className="notice bad">{error}</p>}
    <input ref={input} type="file" hidden accept=".png,.jpg,.jpeg,image/png,image/jpeg" onChange={(e) => { const f = e.target.files?.[0]; if (f) set(f); e.target.value = '' }} />
    {logo && <><div className="logo-preview"><img src={`data:image/png;base64,${logo.b64}`} alt={`Logo von ${company.name}`} style={{ width: `${logo.mm[0]}mm` }} /></div>
      <p className="soft">Auf dem Papier ist es etwa {logo.mm[0]} mal {logo.mm[1]} mm groß.{logo.klein && ' Das Bild hat wenige Bildpunkte und bleibt deshalb kleiner, damit es scharf ist. Ab 340 in der Breite oder 144 in der Höhe nutzt es den ganzen Platz.'}</p></>}
    <div className="row"><Button kind={logo ? 'plain' : 'primary'} icon={<ImagePlus size={15} />} busy={busy} onClick={() => input.current?.click()}>{logo ? 'Ersetzen' : 'Bild wählen'}</Button>{logo && <Button kind="ghost" disabled={busy} onClick={remove}>Entfernen</Button>}<small className="soft">PNG oder JPG, höchstens 10 MB</small></div></section>
}

function Company() {
  const { company: c, land, kann, bump, toast } = useApp()
  const { texte: t, worte: w } = land
  const { run } = useAction()
  const update = async (x: Json, done = 'Gespeichert.') => { if (await run(() => call('company.update', x).then(() => true))) { bump(); toast(done) } else setRev((r) => r + 1) }
  const save = (k: string) => (v: unknown) => update({ [k]: v })
  const status = vatStatus(c)
  const setStatus = (v: string) => update(v === 'klein' ? { small_business: true } : v === 'regel' ? { small_business: false, vat_exempt: '', vat_mode: '' } : ['saldo', 'keine'].includes(v) ? { vat_mode: v } : { vat_exempt: v === 'befreit' ? 'andere' : v }, 'Gespeichert. Vorschläge für offene Belege richten sich jetzt danach.')
  // Wo das Land die Gründe einzeln kennt, steht jeder zur Wahl. Sonst trägt der Nutzer die Ziffer daneben ein.
  const gruende = land.befreiungen
  const statusListe = t.status.flatMap(([k, l]): [string, string][] => (k !== 'befreit' || !gruende.length ? [[k, l]] : gruende.map(([g, name]) => [g, g === 'andere' ? `Nein, steuerfrei: ${name}` : `${l}: ${name}`])))
  const saldo = status === 'saldo', perioden = land.perioden.filter(([p]) => (p === 'halbjahr') === saldo)
  // Abgelehnte Eingaben springen auf den gespeicherten Wert zurück
  const [rev, setRev] = useState(0)
  const text = (k: string, label: string, wide = false, hint?: string) => <Field label={label} wide={wide} hint={hint}>{(id) => <TextInput key={rev} id={id} value={c[k]} onCommit={save(k)} />}</Field>
  const num = (k: string, label: string, hint?: string) => <Field label={label} hint={hint}>{(id) => <TextInput key={rev} id={id} inputMode="numeric" value={String(c[k])} onCommit={(v) => (/^\d+$/.test(v.trim()) ? save(k)(+v) : (toast('Bitte eine ganze Zahl eingeben.', { error: true }), setRev((r) => r + 1)))} />}</Field>
  return <>
    <LandCard />
    <section className="card"><h2>Firma</h2><div className="grid2">{text('name', 'Name')}{text('legal_form', 'Rechtsform', false, land.hinweis ? formHinweis(land, c.legal_form) || undefined : undefined)}{text('owner', 'Inhaber oder Geschäftsführung')}{text('street', 'Straße und Hausnummer')}{text('zip', 'PLZ')}{text('city', 'Ort')}{text('email', 'E-Mail')}{text('phone', 'Telefon')}{w.steuernummer && text('tax_no', w.steuernummer)}{text('vat_id', w.uid)}</div></section>
    {kann('rechnungen') && <LogoCard />}
    <section className="card"><h2>{w.steuer}</h2><div className="grid2">
      <Field wide label={`${w.steuer} auf deinen Rechnungen`} hint={status === 'regel' ? undefined : t.ohne_abzug}>{(id) => <Select key={rev} id={id} value={status === 'befreit' && gruende.length ? c.vat_exempt : status} onChange={setStatus} options={statusListe} />}</Field>
      {status === 'befreit' && !gruende.length && <Field wide label={t.ziffer} hint={t.ziffer_hilfe}>{(id) => <TextInput key={rev} id={id} value={c.vat_exempt === 'andere' ? '' : c.vat_exempt} onCommit={(v) => save('vat_exempt')(v.trim() || 'andere')} />}</Field>}
      {(status === 'regel' || saldo) && <Field label="Besteuerung" hint={land.methoden.find((m) => m.id === c.vat_method)?.text}>{(id) => <Select id={id} value={c.vat_method} onChange={save('vat_method')} options={land.methoden.map((m) => [m.id, m.label])} />}</Field>}
      <Field label={w.meldung_kurz} hint={status === 'regel' || saldo ? undefined : 'Nur nötig, wenn du für den Zeitraum Steuer schuldest.'}>{(id) => <Select id={id} value={c.vat_period} onChange={save('vat_period')} options={perioden} />}</Field></div></section>
    {saldo && <Saldo update={update} />}
    {land.gwg === null && <section className="card"><h2>Kleine Anschaffungen</h2><div className="grid2"><Field wide label="Bis zu diesem Betrag sofort als Aufwand buchen" hint={`Eine gesetzliche Grenze gibt es ${land.ort} nicht. Stimme den Betrag mit ${w.mit_berater} ab. Mit 0 schlägt die App nichts vor.`}>{(id) => <MoneyInput key={rev} id={id} value={c.gwg_limit ?? 0} onCommit={(v) => save('gwg_limit')(v > 0 ? v : null)} />}</Field></div></section>}
    {kann('rechnungen') && <section className="card"><h2>Rechnungen</h2><div className="grid2">{text('invoice_prefix', 'Kürzel der Rechnungsnummer', false, `Nächste Nummer: ${c.invoice_prefix}-${new Date().getFullYear()}-${String(c.invoice_next).padStart(4, '0')}`)}{num('invoice_next', 'Nächste laufende Nummer')}{num('payment_days', 'Zahlungsziel in Tagen')}{text('bank_name', 'Bank')}{text('iban', 'IBAN')}{text('bic', 'BIC')}</div></section>}
    {kann('datev') && <section className="card"><h2>Kanzlei</h2><p className="soft">Beide Nummern bekommst du von deiner Steuerberatung. Sie stehen im Kopf der DATEV-Datei.</p><div className="grid2">{text('datev_berater', 'Beraternummer')}{text('datev_mandant', 'Mandantennummer')}</div></section>}
  </>
}

const KINDS: Record<string, string> = { aufwand: 'Aufwand', ertrag: 'Ertrag', aktiv: 'Vermögen', passiv: 'Schulden', eigen: 'Eigenkapital' }
function Chart() {
  const { accounts, company, land, bump, toast, go } = useApp()
  const { run, busy } = useAction()
  const [q, setQ] = useState('')
  const [add, setAdd] = useState<Json | null>(null)
  const list = accounts.filter((a) => `${a.no} ${a.name}`.toLowerCase().includes(q.toLowerCase()))
  const save = async () => { if (await run(() => call('account.add', add!).then(() => true))) { bump(); setAdd(null); toast('Konto angelegt.') } }
  return <>
    {add && <Modal title="Konto anlegen" onClose={() => setAdd(null)} foot={<><Button onClick={() => setAdd(null)}>Abbrechen</Button><Button kind="primary" busy={busy} onClick={save}>Anlegen</Button></>}><div className="grid2">
      <Field label="Nummer">{(id) => <TextInput id={id} live inputMode="numeric" maxLength={4} value={add.no} onCommit={(v) => setAdd((x: Json) => ({ ...x, no: v }))} />}</Field><Field label="Bezeichnung">{(id) => <TextInput id={id} live value={add.name} onCommit={(v) => setAdd((x: Json) => ({ ...x, name: v }))} />}</Field>
      <Field wide label="Ähnlich wie" hint={`Das Vorbild bestimmt, wo das neue Konto in ${land.worte.ergebnis} und BWA steht.`}>{(id) => <AccountPicker id={id} value={add.like} onChange={(a: Account) => setAdd((x: Json) => ({ ...x, like: a.no }))} />}</Field></div></Modal>}
    {land.hinweis ? <p className="notice">{land.hinweis}</p> : <Unchecked id="steuer2027" />}
    <div className="filters"><SearchInput value={q} onChange={setQ} placeholder="Nummer oder Bezeichnung" /><Tag>{land.rahmen.find(([k]) => k === company.chart)?.[1] ?? company.chart}</Tag><i className="grow" /><Button icon={<Plus size={15} />} onClick={() => setAdd({ no: '', name: '', like: '' })}>Konto anlegen</Button></div>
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
  const { toast, company, companies, land, kann, switchCompany, go } = useApp()
  const { run, busy } = useAction()
  const samples = useSamples()
  const demo = (chart: string, mit: string) => run(async () => { const r = await call('company.create', { demo: true, land: land.id, chart }); await switchCompany(r.id); toast(`Neue Demo-Firma ${mit} angelegt.`) })
  return <>
    <VaultCard />
    <section className="card"><h2>Umstieg von einem anderen Programm</h2><p>Übernimm Kontakte, Anfangsbestände, offene Posten und Buchungen aus {kann('datev') ? 'CSV, Excel oder einem DATEV-Buchungsstapel' : 'CSV oder Excel'}. Du siehst vorher alles in einer Vorschau und kannst den Import zurücknehmen.</p><Button icon={<FolderInput size={15} />} onClick={() => go('umstieg')}>Daten übernehmen</Button></section>
    <section className="card"><h2>So gehen wir mit deinen Daten um</h2><ul className="facts">
      <li>Die Buchhaltung liegt in einer Datei auf diesem {DEVICE}. Es gibt kein Konto bei uns und keine Nutzungsstatistik.</li>
      <li>Die Texterkennung läuft lokal. Ohne AI gehen ins Internet nur die verschlüsselte Sicherung und Rückmeldungen, wenn du sie einschaltest oder abschickst, und die Suche nach Updates. Von selbst sucht die App nur, wenn du zugestimmt hast, und höchstens einmal am Tag. Das änderst du unten.</li>
      <li>AI ist von Haus aus aus. Wählst du unter „AI-Zugriff“ einen Anbieter, gehen Daten erst an ihn, wenn du sie gesehen und zugestimmt hast. Verbindest du deine eigene AI-App, kann sie abrufen, was du freigibst, und schickt es in der Regel an ihren Anbieter.</li>
      <li>Sicherungen werden vor dem Ablegen verschlüsselt (XChaCha20-Poly1305, Schlüssel aus deinem Kennwort mit Argon2id).</li>
      <li>{land.texte.aufbewahrung}</li>
    </ul><p className="soft">{land.texte.datenschutz}</p></section>
    <UpdateCard />
    <Feedback />
    {kann('beispiele') && <section className="card"><h2>Ausprobieren</h2><p>Die Beispieldateien sind frei erfunden: Belege, ein Kassenbon als Foto und Kontoauszüge als CSV und CAMT.053.</p><div className="row"><Button busy={samples.busy} onClick={samples.save}>Beispieldateien sichern</Button>{land.rahmen.map(([id, name]) => { const mit = land.rahmen.length > 1 ? `mit ${name}` : `für Firmen ${land.ort}`; return <Button key={id} busy={busy} onClick={() => demo(id, mit)}>Frische Demo {mit}</Button> })}</div><p className="soft">Du hast {companies.length} {companies.length === 1 ? 'Firma' : 'Firmen'}, aktiv ist {company.name}.</p></section>}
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

/** Was noch von Hand geht. Der letzte Eintrag nennt die Funktion, ohne die es die Zeile im Land nicht gibt. */
const links = (l: Land): [string, string, string?][] => [
  ['Bankverbindung', 'Umsätze kommen bisher über importierte Auszüge (CSV oder CAMT.053).'], [l.worte.portal, `Die ${l.worte.meldung_kurz} ist eine Vorschau. Die Werte überträgst du selbst.`], ['Überweisungen', kannLand(l, 'giro') ? 'Zahlungen gibst du im Online-Banking frei, per SEPA-Datei oder GiroCode.' : 'Zahlungen gibst du im E-Banking frei, per Zahlungsdatei (pain.001).'],
  ['DATEV', 'Du sicherst den Buchungsstapel als Datei und gibst sie deiner Kanzlei.', 'datev'], [l.worte.berater, 'Du sicherst die Buchungen als CSV oder Excel und gibst sie selbst weiter.', 'buchungsliste'],
  ['E-Mail', `Rechnungen${kannLand(l, 'xrechnung') ? ', E-Rechnungen' : ''} und Mahnungen sicherst du als Datei und verschickst sie selbst.`, 'rechnungen'],
]

export function Settings() {
  const { params, company, land, kann } = useApp()
  const [tab, setTab] = useState<string>(params?.tab ?? 'firma')
  return (
    <Page title="Einstellungen" sub={company.name}>
      <div className="filters"><Segmented label="Bereich" value={tab} onChange={setTab} options={[['firma', 'Firma und Steuer'], ['konten', 'Kontenrahmen'], ['regeln', 'Gelernte Regeln'], ['links', 'Verbindungen'], ['ai', 'AI-Zugriff'], ['look', 'Darstellung'], ['daten', 'Sicherung und Daten']]} /></div>
      <div className="settings">
        {tab === 'firma' && <Company />}{tab === 'konten' && <Chart />}{tab === 'regeln' && <Rules />}{tab === 'ai' && <AiAccess />}{tab === 'look' && <Look />}{tab === 'daten' && <Data />}
        {tab === 'links' && <><InboxFolder /><ul className="links">{links(land).filter(([, , f]) => !f || kann(f)).map(([t, d]) => <li key={t}><Unplug size={18} /><div><b>{t}</b><small>{d}</small></div><Tag>noch nicht verbunden</Tag></li>)}</ul>
          <p className="soft note">{land.texte.schutz}</p></>}
      </div>
    </Page>
  )
}
