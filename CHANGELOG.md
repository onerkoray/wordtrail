# Changelog

## Unreleased

### Changed

- The page follows the korayoner.dev site kit (scripts/kit/): one head with canonical address, theme colours, a favicon set (SVG, ICO, 96 px PNG, touch icon) and a social card (og.png); the family logo tile; a footer with the licence, the source and the other projects. CI checks that the page still matches the kit.

### Added

- Software releases (`v*`) are archived on Zenodo by `software.yml` as a software record of their own; the GitHub integration, which archives data releases as software too, is retired. Deposit uploads stream in blocks and retry (the 367 MB database outlasted the socket timeout as one write).
- Each published database is deposited on Zenodo as a new version of one dataset record (`scripts/zenodo_deposit.py`, tested against a fake of the deposit API); drafts until `ZENODO_PUBLISH` is turned on.
- Browser explorer (`web/`) and `wordtrail export-web`: trails of every lemma with an etymology in 35 languages, precomputed into 1,024 JSON shards with a shared node table each; lookups forgive missing diacritics; compare two words for their nearest shared ancestor. The site workflow builds it on the newest data release.
- Monthly build workflow publishes `data-YYYY-MM-DD` releases (gzipped database, SHA-256, stats, coverage and borrowing flows in the notes), named after the dump's date and skipped when that dump is already published.
- `wordtrail-core`: relation kinds, term identity keys, edges from structured etymons (`{{etymon}}`, `{{ety}}`) and prose templates, with inferred links limited to one sentence.
- `wordtrail-store`: streaming SQLite builder with edge merging and provenance; ancestry, descendant, shared-ancestor and borrowing-flow queries.
- `wordtrail` CLI: `build`, `trail`, `descend`, `relate`, `flows`, `stats`.
- Provenance: each edge records an entry that states it (`via`); terms record whether they have a lemma entry (`is_lemma`).
- `coverage` (lemmas with a recorded etymology, per language) and `sample` (a reproducible stratified review sheet with the page to check each edge); the first sheet is in `validation/`.
- Arabic roots (`ar-root`, `ar-rootbox`, `:root`) and the etymon keywords `:from`, `:uder`, `:denominal`, `:deverbal`, `:univ`, `:ellipsis`; sources before any keyword count as derived.
- Wiktionary language-code table (`data/languages.tsv`) and the script that regenerates it.
- Methodology, data format, architecture documents; CITATION.cff; NOTICE.
