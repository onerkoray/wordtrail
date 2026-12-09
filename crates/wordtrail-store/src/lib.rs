//! # wordtrail-store
//!
//! The etymology graph in a single SQLite file: building it from a
//! wiktextract JSON Lines dump, and the queries the CLI and the explorer
//! answer from it.
//!
//! ```text
//! terms(id, lang, key, form, has_entry,        one row per term identity;
//!       is_lemma)                              is_lemma: some entry is not an inflected form
//! edges(child, parent, kind, inferred,         one row per relation; `via` is
//!       sources, via)                          an entry whose etymology states it
//! languages(code, name, kind)                  Wiktionary's language codes
//! meta(key, value)                             provenance of the build
//! ```

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::BufRead;
use std::path::Path;

pub mod export;

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use wordtrail_core::{Entry, Kind, Term, edges_of, key};

/// Version of the database layout. Bumped on incompatible changes.
pub const SCHEMA_VERSION: u32 = 1;

const SCHEMA: &str = "
CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE languages(code TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL);
CREATE TABLE terms(
  id INTEGER PRIMARY KEY,
  lang TEXT NOT NULL,
  key TEXT NOT NULL,
  form TEXT NOT NULL,
  has_entry INTEGER NOT NULL DEFAULT 0,
  is_lemma INTEGER NOT NULL DEFAULT 0,
  UNIQUE(lang, key)
);
CREATE TABLE edges_raw(child INTEGER NOT NULL, parent INTEGER NOT NULL, kind TEXT NOT NULL, inferred INTEGER NOT NULL, via INTEGER NOT NULL);
";

/// Counts reported at the end of a build.
#[derive(Debug, Clone, Default, Serialize)]
pub struct BuildReport {
    pub lines: u64,
    pub entries: u64,
    pub entries_with_edges: u64,
    pub unparsable: u64,
    pub terms: i64,
    pub edges: i64,
    pub inferred_edges: i64,
}

/// Builds a new database from wiktextract entries.
pub struct Builder {
    pub(crate) db: Connection,
    ids: HashMap<(String, String), i64>,
    entry_terms: HashSet<i64>,
    lemma_terms: HashSet<i64>,
    entry_langs: BTreeMap<String, String>,
    report: BuildReport,
}

