// Einstieg, Einstellungen und Rundgang in Österreich oder der Schweiz. Aufruf mit --fresh --region AT oder CH, siehe alle.sh.
// Die Erwartungen stehen hier als Zahlen und Wörter, nicht aus dem Rechenkern gelesen. Rechenweg bei jedem Betrag.
const api = (method, params = {}) => inv('api', { method, params })
const head = (t) => wait(() => $('.start h1')?.textContent.includes(t), 'Frage „' + t + '“')
const problem = () => $('.start-error')?.textContent ?? ''
const antwort = async (t) => { const b = await wait(() => $$('.start [role=radio]').find((x) => (x.querySelector('b') ?? x).textContent.trim() === t), 'Antwort ' + t); b.click(); await sleep(200) }
const an = (t) => $$('.start [role=radio]').find((x) => (x.querySelector('b') ?? x).textContent.trim() === t)?.getAttribute('aria-checked') === 'true'
// Auswahllisten nennen auch die anderen Länder, deshalb zählt nur der übrige Text
const sichtbar = (el = $('main')) => { const k = el.cloneNode(true); k.querySelectorAll('select').forEach((x) => x.remove()); return k.textContent.replace(/\u00a0/g, ' ') }
const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
const heute = iso(new Date()), punkte = heute.split('-').reverse().join('.')

/** Kleines PDF mit Text, damit ein Beleg ohne Vorlage und ohne Texterkennung entsteht */
const pdf = (name, zeilen) => {
  const w = { 'ä': '\\344', 'ö': '\\366', 'ü': '\\374', 'ß': '\\337', '’': '\\222', '€': '\\200' }
  const text = zeilen.map((z) => `(${z.replace(/[()\\]/g, '\\$&').replace(/[äöüß’€]/g, (c) => w[c])}) Tj T*`).join('\n')
  const strom = `BT /F1 12 Tf 20 TL 60 760 Td\n${text}\nET`
  const teile = ['<< /Type /Catalog /Pages 2 0 R >>', '<< /Type /Pages /Kids [3 0 R] /Count 1 >>', '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>', `<< /Length ${strom.length} >>\nstream\n${strom}\nendstream`, '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>']
  let s = '%PDF-1.4\n'; const ab = teile.map((t, i) => { const p = s.length; s += `${i + 1} 0 obj\n${t}\nendobj\n`; return p }), x = s.length
  s += `xref\n0 6\n0000000000 65535 f \n${ab.map((p) => String(p).padStart(10, '0') + ' 00000 n \n').join('')}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n${x}\n%%EOF\n`
  return new File([s], name, { type: 'application/pdf' })
}

