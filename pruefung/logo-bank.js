// Firmenlogo und fünf Bankkonten: Logo setzen, ersetzen, entfernen, Rechnung stellen, Auszüge für jedes Konto einlesen.
// Braucht die Schalter --fresh --region DE. Firma, Logos und Kontonummern sind erfunden.
const api = (method, params = {}) => inv('api', { method, params: { company: 1, ...params } })
const antwort = async (t) => { const b = await wait(() => $$('.start [role=radio]').find((x) => (x.querySelector('b') ?? x).textContent.trim() === t), 'Antwort ' + t); b.click(); await sleep(200) }

/** Zeichnet ein Logo: Kreis in der Farbe, daneben ein Balken. Der Grund bleibt durchsichtig, bei JPG wird er weiß. */
const bild = (farbe, art = 'png', w = 640, h = 200) => new Promise((ok) => {
  const c = Object.assign(document.createElement('canvas'), { width: w, height: h }), g = c.getContext('2d')
  if (art === 'jpeg') { g.fillStyle = '#fff'; g.fillRect(0, 0, w, h) }
  g.fillStyle = farbe; g.beginPath(); g.arc(h / 2, h / 2, h / 2 - 6, 0, 7); g.fill(); g.fillRect(h + 20, h * 0.25, w - h - 40, h * 0.5)
  c.toBlob((b) => ok(new File([b], 'logo.' + art)), 'image/' + art, 0.95)
})
const waehle = async (f) => { const i = await wait(() => $('.logo-card input[type=file]'), 'Dateiauswahl'), d = new DataTransfer(); d.items.add(f); i.files = d.files; i.dispatchEvent(new Event('change', { bubbles: true })) }
/** Wie viele Bildpunkte rechts im Briefkopf rot und wie viele blau sind */
const farben = async () => {
  const i = await wait(() => { const x = $('.sheet img'); return x?.complete && x.naturalWidth && x }, 'Vorschau', 30000), c = Object.assign(document.createElement('canvas'), { width: i.naturalWidth, height: i.naturalHeight }), g = c.getContext('2d')
  g.drawImage(i, 0, 0)
  const W = c.width, H = c.height, d = g.getImageData(Math.floor(W * 0.6), 0, Math.floor(W * 0.4), Math.floor(H * 0.12)).data
  let rot = 0, blau = 0
  for (let n = 0; n < d.length; n += 4) { if (d[n] > 180 && d[n + 1] < 90 && d[n + 2] < 90) rot++; if (d[n + 2] > 180 && d[n] < 90 && d[n + 1] < 110) blau++ }
  return { rot, blau }
}
const zuEinstellungen = async () => { await nav('Einstellungen'); await wait(() => $('.logo-card'), 'Karte Logo') }
const neueRechnung = async (text) => {
  await nav('Rechnungen'); await key('n', { metaKey: true }); await wait(() => /Neue Rechnung/.test(title()), 'Rechnung')
  // Die Kundenliste kommt erst nach dem Formular
  const kundin = await wait(() => [...field('Kunde').options].find((o) => /Kundin Beispiel/.test(o.textContent)), 'Kundin in der Auswahl'); await type(field('Kunde'), kundin.value)
  await type($('.item textarea'), text); const m = $('.item .money-input input'); await type(m, '100,00'); m.blur()
  await wait(() => /Rechnungsentwurf/.test(title()) && $('.sheet img'), 'Entwurf mit Vorschau', 30000); await wait(() => /119,00/.test($('.sums').textContent), 'Summe'); await sleep(900)
}
const stellen = async () => { await key('Enter', { metaKey: true }); await wait(() => $('.modal'), 'Rückfrage'); await click('Rechnung stellen', '.modal-foot'); await wait(() => /RE-\d/.test(title()), 'Nummer ' + toast()); await wait(() => $('.sheet img'), 'Vorschau', 30000); await sleep(900) }

await step('Firma', async () => {
  await click('Meine Firma einrichten'); await fill('Name der Firma', 'Prüfwerk Logo und Bank'); await click('Weiter'); await antwort('Ja'); await click('Weiter'); await antwort('Jedes Quartal'); await click('Weiter'); await antwort('Nein'); await click('Weiter'); await click('Später eintragen'); await click('Später, erst zur Übersicht')
  await wait(() => $('.next-step'), 'Übersicht')
  await api('company.update', { street: 'Prüfweg 2', zip: '12345', city: 'Musterdorf', tax_no: '12/345/67890', owner: 'Mia Moser' })
  await api('contact.save', { name: 'Kundin Beispiel', is_customer: true, street: 'Hauptweg 1', zip: '54321', city: 'Beispielort', country: 'DE' })
})

