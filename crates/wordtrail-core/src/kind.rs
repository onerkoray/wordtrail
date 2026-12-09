//! The kinds of etymological relation wordtrail distinguishes.
//!
//! The vocabulary follows Wiktionary's etymology templates and glossary
//! (<https://en.wiktionary.org/wiki/Appendix:Glossary>), so that every edge
//! can be traced back to the template that produced it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Passed down within one line of descent (Old English → Middle English).
    Inherited,
    /// Taken from another language.
    Borrowed,
    /// Borrowed from a classical language by learned (written) means.
    LearnedBorrowing,
    /// Partly learned, partly inherited.
    SemiLearnedBorrowing,
    /// Borrowed in its written form.
    OrthographicBorrowing,
    /// Borrowed without adaptation to the borrowing language.
    UnadaptedBorrowing,
    /// Loan translation: the parts translated one by one.
    Calque,
    PartialCalque,
    /// A new sense taken from a word in another language.
    SemanticLoan,
    PhonoSemanticMatching,
    /// Derived, without saying how (the generic relation).
    Derived,
    /// A part the word was formed from (affix, compound member).
    Component,
    /// Parts it can be analysed into today, not necessarily its history.
    SurfaceAnalysis,
    Blend,
    Clipping,
    BackFormation,
    Abbreviation,
    /// Descends from the same source by a different path.
    Doublet,
    /// Shares an ancestor (in another language).
    Cognate,
    /// Built on a reconstructed root.
    Root,
}

impl Kind {
    /// Relations that say where a word came from: the ones a trail follows.
    pub fn is_ancestry(self) -> bool {
        !matches!(self, Kind::SurfaceAnalysis | Kind::Doublet | Kind::Cognate)
    }

    /// Relations that cross from one language into another by contact.
    pub fn is_borrowing(self) -> bool {
        matches!(
            self,
            Kind::Borrowed
                | Kind::LearnedBorrowing
                | Kind::SemiLearnedBorrowing
                | Kind::OrthographicBorrowing
                | Kind::UnadaptedBorrowing
                | Kind::Calque
                | Kind::PartialCalque
                | Kind::SemanticLoan
                | Kind::PhonoSemanticMatching
        )
    }

