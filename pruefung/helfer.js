// Hilfen für Bedienprüfungen. Nur Entwicklungsfassungen führen solche Skripte aus.
const inv = window.__TAURI_INTERNALS__.invoke
const log = (t) => inv('script_log', { text: String(t) })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const $ = (s) => document.querySelector(s)
const $$ = (s) => [...document.querySelectorAll(s)]
const wait = async (f, what, ms = 15000) => { const t = Date.now(); for (;;) { const r = f(); if (r) return r; if (Date.now() - t > ms) throw new Error('Zeit abgelaufen: ' + what); await sleep(50) } }
const btn = (text, root = document) => [...root.querySelectorAll('button')].find((b) => b.textContent.includes(text) && !b.disabled)
const click = async (text, sel) => { const b = await wait(() => btn(text, sel ? ($(sel) ?? document.createElement('i')) : document), 'Knopf ' + text); b.click(); await sleep(250) }
// Prüfskripte schreiben die Befehlstaste, unter Windows ist das Strg
const win = document.documentElement.dataset.os === 'windows'
const key = async (k, o = {}) => { if (win && o.metaKey) o = { ...o, metaKey: false, ctrlKey: true }; (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...o })); await sleep(150) }
const type = async (el, v) => { el.focus(); const p = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement : el.tagName === 'SELECT' ? HTMLSelectElement : HTMLInputElement; Object.getOwnPropertyDescriptor(p.prototype, 'value').set.call(el, v); el.dispatchEvent(new Event(el.tagName === 'SELECT' ? 'change' : 'input', { bubbles: true })); await sleep(80) }
const field = (label, root = document) => { const l = [...(root?.querySelectorAll('label') ?? [])].find((x) => x.textContent.replace('prüfen', '').trim() === label); return l && document.getElementById(l.htmlFor) }
const fill = async (label, v, sel) => { const el = await wait(() => field(label, sel ? $(sel) : document), 'Feld ' + label); await type(el, v); el.blur(); await sleep(150) }
const nav = async (label) => { const b = await wait(() => $$('aside nav button').find((x) => x.querySelector('span').textContent === label), 'Bereich ' + label); b.click(); await wait(() => !$('main .loading'), label + ' geladen'); await sleep(150) }
const toast = () => $$('.toast').map((t) => t.textContent).join(' | ')
const title = () => $('h1')?.textContent
const file = (f) => new File([Uint8Array.from(atob(f.b64), (c) => c.charCodeAt(0))], f.name)
const drop = async (files) => { const dt = new DataTransfer(); files.forEach((f) => dt.items.add(f)); for (const t of ['dragenter', 'dragover', 'drop']) { const e = new DragEvent(t, { bubbles: true, cancelable: true, dataTransfer: dt }); if (!e.dataTransfer) Object.defineProperty(e, 'dataTransfer', { value: dt }); document.body.dispatchEvent(e); if (t === 'dragover') await sleep(120), log('Ablagefläche sichtbar: ' + !!$('.drop-over')) } }
let bad = 0
const check = (ok, what) => { if (!ok) bad++; log((ok ? 'OK     ' : 'FEHLER ') + what) }
const step = async (name, f) => { try { await f() } catch (e) { bad++; await log('FEHLER ' + name + ': ' + (e?.message ?? e) + ' | Ansicht: ' + title() + ' | Hinweise: ' + toast()) } }
const badge = (label) => +($$('aside nav button').find((x) => x.querySelector('span').textContent === label)?.querySelector('b')?.textContent ?? 0)
window.addEventListener('error', (e) => e.message !== 'absichtlich' && log('FEHLER im Fenster: ' + e.message))
window.addEventListener('unhandledrejection', (e) => log('FEHLER unbehandelt: ' + (e.reason?.message ?? e.reason)))
const end = async () => { await log(bad ? `ENDE mit ${bad} Fehlern` : 'ENDE ohne Fehler'); await sleep(200); await inv('view_ready') }
