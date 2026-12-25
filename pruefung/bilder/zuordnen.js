await nav('Aufgaben'); $$('.queue > button').find((b) => /Beleg gefunden/.test(b.textContent)).click(); await sleep(400); $('.pick-docs input[type=checkbox]').click(); await end()
