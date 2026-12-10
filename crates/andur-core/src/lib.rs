//! Andurnsprāk translation engine.
//!
//! ```
//! let andur = andur_core::Andur::embedded();
//! assert_eq!(andur.translate("I see the stone.", &Default::default()).text, "Ik sē de stēn.");
//! ```
//!
//! Everything language-specific lives in the TOML files under `data/`. This crate
//! holds the rules that read them: English analysis, the fallback chain for
//! missing words, verb and noun forms, word order, and gloss mode.

pub mod data;
pub mod english;
pub mod generate;
mod gloss;
pub mod text;
mod translate;

use data::{Grammar, Loan, Root, Sources, Word};
use english::English;
use generate::Step;
use serde::Serialize;
use std::collections::HashMap;

pub use gloss::{Gloss, GlossWord};
pub use translate::{Options, Piece, Translation};

/// How trustworthy a piece of output is. Everything except `Canon`, `Name` and
/// `Punct` is flagged in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// From the doc, or promoted.
    Canon,
    /// In the lexicon as a suggestion only.
    Proposed,
    /// Built from known words (compound, -ja feminine, -dōmet …).
    Derived,
    /// Built from a Proto-Germanic root.
    Generated,
    /// Adapted from German.
    Loan,
    /// A canon word in a form decided by a provisional grammar rule.
    Provisional,
    /// No translation found.
    Unknown,
    /// A personal or place name kept as it is.
    Name,
    /// An unknown capitalised word, kept as it is on the guess that it is a name.
    /// Flagged, because it may just be an English word with no translation yet.
    MaybeName,
    Punct,
}

impl Kind {
    pub fn flagged(self) -> bool {
        !matches!(self, Kind::Canon | Kind::Name | Kind::Punct)
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Canon => "canon",
            Kind::Proposed => "proposed",
            Kind::Derived => "derived",
            Kind::Generated => "generated",
            Kind::Loan => "loan",
            Kind::Provisional => "provisional",
            Kind::Unknown => "unknown",
            Kind::Name => "name",
            Kind::MaybeName => "maybename",
            Kind::Punct => "punct",
        }
    }
}

/// The result of looking up one English word through the fallback chain.
#[derive(Debug, Clone, Serialize)]
pub struct Resolved {
    pub word: Word,
    pub kind: Kind,
    pub notes: Vec<String>,
    /// How a generated or loan word was built, step by step.
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Person {
    pub n: u8,
    pub plural: bool,
}

impl Person {
    pub const THIRD_SG: Person = Person {
        n: 3,
        plural: false,
    };
}

/// Which form of a verb to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerbForm {
    Present(Person),
    Past(Person),
    Infinitive,
    Participle,
    /// Command form: the bare stem, as in the doc's prayer (giv, lat, hald, bring).
    Imperative,
}

pub struct Andur {
    pub grammar: Grammar,
    words: Vec<Word>,
    by_en: HashMap<String, Vec<usize>>,
    roots: Vec<Root>,
    root_by_en: HashMap<String, Vec<usize>>,
    loans: Vec<Loan>,
    loan_by_en: HashMap<String, Vec<usize>>,
    english: English,
    gloss_index: HashMap<String, Vec<gloss::Hit>>,
    longest_phrase: usize,
}

impl Andur {
    /// Use the data files compiled into the binary.
    pub fn embedded() -> Self {
        Self::from_sources(&Sources::embedded()).expect("embedded data files must parse")
    }

