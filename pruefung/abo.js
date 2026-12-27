// ChatGPT-Abo und OpenRouter von Anfang bis Ende, mit dem nachgestellten Dienst aus ai-dienst.py. Aufruf über pruefung/abo.sh.
// Der Dienst spielt auch den Browser: Die erste Anmeldung lehnt er ab, bei der zweiten rührt er sich nicht, danach stimmt er zu.
const firma = async () => { const b = await inv('api', { method: 'bootstrap', params: {} }); return +(b.settings.company ?? b.companies[0].id) }
const api = async (method, params = {}) => inv('api', { method, params: { company: await firma(), ...params } })
const buchungen = async () => (await api('journal', { from: '2000-01-01', to: '2099-12-31' })).length
const stand = async (id) => { const s = await api('ki.status'); return { gewaehlt: s.anbieter, ...s.liste.find((x) => x.id === id) } }
const radio = async (t) => { const b = await wait(() => $$('.ki [role=radio]').find((x) => x.textContent === t), 'Anbieter ' + t); b.click(); await sleep(250) }
const einstellungen = async () => { await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await wait(() => $('.abos') && $('.ki'), 'AI-Zugriff') }
const karte = (n) => $(`.abos [data-abo="${n}"]`)
const sag = async (t) => { await type(await wait(() => $('.chat-in textarea:enabled'), 'Eingabe'), t); await click('Senden', '.chat-in') }
const frisch = async () => { await nav('AI-Chat'); if (btn('Neues Gespräch')) await click('Neues Gespräch') }
const absage = async (frage, muster) => { await frisch(); await sag(frage); const n = await wait(() => $('.chat-log .notice.bad'), 'Absage auf ' + frage); check(muster.test(n.textContent) && !/geheim-aus/.test(n.textContent), `„${frage}“: ${n.textContent.slice(0, 90)}`); return n }
// Aus Teilen gesetzt, damit es in keiner Datei des Laufs steht
const mail = ['erfundene.person', 'example.org'].join('@'), schluessel = (id) => ['erfunden', 'pruefung', id].join('-')
const GEHEIM = /erfunden(er-zugang|e-erneuerung|er-code|-pruefung|er-Vollname)|eyJ/
let vorher = 0

