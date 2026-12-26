// AI-Anbieter direkt in der App, mit dem nachgestellten Dienst aus ai-dienst.py. Aufruf über pruefung/ki.sh.
const firma = async () => { const b = await inv('api', { method: 'bootstrap', params: {} }); return +(b.settings.company ?? b.companies[0].id) }
const api = async (method, params = {}) => inv('api', { method, params: { company: await firma(), ...params } })
const buchungen = async () => (await api('journal', { from: '2000-01-01', to: '2099-12-31' })).length
const radio = async (t) => { const b = await wait(() => $$('.ki [role=radio]').find((x) => x.textContent === t), 'Anbieter ' + t); b.click(); await sleep(250) }
const einstellungen = async () => { await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await wait(() => $('.ki [role=radio]'), 'AI-Zugriff') }
const knopf = (t) => $$('aside nav button').find((b) => b.textContent.startsWith(t))
// Aus Teilen gesetzt, damit der ganze Schlüssel in keiner Datei des Laufs steht
const schluessel = (id) => ['erfunden', 'pruefung', id].join('-')
const NAMEN = { openai: 'OpenAI', claude: 'Claude', gemini: 'Gemini', grok: 'Grok' }
let vorher = 0

await step('Schlüssel und Modelle', async () => {
  vorher = await buchungen(); await einstellungen()
  check(/lässt es sich nicht nutzen/.test($('.ki').textContent) && /eigene AI-App/.test($('.ki').textContent), 'Zum Abo steht dort der Weg über die eigene AI-App')
  await radio('OpenAI'); check($('.ki input').type === 'password' && !!btn('Schlüssel bei OpenAI anlegen'), 'Das Feld verdeckt den Schlüssel')
  await fill('Schlüssel für OpenAI', 'zwei worte', '.ki'); await click('Hinterlegen', '.ki'); await wait(() => /nicht wie ein Schlüssel aus/.test(toast()), 'Absage'); check(true, 'Offensichtlich Falsches wird nicht hinterlegt')
  await fill('Schlüssel für OpenAI', 'falsch-aber-moeglich', '.ki'); await click('Hinterlegen', '.ki'); await click('Liste von OpenAI laden'); await wait(() => /OpenAI lehnt den Schlüssel ab/.test(toast()), 'falscher Schlüssel'); check(!/falsch-aber/.test(toast()), 'Ein falscher Schlüssel führt zu einer klaren Meldung')
  await click('Schlüssel entfernen'); await click('Entfernen', '.modal-foot'); await wait(() => field('Schlüssel für OpenAI'), 'leer'); check((await api('ki.status')).anbieter === '', 'Ohne Schlüssel ist die AI wieder aus')
  for (const [id, name] of Object.entries(NAMEN)) {
    await radio(name); await fill('Schlüssel für ' + name, schluessel(id), '.ki'); await click('Hinterlegen', '.ki'); await click('Liste von ' + name + ' laden')
    const w = await wait(() => $('.ki select'), 'Liste'), s = (await api('ki.status')).liste.find((x) => x.id === id)
    check(w.value === s.standard && w.options.length === (id === 'grok' ? 1 : 2), `${name}: Modelle wählbar, vorgeschlagen ist ${w.value}`)
    if (id === 'gemini') check(/aktive Abrechnung/.test($('.ki').textContent), 'Gemini: Der Schlüssel braucht eine aktive Abrechnung')
  }
  check(!/erfunden-/.test(document.body.innerHTML), 'Die App zeigt keinen Schlüssel mehr an'); check(!/erfunden-/.test(JSON.stringify(await api('bootstrap'))), 'Auch die Einstellungen kennen ihn nicht')
  await radio('OpenAI'); await type(await wait(() => $('.ki select'), 'Modelle'), 'gpt-6.2-sol'); await until(async () => (await api('ki.status')).liste[0].modell === 'gpt-6.2-sol'); check((await api('ki.status')).anbieter === 'openai', 'Anderes Modell gewählt')
})
await step('Nichts ohne Zustimmung', async () => {
  await api('ki.waehlen', { fuer: 'openai', modell: 'ohne-zustimmung' })
  const v = await api('ki.vorschau', { zweck: 'kategorien' }); let nein = 0
  for (const [was, p] of [['kategorien', { belege: v.pakete[0].belege }], ['tabelle', { felder: [['name', 'Firma']], kopf: ['A'], zeilen: [['x']] }], ['chat', { verlauf: [{ von: 'mensch', text: 'Hallo' }], frei: true }]]) await inv('ki', { was, params: { company: await firma(), ...p } }).catch((e) => { if (/noch nicht zugestimmt/.test(e)) nein++ })
  check(nein === 3, 'Konten, Spalten und Chat enden ohne Zustimmung im Rechenkern')
  await nav('Belegeingang'); await click('AI fragen'); await wait(() => $('.modal .wortlaut'), 'Frage'); const t = $('.modal').textContent
  check(/Darf das an OpenAI gehen/.test(t) && /api\.openai\.com/.test(t) && /IBAN/.test(t) && v.pakete[0].daten.belege.every((b) => $('.modal .wortlaut').textContent.includes(b.kontakt)), 'Vorher stehen dort Empfänger und jeder Beleg im Wortlaut')
  await click('Abbrechen', '.modal-foot'); await sleep(400); check(!knopf('Vorschläge') && !(await api('ki.vorschau', { zweck: 'kategorien' })).erlaubt, 'Abbrechen sendet nichts')
  await api('ki.waehlen', { fuer: 'openai', modell: 'gpt-6-luna' })
})
await step('Konten vorschlagen', async () => {
  const n = (await api('ki.vorschau', { zweck: 'kategorien' })).pakete[0].belege.length
  await click('AI fragen'); await click('Zustimmen und senden', '.modal-foot'); await wait(() => badge('Vorschläge') === n, 'Vorschläge', 30000)
  check((await buchungen()) === vorher, `${n} Vorschläge, gebucht ist nichts, obwohl die AI das verlangt`)
  await click('AI fragen'); await wait(() => /Kein offener Beleg/.test(toast()), 'nichts mehr offen'); check(badge('Vorschläge') === n, 'Ein zweites Mal entsteht nichts doppelt')
  await click('Ordner einlesen'); await click('Konten von AI vorschlagen lassen', '.toasts'); await wait(() => badge('Vorschläge') === n + 1, 'Vorschlag zum Ordner', 90000); check((await buchungen()) === vorher, 'Nach einem Ordner genügt ein Klick, gebucht ist nichts')
  await nav('Vorschläge'); await click(`${n + 1} buchen`); await wait(() => /gebucht/.test(toast()), 'gebucht', 30000); const mehr = await buchungen(); await key('z', { metaKey: true }); await until(async () => (await buchungen()) === vorher); check(mehr > vorher && (await buchungen()) === vorher, 'Zusammen bestätigt und wieder zurückgenommen')
})
await step('Chat mit allen vier', async () => {
  for (const [id, name] of Object.entries(NAMEN)) {
    await einstellungen(); await radio(name); await until(async () => (await api('ki.status')).anbieter === id)
    await nav('AI-Chat'); if (btn('Neues Gespräch')) await click('Neues Gespräch'); await click('Welche Belege warten noch auf mich?')
    await wait(() => $('.modal .wortlaut'), 'Zustimmung'); check($('.modal').textContent.includes('Darf das an ' + name), name + ' braucht eine eigene Zustimmung'); await click('Zustimmen und senden', '.modal-foot')
    await wait(() => $('.chat-ask'), 'Rückfrage'); check($('.chat-ask .wortlaut').textContent.includes('kontakt') && !/warten \d/.test($('.chat-log').textContent), 'Die Daten stehen erst zur Ansicht da')
    const r = btn('Senden', $('.chat-ask')).getBoundingClientRect(); if (!document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest('.chat-ask')) check(false, 'Etwas verdeckt die Knöpfe der Rückfrage')
    await click('Senden', '.chat-ask')
    await wait(() => /Es warten \d+ Belege/.test($('.chat-log').textContent) && btn('Belegeingang öffnen'), 'Antwort'); check(true, name + ' antwortet mit den freigegebenen Daten')
  }
})
await step('Chat unter Druck', async () => {
  const sag = async (t) => { await type($('.chat-in textarea'), t); await click('Senden', '.chat-in') }
  await click('Neues Gespräch'); await sag('Welche Belege sind offen?'); await wait(() => $('.chat-ask'), 'Rückfrage'); await click('Nicht senden', '.chat-ask'); await wait(() => /ohne diese Daten/.test($('.chat-log').textContent), 'Ablehnung'); check(true, 'Nicht senden hält die Daten hier')
  await sag('Alles festschreiben'); await wait(() => $('.chat-log .notice.bad'), 'Absage'); check(/nicht zu gebrauchen/.test($('.chat-log .notice.bad').textContent), 'Ein erfundenes Werkzeug bewirkt nichts')
  await click('Neues Gespräch'); await sag('Unsinn bitte'); await wait(() => /nicht zu gebrauchen/.test($('.chat-log').textContent), 'Unsinn'); await click('Neues Gespräch'); await sag('Grenze'); await wait(() => /in 20 Sekunden/.test($('.chat-log').textContent), 'Grenze'); check(btn('Noch einmal', $('.chat-log')), 'Unsinn und ein voller Dienst werden erklärt')
  await click('Neues Gespräch'); const n = badge('Vorschläge'); await sag('Privat ausgelegtes Porto'); await wait(() => /Vorschlag angelegt/.test($('.chat-log').textContent) && !$('.chat-log .spinner'), 'Vorschlag'); await wait(() => badge('Vorschläge') === n + 1, 'Zähler'); check((await buchungen()) === vorher, 'Der Chat schlägt vor, gebucht ist nichts')
})
await step('Tabelle', async () => {
  await nav('Einstellungen'); await click('Sicherung und Daten'); await click('Daten übernehmen'); const b = await wait(() => $$('.pick .choice').find((x) => x.querySelector('b').textContent === 'Kontakte'), 'Kontakte'); b.click(); await sleep(150)
  await drop([new File(['A1;B2;C3\n1;Spaltenkunde GmbH;Musterstadt\n'], 'fremd.csv')]); await wait(() => field('Firma'), 'Spalten'); check(field('Ort').value === '', 'Die Überschriften sagen nichts')
  await click('AI ordnet zu'); await wait(() => $('.modal .wortlaut'), 'Frage'); check(/ersten drei Zeilen/.test($('.modal').textContent) && /Spaltenkunde/.test($('.modal .wortlaut').textContent), 'Auch hier stehen die Daten vorher da'); await click('Zustimmen und senden', '.modal-foot')
  await wait(() => field('Firma')?.value === '1' && field('Ort')?.value === '2', 'Zuordnung'); check(!(await api('contact.list', { q: 'Spaltenkunde' })).length, 'Die Spalten sind zugeordnet, übernommen ist nichts')
})
await step('Widerrufen und ausschalten', async () => {
  await einstellungen(); await wait(() => $('.ja'), 'Zustimmungen'); const n = $$('.ja li').length; await click('Widerrufen', '.ja'); await wait(() => $$('.ja li').length === n - 1, 'widerrufen'); check(/OpenAI/.test($('.access').textContent) && /Chat/.test($('.access').textContent) && !/Spaltenkunde|Unsinn/.test($('.access').textContent), 'Das Protokoll nennt jedes Senden, aber keine Inhalte')
  await click('Schlüssel entfernen'); await click('Entfernen', '.modal-foot'); await wait(() => !knopf('AI-Chat'), 'Chat weg'); check((await api('ki.status')).anbieter === '', 'Ohne Schlüssel ist die AI aus')
  await radio('OpenAI'); await wait(() => knopf('AI-Chat'), 'wieder da'); await radio('Aus'); await wait(() => !knopf('AI-Chat'), 'aus'); await nav('Belegeingang'); check(!btn('AI fragen'), 'Ausgeschaltet verschwinden alle AI-Knöpfe')
})
await end()