impl Builder {
    /// Creates `path` (which must not exist) and loads the language table
    /// (`code<TAB>name<TAB>kind` lines, `#` comments).
    pub fn create(path: &Path, languages_tsv: &str) -> Result<Builder> {
        if path.exists() {
            bail!("{} already exists", path.display());
        }
        let db = Connection::open(path).with_context(|| format!("creating {}", path.display()))?;
        db.execute_batch("PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF; PRAGMA temp_store=FILE;")?;
        db.execute_batch(SCHEMA)?;
        db.execute_batch("BEGIN")?;
        {
            let mut ins = db.prepare("INSERT OR IGNORE INTO languages(code, name, kind) VALUES (?1, ?2, ?3)")?;
            for line in languages_tsv.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
                let mut f = line.split('\t');
                if let (Some(c), Some(n), Some(k)) = (f.next(), f.next(), f.next()) {
                    ins.execute(params![c, n, k])?;
                }
            }
        }
        Ok(Builder {
            db,
            ids: HashMap::new(),
            entry_terms: HashSet::new(),
            lemma_terms: HashSet::new(),
            entry_langs: BTreeMap::new(),
            report: BuildReport::default(),
        })
    }

    fn term_id(&mut self, t: &Term) -> Result<i64> {
        let k = key(&t.lang, &t.form);
        if let Some(id) = self.ids.get(&(t.lang.clone(), k.clone())) {
            return Ok(*id);
        }
        self.db.execute("INSERT INTO terms(lang, key, form) VALUES (?1, ?2, ?3)", params![t.lang, k, t.form])?;
        let id = self.db.last_insert_rowid();
        self.ids.insert((t.lang.clone(), k), id);
        Ok(id)
    }

    /// Adds one parsed entry.
    pub fn add(&mut self, entry: &Entry) -> Result<()> {
        if entry.word.trim().is_empty() || entry.lang_code.trim().is_empty() {
            return Ok(());
        }
        self.report.entries += 1;
        let me = Term::new(&entry.lang_code, &entry.word);
        let id = self.term_id(&me)?;
        if self.entry_terms.insert(id) {
            // The entry's own page title is the best display form.
            self.db.execute("UPDATE terms SET form = ?1, has_entry = 1 WHERE id = ?2", params![me.form, id])?;
        }
        if entry.is_lemma() && self.lemma_terms.insert(id) {
            self.db.execute("UPDATE terms SET is_lemma = 1 WHERE id = ?1", [id])?;
        }
        if !entry.lang.is_empty() {
            self.entry_langs.entry(entry.lang_code.clone()).or_insert_with(|| entry.lang.clone());
        }
        let edges = edges_of(entry);
        if !edges.is_empty() {
            self.report.entries_with_edges += 1;
        }
        for e in edges {
            let c = self.term_id(&e.child)?;
            let p = self.term_id(&e.parent)?;
            self.db.execute(
                "INSERT INTO edges_raw(child, parent, kind, inferred, via) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![c, p, e.kind.as_str(), e.inferred, id],
            )?;
        }
        Ok(())
    }

    /// Reads JSON Lines, skipping lines that are not entries.
    pub fn add_jsonl(&mut self, reader: impl BufRead, mut progress: impl FnMut(u64)) -> Result<()> {
        for line in reader.lines() {
            let line = line?;
            self.report.lines += 1;
            if self.report.lines.is_multiple_of(200_000) {
                progress(self.report.lines);
            }
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Entry>(&line) {
                Ok(e) => self.add(&e)?,
                Err(_) => self.report.unparsable += 1,
            }
        }
        Ok(())
    }

    /// Merges duplicate edges, indexes, records provenance and closes.
    /// `meta` is copied into the `meta` table (source file, dump date…).
    pub fn finish(mut self, meta: &[(&str, &str)]) -> Result<BuildReport> {
        {
            let mut ins =
                self.db.prepare("INSERT OR IGNORE INTO languages(code, name, kind) VALUES (?1, ?2, 'entry')")?;
            for (code, name) in &self.entry_langs {
                ins.execute(params![code, name])?;
            }
        }
        self.db.execute_batch(
            "CREATE TABLE edges(
               child INTEGER NOT NULL, parent INTEGER NOT NULL, kind TEXT NOT NULL,
               inferred INTEGER NOT NULL, sources INTEGER NOT NULL, via INTEGER NOT NULL,
               PRIMARY KEY(child, parent, kind)) WITHOUT ROWID;
             -- An explicit statement wins; `via` is an entry that made the winning kind of statement.
             INSERT INTO edges
               SELECT child, parent, kind, MIN(inferred), COUNT(*),
                      COALESCE(MIN(CASE WHEN inferred = 0 THEN via END), MIN(via))
               FROM edges_raw GROUP BY child, parent, kind;
             DROP TABLE edges_raw;
             CREATE INDEX edges_parent ON edges(parent, kind);
             CREATE INDEX terms_lang ON terms(lang);",
        )?;
        let mut all: Vec<(String, String)> = meta.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        all.push(("schema_version".into(), SCHEMA_VERSION.to_string()));
        all.push(("wordtrail_version".into(), env!("CARGO_PKG_VERSION").into()));
        {
            let mut ins = self.db.prepare("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)")?;
            for (k, v) in &all {
                ins.execute(params![k, v])?;
            }
        }
        self.db.execute_batch("COMMIT; ANALYZE;")?;
        self.report.terms = self.db.query_row("SELECT COUNT(*) FROM terms", [], |r| r.get(0))?;
        self.report.edges = self.db.query_row("SELECT COUNT(*) FROM edges", [], |r| r.get(0))?;
        self.report.inferred_edges =
            self.db.query_row("SELECT COUNT(*) FROM edges WHERE inferred = 1", [], |r| r.get(0))?;
        self.db.execute_batch("VACUUM")?;
        Ok(self.report)
    }
}

/// A node in a query result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    pub id: i64,
    pub lang: String,
    pub lang_name: String,
    pub form: String,
    pub has_entry: bool,
}

/// One step of a trail: `child` ← `parent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    pub depth: u32,
    pub child: i64,
    pub parent: i64,
    pub kind: Kind,
    pub inferred: bool,
}

/// A trail: the nodes reached and the steps that reached them.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Trail {
    pub root: Option<i64>,
    pub nodes: BTreeMap<i64, Node>,
    pub steps: Vec<Step>,
}

