// Schlüssel oder Adresse fehlt: keine Frage, kein Knopf, keine Suche
await step('Nicht eingerichtet', async () => {
  check(!(await inv('update_status')).ready, 'Updates sind nicht eingerichtet'); await sleep(11000); check(!updateFrage(), 'Die Frage erscheint nicht')
  await nav('Einstellungen'); await click('Sicherung und Daten'); await wait(() => $('#updates'), 'Updates'); check(!btn('Jetzt suchen', $('#updates')), 'Es gibt keinen Knopf zum Suchen')
})
await end()
