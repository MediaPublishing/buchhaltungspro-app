import { ArrowLeft, ArrowRight, Check, CheckCheck, FileText, FlaskConical, RotateCcw, Sparkles, Upload, X } from 'lucide-react'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { errText, EXEMPT, radioKeys, radioTab } from '../app'
import { call, DEVICE, type Json } from '../host'
import { Button, DateInput, Field, IconButton, Logo, MoneyInput, Select, TextInput } from '../ui'
import { RestoreDialog } from './Vault'

type Step = 'hallo' | 'firma' | 'steuer' | 'finanzamt' | 'kanzlei' | 'bank' | 'fertig'
const FORMS: [string, string][] = [['Einzelunternehmen', 'Selbstständig'], ['Freiberuflich', 'Freiberuflich'], ['GbR', 'GbR'], ['GmbH', 'GmbH'], ['UG (haftungsbeschränkt)', 'UG']]

/**
 * Geführter Einstieg: eine Frage je Bildschirm, in Alltagssprache.
 * Läuft beim allerersten Start ohne Firma und später für jede weitere.
 * Darf deshalb nichts aus dem App-Kontext benutzen.
 */
export function Start({ first, onDone, onClose }: { first?: boolean; onDone: (company: number, files: File[], demo: boolean) => Promise<void> | void; onClose?: () => void }) {
  const [step, setStep] = useState<Step>(first ? 'hallo' : 'firma')
  const [f, setF] = useState<Json>({ name: '', legal_form: 'Einzelunternehmen', vat: '', vat_exempt: '', vat_method: 'soll', vat_period: 'quartal', advisor: null, chart: 'SKR03', bank: 'Geschäftskonto', iban: '', opening: 0, opening_date: `${new Date().getFullYear()}-01-01` })
  const [unsure, setUnsure] = useState(false)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState('')
  const [over, setOver] = useState(false)
  const id = useRef(0)
  const form = useRef<HTMLFormElement>(null)
  const files = useRef<HTMLInputElement>(null)
  const set = (x: Json) => { setError(''); setF((o: Json) => ({ ...o, ...x })) }
  const text = (k: string, label: string, p: Json = {}, hint?: string) => <Field label={label} hint={hint}>{(i) => <TextInput id={i} live value={f[k]} onCommit={(v) => set({ [k]: v })} {...p} />}</Field>

  const path: Step[] = ['firma', 'steuer', ...(f.vat === 'klein' || f.vat === 'befreit' ? [] : ['finanzamt' as Step]), 'kanzlei', 'bank']
  const at = path.indexOf(step)
  const show = (s: Step) => { setError(''); setUnsure(false); setStep(s) }
  const back = () => { if (at > 0) show(path[at - 1]); else if (first && at === 0) show('hallo'); else if (step !== 'fertig') onClose?.() }

  useEffect(() => {
    const el = form.current?.querySelector<HTMLElement>('input:not([type=file]):not([type=checkbox]), [aria-checked=true]') ?? form.current?.querySelector<HTMLElement>('.choice, .primary')
    el?.focus()
  }, [step])

  // Sperrt sofort, nicht erst nach dem nächsten Zeichnen. Sonst legt ein Doppelklick zwei Firmen an.
  const working = useRef(false)
  const work = async (what: string, run: () => Promise<void>) => {
    if (working.current) return
    working.current = true; setError(''); setBusy(what)
    try { await run() } catch (e) { setError(errText(e)) } finally { working.current = false; setBusy('') }
  }
  const create = (withBank: boolean) => work('Ich lege deine Firma an', async () => {
    const { name, legal_form, vat_method, vat_period, chart, iban } = f
    const r = await call('company.create', { name, legal_form, vat_method, vat_period, chart, small_business: f.vat === 'klein', vat_exempt: f.vat === 'befreit' ? f.vat_exempt : '', ...(withBank ? { iban, bank: { name: f.bank, iban, opening: f.opening, opening_date: f.opening_date } } : {}) })
    id.current = r.id
    show('fertig')
  })
  const demo = () => work('Ich lege eine Beispielfirma mit Belegen an. Beim ersten Mal kann das eine halbe Minute dauern.', async () => { const r = await call('company.create', { demo: true, chart: 'SKR03' }); await onDone(r.id, [], true) })
  const [recover, setRecover] = useState(false)
  const finish = (list: File[]) => work('Einen Moment', async () => { await onDone(id.current, list, false) })

  const next = () => {
    if (busy) return
    if (form.current?.querySelector('[aria-invalid=true]')) return setError('Bitte prüfe das rot markierte Feld.')
    if (step === 'hallo') return show('firma')
    if (step === 'fertig') return finish([])
    if (step === 'firma' && !f.name.trim()) return setError('Wie heißt deine Firma? Dein eigener Name reicht auch.')
    if (step === 'steuer' && !f.vat) return setError('Bitte wähle eine Antwort.')
    if (step === 'steuer' && f.vat === 'befreit' && !f.vat_exempt) return setError('Bitte wähle, was auf dich zutrifft.')
    if (step === 'kanzlei' && f.advisor === null) return setError('Bitte wähle eine Antwort.')
    if (step === 'bank') return create(true)
    show(path[at + 1])
  }

  // Das aktive Feld übernimmt seinen Wert erst beim Verlassen. Deshalb verlassen, zeichnen lassen, dann prüfen.
  const latest = useRef(next)
  latest.current = next
  const submit = () => {
    const el = document.activeElement as HTMLElement | null
    el?.blur()
    setTimeout(() => { latest.current(); if (el?.isConnected) el.focus() }, 0)
  }

  /** Antwortkarten. Überall gleich: Ein Klick wählt, „Weiter“ geht weiter. Die Eingabetaste wählt erst und geht beim zweiten Mal weiter. */
  const choices = (label: string, list: [on: boolean, title: string, detail: string, pick: () => void][]) => (
    <div className="answers" role="radiogroup" aria-label={label} onKeyDown={radioKeys}>{list.map(([on, title, detail, pick], i) => (
      <button key={title} type="button" role="radio" aria-checked={on} tabIndex={radioTab(on, i, list.some((x) => x[0]))} className={`choice ${on ? 'on' : ''}`} onClick={pick}><b>{title}{on && <Check size={16} aria-hidden />}</b>{detail && <small>{detail}</small>}</button>
    ))}</div>
  )
  const chips = (labelledby: string, value: string, list: [string, string][], pick: (v: string) => void) => (
    <div className="chips" role="radiogroup" aria-labelledby={labelledby} onKeyDown={radioKeys}>{list.map(([v, l], i) => <button key={v} type="button" role="radio" aria-checked={value === v} tabIndex={radioTab(value === v, i, true)} className={value === v ? 'on' : ''} onClick={() => pick(v)}>{l}</button>)}</div>
  )
  const enter = (e: React.KeyboardEvent) => { if (e.key === 'Enter' && (e.target as HTMLElement).matches('[role=radio][aria-checked=true]')) { e.preventDefault(); submit() } }
  // Wer keine Umsatzsteuer ausweist, bekommt die Fragen zu ihrer Meldung nicht und behält deshalb die Grundeinstellung
  const pickTax = (vat: string) => set({ vat, ...(vat === 'regel' ? {} : { vat_method: 'soll', vat_period: 'quartal' }) })

  const drag = (e: React.DragEvent) => { e.preventDefault(); e.stopPropagation(); setOver(e.type !== 'dragleave' && step === 'fertig') }
  const drop = (e: React.DragEvent) => { drag(e); setOver(false); const l = [...e.dataTransfer.files]; if (l.length && step === 'fertig') finish(l) }

  const TITLES: Record<Step, string> = { hallo: 'Willkommen bei Buchhaltungspro', firma: 'Wie heißt deine Firma?', steuer: 'Schreibst du Umsatzsteuer auf deine Rechnungen?', finanzamt: 'Wie oft meldest du die Umsatzsteuer?', kanzlei: 'Arbeitest du mit einer Steuerberatung?', bank: 'Welches Bankkonto nutzt du für die Firma?', fertig: `„${f.name.trim()}“ ist startklar` }
  const page = (lead: ReactNode, body: ReactNode) => <><h1 id="start-frage">{TITLES[step]}</h1>{lead && <p className="lead">{lead}</p>}{body}</>
  return (
    <div className="start" onDragEnter={drag} onDragOver={drag} onDragLeave={drag} onDrop={drop} onKeyDown={(e) => { if (e.key === 'Escape' && !busy) { e.stopPropagation(); back() } }}>
      <header data-tauri-drag-region>
        {at >= 0 && <div className="progress" role="progressbar" aria-label="Fortschritt" aria-valuemin={1} aria-valuemax={path.length} aria-valuenow={at + 1} aria-valuetext={`Frage ${at + 1} von ${path.length}`}><span>Frage {at + 1} von {path.length}</span><i><b style={{ width: `${((at + 1) / path.length) * 100}%` }} /></i></div>}
        {onClose && step !== 'fertig' && <IconButton label="Schließen" onClick={onClose}><X size={18} /></IconButton>}
      </header>
      {recover && <RestoreDialog note="Sicherung zurückgespielt." onClose={() => setRecover(false)} />}
      {/* Bleibt beim Wechsel der Frage stehen, damit VoiceOver die neue Frage ansagt */}
      <p className="sr" role="status">{at >= 0 ? `Frage ${at + 1} von ${path.length}: ` : ''}{TITLES[step]}</p>
      <form ref={form} key={step} className={step} noValidate onKeyDown={enter} aria-labelledby="start-frage" onSubmit={(e) => { e.preventDefault(); submit() }}>
        {step === 'hallo' && <Logo size={52} />}
        {step === 'hallo' && page('Du legst Belege hinein, ich lese sie aus und schlage die Buchung vor. Du entscheidest.', <>
          <ol className="how">
            <li><Upload size={20} /><b>Beleg hineinziehen</b><small>PDF oder Foto</small></li>
            <li><Sparkles size={20} /><b>Vorschlag ansehen</b><small>Betrag, Steuer und Konto stehen schon da</small></li>
            <li><CheckCheck size={20} /><b>Buchen</b><small>Ein Klick, und du kannst ihn zurücknehmen</small></li>
          </ol>
          <div className="ways">
            <Button kind="primary" type="submit" className="after" icon={<ArrowRight size={16} />}>Meine Firma einrichten</Button>
            <Button icon={<FlaskConical size={16} />} onClick={demo}>Erst mit Beispielen ausprobieren</Button>
          </div>
          <p className="soft">Alles bleibt auf diesem {DEVICE}. Du hast schon eine Sicherung? <button type="button" className="link" onClick={() => setRecover(true)}><RotateCcw size={12} />Sicherung zurückspielen</button></p>
        </>)}

        {step === 'firma' && page('So, wie der Name auf deinen Rechnungen stehen soll.', <>
          {text('name', 'Name der Firma', { placeholder: 'Zum Beispiel Studio Morgenlicht', className: 'large' })}
          <h3 id="rechtsform">Rechtsform</h3>
          {chips('rechtsform', f.legal_form, FORMS, (v) => set({ legal_form: v }))}
          {/^(GmbH|UG)/.test(f.legal_form) && <p className="tip">Eine {f.legal_form.startsWith('UG') ? 'UG' : 'GmbH'} braucht am Jahresende eine Bilanz. Die erstellt deine Kanzlei, Buchhaltungspro liefert ihr die Buchungen.</p>}
        </>)}

        {step === 'steuer' && page('', <>
          {choices('Umsatzsteuer', [
            [f.vat === 'regel', 'Ja', 'Auf meinen Rechnungen stehen 19 % oder 7 % Umsatzsteuer.', () => pickTax('regel')],
            [f.vat === 'klein', 'Nein, ich bin Kleinunternehmer', 'Mein Umsatz ist klein, deshalb berechne ich keine Umsatzsteuer (§ 19 UStG).', () => pickTax('klein')],
            [f.vat === 'befreit', 'Nein, meine Leistung ist steuerfrei', 'Zum Beispiel Heilberuf, Unterricht oder Versicherungsvermittlung (§ 4 UStG).', () => pickTax('befreit')],
          ])}
          {f.vat === 'befreit' && <Field label="Was trifft auf dich zu?" hint="Der Grund steht später auf deinen Rechnungen. Berechnest du für einen Teil deiner Arbeit Umsatzsteuer, wähle oben „Ja“.">{(i) => <Select id={i} value={f.vat_exempt} onChange={(v) => set({ vat_exempt: v })} options={[...(f.vat_exempt ? [] : [['', 'bitte wählen'] as [string, string]]), ...EXEMPT]} />}</Field>}
          {unsure ? <div className="tip"><b>So findest du es heraus</b><ul><li>Steht auf deiner letzten Rechnung ein Steuerbetrag? Dann „Ja“.</li><li>Noch keine Rechnung geschrieben? Du hast die Antwort bei der Anmeldung im Fragebogen zur steuerlichen Erfassung angekreuzt.</li><li>Du behandelst Kranke, unterrichtest oder vermittelst Versicherungen? Dann ist deine Leistung oft steuerfrei, egal wie hoch dein Umsatz ist.</li><li>Sonst hilft ein kurzer Anruf beim Finanzamt oder bei deiner Steuerberatung.</li></ul></div>
            : <button type="button" className="link" onClick={() => setUnsure(true)}>Weiß ich nicht</button>}
        </>)}

        {step === 'finanzamt' && page('Das steht im Schreiben vom Finanzamt. Du kannst es später ändern.', <>
          {choices('Voranmeldung', [[f.vat_period === 'monat', 'Jeden Monat', '', () => set({ vat_period: 'monat' })], [f.vat_period === 'quartal', 'Jedes Quartal', '', () => set({ vat_period: 'quartal' })]])}
          <label className="check"><input type="checkbox" checked={f.vat_method === 'ist'} onChange={(e) => set({ vat_method: e.target.checked ? 'ist' : 'soll' })} /><span><b>Ich zahle die Steuer erst, wenn meine Kunden bezahlt haben</b><small>Das heißt Ist-Versteuerung. Nur ankreuzen, wenn das Finanzamt sie dir genehmigt hat.</small></span></label>
          {unsure ? <div className="tip"><b>So findest du es heraus</b><ul><li>Das Quartal ist der Regelfall. Jeden Monat meldest du, wenn das Finanzamt es dir geschrieben hat oder deine Steuerbeträge höher sind.</li><li>Vom Finanzamt ganz befreit? Lass „Jedes Quartal“ stehen, die Vorschau brauchst du dann nicht abzugeben.</li><li>Das Häkchen lässt du weg, wenn dir „Ist-Versteuerung“ oder „vereinnahmte Entgelte“ nichts sagt.</li></ul></div> : <button type="button" className="link" onClick={() => setUnsure(true)}>Weiß ich nicht</button>}
        </>)}

        {step === 'kanzlei' && page('Dann richte ich die Konten so ein, dass sie zu ihr passen.', <>
          {choices('Steuerberatung', [
            [f.advisor === false, 'Nein', 'Ich nehme den verbreiteten Kontenrahmen SKR03. Er bleibt für diese Firma fest.', () => set({ advisor: false, chart: 'SKR03' })],
            [f.advisor === true, 'Ja', 'Dann brauche ich noch eine Angabe von ihr.', () => set({ advisor: true })],
          ])}
          {f.advisor && <><h3 id="rahmen">Welchen Kontenrahmen nutzt sie?</h3>
            {chips('rahmen', f.chart, [['SKR03', 'SKR03'], ['SKR04', 'SKR04']], (v) => set({ chart: v }))}
            <p className="tip">Der Kontenrahmen ist das Nummernsystem der Konten. Er lässt sich für diese Firma später nicht wechseln. Frag deshalb kurz nach, wenn du unsicher bist.</p></>}
        </>)}

        {step === 'bank' && page('Deine Umsätze liest du später als Datei aus dem Online-Banking ein. Ich suche dann zu jeder Zahlung den Beleg.', <>
          <div className="grid2">
            {text('bank', 'Name des Kontos')}{text('iban', 'IBAN (freiwillig)', { placeholder: 'DE00 0000 0000 0000 0000 00' })}
            <Field label="Kontostand zu Beginn">{(i) => <MoneyInput id={i} value={f.opening} onCommit={(v) => set({ opening: v })} />}</Field>
            <Field label="Stand vom">{(i) => <DateInput id={i} value={f.opening_date} onCommit={(v) => set({ opening_date: v })} />}</Field>
          </div>
          <p className="tip">Nimm den Tag, ab dem du Umsätze einlesen willst, und den Kontostand davor, also vom Ende des Vortags. Du kannst beides später unter „Bank“ berichtigen.</p>
        </>)}

        {step === 'fertig' && page('Jetzt kommt dein erster Beleg. Nimm am besten eine einfache Rechnung, zum Beispiel vom Telefonanbieter.', <>
          <div className={`first-drop ${over ? 'on' : ''}`}><FileText size={34} /><b>{over ? 'Hier loslassen' : 'Zieh eine Rechnung hierher'}</b><small>PDF oder Foto, auch mehrere auf einmal</small><Button kind="primary" icon={<Upload size={15} />} onClick={() => files.current?.click()}>Beleg auswählen</Button></div>
          <input ref={files} type="file" hidden multiple accept=".pdf,.jpg,.jpeg,.png,.heic,.heif,.tif,.tiff" onChange={(e) => { const l = [...(e.target.files ?? [])]; if (l.length) finish(l) }} />
          <p className="tip">Hast du ein AI-Abo? Damit lässt du dir Konten vorschlagen, ein API-Schlüssel ist nicht nötig. Du richtest es später unter „Einstellungen“, „AI-Zugriff“ ein. Bis dahin ist die AI aus.</p>
        </>)}

        <p className="start-error" role="alert">{error}</p>
        {step === 'fertig' ? <footer><i className="grow" /><Button kind="ghost" type="submit">Später, erst zur Übersicht</Button></footer>
          : step !== 'hallo' && <footer>{(at > 0 || first) && <Button icon={<ArrowLeft size={15} />} onClick={back}>Zurück</Button>}<i className="grow" />
            {step === 'bank' && <Button kind="ghost" onClick={() => create(false)}>Später eintragen</Button>}
            <Button kind="primary" type="submit" className={step === 'bank' ? '' : 'after'} icon={step === 'bank' ? <Check size={15} /> : <ArrowRight size={15} />}>{step === 'bank' ? 'Firma anlegen' : 'Weiter'}</Button></footer>}
      </form>
      {busy && <div className="start-busy" role="status"><span className="spinner" />{busy}</div>}
    </div>
  )
}