    pub fn from_sources(src: &Sources) -> Result<Self, String> {
        let lex: data::LexiconFile = data::parse("lexicon.toml", &src.lexicon)?;
        let grammar: Grammar = data::parse("grammar.toml", &src.grammar)?;
        let roots: data::RootsFile = data::parse("roots.toml", &src.roots)?;
        let loans: data::LoansFile = data::parse("loans.toml", &src.loans)?;
        let eng: data::EnglishFile = data::parse("english.toml", &src.english)?;

        let mut a = Andur {
            grammar,
            words: lex.word,
            by_en: HashMap::new(),
            roots: roots.root,
            root_by_en: HashMap::new(),
            loans: loans.loan,
            loan_by_en: HashMap::new(),
            english: English::new(eng),
            gloss_index: HashMap::new(),
            longest_phrase: 1,
        };
        for (i, w) in a.words.iter().enumerate() {
            let k = w.en.to_lowercase();
            a.longest_phrase = a.longest_phrase.max(k.split_whitespace().count());
            a.by_en.entry(k).or_default().push(i);
        }
        for (i, r) in a.roots.iter().enumerate() {
            a.root_by_en.entry(r.en.to_lowercase()).or_default().push(i);
        }
        for (i, l) in a.loans.iter().enumerate() {
            a.loan_by_en.entry(l.en.to_lowercase()).or_default().push(i);
        }
        a.gloss_index = gloss::build_index(&a);
        Ok(a)
    }

    /// Every lexicon entry, in file order.
    pub fn words(&self) -> &[Word] {
        &self.words
    }
    pub fn roots(&self) -> &[Root] {
        &self.roots
    }
    pub fn loans(&self) -> &[Loan] {
        &self.loans
    }

    pub fn translate(&self, text: &str, opts: &Options) -> Translation {
        translate::translate(self, text, opts)
    }

    pub fn gloss(&self, text: &str) -> Gloss {
        gloss::gloss(self, text)
    }

    /// The text of a ruling, if it is still provisional.
    pub fn provisional(&self, rule: &str) -> Option<String> {
        self.grammar
            .rulings
            .get(rule)
            .filter(|r| r.status != "canon")
            .map(|r| format!("Provisional rule: {}", r.text))
    }

    pub(crate) fn has_english(&self, lemma: &str) -> bool {
        self.by_en.contains_key(lemma)
            || self.root_by_en.contains_key(lemma)
            || self.loan_by_en.contains_key(lemma)
    }

    pub(crate) fn lexicon_pos(&self, lemma: &str) -> Vec<&str> {
        let mut v: Vec<&str> = Vec::new();
        for &i in self.by_en.get(lemma).into_iter().flatten() {
            v.push(&self.words[i].pos);
        }
        for &i in self.root_by_en.get(lemma).into_iter().flatten() {
            v.push(&self.roots[i].pos);
        }
        for &i in self.loan_by_en.get(lemma).into_iter().flatten() {
            v.push(&self.loans[i].pos);
        }
        v
    }

    /// Look up an English dictionary form through the fallback chain:
    /// lexicon → built from known parts → Proto-Germanic root → German loan.
    /// `pos` narrows the search; `None` accepts any part of speech.
    pub fn resolve(&self, lemma: &str, pos: Option<&str>) -> Option<Resolved> {
        let lemma = lemma.to_lowercase();
        let pos_ok = |p: &str| pos.is_none_or(|want| want == p);
        if let Some(r) = self.in_lexicon(&lemma, &pos_ok) {
            return Some(r);
        }
        if let Some(r) = self.derive(&lemma, pos, 0) {
            return Some(r);
        }
        if let Some(r) = self.in_roots(&lemma, &pos_ok) {
            return Some(r);
        }
        if let Some(r) = self.in_loans(&lemma, &pos_ok) {
            return Some(r);
        }
        // Accept a different part of speech before giving up ("light" as adj → noun).
        if pos.is_some() {
            return self.resolve(&lemma, None);
        }
        None
    }

    fn in_lexicon(&self, lemma: &str, pos_ok: &dyn Fn(&str) -> bool) -> Option<Resolved> {
        let i = *self
            .by_en
            .get(lemma)?
            .iter()
            .find(|&&i| pos_ok(&self.words[i].pos))?;
        let w = self.words[i].clone();
        let (kind, notes) = if w.is_canon() {
            (Kind::Canon, w.note.iter().cloned().collect())
        } else {
            let mut n = vec!["Proposed word, not canon yet.".to_string()];
            n.extend(w.note.iter().cloned());
            (Kind::Proposed, n)
        };
        Some(Resolved {
            word: w,
            kind,
            notes,
            steps: vec![],
        })
    }

