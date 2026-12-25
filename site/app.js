const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const ruhig = matchMedia('(prefers-reduced-motion: reduce)');
const sichtbar = (el, los, threshold = 0.35) => {
  const o = new IntersectionObserver((e) => { if (e.some((x) => x.isIntersecting)) { o.disconnect(); los(); } }, { threshold });
  o.observe(el);
};

// Einstieg: Beleg wird gelesen
const buehne = $('#buehne');
const spielen = () => { buehne.classList.remove('spielt'); void buehne.offsetWidth; buehne.classList.add('spielt'); };
if (!ruhig.matches) {
  const b = $('#nochmal');
  b.hidden = false;
  b.addEventListener('click', spielen);
  const bild = $$('.fenster > img', buehne).find((i) => i.offsetWidth);
  const los = () => sichtbar(buehne, spielen, 0.25);
  if (!bild || bild.complete) los(); else bild.addEventListener('load', los, { once: true });
}

// Rundgang: auf breiten Fenstern bleibt das Bild stehen und wechselt mit dem Text
const spur = $('.spur');
const breit = matchMedia('(min-width: 901px) and (min-height: 600px)');
const klebt = $('.klebt');
const artikel = $$('.schritte article');
const fenster = document.createElement('div');
fenster.className = 'fenster';
artikel.forEach((a, i) => {
  const lage = $('.bild', a).cloneNode(true);
  lage.className = 'lage' + (i ? '' : ' an');
  fenster.append(lage);
});
fenster.append(Object.assign(document.createElement('i'), { className: 'ampel' }));
klebt.append(fenster);
const zeigen = (n) => { artikel.forEach((a, i) => a.classList.toggle('an', i === n)); $$('.lage', fenster).forEach((l, i) => l.classList.toggle('an', i === n)); };
zeigen(0);
const mitte = new IntersectionObserver((e) => e.forEach((x) => { if (x.isIntersecting) zeigen(artikel.indexOf(x.target)); }), { rootMargin: '-49% 0px -49% 0px' });
artikel.forEach((a) => mitte.observe(a));
const einrichten = () => spur.classList.toggle('geführt', breit.matches);
breit.addEventListener('change', einrichten);
einrichten();

// E-Rechnung: Termin nach Umsatz
const saetze = {
  2028: ['1. Januar 2028', 'Bis Ende 2027 darfst du Firmen in Deutschland noch Papier schicken, mit ihrem Einverständnis auch ein normales PDF.'],
  2027: ['1. Januar 2027', 'Papier und normales PDF gehen an Firmen in Deutschland dann nicht mehr. Es zählt der Gesamtumsatz des Vorjahres.'],
};
$$('input[name=umsatz]').forEach((i) => i.addEventListener('change', () => {
  const d = $('#er-datum');
  [d.textContent, $('#er-satz').textContent] = saetze[i.value];
  d.classList.remove('wechsel'); void d.offsetWidth; d.classList.add('wechsel');
}));

// Reiter mit Pfeiltasten
const reiter = $$('[role=tab]');
const waehlen = (r, fokus) => {
  reiter.forEach((x) => {
    const an = x === r;
    x.setAttribute('aria-selected', an); x.tabIndex = an ? 0 : -1;
    const t = document.getElementById(x.getAttribute('aria-controls'));
    t.hidden = !an; t.classList.toggle('neu', an);
  });
  if (fokus) r.focus();
};
reiter.forEach((r, i) => {
  r.addEventListener('click', () => waehlen(r));
  r.addEventListener('keydown', (e) => {
    const n = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: reiter.length - 1 }[e.key];
    if (n === undefined) return;
    e.preventDefault(); waehlen(reiter[(n + reiter.length) % reiter.length], true);
  });
});

if (!ruhig.matches) sichtbar($('.weg'), () => $('.weg').classList.add('los'), 0.5);

// Rückmeldung
const form = $('#formular');
const status = $('#status');
fetch('/api/rueckmeldung').then((a) => a.json()).then((j) => { $('#rueckmeldung').hidden = !j.bereit; }).catch(() => {});
form.addEventListener('submit', async (e) => {
  e.preventDefault();
  const f = new FormData(form);
  const text = f.get('text').trim();
  const kontakt = f.get('kontakt').trim();
  if (!text) { status.textContent = 'Bitte schreib noch kurz, worum es geht.'; form.text.focus(); return; }
  if (kontakt && !form.kontakt.checkValidity()) { status.textContent = 'Die E-Mail-Adresse ist nicht vollständig.'; form.kontakt.focus(); return; }
  const b = $('button[type=submit]', form);
  b.disabled = true; status.textContent = 'Wird gesendet.';
  try {
    const a = await fetch('/api/rueckmeldung', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ art: f.get('art'), text, kontakt }) });
    const j = await a.json();
    if (!a.ok) throw new Error(j.fehler);
    form.reset();
    status.textContent = `Danke, ist angekommen. Deine Nummer: ${j.nummer}`;
  } catch (err) {
    status.textContent = err instanceof TypeError || !err.message ? 'Das hat nicht geklappt. Deine Nachricht steht noch im Feld, versuch es bitte gleich noch einmal.' : err.message;
  }
  b.disabled = false;
});
