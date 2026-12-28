// Bilder für Österreich und die Schweiz. Aufruf mit --fresh --region AT oder CH über pruefung/bilder-land.sh.
// Welche Ansicht am Ende steht, sagt der Name des Datenordners: einstieg, steuer, einstellungen, uebersicht oder umsatzsteuer.
const api = (method, params = {}) => inv('api', { method, params })
const region = (await api('bootstrap')).land_vorgabe, ziel = BILD
// Verdeckte Fenster halten Einblendungen an, das Bild wäre dann leer
document.head.append(Object.assign(document.createElement('style'), { textContent: '*, *::before, *::after { animation: none !important; transition: none !important }' }))
const weiter = async (t) => { await click('Weiter', '.start'); await wait(() => $('.start h1')?.textContent.includes(t), t) }
await click('Meine Firma einrichten'); await wait(() => field('Name der Firma'), 'Firma'); await fill('Name der Firma', region === 'CH' ? 'Atelier Seeblick' : 'Atelier Donaublick')
if (ziel !== 'einstieg') {
  await weiter(region === 'CH' ? 'MWST' : 'Umsatzsteuer')
  $$('.start .choice')[0].click(); await sleep(200)
}
if (!['einstieg', 'steuer'].includes(ziel)) {
  await weiter(region === 'CH' ? 'Wie rechnest' : 'Wie oft'); await weiter('Bankkonto'); await click('Später eintragen'); await wait(() => btn('Später, erst zur'), 'fertig'); await click('Später, erst zur'); await wait(() => $('.setup'), 'Übersicht')
  const c = (await api('bootstrap')).companies[0].id, jahr = new Date().getFullYear(), monat = new Date().getMonth() + 1, tag = (m, d) => `${jahr}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`
  await api('bank.save', { company: c, name: 'Geschäftskonto', iban: '', opening: 1245000, opening_date: tag(1, 1) }); await click('Liste ausblenden')
  const [erloes, buero, telefon, ust, vst] = region === 'CH' ? ['3200', '6500', '6510', 'CUST81', 'CVST81I'] : ['4000', '7600', '7380', 'AUST20', 'AVST20'], f = region === 'CH' ? 1081 : 1200
  for (let m = 1; m <= monat; m++) {
    await api('cash.book', { company: c, kind: 'einnahme', date: tag(m, 1), amount: f * (180 + ((m * 37) % 90)), account: erloes, tax: ust, text: 'Verkauf im Atelier', reference: '' })
    await api('cash.book', { company: c, kind: 'ausgabe', date: tag(m, 1), amount: f * (40 + ((m * 23) % 50)), account: m % 3 ? buero : telefon, tax: vst, text: m % 3 ? 'Büromaterial' : 'Telefon', reference: '' })
  }
  await nav(ziel === 'einstellungen' ? 'Einstellungen' : 'Kontakte')
  if (ziel === 'uebersicht') await nav('Übersicht')
  if (ziel === 'umsatzsteuer') { await nav('Auswertungen'); await click(region === 'CH' ? 'MWST' : 'Umsatzsteuer', '.filters'); await wait(() => $('.report-table'), 'Auswertung') }
  if (ziel === 'kasse') await nav('Kassabuch')
}
document.activeElement?.blur(); await sleep(600); await end()
