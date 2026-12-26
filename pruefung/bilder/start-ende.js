// Letzter Schritt des geführten Einstiegs für Bilder. Aufruf: pruefung/lauf.sh bilder/start-ende <Ordner> --fresh [--theme dark --size 1040x660]
const kopf = (t) => wait(() => $('.start h1')?.textContent.includes(t), t)
const antwort = async (t) => { (await wait(() => $$('.start [role=radio]').find((x) => (x.querySelector('b') ?? x).textContent.trim() === t), t)).click(); await sleep(200) }
document.head.insertAdjacentHTML('beforeend', '<style>*{animation:none!important;transition:none!important}</style>')
await kopf('Willkommen'); await click('Meine Firma einrichten'); await kopf('Wie heißt'); await antwort('Freiberuflich'); await fill('Name der Firma', 'Atelier Nordwind'); await click('Weiter')
await antwort('Nein, ich bin Kleinunternehmer'); await click('Weiter'); await kopf('Steuerberatung'); await antwort('Ja'); await antwort('SKR04'); await click('Weiter')
await kopf('Bankkonto'); await click('Firma anlegen'); await kopf('startklar'); await sleep(400); await end()
