const ansi = (name, text) => new File([Uint8Array.from([...text], (c) => c.charCodeAt(0))], name)
await nav('Einstellungen'); await click('Sicherung und Daten'); await click('Daten übernehmen'); await wait(() => $('.pick'), 'Umstieg')
const KON = 'Firma;Kontakttyp;Konto;Straße;PLZ;Ort;IBAN;E-Mail;Zahlungsziel\nMüller & Söhne GmbH;Kunde;10007;Königsweg 5;01067;Dresden;;buero@example.org;30\nÄpfelbach KG;Lieferant;70003;Größe 1;50667;Köln;DE02120300000000202051;;14\n;Kunde;;;;;;;\nMÜLLER & SÖHNE GmbH;Kunde;;;;;;;\n'
const SUSA = 'Konto;Bezeichnung;Saldo\n1200;Sparkasse;500,00 S\n0800;Kapital;500,00 H\n'
await drop([ansi('Summen und Salden 2025.csv', SUSA), ansi('Kontakte Export.csv', KON)]); await wait(() => $('.columns'), 'Spalten')
await click('Weiter zur Prüfung'); await wait(() => $('.verdict'), 'Prüfung'); $('.check-line input').click(); await sleep(200); await click('übernehmen', '.takeover-foot'); await wait(() => $('.takeover-done'), 'fertig'); await sleep(5500); await end()
