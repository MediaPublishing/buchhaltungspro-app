// Neuer Nutzer ohne Firma, Aufruf mit --fresh: Die Frage wartet auf das Ende der Einrichtung und auf andere Fenster. Antwort: Nein.
const kopf = (t) => wait(() => $('.start h1')?.textContent.includes(t), 'Schritt „' + t + '“')
const antwort = async (t) => { (await wait(() => $$('.start [role=radio]').find((x) => (x.querySelector('b') ?? x).textContent.trim() === t), 'Antwort ' + t)).click(); await sleep(200) }

await step('Einrichtung', async () => {
  await kopf('Willkommen'); await click('Meine Firma einrichten'); await kopf('Wie heißt deine Firma'); await sleep(10000); check($('.start') && !updateFrage(), 'Während der Einrichtung fragt die App nicht')
  await fill('Name der Firma', 'Atelier Nordwind'); await click('Weiter'); await kopf('Schreibst du Umsatzsteuer'); await antwort('Nein, ich bin Kleinunternehmer'); await click('Weiter')
  await kopf('Steuerberatung'); await antwort('Nein'); await click('Weiter'); await kopf('Bankkonto'); await click('Später eintragen'); await kopf('startklar'); await sleep(2500); check(!updateFrage(), 'Auch nicht auf der letzten Seite')
  await click('Später, erst zur Übersicht')
})
await step('Anderes Fenster', async () => {
  // Sofort die Rückmeldung öffnen, bevor die Frage kommt
  await wait(() => $('.foot-row'), 'Übersicht'); btn('Rückmeldung', $('.foot-row')).click(); await wait(() => $('.feedback'), 'Rückmeldung'); await sleep(4000)
  check($$('.modal').length === 1 && !updateFrage(), 'Über einem anderen Fenster erscheint sie nicht')
  await key('Escape'); await wait(() => !$('.feedback'), 'Rückmeldung zu'); await wait(updateFrage, 'Frage'); check($$('.modal').length === 1, 'Danach kommt sie')
})
await step('Nein', async () => {
  await click('Nein, ich suche selbst'); await wait(() => !updateFrage(), 'beantwortet'); check((await updateAntwort()) === 'nein', 'Das Nein ist gespeichert'); await sleep(10000); check((await inv('update_check', { auto: true })) === null, 'Danach sucht die App nicht von selbst')
})
await end()
