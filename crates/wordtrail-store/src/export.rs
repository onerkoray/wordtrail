//! Static export for the browser explorer.
//!
//! The explorer has no server: it fetches one small JSON shard per lookup.
//! For every lemma with a recorded etymology in the chosen languages, the
//! exporter precomputes its trail (ancestors, breadth-first, shortcuts
//! pruned) and writes it into shard `shard(lang, simplify(form))`. A shard
//! holds one node table shared by its trails, and the trails:
//!
//! ```json
//! {"n": [["en","coffee",1], ["nl","koffie",1], …],
//!  "t": {"en:coffee": [0, [0,1,1,0, 1,2,1,0, …]], "en:tea": [7, […], 1]}}
//! ```
//!
//! `n` lists nodes as `[lang, form, has_entry]`. A trail is `[term, steps]`
//! or `[term, steps, 1]` when it was cut short; `steps` is a flat list of
//! `child, parent, kind, inferred` quadruples, `child` and `parent` indexing
//! `n` and `kind` indexing `meta.kinds`. `meta.json` describes the build:
//! relation kinds, languages and their names, the source dump, coverage and
//! the largest borrowing flows.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::params;
use serde::Serialize;
use wordtrail_core::{Kind, shard, simplify};

use crate::Store;

/// Settings for [`Store::export_web`].
pub struct ExportSettings<'a> {
    pub languages: &'a [String],
    pub shards: u32,
    pub max_depth: u32,
    pub max_steps: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ExportReport {
    pub terms: usize,
    pub shards: u32,
    pub bytes: u64,
    pub truncated: usize,
}