    /// Relations that continue an "X, from Y, from Z" chain in prose.
    pub fn chains(self) -> bool {
        matches!(
            self,
            Kind::Inherited
                | Kind::Borrowed
                | Kind::LearnedBorrowing
                | Kind::SemiLearnedBorrowing
                | Kind::OrthographicBorrowing
                | Kind::UnadaptedBorrowing
                | Kind::Derived
                | Kind::Calque
                | Kind::PartialCalque
                | Kind::SemanticLoan
                | Kind::PhonoSemanticMatching
        )
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Inherited => "inherited",
            Kind::Borrowed => "borrowed",
            Kind::LearnedBorrowing => "learned_borrowing",
            Kind::SemiLearnedBorrowing => "semi_learned_borrowing",
            Kind::OrthographicBorrowing => "orthographic_borrowing",
            Kind::UnadaptedBorrowing => "unadapted_borrowing",
            Kind::Calque => "calque",
            Kind::PartialCalque => "partial_calque",
            Kind::SemanticLoan => "semantic_loan",
            Kind::PhonoSemanticMatching => "phono_semantic_matching",
            Kind::Derived => "derived",
            Kind::Component => "component",
            Kind::SurfaceAnalysis => "surface_analysis",
            Kind::Blend => "blend",
            Kind::Clipping => "clipping",
            Kind::BackFormation => "back_formation",
            Kind::Abbreviation => "abbreviation",
            Kind::Doublet => "doublet",
            Kind::Cognate => "cognate",
            Kind::Root => "root",
        }
    }

    pub const ALL: [Kind; 20] = [
        Kind::Inherited,
        Kind::Borrowed,
        Kind::LearnedBorrowing,
        Kind::SemiLearnedBorrowing,
        Kind::OrthographicBorrowing,
        Kind::UnadaptedBorrowing,
        Kind::Calque,
        Kind::PartialCalque,
        Kind::SemanticLoan,
        Kind::PhonoSemanticMatching,
        Kind::Derived,
        Kind::Component,
        Kind::SurfaceAnalysis,
        Kind::Blend,
        Kind::Clipping,
        Kind::BackFormation,
        Kind::Abbreviation,
        Kind::Doublet,
        Kind::Cognate,
        Kind::Root,
    ];

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// The relation a classic etymology template expresses.
    pub fn of_template(name: &str) -> Option<Kind> {
        Some(match name {
            "inh" | "inh+" | "inh-lite" | "inherited" => Kind::Inherited,
            "bor" | "bor+" | "bor-lite" | "borrowed" => Kind::Borrowed,
            "lbor" | "learned borrowing" => Kind::LearnedBorrowing,
            "slbor" | "semi-learned borrowing" => Kind::SemiLearnedBorrowing,
            "obor" | "orthographic borrowing" => Kind::OrthographicBorrowing,
            "ubor" | "unadapted borrowing" => Kind::UnadaptedBorrowing,
            "cal" | "cal+" | "calque" => Kind::Calque,
            "pcal" | "pcal+" | "partial calque" => Kind::PartialCalque,
            "sl" | "sl+" | "semantic loan" => Kind::SemanticLoan,
            "psm" | "psm+" | "phono-semantic matching" => Kind::PhonoSemanticMatching,
            "der" | "der+" | "der-lite" | "derived" => Kind::Derived,
            "af" | "affix" | "pre" | "prefix" | "suf" | "suffix" | "con" | "confix" | "infix" | "circumfix" | "com"
            | "com+" | "compound" => Kind::Component,
            "surf" | "surface analysis" => Kind::SurfaceAnalysis,
            "blend" | "blend of" => Kind::Blend,
            "clip" | "clipping" | "clipping of" => Kind::Clipping,
            "bf" | "back-form" | "back-formation" => Kind::BackFormation,
            "abbrev" | "abbreviation" => Kind::Abbreviation,
            "dbt" | "doublet" => Kind::Doublet,
            "cog" | "cognate" => Kind::Cognate,
            "root" | "ar-root" | "ar-rootbox" => Kind::Root,
            _ => return None,
        })
    }

    /// The relation an `{{etymon}}` / `{{ety}}` keyword (`:inh`, `:bor`…)
    /// expresses. Modifiers (`:inh<ref:…>`) are ignored.
    pub fn of_keyword(keyword: &str) -> Option<Kind> {
        let k = keyword.trim_start_matches(':');
        let k = k.split('<').next().unwrap_or(k).trim();
        Some(match k {
            "inh" => Kind::Inherited,
            "bor" => Kind::Borrowed,
            "lbor" => Kind::LearnedBorrowing,
            "slbor" => Kind::SemiLearnedBorrowing,
            "obor" => Kind::OrthographicBorrowing,
            "ubor" => Kind::UnadaptedBorrowing,
            "cal" | "calque" => Kind::Calque,
            "pcal" => Kind::PartialCalque,
            "sl" => Kind::SemanticLoan,
            "psm" => Kind::PhonoSemanticMatching,
            "der" | "from" | "uder" | "denominal" | "deverbal" | "deadj" => Kind::Derived,
            "root" => Kind::Root,
            "univ" | "univerbation" => Kind::Component,
            "ellipsis" => Kind::Clipping,
            "af" | "affix" | "com" | "compound" => Kind::Component,
            "afeq" | "surf" => Kind::SurfaceAnalysis,
            "blend" => Kind::Blend,
            "clip" | "clipping" => Kind::Clipping,
            "bf" | "back-form" => Kind::BackFormation,
            "abbr" | "abbrev" => Kind::Abbreviation,
            "dbt" | "doublet" => Kind::Doublet,
            "cog" => Kind::Cognate,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for k in Kind::ALL {
            assert_eq!(Kind::parse(k.as_str()), Some(k));
            assert_eq!(serde_json::to_string(&k).unwrap(), format!("\"{}\"", k.as_str()));
        }
    }

    #[test]
    fn templates_and_keywords() {
        assert_eq!(Kind::of_template("bor+"), Some(Kind::Borrowed));
        assert_eq!(Kind::of_template("lbor"), Some(Kind::LearnedBorrowing));
        assert_eq!(Kind::of_template("ncog"), None, "non-cognates are not relations");
        assert_eq!(Kind::of_template("m"), None);
        assert_eq!(Kind::of_keyword(":inh<ref:OED>"), Some(Kind::Inherited));
        assert_eq!(Kind::of_keyword(":afeq"), Some(Kind::SurfaceAnalysis));
        assert_eq!(Kind::of_keyword(":af<surf>"), Some(Kind::Component));
        assert_eq!(Kind::of_keyword(":xyz"), None);
        assert_eq!(Kind::of_keyword(":root"), Some(Kind::Root));
        assert_eq!(Kind::of_keyword(":denominal"), Some(Kind::Derived));
        assert_eq!(Kind::of_keyword(":influence"), None, "influence is not descent");
        assert_eq!(Kind::of_template("ar-rootbox"), Some(Kind::Root));
    }

    #[test]
    fn classes() {
        assert!(Kind::Borrowed.is_borrowing() && Kind::Borrowed.chains() && Kind::Borrowed.is_ancestry());
        assert!(!Kind::Cognate.is_ancestry());
        assert!(Kind::Component.is_ancestry() && !Kind::Component.chains());
        assert!(!Kind::Inherited.is_borrowing());
    }
}
