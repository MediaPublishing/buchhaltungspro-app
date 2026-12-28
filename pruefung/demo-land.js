// Einmal durch den Monat mit der Demo-Firma für Österreich oder die Schweiz, vom Beleg bis zur Steuerauswertung.
// Aufruf mit --fresh --region AT oder CH, siehe alle.sh. Alle erwarteten Beträge sind von Hand gerechnet, der Rechenweg steht dabei.
const api = (method, params = {}) => inv('api', { method, params: { company: firma, ...params } })
const text = (el) => { const k = el.cloneNode(true); k.querySelectorAll('select').forEach((x) => x.remove()); return k.textContent.replace(/\u00a0/g, ' ') }
const L = {
  AT: {
    name: 'Österreich', eingang: 7, w: '€', kasse: 'Kassabuch', bericht: 'Umsatzsteuer', reiter: ['Einnahmen-Ausgaben', 'BWA', 'Summen und Salden', 'Umsatzsteuer', 'EU-Meldung', 'Offene Posten', 'Journal'],
    // Umsatz 6.316,00 (Rechnung in recognition/tests/demo_dach.rs), dazu der Abschlag des Museums 1.000,00 / 1,2 = 833,33. 7.149,33 × 20 % = 1.429,87.
    // Vorsteuer aus den PDF-Belegen 1.014,32 (ebenda), dazu die Fotos: Gasthaus 4,25 + 5,54 und Kaufhalle 1,79 + 2,41 = 13,99, zusammen 1.028,31. 1.429,87 - 1.028,31 = 401,56.
    steuer: ['7.149,33', '1.429,87', '1.028,31', '401,56'], kz: ['022', '057', '060', '066'],
    // 2,5 × 1.200,00 = 3.000,00, dazu 20 % = 600,00
    summe: '3.600,00', mahnung: 'Betreibungskosten',
    nie: /DATEV|XRechnung|ZUGFeRD|ELSTER|SKR|EÜR|§ ?13b|§ ?19 UStG|§ ?4 UStG|GoBD|CHF/,
  },
  CH: {
    name: 'Schweiz', eingang: 8, w: 'CHF', kasse: 'Kassabuch', bericht: 'MWST', reiter: ['Erfolgsrechnung', 'Vermögen', 'BWA', 'Summen und Salden', 'MWST', 'Offene Posten', 'Journal'],
    // Geschuldet 1’026.41. Vorsteuer aus den PDF-Belegen 279.02 (Rechnung in recognition/tests/demo_dach.rs),
    // dazu die Fotos: Restaurant 8.58 und Kaufhalle 0.81 + 0.67 = 10.06, zusammen 289.08. 1’026.41 - 289.08 = 737.33.
    steuer: ['13’960', '1’026.41', '289.08', '737.33'], kz: ['200', '221', '303', '383', '405', '500'],
    // 2,5 × 1’200.00 = 3’000.00, dazu 8,1 % = 243.00
    summe: '3’243.00', mahnung: 'Mahngebühr',
    nie: /DATEV|XRechnung|ZUGFeRD|ELSTER|SKR|EÜR|§ ?13b|UStG|GoBD|Finanzamt|Umsatzsteuer|€|EUR/,
  },
}
const land = (await inv('api', { method: 'bootstrap', params: {} })).land_vorgabe, r = L[land]
if (!r) throw new Error('Aufruf mit --region AT oder CH')
let firma = 0
const funde = []
/** Durchsucht alles, was gerade zu sehen ist. Der eine Beleg in Euro nennt seinen Betrag auch in der Schweiz, sonst nichts. */
const lies = (wo, erlaubt = /EUR 90[.,]00|lautet auf EUR/g) => { const t = text(document.body).replace(erlaubt, ' '), m = t.match(r.nie); if (m) funde.push(`${wo}: …${t.slice(Math.max(0, m.index - 60), m.index + 50)}…`) }
const zu = async () => { await key('Escape'); await wait(() => !$('.modal'), 'Fenster zu') }

