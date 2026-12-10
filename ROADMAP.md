# Roadmap

## v0.1 — foundations (this release)

- [x] Typed relations from structured etymons and prose templates, explicit vs inferred
- [x] Term identity following Wiktionary page titles for the languages where it matters most
- [x] SQLite graph with provenance; `trail`, `descend`, `relate`, `flows`, `stats`
- [x] First full build from the complete English Wiktionary dump

## v0.2 — first data release

- [x] Monthly rebuild following kaikki.org dumps, published as releases `data-YYYY-MM-DD`
- [x] A DOI for each release (Zenodo dataset record [10.5281/zenodo.25034692](https://doi.org/10.5281/zenodo.25034692))
- [x] Per-language coverage report (`wordtrail coverage`) and a reproducible 300-edge review sheet ([validation/](validation/))
- [ ] Review the sheet and publish per-stratum precision ([METHODOLOGY.md §7](docs/METHODOLOGY.md#7-validation-plan))
- [ ] Entry-name rules generated from Wiktionary's language data instead of the built-in list
- [ ] Sense-level nodes from structured etymon ids

## v0.3 — the explorer

- [x] Static explorer (`web/`): a word's trail and the nearest shared ancestor of two words, from precomputed shards
- [ ] Serve it at wordtrail.korayoner.dev
- [ ] Borrowing-flow map between languages and families, with coverage beside every number
- [ ] Change between monthly builds: which etymologies were added or revised

## Later

- [ ] Other Wiktionary editions (kaikki.org publishes several)
- [ ] Dates from `{{etydate}}` and first attestations, for trails in time
