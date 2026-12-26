// Neustart nach dem Nein: keine Frage, keine Suche. Von Hand geht es trotzdem und ändert die Antwort nicht.
await step('Neustart nach dem Nein', async () => {
  await sleep(11000); check(!updateFrage(), 'Die Frage kommt nicht wieder'); check((await updateAntwort()) === 'nein' && !(await inv('update_status')).last, 'Es gilt weiter Nein, gesucht wurde nicht')
  await nav('Einstellungen'); await click('Sicherung und Daten'); await wait(() => $('#updates input'), 'Updates'); check(!$('#updates input').checked, 'Der Schalter hat keinen Haken')
  await click('Jetzt suchen', '#updates'); await wait(() => /Neue Version 9\.9\.9/.test($('.modal')?.textContent), 'Fund'); await wait(() => $('.modal')?.contains(document.activeElement), 'Fokus im Fenster'); await key('Escape'); await wait(() => !$('.modal'), 'zu')
  check((await updateAntwort()) === 'nein' && !$('#updates input').checked, '„Jetzt suchen“ geht und lässt die Antwort stehen')
})
await end()
