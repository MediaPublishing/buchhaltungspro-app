// Befunde aus dem Review der Oberfläche: Verwerfen, schneller Belegwechsel, Bereichswechsel beim Tippen, doppeltes Buchen.
// Braucht den Schalter --fresh.
const api = (method, params = {}) => inv('api', { method, params })
const queue = () => $$('.queue button[data-id]')
const items = async (n) => (await api('demo.files')).filter((x) => /\.pdf$/i.test(x.name)).slice(0, n).map(file)
let co = 0

await step('Einrichtung', async () => {
  await click('Meine Firma einrichten'); await fill('Name der Firma', 'Atelier Nordwind'); $$('.start [role=radio]').find((x) => x.textContent.startsWith('GmbH')).click()
  await click('Weiter'); await click('Ja', '.answers'); await click('Weiter'); await click('Weiter'); await click('Nein', '.answers'); await click('Weiter'); await click('Später eintragen'); await click('Später, erst zur Übersicht')
  await wait(() => $('.next-step'), 'Übersicht'); co = (await api('bootstrap')).companies[0].id
})

await step('Ersten Beleg verwerfen', async () => {
  await drop(await items(1)); await wait(() => $('.doc-form'), 'Beleg', 60000); await click('Verwerfen', '.doc-form')
  await wait(() => !queue().length, 'leerer Eingang'); await sleep(400)
  check(!/Geschafft/.test($('main').textContent), 'Verwerfen feiert keine Buchung')
  check(/Ersten Beleg hochladen/.test($('.next-step').textContent), 'Nächster Schritt ist wieder das Hochladen')
})

await step('Eingabetaste in der Liste', async () => {
  await drop(await items(4)); await wait(() => queue().length === 3 && $('.doc-form'), 'drei Belege', 60000)
  const b = queue()[1]; b.click(); b.focus(); await sleep(300); await key('Enter')
  check($('.doc-form').contains(document.activeElement), 'Eingabetaste springt auch nach einem Klick in die Felder')
})

await step('Schneller Belegwechsel', async () => {
  const [a, b] = queue(); a.click()
  await wait(() => $('.queue .on')?.dataset.id === a.dataset.id && !$('main .loading') && field('Lieferant', $('.doc-form')), 'erster Beleg offen')
  await type(field('Lieferant', $('.doc-form')), 'Schnell GmbH'); document.activeElement.blur(); b.click(); await sleep(1200)
  const d = await api('doc.get', { company: co, id: +b.dataset.id })
  check(!$('main .loading') && field('Lieferant', $('.doc-form'))?.value === d.partner, 'Die Ansicht zeigt den neuen Beleg und bleibt nicht hängen')
  check((await api('doc.get', { company: co, id: +a.dataset.id })).partner === 'Schnell GmbH', 'Die Änderung am vorigen Beleg ist gespeichert')
})

await step('Bereichswechsel beim Tippen', async () => {
  const id = +$('.queue .on').dataset.id
  await type(field('Lieferant', $('.doc-form')), 'Unterwegs AG'); await key('1', { metaKey: true }); await sleep(500)
  check(title() !== 'Belegeingang' && (await api('doc.get', { company: co, id })).partner === 'Unterwegs AG', 'Eingabe bleibt beim Wechsel mit ⌘1 erhalten')
})

await step('Doppelt buchen', async () => {
  await nav('Belegeingang'); await wait(() => $('.doc-form'), 'Beleg'); const n = queue().length
  const twice = new KeyboardEvent('keydown', { key: 'Enter', [win ? 'ctrlKey' : 'metaKey']: true, bubbles: true, cancelable: true }), again = new KeyboardEvent('keydown', { key: 'Enter', [win ? 'ctrlKey' : 'metaKey']: true, bubbles: true, cancelable: true })
  document.body.dispatchEvent(twice); document.body.dispatchEvent(again); await sleep(1500)
  check(queue().length === n - 1 && !/schon gebucht/.test(toast()), 'Zweimal ⌘↩ bucht genau einen Beleg, ohne Fehlermeldung')
})

await step('GmbH auf der Übersicht', async () => {
  await nav('Übersicht'); const x = btn('ausblenden', $('main')); if (x) { x.click(); await sleep(400) }
  await wait(() => $('.figures'), 'Kennzahlen'); check(!/EÜR/.test($('.figures').textContent), 'Kennzahl nennt bei der GmbH keine EÜR: ' + $('.figures').textContent.slice(0, 160))
})
await end()