let vorher
await step('Rechnung vor dem Logo', async () => {
  await neueRechnung('Vor dem Logo'); await stellen(); const f = await farben(); check(!f.rot && !f.blau, 'Ohne Logo ist der Platz oben rechts frei')
  vorher = (await api('invoice.pdf', { id: 1 })).b64
})

await step('Logo setzen', async () => {
  await zuEinstellungen(); check(!!btn('Bild wählen', $('.logo-card')) && !$('.logo-preview') && !btn('Entfernen', $('.logo-card')), 'Noch kein Logo: nur „Bild wählen“')
  await waehle(await bild('#e01b24')); const v = await wait(() => $('.logo-preview img'), 'Vorschau des Logos')
  await wait(() => v.complete && v.naturalWidth, 'Bild geladen'); check(v.naturalWidth === 640 && v.naturalHeight === 200, 'Die Vorschau zeigt das gewählte Bild')
  check(/60 mal 19 mm/.test($('.logo-card').textContent), 'Größe auf dem Papier: ' + /etwa[^.]*/.exec($('.logo-card').textContent)?.[0]); check(/Logo gespeichert/.test(toast()), 'Bestätigung')
})

await step('Falsche Dateien', async () => {
  const stand = JSON.stringify(await api('logo.get')), png = new Uint8Array(await (await bild('#123456')).arrayBuffer())
  const faelle = [[new File(['GIF89a'.padEnd(99)], 'logo.png'), 'GIF'], [new File(['<svg xmlns="http://www.w3.org/2000/svg"/>'], 'logo.jpg'), 'SVG'], [new File([png.slice(0, png.length / 2)], 'halb.png'), 'unvollständig'], [new File([new Uint8Array(10_000_001)], 'riesig.png'), '10 MB']]
  for (const [f, wort] of faelle) { await waehle(f); await wait(() => toast().includes(wort), 'Absage mit „' + wort + '“'); check(true, `Abgelehnt mit „${wort}“`) }
  check(JSON.stringify(await api('logo.get')) === stand && !!$('.logo-preview'), 'Das bisherige Logo bleibt')
})

let mitRot
await step('Rechnung mit Logo', async () => {
  await neueRechnung('Mit Logo'); let f = await farben(); check(f.rot > 300 && !f.blau, `Die Vorschau des Entwurfs zeigt das Logo (${f.rot} Punkte)`)
  await stellen(); f = await farben(); check(f.rot > 300, 'Die gestellte Rechnung zeigt es auch'); mitRot = (await api('invoice.pdf', { id: 2 })).b64
  check((await api('invoice.pdf', { id: 1 })).b64 === vorher, 'Die Rechnung von vorher ist unverändert')
})

await step('Logo ersetzen und entfernen', async () => {
  await zuEinstellungen(); await waehle(await bild('#1c4fe0', 'jpeg')); const steht = async () => (await api('audit')).some((a) => /Logo ersetzt, 640 mal 200/.test(a.summary))
  await until(steht); check(await steht(), 'Das Protokoll nennt das Ersetzen mit den Maßen')
  await neueRechnung('Neues Logo'); let f = await farben(); check(f.blau > 300 && !f.rot, `Der neue Entwurf zeigt das neue Logo (${f.blau} Punkte)`)
  await zuEinstellungen(); await wait(() => $('.logo-preview'), 'Vorschau'); await click('Entfernen', '.logo-card'); await wait(() => $('.modal'), 'Rückfrage'); await click('Entfernen', '.modal')
  await wait(() => !$('.logo-preview') && btn('Bild wählen', $('.logo-card')), 'Logo weg'); check((await api('logo.get')) === null, 'Entfernt')
  await nav('Rechnungen'); const z = await wait(() => $$('.list tbody tr').find((x) => /Entwurf/i.test(x.textContent)), 'Entwurf in der Liste'); z.click()
  await wait(() => /Rechnungsentwurf/.test(title()), 'Entwurf'); await sleep(900); f = await farben(); check(!f.blau && !f.rot, 'Der Entwurf zeigt kein Logo mehr')
  check((await api('invoice.pdf', { id: 2 })).b64 === mitRot && (await api('invoice.pdf', { id: 1 })).b64 === vorher, 'Beide gestellten Rechnungen sind Byte für Byte gleich geblieben')
  await nav('Protokoll'); await wait(() => /Logo entfernt/.test($('main').textContent), 'Eintrag im Protokoll'); check(!/base64|iVBOR/.test($('main').innerHTML), 'Das Protokoll zeigt den Vorgang ohne Bild')
})

await step('Rückmeldung', async () => {
  await zuEinstellungen(); await waehle(await bild('#e01b24')); await wait(() => $('.logo-preview'), 'Logo'); const b = (await api('logo.get')).b64
  $$('aside button').find((x) => x.textContent.trim() === 'Rückmeldung').click(); await wait(() => $('.modal'), 'Fenster'); await sleep(600)
  check(!$('.modal').innerHTML.includes(b.slice(40, 90)) && !$('.modal').innerHTML.includes('iVBOR'), 'In der Rückmeldung steckt kein Logo'); await key('Escape'); await wait(() => !$('.modal'), 'zu')
})

