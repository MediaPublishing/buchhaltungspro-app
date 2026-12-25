// Nächster Start nach dem Schließen: Die Frage ist wieder da. Erst scheitert das Speichern, dann gilt das Ja. Bedient nur mit der Tastatur.
const auf = () => document.activeElement?.textContent
const zuJa = async () => { for (let i = 0; i < 4 && auf() !== 'Ja, täglich suchen'; i++) await key('Tab') }
// Skripte lösen die Eingabetaste nicht wie ein Mensch aus. Der Knopf mit dem Fokus bekommt denselben Klick, den das System daraus macht.
const enter = async () => { document.activeElement.click(); await sleep(100) }

await step('Tastatur', async () => {
  await wait(updateFrageBereit, 'Frage'); const folge = []
  for (let i = 0; i < 4; i++) { await key('Tab'); folge.push(document.activeElement.getAttribute('aria-label') ?? auf()) }
  check(folge.join() === 'Schließen,Ja, täglich suchen,Nein, ich suche selbst,Schließen', 'Die Tabulatortaste erreicht alles und bleibt im Fenster: ' + folge.join(' > '))
  await key('Tab', { shiftKey: true }); check(auf() === 'Nein, ich suche selbst', 'Rückwärts auch')
  await key('Enter', { metaKey: true }); await sleep(200); check(updateFrage() && (await updateAntwort()) === 'offen', 'Kein Kürzel antwortet aus Versehen')
})
await step('Speichern scheitert', async () => {
  const sperre = speichernScheitert(); await zuJa(); await enter(); await wait(() => $('.either') && updateFrage().querySelector('[role=alert]'), 'Hinweis'); sperre.ende()
  check(/ließ sich nicht speichern.*nicht von selbst.*gesperrt/.test(updateFrage().textContent) && sperre.zahl === 1, 'Die App sagt es: ' + updateFrage().querySelector('[role=alert]').textContent)
  const s = await inv('update_status'); check(s.consent === 'offen' && !s.last, 'Nichts gespeichert, nichts gesucht'); await sleep(8500)
  check(!(await inv('update_status')).last && !btn('Version 9.9.9 ist da', $('aside')), 'Auch danach keine Suche')
})
await step('Ja', async () => {
  await zuJa(); check(auf() === 'Ja, täglich suchen', 'Der Fokus liegt auf Ja'); await enter(); await wait(() => !updateFrage(), 'beantwortet'); check((await updateAntwort()) === 'ja', 'Das Ja ist gespeichert')
  await wait(() => btn('Version 9.9.9 ist da', $('aside')), 'Fund in der Seitenleiste'); check(!$('.modal'), 'Die erste Suche läuft gleich und meldet sich nur in der Seitenleiste')
  await nav('Einstellungen'); await click('Sicherung und Daten'); await wait(() => $('#updates input'), 'Updates'); check($('#updates input').checked, 'Der Schalter hat jetzt einen Haken')
})
await end()