    fn in_roots(&self, lemma: &str, pos_ok: &dyn Fn(&str) -> bool) -> Option<Resolved> {
        let i = *self
            .root_by_en
            .get(lemma)?
            .iter()
            .find(|&&i| pos_ok(&self.roots[i].pos))?;
        let r = &self.roots[i];
        let g = generate::from_pgmc(&r.pgmc, &r.pos);
        let mut notes = vec![format!(
            "Generated from Proto-Germanic *{}. Not canon.",
            r.pgmc
        )];
        notes.extend(r.note.iter().cloned());
        Some(Resolved {
            word: Word {
                en: r.en.clone(),
                an: g.form,
                pos: r.pos.clone(),
                source: "generated".into(),
                gender: r.gender.clone(),
                root: Some(r.pgmc.clone()),
                ..Default::default()
            },
            kind: Kind::Generated,
            notes,
            steps: g.steps,
        })
    }

    fn in_loans(&self, lemma: &str, pos_ok: &dyn Fn(&str) -> bool) -> Option<Resolved> {
        let i = *self
            .loan_by_en
            .get(lemma)?
            .iter()
            .find(|&&i| pos_ok(&self.loans[i].pos))?;
        let l = &self.loans[i];
        let g = generate::from_german(&l.de, &l.pos);
        let form = l.an.clone().unwrap_or(g.form);
        let mut notes = vec![format!("German loan from {}. Not canon.", l.de)];
        notes.extend(l.note.iter().cloned());
        Some(Resolved {
            word: Word {
                en: l.en.clone(),
                an: form,
                pos: l.pos.clone(),
                source: "loan".into(),
                gender: l.gender.clone(),
                root: Some(format!("German {}", l.de)),
                ..Default::default()
            },
            kind: Kind::Loan,
            notes,
            steps: g.steps,
        })
    }

    /// Step 2 of the chain: build the word from words we already have.
    fn derive(&self, lemma: &str, pos: Option<&str>, depth: u8) -> Option<Resolved> {
        if depth > 1 || lemma.len() < 5 {
            return None;
        }
        let want = |p: &str| pos.is_none_or(|w| w == p);
        let known = |l: &str, p: Option<&str>| -> Option<Resolved> {
            let ok = |x: &str| p.is_none_or(|w| w == x);
            self.in_lexicon(l, &ok)
                .or_else(|| self.in_roots(l, &ok))
                .or_else(|| self.in_loans(l, &ok))
        };
        let derived = |base: &Resolved, an: String, pos: &str, note: String| Resolved {
            word: Word {
                en: lemma.to_string(),
                an,
                pos: pos.to_string(),
                source: "derived".into(),
                ..Default::default()
            },
            kind: Kind::Derived,
            notes: vec![note],
            steps: base.steps.clone(),
        };

        // Feminine titles: -ess → -ja (prinse → prinsja, hertug → hertugja).
        if want("noun") {
            if let Some(stem) = lemma.strip_suffix("ess") {
                for base in [stem.to_string(), format!("{stem}e")] {
                    if let Some(b) = known(&base, Some("noun")) {
                        let an = format!("{}ja", b.word.an.trim_end_matches('e'));
                        return Some(derived(
                            &b,
                            an,
                            "noun",
                            format!("Feminine of {} ({}) with -ja.", base, b.word.an),
                        ));
                    }
                }
            }
            // Realms: -dom → -sdōmet (kuning → kuningsdōmet).
            if let Some(stem) = lemma.strip_suffix("dom") {
                if let Some(b) = known(stem, Some("noun")) {
                    let an = format!("{}sdōmet", b.word.an);
                    return Some(derived(
                        &b,
                        an,
                        "noun",
                        format!("{} ({}) + -sdōmet, like kuningsdōmet.", stem, b.word.an),
                    ));
                }
            }
            // Agent nouns: -er from a verb (wakē → waker).
            for stem in [lemma.strip_suffix("er"), lemma.strip_suffix('r')]
                .into_iter()
                .flatten()
            {
                if stem.len() >= 3 {
                    if let Some(b) = known(stem, Some("verb")) {
                        let an = format!("{}er", self.verb_stem(&b.word.an));
                        return Some(derived(
                            &b,
                            an,
                            "noun",
                            format!("{} ({}) + -er, like waker (watcher).", stem, b.word.an),
                        ));
                    }
                }
            }
        }
        // Compounds: sunlight → sun + light. The last part decides the word class.
        let chars: Vec<(usize, char)> = lemma.char_indices().collect();
        let mut best: Option<Resolved> = None;
        for (k, _) in chars.iter().skip(3) {
            let (left, right) = lemma.split_at(*k);
            let right = right.trim_start_matches('-');
            if right.len() < 3 || left.len() < 3 {
                continue;
            }
            let left = left.trim_end_matches('-');
            let (Some(l), Some(r)) = (known(left, None), known(right, pos)) else {
                continue;
            };
            let joined = format!("{}{}", l.word.an.to_lowercase(), r.word.an.to_lowercase());
            let mut res = derived(
                &r,
                joined,
                &r.word.pos,
                format!(
                    "Compound: {} ({}) + {} ({}).",
                    left, l.word.an, right, r.word.an
                ),
            );
            res.word.gender = r.word.gender.clone();
            let both_canon = l.kind == Kind::Canon && r.kind == Kind::Canon;
            if best.is_none() || both_canon {
                best = Some(res);
                if both_canon {
                    break;
                }
            }
        }
        best
    }

