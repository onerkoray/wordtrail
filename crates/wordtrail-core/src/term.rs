//! Terms and their identity.
//!
//! A term is a word form in a language. Two mentions refer to the same term
//! when they have the same language code and the same *key*. The key is the
//! form as Wiktionary would title its page: inline modifiers removed, the
//! reconstruction asterisk dropped, and, for languages whose page titles omit
//! them, diacritics such as Latin vowel-length marks removed (`dīcō` and
//! `dico` are one term).

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// A word form in a language. An empty `form` stands for "an unspecified
/// term in this language" ("borrowed from French").
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Term {
    pub lang: String,
    pub form: String,
}

impl Term {
    pub fn new(lang: &str, form: &str) -> Term {
        Term { lang: lang.trim().to_owned(), form: clean_form(form) }
    }

    /// The identity key of the form (see the module docs).
    pub fn key(&self) -> String {
        key(&self.lang, &self.form)
    }

    pub fn is_unspecified(&self) -> bool {
        self.form.is_empty()
    }
}

impl std::fmt::Display for Term {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.form.is_empty() { write!(f, "{}:?", self.lang) } else { write!(f, "{}:{}", self.lang, self.form) }
    }
}

/// Removes inline modifiers (`term<id:x>`, `term<t:gloss>`), wiki link
/// brackets and surrounding space. `-` and `?` (Wiktionary's "unknown") become
/// the empty form.
pub fn clean_form(form: &str) -> String {
    let mut out = String::with_capacity(form.len());
    let mut depth = 0usize;
    for c in form.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            '[' | ']' if depth == 0 => {}
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.trim();
    if matches!(out.trim_start_matches('*'), "" | "-" | "?" | "—") { String::new() } else { out.to_owned() }
}

/// Combining marks a language's page titles leave out. An approximation of
/// the `entry_name` rules in Wiktionary's language data, covering the
/// languages where it matters most for linking; see docs/METHODOLOGY.md.
fn stripped_marks(lang: &str) -> &'static [(char, char)] {
    const LATIN: &[(char, char)] = &[('\u{0304}', '\u{0304}'), ('\u{0306}', '\u{0306}'), ('\u{0308}', '\u{0308}')];
    const OLD_ENGLISH: &[(char, char)] = &[('\u{0304}', '\u{0304}'), ('\u{0307}', '\u{0307}')];
    const ANCIENT_GREEK: &[(char, char)] = &[('\u{0304}', '\u{0304}'), ('\u{0306}', '\u{0306}')];
    const ARABIC_SCRIPT: &[(char, char)] =
        &[('\u{064B}', '\u{0652}'), ('\u{0670}', '\u{0670}'), ('\u{0640}', '\u{0640}')];
    const HEBREW: &[(char, char)] = &[('\u{0591}', '\u{05C7}')];
    const EAST_SLAVIC: &[(char, char)] = &[('\u{0300}', '\u{0301}')];
    const SERBO_CROATIAN: &[(char, char)] =
        &[('\u{0300}', '\u{0302}'), ('\u{0304}', '\u{0304}'), ('\u{030F}', '\u{030F}'), ('\u{0311}', '\u{0311}')];
    const LITHUANIAN: &[(char, char)] = &[('\u{0300}', '\u{0301}'), ('\u{0303}', '\u{0303}')];
    match lang {
        l if l == "la" || l.starts_with("la-") || l == "itc-ola" => LATIN,
        "ang" => OLD_ENGLISH,
        "grc" => ANCIENT_GREEK,
        "ar" | "fa" | "ur" | "ps" | "ota" | "ckb" | "ug" | "sd" | "arz" | "apc" | "acm" => ARABIC_SCRIPT,
        "he" | "hbo" | "yi" => HEBREW,
        "ru" | "uk" | "be" | "bg" | "rue" | "orv" | "mk" => EAST_SLAVIC,
        "sh" | "sr" | "hr" | "bs" | "sl" | "cnr" => SERBO_CROATIAN,
        "lt" => LITHUANIAN,
        _ => &[],
    }
}

/// The identity key of `form` in `lang`.
pub fn key(lang: &str, form: &str) -> String {
    let form = clean_form(form);
    let form = form.strip_prefix('*').unwrap_or(&form);
    let marks = stripped_marks(lang);
    if marks.is_empty() {
        return form.nfc().collect();
    }
    form.nfd().filter(|c| !marks.iter().any(|(a, b)| (*a..=*b).contains(c))).nfc().collect()
}

