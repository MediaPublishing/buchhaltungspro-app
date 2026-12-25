await nav('Buchungen'); await click('Quartal'); await sleep(400); $$('.list tbody tr').find((r) => /Gutenblatt/.test(r.textContent)).click(); await sleep(500); await end()
