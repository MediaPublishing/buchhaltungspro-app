// Ein ganzes Update mit der Demo-Firma. Nur über pruefung/update-echt.sh starten, das stellt Schlüssel, Pakete und Server bereit.
const suche = (auto) => inv('update_check', { auto })
const card = async () => { await nav('Einstellungen'); await click('Sicherung und Daten'); return wait(() => $('#updates input'), 'Updates') }
const firma = async () => (await inv('api', { method: 'bootstrap', params: {} })).companies[0].name
let gut = false

await step('Suche', async () => {
  await wait(updateFrage, 'Frage nach der täglichen Suche'); await click('Nein, ich suche selbst'); await wait(() => !updateFrage(), 'beantwortet'); check((await suche(true)) === null, 'Nach „Nein“ sucht die App nicht von selbst')
  // Die Suche beim Start soll vorbei sein, sonst käme sie der eigenen zuvor
  await sleep(9000); const box = await card(); check(!box.checked, 'Der Schalter ist aus'); box.click(); await wait(() => $('#updates input').checked, 'an')
  const f = await suche(true); check(f?.version === '9.9.9', 'Eingeschaltet findet sie die neue Version'); gut = f.notes.startsWith('Richtig')
  check((await suche(true)) === null, 'Am selben Tag fragt sie nicht noch einmal')
  await nav('Übersicht'); await card(); await wait(() => /Zuletzt gesucht am/.test($('#updates').textContent), 'letzte Suche'); check($('#updates input').checked, 'Der Schalter ist an, die letzte Suche steht da')
})

await step('Link zu GitHub Issues', async () => {
  await click('Rückmeldung', '.foot-row'); const b = await wait(() => btn('Fehler und Ideen auf GitHub', $('.feedback') ?? document.createElement('i')), 'Link'); check(/öffentlich/.test($('.feedback').textContent), 'Der Link sagt, dass dort alles öffentlich ist'); b.click(); await key('Escape'); await wait(() => !$('.modal'), 'zu')
})

await step('Einspielen', async () => {
  await card(); await click('Jetzt suchen', '#updates'); await wait(() => /Neue Version 9\.9\.9/.test($('.modal')?.textContent), 'Fenster'); check(/Signatur|signiert/.test($('.update .notes').textContent), 'Die Neuerungen stehen im Fenster')
  await click('Später', '.modal-foot'); await wait(() => !$('.modal'), 'zu'); check(btn('Version 9.9.9 ist da', $('aside')), 'Wer später sagt, findet das Update in der Seitenleiste')
  await click('Version 9.9.9 ist da', 'aside'); await click('Jetzt aktualisieren', '.modal-foot')
  if (gut) { await wait(() => /Version 9\.9\.9 ist da/.test($('.modal')?.textContent), 'eingespielt', 60000); check(/Stand-vor-Update/.test($('.modal').textContent), 'Die Sicherung davor wird genannt'); check(!btn('Version 9.9.9 ist da', $('aside')), 'Danach ist der Hinweis in der Leiste weg') }
  else { await wait(() => $('.update .notice.bad'), 'Absage', 60000); check(/Signatur.*verworfen.*unverändert/.test($('.update .notice.bad').textContent), 'Falsch signiert: ' + $('.update .notice.bad').textContent); check(btn('Noch einmal versuchen', $('.modal')) && btn('Später', $('.modal')), 'Es geht weiter wie bisher') }
  check((await firma()).length > 0, 'Die Buchhaltung ist weiter offen und lesbar')
})
await end()
