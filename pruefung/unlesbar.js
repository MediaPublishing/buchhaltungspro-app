// Die Texterkennung fällt aus: Der Beleg liegt trotzdem im Eingang und lässt sich später lesen. Mit der Demo-Firma.
// Solange „Texterkennung geht.txt“ im Datenordner fehlt, scheitert jedes Lesen, siehe lauf.sh.
const list = async () => { const co = (await inv('api', { method: 'bootstrap', params: {} })).companies[0].id; return inv('api', { method: 'doc.list', params: { company: co, status: 'neu' } }) }
const bon = (await inv('api', { method: 'demo.files', params: {} })).filter((f) => /Foto/.test(f.name)).map(file)
let vorher = 0

await step('Demo-Firma ohne Texterkennung', async () => {
  await nav('Belegeingang'); await wait(() => $('.queue button'), 'Eingang')
  const l = await list(); vorher = l.length
  check(l.filter((d) => d.unread).length === 1, 'Das Foto der Demo-Firma liegt ungelesen im Eingang')
})
await step('Foto hineinziehen', async () => {
  await drop(bon); await wait(() => /nicht ganz gelesen/.test(toast()), 'Hinweis', 60000); check(!/error|couldn/i.test(toast()), 'Der Hinweis ist deutsch: ' + toast())
  await wait(() => $('.unread') && $('.sheet img') && field('Betrag brutto'), 'Beleg mit Bild offen')
  const l = await list(); check(l.length === vorher + 1 && l.filter((d) => d.unread).length === 2, 'Der Beleg liegt im Eingang: ' + l.length)
  check(field('Lieferant').value === '' && field('Rechnungsnummer').value === '' && field('Betrag brutto').value === '0,00', 'Die Felder sind leer')
  check(/Original ist gespeichert/.test($('.unread').textContent) && /nicht gelesen/.test($('.queue .on').textContent), 'Hinweis und Liste sagen, was los ist')
})
await step('Dieselbe Datei noch einmal', async () => {
  await drop(bon); await wait(() => /schon/.test(toast()), 'Hinweis auf Dublette', 5000); check((await list()).length === vorher + 1, 'Bleibt eine Dublette, ohne neuen Leseversuch')
})
await step('Wieder gescheitert', async () => {
  await fill('Rechnungsnummer', 'Von Hand 1'); await click('Noch einmal lesen', '.unread'); await wait(() => /wieder nicht geklappt/.test(toast()), 'Meldung', 60000)
  check(!!$('.unread') && field('Rechnungsnummer').value === 'Von Hand 1', 'Der Beleg bleibt, die Eingabe auch')
})
await step('Belegordner', async () => {
  await nav('Einstellungen'); await click('Verbindungen'); await click('Ordner wählen'); await wait(() => /1 Beleg übernommen.*nicht ganz gelesen/.test(toast()), 'Belegordner', 60000)
  const l = await list(); check(l.length === vorher + 2 && l.filter((d) => d.unread).length === 3, 'Auch von dort kommt der Beleg an: ' + toast())
})
await step('Die Texterkennung geht wieder', async () => {
  await inv('save_file', { file: { name: 'Texterkennung geht.txt', b64: btoa('ja') } })
  await nav('Belegeingang'); await wait(() => $$('.queue button').filter((b) => /nicht gelesen/.test(b.textContent)).length === 3, 'drei ungelesene')
  const id = (await list()).find((d) => d.number === 'Von Hand 1').id; $(`.queue [data-id="${id}"]`).click(); await wait(() => field('Rechnungsnummer')?.value === 'Von Hand 1', 'Beleg offen')
  // Das erste Lesen eines neuen Programms kann auf dem Mac eine Minute dauern
  await click('Noch einmal lesen', '.unread'); await wait(() => !$('.unread') && field('Betrag brutto')?.value !== '0,00', 'gelesen', 120000)
  check(field('Lieferant').value !== '' && field('Rechnungsnummer').value === 'Von Hand 1', `Jetzt gelesen: ${field('Lieferant').value}, ${field('Betrag brutto').value}. Die eigene Eingabe bleibt.`)
  check((await list()).filter((d) => d.unread).length === 2, 'Nur dieser Beleg wurde neu gelesen')
})
await end()
