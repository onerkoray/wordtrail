# Architecture

```
kaikki.org dump (JSON Lines, gzip) ──► wordtrail build ──► wordtrail.db (SQLite)
                                          │                     │
                     wordtrail-core ──────┤                     ├── trail / descend / relate / flows / stats
                     Entry ─► edges_of ─► Edge{child, parent,   │
                     kind, inferred}      (term identity, kinds)└── export-web ─► web/data/ (meta.json, t/NNNN.json) ─► static explorer
                                          │
                     wordtrail-store ─────┘ Builder: terms map in memory, edges staged,
                                            merged with GROUP BY, indexed, VACUUMed
```

## Principles

- **Templates, not prose.** Edges come from template arguments, which are
  structured. Prose is read for one thing only, sentence boundaries
  ([METHODOLOGY.md §4](METHODOLOGY.md#4-explicit-and-inferred-edges)).
- **Explicit and inferred stay apart.** Every edge says whether a template
  stated it or wordtrail linked it, so analyses can choose.
- **One file, rebuilt from scratch.** A database is a pure function of a
  dump and the code version. It is never patched. `meta` records both.
- **The core has no I/O.** `wordtrail-core` parses and classifies; it builds
  for WebAssembly, so the explorer can share the exact rules.

## Scale

A full English Wiktionary dump has about 10 million entries. The builder
streams them, keeps the term identity map in memory and writes edges to a
staging table, so memory grows with the number of distinct terms rather
than with the dump size.
