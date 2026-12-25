// Hilfe je Bildschirm, durchsuchbare Fragen und die Kennzeichnung „nicht amtlich geprüft“, mit der Demo-Firma.
const VIEWS = ['Übersicht', 'Belegeingang', 'Aufgaben', 'Bank', 'Belege', 'Rechnungen', 'Kontakte', 'Buchungen', 'Auswertungen', 'Kasse', 'Planung', 'Monatsabschluss', 'Export', 'Anlagen', 'Protokoll', 'Einstellungen']
const shut = async () => { await key('Escape'); await wait(() => !$('.modal'), 'Hilfe zu') }
const screen = () => $('.help-screen h3')?.textContent
const search = async (q) => { await type($('.help-dialog input'), q); await sleep(100); return $$('.help-dialog summary').map((s) => s.textContent) }

await step('Hilfe je Bildschirm', async () => {
  const wrong = []
  for (const v of VIEWS) { await nav(v); (await wait(() => $('.help-btn'), 'Hilfeknopf ' + v)).click(); await wait(() => $('.help-dialog'), 'Hilfe ' + v); if (screen() !== v || !$('.help-screen li') || !$('.help-screen details')) wrong.push(v + ': ' + screen()); await shut() }
  check(!wrong.length, `${VIEWS.length} Bildschirme zeigen ihre eigene Hilfe ${wrong.join(', ')}`)
  await nav('Bank'); await key('F1'); check(await wait(() => screen() === 'Bank', 'F1'), 'F1 öffnet dieselbe Hilfe'); await shut()
  await nav('Belege'); $('.list tbody tr').click(); await wait(() => $('.doc-page'), 'Beleg'); $('.help-btn').click(); check(await wait(() => screen() === 'Beleg', 'Beleg'), 'Auch die Belegseite hat eine Hilfe'); await shut()
})

await step('Häufige Fragen suchen', async () => {
  await click('Hilfe', '.foot-row'); await wait(() => $('.help-dialog'), 'Hilfe')
  check($$('.help-dialog .faq').length > 40, 'Alle Fragen stehen darunter')
  let l = await search('ÜBERWEISUNG'); check(l.length && /bezahle ich mehrere/.test(l.join()), 'Suche findet auch über Stichwörter: ' + l[0]); check($('.help-dialog details').open, 'Der beste Treffer ist aufgeklappt')
  l = await search('ueberweisung'); check(l.length > 0, 'Umschriebene Umlaute gehen auch')
  l = await search('buchung zurück'); check(/nehme ich eine Buchung zurück/.test(l[0]), 'Passende Frage zuerst: ' + l[0])
  l = await search('Quantenphysik'); check(!l.length && /nichts gefunden/.test($('.help-dialog').textContent), 'Ohne Treffer steht dort, wie es weitergeht')
  await click('Frage stellen', '.modal-foot'); check(await wait(() => $('.feedback'), 'Rückmeldung'), 'Von dort geht es zum vorhandenen Rückmeldefenster'); await shut()
  await key('k', { metaKey: true }); await type(await wait(() => $('.palette input'), 'Suche'), 'Kleinunternehmer'); await sleep(400); const b = $$('.palette [role=option]').find((x) => x.textContent.startsWith('Hilfe')); check(b, 'Die Suche der App zeigt Hilfefragen'); b.click(); await wait(() => $('.help-dialog'), 'Hilfe')
  check(/§ 19 UStG/.test([...$$('.help-dialog details')].filter((d) => d.open).map((d) => d.textContent).join()), 'Ein Treffer öffnet genau diese Frage'); await click('Tastaturkürzel', '.modal-foot'); check(await wait(() => $('.shortcuts'), 'Kürzel'), 'Die Kürzel sind einen Klick entfernt'); await shut()
})

await step('Ehrliche Kennzeichnung', async () => {
  const seen = (id) => /nicht amtlich geprüft/.test($(`[data-check=${id}]`)?.textContent ?? '')
  await nav('Export'); check(seen('datev'), 'DATEV-Export')
  await nav('Bank'); await click('Rechnungen bezahlen'); await wait(() => $('.pay-bar') || $('.empty'), 'Bezahlen'); check(seen('sepa') || !$('.pay-bar'), 'SEPA-Datei')
  await nav('Rechnungen'); [...$$('.list tbody tr')].find((r) => /RE-2026/.test(r.textContent)).click(); await wait(() => btn('E-Rechnung sichern'), 'Rechnung'); check(seen('xrechnung'), 'XRechnung')
  await nav('Einstellungen'); await click('Kontenrahmen'); await wait(() => $('.list'), 'Konten'); check(seen('steuer2027'), 'Konten 2027')
  await nav('Auswertungen'); await click('Umsatzsteuer', '.filters'); await wait(() => $('.report'), 'Voranmeldung'); check(!/2027 nicht amtlich/.test($('.report').textContent), '2026 ohne Hinweis auf 2027')
  for (let i = 0; i < 14 && !/2027/.test($('.stepper').textContent); i++) { $$('.stepper button')[1].click(); await sleep(250) }
  check(await wait(() => /2027 nicht amtlich geprüft/.test($('.report header')?.textContent ?? '') && /Kennzahlen für 2027/.test($('.report').textContent), 'Hinweis 2027'), 'Voranmeldung 2027 trägt den Hinweis')
})
await end()
