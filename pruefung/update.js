// Link zu GitHub und Updates in der ausgelieferten Fassung: Der Link geht ohne Schlüssel, die Suche fragt ohne Schlüssel nicht. Mit der Demo-Firma.
const nein = (p) => p.then(() => '', String)
const card = async () => { await nav('Einstellungen'); await click('Sicherung und Daten'); return wait(() => $('#updates'), 'Updates') }
let ready = false

await step('Updates in den Einstellungen', async () => {
  const c = await card(); check(/Du nutzt Version \d+\.\d+\.\d+/.test(c.textContent), 'Die eigene Version steht da: ' + c.querySelector('p').textContent)
  ready = (await inv('update_status')).ready
  if (!ready) {
    check(/noch keine Updates eingerichtet/.test(c.textContent) && !btn('Jetzt suchen', c), 'Ohne Schlüssel steht dort warum, und kein Knopf zum Suchen')
    check(/von Hand/.test(await nein(inv('update_check', { auto: true }))) && /von Hand/.test(await nein(inv('update_check', { auto: false }))), 'Auch direkt aufgerufen fragt die App nicht')
  }
  check(/fragt die App bei GitHub/.test(c.textContent) && /nichts aus deiner Buchhaltung/.test(c.textContent), 'Was die Suche überträgt, steht daneben')
  const box = () => $('#updates input')
  if (!ready) { await sleep(4000); check(!updateFrage(), 'Ohne Schlüssel erscheint die Frage nach der täglichen Suche nicht') }
  check(!box().checked && (await updateAntwort()) === 'offen', 'Ohne Zustimmung ist der Schalter aus')
  // Der Haken erscheint erst, wenn der Wert gespeichert ist
  for (const [an, wert] of [[true, 'ja'], [false, 'nein'], [true, 'ja']]) {
    box().click(); await wait(() => box().checked === an, 'umgeschaltet'); check((await updateAntwort()) === wert, `Schalter ${an ? 'an' : 'aus'}: gespeichert ist „${wert}“`)
  }
  const sperre = speichernScheitert(); let gesprungen = false
  box().click(); for (let i = 0; i < 100 && !/gesperrt/.test(toast()); i++) { gesprungen ||= !box().checked; await sleep(20) }
  sperre.ende(); check(sperre.zahl === 1 && /ließ sich nicht speichern.*gesperrt/.test(toast()), 'Scheitert das Speichern, sagt die App es: ' + toast())
  check(!gesprungen && box().checked && (await updateAntwort()) === 'ja', 'Der Schalter zeigt die ganze Zeit den gespeicherten Wert')
  check(!!btn('Alle Versionen ansehen', $('#updates')), 'Von Hand geht es zu allen Versionen')
  check(/suche zuerst/.test(await nein(inv('update_install'))), 'Ohne gefundene Version lässt sich nichts einspielen')
  check(/Suche nach Updates/.test($('main').textContent), 'Die Datenschutzbeschreibung nennt die Suche')
})

await step('Link zu GitHub', async () => {
  await click('Rückmeldung', '.foot-row'); await wait(() => $('.feedback'), 'Rückmeldung')
  const b = btn('Fehler und Ideen auf GitHub', $('.feedback')); check(b, 'Der Link zu den Issues ist da, auch ohne Schlüssel'); check(/öffentlich.*nichts aus deiner Buchhaltung/.test($('.feedback').textContent), 'Daneben steht, dass dort alles öffentlich ist und keine Buchhaltungsdaten hineingehören')
  check(!(await nein(inv('open_page', { page: 'issues' }))) && !(await nein(inv('open_page', { page: 'versionen' }))), 'Beide Adressen sind eingetragen'); await key('Escape')
  check(/gibt es nicht/.test(await nein(inv('open_page', { page: 'https://example.org' }))), 'Fremde Adressen öffnet die App nie')
})
await end()
