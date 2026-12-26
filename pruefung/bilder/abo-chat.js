// Chat über das ChatGPT-Abo an der Nutzungsgrenze, für Bilder. Braucht den nachgestellten Dienst, siehe abo.sh.
document.head.insertAdjacentHTML('beforeend', '<style>*{animation:none!important;transition:none!important}</style>')
await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await click('Continue with ChatGPT'); await wait(() => /abgelehnt/.test(toast()), 'Antwort')
await click('Continue with ChatGPT'); await sleep(400); await click('Abbrechen', '.abos'); await wait(() => /abgebrochen/.test(toast()), 'abgebrochen'); await click('Continue with ChatGPT'); await click('Verstanden', '.modal-foot')
await nav('AI-Chat'); const sag = async (t) => { await type($('.chat-in textarea'), t); await click('Senden', '.chat-in') }
await sag('Hallo'); await click('Zustimmen und senden', '.modal-foot'); await wait(() => /womit fangen wir an/.test($('.chat-log').textContent), 'Antwort'); await sag('Grenze'); await wait(() => $('.chat-log .notice.bad'), 'Grenze')
await wait(() => !$('.toast'), 'ruhig', 20000); await sleep(300); await end()
