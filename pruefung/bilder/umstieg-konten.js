const ansi = (name, text) => new File([Uint8Array.from([...text], (c) => c.charCodeAt(0))], name)
await nav('Einstellungen'); await click('Sicherung und Daten'); await click('Daten übernehmen'); await wait(() => $('.pick'), 'Umstieg')
await drop([ansi('Buchungen.csv', 'Datum;Konto;Gegenkonto;Betrag;Buchungstext;Belegnr\n01.11.2026;4909;1000;59,50;Aushilfe Grüße;F-1\n02.11.2026;4611;1000;23,80;Flyer Größe A5;F-2\n03.11.2026;ABC;1000;10,00;Falsches Konto;F-3\n')]); await click('Weiter zur Prüfung'); await wait(() => $('.verdict'), 'Prüfung'); await end()