/// Borrowing between two languages.
#[derive(Debug, Clone, Serialize)]
pub struct Flow {
    pub into: String,
    pub into_name: String,
    pub from: String,
    pub from_name: String,
    pub edges: i64,
}

/// Etymology coverage of one language.
#[derive(Debug, Clone, Serialize)]
pub struct Coverage {
    pub lang: String,
    pub name: String,
    /// Terms with a lemma entry (not only inflected-form entries).
    pub entries: i64,
    /// Of those, lemmas with at least one ancestry edge.
    pub with_etymology: i64,
}

/// An edge drawn for manual checking, with the page that states it.
#[derive(Debug, Clone, Serialize)]
pub struct SampledEdge {
    pub stratum: String,
    pub child: Node,
    pub kind: String,
    pub parent: Node,
    /// The entry whose etymology the edge was read from.
    pub via: Node,
    /// Its Wiktionary page, at the language's section.
    pub page: String,
}

/// The English Wiktionary URL of an entry, at its language section.
/// Reconstructed terms live under `Reconstruction:<Language>/<form>`.
pub fn wiktionary_url(n: &Node) -> String {
    let lang = n.lang_name.replace(' ', "_");
    let form = n.form.trim_start_matches('*').replace(' ', "_");
    if n.lang.ends_with("-pro") {
        format!("https://en.wiktionary.org/wiki/Reconstruction:{lang}/{form}")
    } else {
        format!("https://en.wiktionary.org/wiki/{form}#{lang}")
    }
}

