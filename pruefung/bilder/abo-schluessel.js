// OpenRouter vor dem Verbinden und die Schritte für Claude, für Bilder. Aufruf: pruefung/lauf.sh bilder/abo-schluessel <Ordner>
document.head.insertAdjacentHTML('beforeend', '<style>*{animation:none!important;transition:none!important}</style>')
await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await wait(() => btn('Claude verbinden'), 'Karten'); await click('Claude verbinden'); await click('Lesen erlauben', '.modal-foot'); await wait(() => btn('Erweiterung für Claude öffnen'), 'Claude')
$('.schluessel summary').click(); await sleep(200); $$('.ki [role=radio]').find((x) => x.textContent === 'OpenRouter').click(); await wait(() => btn('Mit OpenRouter verbinden'), 'OpenRouter')
await wait(() => !$('.toast'), 'ruhig', 20000); $('.schluessel').scrollIntoView({ block: 'start' }); await sleep(300); await end()