/// A forgiving lookup form: the key with every combining mark (Latin,
/// Greek, Cyrillic accents; Arabic and Hebrew vowel points) removed, the
/// asterisk dropped, and lower-cased. Several terms can share it (`Rom` and
/// `rom`); it is only used to find candidates, never as identity. The
/// explorer computes the same in JavaScript (`web/app.js`).
pub fn simplify(form: &str) -> String {
    let form = clean_form(form);
    let form = form.strip_prefix('*').unwrap_or(&form);
    form.nfd()
        .filter(|c| !matches!(*c, '\u{0300}'..='\u{036F}' | '\u{0591}'..='\u{05C7}' | '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}'))
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .nfc()
        .collect()
}

/// The explorer shard of a lookup: FNV-1a (32-bit) of `lang:simplified`
/// modulo `shards`.
pub fn shard(lang: &str, simplified: &str, shards: u32) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in lang.bytes().chain(std::iter::once(b':')).chain(simplified.bytes()) {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h % shards
}

/// Parses an `{{etymon}}` term reference: `lang:term<modifiers>`, or just
/// `term` (then in `default_lang`). Returns `None` for an empty reference.
pub fn parse_ref(reference: &str, default_lang: &str) -> Option<Term> {
    let r = reference.trim();
    if r.is_empty() {
        return None;
    }
    // A language prefix is a code before the first ':' that looks like one
    // (`en`, `la-new`, `gem-pro`, `LL.`); terms may contain ':' too.
    if let Some((prefix, rest)) = r.split_once(':') {
        let looks_like_code = !prefix.is_empty()
            && prefix.len() <= 16
            && prefix.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && prefix.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
        if looks_like_code && !rest.is_empty() {
            let t = Term::new(prefix, rest);
            return (!t.is_unspecified()).then_some(t);
        }
    }
    let t = Term::new(default_lang, r);
    (!t.is_unspecified()).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_forms() {
        assert_eq!(clean_form("dixionare<id:dictionary>"), "dixionare");
        assert_eq!(clean_form(" [[mare]] "), "mare");
        assert_eq!(clean_form("-"), "");
        assert_eq!(clean_form("*-"), "");
        assert_eq!(clean_form("a<t:x<y>>b"), "ab");
    }

    #[test]
    fn keys_follow_page_titles() {
        assert_eq!(key("la", "dīcō"), "dico");
        assert_eq!(key("la-med", "dictiōnārium"), "dictionarium");
        assert_eq!(key("ang", "ċīese"), "ciese");
        assert_eq!(key("gem-pro", "*krēaną"), "krēaną", "proto-languages keep their diacritics");
        assert_eq!(key("ru", "сло́во"), "слово");
        assert_eq!(key("grc", "λόγος"), "λόγος", "Greek accents are part of the title");
        assert_eq!(key("ar", "كِتَاب"), "كتاب");
        assert_eq!(key("en", "café"), "café");
        // Precomposed and decomposed input give the same key.
        assert_eq!(key("fr", "cafe\u{0301}"), key("fr", "café"));
    }

    #[test]
    fn simplifies_for_lookup() {
        assert_eq!(simplify("*krēǭ"), "kreo");
        assert_eq!(simplify("Krähe"), "krahe");
        assert_eq!(simplify("كِتَاب"), "كتاب");
        assert_eq!(simplify("İstanbul"), "istanbul");
        // Test vectors shared with web/app.js.
        assert_eq!(shard("en", "coffee", 512), 0x506c_ca7c % 512);
        assert_eq!(shard("tr", "kahve", 512), shard("tr", &simplify("Kahve"), 512));
    }

    #[test]
    fn parses_references() {
        assert_eq!(parse_ref("enm:crowe<id:bird>", "en"), Some(Term::new("enm", "crowe")));
        assert_eq!(parse_ref("la-new:encyclopaedīa<id:x>", "en"), Some(Term::new("la-new", "encyclopaedīa")));
        assert_eq!(parse_ref("non-<id:not>", "en"), Some(Term::new("en", "non-")));
        assert_eq!(parse_ref("LL.:abbreviare", "en"), Some(Term::new("LL.", "abbreviare")));
        assert_eq!(parse_ref("", "en"), None);
        assert_eq!(parse_ref("ine-pro:-", "en"), None);
        assert_eq!(Term::new("fr", "").to_string(), "fr:?");
    }
}
