//! Data files: parsing and validation of the TOML files in `data/`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const LEXICON: &str = include_str!("../../../data/lexicon.toml");
pub const GRAMMAR: &str = include_str!("../../../data/grammar.toml");
pub const ROOTS: &str = include_str!("../../../data/roots.toml");
pub const LOANS: &str = include_str!("../../../data/loans.toml");
pub const ENGLISH: &str = include_str!("../../../data/english.toml");

/// The raw text of every data file. Use [`Sources::embedded`] for the copies compiled
/// into the binary, or fill it from disk to pick up edits without rebuilding.
#[derive(Debug, Clone)]
pub struct Sources {
    pub lexicon: String,
    pub grammar: String,
    pub roots: String,
    pub loans: String,
    pub english: String,
}

impl Sources {
    pub fn embedded() -> Self {
        Sources {
            lexicon: LEXICON.into(),
            grammar: GRAMMAR.into(),
            roots: ROOTS.into(),
            loans: LOANS.into(),
            english: ENGLISH.into(),
        }
    }
}

fn doc() -> String {
    "doc".into()
}

/// One dictionary entry from `lexicon.toml`.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Word {
    pub en: String,
    pub an: String,
    pub pos: String,
    #[serde(default = "doc")]
    pub source: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gender: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plural: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub third: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plural_verb: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub past: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub participle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// Feminine form of a title (eirl → eirlja). Used after "female"/"lady" or in "she is …".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feminine: Option<String>,
    /// English has no feminine for this title, so show both forms (eirl/eirlja)
    /// when the sentence doesn't say which.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_both: bool,
}

impl Word {
    pub fn is_canon(&self) -> bool {
        self.source == "doc" || self.source == "promoted"
    }
    pub fn is_neuter(&self) -> bool {
        self.gender.as_deref() == Some("neuter")
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct LexiconFile {
    #[serde(default)]
    pub word: Vec<Word>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Root {
    pub en: String,
    pub pgmc: String,
    pub pos: String,
    pub gender: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RootsFile {
    #[serde(default)]
    pub root: Vec<Root>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Loan {
    pub en: String,
    pub de: String,
    pub pos: String,
    pub an: Option<String>,
    pub gender: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LoansFile {
    #[serde(default)]
    pub loan: Vec<Loan>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VerbRules {
    pub third_singular_suffix: String,
    pub plural_suffix: String,
    pub second_singular_suffix: String,
    pub past_prefix: String,
    pub participle_prefix: String,
    pub negation: String,
    pub infinitive_marker: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NounRules {
    pub plural_suffix: String,
    pub genitive_suffix: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Articles {
    pub definite: String,
    pub definite_neuter: String,
    pub indefinite: String,
    #[serde(default)]
    pub definite_variants: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BeForms {
    pub first_singular: String,
    pub second_singular: String,
    pub third_singular: String,
    pub plural: String,
    pub infinitive: String,
    pub past: String,
    pub participle: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pronoun {
    pub an: String,
    pub person: u8,
    pub plural: bool,
    pub rule: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Possessive {
    pub an: String,
    pub rule: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Ruling {
    pub status: String,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Grammar {
    pub verb: VerbRules,
    pub noun: NounRules,
    pub article: Articles,
    pub be: BeForms,
    pub pronouns: BTreeMap<String, Pronoun>,
    pub possessives: BTreeMap<String, Possessive>,
    #[serde(default)]
    pub rulings: BTreeMap<String, Ruling>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EnglishFile {
    pub verbs: BTreeMap<String, [String; 2]>,
    pub plurals: BTreeMap<String, String>,
}

pub(crate) fn parse<T: serde::de::DeserializeOwned>(name: &str, text: &str) -> Result<T, String> {
    toml::from_str(text).map_err(|e| format!("{name}: {e}"))
}
