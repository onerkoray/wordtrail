//! # wordtrail-core
//!
//! Turns Wiktionary entries, as extracted by
//! [wiktextract](https://github.com/tatuylonen/wiktextract), into typed
//! etymology edges: which term came from which, and how. No I/O; the
//! storage and query side lives in `wordtrail-store`.

pub mod extract;
pub mod kind;
pub mod term;

pub use extract::{Edge, Entry, Sense, Template, edges_of};
pub use kind::Kind;
pub use term::{Term, key, parse_ref, shard, simplify};
