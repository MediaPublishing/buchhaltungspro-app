// Erster Start als neuer Nutzer, ohne Demo-Firma. Aufruf mit --fresh, siehe lauf.sh.
const api = (method, params = {}) => inv('api', { method, params })
const head = (t) => wait(() => $('.start h1')?.textContent.includes(t), 'Frage „' + t + '“')
const problem = () => $('.start-error')?.textContent ?? ''
const answer = async (t) => { const b = await wait(() => $$('.start [role=radio]').find((x) => (x.querySelector('b') ?? x).textContent.trim() === t), 'Antwort ' + t); b.click(); await sleep(200) }
const dropOn = async (el, files) => { const dt = new DataTransfer(); files.forEach((f) => dt.items.add(f)); for (const t of ['dragenter', 'dragover', 'drop']) { el.dispatchEvent(new DragEvent(t, { bubbles: true, cancelable: true, dataTransfer: dt })); await sleep(60) } }

await step('Willkommen', async () => {
  await head('Willkommen'); check(!$('.app') && (await api('bootstrap')).companies.length === 0, 'Start ohne Demo-Firma und ohne Wartezeit')
  check(!!btn('Erst mit Beispielen ausprobieren') && !!btn('Sicherung zurückspielen'), 'Beispiele und Sicherung sind auch wählbar')
  await click('Meine Firma einrichten')
})
await step('Firma', async () => {
  await head('Wie heißt deine Firma'); check(document.activeElement?.tagName === 'INPUT', 'Eingabe ist sofort bereit')
  await click('Weiter'); check(/Wie heißt deine Firma/.test(problem()), 'Leerer Name wird freundlich abgelehnt')
  await answer('GmbH'); check(/Bilanz/.test($('.start .tip')?.textContent ?? ''), 'GmbH: Hinweis auf die Bilanz')
  $$('.start [role=radio]').find((x) => x.textContent.startsWith('UG')).click(); await sleep(200); check(/^Eine UG braucht/.test($('.start .tip')?.textContent ?? ''), 'UG: vollständiger Satz')
  await answer('Freiberuflich'); check(!$('.start .tip'), 'Freiberuflich: kein Hinweis')
  await fill('Name der Firma', 'Atelier Nordwind'); await click('Weiter')
})
await step('Umsatzsteuer', async () => {
  await head('Schreibst du Umsatzsteuer'); await click('Weiter'); check(/wähle/.test(problem()), 'Ohne Antwort geht es nicht weiter')
  await click('Weiß ich nicht'); check(/Fragebogen/.test($('.start .tip').textContent), '„Weiß ich nicht“ erklärt den Weg zur Antwort')
  await answer('Nein, ich bin Kleinunternehmer'); check($('.start h1').textContent.includes('Schreibst du'), 'Eine Antwort wählt nur aus, erst „Weiter“ geht weiter'); await click('Weiter'); await head('Steuerberatung'); check(/von 4/.test($('.progress').textContent), 'Kleinunternehmer: eine Frage weniger')
  await click('Zurück'); await head('Schreibst du Umsatzsteuer'); await answer('Ja'); await click('Weiter'); await head('Wie oft')
  await answer('Jeden Monat'); await click('Weiß ich nicht'); check($('.start .choice.on').textContent.includes('Jeden Monat'), '„Weiß ich nicht“ ändert keine Antwort')
  await answer('Jedes Quartal'); await click('Weiter')
})
await step('Steuerberatung', async () => {
  await head('Steuerberatung'); await answer('Ja'); await answer('SKR04'); await click('Weiter'); await head('Bankkonto')
})
await step('Bankkonto', async () => {
  await fill('IBAN (freiwillig)', 'DE00 1234'); await click('Firma anlegen'); await wait(() => /IBAN/.test(problem()), 'Meldung zur IBAN')
  check((await api('bootstrap')).companies.length === 0, 'Falsche IBAN: keine halbe Firma angelegt')
  await fill('IBAN (freiwillig)', ''); await fill('Kontostand zu Beginn', 'abc'); await click('Firma anlegen'); await wait(() => /rot markierte/.test(problem()), 'Meldung zum Betrag'); check((await api('bootstrap')).companies.length === 0, 'Falscher Betrag wird nicht übernommen')
  await fill('Stand vom', '01.12.2026'); const k = field('Kontostand zu Beginn'); await type(k, '2.500,00')
  // Wie die Eingabetaste im Feld: Taste und Absenden im selben Moment, ohne das Feld vorher zu verlassen
  k.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })); k.form.requestSubmit(); await head('startklar')
  const c = (await api('bootstrap')).companies, b = await api('bank.list', { company: c[0].id })
  check(c.length === 1 && c[0].name === 'Atelier Nordwind' && c[0].legal_form === 'Freiberuflich' && c[0].chart === 'SKR04' && c[0].small_business === 0 && c[0].vat_period === 'quartal' && c[0].vat_method === 'soll', 'Alle Antworten sind gespeichert')
  check(b.length === 1 && b[0].balance === 250000, 'Eingabetaste im Feld übernimmt den Kontostand 2.500,00 €')
})
await step('Erster Beleg', async () => {
  const f = (await api('demo.files')).find((x) => /\.pdf$/i.test(x.name)); await dropOn($('.start'), [file(f)])
  await wait(() => $('.doc-form') && $('.coach'), 'Belegeingang mit Anleitung', 60000); check($$('.coach li').length === 3, 'Der erste Beleg ist offen, drei Schritte erklären ihn')
  const cols = $('.split.inbox'), side = $('aside'), low = $('.next-step').getBoundingClientRect().bottom
  check(cols.scrollWidth <= cols.clientWidth && side.scrollHeight <= side.clientHeight && low <= innerHeight, `Alles passt ins Fenster (${innerWidth}×${innerHeight}: Spalten ${cols.scrollWidth} von ${cols.clientWidth}, Leiste ${side.scrollHeight} von ${side.clientHeight})`)
  // Die Leiste lädt ihren Stand getrennt vom Beleg nach
  await wait(() => /Erste Schritte, 3 von 7/.test($('.next-step').textContent), 'Neuer Stand in der Seitenleiste')
  check(/Erste Schritte, 3 von 7/.test($('.next-step').textContent) && /Beleg buchen/.test($('.next-step').textContent), 'Seitenleiste nennt den nächsten Schritt')
  await sleep(500); await click('Buchen', '.doc-form'); await wait(() => /Geschafft/.test($('main').textContent), 'Erfolg'); check(!$('.coach'), 'Gebucht, die Anleitung ist weg'); check((await api('rule.list', { company: (await api('bootstrap')).companies[0].id })).length === 1, 'Lieferant ist gemerkt, wie der Text verspricht')
  await click('Weiter: Kontoauszug einlesen'); await wait(() => $('.setup .next'), 'Übersicht'); check(/CAMT\.053 oder CSV/.test($('.setup .next').textContent) && /4 von 7/.test($('.setup').textContent), 'Übersicht erklärt den Kontoauszug')
})
await step('Kontoauszug und Anschrift', async () => {
  const c = (await api('bootstrap')).companies[0].id, s = (await api('demo.files')).find((x) => /\.xml$/i.test(x.name)); await drop([file(s)])
  await wait(() => btn('importieren', $('.modal-foot') ?? undefined), 'Import'); await click('importieren', '.modal-foot'); await wait(() => !$('.modal'), 'importiert'); await sleep(400)
  check(/Anschrift/.test($('.next-step').textContent), 'Danach ist nur die Anschrift offen')
  await api('company.update', { company: c, street: 'Probeweg 1', city: 'Musterstadt' }); await nav('Kontakte'); await nav('Übersicht'); check(/Anschrift/.test($('.next-step')?.textContent ?? ''), 'Straße und Ort allein genügen nicht')
  await api('company.update', { company: c, zip: '12345', tax_no: '99/815/00000', city: '' }); await nav('Kontakte'); await nav('Übersicht'); await nav('Einstellungen'); await fill('Ort', 'Musterstadt'); await wait(() => /Sicherung einrichten/.test($('.next-step')?.textContent ?? ''), 'Sicherung ist der letzte Schritt'); await api('vault.setup', { pass: (await api('vault.code')).code, targets: [(await api('vault.detect'))[0].path] }); await nav('Kontakte'); window.dispatchEvent(new Event('bp-changed')); await wait(() => !$('.next-step'), 'fertig'); await nav('Übersicht'); check(!$('.setup') && !!$('.chart'), 'Alles erledigt: Führung verschwindet, die normale Übersicht ist da')
})
await step('Zweite Firma', async () => {
  const docs = async () => (await api('doc.list', { company: 1 })).length, before = await docs()
  $('.company > button').click(); await sleep(150); await click('Neue Firma', '.company .menu'); await head('Wie heißt deine Firma'); check(!btn('Zurück', $('.start')), 'Gleicher Ablauf, ohne Willkommen')
  await dropOn($('.start'), [file((await api('demo.files')).filter((x) => /\.pdf$/i.test(x.name))[1])]); await sleep(1500); check(await docs() === before, 'Datei während der Fragen landet nicht in der alten Firma')
  await fill('Name der Firma', 'Zweitprojekt'); await click('Weiter'); await answer('Ja'); await click('Weiter'); await head('Wie oft'); $('.start .check input').click(); await answer('Jedes Quartal'); await click('Zurück'); await head('Schreibst du Umsatzsteuer'); await answer('Nein, ich bin Kleinunternehmer'); await click('Weiter'); await head('Steuerberatung'); await answer('Nein'); await click('Weiter'); await head('Bankkonto'); const l = await wait(() => btn('Später eintragen'), 'Knopf'); l.click(); l.click(); await head('startklar'); await sleep(500); check((await api('bootstrap')).companies.length === 2, 'Doppelklick legt nur eine Firma an')
  const z = (await api('bootstrap')).companies[1]; check(z.small_business === 1 && z.vat_method === 'soll' && z.vat_period === 'quartal', 'Antwort geändert: keine alte Ist-Versteuerung übrig')
  await click('Später, erst zur Übersicht'); await wait(() => /Zweitprojekt/.test($('.company').textContent) && $('.setup'), 'zweite Firma')
  check(/Ersten Beleg hochladen/.test($('.setup .next').textContent) && !$('.chart'), 'Neue Firma zeigt nur die ersten Schritte, keine leeren Diagramme')
  await click('Liste ausblenden'); await wait(() => !$('.setup') && $('.chart'), 'ausgeblendet'); check(!$('.next-step'), 'Führung lässt sich ausblenden')
})
await step('Firmenwechsel beim Hochladen', async () => {
  const [a, b] = (await api('bootstrap')).companies, count = async (c) => (await api('doc.list', { company: c.id })).length, before = [await count(a), await count(b)]
  const files = (await api('demo.files')).filter((x) => /\.(pdf|png|jpe?g)$/i.test(x.name)).slice(-3).map(file); check(files.length === 3, 'Drei Belege zum Hochladen: ' + files.map((x) => x.name).join(', '))
  await drop(files)
  $('.company > button').click(); await sleep(60); btn(a.name, $('.company .menu')).click()
  await wait(() => $('.company').textContent.includes(a.name), 'gewechselt'); await wait(() => /vorigen Firma/.test(toast()), 'Hinweis nach dem Wechsel', 60000)
  check(await count(a) === before[0] && await count(b) === before[1] + 3, 'Alle drei Belege bleiben in der Firma, in der sie abgelegt wurden')
})
await step('Bankkonto berichtigen', async () => {
  await nav('Bank'); (await wait(() => $('.bank-slot > .icon-btn'), 'Stift am Konto')).click(); await wait(() => $('.modal'), 'Fenster')
  await fill('Kontostand zu Beginn', '3.000,00', '.modal'); await click('Speichern', '.modal-foot'); await wait(() => !$('.modal'), 'gespeichert')
  check((await api('bank.list', { company: (await api('bootstrap')).companies[0].id }))[0].opening === 300000, 'Anfangsbestand lässt sich nachträglich ändern')
})
await end()
