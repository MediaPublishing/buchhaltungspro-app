// Umstieg von anderen Programmen: Kontakte, Anfangsbestände, offene Posten, DATEV-Stapel, Rücknahme.
// Braucht den Schalter --fresh.
const api = (method, params = {}) => inv('api', { method, params })
/** Text als Datei in Windows-1252, so speichern viele alte Programme */
const ansi = (name, text) => new File([Uint8Array.from([...text], (c) => (c === '€' ? 128 : c.charCodeAt(0)))], name)
const KONTAKTE = 'Firma;Kontakttyp;Konto;Straße;PLZ;Ort;IBAN\nMüller & Söhne GmbH;Kunde;10007;Königsweg 5;01067;Dresden;\nÄpfelbach KG;Lieferant;70003;Größe 1;50667;Köln;DE02120300000000202051\n;Kunde;;;;;\nMÜLLER & SÖHNE GmbH;Kunde;;;;;\n'
const SUSA = 'Konto;Bezeichnung;Saldo\n1200;Sparkasse Köln;12.345,67 S\n1000;Kasse;150,00 S\n0800;Gezeichnetes Kapital;12.495,67 H\n'
const POSTEN = 'Art;Kontakt;Rechnungsnummer;Datum;Fällig;Offen;Steuersatz\nKunde;Müller & Söhne GmbH;R-100;15.11.2025;29.11.2025;1.190,00;19 %\nLieferant;Äpfelbach KG;B-7;01.12.2025;;238,00;19 %\n'
const open = async () => { await nav('Einstellungen'); await click('Sicherung und Daten'); await click('Daten übernehmen'); await wait(() => title() === 'Umstieg', 'Umstieg') }
const pick = async (t) => { const b = await wait(() => $$('.pick .choice').find((x) => x.querySelector('b').textContent === t), 'Art ' + t); b.click(); await sleep(150) }
const give = async (f) => { await drop([f]); await wait(() => $('.steps .on')?.textContent !== '1Datei wählen' || $('.notice.bad'), 'Datei gelesen') }
const next = async () => { await click('Weiter zur Prüfung'); await wait(() => $('.verdict'), 'Prüfung') }
const verdict = () => $$('.verdict > div').map((d) => d.textContent)
const take = async () => { await click('übernehmen', '.takeover-foot'); await wait(() => $('.takeover-done'), 'Übernahme', 30000) }
const again = async () => { await click('Weitere Datei übernehmen'); await wait(() => $('.pick'), 'Auswahl') }
const undo = async (row) => { row.querySelector('button').click(); await click('Rückgängig machen', '.modal-foot'); await wait(() => /zurückgenommen/i.test(toast()), 'Rücknahme') }
let co = 0

await step('Einrichtung', async () => {
  await click('Meine Firma einrichten'); await fill('Name der Firma', 'Umzugswerk Grün'); await click('Weiter'); await click('Ja', '.answers'); await click('Weiter'); await click('Weiter'); await click('Nein', '.answers'); await click('Weiter'); await click('Später eintragen'); await click('Später, erst zur Übersicht')
  await wait(() => $('.next-step'), 'Übersicht'); co = (await api('bootstrap')).companies[0].id
  check(btn('Daten übernehmen', $('main')), 'Die ersten Schritte bieten den Umstieg an')
})

await step('Kontakte mit Umlauten, Fehler und Dublette', async () => {
  await open(); await give(ansi('kontakte alt.csv', KONTAKTE))
  check($('.steps .on').textContent.includes('Spalten zuordnen') && field('Firma').selectedOptions[0].textContent === 'Firma' && field('Ort').selectedOptions[0].textContent === 'Ort', 'Spalten sind schon zugeordnet')
  check(/Müller & Söhne/.test($('.columns').textContent), 'Das Beispiel zeigt Umlaute richtig')
  await type(field('Firma'), ''); await wait(() => /Ordne noch zu/.test($('main').textContent), 'Hinweis'); check(!btn('Weiter zur Prüfung'), 'Ohne Pflichtspalte geht es nicht weiter')
  await type(field('Firma'), '0'); await wait(() => btn('Weiter zur Prüfung'), 'wieder frei'); await next()
  const v = verdict(); check(v[0].startsWith('2') && v[1].startsWith('1') && v[2].startsWith('1'), 'Zwei bereit, ein Fehler, eine Dublette: ' + v.slice(0, 3).join(', '))
  check(!btn('übernehmen', $('.takeover-foot')), 'Mit Fehlern bleibt die Übernahme gesperrt')
  check((await api('contact.list', { company: co })).length === 0, 'Die Vorschau hat nichts gespeichert')
  $('.check-line input').click(); await sleep(200); await take()
  check(/Stand-vor-Import/.test($('.takeover-done').textContent), 'Die Sicherung davor wird genannt')
  const l = await api('contact.list', { company: co }); check(l.some((k) => k.name === 'Äpfelbach KG' && k.city === 'Köln') && l.length === 2, 'Zwei Kontakte mit richtigen Umlauten')
})

