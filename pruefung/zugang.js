// Tastatur, Vorlesen und Kontrast der Bedienelemente, mit der Demo-Firma. Tabulator und VoiceOver selbst kann ein Skript nicht drücken,
// deshalb prüft es, was beide auswerten: Reihenfolge, Rollen, Namen und Beschreibungen.
const rgb = (s) => { const m = s.match(/[\d.]+/g)?.map(Number) ?? [0, 0, 0, 0], k = /^color\(/.test(s) ? 255 : 1; return [m[0] * k, m[1] * k, m[2] * k, m[3] ?? 1] }
const lum = ([r, g, b]) => { const f = (v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b) }
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05) }
const ground = (el) => { const l = []; for (let e = el; e; e = e.parentElement) { const c = rgb(getComputedStyle(e).backgroundColor); if (c[3] > 0) { l.push(c); if (c[3] === 1) break } } return l.reverse().reduce((u, o) => [0, 1, 2].map((i) => o[i] * o[3] + u[i] * (1 - o[3])).concat(1), [255, 255, 255, 1]) }
const shown = (e) => e.getClientRects().length > 0 && !e.disabled && getComputedStyle(e).visibility !== 'hidden'
const CONTROLS = 'input:not([type=file]), select, textarea, .btn:not(.ghost), .choice, .chips button, .segmented .on, .stepper, .find, .dropzone, .first-drop'
/** Grenze eines Bedienelements: Rahmen, Ring oder eigene Fläche, gemessen gegen den Untergrund daneben */
const edge = (e) => {
  const s = getComputedStyle(e), around = ground(e.parentElement), own = [rgb(s.backgroundColor)]
  if (parseFloat(s.borderTopWidth) > 0 && s.borderTopStyle !== 'none') own.push(rgb(s.borderTopColor))
  const ring = s.boxShadow.match(/(rgba?\([^)]*\)|color\([^)]*\)) 0px 0px 0px 1px/); if (ring) own.push(rgb(ring[1]))
  return Math.max(...own.filter((c) => c[3] === 1).map((c) => ratio(c, around)), 1)
}
const seen = {}
const contrast = (where) => { for (const e of $$(CONTROLS).filter(shown)) { if (e.closest('.palette-in')) continue; const r = edge(e), k = document.documentElement.dataset.theme; (seen[k] ??= []).push([r, `${where}: ${e.tagName.toLowerCase()}.${e.className} „${(e.getAttribute('aria-label') ?? e.textContent ?? '').trim().slice(0, 30)}“`]) } }
const name = (e) => (e.getAttribute('aria-label') ?? (e.getAttribute('aria-labelledby') ?? '').split(' ').map((i) => document.getElementById(i)?.textContent ?? '').join(' ')).trim() || [...(e.labels ?? [])].map((l) => l.textContent).join(' ').trim() || (e.matches('button,[role=option],[role=radio],tr,summary') ? e.textContent.trim() : '') || e.title || ''
const unnamed = []
const names = (where) => {
  for (const e of $$('button,input:not([type=file]),select,textarea,[role=button],[role=combobox],[role=radiogroup],[role=listbox],[role=dialog],[role=menu]').filter(shown)) if (!name(e)) unnamed.push(`${where}: ${e.outerHTML.slice(0, 120)}`)
  for (const a of ['aria-describedby', 'aria-controls', 'aria-activedescendant']) for (const e of $$(`[${a}]`)) if (e.getAttribute(a) && !document.getElementById(e.getAttribute(a))) unnamed.push(`${where}: ${a} zeigt ins Leere`)
}
const groups = []
const roving = (where) => { for (const g of $$('[role=radiogroup]').filter(shown)) { const l = [...g.querySelectorAll('[role=radio]')], t = l.filter((x) => x.tabIndex === 0); if (t.length !== 1 || (l.some((x) => x.getAttribute('aria-checked') === 'true') && t[0].getAttribute('aria-checked') !== 'true')) groups.push(`${where}: ${g.getAttribute('aria-label')}`) } }
const look = (where) => { contrast(where); names(where); roving(where) }
const VIEWS = ['Übersicht', 'Belegeingang', 'Aufgaben', 'Bank', 'Belege', 'Rechnungen', 'Kontakte', 'Buchungen', 'Auswertungen', 'Kasse', 'Planung', 'Monatsabschluss', 'Export', 'Anlagen', 'Protokoll', 'Einstellungen']

