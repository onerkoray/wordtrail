//! From one wiktextract entry to etymology edges.
//!
//! Two template families carry etymology on English Wiktionary:
//!
//! * **Structured etymons** (`{{etymon}}`, and `{{ety}}` with a tree):
//!   `{{etymon|en|:inh|enm:crowe<id:bird>}}` names the entry's *immediate*
//!   sources with a relation keyword each. Deeper ancestry is stated on the
//!   source's own entry, so these edges are explicit at every step.
//! * **Prose templates** (`{{inh}}`, `{{bor}}`, `{{der}}`, `{{af}}`…), written
//!   inline in "From Middle English *crowe*, from Old English *crāwe*…". Every
//!   template names the entry's language as its first argument, so the chain
//!   between ancestors is implicit. wordtrail links each ancestor to the next
//!   and marks those links `inferred`, but only while the prose keeps saying
//!   "from": "…, from Old English *crāwe*" continues the chain, while ", cognate
//!   with English *father*" or a full stop ("…*crāwan*. The noun is from…")
//!   ends it. Entries that use structured etymons get no inferred links at
//!   all; their sources' own entries state the next step explicitly.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::kind::Kind;
use crate::term::{Term, parse_ref};

/// The part of a wiktextract (kaikki.org) JSON entry that wordtrail reads.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub word: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub lang_code: String,
    #[serde(default)]
    pub pos: String,
    #[serde(default)]
    pub etymology_text: String,
    #[serde(default)]
    pub etymology_templates: Vec<Template>,
    #[serde(default)]
    pub senses: Vec<Sense>,
}

/// The part of a sense that tells a lemma from an inflected form.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Sense {
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub form_of: Option<serde::de::IgnoredAny>,
}

impl Entry {
    /// An entry is a *form* (an inflection such as "pies") when every sense
    /// is a form-of sense; otherwise it is a lemma. Etymologies are written
    /// on lemmas, so coverage is measured on them.
    pub fn is_lemma(&self) -> bool {
        self.senses.is_empty()
            || !self.senses.iter().all(|s| s.form_of.is_some() || s.tags.iter().any(|t| t == "form-of"))
    }
}

/// One template call as wiktextract records it.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Template {
    pub name: String,
    #[serde(default, deserialize_with = "string_args")]
    pub args: BTreeMap<String, String>,
    /// The text the template rendered, used to find where it sits in the
    /// etymology prose.
    #[serde(default)]
    pub expansion: String,
}

/// Template arguments are strings, but a dump occasionally carries a
/// number or `null`; keep what can be read as text and drop the rest.
fn string_args<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
    let raw: BTreeMap<String, serde_json::Value> = BTreeMap::deserialize(d)?;
    Ok(raw
        .into_iter()
        .filter_map(|(k, v)| match v {
            serde_json::Value::String(s) => Some((k, s)),
            serde_json::Value::Number(n) => Some((k, n.to_string())),
            _ => None,
        })
        .collect())
}

impl Template {
    fn arg(&self, n: usize) -> Option<&str> {
        self.args.get(&n.to_string()).map(String::as_str).map(str::trim).filter(|s| !s.is_empty())
    }

    /// Positional arguments from `from` on, in order, stopping at the first gap.
    fn positional(&self, from: usize) -> impl Iterator<Item = (usize, &str)> {
        (from..).map_while(move |i| self.args.get(&i.to_string()).map(|v| (i, v.as_str())))
    }
}

/// One relation: `child` comes from (or relates to) `parent`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Edge {
    pub child: Term,
    pub parent: Term,
    pub kind: Kind,
    /// Linked by wordtrail from the order of prose templates rather than
    /// stated by a template.
    pub inferred: bool,
}

