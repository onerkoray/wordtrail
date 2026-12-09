// wordtrail explorer. No server: data/meta.json describes the build and
// data/t/NNNN.json holds precomputed trails, one shard per lookup
// (see crates/wordtrail-store/src/export.rs). State lives in the URL hash:
// #q=en:coffee or #q=en:night|fr:nuit.

import { simplify, shard } from './lookup.js';

const $ = (id) => document.getElementById(id);
const fmt = new Intl.NumberFormat('en');

/** Builds an element; text is always inserted as text. */
function h(tag, attrs = {}, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v == null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k === 'style') el.setAttribute('style', v);
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const kid of kids.flat()) if (kid != null && kid !== false) el.append(kid instanceof Node ? kid : String(kid));
  return el;
}
const put = (el, ...kids) => el.replaceChildren(...kids.flat().filter((k) => k != null && k !== false));

const S = { meta: null, cache: new Map() };
const GROUP = {
  inherited: 'inherited', root: 'root',
  borrowed: 'borrowing', learned_borrowing: 'borrowing', semi_learned_borrowing: 'borrowing', orthographic_borrowing: 'borrowing',
  unadapted_borrowing: 'borrowing', calque: 'borrowing', partial_calque: 'borrowing', semantic_loan: 'borrowing', phono_semantic_matching: 'borrowing',
};
const VERB = {
  inherited: 'inherited from', borrowed: 'borrowed from', learned_borrowing: 'learned borrowing', semi_learned_borrowing: 'semi-learned',
  orthographic_borrowing: 'spelling borrowed', unadapted_borrowing: 'unadapted loan', calque: 'calque of', partial_calque: 'partial calque',
  semantic_loan: 'sense from', phono_semantic_matching: 'matched to', derived: 'from', component: 'part', blend: 'blend of',
  clipping: 'clipped from', back_formation: 'back-formed', abbreviation: 'abbreviation', root: 'root',
};
const langName = (code) => S.meta.names[code] || code;
const display = (lang, form) => (!form ? '(term not given)' : lang.endsWith('-pro') && !form.startsWith('*') ? `*${form}` : form);
function page(lang, form) {
  const l = langName(lang).replace(/ /g, '_');
  const f = form.replace(/^\*/, '').replace(/ /g, '_');
  return lang.endsWith('-pro') ? `https://en.wiktionary.org/wiki/Reconstruction:${l}/${f}` : `https://en.wiktionary.org/wiki/${encodeURIComponent(f)}#${l}`;
}

async function loadShard(n) {
  if (!S.cache.has(n)) {
    S.cache.set(n, fetch(`data/t/${String(n).padStart(4, '0')}.json`).then((r) => {
      if (!r.ok) throw new Error(`shard ${n}: HTTP ${r.status}`);
      return r.json();
    }));
  }
  return S.cache.get(n);
}

/** Every exported term of `lang` whose simplified form is `word`'s. */
async function lookup(lang, word) {
  const q = simplify(word);
  if (!q) return [];
  const sh = await loadShard(shard(lang, q, S.meta.shards));
  const out = [];
  for (const [k, v] of Object.entries(sh.t)) {
    const i = k.indexOf(':');
    if (k.slice(0, i) === lang && simplify(k.slice(i + 1)) === q) out.push({ key: k, form: k.slice(i + 1), shard: sh, trail: v });
  }
  // An exact spelling first.
  out.sort((a, b) => (b.form === word.trim()) - (a.form === word.trim()) || a.form.localeCompare(b.form));
  return out;
}

/** The trail as {root, nodes, up: Map(child -> [[parent, kind, inferred]])}. */
function decode(hit) {
  const [root, flat, cut] = hit.trail;
  const up = new Map();
  for (let i = 0; i < flat.length; i += 4) {
    const [c, p, k, inf] = flat.slice(i, i + 4);
    if (!up.has(c)) up.set(c, []);
    up.get(c).push([p, S.meta.kinds[k], inf === 1]);
  }
  return { root, nodes: hit.shard.n, up, cut: cut === 1 };
}

