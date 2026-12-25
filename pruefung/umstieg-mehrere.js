// Umstieg mit mehreren Dateien auf einmal und Erkennung des Inhalts. Braucht den Schalter --fresh.
const api = (method, params = {}) => inv('api', { method, params })
const ansi = (name, text) => new File([Uint8Array.from([...text], (c) => (c === '€' ? 128 : c.charCodeAt(0)))], name)
const KONTAKTE = 'Firma;Kontakttyp;Konto;Straße;PLZ;Ort;IBAN\nMüller & Söhne GmbH;Kunde;10007;Königsweg 5;01067;Dresden;\nÄpfelbach KG;Lieferant;70003;Größe 1;50667;Köln;DE02120300000000202051\n;Kunde;;;;;\nMÜLLER & SÖHNE GmbH;Kunde;;;;;\n'
const SUSA = 'Konto;Bezeichnung;Saldo\n1200;Sparkasse Köln;12.345,67 S\n1000;Kasse;150,00 S\n0800;Gezeichnetes Kapital;12.495,67 H\n'
const POSTEN = 'Art;Kontakt;Rechnungsnummer;Datum;Fällig;Offen;Steuersatz\nKunde;Müller & Söhne GmbH;R-100;15.11.2025;29.11.2025;1.190,00;19 %\nLieferant;Äpfelbach KG;B-7;01.12.2025;;238,00;19 %\n'
const open = async () => { await nav('Einstellungen'); await click('Sicherung und Daten'); await click('Daten übernehmen'); await wait(() => title() === 'Umstieg', 'Umstieg') }
const next = async () => { await click('Weiter zur Prüfung'); await wait(() => $('.verdict'), 'Prüfung') }
const take = async () => { await click('übernehmen', '.takeover-foot'); await wait(() => $('.takeover-done'), 'Übernahme', 30000) }

await step('Mehrere Dateien auf einmal', async () => {
  await click('Meine Firma einrichten'); await fill('Name der Firma', 'Alles auf einmal'); await click('Weiter'); await click('Ja', '.answers'); await click('Weiter'); await click('Weiter'); await click('Nein', '.answers'); await click('Weiter'); await click('Später eintragen'); await click('Später, erst zur Übersicht')
  await wait(() => $('.next-step'), 'Übersicht'); const co = (await api('bootstrap')).companies[0].id; await open()
  // Absichtlich in falscher Reihenfolge, dazu eine Datei, die niemand zuordnen kann
  await drop([ansi('lager.csv', 'Artikel;Lagerplatz;Menge\nSchraube;A1;5\n'), ansi('offen.csv', POSTEN), ansi('susa.csv', SUSA), ansi('adressen.csv', KONTAKTE)])
  await wait(() => $('.file-line'), 'erste Datei'); const now = () => $('.file-line b').textContent
  check(now() === 'adressen.csv' && field('Enthält').value === 'kontakte' && /susa\.csv.*offen\.csv.*lager\.csv/.test($('.file-line').textContent), 'Kontakte zuerst, der Rest wartet in sinnvoller Reihenfolge')
  await next(); $('.check-line input').click(); await sleep(200); await take()
  for (const f of ['susa.csv', 'offen.csv']) { await click('Weiter zur nächsten Datei'); await wait(() => $('.file-line') && now() === f, f); await next(); await take() }
  check((await api('umstieg.list', { company: co })).length === 3, 'Drei Dateien sind übernommen')
  await click('Weiter zur nächsten Datei'); check(/lager\.csv.*erkenne nicht/.test((await wait(() => $('.notice.bad'), 'Hinweis')).textContent) && $('.pick'), 'Die unklare Datei wird mit Namen erklärt: ' + $('.notice.bad').textContent)
  $$('.pick .choice').find((x) => x.querySelector('b').textContent === 'Kontakte').click(); await wait(() => $('.columns'), 'Spalten'); check(now() === 'lager.csv' && /Ordne noch zu/.test($('main').textContent), 'Eine Auswahl liest dieselbe Datei gleich weiter')
  const y = new Date().getFullYear(), op = await api('report', { company: co, id: 'op', from: `${y}-01-01`, to: `${y}-12-31` }); check(op.meta.ausgang.sum === 119000 && op.meta.eingang.sum === 23800, 'Offene Posten stimmen')
})