    // ── Word forms ───────────────────────────────────────────────────────

    /// The verb stem endings attach to: makē → mak, skīnen → skīn, sē → sē.
    pub fn verb_stem(&self, form: &str) -> String {
        let f = form.to_string();
        if text::syllables(&f) >= 2 {
            for e in ["en", "ē", "e", "a"] {
                if let Some(s) = f.strip_suffix(e) {
                    return s.to_string();
                }
            }
        }
        f
    }

    fn attach(stem: &str, suffix: &str) -> String {
        // wit + t → wit, not witt (but dien + en → dienen)
        if suffix.chars().count() == 1 && stem.ends_with(suffix) {
            stem.to_string()
        } else if suffix.starts_with('e') && (stem.ends_with('e') || stem.ends_with('a')) {
            // sunne + en → sunnen, eirlja + en → eirljan
            format!("{stem}{}", &suffix[1..])
        } else {
            format!("{stem}{suffix}")
        }
    }

    pub fn noun_plural(&self, w: &Word) -> String {
        if let Some(p) = &w.plural {
            return p.clone();
        }
        Self::attach(&w.an, &self.grammar.noun.plural_suffix)
    }

    pub fn noun_genitive(&self, form: &str) -> String {
        Self::attach(form, &self.grammar.noun.genitive_suffix)
    }

    /// Conjugate a verb. Returns the form and, if a provisional rule decided it,
    /// that rule's id.
    pub fn verb(&self, w: &Word, vf: VerbForm) -> (String, Option<&'static str>) {
        let g = &self.grammar.verb;
        let base = w.an.clone();
        match vf {
            VerbForm::Infinitive => (base, None),
            // givē → giv, as in the doc's prayer "Giv uns kraft"; one-syllable verbs stay (sē, bring).
            VerbForm::Imperative => match base.strip_suffix('ē') {
                Some(stem) if text::syllables(&base) >= 2 => (stem.to_string(), None),
                _ => (base, None),
            },
            VerbForm::Participle => (
                w.participle
                    .clone()
                    .unwrap_or_else(|| format!("{}{}", g.participle_prefix, base)),
                None,
            ),
            VerbForm::Past(_) => (
                w.past
                    .clone()
                    .unwrap_or_else(|| format!("{}{}", g.past_prefix, base)),
                None,
            ),
            VerbForm::Present(p) => {
                if p.plural {
                    let f = w
                        .plural_verb
                        .clone()
                        .unwrap_or_else(|| Self::attach(&self.verb_stem(&base), &g.plural_suffix));
                    (f, None)
                } else if p.n == 3 {
                    let f = w.third.clone().unwrap_or_else(|| {
                        Self::attach(&self.verb_stem(&base), &g.third_singular_suffix)
                    });
                    (f, None)
                } else if p.n == 2 {
                    let f = if g.second_singular_suffix.is_empty() {
                        base
                    } else {
                        Self::attach(&self.verb_stem(&base), &g.second_singular_suffix)
                    };
                    (f, Some("second-singular"))
                } else {
                    (base, None)
                }
            }
        }
    }

