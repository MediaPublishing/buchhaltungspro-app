// Belegeingang mit Abo und die Frage vor dem ersten Senden, für Bilder. Braucht den nachgestellten Dienst, siehe abo.sh.
document.head.insertAdjacentHTML('beforeend', '<style>*{animation:none!important;transition:none!important}</style>')
await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await click('Continue with ChatGPT'); await wait(() => /abgelehnt/.test(toast()), 'Antwort')
await click('Continue with ChatGPT'); await sleep(400); await click('Abbrechen', '.abos'); await wait(() => /abgebrochen/.test(toast()), 'abgebrochen'); await click('Continue with ChatGPT'); await click('Verstanden', '.modal-foot')
await nav('Belegeingang'); await wait(() => !$('.toast'), 'ruhig', 20000); await click('AI fragen'); await wait(() => $('.modal .wortlaut'), 'Frage'); await sleep(300); await end()
