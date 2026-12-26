// Einschalten: Vor dem Lesen steht, wohin die Daten gehen. Danach zeigt die App die Zeile zum Kopieren.
const schalter = (i) => wait(() => $$('.switch')[i] && !$$('.switch')[i].disabled && $$('.switch')[i], 'Schalter')
const stand = async () => { const id = (await inv('api', { method: 'bootstrap', params: {} })).settings.company; const c = (await inv('api', { method: 'bootstrap', params: {} })).companies; return inv('api', { method: 'mcp.status', params: { company: +(id ?? c[0].id) } }) }

await step('Protokoll der Absagen', async () => {
  await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await wait(() => $('.access'), 'Zugriffe')
  check($$('.access tbody tr').length === 9 && /Nicht freigegeben/.test($('.access').textContent) && /Prüf-AI/.test($('.access').textContent), 'Jeder abgelehnte Aufruf steht im Protokoll')
})
await step('Einschalten', async () => {
  (await schalter(0)).click(); const m = await wait(() => $('.modal'), 'Frage'); check(/Anbieter/.test(m.textContent) && /IBAN/.test(m.textContent), 'Vorher steht dort, welche Daten wohin gehen')
  await click('Abbrechen', '.modal-foot'); check(!(await stand()).read && !(await schalter(0)).checked, 'Abbrechen lässt alles aus')
  ;(await schalter(0)).click(); await click('Lesen erlauben', '.modal-foot'); await wait(() => $('.connect'), 'Verbinden'); check((await stand()).read && !(await stand()).propose, 'Lesen allein ist an')
  ;(await schalter(1)).click(); await wait(() => $$('.switch')[1].checked, 'an'); const s = await stand(); check(s.read && s.propose, 'Vorschlagen kommt dazu')
})
await step('Verbinden', async () => {
  await wait(() => $('.connect code'), 'Zeile'); const w = $('.connect select')
  const apps = { 'Claude Desktop': ['Anthropic', /"mcpServers"/], 'Claude Code': ['Anthropic', /^claude mcp add .* mcp --data-dir /], 'ChatGPT-Desktop': ['OpenAI', /^buchhaltungspro$/], Codex: ['OpenAI', /^codex mcp add .* mcp --data-dir /], Antigravity: ['Google', /"mcpServers"/], 'Gemini CLI': ['Google', /^gemini mcp add .* mcp --data-dir /], 'Grok Build': ['xAI', /^grok mcp add .* mcp --data-dir /] }
  check([...w.options].map((o) => o.value).join() === [...Object.keys(apps), 'andere'].join(), 'Sieben Apps und „Andere App“')
  for (const [name, [an, muster]] of Object.entries(apps)) {
    await type(w, name); const t = $('.connect').textContent, z = $$('.connect code').map((c) => c.textContent)
    check(t.includes('geht an ' + an) && z.some((x) => muster.test(x)), `${name}: der Weg zum Kopieren und der Hinweis auf ${an}`)
    if (muster.source.startsWith('"')) { const s = JSON.parse(z.find((x) => muster.test(x))).mcpServers.buchhaltungspro; check(s.args[0] === 'mcp' && s.command.length > 5, name + ': die Datei ist gültig') }
  }
  check(/Mit Grok im Browser und in den Grok-Apps geht es nicht/.test($('.connect').textContent), 'Bei Grok steht, wo es nicht geht')
  await type(w, 'andere'); check($$('.connect code').length === 2, 'Für andere Apps Programm und Argumente')
  await click('Was ist MCP?'); await wait(() => $('.help-dialog details[open]'), 'Hilfe'); check(/gemeinsame Sprache/.test($('.help-dialog details[open]').textContent), 'Die Hilfe erklärt es'); await key('Escape')
})
await end()