for (const theme of ['light', 'dark']) await step('Rundgang ' + theme, async () => {
  document.documentElement.dataset.theme = theme
  for (const v of VIEWS) { await nav(v); await sleep(250); look(v) }
  for (const b of $$('.filters [role=radio]')) { b.click(); await sleep(300); look('Einstellungen ' + b.textContent) }
  // AI eingerichtet, mit einem Schlüssel nur im Arbeitsspeicher. Gesendet wird nichts.
  const b0 = await inv('api', { method: 'bootstrap', params: {} }), company = +(b0.settings.company ?? b0.companies[0].id), ai = async (id) => { await inv('ki_schluessel', { anbieter: 'claude', schluessel: id && 'erfunden' }); await inv('api', { method: 'ki.waehlen', params: { company, anbieter: id } }); await inv('api', { method: 'mcp.rechte', params: { company, read: !!id, propose: !!id } }); window.dispatchEvent(new Event('bp-changed')); await sleep(400) }
  await ai('claude'); await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await wait(() => $('.connect select') && $('.ki-anbieter'), 'AI-Zugriff'); look('AI-Zugriff eingerichtet')
  await nav('AI-Chat'); look('AI-Chat'); await click('Welche Belege warten'); await wait(() => $('.modal .wortlaut'), 'Zustimmung'); look('Zustimmung'); await key('Escape'); await wait(() => !$('.modal'), 'zu'); await ai('')
  await nav('Kontakte'); $('.help-btn').click(); await wait(() => $('.help-dialog'), 'Hilfe'); look('Hilfe'); await type($('.help-dialog input'), 'rechnung'); look('Hilfe Suche'); await key('Escape'); await wait(() => !$('.modal'), 'zu')
  await nav('Einstellungen'); await click('Sicherung und Daten'); await click('Daten übernehmen'); await wait(() => title() === 'Umstieg', 'Umstieg'); look('Umstieg Datei')
  await drop([new File(['Firma;Kundennummer;Ort\nProbe Umstieg;10999;Ulm\n;10998;Bonn\n'], 'kontakte.csv')]); await wait(() => btn('Weiter zur Prüfung'), 'Spalten'); look('Umstieg Spalten')
  await click('Weiter zur Prüfung'); await wait(() => $('.verdict'), 'Prüfung'); look('Umstieg Prüfung')
  await nav('Rechnungen'); await click('Wiederkehrend'); await click('Neue Vorlage'); await wait(() => $('.modal .item-row'), 'Vorlage'); look('Vorlage'); await key('Escape'); await wait(() => !$('.modal'), 'zu')
  await nav('Bank'); await click('Rechnungen bezahlen'); await wait(() => $('.pay-bar') || $('.empty'), 'Bezahlen'); look('Bezahlen')
  for (const b of ['Zählen', 'Barbewegung']) { await nav('Kasse'); await click(b); await wait(() => $('.modal'), b); look('Kasse ' + b); await key('Escape'); await wait(() => !$('.modal'), 'zu') }
  await nav('Rechnungen'); await key('n', { metaKey: true }); await wait(() => $('.item-row'), 'Rechnung'); look('Neue Rechnung')
  await nav('Buchungen'); await click('Buchen', 'main'); await wait(() => $('.modal'), 'Fenster'); look('Buchung von Hand'); await key('Escape'); await wait(() => !$('.modal'), 'zu')
  $('.company > button').click(); await sleep(150); await click('Neue Firma', '.company .menu'); await wait(() => $('.start'), 'Einstieg'); look('Einstieg Firma')
  await fill('Name der Firma', 'Probe'); await click('Weiter', '.start'); await wait(() => $$('.start .choice').length === 3, 'Umsatzsteuer'); look('Einstieg Umsatzsteuer'); $$('.start .choice')[2].click(); await sleep(150); look('Einstieg steuerfrei')
  $$('.start .choice')[0].click(); await click('Weiter', '.start'); await wait(() => $('.start .check'), 'Voranmeldung'); look('Einstieg Voranmeldung')
  $('.start header .icon-btn').click(); await wait(() => !$('.start'), 'geschlossen')
  const l = seen[theme].sort((a, b) => a[0] - b[0]), low = [...new Set(l.filter((x) => x[0] < 3).map((x) => `${x[0].toFixed(2)} ${x[1]}`))]
  check(l.length > 100 && !low.length, `${theme === 'light' ? 'Hell' : 'Dunkel'}: ${l.length} Bedienelemente gemessen, kleinster Kontrast ${l[0][0].toFixed(2)}:1 (${l[0][1]})`); low.slice(0, 12).forEach((x) => log('  zu blass: ' + x))
})
document.documentElement.dataset.theme = 'light'
await step('Namen und Gruppen', async () => {
  check(!unnamed.length, 'Jedes Bedienelement hat einen Namen, jeder Verweis ein Ziel'); [...new Set(unnamed)].slice(0, 12).forEach((x) => log('  ohne Namen: ' + x))
  check(!groups.length, 'Jede Auswahlgruppe hat genau einen Halt für die Tabulatortaste'); [...new Set(groups)].slice(0, 8).forEach((x) => log('  Gruppe: ' + x))
})

await step('Firmenmenü', async () => {
  const b = $('.company > button'); b.focus(); await key('ArrowDown'); const m = $('.company .menu')
  check(b.getAttribute('aria-haspopup') === 'menu' && b.getAttribute('aria-expanded') === 'true' && m?.getAttribute('role') === 'menu', 'Pfeiltaste öffnet das Menü, der Knopf kündigt es an')
  const l = [...m.querySelectorAll('[role^=menuitem]')]; check(document.activeElement === l[0] && l[0].getAttribute('aria-checked') === 'true', 'Die aktuelle Firma hat den Fokus')
  await key('End'); check(document.activeElement === l.at(-1), 'Ende springt zu „Neue Firma“'); await key('ArrowDown'); check(document.activeElement === l[0], 'Pfeiltaste läuft im Kreis')
  await key('Escape'); check(!$('.company .menu') && document.activeElement === b, 'Escape schließt und gibt den Fokus zurück')
})

