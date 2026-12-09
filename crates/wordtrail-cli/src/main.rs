//! `wordtrail` — build the etymology graph from a Wiktionary dump and trace
//! where words come from.

use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use wordtrail_store::{Builder, Store, Trail};

/// Languages the published explorer covers: the largest by lemmas with an
/// etymology, plus the classical sources most trails pass through.
const DEFAULT_WEB_LANGUAGES: &str =
    "en,de,fr,es,it,pt,nl,sv,da,nb,fi,pl,cs,ro,hu,ru,uk,el,tr,ota,az,fa,ar,he,hi,ja,ko,la,grc,ang,enm,fro,non,got,sa";

/// Wiktionary's language codes, bundled (CC BY-SA 4.0; see NOTICE).
const LANGUAGES: &str = include_str!("../../../data/languages.tsv");

#[derive(Parser)]
#[command(name = "wordtrail", version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Build a database from a wiktextract JSON Lines dump (`.jsonl` or
    /// `.jsonl.gz`, or `-` for standard input).
    Build {
        #[arg(long)]
        input: String,
        #[arg(long)]
        db: PathBuf,
        /// Describes the input for the database's provenance record, e.g.
        /// `kaikki.org raw-wiktextract-data, 2026-10-30`.
        #[arg(long, default_value = "unspecified")]
        source: String,
    },
    /// Where a word comes from: `wordtrail trail en:crow`.
    Trail {
        #[arg(long, default_value = "wordtrail.db")]
        db: PathBuf,
        term: String,
        #[arg(long, default_value_t = 12)]
        depth: u32,
        #[arg(long)]
        json: bool,
    },
    /// What came from a word: `wordtrail descend ine-pro:*deyḱ-`.
    Descend {
        #[arg(long, default_value = "wordtrail.db")]
        db: PathBuf,
        term: String,
        #[arg(long, default_value_t = 2)]
        depth: u32,
        #[arg(long, default_value_t = 200)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// The nearest shared ancestor of two words: `wordtrail relate en:crow de:Krähe`.
    Relate {
        #[arg(long, default_value = "wordtrail.db")]
        db: PathBuf,
        a: String,
        b: String,
        #[arg(long, default_value_t = 12)]
        depth: u32,
    },
    /// Borrowing between languages: which languages a language took most words from.
    Flows {
        #[arg(long, default_value = "wordtrail.db")]
        db: PathBuf,
        /// Borrowing language code.
        #[arg(long)]
        into: Option<String>,
        /// Source language code.
        #[arg(long)]
        from: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Per language: lemma entries, and how many have a recorded etymology.
    Coverage {
        #[arg(long, default_value = "wordtrail.db")]
        db: PathBuf,
        #[arg(long, default_value_t = 30)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Draw a reproducible stratified sample of edges as a CSV review sheet,
    /// each with the Wiktionary page to check it against.
    Sample {
        #[arg(long, default_value = "wordtrail.db")]
        db: PathBuf,
        /// Edges per stratum (explicit/inferred × 5 relation groups).
        #[arg(long, default_value_t = 30)]
        per_stratum: usize,
        #[arg(long, default_value_t = 1)]
        seed: u32,
        #[arg(long)]
        out: PathBuf,
    },
    /// Write the browser explorer's data: precomputed trails for the lemmas
    /// of the given languages, in JSON shards, plus meta.json.
    ExportWeb {
        #[arg(long, default_value = "wordtrail.db")]
        db: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Language codes whose lemmas get a trail.
        #[arg(long, value_delimiter = ',', default_value = DEFAULT_WEB_LANGUAGES)]
        langs: Vec<String>,
        #[arg(long, default_value_t = 1024)]
        shards: u32,
        #[arg(long, default_value_t = 10)]
        depth: u32,
        /// Steps kept per trail; longer trails are cut and marked.
        #[arg(long, default_value_t = 80)]
        steps: usize,
    },
    /// Size and provenance of a database.
    Stats {
        #[arg(long, default_value = "wordtrail.db")]
        db: PathBuf,
    },
}

/// `println!` that returns an error instead of panicking on a closed pipe.
macro_rules! out {
    ($($t:tt)*) => {{
        writeln!(std::io::stdout(), $($t)*)?
    }};
}

fn main() -> std::process::ExitCode {
    match run(Cli::parse()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe) => {
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// `lang:form` → (lang, form).
fn split_term(s: &str) -> Result<(&str, &str)> {
    match s.split_once(':') {
        Some((l, f)) if !l.is_empty() && !f.is_empty() => Ok((l, f)),
        _ => bail!("give a term as language-code:word, e.g. en:crow or gem-pro:*krēǭ"),
    }
}

fn find(store: &Store, term: &str) -> Result<i64> {
    let (lang, form) = split_term(term)?;
    store.find(lang, form)?.with_context(|| format!("{term} is not in the graph"))
}

/// A form as Wiktionary displays it: reconstructions (proto-languages)
/// with their asterisk, unspecified terms as such.
fn display_form(lang: &str, form: &str) -> String {
    if form.is_empty() {
        "(term not given)".to_owned()
    } else if lang.ends_with("-pro") && !form.starts_with('*') {
        format!("*{form}")
    } else {
        form.to_owned()
    }
}

fn label(t: &Trail, id: i64) -> String {
    t.nodes
        .get(&id)
        .map(|n| format!("{} {}", n.lang_name, display_form(&n.lang, &n.form)))
        .unwrap_or_else(|| id.to_string())
}

/// Prints a trail as an indented tree from its root.
fn print_tree(t: &Trail, up: bool) -> Result<()> {
    let mut next: BTreeMap<i64, Vec<(i64, &str, bool)>> = BTreeMap::new();
    for s in &t.steps {
        let (from, to) = if up { (s.child, s.parent) } else { (s.parent, s.child) };
        next.entry(from).or_default().push((to, s.kind.as_str(), s.inferred));
    }
    let Some(root) = t.root else { return Ok(()) };
    out!("{}", label(t, root));
    let mut seen = HashSet::from([root]);
    fn rec(
        t: &Trail,
        next: &BTreeMap<i64, Vec<(i64, &str, bool)>>,
        id: i64,
        indent: usize,
        seen: &mut HashSet<i64>,
        up: bool,
    ) -> Result<()> {
        for (n, kind, inferred) in next.get(&id).into_iter().flatten() {
            let mark = if *inferred { " (linked from prose)" } else { "" };
            let arrow = if up { "←" } else { "→" };
            let again = !seen.insert(*n);
            out!(
                "{}{arrow} {} {}{mark}{}",
                "  ".repeat(indent),
                kind.replace('_', " "),
                label(t, *n),
                if again { " …" } else { "" }
            );
            if !again {
                rec(t, next, *n, indent + 1, seen, up)?;
            }
        }
        Ok(())
    }
    rec(t, &next, root, 1, &mut seen, up)
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Build { input, db, source } => {
            let reader: Box<dyn BufRead> = if input == "-" {
                Box::new(BufReader::with_capacity(1 << 20, std::io::stdin()))
            } else {
                let f = std::fs::File::open(&input).with_context(|| format!("opening {input}"))?;
                if input.ends_with(".gz") {
                    Box::new(BufReader::with_capacity(1 << 20, flate2::read::MultiGzDecoder::new(f)))
                } else {
                    Box::new(BufReader::with_capacity(1 << 20, f))
                }
            };
            let started = std::time::Instant::now();
            let mut b = Builder::create(&db, LANGUAGES)?;
            b.add_jsonl(reader, |n| eprintln!("{n} lines, {:.0}s", started.elapsed().as_secs_f64()))?;
            let r = b.finish(&[("source", source.as_str())])?;
            out!("{}", serde_json::to_string_pretty(&r)?);
        }
        Command::Trail { db, term, depth, json } => {
            let s = Store::open(&db)?;
            let t = s.ancestors(find(&s, &term)?, depth)?;
            if json {
                out!("{}", serde_json::to_string_pretty(&t)?);
            } else if t.steps.is_empty() {
                out!("{}: no recorded etymology", label(&t, t.root.unwrap_or_default()));
            } else {
                print_tree(&t, true)?;
            }
        }
        Command::Descend { db, term, depth, limit, json } => {
            let s = Store::open(&db)?;
            let t = s.descendants(find(&s, &term)?, depth, limit)?;
            if json {
                out!("{}", serde_json::to_string_pretty(&t)?);
            } else {
                print_tree(&t, false)?;
                if t.steps.len() >= limit {
                    out!("… stopped at {limit} relations (--limit)");
                }
            }
        }
        Command::Relate { db, a, b, depth } => {
            let s = Store::open(&db)?;
            let common = s.common_ancestors(find(&s, &a)?, find(&s, &b)?, depth)?;
            if common.is_empty() {
                out!("no shared ancestor within {depth} steps");
            }
            for (n, x, y) in common {
                out!("{} {} — {x} step(s) from {a}, {y} from {b}", n.lang_name, display_form(&n.lang, &n.form));
            }
        }
        Command::Flows { db, into, from, limit, json } => {
            let s = Store::open(&db)?;
            let f = s.flows(into.as_deref(), from.as_deref(), limit)?;
            if json {
                out!("{}", serde_json::to_string_pretty(&f)?);
                return Ok(());
            }
            out!("{:>9}  {:<28} ← {}", "loans", "into", "from");
            for x in f {
                out!("{:>9}  {:<28} ← {}", x.edges, x.into_name, x.from_name);
            }
        }
        Command::Coverage { db, limit, json } => {
            let s = Store::open(&db)?;
            let c = s.coverage(limit)?;
            if json {
                out!("{}", serde_json::to_string_pretty(&c)?);
                return Ok(());
            }
            out!("{:<28} {:>10} {:>14} {:>7}", "language", "lemmas", "with etymology", "share");
            for x in c {
                let share = 100.0 * x.with_etymology as f64 / x.entries.max(1) as f64;
                out!("{:<28} {:>10} {:>14} {:>6.1}%", x.name, x.entries, x.with_etymology, share);
            }
        }
        Command::Sample { db, per_stratum, seed, out: path } => {
            let s = Store::open(&db)?;
            let rows = s.sample(per_stratum, seed)?;
            let mut csv = String::from("stratum,child,relation,parent,stated_by,page,verdict,note\n");
            let field = |v: &str| {
                if v.contains([',', '"', '\n']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_owned() }
            };
            for r in &rows {
                let term = |n: &wordtrail_store::Node| format!("{}:{}", n.lang, display_form(&n.lang, &n.form));
                let cells =
                    [r.stratum.clone(), term(&r.child), r.kind.clone(), term(&r.parent), term(&r.via), r.page.clone()];
                csv.push_str(&cells.iter().map(|c| field(c)).collect::<Vec<_>>().join(","));
                csv.push_str(",,\n");
            }
            std::fs::write(&path, csv).with_context(|| format!("writing {}", path.display()))?;
            out!(
                "{} edges in {} (seed {seed}); fill in verdict: correct / wrong / unclear",
                rows.len(),
                path.display()
            );
        }
        Command::ExportWeb { db, out: dir, langs, shards, depth, steps } => {
            let s = Store::open(&db)?;
            let started = std::time::Instant::now();
            let r = s.export_web(
                &dir,
                &wordtrail_store::export::ExportSettings {
                    languages: &langs,
                    shards,
                    max_depth: depth,
                    max_steps: steps,
                },
            )?;
            out!(
                "{} trails in {} shards, {:.1} MB, {} cut at {steps} steps, {:.0}s",
                r.terms,
                r.shards,
                r.bytes as f64 / 1e6,
                r.truncated,
                started.elapsed().as_secs_f64()
            );
        }
        Command::Stats { db } => {
            let s = Store::open(&db)?;
            for (k, v) in s.meta()? {
                out!("{k}: {v}");
            }
            out!(
                "terms: {} ({} with their own entry, {} of them lemmas) in {} languages",
                s.count("terms")?,
                s.count("entries")?,
                s.count("lemmas")?,
                s.count("languages")?
            );
            out!("edges: {}", s.count("edges")?);
            for (kind, n, inferred) in s.kind_counts()? {
                out!("  {kind:<24} {n:>10}  ({inferred} linked from prose)");
            }
        }
    }
    Ok(())
}
