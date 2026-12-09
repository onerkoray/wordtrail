# Changelog

## Unreleased

### Added

- `wordtrail-core`: relation kinds, term identity keys, edges from structured etymons (`{{etymon}}`, `{{ety}}`) and prose templates, with inferred links limited to one sentence.
- `wordtrail-store`: streaming SQLite builder with edge merging and provenance; ancestry, descendant, shared-ancestor and borrowing-flow queries.
- `wordtrail` CLI: `build`, `trail`, `descend`, `relate`, `flows`, `stats`.
- Wiktionary language-code table (`data/languages.tsv`) and the script that regenerates it.
- Methodology, data format, architecture documents; CITATION.cff; NOTICE.