await step('Suche', async () => {
  const f = $('.find'); f.focus(); f.click(); const i = await wait(() => $('.palette input'), 'Suche'); check(document.activeElement === i && i.getAttribute('role') === 'combobox' && $('#treffer').getAttribute('role') === 'listbox', 'Suchfeld mit Trefferliste')
  await type(i, 'rechnung'); await sleep(500); const at = () => document.getElementById(i.getAttribute('aria-activedescendant')); const first = at(); await key('ArrowDown')
  check(first?.getAttribute('role') === 'option' && at() !== first && at().getAttribute('aria-selected') === 'true', 'Pfeiltaste meldet den nächsten Treffer'); check(/\d+ Treffer/.test($('.palette [role=status]').textContent), 'Anzahl wird angesagt: ' + $('.palette [role=status]').textContent)
  await key('Escape'); await sleep(100); check(!$('.palette') && document.activeElement === f, 'Escape gibt den Fokus zurück')
  f.click(); await type(await wait(() => $('.palette input'), 'Suche'), 'Kontakte'); await sleep(400); await key('Enter'); await sleep(400); check(title() === 'Kontakte' && document.activeElement !== document.body, 'Nach dem Sprung ist der Fokus nicht verloren: ' + document.activeElement.tagName)
})

await step('Listen und Diagramm', async () => {
  await nav('Übersicht'); const month = (x) => x?.getAttribute('aria-label').split(':')[0], t = $$('.chart .bar').find((x) => !x.classList.contains('on')), want = month(t); t.focus(); await sleep(150)
  check($('.chart figcaption').textContent.includes(want), 'Fokus auf einem Monat zeigt seine Zahlen'); await key(' '); await sleep(500); check(month($$('.chart .bar').find((x) => x.getAttribute('aria-pressed') === 'true')) === want, 'Leertaste wählt den Monat')
  await nav('Kontakte'); const r = $('.list tbody tr'); check(/Eingabetaste/.test(document.getElementById(r.getAttribute('aria-describedby'))?.textContent ?? ''), 'Zeilen sagen, dass sie sich öffnen lassen'); r.focus(); await key(' '); await wait(() => $('.modal'), 'Kontakt'); check(true, 'Leertaste öffnet die Zeile'); await key('Escape'); await sleep(150); check(!$('.modal') && document.activeElement?.tagName === 'TR', 'Nach dem Schließen steht der Fokus wieder auf der Zeile')
})

await step('Auswahl und Fehlermeldung', async () => {
  await nav('Rechnungen'); const l = $$('.filters [role=radio]'); l[0].focus(); await key('ArrowRight'); check(document.activeElement === l[1] && l[1].getAttribute('aria-checked') === 'true' && l[0].tabIndex === -1, 'Pfeiltaste wählt den nächsten Filter')
  await key('n', { metaKey: true }); const d = await wait(() => field('Leistungsdatum'), 'Datum'); await type(d, 'morgen'); d.blur(); await sleep(150)
  const m = document.getElementById(d.getAttribute('aria-describedby')); check(d.getAttribute('aria-invalid') === 'true' && m?.getAttribute('role') === 'alert' && /Datum wie/.test(m.textContent), 'Falsches Datum: sichtbare Meldung, mit dem Feld verbunden')
  await type(d, '01.12.2026'); d.blur(); await sleep(150); check(d.getAttribute('aria-invalid') === 'false' && !$('.field .error'), 'Meldung verschwindet nach der Korrektur')
})

await step('Einstieg nur mit der Tastatur', async () => {
  $('.company > button').click(); await sleep(150); await click('Neue Firma', '.company .menu'); await fill('Name der Firma', 'Tastatur'); await click('Weiter', '.start'); await wait(() => /Schreibst/.test($('.start h1').textContent), 'Frage')
  check(/Frage 2 von 5: Schreibst du/.test($('.start > [role=status]').textContent), 'Neue Frage wird angesagt: ' + $('.start > [role=status]').textContent)
  const l = $$('.start [role=radio]'); check(document.activeElement === l[0], 'Fokus auf der ersten Antwort'); await key('ArrowDown'); check(l[1].getAttribute('aria-checked') === 'true' && document.activeElement === l[1], 'Pfeiltaste wählt'); await key('Enter'); await wait(() => /Steuerberatung/.test($('.start h1').textContent), 'nächste Frage'); check(true, 'Eingabetaste auf der gewählten Antwort geht weiter')
  await key('Enter'); await sleep(200); check(/Steuerberatung/.test($('.start h1').textContent), 'Ohne gewählte Antwort springt die Eingabetaste nicht weiter')
  $('.start header .icon-btn').click(); await wait(() => !$('.start'), 'geschlossen')
})
await end()
