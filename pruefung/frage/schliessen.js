// Die Frage nach der täglichen Suche erscheint, niemand antwortet. Zählen lässt pruefung/update-frage.sh: Es darf keine Anfrage dazukommen.
await step('Frage', async () => {
  check((await updateAntwort()) === 'offen', 'Noch nicht gefragt')
  const f = await wait(updateFrageBereit, 'Frage'), [ja, nein, ...mehr] = $$('.either button')
  check(f.textContent.includes('Darf Buchhaltungspro einmal am Tag nach neuen Versionen suchen? GitHub sieht dabei deine Internetadresse, aber nichts aus deiner Buchhaltung.'), 'Der Text nennt, was GitHub sieht')
  check(ja.textContent === 'Ja, täglich suchen' && nein.textContent === 'Nein, ich suche selbst' && !mehr.length, 'Zwei Antworten')
  const look = (b) => { const s = getComputedStyle(b); return [b.className, b.offsetWidth, b.offsetHeight, s.color, s.backgroundColor, s.boxShadow, s.border, s.fontSize, s.fontWeight].join(' ') }
  check(look(ja) === look(nein), 'Beide Knöpfe sehen gleich aus: ' + look(ja))
  check(f.contains(document.activeElement) && document.activeElement.tagName !== 'BUTTON', 'Keiner ist vorausgewählt')
  const klein = f.querySelector('small'); check(klein.textContent === 'Du kannst das jederzeit in den Einstellungen ändern.' && klein.getBoundingClientRect().top >= ja.getBoundingClientRect().bottom, 'Der Hinweis steht darunter')
  await sleep(10000); check(updateFrage() && (await updateAntwort()) === 'offen', 'Ohne Antwort bleibt sie stehen')
})
await step('Schließen', async () => {
  await key('Escape'); await wait(() => !updateFrage(), 'zu'); check((await updateAntwort()) === 'offen', 'Schließen ist keine Antwort')
  await nav('Einstellungen'); await click('Sicherung und Daten'); await wait(() => $('#updates input'), 'Updates'); check(!$('#updates input').checked, 'Der Schalter hat keinen Haken')
  await sleep(10000); check(!updateFrage(), 'In dieser Sitzung fragt sie nicht noch einmal')
})
await end()