const L = {
  AT: {
    name: 'Österreich', ort: 'in Österreich', waehrung: 'EUR', einheit: '€', rahmen: 'EKR', kasse: 'Kassabuch', status: ['Ja, zum Beispiel 20 %', 'Nein, ich bin Kleinunternehmer', 'Nein, meine Leistung ist aus einem anderen Grund steuerfrei'],
    frage: 'Schreibst du Umsatzsteuer', takt: 'Wie oft gibst du', methode: ['Istbesteuerung', 'ist'], bilanz: /GmbH braucht immer eine Bilanz/, iban: 'AT611904300234573201', stand: '1.234,50 €', reiter: ['Einnahmen-Ausgaben', 'Umsatzsteuer', 'EU-Meldung'], steuerfeld: 'Umsatzsteuer auf deinen Rechnungen',
    // Bareinnahme 1.200,00 mit 20 %: 1.200 × 20/120 = 200,00. Barausgabe 120,00 mit 20 %: 20,00. Zahllast 180,00.
    ein: ['4000', 'AUST20', 120000], aus: ['7600', 'AVST20', 12000], last: '180,00', bericht: 'Umsatzsteuer', kennzahl: ['022', '060'], fremd: 'VST19', fremdText: 'in Österreich nicht',
    beleg: ['Bürohaus Donau GmbH', 'Rechnung Nr. 88', `Rechnungsdatum: ${punkte}`, 'UID-Nr.: ATU10223006', 'Nettobetrag 1.028,75 €', '20 % USt 205,75 €', 'Rechnungsbetrag 1.234,50 €'], brutto: 123450, schluessel: 'AVST20',
    waehrungsbeleg: ['Ferner Laden', 'Rechnung Nr. 9', `Datum: ${punkte}`, 'Total CHF 119.00'], fremdeW: 'CHF',
    nie: /DATEV|XRechnung|ZUGFeRD|ELSTER|SKR0|EÜR|§ 13b|§ 19 UStG|§ 4 UStG|GoBD|§ 14b|§ 146|CHF 1/, anders: 'Schweiz', andersW: 'CHF',
  },
  CH: {
    name: 'Schweiz', ort: 'in der Schweiz', waehrung: 'CHF', einheit: 'CHF', rahmen: 'KMU', kasse: 'Kassabuch', status: ['Ja, nach der effektiven Methode', 'Ja, mit Saldosteuersatz', 'Nein, ich bin nicht steuerpflichtig'],
    frage: 'Rechnest du MWST', takt: 'Wie rechnest du', methode: ['Vereinbarte Entgelte', 'soll'], bilanz: /GmbH führt immer eine volle Buchhaltung/, iban: 'CH9300762011623852957', stand: 'CHF 1’234.50', reiter: ['Erfolgsrechnung', 'Vermögen', 'MWST'], steuerfeld: 'MWST auf deinen Rechnungen',
    // Bareinnahme 1’081.00 mit 8,1 %: 1’081 × 81/1081 = 81.00. Barausgabe 108.10 mit 8,1 %: 8.10. Geschuldet 72.90.
    ein: ['3200', 'CUST81', 108100], aus: ['6500', 'CVST81I', 10810], last: '72.90', bericht: 'MWST', kennzahl: ['303', '405'], fremd: 'VST19', fremdText: 'in der Schweiz nicht',
    beleg: ['Muster Informatik AG', 'Rechnung Nr. 2026-14', `Rechnungsdatum ${punkte}`, 'MWST-Nr. CHE-109.322.551 MWST', 'Zwischentotal 1’142.00', '8.1 % MWST 92.50', 'Rechnungsbetrag CHF 1’234.50'], brutto: 123450, schluessel: 'CVST81',
    waehrungsbeleg: ['Ferner Laden', 'Rechnung Nr. 9', `Datum: ${punkte}`, 'Gesamtbetrag 119,00 EUR'], fremdeW: 'EUR',
    nie: /DATEV|XRechnung|ZUGFeRD|ELSTER|SKR0|EÜR|§ 13b|UStG|GoBD|§ 14b|§ 146|Finanzamt|Finanzamts|Umsatzsteuer|€|EUR/, anders: 'Österreich', andersW: 'EUR',
  },
}
const land = (await api('bootstrap')).land_vorgabe, r = L[land]
if (!r) throw new Error('Aufruf mit --region AT oder CH')
let firma = 0

