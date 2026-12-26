// Die Schritte für die Claude-App für Bilder. Aufruf: pruefung/lauf.sh bilder/claude <Ordner> [--theme dark --size 1040x660]
document.head.insertAdjacentHTML('beforeend', '<style>*{animation:none!important;transition:none!important}</style>')
await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await wait(() => $('.abos'), 'Karten')
await click('Claude verbinden'); await click('Lesen erlauben', '.modal-foot'); await wait(() => btn('Erweiterung für Claude öffnen'), 'Claude')
await wait(() => !$('.toast'), 'ruhig', 20000); await sleep(300); await end()
