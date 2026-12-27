// Eine formatierte Antwort im AI-Chat für Bilder. Braucht den nachgestellten Dienst wie abo-chat.
document.head.insertAdjacentHTML('beforeend', '<style>*{animation:none!important;transition:none!important}</style>')
await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); $('.schluessel summary').click(); await sleep(150)
await wait(() => $$('.ki [role=radio]').find((x) => x.textContent === 'OpenAI'), 'OpenAI').then((b) => b.click()); await fill('Schlüssel für OpenAI', ['erfunden', 'pruefung', 'openai'].join('-'), '.ki'); await click('Hinterlegen', '.ki')
await nav('AI-Chat'); await type($('.chat-in textarea'), 'Formatiert bitte'); await click('Senden', '.chat-in'); await click('Zustimmen und senden', '.modal-foot')
await wait(() => $('.antwort table'), 'Antwort'); await type($('.chat-in textarea'), 'Verschachtelt bitte'); await click('Senden', '.chat-in'); await wait(() => $('.antwort li li li'), 'Unterpunkte')
await wait(() => !$('.toast'), 'ruhig', 20000); await sleep(300); await end()