function renderTree(t) {
  const seen = new Set([t.root]);
  const list = (id) => {
    const kids = t.up.get(id) || [];
    if (!kids.length) return null;
    return h('ul', {}, kids.map(([p, kind, inf]) => {
      const [lang, form, entry] = t.nodes[p];
      const again = seen.has(p);
      seen.add(p);
      return h('li', {},
        h('div', { class: 'step' },
          h('span', { class: `rel ${GROUP[kind] || 'other'}${inf ? ' inferred' : ''}`, title: inf ? 'Linked from the order of the etymology prose' : 'Stated by a template' }, VERB[kind] || kind),
          h('span', { class: 'what' }, h('span', { class: 'lang' }, langName(lang)),
            entry ? h('a', { href: page(lang, form), rel: 'noopener' }, display(lang, form)) : h('b', {}, display(lang, form)),
            again ? h('span', { class: 'again' }, 'shown above') : null)),
        again ? null : list(p));
    }));
  };
  const tree = list(t.root);
  return tree ? h('div', { class: 'trail' }, tree) : h('p', { class: 'empty' }, 'No recorded etymology.');
}

/** Distance from the root to every ancestor. */
function depths(t) {
  const d = new Map([[t.root, 0]]);
  const queue = [t.root];
  while (queue.length) {
    const n = queue.shift();
    for (const [p] of t.up.get(n) || []) if (!d.has(p)) { d.set(p, d.get(n) + 1); queue.push(p); }
  }
  return d;
}

function header(hit, lang) {
  const t = decode(hit);
  const langs = new Set(t.nodes.length ? [...depths(t).keys()].map((i) => t.nodes[i][0]) : []);
  return [
    h('h1', { class: 'word' }, hit.form, h('small', {}, langName(lang))),
    h('p', { class: 'summary' }, `${fmt.format(depths(t).size - 1)} ancestors and parts across ${fmt.format(Math.max(langs.size - 1, 0))} other languages`),
  ];
}

async function show(q) {
  const box = $('result');
  const [a, b] = q.split('|');
  const parse = (s) => { const i = s.indexOf(':'); return i > 0 ? [s.slice(0, i), s.slice(i + 1)] : [$('lang').value, s]; };
  const [la, wa] = parse(a);
  $('lang').value = la; $('word').value = wa;
  if (b) { const [lb, wb] = parse(b); $('lang2').value = lb; $('word2').value = wb; $('cmp').open = true; }
  put(box, h('p', { class: 'empty' }, 'Looking…'));
  let hits;
  try { hits = await lookup(la, wa); } catch (e) { put(box, h('p', { class: 'empty' }, `Could not load the data: ${e.message}`)); return; }
  if (!hits.length) {
    put(box, h('p', { class: 'empty' }, `No etymology for “${wa}” in ${langName(la)} in this build. Spelling must match Wiktionary's page title (diacritics may be left out).`));
    return;
  }
  const first = hits[0];
  const choices = hits.length > 1 ? h('div', { class: 'pick' }, 'Also: ', hits.slice(1, 8).map((x) => h('button', { type: 'button', onclick: () => go(`${la}:${x.form}${b ? `|${b}` : ''}`) }, x.form))) : null;
  if (!b) {
    const t = decode(first);
    put(box, header(first, la), choices, renderTree(t), t.cut ? h('p', { class: 'cut' }, `Cut at ${S.meta.max_steps} steps; the database has the rest.`) : null);
    return;
  }
  const [lb, wb] = parse(b);
  const other = (await lookup(lb, wb))[0];
  if (!other) { put(box, header(first, la), h('p', { class: 'empty' }, `No etymology for “${wb}” in ${langName(lb)}.`), renderTree(decode(first))); return; }
  const ta = decode(first), tb = decode(other);
  const da = depths(ta), db = depths(tb);
  const byKey = new Map();
  for (const [i, d] of db) { const [l, f] = tb.nodes[i]; byKey.set(`${l}:${f}`, d); }
  let best = null;
  for (const [i, d] of da) {
    const [l, f] = ta.nodes[i];
    const e = byKey.get(`${l}:${f}`);
    if (e != null && f && (!best || d + e < best.sum)) best = { l, f, x: d, y: e, sum: d + e };
  }
  put(box,
    best ? h('div', { class: 'common' }, h('span', {}, 'Nearest shared ancestor: '), h('b', {}, `${langName(best.l)} ${display(best.l, best.f)}`),
      h('span', {}, ` — ${best.x} step${best.x === 1 ? '' : 's'} from ${first.form}, ${best.y} from ${other.form}`))
      : h('div', { class: 'common' }, h('span', {}, `No shared ancestor recorded within ${S.meta.max_depth} steps.`)),
    h('div', { class: 'pair' },
      h('div', {}, h('h3', {}, `${first.form} · ${langName(la)}`), renderTree(ta)),
      h('div', {}, h('h3', {}, `${other.form} · ${langName(lb)}`), renderTree(tb))));
}

