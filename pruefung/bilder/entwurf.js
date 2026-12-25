await nav('Rechnungen'); $('.list tbody tr').click(); await wait(() => $('.items') && $('.sheet img'), 'x'); await sleep(500); await end()
