// Ein Beleg, den die Texterkennung nicht lesen konnte: das Foto der Demo-Firma
await nav('Belegeingang'); await wait(() => $$('.queue button').some((b) => /nicht gelesen/.test(b.textContent)), 'Eingang'); $$('.queue button').find((b) => /nicht gelesen/.test(b.textContent)).click(); await wait(() => $('.unread') && $('.sheet img'), 'Beleg'); await sleep(400); await end()
