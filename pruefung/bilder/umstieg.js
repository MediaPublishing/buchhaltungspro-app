const ansi = (name, text) => new File([Uint8Array.from([...text], (c) => c.charCodeAt(0))], name)
await nav('Einstellungen'); await click('Sicherung und Daten'); await click('Daten übernehmen'); await wait(() => $('.pick'), 'Umstieg')
await end()