await step('Das Abo steht zuerst', async () => {
  vorher = await buchungen(); await einstellungen()
  check($$('.abos article').map((a) => a.querySelector('h3').textContent).join() === 'ChatGPT,Claude,Gemini,Grok', 'Vier Karten: ChatGPT, Claude, Gemini, Grok')
  check(/direkt/.test(karte('chatgpt').textContent) && ['claude', 'gemini', 'grok'].every((n) => /über deine AI-App/.test(karte(n).textContent)), 'ChatGPT geht direkt, die anderen über die eigene AI-App')
  const k = btn('Continue with ChatGPT'); check(k?.textContent === 'Continue with ChatGPT' && !karte('chatgpt').querySelector('svg, img'), 'Der Knopf heißt wie vorgegeben und trägt kein eigenes Logo')
  check(!$('.schluessel').open && $('.schluessel').compareDocumentPosition($('.abo')) === Node.DOCUMENT_POSITION_PRECEDING, 'Schlüssel und OpenRouter stehen eingeklappt darunter')
  check(!$('[data-check="chatgpt"]') && /Claude erlaubt/.test($('.abo').textContent) && /Anmeldedaten anderer Programme liest/.test($('.abo').textContent), 'Der Grund für die Wege steht dabei, ein offener Prüfstand nicht')
  check(!(await inv('abo_status')).angemeldet && (await api('ki.status')).anbieter === '', 'Von Haus aus ist alles aus')
})
await step('Ablehnen und abbrechen', async () => {
  await click('Continue with ChatGPT'); await wait(() => /im Browser abgelehnt/.test(toast()), 'abgelehnt'); check(!(await inv('abo_status')).angemeldet, 'Abgelehnt im Browser: nichts ist verbunden')
  await click('Continue with ChatGPT'); await wait(() => /Bestätige im Browser/.test(karte('chatgpt').textContent), 'warten'); await sleep(400); await click('Abbrechen', '.abos'); await wait(() => /Anmeldung abgebrochen/.test(toast()), 'abgebrochen'); check(!!btn('Continue with ChatGPT') && !(await inv('abo_status')).angemeldet, 'Abbrechen geht jederzeit')
})
const anmelden = async () => { await click('Continue with ChatGPT'); await wait(() => /Angemeldet als/.test(karte('chatgpt').textContent), 'angemeldet', 30000) }
await step('Anmelden', async () => {
  await click('Continue with ChatGPT'); const m = await wait(() => $('.modal'), 'Erklärung', 30000)
  check(/ChatGPT ist verbunden/.test(m.textContent) && /über dein ChatGPT-Abo/.test(m.textContent) && $$('.modal-foot button').length === 1, 'Nach der ersten Anmeldung steht einmal da, dass das Abo zählt'); await click('Verstanden', '.modal-foot')
  check(karte('chatgpt').querySelector('.email').textContent === mail, 'Die Karte zeigt die E-Mail des Kontos')
  const s = await wait(() => field('Modell', $('.abo')), 'Modelle'); check([...s.options].map((o) => o.textContent).join() === 'Abo Zwei,Abo Eins' && s.value === 'gpt-abo-b', 'Modelle in der Reihenfolge des Kontos, das erste ist gewählt, versteckte fehlen')
  const c = await stand('chatgpt'); check(c.gewaehlt === 'chatgpt' && !c.erlaubt.length, 'Die AI nutzt das Abo, freigegeben ist noch nichts')
  check(!GEHEIM.test(document.body.innerHTML + JSON.stringify(await api('bootstrap')) + JSON.stringify(await inv('abo_status'))), 'Kein Token in der Oberfläche oder in den Einstellungen')
})
await step('Abmelden ohne Bestätigung', async () => {
  await click('Abmelden', '.abos'); await click('Abmelden', '.modal-foot'); await wait(() => /nicht bestätigt/.test(toast()), 'Meldung'); check(/Einstellungen von ChatGPT/.test(toast()) && !(await inv('abo_status')).angemeldet, 'Der Widerruf scheitert: Die App sagt es und löscht hier trotzdem')
  await wait(() => btn('Continue with ChatGPT'), 'Knopf'); await anmelden(); await sleep(500); check(!$('.modal'), 'Die Erklärung kommt kein zweites Mal'); check((await stand('chatgpt')).gewaehlt === 'chatgpt', 'Danach geht es weiter')
})
await step('Konten vorschlagen', async () => {
  const v = await api('ki.vorschau', { zweck: 'kategorien' }); let nein = ''
  await inv('ki', { was: 'kategorien', params: { company: await firma(), belege: v.pakete[0].belege } }).catch((e) => { nein = e }); check(/noch nicht zugestimmt/.test(nein), 'Ohne Zustimmung endet es im Rechenkern')
  await nav('Belegeingang'); await wait(() => $('main .abo-hinweis'), 'Hinweis zum Abo'); check(/ChatGPT-Abo wird genutzt/.test($('main .abo-hinweis').textContent) && !!btn('Nutzung verwalten', $('main .abo-hinweis')), 'Im Belegeingang steht, dass das Abo genutzt wird')
  await click('AI fragen'); await wait(() => $('.modal .wortlaut'), 'Frage'); const t = $('.modal').textContent
  check(/Darf das an ChatGPT gehen/.test(t) && /dein ChatGPT-Abo/.test(t) && v.pakete[0].daten.belege.every((b) => $('.modal .wortlaut').textContent.includes(b.kontakt)), 'Vorher stehen die Daten im Wortlaut da'); await click('Zustimmen und senden', '.modal-foot')
  await wait(() => badge('Vorschläge') > 0, 'Vorschläge', 30000); check((await buchungen()) === vorher, `${badge('Vorschläge')} Vorschläge, gebucht ist nichts`)
  check((await stand('chatgpt')).erlaubt.length === 1 && !(await stand('openai')).erlaubt.length, 'Die Zustimmung gilt für das Abo, nicht für OpenAI mit Schlüssel')
})
await step('Chat', async () => {
  await frisch(); await click('Welche Belege warten noch auf mich?'); await wait(() => $('.modal .wortlaut'), 'Zustimmung'); await click('Zustimmen und senden', '.modal-foot')
  await wait(() => $('.chat-ask'), 'Rückfrage'); await click('Senden', '.chat-ask'); await wait(() => /Es warten \d+ Belege/.test($('.chat-log').textContent), 'Antwort'); check(/ChatGPT-Abo wird genutzt/.test($('.chat-in').textContent) && !!btn('Nutzung verwalten', $('.chat-in')), 'Der Chat antwortet, darunter steht das Abo mit „Nutzung verwalten“')
  await einstellungen(); await type(await wait(() => field('Modell', $('.abo')), 'Modelle'), 'gpt-abo-a'); await until(async () => (await stand('chatgpt')).modell === 'gpt-abo-a')
  await frisch(); await sag('Hallo'); await wait(() => /womit fangen wir an/.test($('.chat-log').textContent), 'Antwort ohne Formfeld'); check(true, 'Kennt ein Modell die Form nicht, klappt es ohne sie')
  await einstellungen(); await type(await wait(() => field('Modell', $('.abo')), 'Modelle'), 'gpt-abo-b'); await until(async () => (await stand('chatgpt')).modell === 'gpt-abo-b')
})
await step('Grenzen und Störungen', async () => {
  let n = await absage('Grenze', /^Die Nutzungsgrenze deines ChatGPT-Abos ist erreicht/); check(!!btn('Nutzung verwalten', n) && !/Sekunden|Uhr/.test(n.textContent), 'Dazu „Nutzung verwalten“, ohne einen Zeitpunkt zu erfinden')
  n = await absage('Mittendrin', /^Die Nutzungsgrenze/); check(!!btn('Nutzung verwalten', n), 'Auch mitten im Strom')
  await absage('Abriss', /nicht vollständig/); await absage('Zuviel', /nicht vollständig/); await absage('Konto', /Mit diesem Konto/); await absage('Störung', /Störung|später/); await absage('Freigabe', /Freigabe/)
  await frisch(); await sag('Abgelaufen, bitte Hallo sagen'); await wait(() => /womit fangen wir an/.test($('.chat-log').textContent), 'erneuert'); check(true, 'Ein abgelaufener Zugang erneuert sich von selbst')
})
await step('Sicherung und Rückmeldung', async () => {
  const p = await inv('backup'); check(/Sicherung/.test(p), 'Sicherung mit angemeldetem Konto angelegt')
  await click('Rückmeldung'); await wait(() => $('.feedback pre')?.textContent.startsWith('{'), 'Fenster'); await fill('Was ist passiert, und was hast du erwartet?', 'Probe'); await log('BERICHT ' + $('.feedback pre').textContent); check(!GEHEIM.test($('.feedback pre').textContent) && !$('.feedback pre').textContent.includes(mail), 'Die Rückmeldung nennt weder Token noch E-Mail'); await key('Escape')
})
await step('Anmeldung endgültig abgelaufen', async () => {
  await absage('Schluss', /gilt nicht mehr. Melde dich/); await einstellungen(); await wait(() => /mit demselben Konto neu an/.test($('.abo').textContent), 'Hinweis'); check(!!btn('Continue with ChatGPT'), 'Die Einstellungen bitten einmal um eine neue Anmeldung')
  await anmelden(); check((await stand('chatgpt')).erlaubt.length === 2, 'Danach gelten Konto und Zustimmungen weiter'); await frisch(); await sag('Hallo'); await wait(() => /womit fangen wir an/.test($('.chat-log').textContent), 'Antwort'); check(true, 'Der Chat antwortet wieder')
})
await step('OpenRouter', async () => {
  await einstellungen(); $('.schluessel summary').click(); await wait(() => $('.schluessel').open, 'aufgeklappt'); await radio('OpenRouter'); check((await stand('chatgpt')).gewaehlt === 'chatgpt', 'Nur ansehen ändert nichts')
  check(/kostet Guthaben/.test($('.ki').textContent) && /an den Anbieter des gewählten Modells/.test($('.ki').textContent) && !!$('[data-check="openrouter"]'), 'Guthaben und Weitergabe stehen vor dem Verbinden da')
  await fill('Limit in US-Dollar, wenn du eines möchtest', '-3', '.ki'); check(!btn('Mit OpenRouter verbinden'), 'Ein unsinniges Limit sperrt den Knopf'); await fill('Limit in US-Dollar, wenn du eines möchtest', '7,5', '.ki')
  await click('Mit OpenRouter verbinden'); await wait(() => /Im Browser wurde abgelehnt/.test(toast()), 'abgelehnt'); check((await stand('openrouter')).gewaehlt === 'chatgpt', 'Abgelehnt: Es bleibt beim Abo')
  await click('Mit OpenRouter verbinden'); const s = await wait(() => $('.ki select'), 'Modelle', 30000); check(s.value === '' && (await stand('openrouter')).gewaehlt === 'openrouter', 'Verbunden, das Modell wählt der Mensch'); await until(async () => (await stand('openrouter')).modelle?.length === 2)
  await type(await wait(() => $('.ki select:enabled'), 'Auswahl'), 'erfunden/klein'); await until(async () => (await stand('openrouter')).modell === 'erfunden/klein')
  await frisch(); await sag('Hallo'); await wait(() => $('.modal .wortlaut'), 'Zustimmung'); check(/Darf das an OpenRouter gehen/.test($('.modal').textContent) && /kostet Guthaben/.test($('.modal').textContent) && /an den Anbieter des gewählten Modells/.test($('.modal').textContent), 'Vor dem ersten Senden steht, was es kostet und wohin es geht'); await click('Zustimmen und senden', '.modal-foot')
  await wait(() => /womit fangen wir an/.test($('.chat-log').textContent), 'Antwort'); check(!/ChatGPT-Abo/.test($('.chat-in').textContent), 'OpenRouter antwortet, vom Abo ist dabei keine Rede'); await absage('Guthaben', /Guthaben|Abrechnung/)
  check((await stand('openrouter')).gewaehlt === 'openrouter', 'Nach einem Fehler wechselt die App den Anbieter nicht'); await absage('Unsinn', /nicht zu gebrauchen/)
})
await step('Schlüssel und Abo bleiben getrennt', async () => {
  await einstellungen(); if (!$('.schluessel').open) $('.schluessel summary').click(); await radio('OpenAI'); await fill('Schlüssel für OpenAI', schluessel('openai'), '.ki'); await click('Hinterlegen', '.ki'); await until(async () => (await stand('openai')).gewaehlt === 'openai')
  await frisch(); await sag('Hallo'); await wait(() => $('.modal .wortlaut'), 'Zustimmung'); check(/Darf das an OpenAI gehen/.test($('.modal').textContent) && /deinen Schlüssel bei OpenAI/.test($('.modal').textContent), 'Trotz Zustimmung für das Abo fragt der Schlüssel neu'); await click('Zustimmen und senden', '.modal-foot'); await wait(() => /womit fangen wir an/.test($('.chat-log').textContent), 'Antwort')
  await einstellungen(); await click('Benutzen', '.abos'); await until(async () => (await stand('chatgpt')).gewaehlt === 'chatgpt'); check($('.ki [role=radio][aria-checked=true]').textContent === 'Aus' || !!(await stand('openai')).schluessel, 'Zurück zum Abo mit einem Klick, der Schlüssel bleibt hinterlegt')
  await absage('Grenze', /^Die Nutzungsgrenze/); check((await stand('chatgpt')).gewaehlt === 'chatgpt', 'An der Grenze springt kein Schlüssel ein')
})
await step('Abmelden', async () => {
  await einstellungen(); await click('Abmelden', '.abos'); await click('Abbrechen', '.modal-foot'); check((await inv('abo_status')).angemeldet, 'Abbrechen meldet nicht ab')
  await click('Abmelden', '.abos'); await click('Abmelden', '.modal-foot'); await wait(() => /hat den Zugang widerrufen/.test(toast()), 'Meldung'); const s = await stand('chatgpt')
  check(!(await inv('abo_status')).angemeldet && s.gewaehlt === '' && s.modell === '' && !s.modelle, 'Abgemeldet und widerrufen, die AI ist aus, Modelle des Kontos sind weg'); await wait(() => !$$('aside nav button').some((b) => b.textContent.startsWith('AI-Chat')), 'Chat weg'); check((await buchungen()) === vorher, 'Gebucht ist die ganze Zeit nichts')
})
await end()
