// E-Rechnung, wiederkehrende Rechnungen, Zahlungsdatei, GiroCode, Kasse, Planung, Monatsabschluss, Belegordner und verschlüsselte Sicherung, mit der Demo-Firma.
// Im Datenordner muss „Gewählter Ordner“ einen Beleg enthalten, siehe lauf.sh.
const api = (method, params = {}) => inv('api', { method, params })
const text64 = (b) => new TextDecoder().decode(Uint8Array.from(atob(b), (c) => c.charCodeAt(0)))
const pad = (n) => String(n).padStart(2, '0'), now = new Date(), heute = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
const co = (await api('bootstrap')).companies[0].id
const list = (m, p = {}) => api(m, { company: co, ...p })

await step('Wiederkehrende Rechnung', async () => {
  const before = (await list('invoice.list')).length, kunde = (await list('contact.list')).find((c) => c.is_customer)
  await nav('Rechnungen'); await click('Wiederkehrend'); await click('Neue Vorlage'); await wait(() => $('.modal .item-row'), 'Vorlage')
  await wait(() => [...field('Kunde', $('.modal')).options].some((o) => o.value === String(kunde.id)), 'Kundenliste'); await type(field('Kunde', $('.modal')), String(kunde.id)); await fill('Bezeichnung für dich', 'Wartung', '.modal')
  await type($('.modal .item textarea'), 'Wartung {MONAT} {JAHR}'); const p = $('.modal .item-row .money-input input'); await type(p, '250,00'); p.blur(); await sleep(150)
  check(/297,50/.test($('.modal .sums').textContent), 'Summe 297,50 € schon beim Schreiben'); await click('Speichern', '.modal'); await wait(() => /fällige Rechnung/.test(toast()), 'Hinweis')
  const after = await list('invoice.list'); check(after.length === before + 1 && after.some((i) => i.status === 'entwurf' && i.gross === 29750), 'Die heute fällige Rechnung liegt als Entwurf bereit')
  await nav('Rechnungen'); await click('Wiederkehrend'); await wait(() => $('.list tbody tr'), 'Liste'); check(/jeden Monat/.test($('.list').textContent) && /297,50/.test($('.sub').textContent), 'Vorlage steht in der Liste: ' + $('.sub').textContent)
})

let xml
await step('E-Rechnung schreiben', async () => {
  const i = (await list('invoice.list')).find((x) => x.status === 'entwurf' && x.gross === 29750); const k = (await list('contact.list')).find((c) => c.id === i.contact_id)
  await list('contact.save', { ...k, email: '', buyer_ref: 'BESTELLUNG-1' }); const g = await list('invoice.issue', { id: i.id })
  await nav('Übersicht'); await nav('Rechnungen'); await wait(() => $$('.list tr').some((r) => r.textContent.includes(g.number)), 'Rechnung'); $$('.list tr').find((r) => r.textContent.includes(g.number)).click(); await wait(() => $('.invoice-sum'), 'Rechnung offen'); await sleep(500)
  const b = $$('.doc-form button').find((x) => /E-Rechnung sichern/.test(x.textContent)); check(!!b, 'Knopf „E-Rechnung sichern“ ist da'); log('  fehlt noch: ' + ($('.notice.block')?.textContent ?? 'nichts'))
  check(b.disabled && /E-Mail-Adresse des Kunden/.test($('.notice.block')?.textContent ?? ''), 'Ohne E-Mail-Adresse des Kunden gesperrt, der Grund steht dabei')
  await list('contact.save', { ...k, buyer_ref: 'BESTELLUNG-1' })
  const e = (await list('invoice.get', { id: g.id })).einvoice; check(e.possible && !e.missing.length, 'Nach dem Ergänzen fehlt nichts mehr: ' + JSON.stringify(e.missing))
  xml = await list('invoice.xml', { id: g.id }); const t = text64(xml.b64); check(/CrossIndustryInvoice/.test(t) && t.includes(g.number) && /297\.50/.test(t) && /BESTELLUNG-1/.test(t), 'XRechnung mit Nummer, Betrag und Käuferreferenz: ' + xml.name)
})

