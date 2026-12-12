# Methodology

wordtrail turns the etymology sections of English Wiktionary into a typed
graph: *term A comes from term B, by relation R*. This document defines what
a term is, which statements become edges, which edges are inferred, and what
the graph can and cannot say. The rules are implemented in
`wordtrail-core` (`term.rs`, `kind.rs`, `extract.rs`); where the text and the
code disagree, it is a bug.

## 1. Source

The input is the JSON Lines extraction of English Wiktionary published by
[kaikki.org](https://kaikki.org), produced with
[wiktextract](https://github.com/tatuylonen/wiktextract) (Ylonen,
*Wiktextract: Wiktionary as Machine-Readable Structured Data*, LREC 2022).
It covers entries in every language that English Wiktionary describes. For
each entry wiktextract records the etymology prose and every template call
in it, with its arguments. wordtrail reads only the arguments, never the
rendered prose, except to find sentence boundaries (§4).

Each database records the dump it was built from (`meta.source`). The
language table is generated from Wiktionary's own code modules
([`crates/wordtrail-cli/data/languages.tsv`](../crates/wordtrail-cli/data/languages.tsv)).

## 2. Terms

A **term** is a word form in a language, identified by the language code
and a **key**: the form as Wiktionary titles its page.

- Inline modifiers (`crowe<id:bird>`) and link brackets are removed.
- The reconstruction asterisk is not part of the key (`*krēǭ` → `krēǭ`); the
  language code (`gem-pro`) already marks reconstructions.
- Diacritics that a language's page titles leave out are removed: Latin
  vowel length (`dīcō` = `dico`), Old English length and palatal dots,
  Ancient Greek length marks, Arabic-script and Hebrew vowel points,
  stress marks in East Slavic languages, Bulgarian and Macedonian, tone
  marks in Serbo-Croatian, Slovene and Lithuanian. This approximates the
  per-language `entry_name` rules in Wiktionary's language data. Languages
  not listed keep their forms unchanged.
- `-` and `?` stand for "unknown" and give an **unspecified term** of the
  language (`fr:?`, "borrowed from French"). Unspecified terms keep a
  borrowing in the language-to-language counts without inventing a word.

Homographs in one language share a term: the noun and the verb *crow* are
one node. Sense-level identity, using the `id` parameters of structured
etymons, is on the roadmap.

## 3. Relations

| Kind | From templates | Followed by `trail` | Counted as borrowing |
|---|---|---|---|
| inherited | `inh`, `inh+`, `:inh` | ✓ | |
| borrowed | `bor`, `bor+`, `:bor` | ✓ | ✓ |
| learned / semi-learned / orthographic / unadapted borrowing | `lbor`, `slbor`, `obor`, `ubor` | ✓ | ✓ |
| calque, partial calque, semantic loan, phono-semantic matching | `cal`, `pcal`, `sl`, `psm` | ✓ | ✓ |
| derived | `der`, `der+`, `:der`, `:from`, `:uder`, `:denominal`, `:deverbal`; an etymon source with no keyword | ✓ | |
| component | `af`, `affix`, `prefix`, `suffix`, `confix`, `compound`, `:af`, `:univ` | ✓ | |
| blend, clipping, back-formation, abbreviation | `blend`, `clipping`, `:ellipsis`, `back-form`, `abbrev` | ✓ | |
| root | `root`, `:root`, `ar-root`, `ar-rootbox` (Arabic roots, keyed as the root page: radicals separated by spaces) | ✓ | |
| surface analysis | `surf`, `:afeq` | | |
| doublet | `doublet` | | |
| cognate | `cog` | | |

Mentions (`m`, `l`), non-cognates (`noncog`, `ncog`) and influence
(`:influence`) are not relations of descent and are ignored.

## 4. Explicit and inferred edges

English Wiktionary states etymology in two ways.

**Structured etymons** (`{{etymon}}`, `{{ety}}`) name an entry's immediate
sources, each with a keyword: `{{etymon|en|:inh|enm:crowe<id:bird>}}`. The
next step back is stated on the source's own entry. Every edge from these
templates is **explicit**.

**Prose templates** sit inside sentences: "From Middle English
{{inh|en|enm|crowe}}, from Old English {{inh|en|ang|crāwe}}…". Each one
names the *entry's* language as its first argument, so the text says *crow
← crowe* and *crow ←…← crāwe*, but never writes *crowe ← crāwe* directly.
wordtrail links consecutive sources in order: the first to the entry, each
later one to the source before it. These links are **inferred**
(`inferred = 1`, shown as "linked from prose"). Two rules limit inference:

1. **Only while the prose says "from".** Two sources are linked when the
   text between them contains the word *from* ("…, from Old English…") or
   the second template's own text starts with it ("borrowed from Latin…"),
   and there is no sentence break (full stop, semicolon, line break) between
   them, and no *or*, *either* or *and* ("either from X, or from Y" names
   alternatives, not a line of descent). ", cognate with English *father*" or "…*\*gerh₂-*. The noun is from
   Middle English *crowe*" ends the chain. When a template's text cannot be
   located in the prose, the order alone is used.
2. **Structured entries are not inferred.** An entry with structured
   etymons gets no inferred links. Its sources' entries state the deeper
   steps explicitly.

An unspecified source ("from French") ends the chain, since there is
nothing to link onward. Components (`af`, `compound`) attach to the entry
when their language is the entry's language. Otherwise they attach to the
most recent source in that language ("from Latin *flocci*, from *floccus* +
*naucum*"), and that link is inferred.

When the same edge is stated several times, it is stored once with the
number of statements (`sources`). It is marked explicit if any statement was
explicit.

## 5. What the queries mean

- **trail**: breadth-first ancestry over every relation in the "followed"
  column, to a depth limit. A trail can branch (components, several
  sources) and can reach the same ancestor by two paths.
- **descend**: the same in reverse.
- **relate**: the shared ancestors with the smallest total distance from
  both terms.
- **flows**: the number of borrowing edges from one language into another.
  These are counts of *edges in Wiktionary*, so they measure documented
  borrowing in the dictionary, not the share of a lexicon. English, the
  best-covered language, is over-represented.

## 6. Known limitations

- **Coverage follows Wiktionary.** Languages and periods with few editors
  have few etymologies. An absent edge means "not stated", not "not
  related".
- **Homographs share a node** (§2), so one trail can mix the histories of
  two words spelled alike.
- **Entry-name rules are approximated** for the languages listed in §2.
  Elsewhere a form written with optional diacritics in one place and without
  them in another becomes two terms.
- **Inferred links can still be wrong** when one sentence describes two
  histories. They are marked so that analyses can exclude them.
- **Etymology-only languages** (Medieval Latin `la-med`, New Latin
  `la-new`) are kept as separate codes, as Wiktionary uses them, not merged
  into their parent language.

## 7. Validation plan

Before the first data release:

1. Hand-check a stratified sample of 300 edges (explicit / inferred × five
   relation groups, 30 each) against the Wiktionary pages, and publish the
   sample with per-stratum precision. `wordtrail sample --seed 1` draws it
   reproducibly, and each row names the page that states the edge.
2. Compare borrowing counts with the published per-language figures of
   EtymDB 2.0 (Fourrier and Sagot, LREC 2020) and of the 2023 etymology-db
   dataset, and explain the differences.
3. Report the share of entries with an etymology, per language
   (`wordtrail coverage`), so that coverage can be read next to every
   count.
