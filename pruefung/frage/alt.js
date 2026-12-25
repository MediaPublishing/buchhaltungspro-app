// Eine Buchhaltung, die 0.1.0 angelegt hat: Dort gibt es keine Angabe zu Updates, also fragt die App.
await step('Daten aus 0.1.0', async () => {
  const api = (method, params = {}) => inv('api', { method, params }), s = (await api('bootstrap')).settings
  check(!Object.keys(s).some((k) => k.startsWith('updates_')), 'Zu Updates ist nichts gespeichert'); check((await updateAntwort()) === 'offen', 'Das heißt: noch nicht gefragt')
  await wait(updateFrage, 'Frage')
  // Eine leere Angabe aus einer nie veröffentlichten Fassung hieß dort „erlaubt“
  await api('setting.set', { key: 'updates_aus', value: '' }); check((await updateAntwort()) === 'offen' && (await inv('update_check', { auto: true })) === null, 'Eine alte leere Angabe zählt nicht als Ja')
  await sleep(10000); $('.scrim').dispatchEvent(new MouseEvent('mousedown', { bubbles: true })); await wait(() => !updateFrage(), 'daneben geklickt'); check((await updateAntwort()) === 'offen' && !(await inv('update_status')).last, 'Danebenklicken ist keine Antwort, gesucht wurde nicht')
})
await step('Von Hand', async () => {
  await nav('Einstellungen'); await click('Sicherung und Daten'); await click('Jetzt suchen', '#updates'); await wait(() => /Neue Version 9\.9\.9/.test($('.modal')?.textContent), 'Fund'); await key('Escape'); await wait(() => !$('.modal'), 'zu')
  check((await updateAntwort()) === 'offen', '„Jetzt suchen“ geht auch ohne Antwort und zählt nicht als Ja')
})
await end()