function go(q) {
  location.hash = `q=${encodeURIComponent(q)}`;
}

function renderSide() {
  const m = S.meta;
  const top = m.flows.slice(0, 24);
  const max = top[0] ? top[0].edges : 1;
  put($('flows'), top.map((f) => h('li', {}, h('span', {}, `${f.into_name} ← ${f.from_name}`), h('b', {}, fmt.format(f.edges)), h('i', { style: `width:${(100 * f.edges / max).toFixed(1)}%` }))));
  put($('coverage'), h('tbody', {}, m.coverage.map((c) => h('tr', {}, h('td', {}, c.name), h('td', { class: 'n' }, fmt.format(c.entries)), h('td', { class: 'n' }, `${(100 * c.with_etymology / Math.max(c.entries, 1)).toFixed(0)}%`)))));
}

async function main() {
  try {
    S.meta = await fetch('data/meta.json').then((r) => { if (!r.ok) throw new Error(`HTTP ${r.status}`); return r.json(); });
  } catch (e) {
    put($('result'), h('p', { class: 'empty' }, `The data could not be loaded: ${e.message}`));
    return;
  }
  const src = S.meta.source.source || '';
  const day = (src.match(/\d{4}-\d{2}-\d{2}/) || [''])[0];
  $('source').textContent = `Wiktionary dump ${day} · ${fmt.format(S.meta.terms)} words`;
  $('source').title = src;
  const opts = () => [...S.meta.languages].sort((x, y) => langName(x).localeCompare(langName(y))).map((c) => h('option', { value: c }, langName(c)));
  put($('lang'), opts()); put($('lang2'), opts());
  $('lang').value = 'en'; $('lang2').value = 'de';
  renderSide();
  $('ask').addEventListener('submit', (e) => {
    e.preventDefault();
    const a = `${$('lang').value}:${$('word').value.trim()}`;
    const b = $('cmp').open && $('word2').value.trim() ? `|${$('lang2').value}:${$('word2').value.trim()}` : '';
    if ($('word').value.trim()) go(a + b);
  });
  for (const b of document.querySelectorAll('.examples button')) b.addEventListener('click', () => go(b.dataset.q));
  const fromHash = () => {
    const q = new URLSearchParams(location.hash.slice(1)).get('q');
    if (q) show(q);
  };
  window.addEventListener('hashchange', fromHash);
  fromHash();
}

$('theme').addEventListener('click', () => {
  const th = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
  document.documentElement.dataset.theme = th;
  try { localStorage.setItem('wordtrail-theme', th); } catch { /* storage unavailable */ }
});

main();
