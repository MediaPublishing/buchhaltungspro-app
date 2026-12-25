// Rückmeldung geben, mit der Demo-Firma. Prüfläufe senden nichts, die Berichte landen in window.__REPORTS__ und als BERICHT im Protokoll.
const sent = () => window.__REPORTS__ ?? []
const shown = () => JSON.parse($('.feedback pre').textContent)
const open = async (from) => { await click(from); await wait(() => $('.feedback pre')?.textContent.startsWith('{'), 'Fenster') }
const TECH = 'ansicht,datenbank,fehler,offene_belege,prozessor,system,system_version,verlauf,version'
await wait(() => $('aside nav'), 'Start')

await step('Fehler melden', async () => {
  await nav('Belegeingang'); await open('Rückmeldung')
  check(btn('Senden', $('.modal')) === undefined, 'Ohne Text lässt sich nichts senden')
  await fill('Was ist passiert, und was hast du erwartet?', 'Der Knopf reagiert nicht'); await wait(() => shown().text === 'Der Knopf reagiert nicht', 'Vorschau')
  const r = shown(); check(Object.keys(r.technik).sort().join() === TECH && r.technik.ansicht === 'inbox', 'Vorschau zeigt nur die feste Liste, Ansicht Belegeingang')
  check(r.technik.verlauf.length > 0 && r.technik.verlauf.every((s) => Object.keys(s).join() === 'schritt,ok' && /^[a-z]+(\.[a-z_]+)?$/.test(s.schritt)), 'Verlauf nennt nur Schritte: ' + r.technik.verlauf.map((s) => s.schritt).join(', '))
  await fill('E-Mail für Rückfragen (freiwillig)', 'falsch@'); check(btn('Senden', $('.modal')) === undefined, 'Unvollständige E-Mail sperrt das Senden')
  await fill('E-Mail für Rückfragen (freiwillig)', ''); await wait(() => btn('Senden', $('.modal')), 'Senden'); const text = JSON.stringify(shown()); await click('Senden', '.modal')
  await wait(() => /angekommen/.test($('.modal')?.textContent), 'Bestätigung'); check(sent().length === 1 && JSON.stringify(sent()[0]) === text, 'Gesendet wird genau das, was in der Vorschau stand')
  await click('Fertig', '.modal')
})

await step('Ohne technische Angaben', async () => {
  await open('Rückmeldung'); $('.feedback input[type=checkbox]').click(); await fill('Was ist passiert, und was hast du erwartet?', 'Test'); await wait(() => shown().technik === null, 'Häkchen'); check(true, 'Ohne Häkchen fehlen die technischen Angaben ganz')
  btn('Idee', $('.feedback')).click(); await wait(() => field('Was würde dir helfen?'), 'Idee'); await wait(() => shown().art === 'idee', 'Art'); check(!$('.feedback input[type=checkbox]') && shown().technik === null, 'Eine Idee schickt nie technische Angaben')
  await click('Senden', '.modal'); await wait(() => sent().length === 2, 'Idee gesendet'); await click('Fertig', '.modal')
})

await step('Programmfehler von selbst', async () => {
  const boom = async (name) => { const e = new Error('Rechnung an Stadtmuseum über 1.201,50 €'); e.name = name; e.stack = `x@tauri://localhost/assets/index-Ab1.js:${name.length}:7`; window.dispatchEvent(new ErrorEvent('error', { error: e, message: 'absichtlich' })); await sleep(700) }
  await boom('Eins'); check(sent().length === 2, 'Ohne Erlaubnis geht nichts von selbst hinaus')
  await nav('Einstellungen'); await click('Sicherung und Daten', '.filters'); const box = await wait(() => $$('.check-line').find((l) => /von selbst melden/.test(l.textContent))?.querySelector('input'), 'Schalter'); check(!box.checked, 'Der Schalter ist anfangs aus')
  box.click(); await wait(() => $$('.check-line').find((l) => /von selbst melden/.test(l.textContent))?.querySelector('input').checked, 'an'); await sleep(300)
  for (const n of ['Zwei', 'Drei', 'Vierte', 'Fuenfte']) await boom(n)
  check(sent().length === 5, 'Mit Erlaubnis höchstens drei je Start: ' + (sent().length - 2)); const r = sent()[2]
  check(r?.art === 'absturz' && r.text === '' && r.kontakt === '' && r.technik.fehler.place === 'index-Ab1.js:4:7', 'Nur Art und Stelle des Fehlers')
})

await step('Keine Inhalte', async () => {
  const all = JSON.stringify(sent()); check(!/Morgenlicht|Falkenberg|Stadtmuseum|Rechnung an|€|DE\d\d|Musterstadt|\/Users|\\\\/.test(all), 'Kein Name, Betrag, Konto oder Pfad in den Berichten')
  for (const r of sent()) await log('BERICHT ' + JSON.stringify(r))
})
await end()
