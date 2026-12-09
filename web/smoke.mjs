// Smoke test of the exported data and the page's lookup keys:
// node web/smoke.mjs [word lang] (after `wordtrail export-web --out web/data`).
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { simplify, shard } from "./lookup.js";

const read = async (p) => JSON.parse(await readFile(new URL(p, import.meta.url), "utf8"));
const meta = await read("./data/meta.json");
assert.equal(meta.format, 1);
assert.ok(meta.terms > 0 && meta.shards > 0 && meta.kinds.includes("inherited"));

// The Rust test vector (wordtrail-core term.rs).
assert.equal(shard("en", "coffee", 512), 0x506cca7c % 512);
assert.equal(simplify("*krēǭ"), "kreo");
assert.equal(simplify("كِتَاب"), "كتاب");

const [lang, word] = [process.argv[2] || "en", process.argv[3] || "crow"];
const sh = await read(`./data/t/${String(shard(lang, simplify(word), meta.shards)).padStart(4, "0")}.json`);
const trail = sh.t[`${lang}:${word}`];
assert.ok(trail, `${lang}:${word} is in its shard`);
assert.deepEqual(sh.n[trail[0]].slice(0, 2), [lang, word]);
assert.ok(trail[1].length >= 4 && trail[1].length % 4 === 0);
for (let i = 0; i < trail[1].length; i += 4) {
  assert.ok(sh.n[trail[1][i]] && sh.n[trail[1][i + 1]] && meta.kinds[trail[1][i + 2]]);
}
console.log(`wordtrail export: ${meta.terms} trails in ${meta.shards} shards; ${lang}:${word} has ${trail[1].length / 4} steps`);
