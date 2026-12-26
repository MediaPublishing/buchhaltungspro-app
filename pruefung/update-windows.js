// Ein ganzes Update unter Windows. Nur über pruefung/windows_update.py starten, das stellt Schlüssel, Paket und Server bereit.
// Klappt es, beendet das Installationsprogramm die App. Den Rest prüft deshalb windows_update.py.
await step('Einspielen', async () => {
  const v = (await inv('update_status')).version
  await nav('Einstellungen'); await click('Sicherung und Daten'); await wait(() => btn('Jetzt suchen', $('#updates') ?? document.createElement('i')), 'Knopf')
  await click('Jetzt suchen', '#updates'); await wait(() => /Neue Version 9\.9\.9/.test($('.modal')?.textContent), 'Fenster', 45000)
  check(true, `Version ${v} findet 9.9.9`); await log('BEREIT')
  await click('Jetzt aktualisieren', '.modal-foot')
  await wait(() => $('.update .notice.bad'), 'Absage', 120000)
  await log('ABSAGE ' + $('.update .notice.bad').textContent)
})
await log('FERTIG')
