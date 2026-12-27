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
  check(!$('.schluessel').open, 'Die Schlüssel sind eingeklappt, zuerst steht das Abo'); $('.schluessel summary').click(); await sleep(150)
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
await step('Antworten lesen', async () => {
  const sag = async (t) => { await click('Neues Gespräch'); await type($('.chat-in textarea'), t); await click('Senden', '.chat-in') }
  const antwort = () => $('.chat-msg.ai .antwort'), zellen = (r) => [...r.cells].map((c) => c.textContent)
  const titel = document.title
  await sag('Formatiert: **8** | <b>'); const a = await wait(antwort, 'Antwort'), [t] = a.querySelectorAll('table'); await sleep(300)
  check($('.chat-msg.mensch p').textContent === 'Formatiert: **8** | <b>' && !$('.chat-msg.mensch b, .chat-msg.mensch strong'), 'Die eigene Nachricht bleibt Klartext')
  check(a.querySelectorAll('table').length === 1 && t.tHead.rows.length === 1 && t.tBodies[0].rows.length === 3 && JSON.stringify(zellen(t.rows[0])) === JSON.stringify(['Datum', 'Anbieter', 'Verwendungszweck', 'Konto', 'Status', 'Betrag']) && JSON.stringify(zellen(t.rows[3])) === JSON.stringify(['04.12.2026', 'Fernklang | Mobilfunk', 'Anschluss Büro', '4920', 'prüfen', '49,98 €']) && zellen(t.rows[2])[5] === '773,50 €', 'Eine Tabelle, jeder Wert in seiner Zelle')
  check([...t.rows[0].cells].every((c) => c.tagName === 'TH' && c.scope === 'col') && [...t.rows].every((r) => getComputedStyle(r.cells[5]).textAlign === 'right' && getComputedStyle(r.cells[3]).textAlign === 'center' && getComputedStyle(r.cells[1]).textAlign !== 'right'), 'Der Kopf ist als Kopf ausgezeichnet, Beträge stehen rechts')
  const teil = (s) => [...a.querySelectorAll(s)].map((x) => x.textContent)
  check(['Belegeingang', '8 neue Belege', 'Hausverwaltung Lindenhof', 'abgestimmt'].every((x) => teil('strong').includes(x)) && teil('em').join() === 'zwei' && teil('code').join() === '4980', 'Überschrift, Fett, Kursiv und Code')
  check(teil('ol > li').join('|') === 'Prüfe zuerst die Miete.|Buche danach den Rest.' && teil('ul > li').join('|') === 'Porto fehlt noch|Kasse ist abgestimmt' && getComputedStyle(a.querySelector('ol')).listStyleType === 'decimal', 'Beide Listen')
  check(!$('.chat-log').querySelector('img, script, a, iframe, [src], [href], [onerror], [style]') && document.title === titel, 'Kein Bild, kein Skript, kein Link in der Nachricht')
  check(['<img src=x onerror="document.title=\'erwischt\'"><script>document.title=\'erwischt\'</script>', '[Rechnung ansehen](https://beispiel.example/r?iban=1) und ![Logo](https://beispiel.example/logo.png)'].every((x) => a.innerText.includes(x)), 'HTML, Link und Bild stehen vollständig als Text da')
  check(!performance.getEntriesByType('resource').some((r) => /beispiel\.example|\/x$/.test(r.name)), 'Aus der Antwort entsteht keine Anfrage')
  a.closest('.chat-msg').style.maxWidth = '340px'; const b = a.querySelector('.breit'); b.scrollLeft = 60
  check(b.scrollWidth > b.clientWidth && b.scrollLeft > 0 && $('.chat-log').scrollWidth <= $('.chat-log').clientWidth && document.documentElement.scrollWidth <= innerWidth, 'Eine breite Tabelle scrollt in der Nachricht, nicht die Seite'); a.closest('.chat-msg').style.maxWidth = ''
  await sag('Verschachtelt'); const v = await wait(antwort, 'Verschachtelt'), haupt = v.querySelectorAll(':scope > ol > li')
  // Je Punkt sein eigener Text und darunter seine Unterpunkte, so wie sie im Fenster ineinander stehen
  const baum = (l) => [...l.children].map((li) => { const u = [...li.children].filter((x) => /^[OU]L$/.test(x.tagName)), t = [...li.childNodes].filter((x) => !u.includes(x)).map((x) => x.textContent).join('|'); return u.length ? [t, ...u.map((x) => [x.tagName, ...baum(x)])] : t })
  check(v.querySelectorAll(':scope > ol').length === 1 && [...haupt].map((x) => x.value).join() === '1,2,3', 'Hauptpunkte: eine Liste, die Nummern laufen nach den Unterlisten weiter')
  check(JSON.stringify(baum(v.querySelector('ol'))) === JSON.stringify([
    ['Belege prüfen', ['UL', 'Miete Dezember|\n|liegt als Scan vor', ['Porto', ['UL', 'Quittung vom 04.12.2026', 'Filiale Musterstadt']]]],
    ['Bank abgleichen|Das dauert am längsten.', ['OL', 'Auszug einlesen', 'Zahlungen zuordnen']],
    ['Festschreiben', ['UL', 'erst nach der Prüfung']]]), 'Unterpunkte und Folgezeilen stehen im richtigen Punkt, tiefere auf der dritten Ebene')
  const links = (t) => [...v.querySelectorAll('li')].find((x) => x.firstChild.textContent === t).getBoundingClientRect().left
  check(links('Belege prüfen') < links('Porto') && links('Porto') < links('Quittung vom 04.12.2026') && links('Filiale Musterstadt') === links('Quittung vom 04.12.2026'), 'Jede Ebene steht sichtbar weiter rechts')
  check(v.querySelector('p').textContent === 'So geht der Monatsabschluss:' && v.lastElementChild.tagName === 'P' && v.lastElementChild.textContent === 'Danach ist der Monat zu.', 'Text davor und danach gehört nicht zur Liste')
  await sag('Gegenbeispiele'); const g = await wait(antwort, 'Gegenbeispiele')
  check(g.textContent.includes('Rechne 3 * 4 * 5 und öffne rechnung_2026_12.pdf, nicht *.pdf oder *.xml.\n**Das endet nie und `das auch nicht') && !g.querySelector('em, strong, code'), 'Rechnungen, Dateinamen und offene Zeichen bleiben, wie sie kamen')
  check(g.textContent.includes('| Datum | Betrag |\n|---|---|---|\n| 02.12.2026 | 11,11 € |'), 'Eine kaputte Tabelle bleibt unverändert als Text')
  check(g.querySelectorAll('table').length === 1 && JSON.stringify(zellen(g.querySelector('tbody').rows[0])) === '["Tannholz","166,60 €"]' && g.querySelector('tbody').rows.length === 1 && g.textContent.includes('| Pixelwerk | 71,39 € | zu viel |\n| Gasthaus | 86,40 € |'), 'Ab der ersten falschen Zeile steht der Rest als Text darunter')
})
await step('Riesige Antworten', async () => {
  // Der Rechenkern kürzt Antworten auf 8.000 Zeichen. Hier geht die Anzeige allein an ihre Grenze, deshalb antwortet das Fenster sich selbst.
  const echt = window.fetch, kern = (s) => s.replace(/[^\p{L}\p{N}€<>[\]()]/gu, ''), dazu = 'Ende_der_Antwort 3 * 4'
  const antwort = (text) => { window.fetch = (u, o) => /\/ki$/.test(String(u)) ? Promise.resolve(new Response(JSON.stringify({ neu: [{ von: 'ai', text, werkzeug: 'keins', oeffnen: '' }] }), { headers: { 'Content-Type': 'application/json', 'Tauri-Response': 'ok' } })) : echt(u, o) }
  // Misst, wie lange das Fenster nichts anderes tun kann. Nachrichten statt setInterval, denn das bremst macOS in verdeckten Fenstern auf eine Sekunde.
  let letzte = 0, pause = 0; const uhr = new MessageChannel(); uhr.port1.onmessage = () => { const n = performance.now(); if (letzte) pause = Math.max(pause, n - letzte); letzte = n; uhr.port2.postMessage(0) }; uhr.port2.postMessage(0)
  try {
    for (const [name, muster] of [['Fließtext', 'Die Rechnung über **12,50 €** ist *offen*. '], ['Tabelle', '| Tannholz | 166,60 € |\n'], ['offene Zeichen', '***a **b *c _d `e [f](g '], ['Verschachtelung', '**a *b _c '], ['Striche', '|'], ['HTML', '<b><img src=x>'], ['Einrückung', '- Miete\n  - Strom\n      - Gas\n            - Wasser\n   Zusatz\n\t- Porto\n - Kasse\n\n    Nachsatz\n']]) {
      const kopf = name === 'Tabelle' ? '| Lieferant | Betrag |\n|---|---:|\n' : '', text = kopf + muster.repeat(200_000 / muster.length) + '\n' + dazu
      antwort(text); let a
      // Ein ausgelasteter Rechner macht eine Messung länger, nie kürzer. Ein echter Hänger zeigt sich in jedem der drei Versuche.
      for (let n = 0; n < 3 && (!n || pause >= 3000); n++) {
        await click('Neues Gespräch'); await type($('.chat-in textarea'), 'Lang'); letzte = pause = 0; await click('Senden', '.chat-in')
        a = await wait(() => $('.chat-msg.ai .antwort'), name, 30000); await sleep(100)
      }
      check(a.textContent.endsWith(dazu) && kern(a.textContent) === kern(text) && !a.querySelector('img') && pause < 3000, `${name}: ${text.length} Zeichen vollständig da, längste Pause ${Math.round(pause)} ms`)
      if (name === 'Einrückung') check(!!a.querySelector('li li li') && !a.querySelector('li li li li'), 'Auch dort höchstens drei Ebenen')
    }
  } finally { window.fetch = echt; uhr.port1.close() }
  await click('Neues Gespräch')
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
