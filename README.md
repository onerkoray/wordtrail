# wordtrail

<!-- project-logo -->
<img src="brand/logo.svg" alt="wordtrail logo" width="72">

[![wordtrail on crates.io](https://img.shields.io/crates/v/wordtrail)](https://crates.io/crates/wordtrail)

**A living etymology graph built from Wiktionary: where every word came
from, through which languages, and what else came from the same source.**

```console
$ wordtrail trail en:coffee
English coffee
  ← borrowed Dutch koffie
    ← borrowed Italian caffè
      ← borrowed Ottoman Turkish قهوه
        ← borrowed Arabic قهوة
          ← root Arabic ق ه ي
          ← root Arabic خ م ر
        ← derived Persian قهوه (linked from prose)
          ← borrowed Arabic قهوة …
  ← root Arabic ق ه ي …

$ wordtrail relate en:night fr:nuit
Proto-Indo-European *nókʷts — 5 step(s) from en:night, 5 from fr:nuit

$ wordtrail flows --from ota --limit 4
    loans  into                         ← from
     1367  Romanian                     ← Ottoman Turkish
     1201  Serbo-Croatian               ← Ottoman Turkish
      655  Albanian                     ← Ottoman Turkish
      650  Macedonian                   ← Ottoman Turkish
```

English Wiktionary holds the largest body of etymology ever written down
openly, in thousands of languages, and it is revised every day. Earlier
attempts to make it a graph froze: Etymological WordNet (de Melo, 2014) was
built once, and the most complete open dataset,
[etymology-db](https://github.com/droher/etymology-db), was last generated
in December 2023. wordtrail is built to be rebuilt. One command turns
the current dump into a queryable graph in minutes, and every edge says
whether Wiktionary stated it or wordtrail inferred it.

> **Status: v0.1, pre-release.** The first full build used the kaikki.org
> export labelled 30 October 2026 (11,071,391 entries). Kaikki lists that
> extraction date separately from its underlying 1 October 2026 English
> Wiktionary dump ([producer metadata](https://kaikki.org/dictionary/rawdata.html)).
> It took about six minutes on two CPU cores and produced **4,937,883 typed
> edges** between 10,934,553 terms in 7,224 languages. 96% of the edges are stated directly by
> Wiktionary templates; the other 4% are marked as inferred. Edge precision
> has not been measured yet: the 300-edge review sheet is in
> [validation/](validation/) ([plan](docs/METHODOLOGY.md#7-validation-plan)).
> The database is published as release
> [`data-2026-10-30`](https://github.com/onerkoray/wordtrail/releases/tag/data-2026-10-30)
> (367 MB gzipped, SHA-256 alongside).

## What is in the graph

| Relation | Edges | Inferred |
|---|---:|---:|
| component (affixes, compound members) | 2,768,251 | 9,484 |
| cognate | 642,820 | 0 |
| inherited | 466,408 | 61,041 |
| borrowed | 429,903 | 1,318 |
| derived | 327,351 | 113,267 |
| surface analysis | 76,662 | 73 |
| root | 61,226 | 0 |
| doublet, learned borrowing, blend, calque, clipping, … | 165,262 | 510 |

*Inferred* edges come from the prose chains Wiktionary writes as "From
Middle English *crowe*, from Old English *crāwe*…", where each template names
only the entry's language. wordtrail links consecutive sources only while
the text keeps saying "from" within one sentence, and never for entries
that state their sources with structured `{{etymon}}` templates
([methodology](docs/METHODOLOGY.md#4-explicit-and-inferred-edges)).

## In the browser

[`web/`](web/) is a static explorer: pick a language, type a word, and see
its trail; open *Compare* to find the nearest shared ancestor of two words.
It has no server. `wordtrail export-web` precomputes the trails of every
lemma with an etymology in 35 major and classical languages (about 1.4
million) into 1,024 JSON shards, and the page fetches one shard per lookup.
Diacritics can be left out when typing. It will be served at
wordtrail.korayoner.dev, rebuilt on each data release.

## Coverage

An edge that is missing means Wiktionary does not state it, not that the
words are unrelated. `wordtrail coverage` shows, per language, how many
lemmas (inflected-form entries left out) have at least one recorded
etymology:

| Language | Lemmas | With etymology |
|---|---:|---:|
| English | 889,101 | 47.3% |
| Finnish | 177,921 | 88.9% |
| German | 98,428 | 67.8% |
| Turkish | 27,610 | 66.6% |
| Ottoman Turkish | 8,446 | 81.3% |
| Japanese | 174,492 | 11.9% |
| Arabic | 171,839 | 6.0% |
| Chinese | 308,710 | 3.0% |

Read every count next to its language's coverage. Chinese characters, for
example, carry their history in glyph-origin sections, which wordtrail
does not read.

## Commands

| | |
|---|---|
| `wordtrail build --input dump.jsonl.gz --db wordtrail.db` | build from a [kaikki.org](https://kaikki.org) wiktextract dump (or `-` for a stream) |
| `wordtrail trail en:crow` | ancestry as a tree, back to reconstructed roots |
| `wordtrail descend ine-pro:*ph₂tḗr` | what descends from a term |
| `wordtrail relate en:father de:Vater` | nearest shared ancestor and the distance from each |
| `wordtrail flows --into en` / `--from fr` | borrowing between languages |
| `wordtrail coverage` | per language: lemmas, and how many have a recorded etymology |
| `wordtrail sample --out sheet.csv` | a reproducible stratified sample of edges, each with the Wiktionary page that states it, for checking |
| `wordtrail export-web --out web/data` | the explorer's data: precomputed trails in JSON shards |
| `wordtrail stats` | size and provenance of a database |

Every command except `build` takes `--db` (default `wordtrail.db`).
`trail`, `descend`, `flows` and `coverage` also take `--json`.

## Quick start

```sh
cargo install --locked wordtrail --version 0.1.0
wordtrail --version
```

Build the example database from a dictionary dump.

```sh
curl -L https://kaikki.org/dictionary/raw-wiktextract-data.jsonl.gz | gunzip \
  | wordtrail build --input - --db wordtrail.db --source "kaikki.org dump of <date>"

wordtrail trail en:yogurt
```

The full build streams about 3 GB of compressed download and writes a
database of about 1 GB. A monthly build publishes a
[release](https://github.com/onerkoray/wordtrail/releases) (`data-YYYY-MM-DD`)
only when the export-date tag is new. Dataset versions are archived on
Zenodo: [all versions (concept DOI)](https://doi.org/10.5281/zenodo.25034692)
and [the 2026-10-30 version](https://doi.org/10.5281/zenodo.25034693).

## How it works

1. **Read templates, not prose.** wiktextract records every etymology
   template with its arguments. `{{inh|en|enm|crowe}}`,
   `{{bor|en|nl|koffie}}`, `{{af|en|non-|sense}}` and the structured
   `{{etymon|en|:inh|enm:crowe}}` become typed edges.
2. **Identify terms the way Wiktionary titles pages.** `la:dīcō` and
   `la:dico` are one term. Reconstructions are keyed without their asterisk.
   Unknown sources ("from French") stay language-level.
3. **Keep provenance.** Each edge records whether it is explicit or
   inferred and how many statements support it. Each database records the
   dump it came from.

Details: [docs/METHODOLOGY.md](docs/METHODOLOGY.md) ·
database layout: [docs/DATA.md](docs/DATA.md) ·
design: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) ·
plans: [ROADMAP.md](ROADMAP.md).

## Licence and credit

Code: [Apache-2.0](LICENSE). Databases built by wordtrail are derived from
English Wiktionary and are licensed CC BY-SA 4.0. Credit
**Wiktionary contributors** ([NOTICE](NOTICE)). The extraction is by
[wiktextract](https://github.com/tatuylonen/wiktextract) and
[kaikki.org](https://kaikki.org) (Ylonen, LREC 2022). To cite wordtrail,
see [CITATION.cff](CITATION.cff).

Source code · Software Heritage [`swh:1:rev:6929aee2f9cca08ba4a9dbcc3c19d960ff5133b1`](https://archive.softwareheritage.org/swh:1:rev:6929aee2f9cca08ba4a9dbcc3c19d960ff5133b1/)

Built by [Koray Öner](https://korayoner.dev/koray-oner/).