await step('Demo-Firma anlegen', async () => {
  await wait(() => /Willkommen/.test($('.start h1')?.textContent), 'Willkommen'); lies('Willkommen'); await click('Erst mit Beispielen ausprobieren')
  await wait(() => title() === 'Belegeingang' && $('.doc-form'), 'Demo-Firma', 90000)
  const c = (await inv('api', { method: 'bootstrap', params: {} })).companies[0]; firma = c.id
  check(c.land === land && c.is_demo === 1, `Die Beispielfirma sitzt in ${r.name}: ${c.name}`); check(badge('Belegeingang') === r.eingang, `${badge('Belegeingang')} Belege warten, darunter ein Foto`)
  check((await api('doc.list', { status: 'neu' })).some((d) => /Kupferkessel/.test(d.partner)), 'Auch das Foto ist gelesen')
})
await step('Belege hineinziehen', async () => {
  const f = await api('demo.files'); await drop(f.filter((x) => /\.(pdf|jpg)$/i.test(x.name)).map(file)); await until(async () => (await api('doc.list', { status: 'neu' })).length === r.eingang + 4, 60000); await wait(() => badge('Belegeingang') === r.eingang + 4, 'Eingang')
  check(true, 'Drei PDF und ein Foto sind dazugekommen'); await wait(() => !$('.spinner') && $('.doc-form'), 'gelesen', 60000); await sleep(400)
  const nq = (await api('doc.list', { status: 'neu' })); const strom = await api('doc.get', { id: nq.find((d) => /werke/.test(d.partner)).id })
  if (land === 'CH') check(strom.fields.qr && strom.gross === 8540 && /QR-Code/.test(strom.fields.fields.gross.hint), 'Betrag und IBAN kommen aus dem Zahlteil, den die App aus dem PDF liest')
  else check(strom.gross === 9480 && !strom.fields.qr, 'Stromrechnung gelesen: 94,80 €')
})
await step('Belege prüfen und buchen', async () => {
  await nav('Belegeingang')
  for (let i = 0; i < 14 && badge('Belegeingang') > 0; i++) {
    await wait(() => $('.doc-form') && field('Lieferant'), 'Beleg offen'); await sleep(200); const n = badge('Belegeingang'), name = field('Lieferant').value; lies('Beleg ' + name, land === 'CH' && /Lumen/.test(name) ? /.*/gs : undefined)
    const eigen = field('Betrag brutto in CHF'); if (eigen && land === 'CH') { check(/Trage den Betrag in CHF ein/.test($('.doc-form').textContent), 'Der Beleg in Euro wartet auf den Betrag in Franken'); await fill('Betrag brutto in CHF', '85.14'); await until(async () => (await api('doc.list', { status: 'neu' })).some((d) => /Lumen/.test(d.partner) && d.gross === 8514)); await sleep(300) }
    await log(`  ${name} | ${$('.position .picker input')?.value}`); await key('Enter', { metaKey: true }); await wait(() => badge('Belegeingang') === n - 1, 'gebucht: ' + name + ' ' + toast(), 8000); await sleep(250)
  }
  check(badge('Belegeingang') === 0, 'Eingang leer')
})
await step('Rechnungen bezahlen', async () => {
  await nav('Bank'); lies('Bank'); await click('Rechnungen bezahlen'); await wait(() => $('.pay-bar'), 'Bezahlen'); lies('Bezahlen'); check(text($('main')).includes(land === 'CH' ? 'Noch bei keiner Schweizer Bank getestet' : 'SEPA-Datei'), 'Der Stand der Prüfung steht dabei')
  const frei = $$('tbody [type=checkbox]').filter((x) => !x.disabled); check(frei.length >= 3, `${frei.length} Rechnungen lassen sich bezahlen`); if (!frei.some((x) => x.checked)) frei[0].click(); await sleep(200)
  await click('Zahlungsdatei sichern'); await wait(() => /Zahlungsdatei gesichert/.test(toast()), 'Datei ' + toast()); check(toast().includes(land === 'CH' ? 'im E-Banking' : 'im Online-Banking'), 'Zahlungsdatei gesichert')
})
await step('Kontoauszug einlesen', async () => {
  const f = await api('demo.files'); await drop(f.filter((x) => /CAMT/.test(x.name)).map(file)); await wait(() => $('.modal .list'), 'Vorschau'); lies('Kontoauszug'); await click('importieren', '.modal-foot'); await wait(() => /neue/.test(toast()), 'importiert'); check(/automatisch zugeordnet/.test(toast()), 'Der Auszug ordnet sich zu: ' + toast())
  if (land === 'CH') { const t = await api('tx.list', {}); check(t.filter((x) => /MORGENKORN/.test(x.name) && x.date === '2026-12-10').every((x) => x.status !== 'offen'), 'Beide Zahlungen der Bäckerei finden über die QR-Referenz ihre Rechnung') }
})
await step('Aufgaben erledigen', async () => {
  await nav('Aufgaben'); lies('Aufgaben')
  for (let i = 0; i < 14; i++) { const t = $$('.queue > button').find((b) => /Beleg gefunden|Kontovorschlag/.test(b.textContent)); if (!t) break; const n = badge('Aufgaben'); t.click(); await sleep(250); lies('Aufgabe'); await key('Enter'); await wait(() => badge('Aufgaben') === n - 1 && !t.isConnected, 'angenommen: ' + t.textContent) }
  const klex = $$('.queue > button').find((b) => /Klex/.test(b.textContent)); check(!!klex, 'Die Kartenzahlung ohne Beleg bleibt offen')
  const n = badge('Aufgaben'); klex.click(); await sleep(250); await click('Ohne Beleg buchen', '.resolve'); const p = $('.resolve .picker input'); await type(p, 'büro'); await sleep(150); await key('Enter'); p.blur(); await sleep(150); await click('Buchen', '.direct'); await wait(() => badge('Aufgaben') === n - 1, 'ohne Beleg gebucht'); check(true, 'Ohne Beleg gebucht')
  await log('  Rest: ' + $$('.queue > button').map((b) => b.textContent).join(' ; '))
})
await step('Steuerauswertung', async () => {
  await nav('Auswertungen'); await click(r.bericht, '.filters'); await wait(() => $('.report-table'), r.bericht); if (btn('Quartal', $('.period'))) await click('Quartal', '.period'); for (let i = 0; i < 6 && !/4\. Quartal 2026/.test($('.stepper').textContent); i++) { $$('.stepper button')[/2027/.test($('.stepper').textContent) ? 0 : 1].click(); await sleep(300) }
  await wait(() => /4\. Quartal 2026/.test($('.stepper').textContent) && $('.report-table'), 'Quartal'); await sleep(400)
  const t = text($('.report')); r.steuer.forEach((x) => check(t.includes(x), `${r.bericht}: ${x}`)); if (!r.steuer.every((x) => t.includes(x))) await log('  ' + t.slice(0, 1500)); check(r.kz.every((k) => t.includes(k)), 'Mit den Nummern des Formulars'); check(/erste Fassung/.test(t), 'Hinweis auf die erste Fassung')
  for (const b of $$('.filters:first-of-type [role=radio]').map((x) => x.textContent)) { await click(b, '.filters'); await wait(() => !$('main .loading') && $('.report'), b); await sleep(250); lies('Auswertung ' + b); if (/^Summen/.test(b)) check(/Soll und Haben sind gleich/.test($('.report').textContent), 'Soll und Haben sind gleich') }
  check(r.reiter.every((x) => $$('.filters [role=radio]').some((b) => b.textContent === x)), 'Alle Auswertungen des Landes sind da')
})
await step('Rechnung schreiben', async () => {
  await key('n', { metaKey: true }); await wait(() => /Neue Rechnung/.test(title()), 'Rechnung'); lies('Neue Rechnung'); const s = field('Kunde'); await type(s, [...s.options].find((o) => /Kaltenbach/.test(o.textContent)).value)
  await type($('.item textarea'), 'Plakatserie, drei Motive'); const q = $('.item .qty'); await type(q, '2,5'); q.blur(); const m = $('.item .money-input input'); await type(m, '1200'); m.blur(); await wait(() => $('.sums')?.textContent.includes(r.summe) && $('.sheet img'), 'Summe'); check(true, `Summe ${r.w} ${r.summe}`)
  await key('Enter', { metaKey: true }); await wait(() => $('.modal'), 'Rückfrage'); await click('Rechnung stellen', '.modal-foot'); await wait(() => /RE-2026-0049/.test(title()), 'Nummer ' + toast()); await wait(() => $('.sheet img'), 'Vorschau'); lies('Gestellte Rechnung')
  await click('PDF sichern'); await wait(() => /RE-2026-0049\.pdf/.test(toast()), 'PDF'); check(true, 'Rechnung als PDF gesichert')
  const v = (await api('invoice.list')).find((x) => x.number === 'RE-2026-0049'), d = await api('doc.get', { id: (await api('invoice.get', { id: v.id })).document_id })
  check(d.gross === (land === 'AT' ? 360000 : 324300), 'Gebucht mit demselben Betrag'); check(!btn('E-Rechnung'), 'Kein Knopf für eine E-Rechnung')
})
await step('Mahnen', async () => {
  await nav('Rechnungen'); lies('Rechnungen'); [...$$('.list tbody tr')].find((x) => /RE-2026-0043/.test(x.textContent)).click(); await wait(() => btn('Zahlungserinnerung als PDF'), 'überfällig'); await click('Zahlungserinnerung als PDF'); await wait(() => $('.modal'), 'Fenster'); await wait(() => /im Jahr/.test($('.modal').textContent), 'Zinssatz'); lies('Mahnung')
  check($('.modal').textContent.includes(r.mahnung) && !$('.modal [type=checkbox]').checked, 'Zins und Gebühr sind freiwillig und aus'); await click('PDF sichern', '.modal-foot'); await wait(() => /gesichert/.test(toast()), 'gesichert ' + toast()); check(!/Ohne Zahlteil/.test(toast()), 'Zahlungserinnerung gesichert')
})
await step('Monat abschließen und exportieren', async () => {
  await nav('Monatsabschluss'); await wait(() => $('.closing'), 'Abschluss'); lies('Monatsabschluss')
  await nav('Buchungen'); lies('Buchungen'); await click('Festschreiben', '.page-head'); await wait(() => $('.modal .checks'), 'Prüfung'); await fill('Bis einschließlich', '30.11.2026', '.modal'); await sleep(300); lies('Festschreiben'); await click('Festschreiben', '.modal-foot'); await wait(() => /festgeschrieben/.test(toast()), 'festgeschrieben ' + toast()); check(true, 'Bis Ende November festgeschrieben')
  await nav('Export'); await click('Alle Buchungen'); await wait(() => btn('Excel sichern') && $('.checked'), 'Vorschau'); lies('Export'); check(/vorher anzusehen/.test($('main').textContent), `Die App bittet, ${land === 'CH' ? 'den Treuhänder' : 'die Kanzlei'} das Format ansehen zu lassen`)
  await click('CSV sichern'); await wait(() => /\.csv/.test(toast()), 'CSV ' + toast()); await click('Excel sichern'); await wait(() => /\.xlsx/.test(toast()), 'Excel ' + toast()); await wait(() => $$('.recent li').length >= 3, 'Verlauf'); check(true, 'CSV und Excel gesichert'); lies('Exportverlauf')
})
await step('Jeder Bildschirm in der Sprache des Landes', async () => {
  for (const v of $$('aside nav button span').map((x) => x.textContent)) {
    await nav(v); await sleep(200); lies(v); await key('F1'); await wait(() => $('.help-dialog'), 'Hilfe ' + v); lies('Hilfe ' + v); await zu()
  }
  await nav('Einstellungen'); for (const b of $$('.filters [role=radio]').map((x) => x.textContent)) { await click(b, '.filters'); await sleep(350); lies('Einstellungen ' + b) }
  await click('Sicherung und Daten', '.filters'); await click('Daten übernehmen'); await wait(() => title() === 'Umstieg', 'Umstieg'); lies('Umstieg')
  for (const [q, soll] of [['DATEV', 0], ['XRechnung', 0], ['ELSTER', 0], ['Hilfe', 1]]) { await key('k', { metaKey: true }); await type(await wait(() => $('.palette-in input'), 'Suche'), q); await sleep(350); const n = $$('.palette [role=option]').filter((x) => x.textContent.includes(q)).length; check(soll ? n > 0 : n === 0, `Suche „${q}“: ${n} Treffer`); await key('Escape'); await wait(() => !$('.palette-in'), 'zu') }
  check(!funde.length, 'Kein Bildschirm nennt fremdes Recht, fremde Programme oder eine fremde Währung'); for (const x of funde.slice(0, 20)) await log('  ' + x)
})
await step('Übersicht am Ende', async () => { await nav('Übersicht'); await wait(() => $('.figures'), 'Zahlen'); check(text($('main')).includes(r.w), 'Die Übersicht zeigt ' + r.w); await sleep(300) })
await end()