await step('Import rückgängig machen', async () => {
  await undo($$('.past tbody tr')[0]); check((await api('contact.list', { company: co })).length === 0, 'Alle Kontakte sind wieder weg'); check(/zurückgenommen am/.test($('.past').textContent), 'Die Liste vermerkt die Rücknahme')
  await again(); await give(ansi('kontakte alt.csv', KONTAKTE)); await next(); $('.check-line input').click(); await sleep(200); await take(); check((await api('contact.list', { company: co })).length === 2, 'Danach lässt sich dieselbe Datei neu übernehmen')
})

await step('Anfangsbestände mit Summenprobe', async () => {
  await again(); await pick('Anfangsbestände'); await give(ansi('susa.csv', SUSA.replace('1000;Kasse;150,00 S\n', ''))); await next()
  check(/Differenz 150,00/.test(verdict().join()) && !btn('übernehmen', $('.takeover-foot')), 'Eine Differenz sperrt die Übernahme')
  await click('Von vorn beginnen'); await give(ansi('susa.csv', SUSA)); await next(); check(/Soll gleich Haben/.test(verdict().join()), 'Vollständig geht die Summenprobe auf'); await take()
  const y = new Date().getFullYear(), r = await api('report', { company: co, id: 'konto', account: '1200', from: `${y}-01-01`, to: `${y}-12-31` }); check(r.meta.balance === 1234567, 'Der Bankbestand steht im neuen Jahr')
})

await step('Offene Posten', async () => {
  await again(); await pick('Offene Posten'); await give(ansi('offene posten.csv', POSTEN)); await next(); check(/1\.190,00/.test(verdict().join()) && /238,00/.test(verdict().join()), 'Forderungen und Verbindlichkeiten stehen getrennt'); await take()
  await click('Ansehen', '.takeover-done'); await wait(() => /R-100/.test($('main').textContent), 'Offene Posten'); check(/B-7/.test($('main').textContent), 'Beide stehen in den offenen Posten')
})

await step('DATEV-Buchungsstapel', async () => {
  const demo = (await api('company.create', { demo: true, chart: 'SKR03' })).id, y = '2026'
  const x = await api('datev.export', { company: demo, from: `${y}-01-01`, to: `${y}-12-31` }), n = (await api('datev.preview', { company: demo, from: `${y}-01-01`, to: `${y}-12-31` })).count
  await open(); await pick('Buchungen'); check($('[data-check=datev]') && /nicht amtlich geprüft/.test($('[data-check=datev]').textContent), 'DATEV ist als nicht amtlich geprüft gekennzeichnet')
  await give(file(x)); check($('.steps .on').textContent.includes('Prüfen'), 'Beim DATEV-Stapel entfällt die Zuordnung'); check(verdict()[0].startsWith(String(n)) && /Soll gleich Haben/.test(verdict().join()), `${n} Buchungen bereit, Summenprobe stimmt`)
  await take(); const r = (await api('journal', { company: co, from: `${y}-01-01`, to: `${y}-12-31` })); check(r.length > 20, `${r.length} Buchungen im Journal`)
  await undo($$('.past tbody tr')[0]); const z = (await api('journal', { company: co, from: `${y}-01-01`, to: `${y}-12-31` })); check(z.length < 8, 'Nach der Rücknahme sind nur die früheren Buchungen da: ' + z.length)
})

await step('Unlesbare Datei', async () => {
  await again().catch(() => open()); await give(new File([new Uint8Array([37, 80, 68, 70, 45, 49])], 'liste.pdf')); check($('.notice.bad') && $('.steps .on').textContent.includes('Datei wählen'), 'Eine falsche Datei wird erklärt: ' + $('.notice.bad')?.textContent)
})
await end()
