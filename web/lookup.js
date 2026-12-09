// Lookup keys shared by the page and its smoke test. Must match
// wordtrail_core::term::simplify and wordtrail_core::term::shard.
const MARKS = new RegExp(`[${[[0x300, 0x36f], [0x591, 0x5c7], [0x64b, 0x65f], [0x670, 0x670], [0x640, 0x640]]
  .map(([a, b]) => `${String.fromCodePoint(a)}-${String.fromCodePoint(b)}`).join('')}]`, 'gu');
export function simplify(form) {
  let f = form.replace(/<[^>]*>/g, '').replace(/[[\]]/g, '').trim();
  if (/^\*?(-|\?|—)?$/.test(f)) return '';
  if (f.startsWith('*')) f = f.slice(1);
  f = f.normalize('NFD').replace(MARKS, '');
  f = Array.from(f).map((c) => c.toLowerCase()).join('');
  return f.normalize('NFC');
}
export function shard(lang, simplified, shards) {
  let hsh = 0x811c9dc5;
  for (const b of new TextEncoder().encode(`${lang}:${simplified}`)) {
    hsh ^= b;
    hsh = Math.imul(hsh, 0x01000193) >>> 0;
  }
  return hsh % shards;
}

