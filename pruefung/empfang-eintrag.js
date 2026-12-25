// Legt genau einen echten Eintrag bei der veröffentlichten Gegenstelle an, mit dem Bericht aus dem Meldefenster der App.
// Nur von Hand starten und den Eintrag danach wieder löschen, die Nummer steht im Protokoll: DELETE FROM rueckmeldungen WHERE id = '<Nummer>'
await wait(() => $('aside nav'), 'Start')
await nav('Belegeingang'); await click('Rückmeldung'); await wait(() => $('.feedback pre')?.textContent.startsWith('{'), 'Fenster')
await fill('Was ist passiert, und was hast du erwartet?', 'Prüfung des Empfangs, wird wieder gelöscht'); await wait(() => /Prüfung des Empfangs/.test($('.feedback pre').textContent), 'Vorschau')
const bericht = JSON.parse($('.feedback pre').textContent)
const senden = () => fetch('https://buchhaltungspro.pages.dev/api/rueckmeldung', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(bericht), credentials: 'omit' }).then(async (a) => ({ status: a.status, ...(await a.json()) }), (e) => ({ status: 0, fehler: e.message }))
await log('EINTRAG ' + bericht.id)
for (const mal of ['Erster Versand', 'Wiederholung']) { const a = await senden(); await log(mal + ': ' + JSON.stringify(a)); check(a.status === 201 && a.id === bericht.id, mal + ' wird angenommen, mit derselben Nummer') }
await end()