await step('E-Rechnung lesen', async () => {
  await api('company.create', { name: 'Kunde Probe', chart: 'SKR03', legal_form: 'GmbH' }); window.dispatchEvent(new Event('bp-changed')); await sleep(500)
  $('.company > button').click(); await sleep(150); await click('Kunde Probe', '.company .menu'); await sleep(600)
  await drop([file(xml)]); await wait(() => $('.einvoice'), 'E-Rechnung im Eingang', 60000); await sleep(500)
  check(!$('.modal'), 'Die XML-Datei landet im Eingang, nicht beim Bankimport'); check(/XRechnung/.test($('.einvoice').textContent), 'Kennzeichen: ' + $('.einvoice header').textContent)
  check(field('Betrag brutto').value === '297,50' && field('Lieferant').value.length > 3, 'Betrag und Lieferant aus der Datei: ' + field('Lieferant').value); $('.einvoice summary').click(); await sleep(200); check(/Wartung/.test($('.einvoice table').textContent), 'Positionen lassen sich aufklappen')
  check(!!$('.sheet img'), 'Lesbare Ansicht der Datei')
  $('.company > button').click(); await sleep(150); const own = (await api('bootstrap')).companies.find((x) => x.id === co).name; await click(own, '.company .menu'); await sleep(600)
})

await step('Bezahlen', async () => {
  const t = (await list('doc.list')).find((d) => /Tannholz/.test(d.partner)); await list('doc.confirm', { id: t.id })
  const s = await list('sepa.list'); check(s.items.length > 0, s.items.length + ' offene Lieferantenrechnungen')
  const b = (await list('bank.list'))[0]; if (!b.iban) await list('bank.save', { ...b, iban: 'DE89370400440532013000' })
  if (!s.items.some((x) => x.iban_ok)) { const k = (await list('contact.list')).find((c) => c.name === s.items[0].partner); await list('contact.save', { ...k, iban: 'DE02120300000000202051' }) }
  await nav('Bank'); await click('Rechnungen bezahlen'); await wait(() => $('.pay-bar'), 'Liste'); const box = $$('.list input[type=checkbox]').find((x) => !x.disabled); box.click(); await sleep(200)
  check(!/^0,00/.test($('.pay-sum b').textContent), 'Summe läuft mit: ' + $('.pay-sum').textContent); await click('GiroCode', 'main'); await wait(() => $('.giro svg path'), 'GiroCode'); check($('.giro svg path').getAttribute('d').length > 2000, 'GiroCode gezeichnet'); await click('Fertig', '.modal')
  await click('Zahlungsdatei sichern'); await sleep(400); if ($('.modal')) await click('Ja, IBAN stimmt', '.modal'); await wait(() => /Zahlungsdatei gesichert/.test(toast()), 'gesichert'); await sleep(400)
  check(/in Datei zum/.test($('.list').textContent) && /Bisherige Zahlungsdateien/.test($('main').textContent), 'Rechnung ist als beauftragt markiert')
  await click('Nicht verwendet'); await click('Verwerfen', '.modal'); await sleep(500); check(!/in Datei zum/.test($('.list').textContent), 'Nach dem Verwerfen wieder frei')
})

await step('Kasse', async () => {
  await nav('Kasse'); const start0 = (await list('cash.list', { from: heute, to: heute })).today
  await click('Barbewegung'); await click('Privat eingelegt', '.modal'); await fill('Betrag brutto', '200,00', '.modal'); await click('Buchen', '.modal-foot'); await wait(() => /In der Kasse gebucht/.test(toast()), 'gebucht'); await sleep(300)
  check((await list('cash.list', { from: heute, to: heute })).today === start0 + 20000, 'Bestand steigt um 200,00 €')
  const minus = await list('cash.book', { kind: 'entnahme', date: heute, amount: 9999900, tax: 'OHNE', text: 'zu viel' }).then(() => '', String); check(/im Minus/.test(minus), 'Mehr als da ist geht nicht raus')
  await click('Zählen'); await wait(() => $('.count'), 'Zählung'); const i = $$('.count label').find((l) => /^100 €/.test(l.textContent)).querySelector('input'); await type(i, '2'); await sleep(200)
  check(/200,00/.test($('.count-sum').textContent), 'Gezählte Summe stimmt'); await click('Zählung festhalten'); await wait(() => /Zählung gespeichert/.test(toast()), 'gespeichert'); await click('Zählungen', '.filters'); check($$('.list tbody tr').length >= 1, 'Zählung steht in der Liste')
})

