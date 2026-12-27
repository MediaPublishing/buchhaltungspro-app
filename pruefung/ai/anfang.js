// Neuer Datenordner: Der Zugriff ist aus, nichts drängt sich auf. Dazu ein ganzer Ordner mit Rechnungen, ganz ohne AI.
await step('Aus', async () => {
  check(!$$('aside nav button').some((b) => b.textContent.startsWith('Vorschläge')), 'Ohne Vorschläge steht nichts in der Leiste')
  await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); const s = await wait(() => $$('.switch').length === 2 && $$('.switch'), 'Schalter')
  check(!s[0].checked && !s[1].checked && !$('.connect'), 'Lesen und Vorschlagen sind aus, der Weg zum Verbinden erscheint erst danach')
  await wait(() => $('.ki [role=radio][aria-checked=true]'), 'Auswahl des Anbieters')
  check(/Noch kein Zugriff/.test($('main').textContent) && $('.ki [role=radio][aria-checked=true]').textContent === 'Aus' && !$('.ki-anbieter'), 'Kein Zugriff bisher, und kein Anbieter ist gewählt')
  await nav('Belegeingang'); check(!btn('AI fragen') && !$$('aside nav button').some((b) => b.textContent.startsWith('AI')), 'Ohne Anbieter gibt es weder Chat noch AI-Knöpfe')
})
await step('Ganzer Ordner', async () => {
  await nav('Belegeingang'); const vorher = badge('Belegeingang'); await click('Ordner einlesen')
  await wait(() => badge('Belegeingang') === vorher + 1, 'Beleg aus dem Ordner', 90000)
  await wait(() => /ließ sich nicht lesen: kaputt\.pdf|nicht ganz gelesen/.test(toast()), 'Meldung zur kaputten Datei'); check(true, 'Die kaputte Datei wird genannt: ' + toast())
  await click('Ordner einlesen'); await wait(() => /schon da|gibt es schon/.test(toast()), 'doppelt', 60000); check(badge('Belegeingang') === vorher + 1, 'Ein zweites Mal kommt nichts doppelt')
})
await end()