/** Gültige Prüfziffern zu einer erfundenen Kontonummer */
const iban = (n) => { const b = '99999999' + String(n).padStart(10, '0'); let r = 0; for (const z of b + '131400') r = (r * 10 + +z) % 97; return 'DE' + String(98 - r).padStart(2, '0') + b }
const KONTEN = [['Geschäftskonto', 11], ['Rücklagen', 22], ['Tagesgeld', 33], ['Onlinebank', 44], ['Projektkonto', 55]].map(([name, n]) => ({ name, iban: iban(n) }))
const auszug = (k, zeilen) => new File([`Umsätze Girokonto;${k.iban}\n\nBuchungstag;Name;IBAN;Verwendungszweck;Betrag\n` + zeilen.map((z) => z.join(';')).join('\n') + '\n'], `Auszug ${k.name}.csv`)
const zeilen = (i) => [['05.02.2026', 'Laden ' + (i + 1), 'DE02120300000000202051', 'Einkauf ' + (i + 1), `-${i + 1}0,00`],
  ...(i === 0 ? [['06.02.2026', 'Prüfwerk', KONTEN[4].iban, 'Umbuchung', '-200,00']] : []), ...(i === 4 ? [['07.02.2026', 'Prüfwerk', KONTEN[0].iban, 'Umbuchung', '200,00']] : [])]

await step('Fünf Bankkonten anlegen', async () => {
  await nav('Bank')
  for (const k of KONTEN) {
    await click('Konto anlegen'); await wait(() => $('.modal'), 'Fenster'); await fill('Name', k.name, '.modal'); await fill('IBAN', k.iban, '.modal'); await fill('Kontostand zu Beginn', '1.000,00', '.modal'); await fill('Stand vom', '01.01.2026', '.modal'); await click('Speichern', '.modal')
    await wait(() => !$('.modal') && $$('.bank-slot').some((x) => x.textContent.includes(k.name)), 'Konto ' + k.name)
  }
  const nr = (await api('bank.list')).map((b) => b.account).join(' '); check(nr === '1200 1210 1220 1230 1240', 'Sachkonten: ' + nr)
  check($$('.bank-slot').length === 5 && /5 Konten zusammen/.test($('.bank-sum').textContent) && /5\.000,00/.test($('.bank-sum').textContent), 'Fünf Karten und die Summe darüber')
})

await step('Auszüge einlesen', async () => {
  for (const [i, k] of KONTEN.entries()) {
    await drop([auszug(k, zeilen(i))]); await wait(() => field('Bankkonto', $('.modal'))?.value, 'Import ' + k.name, 30000)
    check(field('Bankkonto', $('.modal')).selectedOptions[0].textContent === k.name, `${k.name}: über die IBAN erkannt`)
    await click('importieren', '.modal-foot'); await wait(() => !$('.modal'), 'fertig')
  }
  // 1.000 − 10 − 200, 1.000 − 20, 1.000 − 30, 1.000 − 40, 1.000 − 50 + 200. Die Umbuchung ändert die Summe nicht.
  const l = await api('bank.list'); check(JSON.stringify(l.map((b) => b.balance)) === '[79000,98000,97000,96000,115000]', 'Stand je Konto: ' + l.map((b) => b.balance / 100).join(', '))
  await nav('Bank'); await wait(() => /4\.850,00/.test($('.bank-sum').textContent), 'Summe 4.850,00'); check(true, 'Summe über alle Konten 4.850,00 €')
  await drop([auszug(KONTEN[4], zeilen(4))]); await wait(() => field('Bankkonto', $('.modal'))?.value, 'Import', 30000); await click('importieren', '.modal-foot'); await wait(() => /schon da/.test(toast()), 'Hinweis')
  check((await api('tx.list')).length === 7, 'Doppelt eingelesen kommt nichts dazu')
  await nav('Übersicht'); await nav('Bank'); const karte = await wait(() => $$('.bank-card').find((x) => /Projektkonto/.test(x.textContent)), 'Karte'); await wait(() => $$('.of-bank').length === 7, 'Kontonamen'); check(true, 'Jeder Umsatz nennt sein Konto')
  karte.click(); await wait(() => $$('main .list tbody tr').length === 2, 'Umsätze des fünften Kontos'); check(true, 'Das fünfte Konto zeigt seine zwei Umsätze'); $('.bank-sum').click(); await sleep(400)
  check(document.documentElement.scrollWidth <= innerWidth && $$('.bank-slot').every((x) => x.getBoundingClientRect().right <= innerWidth), 'Nichts läuft aus dem Fenster')
})
await end()