    /// "to be" in the given form.
    pub fn be(&self, vf: VerbForm) -> (String, Option<&'static str>) {
        let b = &self.grammar.be;
        match vf {
            VerbForm::Infinitive | VerbForm::Imperative => (b.infinitive.clone(), Some("be-paradigm")),
            VerbForm::Participle => (b.participle.clone(), Some("be-past")),
            VerbForm::Past(_) => (b.past.clone(), Some("be-past")),
            VerbForm::Present(p) => {
                if p.plural {
                    (b.plural.clone(), Some("be-paradigm"))
                } else {
                    match p.n {
                        1 => (b.first_singular.clone(), Some("be-paradigm")),
                        2 => (b.second_singular.clone(), None),
                        _ => (b.third_singular.clone(), None),
                    }
                }
            }
        }
    }

    // ── Maintainer tools ─────────────────────────────────────────────────

    /// A step-by-step explanation of how an English word is translated.
    pub fn explain(&self, english: &str) -> Vec<String> {
        let w = english.trim().to_lowercase();
        let mut out = Vec::new();
        let cands = self.english.candidates(&w);
        let lemma = cands
            .iter()
            .find(|c| self.has_english(&c.lemma))
            .map(|c| c.lemma.clone())
            .unwrap_or(w.clone());
        if lemma != w {
            out.push(format!("English '{w}' → dictionary form '{lemma}'"));
        }
        match self.resolve(&lemma, None) {
            None => out.push(format!("'{lemma}' is not in the lexicon, roots or loans, and can't be built from known words.")),
            Some(r) => {
                out.push(format!("{} → {}   [{}]", lemma, r.word.an, r.kind.label()));
                for n in &r.notes {
                    out.push(format!("  {n}"));
                }
                if !r.steps.is_empty() {
                    out.push("  Steps:".into());
                    for s in &r.steps {
                        out.push(format!("    {:<14} {}", s.result, s.rule));
                    }
                }
            }
        }
        out
    }

    /// Problems in the data files: duplicates, unknown parts of speech, etc.
    pub fn check(&self) -> Vec<String> {
        // Pronouns live in grammar.toml, not the lexicon.
        const POS: [&str; 11] = [
            "noun", "verb", "adj", "adv", "prep", "conj", "num", "interj", "name", "det", "wh",
        ];
        const SOURCES: [&str; 3] = ["doc", "promoted", "proposed"];
        let mut out = Vec::new();
        let mut seen: HashMap<(String, String), usize> = HashMap::new();
        for (i, w) in self.words.iter().enumerate() {
            if !POS.contains(&w.pos.as_str()) {
                out.push(format!("lexicon: '{}' has unknown pos '{}'", w.en, w.pos));
            }
            if !SOURCES.contains(&w.source.as_str()) {
                out.push(format!(
                    "lexicon: '{}' has unknown source '{}'",
                    w.en, w.source
                ));
            }
            if w.an.trim().is_empty() {
                out.push(format!("lexicon: '{}' has an empty Andouran form", w.en));
            }
            if let Some(j) = seen.insert((w.en.to_lowercase(), w.pos.clone()), i) {
                out.push(format!(
                    "lexicon: '{}' ({}) appears twice: '{}' and '{}'. The first one wins.",
                    w.en, w.pos, self.words[j].an, w.an
                ));
            }
        }
        for r in &self.roots {
            if !["noun", "verb", "adj"].contains(&r.pos.as_str()) {
                out.push(format!("roots: '{}' has unknown pos '{}'", r.en, r.pos));
            }
        }
        for l in &self.loans {
            if !["noun", "verb", "adj"].contains(&l.pos.as_str()) {
                out.push(format!("loans: '{}' has unknown pos '{}'", l.en, l.pos));
            }
        }
        for (id, r) in &self.grammar.rulings {
            if r.status != "canon" && r.status != "provisional" {
                out.push(format!(
                    "grammar: ruling '{id}' has status '{}' (use canon or provisional)",
                    r.status
                ));
            }
        }
        out
    }
}
