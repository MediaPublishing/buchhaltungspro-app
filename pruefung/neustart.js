// Zweiter Start mit demselben Datenordner: alles muss noch da sein.
await step('Nach dem Neustart', async () => {
  await wait(() => $('.figures'), 'Übersicht'); await sleep(400)
  await log('MERKE ' + JSON.stringify({ bank: $('.figures b').textContent, belege: badge('Belegeingang'), aufgaben: badge('Aufgaben') }))
  await nav('Rechnungen'); check($('main').textContent.includes(NEUE_NR), `Rechnung ${NEUE_NR} noch da`)
  await nav('Buchungen'); check(/30\.11\.2026/.test($('.page-head').textContent), 'Festschreibung erhalten')
  await $('.company > button').click(); await sleep(150); check(/Werkstatt Probe/.test($('.company .menu').textContent), 'zweite Firma noch da')
})
await end()
