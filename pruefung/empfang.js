// Erreicht die App die veröffentlichte Gegenstelle? Schickt nur eine leere Probe, die dort abgelehnt wird. Braucht Internet, deshalb nicht in alle.sh.
await wait(() => $('aside nav'), 'Start')
const r = await fetch('https://buchhaltungspro.pages.dev/api/rueckmeldung', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}', credentials: 'omit' }).then(async (a) => a.status + ' ' + (await a.text()), (e) => 'keine Antwort: ' + e.message)
await log('Herkunft ' + location.origin + ', Antwort ' + r)
check(/^400 \{"fehler"/.test(r), 'Die Gegenstelle antwortet der App, die Datenbank ist angeschlossen')
check(await fetch('https://example.org/').then(() => false, () => true), 'Jede andere Adresse ist gesperrt')
await end()
