// Bei GitHub liegt noch keine Datei für Updates: klare Meldung, kein „neueste Version“, die App läuft weiter. Nur über pruefung/update-ohne-datei.sh starten.
await step('Suche ohne Datei bei GitHub', async () => {
  await wait(updateFrage, 'Frage nach der täglichen Suche'); await click('Ja, täglich suchen'); await wait(() => !updateFrage(), 'beantwortet')
  // Die Suche nach dem Ja läuft von selbst und bleibt still
  await sleep(6000); check(!/neueste Version/.test(toast()), 'Die tägliche Suche behauptet nichts: ' + (toast() || 'keine Meldung'))
  await nav('Einstellungen'); await click('Sicherung und Daten'); await wait(() => btn('Jetzt suchen', $('#updates') ?? document.createElement('i')), 'Knopf')
  await click('Jetzt suchen', '#updates'); await wait(() => /GitHub antwortet nicht/.test(document.body.textContent), 'Meldung', 45000)
  check(!/neueste Version/.test(toast()), 'Von Hand: ' + toast())
  check(!/Zuletzt gesucht/.test($('#updates').textContent), 'Eine gescheiterte Suche steht nicht als erledigt da')
  await nav('Übersicht'); check((await inv('api', { method: 'bootstrap', params: {} })).companies.length > 0, 'Die App läuft normal weiter')
})
await end()
