// Prüft die Annahme der Rückmeldungen gegen eine Datenbank im Arbeitsspeicher.
// Aufruf: node pruefung.mjs [Protokoll der App-Prüfung „rueckmeldung“], dann gehen auch die echten Berichte der App hindurch.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { onRequestGet, onRequestOptions, onRequestPost } from './functions/api/rueckmeldung.js';

const db = new DatabaseSync(':memory:');
db.exec(readFileSync(new URL('./schema.sql', import.meta.url), 'utf8'));
const DB = { prepare: (sql) => { const s = db.prepare(sql); const mit = (...w) => ({ bind: mit, run: async () => s.run(...w), first: async (f) => s.get(...w)?.[f] }); return mit(); } };
const URL_ = 'https://buchhaltungspro.pages.dev/api/rueckmeldung', SEITE = 'https://buchhaltungspro.pages.dev', MAC = 'tauri://localhost';
const post = async (d, origin = MAC, env = { DB }) => { const r = await onRequestPost({ request: new Request(URL_, { method: 'POST', headers: { origin }, body: typeof d === 'string' ? d : JSON.stringify(d) }), env }); return { status: r.status, cors: r.headers.get('access-control-allow-origin'), ...(await r.json()) }; };
const anzahl = () => db.prepare('SELECT COUNT(*) AS n FROM rueckmeldungen').get().n;
const technik = { version: '0.1.0', system: 'macos', system_version: '27.3', prozessor: 'aarch64', datenbank: 4, ansicht: 'inbox', offene_belege: '1-9', fehler: { name: 'TypeError', place: 'index-Ab_1.js:12:345' }, verlauf: [{ schritt: 'doc.confirm', ok: false }] };
const app = (mehr = {}) => ({ schema: 1, id: crypto.randomUUID(), art: 'fehler', text: 'Es klemmt', kontakt: '', technik, ...mehr });

const erste = app();
let a = await post(erste); assert.deepEqual([a.status, a.id, a.cors], [201, erste.id, MAC]);
await post(erste); assert.equal(anzahl(), 1, 'Wiederholung legt nichts doppelt an');
assert.equal((await post(app(), 'http://tauri.localhost')).status, 201, 'Windows');
assert.equal((await post(app({ art: 'absturz', text: '', technik: { ...technik, fehler: { name: 'Absturz', place: 'core/src/db.rs:120' } } }))).status, 201);
assert.equal((await post(app({ art: 'idee', technik: null }))).status, 201);
assert.equal((await post({ art: 'idee', text: 'Hallo', kontakt: '' }, SEITE)).status, 201, 'Formular der Webseite');

const vorher = anzahl();
for (const [was, d] of Object.entries({
  'ohne Text': app({ text: ' ' }), 'zu lang': app({ text: 'x'.repeat(2001) }), 'fremdes Feld': { ...app(), firma: 'X' }, 'falsche Nummer': app({ id: '1' }), 'falsche E-Mail': app({ kontakt: 'a@' }),
  'fremde Technikangabe': app({ technik: { ...technik, iban: 'DE00' } }), 'Text statt Stelle': app({ technik: { ...technik, fehler: { name: 'TypeError', place: 'Rechnung an Meier' } } }),
  'Text im Namen': app({ technik: { ...technik, fehler: { name: 'Betrag 100', place: '' } } }), 'Inhalt im Verlauf': app({ technik: { ...technik, verlauf: [{ schritt: 'Firma Meier', ok: true }] } }),
  'genaue Zahl': app({ technik: { ...technik, offene_belege: '17' } }), 'langer Verlauf': app({ technik: { ...technik, verlauf: Array(13).fill({ schritt: 'counts', ok: true }) } }), 'leer': null, 'kaputt': '{',
})) assert.equal((await post(d)).status, 400, was);
assert.equal((await post('x'.repeat(17000))).status, 413);
a = await post(app(), 'https://example.org'); assert.deepEqual([a.status, a.cors], [403, null]);
assert.equal((await post(app(), MAC, {})).status, 503, 'ohne Datenbank');
assert.equal(anzahl(), vorher, 'Abgelehntes wird nicht gespeichert');

const vorab = async (origin) => (await onRequestOptions({ request: new Request(URL_, { method: 'OPTIONS', headers: { origin } }) })).status;
assert.deepEqual([await vorab(MAC), await vorab('https://example.org')], [204, 403]);
assert.deepEqual(await (await onRequestGet({ env: {} })).json(), { bereit: false });
db.exec("UPDATE rueckmeldungen SET angelegt = datetime('now', '-181 days')");
await onRequestGet({ env: { DB } }); assert.equal(anzahl(), 0, 'nach 180 Tagen gelöscht');

if (process.argv[2]) {
  const l = readFileSync(process.argv[2], 'utf8').split('\n').filter((z) => z.startsWith('BERICHT ')).map((z) => JSON.parse(z.slice(8)));
  assert.ok(l.length > 0, 'keine Berichte im Protokoll');
  for (const r of l) assert.equal((await post(r)).status, 201, JSON.stringify(r));
  console.log(`${l.length} echte Berichte der App angenommen`);
}
for (let i = anzahl(); i < 200; i++) await post(app());
assert.equal((await post(app())).status, 429, 'Tagesgrenze');
console.log('ANNAHME OK');
