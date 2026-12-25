// Umsatzsteuer-Status: steuerfreier Beruf im Einstieg, § 13b ohne Vorsteuerabzug, Rechnung, Wechsel in den Einstellungen.
// Braucht den Schalter --fresh.
const api = (method, params = {}) => inv('api', { method, params })
const head = (t) => wait(() => $('.start h1')?.textContent.includes(t), 'Frage „' + t + '“')
const answer = async (t) => { const b = await wait(() => $$('.start [role=radio]').find((x) => (x.querySelector('b') ?? x).textContent.trim() === t), 'Antwort ' + t); b.click(); await sleep(200) }
const options = (el) => [...el.options].map((o) => o.value)
let co = 0

await step('Einstieg mit steuerfreiem Beruf', async () => {
  await click('Meine Firma einrichten'); await fill('Name der Firma', 'Praxis Birkenweg'); await click('Weiter'); await head('Schreibst du Umsatzsteuer')
  check($$('.answers [role=radio]').length === 3, 'Drei Antworten: Ja, Kleinunternehmer, steuerfrei')
  check(!field('Was trifft auf dich zu?'), 'Die Zusatzfrage erscheint erst bei „steuerfrei“')
  await answer('Nein, meine Leistung ist steuerfrei'); await click('Weiter'); await sleep(150)
  check(/was auf dich zutrifft/.test($('.start-error').textContent), 'Ohne Grund geht es nicht weiter')
  await type(field('Was trifft auf dich zu?'), '14'); await click('Weiter'); await head('Steuerberatung')
  check(/von 4/.test($('.progress').textContent), 'Keine Frage zur Voranmeldung')
  await answer('Nein'); await click('Weiter'); await head('Bankkonto'); await click('Später eintragen'); await head('startklar'); await click('Später, erst zur Übersicht')
  await wait(() => $('.next-step'), 'Übersicht'); const c = (await api('bootstrap')).companies[0]; co = c.id
  check(c.vat_exempt === '14' && c.small_business === 0, 'Befreiung ist gespeichert, kein Kleinunternehmer')
})

await step('Übersicht', async () => {
  await click('Liste ausblenden'); await wait(() => $('.figures'), 'Kennzahlen')
  check(/keine/.test($('.figures').textContent) && /steuerfrei nach § 4 UStG/.test($('.figures').textContent), 'Kachel Umsatzsteuer: keine, steuerfrei nach § 4 UStG')
})

await step('Leistung aus dem Ausland', async () => {
  const all = (await api('demo.files')).filter((x) => /\.pdf$/i.test(x.name)), f = all.find((x) => /nimbus/i.test(x.name)); check(!!f, 'Beispielbeleg einer EU-Leistung vorhanden: ' + (f?.name ?? all.map((x) => x.name).join(', ')))
  await drop([file(f)]); await wait(() => $('.doc-form .position select'), 'Beleg', 60000); await sleep(400)
  const s = $('.position select')
  check(s.value === 'RCEU19X' && /3143/.test($('.position input').value), 'Vorschlag: 3143 mit § 13b ohne Abzug')
  check(/§ 13b/.test($('.reasons').textContent), 'Begründung nennt § 13b: ' + $('.reasons').textContent.slice(-150))
  check(!/Die App bucht sie nicht/.test($('.doc-form').textContent), 'Kein Hinweis mehr, dass die App die Steuer nicht bucht')
  const d = (await api('doc.list', { company: co, status: 'neu' }))[0], month = d.doc_date.slice(0, 7)
  await click('Buchen', '.doc-form'); await sleep(600)
  const r = await api('report', { company: co, id: 'ustva', from: month + '-01', to: month + '-28' })
  check(r.meta.due === Math.round(d.gross * 0.19) && r.meta.input === 0, `Steuer ${r.meta.due} auf ${d.gross} geschuldet, nichts abgezogen`)
  check(r.notes.some((n) => /§ 18 Abs\. 4a/.test(n)), 'Die Vorschau sagt, dass für diesen Zeitraum eine Voranmeldung fällig ist')
})

await step('Schlüssel in der Auswahl', async () => {
  const f = (await api('demo.files')).filter((x) => /\.pdf$/i.test(x.name) && !/nimbus/i.test(x.name))[0]
  await nav('Belegeingang'); await drop([file(f)]); await wait(() => $('.doc-form .position select'), 'Beleg', 60000); await sleep(400)
  const i = $('.position input[role=combobox]'); i.focus(); await type(i, '4930'); await key('Enter'); await sleep(500)
  const o = options($('.position select')); check(o.includes('RCEU19X') && !o.includes('VST19') && !o.includes('RCEU19'), 'Zur Wahl stehen nur Schlüssel ohne Vorsteuerabzug: ' + o.join(', '))
})

await step('Rechnung', async () => {
  await nav('Rechnungen'); await key('n', { metaKey: true }); await wait(() => field('Umsatzsteuer'), 'Formular')
  check(field('Umsatzsteuer').value === 'befreit' && !options(field('Umsatzsteuer')).includes('regel') && !options(field('Umsatzsteuer')).includes('klein'), 'Neue Rechnung ist steuerfrei nach § 4 UStG')
  check(!$('.item-row select'), 'Kein Steuersatz je Position')
})

await step('Einstellungen', async () => {
  await nav('Einstellungen'); const f = await wait(() => field('Umsatzsteuer auf deinen Rechnungen'), 'Auswahl')
  check(f.value === '14' && !field('Besteuerung') && !!field('Voranmeldung'), 'Die Befreiung steht in den Einstellungen')
  await type(f, 'klein'); await sleep(500); let c = (await api('bootstrap')).companies[0]; check(c.small_business === 1 && c.vat_exempt === '', 'Wechsel zu Kleinunternehmer')
  await type(field('Umsatzsteuer auf deinen Rechnungen'), 'regel'); await sleep(500); c = (await api('bootstrap')).companies[0]; check(c.small_business === 0 && c.vat_exempt === '' && !!field('Besteuerung'), 'Wechsel zu „Ja, 19 % oder 7 %“')
  await nav('Protokoll'); check(/Steuerbefreiung nach § 4 UStG/.test($('main').textContent) && !/vat_exempt/.test($('main').textContent), 'Das Protokoll nennt den Wechsel in Klartext')
})
await end()
