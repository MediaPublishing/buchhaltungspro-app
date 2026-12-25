// Nachprüfung der Neuerungen: Sicherung zurückspielen, Leistungsdatum, DATEV-Probe, Kleinunternehmer, Protokoll, GWG.
// Das Zurückspielen lädt das Fenster neu. Der Merker sagt, welcher Teil an der Reihe ist.
const api = (method, params = {}) => inv('api', { method, params })
if (!sessionStorage.getItem('teil')) {
  const boot = await api('bootstrap')
  const company = boot.companies[0].id
  const list = await api('doc.list', { company, status: 'neu' })

  await step('Leistungsdatum', async () => {
    // Tippt im selben Moment, in dem das Feld erscheint. Früher ging diese Eingabe verloren.
    const el = await new Promise((ok) => {
      const m = new MutationObserver(() => { const f = field('Leistungsdatum', $('.doc-form')); if (f) { m.disconnect(); type(f, '05.11.2026'); ok(f) } })
      m.observe(document.body, { childList: true, subtree: true })
      $$('aside nav button').find((x) => x.querySelector('span').textContent === 'Belegeingang').click()
    })
    await sleep(200); check(el.value === '05.11.2026', 'Eingabe im Moment des Erscheinens bleibt stehen'); el.blur()
    await wait(() => field('Leistungsdatum')?.value === '05.11.2026', 'Leistungsdatum gespeichert')
    await sleep(400)
    const docs = await Promise.all(list.map((d) => api('doc.get', { company, id: d.id })))
    check(docs.some((d) => d.service_date === '2026-11-05'), 'Leistungsdatum steht in der Datenbank')
  })

  await step('Sichere Belege', async () => {
    const all = await Promise.all(list.map((d) => api('doc.get', { company, id: d.id })))
    const now = await api('doc.list', { company, status: 'neu' })
    check(now.filter((d) => d.safe).every((d) => !all.find((a) => a.id === d.id).warnings.length), 'Kein Beleg mit Hinweis gilt als sicher')
  })

  await step('DATEV-Probe', async () => {
    await nav('Export')
    await click('Alle Buchungen')
    await wait(() => $('.export-line .checked'), 'Ergebnis der Probe')
    check($('.export-line .checked').textContent.includes('keine Abweichung'), 'Probe gegen das Journal ist sichtbar')
    check(!!btn('CSV sichern'), 'Export ist freigegeben')
  })

  await step('Kleinunternehmer', async () => {
    const before = await api('company.update', { company, small_business: true }).then(() => api('bootstrap'))
    check(before.companies[0].small_business === 1, 'Einstellung gespeichert')
    const refused = await api('invoice.save', { company, kind: 'rechnung', date: '2026-12-01', tax_mode: 'regel', items: [{ text: 'x', qty: 1000, unit: '', price: 100, rate: 19 }] }).then(() => '', (e) => String(e))
    check(refused.includes('Kleinunternehmer'), 'Umsatzsteuer wird abgelehnt')
    await api('company.update', { company, small_business: false })
    await nav('Protokoll')
    await wait(() => $('.audit')?.textContent.includes('Kleinunternehmer: ja → nein'), 'Änderung im Protokoll')
    check(true, 'Protokoll nennt die Einstellung im Klartext')
  })

  await step('Sicherung zurückspielen', async () => {
    const path = await inv('backup')
    await api('contact.save', { company, name: 'Kommt nach der Sicherung', is_customer: true })
    const n = (await api('contact.list', { company })).length
    const wrong = await inv('pick_backup', { path: path + '.fehlt' }).then(() => inv('restore', { pass: '' })).then(() => '', (e) => String(e))
    check(wrong.includes('keine Sicherung'), 'Falsche Datei wird abgelehnt')
    check((await api('contact.list', { company })).length === n, 'Danach ist nichts verändert')
    await nav('Einstellungen')
    await click('Sicherung und Daten', '.filters')
    check(!!btn('Sicherung zurückspielen'), 'Knopf ist da')
    await click('Sicherung zurückspielen')
    check($('.scrim')?.textContent.includes('Nimm die neueste Datei'), 'Fenster erklärt die Schritte')
    await click('Abbrechen', '.scrim')
    await inv('pick_backup', { path }); const old = await inv('restore', { pass: '' })
    check(old.includes('Stand-vor-Wiederherstellung'), 'Vorheriger Stand bleibt als Datei: ' + old.split('/').pop())
    sessionStorage.setItem('teil', JSON.stringify({ n, bad, company }))
    sessionStorage.setItem('hinweis', 'Sicherung zurückgespielt.')
    location.reload()
    await sleep(60000)
  })
  await end()
} else {
  const { n, bad: before, company } = JSON.parse(sessionStorage.getItem('teil'))
  bad = before
  await step('Nach dem Neuladen', async () => {
    await wait(() => toast().includes('zurückgespielt'), 'Hinweis nach dem Neuladen')
    check(true, 'Hinweis erscheint nach dem Neuladen')
    const list = await api('contact.list', { company })
    check(list.length === n - 1 && !list.some((c) => c.name === 'Kommt nach der Sicherung'), 'Kontakt von nach der Sicherung ist weg')
    await nav('Einstellungen')
    await click('Sicherung und Daten', '.filters')
  })
  await end()
}