/// A read-only handle on a built database.
pub struct Store {
    pub(crate) db: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .with_context(|| format!("opening {}", path.display()))?;
        let v: Option<String> =
            db.query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get(0)).optional()?;
        if v.as_deref() != Some(&SCHEMA_VERSION.to_string()) {
            bail!("{} is not a wordtrail database of schema {SCHEMA_VERSION}", path.display());
        }
        Ok(Store { db })
    }

    pub fn meta(&self) -> Result<BTreeMap<String, String>> {
        let mut s = self.db.prepare("SELECT key, value FROM meta")?;
        let rows = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The term `lang:form`, if the graph knows it.
    pub fn find(&self, lang: &str, form: &str) -> Result<Option<i64>> {
        Ok(self
            .db
            .query_row("SELECT id FROM terms WHERE lang = ?1 AND key = ?2", params![lang, key(lang, form)], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn node(&self, id: i64) -> Result<Node> {
        Ok(self.db.query_row(
            "SELECT t.id, t.lang, COALESCE(l.name, t.lang), t.form, t.has_entry
             FROM terms t LEFT JOIN languages l ON l.code = t.lang WHERE t.id = ?1",
            [id],
            |r| {
                Ok(Node { id: r.get(0)?, lang: r.get(1)?, lang_name: r.get(2)?, form: r.get(3)?, has_entry: r.get(4)? })
            },
        )?)
    }

    pub fn language_name(&self, code: &str) -> Result<String> {
        Ok(self
            .db
            .query_row("SELECT name FROM languages WHERE code = ?1", [code], |r| r.get(0))
            .optional()?
            .unwrap_or_else(|| code.to_owned()))
    }

    fn neighbours(&self, id: i64, up: bool) -> Result<Vec<(i64, Kind, bool)>> {
        let sql = if up {
            "SELECT parent, kind, inferred FROM edges WHERE child = ?1"
        } else {
            "SELECT child, kind, inferred FROM edges WHERE parent = ?1"
        };
        let mut s = self.db.prepare_cached(sql)?;
        let rows = s.query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (n, k, inf) = row?;
            if let Some(k) = Kind::parse(&k).filter(|k| k.is_ancestry()) {
                out.push((n, k, inf));
            }
        }
        out.sort_by_key(|(n, k, _)| (*k, *n));
        Ok(out)
    }

    fn walk(&self, start: i64, up: bool, max_depth: u32, limit: usize) -> Result<Trail> {
        let mut trail = Trail { root: Some(start), ..Trail::default() };
        trail.nodes.insert(start, self.node(start)?);
        let mut queue = VecDeque::from([(start, 0u32)]);
        while let Some((id, depth)) = queue.pop_front() {
            if depth >= max_depth || trail.steps.len() >= limit {
                continue;
            }
            for (n, kind, inferred) in self.neighbours(id, up)? {
                let (child, parent) = if up { (id, n) } else { (n, id) };
                trail.steps.push(Step { depth: depth + 1, child, parent, kind, inferred });
                if let std::collections::btree_map::Entry::Vacant(v) = trail.nodes.entry(n) {
                    v.insert(self.node(n)?);
                    queue.push_back((n, depth + 1));
                }
                if trail.steps.len() >= limit {
                    break;
                }
            }
        }
        Ok(trail)
    }

    /// Where a term comes from, breadth-first up to `max_depth` steps.
    /// Inferred steps that only repeat a longer path already in the trail
    /// ("coffee ← Arabic" beside "coffee ← Dutch ← … ← Arabic") are left out.
    pub fn ancestors(&self, id: i64, max_depth: u32) -> Result<Trail> {
        let mut t = self.walk(id, true, max_depth, 500)?;
        prune_shortcuts(&mut t);
        Ok(t)
    }

    /// What came from a term, breadth-first.
    pub fn descendants(&self, id: i64, max_depth: u32, limit: usize) -> Result<Trail> {
        let mut t = self.walk(id, false, max_depth, limit)?;
        prune_shortcuts(&mut t);
        Ok(t)
    }

    /// The nearest shared ancestors of two terms, with their distance from
    /// each (sum first).
    pub fn common_ancestors(&self, a: i64, b: i64, max_depth: u32) -> Result<Vec<(Node, u32, u32)>> {
        let depths = |t: &Trail| {
            let mut d: HashMap<i64, u32> = HashMap::from([(t.root.unwrap_or_default(), 0)]);
            for s in &t.steps {
                let base = d.get(&s.child).copied().unwrap_or(s.depth - 1);
                d.entry(s.parent).or_insert(base + 1);
            }
            d
        };
        let da = depths(&self.ancestors(a, max_depth)?);
        let db = depths(&self.ancestors(b, max_depth)?);
        let mut shared: Vec<(i64, u32, u32)> =
            da.iter().filter_map(|(id, x)| db.get(id).map(|y| (*id, *x, *y))).collect();
        shared.sort_by_key(|(id, x, y)| (x + y, *id));
        let best = shared.first().map(|(_, x, y)| x + y);
        shared
            .into_iter()
            .take_while(|(_, x, y)| Some(x + y) == best)
            .map(|(id, x, y)| Ok((self.node(id)?, x, y)))
            .collect()
    }

    /// Borrowing edges between languages, largest first. `into` / `from`
    /// restrict to one borrowing or one source language.
    pub fn flows(&self, into: Option<&str>, from: Option<&str>, limit: usize) -> Result<Vec<Flow>> {
        let kinds: Vec<String> =
            Kind::ALL.into_iter().filter(|k| k.is_borrowing()).map(|k| format!("'{}'", k.as_str())).collect();
        let sql = format!(
            "SELECT c.lang, p.lang, COUNT(*) AS n FROM edges e
             JOIN terms c ON c.id = e.child JOIN terms p ON p.id = e.parent
             WHERE e.kind IN ({}) AND c.lang <> p.lang
               AND (?1 IS NULL OR c.lang = ?1) AND (?2 IS NULL OR p.lang = ?2)
             GROUP BY c.lang, p.lang ORDER BY n DESC, c.lang, p.lang LIMIT ?3",
            kinds.join(",")
        );
        let mut s = self.db.prepare(&sql)?;
        let rows = s.query_map(params![into, from, limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (i, f, n) = row?;
            out.push(Flow {
                into_name: self.language_name(&i)?,
                from_name: self.language_name(&f)?,
                into: i,
                from: f,
                edges: n,
            });
        }
        Ok(out)
    }

    /// Edge counts per kind, `(kind, edges, inferred)`.
    pub fn kind_counts(&self) -> Result<Vec<(String, i64, i64)>> {
        let mut s = self
            .db
            .prepare("SELECT kind, COUNT(*), SUM(inferred) FROM edges GROUP BY kind ORDER BY COUNT(*) DESC, kind")?;
        let rows = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Per language: lemma entries (inflected forms left out), and lemmas
    /// with at least one ancestry edge. Ordered by lemmas, largest first.
    pub fn coverage(&self, limit: usize) -> Result<Vec<Coverage>> {
        let ancestry: Vec<String> =
            Kind::ALL.into_iter().filter(|k| k.is_ancestry()).map(|k| format!("'{}'", k.as_str())).collect();
        let sql = format!(
            "SELECT t.lang, COUNT(*),
                    SUM(EXISTS(SELECT 1 FROM edges e WHERE e.child = t.id AND e.kind IN ({})))
             FROM terms t WHERE t.is_lemma = 1
             GROUP BY t.lang ORDER BY COUNT(*) DESC, t.lang LIMIT ?1",
            ancestry.join(",")
        );
        let mut s = self.db.prepare(&sql)?;
        let rows =
            s.query_map([limit as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (lang, entries, with) = row?;
            out.push(Coverage { name: self.language_name(&lang)?, lang, entries, with_etymology: with });
        }
        Ok(out)
    }

    /// A reproducible stratified sample of edges for checking against
    /// Wiktionary: `per_stratum` edges from each (explicit/inferred × kind
    /// group) stratum, chosen by a hash of the edge and `seed`.
    pub fn sample(&self, per_stratum: usize, seed: u32) -> Result<Vec<SampledEdge>> {
        let groups: [(&str, &[Kind]); 5] = [
            ("inherited", &[Kind::Inherited]),
            (
                "borrowing",
                &[
                    Kind::Borrowed,
                    Kind::LearnedBorrowing,
                    Kind::SemiLearnedBorrowing,
                    Kind::OrthographicBorrowing,
                    Kind::UnadaptedBorrowing,
                    Kind::Calque,
                    Kind::PartialCalque,
                    Kind::SemanticLoan,
                    Kind::PhonoSemanticMatching,
                ],
            ),
            ("derived", &[Kind::Derived]),
            ("component", &[Kind::Component]),
            (
                "other",
                &[
                    Kind::Root,
                    Kind::Blend,
                    Kind::Clipping,
                    Kind::BackFormation,
                    Kind::Abbreviation,
                    Kind::Cognate,
                    Kind::Doublet,
                    Kind::SurfaceAnalysis,
                ],
            ),
        ];
        let mut out = Vec::new();
        for inferred in [false, true] {
            for (group, kinds) in groups {
                let list: Vec<String> = kinds.iter().map(|k| format!("'{}'", k.as_str())).collect();
                let sql = format!(
                    "SELECT child, parent, kind, via FROM edges
                     WHERE inferred = ?1 AND kind IN ({})
                     ORDER BY ((child * 2654435761 + parent * 40503 + ?2) % 4294967291), child, parent
                     LIMIT ?3",
                    list.join(",")
                );
                let mut s = self.db.prepare(&sql)?;
                let rows = s.query_map(params![inferred, i64::from(seed), per_stratum as i64], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))
                })?;
                for row in rows {
                    let (c, p, kind, via) = row?;
                    let via = self.node(via)?;
                    out.push(SampledEdge {
                        stratum: format!("{}/{group}", if inferred { "inferred" } else { "explicit" }),
                        child: self.node(c)?,
                        parent: self.node(p)?,
                        kind,
                        page: wiktionary_url(&via),
                        via,
                    });
                }
            }
        }
        Ok(out)
    }

    pub fn count(&self, sql_table: &str) -> Result<i64> {
        let sql = match sql_table {
            "terms" => "SELECT COUNT(*) FROM terms",
            "entries" => "SELECT COUNT(*) FROM terms WHERE has_entry = 1",
            "lemmas" => "SELECT COUNT(*) FROM terms WHERE is_lemma = 1",
            "edges" => "SELECT COUNT(*) FROM edges",
            "languages" => "SELECT COUNT(DISTINCT lang) FROM terms",
            _ => bail!("unknown count {sql_table}"),
        };
        Ok(self.db.query_row(sql, [], |r| r.get(0))?)
    }
}

/// Removes inferred steps child → parent when the trail already reaches
/// `parent` from `child` through other steps.
fn prune_shortcuts(t: &mut Trail) {
    let reaches = |steps: &[Step], skip: usize, from: i64, to: i64| {
        let mut seen = HashSet::from([from]);
        let mut stack = vec![from];
        while let Some(n) = stack.pop() {
            for (i, s) in steps.iter().enumerate() {
                if i != skip && s.child == n && seen.insert(s.parent) {
                    if s.parent == to {
                        return true;
                    }
                    stack.push(s.parent);
                }
            }
        }
        false
    };
    let mut i = 0;
    while i < t.steps.len() {
        let s = &t.steps[i];
        if s.inferred && reaches(&t.steps, i, s.child, s.parent) {
            t.steps.remove(i);
        } else {
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGS: &str = "# test\nen\tEnglish\tlanguage\nenm\tMiddle English\tlanguage\nang\tOld English\tlanguage\nfr\tFrench\tlanguage\nla\tLatin\tlanguage\nde\tGerman\tlanguage\ngem-pro\tProto-Germanic\tlanguage\n";

    const DUMP: &str = r#"{"word":"crow","lang":"English","lang_code":"en","pos":"noun","etymology_templates":[{"name":"inh","args":{"1":"en","2":"enm","3":"crowe"}},{"name":"inh","args":{"1":"en","2":"ang","3":"crāwe"}},{"name":"inh","args":{"1":"en","2":"gem-pro","3":"*krēǭ"}}]}
{"word":"crowe","lang":"Middle English","lang_code":"enm","pos":"noun","etymology_templates":[{"name":"etymon","args":{"1":"enm","2":":inh","3":"ang:crāwe"}}]}
{"word":"Krähe","lang":"German","lang_code":"de","pos":"noun","etymology_templates":[{"name":"inh","args":{"1":"de","2":"gem-pro","3":"*krēǭ"}}]}
{"word":"crown","lang":"English","lang_code":"en","pos":"noun","etymology_templates":[{"name":"bor","args":{"1":"en","2":"fr","3":"couronne"}},{"name":"der","args":{"1":"en","2":"la","3":"corōna"}}]}
{"word":"beef","lang":"English","lang_code":"en","pos":"noun","etymology_templates":[{"name":"bor","args":{"1":"en","2":"fr","3":"-"}}]}
not json
{"title":"Wiktionary:Redirect","redirect":"x"}
"#;

    fn build() -> (tempfile::TempDir, std::path::PathBuf, BuildReport) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        let mut b = Builder::create(&path, LANGS).unwrap();
        b.add_jsonl(DUMP.as_bytes(), |_| {}).unwrap();
        let r = b.finish(&[("source", "test")]).unwrap();
        (dir, path, r)
    }

    #[test]
    fn builds_and_merges() {
        let (_d, path, r) = build();
        assert_eq!(r.lines, 7);
        assert_eq!(r.entries, 5);
        assert_eq!(r.unparsable, 1);
        // en:crow←enm:crowe (explicit) ; enm:crowe←ang:crāwe stated by crow (inferred) and by crowe (explicit).
        let s = Store::open(&path).unwrap();
        let crowe = s.find("enm", "crowe").unwrap().unwrap();
        let crawe = s.find("ang", "crawe").unwrap().unwrap(); // key ignores the macron
        let (inferred, sources): (bool, u32) = s
            .db
            .query_row("SELECT inferred, sources FROM edges WHERE child = ?1 AND parent = ?2", [crowe, crawe], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert!(!inferred, "an explicit statement wins over an inferred one");
        assert_eq!(sources, 2);
        assert_eq!(s.meta().unwrap()["source"], "test");
        assert!(s.node(crowe).unwrap().has_entry);
        assert!(!s.node(crawe).unwrap().has_entry);
        assert_eq!(s.node(crawe).unwrap().lang_name, "Old English");
    }

    #[test]
    fn trails_and_relations() {
        let (_d, path, _) = build();
        let s = Store::open(&path).unwrap();
        let crow = s.find("en", "crow").unwrap().unwrap();
        let t = s.ancestors(crow, 10).unwrap();
        let forms: Vec<&str> = t.nodes.values().map(|n| n.form.as_str()).collect();
        assert!(forms.contains(&"crowe") && forms.contains(&"crāwe") && forms.contains(&"*krēǭ"), "{forms:?}");
        let krahe = s.find("de", "Krähe").unwrap().unwrap();
        let common = s.common_ancestors(crow, krahe, 10).unwrap();
        assert_eq!(common.len(), 1);
        assert_eq!(common[0].0.form, "*krēǭ");
        assert_eq!((common[0].1, common[0].2), (3, 1));
        let pgmc = s.find("gem-pro", "*krēǭ").unwrap().unwrap();
        let d = s.descendants(pgmc, 5, 100).unwrap();
        assert!(d.nodes.values().any(|n| n.form == "Krähe"));
    }

    #[test]
    fn shortcuts_are_pruned() {
        let step = |c, p, inferred| Step { depth: 1, child: c, parent: p, kind: Kind::Derived, inferred };
        let mut t = Trail {
            root: Some(1),
            nodes: BTreeMap::new(),
            steps: vec![step(1, 2, false), step(2, 3, false), step(1, 3, true), step(1, 4, true)],
        };
        prune_shortcuts(&mut t);
        assert_eq!(t.steps.iter().map(|s| (s.child, s.parent)).collect::<Vec<_>>(), [(1, 2), (2, 3), (1, 4)]);
    }

    #[test]
    fn provenance_coverage_and_samples() {
        let (_d, path, _) = build();
        let s = Store::open(&path).unwrap();
        // enm:crowe ← ang:crāwe is stated explicitly by crowe's own entry.
        let (crowe, crawe) = (s.find("enm", "crowe").unwrap().unwrap(), s.find("ang", "crawe").unwrap().unwrap());
        let via: i64 =
            s.db.query_row("SELECT via FROM edges WHERE child = ?1 AND parent = ?2", [crowe, crawe], |r| r.get(0))
                .unwrap();
        assert_eq!(via, crowe);
        let cov = s.coverage(10).unwrap();
        let en = cov.iter().find(|c| c.lang == "en").unwrap();
        assert_eq!((en.entries, en.with_etymology, en.name.as_str()), (3, 3, "English"));
        let sample = s.sample(5, 7).unwrap();
        assert!(sample.iter().any(|e| e.stratum == "inferred/inherited"));
        assert_eq!(s.sample(5, 7).unwrap().len(), sample.len(), "deterministic");
        let e = sample.iter().find(|e| e.child.form == "crow").unwrap();
        assert_eq!(e.page, "https://en.wiktionary.org/wiki/crow#English");
        let pgmc = Node {
            id: 0,
            lang: "gem-pro".into(),
            lang_name: "Proto-Germanic".into(),
            form: "*krēǭ".into(),
            has_entry: false,
        };
        assert_eq!(wiktionary_url(&pgmc), "https://en.wiktionary.org/wiki/Reconstruction:Proto-Germanic/krēǭ");
    }

    #[test]
    fn exports_shards_the_page_can_find() {
        let (d, path, _) = build();
        let s = Store::open(&path).unwrap();
        let out = d.path().join("web");
        let langs = vec!["en".to_string(), "de".to_string()];
        let r = s
            .export_web(&out, &export::ExportSettings { languages: &langs, shards: 8, max_depth: 10, max_steps: 100 })
            .unwrap();
        assert_eq!(r.terms, 4, "crow, crown, beef, Krähe");
        let sh = wordtrail_core::shard("en", &wordtrail_core::simplify("crow"), 8);
        let text = std::fs::read_to_string(out.join(format!("t/{sh:04}.json"))).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let crow = &v["t"]["en:crow"];
        let root = crow[0].as_u64().unwrap() as usize;
        assert_eq!(v["n"][root], serde_json::json!(["en", "crow", 1]));
        assert!(crow[1].as_array().unwrap().len() >= 12, "at least three steps of four numbers");
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(out.join("meta.json")).unwrap()).unwrap();
        assert_eq!(meta["shards"], 8);
        assert_eq!(meta["names"]["gem-pro"], "Proto-Germanic");
    }

    #[test]
    fn flows_count_borrowings() {
        let (_d, path, _) = build();
        let s = Store::open(&path).unwrap();
        let f = s.flows(Some("en"), None, 10).unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].from.as_str(), f[0].edges, f[0].from_name.as_str()), ("fr", 2, "French"));
        assert!(s.flows(Some("de"), None, 10).unwrap().is_empty());
    }

    #[test]
    fn refuses_to_overwrite_and_foreign_files() {
        let (_d, path, _) = build();
        assert!(Builder::create(&path, LANGS).is_err());
        let other = tempfile::NamedTempFile::new().unwrap();
        Connection::open(other.path()).unwrap().execute_batch("CREATE TABLE meta(key, value)").unwrap();
        assert!(Store::open(other.path()).is_err());
    }
}