await step('Willkommen', async () => {
  await head('Willkommen'); check(!!btn('Erst mit Beispielen') && an(r.name) && document.activeElement?.textContent.includes('Meine Firma einrichten'), `Beispiele sind auf ${r.name} voreingestellt, der Hauptknopf hat den Fokus`)
  await antwort(r.anders); check(an(r.anders) && !an(r.name), 'Das Land der Beispielfirma lässt sich ändern'); await antwort(r.name); check(!!btn('Sicherung zurückspielen'), 'Sicherung zurückspielen geht')
  await click('Meine Firma einrichten')
})
await step('Land vor der Steuer', async () => {
  await head('Wie heißt deine Firma'); check(an(r.name) && !an('Deutschland'), `Vorbelegt nach der Region des Systems: ${r.name}`)
  check(/Region deines/.test($('.start').textContent) && $('.start').textContent.includes(`(${r.waehrung})`), 'Der Einstieg sagt, woher die Vorgabe kommt und welche Währung gilt')
  check(/erste Fassung/.test($('.start').textContent) && /nicht geprüft/.test($('.start').textContent), 'Hinweis auf die erste Fassung steht da')
  await antwort('Deutschland'); check(an('Deutschland') && !/erste Fassung/.test($('.start').textContent), 'Die Vorgabe lässt sich ändern'); await fill('Name der Firma', 'Atelier Grenzfall'); await click('Weiter'); await head('Schreibst du Umsatzsteuer'); check($$('.start .choice').length === 3 && /19 %/.test($('.start').textContent), 'Mit Deutschland kommen die deutschen Fragen')
  await click('Zurück'); await head('Wie heißt'); await antwort(r.name); check(field('Name der Firma').value === 'Atelier Grenzfall', 'Der Name bleibt beim Wechsel stehen')
  await antwort('GmbH'); check(r.bilanz.test($('.start').textContent), 'GmbH: Hinweis zum Abschluss nach dem Recht des Landes'); await antwort('Einzelunternehmen'); await click('Weiter')
})
await step('Steuerfragen des Landes', async () => {
  await head(r.frage); check(r.status.every((s) => $$('.start .choice b').some((b) => b.textContent.trim() === s)), 'Drei Antworten des Landes')
  await click('Weiß ich nicht'); check(!r.nie.test(sichtbar($('.start'))), 'Hilfe ohne deutsches Recht')
  if (land === 'CH') {
    await antwort(r.status[1]); await click('Weiter'); await head(r.takt); await click('Weiter'); check(/Saldosteuersatz/.test(problem()), 'Ohne bewilligten Satz geht es nicht weiter'); await fill('Bewilligter Saldosteuersatz in Prozent', '6,2')
    check(/halbjährlich/.test($('.start').textContent), 'Saldosteuersatz: halbjährliche Abrechnung'); await click('Zurück'); await head(r.frage)
    await antwort(r.status[2]); await click('Weiter'); await head('Bankkonto'); check(/3 von 3/.test($('.progress').textContent), 'Nicht steuerpflichtig: keine Frage zur Abrechnung'); await click('Zurück'); await head(r.frage)
  } else {
    await antwort(r.status[2]); check(!!field('Ziffer der Befreiung (freiwillig)'), 'Andere Befreiung: Die Ziffer trägt der Nutzer selbst ein')
    await antwort(r.status[1]); await click('Weiter'); await head('Bankkonto'); check(/3 von 3/.test($('.progress').textContent), 'Kleinunternehmer: keine Frage zur Voranmeldung'); await click('Zurück'); await head(r.frage)
  }
  await antwort(r.status[0]); await click('Weiter'); await head(r.takt); check(an('Jedes Quartal') && an(r.methode[0]), `Vorgabe: vierteljährlich, ${r.methode[0]}`); await click('Weiter')
})
await step('Bankkonto', async () => {
  await head('Bankkonto'); check(/von 4/.test($('.progress').textContent), 'Keine Frage nach SKR03 oder SKR04')
  await fill('IBAN (freiwillig)', r.iban); await fill('Kontostand zu Beginn', land === 'CH' ? "1'234.50" : '1.234,50'); await click('Firma anlegen'); await head('startklar')
  const b = await api('bootstrap'), c = b.companies[0], k = await api('bank.list', { company: c.id }); firma = c.id
  check(b.companies.length === 1 && c.land === land && c.vat_method === r.methode[1] && c.vat_period === 'quartal' && c.legal_form === 'Einzelunternehmen', 'Land und Antworten sind gespeichert')
  check(k[0].balance === 123450, `Kontostand ${r.stand} ist angekommen`); await click('Später, erst zur Übersicht'); await wait(() => $('.setup'), 'Übersicht')
})
await step('Leiste und Übersicht', async () => {
  const leiste = $$('aside nav button span').map((x) => x.textContent); check(leiste.includes('Rechnungen') && leiste.includes(r.kasse), `Die Leiste zeigt „${r.kasse}“ und Rechnungen`)
  check(sichtbar().includes(r.stand), `Übersicht zeigt ${r.stand}`)
  // Über die Suche ist alles erreichbar, was es im Land gibt, und nichts, was es nicht gibt
  await key('k', { metaKey: true }); await wait(() => $('.palette-in input'), 'Suche'); for (const [t, soll] of [['Kontoauszug importieren', true], ['Neue Rechnung', true], ['Neues Angebot', true], ['Lieferantenrechnungen', true], ['DATEV', false], ['Zusammenfassende', land === 'AT']]) { await type($('.palette-in input'), t); await sleep(300); const da = $$('.palette [role=option]').some((x) => x.textContent.includes(t)); check(da === soll, `Suche „${t}“: ${da ? 'gefunden' : 'nicht vorhanden'}`) }
  await key('Escape'); await wait(() => !$('.palette-in'), 'zu')
})
await step('Land wechseln, solange die Firma leer ist', async () => {
  // Der Kontostand aus dem Einstieg ist schon gebucht und hält das Land fest. Mit 0 ist die Firma wieder leer.
  await nav('Einstellungen'); await wait(() => /Anfangsbestand/.test($('.settings .card').textContent) && field('Land der Buchhaltung').disabled, 'Sperre wegen des Kontostands'); check(true, 'Ein gebuchter Anfangsbestand sperrt den Wechsel, die App nennt ihn beim Namen')
  const konto = (await api('bank.list', { company: firma }))[0], stand = (n) => api('bank.save', { company: firma, id: konto.id, name: konto.name, iban: konto.iban, opening: n, opening_date: konto.opening_date }); await stand(0); await nav('Bank')
  await nav('Einstellungen'); const f = await wait(() => { const x = field('Land der Buchhaltung'); return x && !x.disabled && x }, 'Auswahl des Landes'); check(f.value === land && $('.settings .card h2').textContent === 'Land', 'Das Land steht oben unter „Firma und Steuer“')
  const ziel = [...f.options].find((o) => o.textContent.startsWith(r.anders)).value
  await type(f, ziel); await wait(() => $('.modal'), 'Nachfrage'); check($('.modal').textContent.includes(r.anders) && $('.modal').textContent.length > 80, 'Vorher sagt die App, was sich ändert'); await click('Abbrechen', '.modal'); await wait(() => !$('.modal'), 'zu'); check((await api('bootstrap')).companies[0].land === land, 'Abbrechen ändert nichts')
  await type(field('Land der Buchhaltung'), ziel); await click('Land ändern', '.modal'); await wait(() => new RegExp(`${r.andersW}\\)`).test(field('Land der Buchhaltung')?.selectedOptions[0].textContent ?? ''), 'gewechselt'); check((await api('bootstrap')).companies[0].land === ziel, `Gewechselt auf ${r.anders}`)
  await nav('Übersicht'); check(sichtbar().includes(r.andersW === 'CHF' ? 'CHF' : '€') && !sichtbar().includes(r.stand), 'Die Übersicht zeigt sofort die andere Währung')
  await nav('Einstellungen'); await wait(() => field('Land der Buchhaltung') && !field('Land der Buchhaltung').disabled, 'Auswahl'); await type(field('Land der Buchhaltung'), land); await click('Land ändern', '.modal'); await until(async () => (await api('bootstrap')).companies[0].land === land); await wait(() => !$('.modal') && field('Land der Buchhaltung')?.value === land, 'zurück')
  await nav('Protokoll'); await wait(() => /Land geändert/.test($('main').textContent), 'Protokoll'); const zeilen = $$('.audit tbody tr').map((x) => x.textContent).filter((x) => /Land geändert/.test(x)); check(zeilen.length === 2 && zeilen.every((x) => x.includes(r.name) && /Land:\s/.test(x) && /Währung:\s/.test(x)), 'Beide Wechsel stehen in Klartext im Protokoll: ' + zeilen[0]); await stand(123450)
})
await step('Einstellungen des Landes', async () => {
  await nav('Einstellungen'); await wait(() => field(r.steuerfeld), 'Steuerstatus'); check(!field('Beraternummer') && !!field('Kürzel der Rechnungsnummer'), 'Keine DATEV-Nummern, aber ein Kürzel für Rechnungen')
  if (land === 'CH') {
    await type(field(r.steuerfeld), 'saldo'); await wait(() => field('Bewilligter Saldosteuersatz in Prozent'), 'Saldosteuersatz'); await fill('Bewilligter Saldosteuersatz in Prozent', '6,2'); await until(async () => (await api('bootstrap')).companies[0].saldo?.saetze?.[0] === '6.2')
    const c = (await api('bootstrap')).companies[0]; check(c.vat_mode === 'saldo' && c.vat_period === 'halbjahr' && c.saldo.saetze[0] === '6.2', 'Saldosteuersatz 6,2 % mit halbjährlicher Abrechnung gespeichert')
    await nav('Auswertungen'); await click('MWST', '.filters'); await wait(() => /Saldosteuersatz/.test($('.report')?.textContent ?? ''), 'Abrechnung'); check(/Halbjahr/.test($('main').textContent), 'Die Abrechnung nach Saldosteuersatz läuft über ein Halbjahr')
    await nav('Einstellungen'); await wait(() => field(r.steuerfeld), 'Steuerstatus'); await type(field(r.steuerfeld), 'regel'); await until(async () => (await api('bootstrap')).companies[0].vat_period === 'quartal'); check((await api('bootstrap')).companies[0].vat_mode === '', 'Zurück zur effektiven Methode')
    await fill('Bis zu diesem Betrag sofort als Aufwand buchen', '1’000.00'); await until(async () => (await api('bootstrap')).companies[0].gwg_limit === 100000); check((await api('bootstrap')).companies[0].gwg_limit === 100000, 'Eigene Grenze für Kleingeräte: CHF 1’000')
  } else {
    await type(field(r.steuerfeld), 'befreit'); await wait(() => field('Ziffer der Befreiung'), 'Ziffer'); await fill('Ziffer der Befreiung', '19'); await until(async () => (await api('bootstrap')).companies[0].vat_exempt === '19'); check((await api('bootstrap')).companies[0].vat_exempt === '19', 'Ziffer der Befreiung gespeichert')
    await nav('Einstellungen'); await wait(() => field(r.steuerfeld), 'Steuerstatus'); await type(field(r.steuerfeld), 'regel'); await until(async () => (await api('bootstrap')).companies[0].vat_exempt === ''); check((await api('bootstrap')).companies[0].status === 'regel', 'Zurück zum Regelfall')
    await fill('UID', 'ATU10223007'); await wait(() => /Prüfziffer/.test(toast()), 'Absage'); check((await api('bootstrap')).companies[0].vat_id === '', 'Falsche Prüfziffer der UID wird abgelehnt'); await fill('UID', 'ATU 10223006'); await until(async () => (await api('bootstrap')).companies[0].vat_id !== ''); check((await api('bootstrap')).companies[0].vat_id === 'ATU10223006', 'Gültige UID gespeichert')
  }
})
await step('Kasse und Steuerauswertung', async () => {
  await nav(r.kasse)
  if (land === 'AT') check(/keine Registrierkasse nach RKSV/.test($('.kasse-hinweis').textContent) && /15\.000 €/.test($('.kasse-hinweis').textContent) && /7\.500 €/.test($('.kasse-hinweis').textContent) && !$('.kasse-hinweis button'), 'Hinweis zur RKSV steht fest über dem leeren Kassabuch')
  await click('Erste Bewegung buchen'); await wait(() => $('.modal'), 'Fenster'); await fill('Betrag brutto', String(r.ein[2] / 100).replace('.', ','), '.modal')
  const auswahl = [...field('Steuer', $('.modal')).options].map((o) => o.value); check(auswahl.length > 2 && !auswahl.some((x) => /^(UST|VST|RC|IGE)/.test(x)), 'Zur Wahl stehen nur Steuerschlüssel des Landes: ' + auswahl.join(', '))
  await type(field('Steuer', $('.modal')), r.ein[1]); await click('Buchen', '.modal-foot'); await wait(() => !$('.modal'), 'gebucht')
  await api('cash.book', { company: firma, kind: 'ausgabe', date: heute, amount: r.aus[2], account: r.aus[0], tax: r.aus[1], text: 'Papier', reference: '' })
  for (const [m, p] of [['cash.book', { kind: 'ausgabe', date: heute, amount: 1000, account: r.aus[0], tax: r.fremd, text: 'x', reference: '' }], ['datev.export', { from: heute, to: heute, locked_only: false }], ['invoice.xml', { id: 1 }]]) { const e = await api(m, { company: firma, ...p }).then(() => '', (x) => String(x?.message ?? x)); check(e.includes(m === 'cash.book' ? r.fremdText : 'nur für Firmen in Deutschland'), `Der Rechenkern sperrt ${m === 'cash.book' ? 'den deutschen Steuerschlüssel' : m}: ${e.slice(0, 90)}`) }
  await nav('Übersicht'); await nav('Auswertungen'); check(r.reiter.every((x) => $$('.filters [role=radio]').some((b) => b.textContent === x)), 'Reiter des Landes: ' + $$('.filters [role=radio]').map((b) => b.textContent).join(', '))
  await click(r.bericht, '.filters'); await wait(() => $('.report-table'), 'Auswertung'); const t = sichtbar($('.report')); check(t.includes(r.last), `${r.bericht}: ${r.last} ${r.einheit}`); check(r.kennzahl.every((k) => t.includes(k)), 'Mit den Nummern des Formulars: ' + r.kennzahl.join(', '))
  check(/erste Fassung/.test(t), 'Hinweis auf die erste Fassung auch hier'); check(/ nicht verbunden/.test(t), 'Keine Übertragung an das Amt behauptet')
  await nav('Übersicht'); await wait(() => sichtbar().includes(r.last), 'Steuer auf der Übersicht'); check(true, 'Dieselbe Zahl steht auf der Übersicht')
})
await step('Belege', async () => {
  const lies = async (name, zeilen) => { const vor = (await api('doc.list', { company: firma })).length; await drop([pdf(name, zeilen)]); await until(async () => (await api('doc.list', { company: firma })).length > vor, 60000); const l = await api('doc.list', { company: firma }); return api('doc.get', { company: firma, id: Math.max(...l.map((x) => x.id)) }) }
  const d = await lies('inland.pdf', r.beleg); check(d.gross === r.brutto && d.positions[0].tax.startsWith(r.schluessel) && !d.warnings.some((w) => /Prüfziffer/.test(w)), `Beleg aus dem eigenen Land: ${d.gross / 100}, ${d.positions[0].tax}`)
  await nav('Belegeingang'); await wait(() => $('.doc-form'), 'Beleg'); await sleep(400); check(sichtbar($('.queue')).includes(r.stand), 'Die Liste zeigt den Betrag in der Schreibweise des Landes'); check(sichtbar($('.queue')).split(r.einheit).length >= 2, 'Mit Währung')
  const x = await lies('deutsch.pdf', ['Papierhaus Muster GmbH', 'Rechnung Nr. PH-100', `Datum: ${punkte}`, 'USt-IdNr. DE123456789', 'Netto 100,00', 'zzgl. 19 % MwSt 19,00', land === 'CH' ? 'Gesamtbetrag 119,00 CHF' : 'Gesamtbetrag 119,00 EUR'])
  check(x.origin === 'DE' && x.fremde_steuer === true && x.positions.every((p) => p.tax === 'OHNE'), 'Deutsche Steuer wird erkannt und ist keine Vorsteuer')
  await nav('Belegeingang'); $(`[data-id="${x.id}"]`).click(); await wait(() => field('Land des Lieferanten'), 'Frage nach dem Land'); await sleep(300); check(/Vorsteuer/.test(sichtbar($('.doc-form'))) && /Deutschland/.test(sichtbar($('.doc-form'))), 'Die App sagt, warum')
  const w = await lies('fremd.pdf', r.waehrungsbeleg); check(w.currency === r.fremdeW && w.gross === 0 && w.original_gross === 11900, `Beleg in ${r.fremdeW} wird nicht als ${r.waehrung} gelesen`)
  await nav('Belegeingang'); $(`[data-id="${w.id}"]`).click(); await wait(() => field(`Betrag brutto in ${r.waehrung}`), 'Feld für den eigenen Betrag'); check(new RegExp(`Trage den Betrag in ${r.waehrung} ein`).test($('.doc-form').textContent), 'Die App bittet um den Betrag in eigener Währung')
  const nein = await api('doc.confirm', { company: firma, id: w.id }).then(() => '', (e) => String(e)); check(!!nein, 'Ohne ihn bucht der Rechenkern nicht')
  await fill(`Betrag brutto in ${r.waehrung}`, '112,00'); await until(async () => (await api('doc.get', { company: firma, id: w.id })).amount_ok); const n = await api('doc.get', { company: firma, id: w.id }); check(n.gross === 11200 && n.original_gross === 11900 && /0[.,]9412/.test(n.kurs), `Original, Betrag und Kurs bleiben erhalten: ${n.kurs}`)
})
await step('Kontoauszug in fremder Währung', async () => {
  const csv = `Buchungsdatum;Betrag;Währung;Name;Verwendungszweck\n${punkte};-50,00;${r.fremdeW};Laden;Einkauf\n`, e = await api('tx.preview', { company: firma, b64: btoa(unescape(encodeURIComponent(csv))) }).then((v) => JSON.stringify(v), (x) => String(x)); check(new RegExp(r.fremdeW).test(e) && /Währung|lautet|führt/.test(e), 'Der Kern lehnt ihn mit Erklärung ab: ' + e.slice(0, 140))
})
await step('Mit Daten ist das Land fest', async () => {
  await nav('Einstellungen'); await wait(() => field('Land der Buchhaltung')?.disabled && btn('Neue Firma anlegen'), 'Sperre'); check(/Buchung|Beleg/.test($('.settings .card').textContent), 'Die App sagt, warum'); const e = await api('land.wechseln', { company: firma, land: 'DE' }).then(() => '', (x) => String(x)); check(!!e && (await api('bootstrap')).companies[0].land === land, 'Auch der Rechenkern lehnt ab')
})
await step('Rundgang ohne deutsches Recht', async () => {
  const funde = []; const lies = (wo) => { const m = sichtbar().match(r.nie); if (m) funde.push(`${wo}: …${sichtbar().slice(Math.max(0, m.index - 50), m.index + 40)}…`) }
  // Der Beleg in fremder Währung und der aus Deutschland dürfen ihre Wörter nennen
  for (const v of $$('aside nav button span').map((x) => x.textContent).filter((v) => !['Belegeingang', 'Protokoll', 'Einstellungen', 'Belege'].includes(v))) { await nav(v); await sleep(250); lies(v) }
  await nav('Auswertungen'); for (const b of $$('.filters:first-of-type [role=radio]').map((x) => x.textContent)) { await click(b, '.filters'); await wait(() => !$('main .loading'), b); await sleep(200); lies('Auswertung ' + b) }
  await nav('Einstellungen'); for (const b of $$('.filters [role=radio]').map((x) => x.textContent)) { await click(b, '.filters'); await sleep(300); lies('Einstellungen ' + b) }
  await click('Sicherung und Daten', '.filters'); await click('Daten übernehmen'); await wait(() => title() === 'Umstieg', 'Umstieg'); lies('Umstieg')
  for (const v of ['Übersicht', 'Auswertungen', 'Anlagen', 'Monatsabschluss']) { await nav(v); await key('F1'); await wait(() => $('.help-dialog'), 'Hilfe'); const h = $('.help-dialog').textContent, m = h.match(r.nie) ?? h.match(/§|800 Euro/); if (m) funde.push(`Hilfe ${v}: ${m[0]}`); if (!new RegExp(`Hilfe für Firmen ${r.ort}`).test(h) || !/und was nicht/.test(h)) funde.push(`Hilfe ${v}: Lücken des Landes fehlen`); await key('Escape'); await wait(() => !$('.modal'), 'zu') }
  check(!funde.length, 'Kein Bildschirm nennt deutsches Recht, DATEV oder eine fremde Währung'); funde.slice(0, 12).forEach((x) => log('  ' + x))
})
await step('Firmen in mehreren Ländern nebeneinander', async () => {
  $('.company > button').click(); await sleep(150); await click('Neue Firma', '.company .menu'); await head('Wie heißt deine Firma'); await antwort('Deutschland'); await fill('Name der Firma', 'Nachbar Nord'); await click('Weiter'); await head('Schreibst du'); await antwort('Ja'); await click('Weiter'); await head('Wie oft'); await click('Weiter'); await head('Steuerberatung'); await antwort('Nein'); await click('Weiter'); await head('Bankkonto'); await click('Später eintragen'); await head('startklar'); await click('Später, erst zur Übersicht'); await wait(() => /Nachbar Nord/.test($('.company').textContent), 'zweite Firma')
  await nav('Auswertungen'); check($$('.filters [role=radio]').some((b) => b.textContent === 'EÜR') && $$('aside nav button span').some((x) => x.textContent === 'Rechnungen'), 'Die deutsche Firma zeigt EÜR und Rechnungen')
  const a = await api('report', { company: firma, id: land === 'AT' ? 'uva' : 'mwst', from: `${heute.slice(0, 4)}-01-01`, to: `${heute.slice(0, 4)}-12-31` }); check(JSON.stringify(a.rows).includes(land === 'AT' ? '18000' : '7290'), 'Die Zahlen der ersten Firma gelten weiter, obwohl gerade eine deutsche offen ist')
  $('.company > button').click(); await sleep(150); btn('Atelier Grenzfall', $('.company .menu')).click(); await wait(() => /Atelier Grenzfall/.test($('.company').textContent), 'gewechselt'); await nav('Übersicht'); check(sichtbar().includes(r.einheit) && $$('aside nav button span').some((x) => x.textContent === r.kasse), 'Zurück in der ersten Firma gelten wieder deren Regeln')
})
await end()
