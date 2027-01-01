# The database

`wordtrail build` writes one SQLite file. Its layout is versioned by
`meta.schema_version` (currently **1**).

```sql
meta(key TEXT PRIMARY KEY, value TEXT)            -- source dump, schema and tool version
languages(code TEXT PRIMARY KEY, name, kind)      -- kind: language | etymology | family | entry
terms(id INTEGER PRIMARY KEY, lang, key, form,    -- one row per (lang, key)
      has_entry INTEGER,                          -- 1 when the term has its own Wiktionary entry
      is_lemma INTEGER)                           -- 1 when one of its entries is not only an inflected form
edges(child, parent, kind, inferred, sources, via) -- PRIMARY KEY (child, parent, kind)
```

- `terms.form` is the entry's page title when the term has an entry,
  otherwise the first form seen in a reference. `terms.key` is the identity
  key ([METHODOLOGY.md §2](METHODOLOGY.md#2-terms)). An empty form is an
  unspecified term of the language.
- `edges.kind` is one of the relation names in
  [METHODOLOGY.md §3](METHODOLOGY.md#3-relations). `inferred = 1` marks links
  made from the order of prose templates (§4). `sources` counts how many
  statements gave the edge. `via` is the term of an entry whose etymology
  states it (an explicit statement when there is one), so every edge can
  be checked against a page.
- `languages.kind = 'entry'` marks codes found only in the dump, not in the
  bundled table.

Example: everything English borrowed from Ottoman Turkish, with the source
form:

```sql
SELECT c.form, p.form FROM edges e
JOIN terms c ON c.id = e.child JOIN terms p ON p.id = e.parent
WHERE c.lang = 'en' AND p.lang = 'ota' AND e.kind = 'borrowed';
```

## Releases

A monthly build uses the newest kaikki.org extraction and publishes a
GitHub release `data-YYYY-MM-DD` only when the tag is new. The date is
derived from the export's HTTP Last-Modified header, not the underlying
Wiktionary dump date. Kaikki's [producer metadata](https://kaikki.org/dictionary/rawdata.html)
lists the 30 October 2026 extraction and its 1 October 2026 dump separately.
The existing tag and archived file identifiers remain unchanged. Each
release contains `wordtrail-YYYY-MM-DD.db.gz` and its SHA-256 checksum,
with statistics, coverage and borrowing flows in the release notes.

A newly published release is eligible for automatic deposit on Zenodo as
a new version of one dataset record. An existing release tag is skipped;
the separate manual Zenodo workflow handles backfill or explicit retries.
The dataset record uses versioned DOIs:
[10.5281/zenodo.25034692](https://doi.org/10.5281/zenodo.25034692) (all
versions; `data-2026-10-30` is
[10.5281/zenodo.25034693](https://doi.org/10.5281/zenodo.25034693)). Software releases (`v*` tags) are
archived as a separate software record by `.github/workflows/software.yml`.
Zenodo's GitHub integration is not used, because it would archive every
data release as a software version.

## Licence

A database is derived from English Wiktionary and is released under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Credit
"Wiktionary contributors" and link to https://en.wiktionary.org, as
[NOTICE](../NOTICE) says. The code that builds it is Apache-2.0.
