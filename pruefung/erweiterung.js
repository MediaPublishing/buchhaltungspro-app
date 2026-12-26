// Claude, Gemini und Grok über die eigene AI-App. Aufruf über pruefung/abo.sh, einmal mit und einmal ohne Claude-App. Geöffnet wird hier nie eine fremde App.
const rechte = async () => { const b = await inv('api', { method: 'bootstrap', params: {} }); return inv('api', { method: 'mcp.status', params: { company: +(b.settings.company ?? b.companies[0].id) } }) }
const zweiter = $('aside nav') && (await rechte()).read

await step('Verbinden', async () => {
  await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await wait(() => $('.abos'), 'Karten')
  if (!zweiter) {
    check(!$('.connect'), 'Der Zugriff ist aus')
    await click('Claude verbinden'); const m = await wait(() => $('.modal'), 'Frage'); check(/Darf deine AI-App lesen/.test(m.textContent) && /IBAN/.test(m.textContent), 'Zuerst kommt dieselbe Zustimmung wie am Schalter')
    await click('Abbrechen', '.modal-foot'); check(!(await rechte()).read && !$('.connect'), 'Abbrechen lässt alles aus')
    await click('Claude verbinden'); await click('Lesen erlauben', '.modal-foot')
  } else await click('Claude verbinden')
  await wait(() => $('.connect select')?.value === 'Claude Desktop' && btn('Erweiterung für Claude öffnen'), 'Claude'); await sleep(300)
  const s = await rechte(); check(s.read && !s.propose, 'Eingeschaltet ist nur das Lesen'); const r = $('.connect').getBoundingClientRect(); check(r.top < innerHeight / 2 && r.top > -20, 'Die Schritte stehen im Blick')
  check(!!$('[data-check="claude-erweiterung"]') && !$('.connect details').open, 'Der offene Prüfstand steht dabei, der Weg von Hand ist zugeklappt')
})
await step('Erweiterung', async () => {
  await click('Erweiterung für Claude öffnen'); const m = await wait(() => $('.modal'), 'Frage'); check(/Buchhaltungspro\.mcpb/.test(m.textContent) && /Einstellungen von Claude ändert Buchhaltungspro nicht/.test(m.textContent), 'Vor dem Öffnen steht da, was passiert')
  await click('Abbrechen', '.modal-foot'); check(!btn('Im Finder zeigen') && !btn('Im Explorer zeigen'), 'Abbrechen legt nichts an')
  await click('Erweiterung für Claude öffnen'); await click('Mit Claude öffnen', '.modal-foot'); await wait(() => btn('Im Finder zeigen') ?? btn('Im Explorer zeigen'), 'fertig')
  if (zweiter) check(/nicht geöffnet/.test($('.connect [role=alert]').textContent) && $('.connect details').open && /mcpServers/.test($('.connect details').textContent), 'Öffnet sich nichts, klappt der Weg zum Kopieren auf')
  else { check(/an Claude übergeben/.test(toast()) && !$('.connect [role=alert]'), 'Die Erweiterung ist übergeben'); $('.connect summary').click(); await sleep(150); check($$('.connect details code').length === 2, 'Der Weg von Hand bleibt') }
})
await step('Gemini und Grok', async () => {
  for (const [name, app, muster] of [['Gemini', 'Antigravity', /"mcpServers"/], ['Grok', 'Grok Build', /^grok mcp add /]]) {
    await click(name + ' verbinden'); await wait(() => $('.connect select').value === app, app); check($$('.connect code').some((c) => muster.test(c.textContent)) && $$('.connect .copy-line button').length > 0 && $$('.connect ol li').length === 3, `${name}: drei Schritte für ${app} mit Knopf zum Kopieren`)
  }
})
await end()
