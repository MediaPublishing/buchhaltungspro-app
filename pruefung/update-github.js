// Sucht wirklich bei GitHub. Die neueste Version sagt, dass sie das ist, eine ältere bekommt das Update angeboten. Nur über pruefung/update-github.sh starten.
await step('Suche bei GitHub', async () => {
  await wait(updateFrageBereit, 'Frage nach der täglichen Suche'); await click('Nein, ich suche selbst'); await wait(() => !updateFrage(), 'beantwortet')
  const v = (await inv('update_status')).version
  await nav('Einstellungen'); await click('Sicherung und Daten'); await wait(() => btn('Jetzt suchen', $('#updates') ?? document.createElement('i')), 'Knopf')
  await click('Jetzt suchen', '#updates'); await wait(() => /neueste Version/.test(toast()) || /Neue Version/.test($('.modal')?.textContent) || $('.update .notice.bad'), 'Antwort', 45000)
  await log('ERGEBNIS ' + v + ': ' + (/neueste Version/.test(toast()) ? toast() : ($('.modal') ?? $('.update .notice.bad')).textContent).slice(0, 160))
  check(!$('.update .notice.bad'), 'Keine Störung')
})
await end()
