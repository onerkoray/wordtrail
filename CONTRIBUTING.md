# Contributing

Useful contributions, in order of value:

1. **Wrong edges.** Open an issue with the trail (`wordtrail trail …`), the
   edge that is wrong, and the Wiktionary page. If Wiktionary itself is wrong,
   fixing it there fixes the next build for everyone.
2. **Entry-name rules** for languages whose page titles drop diacritics and
   are missing from `term.rs`.
3. **Template coverage**: etymology templates that carry a relation but are
   not in `kind.rs`.

Before a pull request:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Changes to extraction rules must come with a test in `extract.rs` built from
a real entry, quoted with its page name.
