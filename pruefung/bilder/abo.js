// Einstellungen „AI-Zugriff“ für Bilder. Aufruf: pruefung/lauf.sh bilder/abo <Ordner> [--theme dark --size 1040x660]
// Mit BP_PRUEF_AI (siehe abo.sh) ist ChatGPT angemeldet, ohne den Dienst bleibt alles aus.
document.head.insertAdjacentHTML('beforeend', '<style>*{animation:none!important;transition:none!important}</style>')
await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await wait(() => btn('Continue with ChatGPT'), 'Karten')
// Die erste Anmeldung lehnt der nachgestellte Dienst ab, auf die zweite antwortet er nicht
await click('Continue with ChatGPT'); await wait(() => /abgelehnt|erreichbar/.test(toast()), 'Antwort')
if (/abgelehnt/.test(toast())) {
  await click('Continue with ChatGPT'); await sleep(400); await click('Abbrechen', '.abos'); await wait(() => /abgebrochen/.test(toast()), 'abgebrochen')
  await click('Continue with ChatGPT'); await click('Verstanden', '.modal-foot'); await wait(() => field('Modell', $('.abo')), 'Modelle')
}
await wait(() => !$('.toast'), 'ruhig', 20000); await sleep(300); await end()