/// Extracts the edges an entry states.
pub fn edges_of(entry: &Entry) -> Vec<Edge> {
    let lang = entry.lang_code.trim();
    if lang.is_empty() || entry.word.trim().is_empty() {
        return Vec::new();
    }
    let me = Term::new(lang, &entry.word);
    let mut out = Vec::new();

    // Structured etymons.
    let mut structured = false;
    for t in entry.etymology_templates.iter().filter(|t| t.name == "etymon" || t.name == "ety") {
        let own = t.arg(1).unwrap_or(lang).to_owned();
        // Sources before any keyword are plain "from" (derived).
        let mut kind: Option<Kind> = Some(Kind::Derived);
        for (_, v) in t.positional(2) {
            let v = v.trim();
            if v.starts_with(':') {
                kind = Kind::of_keyword(v);
                continue;
            }
            if let (Some(k), Some(parent)) = (kind, parse_ref(v, &own)) {
                structured = true;
                out.push(Edge { child: me.clone(), parent, kind: k, inferred: false });
            }
        }
    }

    // Prose templates, in order. `chain` holds the ancestors stated so far;
    // `ended` is set at the first sentence break after the chain started.
    let mut chain: Vec<Term> = Vec::new();
    let mut ended = structured;
    let text = entry.etymology_text.as_str();
    let mut cursor = 0usize;
    for t in &entry.etymology_templates {
        let Some(kind) = Kind::of_template(&t.name) else { continue };
        if !t.expansion.is_empty()
            && let Some(at) = text.get(cursor..).and_then(|rest| rest.find(t.expansion.as_str()))
        {
            let gap = &text[cursor..cursor + at];
            if !chain.is_empty() && kind.chains() && !continues_chain(gap, &t.expansion) {
                ended = true;
            }
            cursor += at + t.expansion.len();
        }
        match kind {
            // Only the first sentence's chain is linked; later sources relate
            // to something else ("The verb is from…").
            k if k.chains() && ended => {}
            k if k.chains() => {
                // {{bor|en|fr|term}}: 1 = this entry's language, 2 = source language, 3 = term.
                let Some(src_lang) = t.arg(2) else { continue };
                let parent = Term::new(src_lang, t.arg(3).unwrap_or(""));
                let (child, inferred) = match chain.last() {
                    Some(prev) if !prev.is_unspecified() => (prev.clone(), true),
                    Some(_) => {
                        // An unspecified ancestor ends what can be linked.
                        chain.clear();
                        continue;
                    }
                    None => (me.clone(), false),
                };
                if child != parent {
                    out.push(Edge { child, parent: parent.clone(), kind: k, inferred });
                }
                chain.push(parent);
            }
            Kind::Root if t.name.starts_with("ar-root") => {
                // {{ar-root|خ ل ف}} or {{ar-root|خ|ل|ف}}: the Arabic root page, radicals spaced.
                let radicals: Vec<&str> = t.positional(1).map(|(_, r)| r.trim()).filter(|r| !r.is_empty()).collect();
                let root = radicals.join(" ");
                if !root.is_empty() {
                    out.push(Edge {
                        child: me.clone(),
                        parent: Term::new("ar", &root),
                        kind: Kind::Root,
                        inferred: false,
                    });
                }
            }
            Kind::Root => {
                // {{root|en|ine-pro|*root1|*root2}}
                let Some(root_lang) = t.arg(2) else { continue };
                for (_, r) in t.positional(3) {
                    let parent = Term::new(root_lang, r);
                    if !parent.is_unspecified() {
                        out.push(Edge { child: me.clone(), parent, kind: Kind::Root, inferred: false });
                    }
                }
            }
            Kind::Cognate => {
                // {{cog|de|Krähe}}: 1 = cognate's language, 2 = term.
                if let Some(cl) = t.arg(1) {
                    let parent = Term::new(cl, t.arg(2).unwrap_or(""));
                    if !parent.is_unspecified() {
                        out.push(Edge { child: me.clone(), parent, kind: Kind::Cognate, inferred: false });
                    }
                }
            }
            Kind::Doublet => {
                // {{doublet|en|treasure|…}}
                let dl = t.arg(1).unwrap_or(lang);
                for (_, d) in t.positional(2) {
                    let parent = Term::new(dl, d);
                    if !parent.is_unspecified() && parent != me {
                        out.push(Edge { child: me.clone(), parent, kind: Kind::Doublet, inferred: false });
                    }
                }
            }
            Kind::Clipping | Kind::BackFormation | Kind::Abbreviation => {
                // {{clipping|en|influenza}}: same-language source.
                let sl = t.arg(1).unwrap_or(lang);
                let parent = Term::new(sl, t.arg(2).unwrap_or(""));
                if !parent.is_unspecified() && parent != me {
                    out.push(Edge { child: me.clone(), parent, kind, inferred: false });
                }
            }
            Kind::Component | Kind::SurfaceAnalysis | Kind::Blend => {
                // {{af|en|non-|sense}}: parts in language 1 (or langN=).
                // The parts belong to the entry when the language is the
                // entry's own, otherwise to the latest ancestor in that
                // language; with neither, the template cannot be placed.
                let Some(part_lang) = t.arg(1) else { continue };
                let owner = if part_lang == lang {
                    Some(me.clone())
                } else {
                    chain.iter().rev().find(|a| a.lang == part_lang && !a.is_unspecified()).cloned()
                };
                let Some(owner) = owner else { continue };
                for (i, p) in t.positional(2) {
                    let pl = t.args.get(&format!("lang{}", i - 1)).map(String::as_str).unwrap_or(part_lang);
                    let parent = Term::new(pl, p);
                    if !parent.is_unspecified() && parent != owner {
                        out.push(Edge { child: owner.clone(), parent, kind, inferred: owner != me });
                    }
                }
            }
            _ => {}
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Whether the prose between two source templates continues a "from" chain:
/// no sentence break, and the word "from" in the gap or at the start of the
/// next template's own text ("borrowed from Latin …").
fn continues_chain(gap: &str, next_expansion: &str) -> bool {
    let breaks = gap.contains('\n') || gap.contains(';') || gap.contains(". ") || gap.trim_end().ends_with('.');
    if breaks {
        return false;
    }
    let words = |s: &str| s.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase).collect::<Vec<_>>();
    let gap_words = words(gap);
    // "either from X, or from Y", "from X and Y": alternatives or parallel
    // sources, not a line of descent.
    if gap_words.iter().any(|w| w == "or" || w == "either" || w == "and") {
        return false;
    }
    let head: String = next_expansion.chars().take(40).collect();
    gap_words.iter().any(|w| w == "from") || words(&head).iter().any(|w| w == "from")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(word: &str, lang: &str, templates: &[(&str, &[(&str, &str)])]) -> Entry {
        Entry {
            word: word.into(),
            lang_code: lang.into(),
            etymology_templates: templates
                .iter()
                .map(|(n, a)| Template {
                    name: (*n).into(),
                    args: a.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect(),
                    expansion: String::new(),
                })
                .collect(),
            ..Entry::default()
        }
    }

    /// Edges as sorted text rows, `child <kind- parent`, `?` marking inferred.
    fn rows(edges: &[Edge]) -> Vec<String> {
        let mut r: Vec<String> = edges
            .iter()
            .map(|e| format!("{} <{}{}- {}", e.child, e.kind.as_str(), if e.inferred { "?" } else { "" }, e.parent))
            .collect();
        r.sort();
        r
    }

    fn sorted<const N: usize>(rows: [&str; N]) -> Vec<String> {
        let mut r: Vec<String> = rows.iter().map(|s| (*s).to_owned()).collect();
        r.sort();
        r
    }

    #[test]
    fn prose_chain_is_linked_step_by_step() {
        // crow: From Middle English crowe, from Old English crāwe, from
        // Proto-West Germanic *krāā … (compare Dutch kraai).
        let e = entry(
            "crow",
            "en",
            &[
                ("inh", &[("1", "en"), ("2", "enm"), ("3", "crowe")]),
                ("inh", &[("1", "en"), ("2", "ang"), ("3", "crāwe")]),
                ("inh", &[("1", "en"), ("2", "gmw-pro"), ("3", "*krāā")]),
                ("cog", &[("1", "nl"), ("2", "kraai")]),
            ],
        );
        assert_eq!(
            rows(&edges_of(&e)),
            sorted([
                "en:crow <cognate- nl:kraai",
                "en:crow <inherited- enm:crowe",
                "enm:crowe <inherited?- ang:crāwe",
                "ang:crāwe <inherited?- gmw-pro:*krāā",
            ])
        );
    }

    #[test]
    fn structured_etymons_are_explicit() {
        let e = entry(
            "encyclopedia",
            "en",
            &[(
                "etymon",
                &[("1", "en"), ("id", "reference work"), ("2", ":lbor"), ("3", "la-new:encyclopaedīa<id:x>")],
            )],
        );
        assert_eq!(rows(&edges_of(&e)), sorted(["en:encyclopedia <learned_borrowing- la-new:encyclopaedīa"]));
        // Several keywords, terms without a language prefix in the entry's language.
        let e = entry(
            "dictionary",
            "en",
            &[(
                "ety",
                &[("1", "en"), ("2", ":inh"), ("3", "enm:dixionare"), ("4", ":afeq"), ("5", "diction"), ("6", "-ary")],
            )],
        );
        assert_eq!(
            rows(&edges_of(&e)),
            sorted([
                "en:dictionary <inherited- enm:dixionare",
                "en:dictionary <surface_analysis- en:-ary",
                "en:dictionary <surface_analysis- en:diction",
            ])
        );
    }

    #[test]
    fn linking_stops_at_the_end_of_the_sentence() {
        let mut e = entry(
            "crow",
            "en",
            &[
                ("inh", &[("1", "en"), ("2", "enm"), ("3", "crowen")]),
                ("der", &[("1", "en"), ("2", "ine-pro"), ("3", "*gerh₂-")]),
                ("inh", &[("1", "en"), ("2", "enm"), ("3", "crowe")]),
            ],
        );
        e.etymology_text =
            "From Middle English crowen, from Proto-Indo-European *gerh₂-. The noun is from Middle English crowe."
                .into();
        for (t, x) in e.etymology_templates.iter_mut().zip([
            "Middle English crowen",
            "Proto-Indo-European *gerh₂-",
            "Middle English crowe",
        ]) {
            t.expansion = x.into();
        }
        assert_eq!(
            rows(&edges_of(&e)),
            sorted(["en:crow <inherited- enm:crowen", "enm:crowen <derived?- ine-pro:*gerh₂-"])
        );
    }

    #[test]
    fn linking_needs_the_word_from() {
        let mut e = entry(
            "Vater",
            "yi",
            &[
                ("bor", &[("1", "yi"), ("2", "de"), ("3", "Vater")]),
                ("der", &[("1", "yi"), ("2", "en"), ("3", "father")]),
                ("bor+", &[("1", "yi"), ("2", "la"), ("3", "pater")]),
            ],
        );
        e.etymology_text = "From German Vater, cognate with English father, borrowed from Latin pater.".into();
        for (t, x) in
            e.etymology_templates.iter_mut().zip(["German Vater", "English father", "borrowed from Latin pater"])
        {
            t.expansion = x.into();
        }
        assert_eq!(rows(&edges_of(&e)), sorted(["yi:Vater <borrowed- de:Vater"]));
        // "…, from" and "borrowed from" continue it.
        e.etymology_text = "From German Vater, from English father, borrowed from Latin pater.".into();
        assert_eq!(
            rows(&edges_of(&e)),
            sorted(["yi:Vater <borrowed- de:Vater", "de:Vater <derived?- en:father", "en:father <borrowed?- la:pater"])
        );
    }

    #[test]
    fn alternatives_are_not_a_chain() {
        // Reconstruction:Proto-Finnic/naatti: "Borrowed either from Late
        // Proto-Slavic *natь, or from Early Old East Slavic *нать."
        let mut e = entry(
            "*naatti",
            "urj-fin-pro",
            &[
                ("bor", &[("1", "urj-fin-pro"), ("2", "sla-pro"), ("3", "*natь")]),
                ("bor", &[("1", "urj-fin-pro"), ("2", "orv"), ("3", "*нать")]),
            ],
        );
        e.etymology_text = "Borrowed either from Late Proto-Slavic *natь, or from Early Old East Slavic *нать.".into();
        for (t, x) in e.etymology_templates.iter_mut().zip(["Proto-Slavic *natь", "Old East Slavic *нать"]) {
            t.expansion = x.into();
        }
        assert_eq!(rows(&edges_of(&e)), sorted(["urj-fin-pro:*naatti <borrowed- sla-pro:*natь"]));
    }

    #[test]
    fn structured_etymons_switch_off_inferred_links() {
        let e = entry(
            "crow",
            "en",
            &[
                ("etymon", &[("1", "en"), ("2", ":inh"), ("3", "enm:crowe")]),
                ("inh", &[("1", "en"), ("2", "enm"), ("3", "crowe")]),
                ("inh", &[("1", "en"), ("2", "ang"), ("3", "crāwe")]),
                ("cog", &[("1", "nl"), ("2", "kraai")]),
            ],
        );
        assert_eq!(rows(&edges_of(&e)), sorted(["en:crow <cognate- nl:kraai", "en:crow <inherited- enm:crowe"]));
    }

    #[test]
    fn arabic_roots_and_unkeyed_etymons() {
        let e = entry(
            "خليفة",
            "ar",
            &[
                ("etymon", &[("1", "ar"), ("2", "خَلَفَ")]),
                ("ar-root", &[("1", "خ ل ف")]),
                ("ar-rootbox", &[("1", "خ"), ("2", "ل"), ("3", "ف")]),
            ],
        );
        assert_eq!(rows(&edges_of(&e)), sorted(["ar:خليفة <derived- ar:خَلَفَ", "ar:خليفة <root- ar:خ ل ف"]));
        let e = entry(
            "x",
            "ar",
            &[("ety", &[("1", "ar"), ("2", ":root"), ("3", "خ ل ف"), ("4", ":influence"), ("5", "fa:y")])],
        );
        assert_eq!(rows(&edges_of(&e)), sorted(["ar:x <root- ar:خ ل ف"]));
    }

    #[test]
    fn affixes_attach_to_the_right_owner() {
        // From Latin floccus + naucum (Latin parts belong to the Latin ancestor).
        let e = entry(
            "floccinaucinihilipilification",
            "en",
            &[
                ("der", &[("1", "en"), ("2", "la"), ("3", "flocci")]),
                ("compound", &[("1", "la"), ("2", "floccus"), ("3", "naucum")]),
                ("af", &[("1", "en"), ("2", "non-<id:not>"), ("3", "sense"), ("lang2", "fr")]),
                ("af", &[("1", "fro"), ("2", "x"), ("3", "y")]),
            ],
        );
        assert_eq!(
            rows(&edges_of(&e)),
            sorted([
                "en:floccinaucinihilipilification <derived- la:flocci",
                "en:floccinaucinihilipilification <component- en:non-",
                "en:floccinaucinihilipilification <component- fr:sense",
                "la:flocci <component?- la:floccus",
                "la:flocci <component?- la:naucum",
            ])
        );
    }

    #[test]
    fn unspecified_sources_end_the_chain() {
        let e = entry(
            "x",
            "en",
            &[
                ("bor", &[("1", "en"), ("2", "fr"), ("3", "-")]),
                ("bor", &[("1", "en"), ("2", "la"), ("3", "y")]),
                ("root", &[("1", "en"), ("2", "ine-pro"), ("3", "*h₁ey-"), ("4", "*-")]),
            ],
        );
        assert_eq!(rows(&edges_of(&e)), sorted(["en:x <borrowed- fr:?", "en:x <root- ine-pro:*h₁ey-"]));
    }

    #[test]
    fn ignores_non_relations_and_bad_entries() {
        let e = entry("x", "en", &[("ncog", &[("1", "fi"), ("2", "y")]), ("m", &[("1", "en"), ("2", "z")])]);
        assert!(edges_of(&e).is_empty());
        assert!(edges_of(&entry("", "en", &[])).is_empty());
        let e = entry("x", "en", &[("bor", &[("1", "en")])]);
        assert!(edges_of(&e).is_empty());
    }

    #[test]
    fn reads_wiktextract_json() {
        let line = r#"{"word":"free","lang":"English","lang_code":"en","pos":"adj","etymology_number":"1","x":{"y":[1]},
            "etymology_templates":[{"name":"etymon","args":{"1":"en","id":"adjective","2":":inh","3":"enm:fre","tree":1,"n":null},"expansion":""}],
            "senses":[{"glosses":["unconstrained"]}]}"#;
        let e: Entry = serde_json::from_str(line).unwrap();
        assert_eq!(rows(&edges_of(&e)), sorted(["en:free <inherited- enm:fre"]));
        assert!(e.is_lemma());
        let form: Entry = serde_json::from_str(
            r#"{"word":"pies","lang_code":"en","senses":[{"tags":["form-of","plural"],"form_of":[{"word":"pie"}]}]}"#,
        )
        .unwrap();
        assert!(!form.is_lemma());
    }
}
