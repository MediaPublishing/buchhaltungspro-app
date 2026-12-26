// Eine Einrichtung aus 0.3.0: OpenAI mit Schlüssel, eigenes Modell, Zustimmungen und Zugriff für die AI-App. abo.sh hat sie so in die Datenbank gelegt, wie 0.3.0 es tat.
const firma = async () => { const b = await inv('api', { method: 'bootstrap', params: {} }); return +(b.settings.company ?? b.companies[0].id) }
const api = async (method, params = {}) => inv('api', { method, params: { company: await firma(), ...params } })
const stand = async (id) => { const s = await api('ki.status'); return { gewaehlt: s.anbieter, ...s.liste.find((x) => x.id === id) } }
const sag = async (t) => { await type(await wait(() => $('.chat-in textarea:enabled'), 'Eingabe'), t); await click('Senden', '.chat-in') }
const antwort = (n) => wait(() => (($('.chat-log')?.textContent.match(/womit fangen wir an/g) ?? []).length === n), 'Antwort ' + n)

await step('Alles wie vorher', async () => {
  const s = await stand('openai'); check(s.gewaehlt === 'openai' && s.modell === 'gpt-6.2-sol' && s.schluessel && s.erlaubt.map((x) => x.id).join() === 'kategorien,chat', 'Anbieter, Modell und Zustimmungen sind noch da')
  await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await wait(() => $('.ki-anbieter'), 'Einrichtung')
  check($('.schluessel').open && $('.ki [role=radio][aria-checked=true]').textContent === 'OpenAI' && field('Modell', $('.ki')).value === 'gpt-6.2-sol', 'Die eigene Einrichtung ist aufgeklappt, das von Hand eingetragene Modell steht da')
  check($$('.switch')[0].checked && !$$('.switch')[1].checked && !!(await wait(() => $('.connect'), 'Verbinden')), 'Der Zugriff für die AI-App ist unverändert')
  check(!!btn('Continue with ChatGPT') && !$('.modal'), 'Das Abo steht als Angebot da, nichts drängt sich auf')
})
await step('Der Schlüssel arbeitet weiter', async () => {
  // Der Schlüsselspeicher lebt in Prüfungen nur im Arbeitsspeicher. Hier liegt er wieder da, wo 0.3.0 ihn abgelegt hat.
  await inv('ki_schluessel', { anbieter: 'openai', schluessel: ['erfunden', 'pruefung', 'openai'].join('-') })
  await nav('AI-Chat'); await sag('Hallo'); await antwort(1); check(!$('.modal'), 'Der Chat antwortet ohne neue Frage')
})
await step('Das Abo kommt dazu', async () => {
  // Der nachgestellte Browser lehnt die erste Anmeldung ab und schweigt bei der zweiten
  await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await click('Continue with ChatGPT'); await wait(() => /im Browser abgelehnt/.test(toast()), 'abgelehnt'); check((await stand('openai')).gewaehlt === 'openai', 'Abgelehnt: Es bleibt beim Schlüssel')
  await click('Continue with ChatGPT'); await sleep(500); await click('Abbrechen', '.abos'); await wait(() => /abgebrochen/.test(toast()), 'abgebrochen')
  await click('Continue with ChatGPT'); const m = await wait(() => $('.modal'), 'Erklärung', 30000); check(/Bisher war OpenAI mit Schlüssel gewählt/.test(m.textContent), 'Die Erklärung nennt den Wechsel'); await click('Verstanden', '.modal-foot')
  const a = await stand('openai'), c = await stand('chatgpt'); check(c.gewaehlt === 'chatgpt' && !c.erlaubt.length && a.schluessel && a.modell === 'gpt-6.2-sol' && a.erlaubt.length === 2, 'Das Abo hat keine alten Zustimmungen, die Einrichtung mit Schlüssel bleibt vollständig')
  await nav('AI-Chat'); await click('Neues Gespräch'); await sag('Hallo'); await wait(() => /Darf das an ChatGPT gehen/.test($('.modal')?.textContent), 'Frage'); check(true, 'Vor dem ersten Senden über das Abo wird gefragt'); await click('Abbrechen', '.modal-foot')
})
await step('Und zurück', async () => {
  await nav('Einstellungen'); await click('AI-Zugriff', '.filters'); await wait(() => $('.ki'), 'Schlüssel'); if (!$('.schluessel').open) $('.schluessel summary').click()
  const r = await wait(() => $$('.ki [role=radio]').find((x) => x.textContent === 'OpenAI'), 'OpenAI'); r.click(); await until(async () => (await stand('openai')).gewaehlt === 'openai')
  await nav('AI-Chat'); if (btn('Neues Gespräch')) await click('Neues Gespräch'); await sag('Hallo'); await antwort(1); check(!$('.modal') && (await inv('abo_status')).angemeldet, 'Der Schlüssel antwortet wieder ohne neue Frage, das Konto bleibt angemeldet')
})
await end()
