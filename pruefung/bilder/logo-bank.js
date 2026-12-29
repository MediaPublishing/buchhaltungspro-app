// Bilder zum Logo und zu vielen Bankkonten. `BILD` steht davor: bank-5, bank-8, logo-leer, logo oder rechnung. Aufruf über pruefung/bilder-logo-bank.sh.
const api = (method, params = {}) => inv('api', { method, params: { company: 1, ...params } })
document.head.append(Object.assign(document.createElement('style'), { textContent: '*, *::before, *::after { animation: none !important; transition: none !important }' }))
const zahl = +BILD.slice(5)
await step(BILD, async () => {
  await click('Meine Firma einrichten'); await fill('Name der Firma', 'Prüfwerk Moser'); await click('Weiter'); await click('Ja', '.answers'); await click('Weiter'); await click('Weiter'); await click('Nein', '.answers'); await click('Weiter'); await click('Später eintragen'); await click('Später, erst zur Übersicht'); await wait(() => $('.setup'), 'Übersicht')
  await api('company.update', { owner: 'Mia Moser', street: 'Prüfweg 2', zip: '12345', city: 'Musterdorf', tax_no: '12/345/67890' })
  const c = Object.assign(document.createElement('canvas'), { width: 640, height: 200 }), g = c.getContext('2d')
  g.fillStyle = '#d9480f'; g.beginPath(); g.arc(100, 100, 94, 0, 7); g.fill(); g.fillStyle = '#1b3a57'; g.font = 'bold 120px sans-serif'; g.fillText('Moser', 225, 140)
  if (/^(logo|rechnung)$/.test(BILD)) await api('logo.set', { b64: c.toDataURL('image/png').split(',')[1] })
  const namen = ['Geschäftskonto', 'Rücklagen für die Steuer', 'Tagesgeld', 'Onlinebank', 'Projektkonto Neubau Werkstatt', 'Kreditkarte', 'Fremdwährung', 'Kautionen']
  for (let i = 0; i < (zahl || 0); i++) {
    const b = await api('bank.save', { name: namen[i], opening: 123456 * (i + 1), opening_date: '2026-01-01' })
    await api('tx.import', { bank_id: b.id, name: 'a.csv', b64: btoa(`Buchungstag;Name;Verwendungszweck;Betrag\n0${i + 1}.02.2026;Laden ${i + 1};Einkauf;-${i + 1}0,00\n`) })
  }
  if (BILD === 'rechnung') {
    const k = await api('contact.save', { name: 'Kundin Beispiel', is_customer: true, street: 'Hauptweg 1', zip: '54321', city: 'Beispielort', country: 'DE' })
    await api('invoice.save', { kind: 'rechnung', contact_id: k.id, date: '2026-12-01', service_date: '2026-12-01', due_date: '2026-12-15', tax_mode: 'regel', items: [{ text: 'Beratung', qty: 1000, unit: 'Std.', price: 10000, rate: 19 }] })
    await nav('Rechnungen'); (await wait(() => $$('.list tbody tr')[0], 'Entwurf')).click(); await wait(() => $('.sheet img'), 'Vorschau', 30000)
  } else if (zahl) { await nav('Bank'); await wait(() => $$('.bank-slot').length === zahl, 'Konten') } else {
    await nav('Einstellungen'); await wait(() => (BILD === 'logo' ? $('.logo-preview img') : $('.logo-card')), 'Logo'); $('.logo-card').scrollIntoView({ block: 'center' })
  }
})
document.activeElement?.blur(); await sleep(700); await end()