await step('Planung', async () => {
  await nav('Planung'); await wait(() => $('.forecast .line'), 'Linie'); await click('Posten einplanen'); await fill('Bezeichnung', 'Büromiete', '.modal'); await fill('Betrag', '800,00', '.modal'); await click('Speichern', '.modal'); await wait(() => !$('.modal') && /Büromiete/.test($('.plan-items')?.textContent ?? ''), 'Posten')
  const p = await list('plan', { months: 6 }); check(p.events.filter((e) => e.label === 'Büromiete').length >= 6 && p.end === p.start + p.events.reduce((s, e) => s + e.amount, 0), 'Miete zählt jeden Monat, Endstand ist die Summe aller Posten')
  check(p.free === p.start - p.vat - p.bills - p.reserve.amount, 'Frei verfügbar = Bestand minus Steuer, Rechnungen, Rücklage'); const f = field('Rücklage in Prozent vom Gewinn'); await type(f, '25'); f.blur(); await sleep(500); check((await list('plan', { months: 6 })).reserve.percent === 25, 'Prozentsatz lässt sich ändern')
  await nav('Übersicht'); await wait(() => $('.outlook svg'), 'Karte'); check(/Frei verfügbar/.test($('.outlook').textContent), 'Übersicht zeigt die nächsten drei Monate')
})

await step('Monatsabschluss', async () => {
  await nav('Monatsabschluss'); await wait(() => $('.closing li'), 'Liste'); check($$('.closing li').length >= 5, $$('.closing li').map((l) => l.querySelector('b').textContent).join(' | '))
  const b = btn('Erledigen', $('.closing')); if (b) { b.click(); await sleep(500); check(title() !== 'Monatsabschluss', 'Erledigen führt zu: ' + title()) }
  await nav('Auswertungen'); await click('EU-Meldung', '.filters'); await wait(() => $('.report h2') && /Meldung/.test($('.report h2').textContent), 'ZM'); check(true, $('.report h2').textContent)
})

await step('Belegordner', async () => {
  await nav('Einstellungen'); await click('Verbindungen', '.filters'); await click('Ordner wählen', '.settings'); await wait(() => /übernommen|Nichts Neues/.test(toast()), 'nachgesehen', 60000); check(/1 Beleg übernommen/.test(toast()), 'Datei aus dem Ordner liegt im Eingang: ' + toast())
})

await step('Sicherung einrichten', async () => {
  await nav('Einstellungen'); await click('Sicherung und Daten', '.filters'); await click('Sicherung einrichten', '.vault'); await wait(() => $$('.places label').length === 2, 'Orte'); check(/iCloud Drive/.test($('.places').textContent) && /Google Drive/.test($('.places').textContent), 'Beide Cloud-Ordner gefunden')
  await click('Weiter', '.modal'); const code = await wait(() => $('.code')?.textContent, 'Code'); check(/^([A-Z0-9]{4}-){6}[A-Z0-9]{4}$/.test(code), 'Code aus sieben Vierergruppen'); check($('.modal-foot .primary').disabled, 'Ohne Bestätigung geht es nicht weiter')
  $('.modal .check-line input').click(); await sleep(150); await click('Sicherung einschalten', '.modal'); await wait(() => $('.todo-list'), 'läuft', 30000); await click('Notfallblatt sichern', '.modal'); await wait(() => /Notfallblatt gesichert/.test(toast()), 'Blatt', 30000)
  const i = $('.todo-list input'); await type(i, 'FALSCH-FALSCH-1234'); await click('Prüfen', '.todo-list'); await wait(() => $('.toast.error'), 'falscher Schlüssel', 30000); check(!$('.ok-line'), 'Falscher Schlüssel öffnet nichts: ' + $('.toast.error').textContent)
  await type(i, code.toLowerCase()); await click('Prüfen', '.todo-list'); await wait(() => $('.ok-line'), 'Probe', 30000); check(/2 Firmen/.test($('.ok-line').textContent), $('.ok-line').textContent); await click('Fertig', '.modal')
  const v = await api('vault.status'); check(v.active && v.targets[0].count >= 1 && !v.targets[0].error, 'Sicherung liegt im Cloud-Ordner'); check(/Gesichert/.test($('.vault-note').textContent), 'Seitenleiste: ' + $('.vault-note').textContent)
  const f = `${v.targets[0].path}/Buchhaltungspro Sicherungen/${v.targets[0].last_file}`; await api('contact.save', { company: co, name: 'Nach der Sicherung', is_customer: true }); const n = (await list('contact.list')).length
  const p = await inv('pick_backup', { path: f }); check(p.encrypted && !!p.created, 'Datei wird als verschlüsselt erkannt'); const no = await inv('restore', { pass: 'falsches kennwort' }).then(() => '', String); check(no.length > 0 && (await list('contact.list')).length === n, 'Falsches Kennwort ändert nichts: ' + no)
  await inv('pick_backup', { path: f }); const old = await inv('restore', { pass: code }); check((await list('contact.list')).length === n - 1 && old.length > 0, 'Mit Code zurückgespielt, vorheriger Stand bleibt als Datei')
})
await end()
