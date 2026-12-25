// Neustart am selben Tag nach dem Ja: keine Frage und keine zweite Anfrage
await step('Neustart nach dem Ja', async () => {
  await sleep(11000); check(!updateFrage(), 'Die Frage kommt nicht wieder'); check((await updateAntwort()) === 'ja', 'Das Ja gilt weiter')
  check((await inv('update_check', { auto: true })) === null, 'Am selben Tag sucht die App nicht noch einmal')
})
await end()
