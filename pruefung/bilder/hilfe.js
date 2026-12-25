await nav('Rechnungen'); $('.help-btn').click(); await wait(() => $('.help-dialog'), 'Hilfe'); $$('.help-screen summary')[1]?.click(); await sleep(250); await end()