impl Store {
    /// Writes the explorer's data into `out` (`meta.json` and `t/NNNN.json`).
    pub fn export_web(&self, out: &Path, settings: &ExportSettings) -> Result<ExportReport> {
        let ancestry: Vec<String> =
            Kind::ALL.into_iter().filter(|k| k.is_ancestry()).map(|k| format!("'{}'", k.as_str())).collect();
        let kinds: Vec<Kind> = Kind::ALL.to_vec();

        // Ancestry edges in memory: child → [(parent, kind index, inferred)].
        let mut up: HashMap<i64, Vec<(i64, u8, bool)>> = HashMap::new();
        {
            let sql = format!("SELECT child, parent, kind, inferred FROM edges WHERE kind IN ({})", ancestry.join(","));
            let mut s = self.db.prepare(&sql)?;
            let mut rows = s.query([])?;
            while let Some(r) = rows.next()? {
                let kind: String = r.get(2)?;
                let k = kinds.iter().position(|x| x.as_str() == kind).unwrap_or(0) as u8;
                up.entry(r.get(0)?).or_default().push((r.get(1)?, k, r.get(3)?));
            }
        }
        for v in up.values_mut() {
            v.sort_by_key(|(p, k, _)| (*k, *p));
        }

        // Starting terms: lemmas with an etymology in the chosen languages.
        let mut starts: Vec<(u32, i64, String, String)> = Vec::new();
        {
            let langs: BTreeSet<&str> = settings.languages.iter().map(String::as_str).collect();
            let mut s = self.db.prepare("SELECT id, lang, form FROM terms WHERE is_lemma = 1")?;
            let mut rows = s.query([])?;
            while let Some(r) = rows.next()? {
                let (id, lang, form): (i64, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
                if langs.contains(lang.as_str()) && up.contains_key(&id) {
                    starts.push((shard(&lang, &simplify(&form), settings.shards), id, lang, form));
                }
            }
        }
        starts.sort();

        let mut node_cache: HashMap<i64, (String, String, u8)> = HashMap::new();
        let mut node_stmt = self.db.prepare("SELECT lang, form, has_entry FROM terms WHERE id = ?1")?;
        let mut node = |id: i64| -> Result<(String, String, u8)> {
            if let Some(n) = node_cache.get(&id) {
                return Ok(n.clone());
            }
            let n: (String, String, u8) =
                node_stmt.query_row(params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            if node_cache.len() > 2_000_000 {
                node_cache.clear();
            }
            node_cache.insert(id, n.clone());
            Ok(n)
        };

        let dir = out.join("t");
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let mut report = ExportReport { shards: settings.shards, ..ExportReport::default() };
        let mut i = 0;
        for sh in 0..settings.shards {
            let mut shard_map: BTreeMap<String, serde_json::Value> = BTreeMap::new();
            let mut table: Vec<(String, String, u8)> = Vec::new();
            let mut table_index: HashMap<i64, usize> = HashMap::new();
            while i < starts.len() && starts[i].0 == sh {
                let (_, id, lang, form) = &starts[i];
                i += 1;
                // Breadth-first over ancestry, as Store::ancestors does.
                let mut order: Vec<i64> = vec![*id];
                let mut index: HashMap<i64, usize> = HashMap::from([(*id, 0)]);
                let mut steps: Vec<(usize, usize, u8, bool)> = Vec::new();
                let mut queue = VecDeque::from([(*id, 0u32)]);
                let mut more = false;
                while let Some((n, depth)) = queue.pop_front() {
                    if depth >= settings.max_depth {
                        continue;
                    }
                    for (p, k, inf) in up.get(&n).into_iter().flatten() {
                        if steps.len() >= settings.max_steps {
                            more = true;
                            break;
                        }
                        let pi = *index.entry(*p).or_insert_with(|| {
                            order.push(*p);
                            queue.push_back((*p, depth + 1));
                            order.len() - 1
                        });
                        steps.push((index[&n], pi, *k, *inf));
                    }
                }
                prune(&mut steps);
                if more {
                    report.truncated += 1;
                }
                // Map trail-local node indices to the shard's node table.
                let mut global = Vec::with_capacity(order.len());
                for n in &order {
                    let g = match table_index.get(n) {
                        Some(g) => *g,
                        None => {
                            table.push(node(*n)?);
                            table_index.insert(*n, table.len() - 1);
                            table.len() - 1
                        }
                    };
                    global.push(g);
                }
                let flat: Vec<usize> = steps
                    .iter()
                    .flat_map(|(c, p, k, inf)| [global[*c], global[*p], *k as usize, usize::from(*inf)])
                    .collect();
                let mut trail = vec![serde_json::json!(global[0]), serde_json::json!(flat)];
                if more {
                    trail.push(serde_json::json!(1));
                }
                shard_map.insert(format!("{lang}:{form}"), serde_json::Value::Array(trail));
                report.terms += 1;
            }
            let path = dir.join(format!("{sh:04}.json"));
            let text = serde_json::to_string(&serde_json::json!({ "n": table, "t": shard_map }))?;
            report.bytes += text.len() as u64;
            std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        }

        // meta.json
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        {
            let mut s = self.db.prepare("SELECT code, name FROM languages")?;
            let rows = s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (c, n) = row?;
                names.insert(c, n);
            }
        }
        let wanted: HashSet<&str> = settings.languages.iter().map(String::as_str).collect();
        let coverage: Vec<_> =
            self.coverage(10_000)?.into_iter().filter(|c| wanted.contains(c.lang.as_str())).collect();
        let meta = serde_json::json!({
            "format": 1,
            "kinds": kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>(),
            "shards": settings.shards,
            "max_depth": settings.max_depth,
            "max_steps": settings.max_steps,
            "languages": settings.languages,
            "names": names,
            "terms": report.terms,
            "source": self.meta()?,
            "coverage": coverage,
            "flows": self.flows(None, None, 60)?,
        });
        let mut f = std::fs::File::create(out.join("meta.json"))?;
        f.write_all(serde_json::to_string(&meta)?.as_bytes())?;
        Ok(report)
    }
}

/// Drops inferred steps whose parent the trail already reaches from the
/// child through other steps (the same rule as `Store::ancestors`).
fn prune(steps: &mut Vec<(usize, usize, u8, bool)>) {
    let reaches = |steps: &[(usize, usize, u8, bool)], skip: usize, from: usize, to: usize| {
        let mut seen = HashSet::from([from]);
        let mut stack = vec![from];
        while let Some(n) = stack.pop() {
            for (i, s) in steps.iter().enumerate() {
                if i != skip && s.0 == n && seen.insert(s.1) {
                    if s.1 == to {
                        return true;
                    }
                    stack.push(s.1);
                }
            }
        }
        false
    };
    let mut i = 0;
    while i < steps.len() {
        let s = steps[i];
        if s.3 && reaches(steps, i, s.0, s.1) {
            steps.remove(i);
        } else {
            i += 1;
        }
    }
}