/** Kleines ZIP ohne Kompression, genug für die Prüfung */
const zip = (name, files) => {
  const enc = new TextEncoder(), crc = (d) => { let c = -1; for (const b of d) { c ^= b; for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xEDB88320 & -(c & 1)) } return ~c >>> 0 }
  const rec = (size, set) => { const v = new DataView(new ArrayBuffer(size)); set.forEach(([o, n, x]) => (n === 4 ? v.setUint32(o, x, true) : v.setUint16(o, x, true))); return new Uint8Array(v.buffer) }
  const out = [], dir = []; let at = 0
  for (const [n, t] of files) {
    const nm = enc.encode(n), d = Uint8Array.from([...t], (c) => c.charCodeAt(0)), c = crc(d)
    const l = rec(30, [[0, 4, 0x04034b50], [4, 2, 20], [14, 4, c], [18, 4, d.length], [22, 4, d.length], [26, 2, nm.length]])
    dir.push(rec(46, [[0, 4, 0x02014b50], [4, 2, 20], [6, 2, 20], [16, 4, c], [20, 4, d.length], [24, 4, d.length], [28, 2, nm.length], [42, 4, at]]), nm); out.push(l, nm, d); at += l.length + nm.length + d.length
  }
  const size = dir.reduce((s, x) => s + x.length, 0)
  return new File([...out, ...dir, rec(22, [[0, 4, 0x06054b50], [8, 2, files.length], [10, 2, files.length], [12, 4, size], [16, 4, at]])], name)
}
// NACHGEBAUT mit erfundenen Daten, nicht mit einem echten Export aus Lexware Office geprüft
const kopf = (k, n) => `"EXTF";700;${k};"${n}";5;20261001120000000;;"XX";"";"";1001;1;20260101;4;20260101;20261231;"Alt";"";;;;"";;"";;;"03";;;"";""\r\n`
const satz = (soll, konto, gegen, tag, nr, text) => { const f = Array(125).fill(''); Object.assign(f, { 0: soll, 1: '"S"', 2: '"EUR"', 6: konto, 7: gegen, 9: tag, 10: `"${nr}"`, 13: `"${text}"` }); return f.join(';') }
const STAMM = kopf(16, 'Debitoren/Kreditoren') + 'Konto;Name (Adressatentyp Unternehmen);Unternehmensgegenstand;Name (Adressatentyp natürl. Person);Vorname (Adressatentyp natürl. Person);Name (Adressatentyp keine Angabe);Adressatentyp;Kurzbezeichnung;EU-Land;EU-UStID\r\n10021;"Größenwahn GmbH";;;;;"2";;"DE";"222222222"\r\n70021;;;"Öl";"Uwe";;"1";;;\r\n'
const KONTEN = kopf(20, 'Kontenbeschriftungen') + 'Konto;Kontenbeschriftung;Sprach-ID\r\n8405;"Erlöse Laden";"de-DE"\r\n'
const STAPEL = kopf(21, 'Buchungsstapel') + 'Umsatz\r\n' + satz('119,00', '10021', '8405', '0503', 'L-1', 'Verkauf Öl') + '\r\n'

await step('Nachgebauter Lexware-Export als ZIP', async () => {
  await click('Übersicht', 'aside'); await open(); const co = (await api('bootstrap')).companies[0].id, vorher = (await api('contact.list', { company: co })).length
  await drop([zip('Export.zip', [['EXTF_SKBeschrift_1.csv', KONTEN], ['EXTF_Buchungsstapel_1.csv', STAPEL], ['EXTF_GP_Stamm_1.csv', STAMM], ['Hinweise.pdf', '%PDF']])])
  await wait(() => $('.verdict'), 'Stammdaten'); check($('.file-line b').textContent === 'EXTF_GP_Stamm_1.csv' && /Buchungsstapel_1/.test($('.file-line').textContent) && /Hinweise\.pdf/.test($('.file-line').textContent), 'Das ZIP öffnet sich selbst, Kontakte kommen zuerst')
  check(/10021/.test($('main').textContent) && /Uwe Öl/.test($('main').textContent), 'Die Vorschau zeigt Namen und Nummern'); await take()
  check((await api('contact.list', { company: co })).length === vorher + 2, 'Zwei Kontakte sind da')
  await click('Weiter zur nächsten Datei'); await wait(() => $('.verdict') && /Buchungsstapel_1/.test($('.file-line b').textContent), 'Buchungen'); check(/Erlöse Laden/.test($('main').textContent), 'Das neue Konto trägt den Namen aus den Kontenbeschriftungen'); await take()
  const op = await api('doc.list', { company: co, q: 'L-1' }); check(op.length === 1 && op[0].gross === 11900, 'Die Rechnung hängt am Kontakt aus den Stammdaten')
  await click('Übersicht', 'aside'); await open(); await drop([zip('boese.zip', [['../boese.csv', 'a;b\n1;2\n']])]); check(/boese\.zip.*Pfad/.test((await wait(() => $('.notice.bad'), 'Absage')).textContent), 'Ein ZIP mit Pfad nach außen wird abgelehnt: ' + $('.notice.bad').textContent)
  await drop([zip('konten.zip', [['EXTF_SKBeschrift_1.csv', KONTEN]])]); await wait(() => /nur Kontenbeschriftungen/.test($('.notice.bad')?.textContent ?? ''), 'Hinweis'); check(true, 'Beschriftungen allein werden erklärt')
})

await step('Kunden oder Lieferanten', async () => {
  await click('Übersicht', 'aside'); await open(); await drop([ansi('namen.csv', 'Firma;Ort\nHafen KG;Kiel\n')]); await wait(() => $('.columns'), 'Spalten'); await next()
  const f = field('In der Datei stehen'); check(f, 'Sagt die Datei es nicht, fragt die App nach'); await type(f, 'eingang'); await wait(() => $$('.takeover table tbody tr').some((r) => /Hafen KG.*Lieferant/.test(r.textContent)), 'Lieferant'); check(true, 'Die Antwort steht sofort in der Vorschau')
})

await step('Falsch erkannt', async () => {
  await click('Übersicht', 'aside'); await open(); await drop([ansi('liste.csv', 'Firma;Konto;Ort\nÖko GmbH;10009;Köln\n')]); await wait(() => $('.columns'), 'Spalten'); check(field('Enthält').value === 'kontakte', 'Als Kontakte erkannt')
  await type(field('Enthält'), 'anfangsbestaende'); await wait(() => /Saldo/.test($('.columns').textContent), 'andere Felder'); check(/Ordne noch zu/.test($('main').textContent), 'Umstellen zeigt sofort die passenden Felder')
  await click('Von vorn beginnen'); check($('.pick .on b').textContent === 'Selbst erkennen', 'Danach erkennt die App wieder selbst')
})
await end()
