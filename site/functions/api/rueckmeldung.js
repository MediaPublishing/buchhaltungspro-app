// Nimmt Rückmeldungen von der Webseite und aus der App an. Gespeichert wird nur, was hier geprüft ist, keine IP-Adresse.
const APP = ['tauri://localhost', 'http://tauri.localhost', 'https://tauri.localhost'];
const KOPF = { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store', 'x-content-type-options': 'nosniff', vary: 'Origin' };
const cors = (herkunft) => (APP.includes(herkunft) ? { 'access-control-allow-origin': herkunft, 'access-control-allow-methods': 'POST', 'access-control-allow-headers': 'content-type', 'access-control-max-age': '600' } : {});
const aufraeumen = (db) => db.prepare("DELETE FROM rueckmeldungen WHERE angelegt < datetime('now', '-180 days')").run();

const passt = (v, muster) => typeof v === 'string' && muster.test(v);
/** Genau diese Felder, keins mehr und keins weniger */
const felder = (o, namen) => !!o && typeof o === 'object' && !Array.isArray(o) && Object.keys(o).length === namen.length && namen.every((n) => Object.hasOwn(o, n));
const ANSICHTEN = ['home', 'inbox', 'tasks', 'bank', 'pay', 'docs', 'doc', 'invoices', 'invoice', 'recurring', 'contacts', 'journal', 'reports', 'cash', 'plan', 'closing', 'export', 'assets', 'audit', 'settings', 'start'];

/** Technische Angaben der App: eine feste Liste, damit nie ein Name, Betrag oder Meldungstext hineinrutscht */
const technikOk = (t) =>
  felder(t, ['version', 'system', 'system_version', 'prozessor', 'datenbank', 'ansicht', 'offene_belege', 'fehler', 'verlauf']) &&
  passt(t.version, /^\d{1,3}\.\d{1,3}\.\d{1,3}$/) && ['macos', 'windows'].includes(t.system) && passt(t.system_version, /^(\d{1,4}(\.\d{1,6}){0,3})?$/) &&
  ['aarch64', 'x86_64'].includes(t.prozessor) && Number.isInteger(t.datenbank) && t.datenbank > 0 && t.datenbank < 1000 &&
  ANSICHTEN.includes(t.ansicht) && ['0', '1-9', '10-99', '100-999', '1000+'].includes(t.offene_belege) &&
  felder(t.fehler, ['name', 'place']) && passt(t.fehler.name, /^[A-Za-z]{0,40}$/) && passt(t.fehler.place, /^([\w./-]{1,120}(:\d{1,7}){1,2})?$/) &&
  Array.isArray(t.verlauf) && t.verlauf.length <= 12 && t.verlauf.every((s) => felder(s, ['schritt', 'ok']) && passt(s.schritt, /^[a-z]{1,20}(\.[a-z_]{1,20})?$/) && typeof s.ok === 'boolean');

export async function onRequestGet({ env }) {
  // Ohne angeschlossene Datenbank bleibt das Formular auf der Seite unsichtbar
  if (!env.DB) return new Response('{"bereit":false}', { headers: KOPF });
  await aufraeumen(env.DB);
  return new Response('{"bereit":true}', { headers: KOPF });
}

export async function onRequestOptions({ request }) {
  const h = cors(request.headers.get('origin'));
  return new Response(null, { status: Object.keys(h).length ? 204 : 403, headers: { vary: 'Origin', ...h } });
}

export async function onRequestPost({ request, env }) {
  const herkunft = request.headers.get('origin');
  const antwort = (status, body) => new Response(JSON.stringify(body), { status, headers: { ...KOPF, ...cors(herkunft) } });
  const app = APP.includes(herkunft);
  if (!app && herkunft !== new URL(request.url).origin) return antwort(403, { fehler: 'Bitte sende das Formular direkt von der Seite.' });
  if (!env.DB) return antwort(503, { fehler: 'Rückmeldungen sind gerade nicht möglich.' });
  const roh = await request.text();
  if (roh.length > 16384) return antwort(413, { fehler: 'Die Nachricht ist zu lang.' });
  let d;
  try { d = JSON.parse(roh); } catch { return antwort(400, { fehler: 'Die Nachricht ist unvollständig.' }); }

  const form = app
    ? felder(d, ['schema', 'id', 'art', 'text', 'kontakt', 'technik']) && d.schema === 1 && passt(d.id, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/) && ['fehler', 'idee', 'frage', 'absturz'].includes(d.art) && (d.technik === null || technikOk(d.technik))
    : felder(d, ['art', 'text', 'kontakt']) && ['idee', 'fehler', 'frage', 'code'].includes(d.art);
  // Nur ein Absturz darf ohne Text kommen
  if (!form || typeof d.text !== 'string' || (!d.text.trim() && d.art !== 'absturz') || d.text.length > 2000) return antwort(400, { fehler: 'Bitte prüfe deine Nachricht, höchstens 2.000 Zeichen.' });
  if (typeof d.kontakt !== 'string' || d.kontakt.length > 254 || (d.kontakt && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(d.kontakt))) return antwort(400, { fehler: 'Die E-Mail-Adresse ist nicht vollständig.' });

  await aufraeumen(env.DB);
  // Bremse gegen Massenversand, für alle zusammen und ohne einzelne Personen zu verfolgen
  const heute = await env.DB.prepare("SELECT COUNT(*) AS n FROM rueckmeldungen WHERE angelegt > datetime('now', '-1 day')").first('n');
  if (heute >= 200) return antwort(429, { fehler: 'Heute kamen sehr viele Nachrichten. Bitte versuch es morgen noch einmal.' });
  const id = app ? d.id : crypto.randomUUID();
  // Ein zweiter Versuch mit derselben Nummer legt nichts doppelt an
  await env.DB.prepare('INSERT OR IGNORE INTO rueckmeldungen(id, art, text, kontakt, technik) VALUES(?, ?, ?, ?, ?)').bind(id, d.art, d.text.trim(), d.kontakt, d.technik ? JSON.stringify(d.technik) : '').run();
  return antwort(201, { id, nummer: id.slice(0, 8) });
}
