//! English → Andouran.
//!
//! The pipeline, per sentence:
//! 1. tokenize (splitting contractions: don't → do not, king's → genitive)
//! 2. find every possible reading of each word (lemma + word class + ending)
//! 3. pick one reading per word from its neighbours
//! 4. split into clauses, find subject and verb group, rebuild the verb group
//!    the Andouran way (drop do-support and progressive, nē before the verb,
//!    ge- past) and apply V2 word order
//! 5. turn every word into its Andouran form, flagging anything not canon

use crate::data::Word;
use crate::english::Feat;
use crate::text::{capitalize, fold};
use crate::{Andur, Kind, Person, Resolved, VerbForm};
use serde::Serialize;

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Leave out macrons (stēn → sten), as most period writing did.
    pub no_macrons: bool,
}

/// One word or punctuation mark of the output.
#[derive(Debug, Clone, Serialize)]
pub struct Piece {
    pub text: String,
    pub kind: Kind,
    /// The English word(s) this came from.
    pub source: String,
    /// Why it is flagged, where it came from, etc.
    pub notes: Vec<String>,
    /// No space before this piece.
    pub glue: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Translation {
    pub text: String,
    pub pieces: Vec<Piece>,
}

impl Translation {
    pub fn flagged(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(|p| p.kind.flagged())
    }
}

// ── Tokens ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum P {
    Noun,
    Verb,
    Adj,
    Adv,
    Prep,
    Conj,
    Num,
    Interj,
    Name,
    Det,
    Wh,
    Pron,
    Poss,
    Be,
    Have,
    Do,
    Modal,
    Neg,
    To,
    Punct,
    Unknown,
}

fn p_of(pos: &str) -> P {
    match pos {
        "noun" => P::Noun,
        "verb" => P::Verb,
        "adj" => P::Adj,
        "adv" => P::Adv,
        "prep" => P::Prep,
        "conj" => P::Conj,
        "num" => P::Num,
        "interj" => P::Interj,
        "name" => P::Name,
        "det" => P::Det,
        "wh" => P::Wh,
        "pron" => P::Pron,
        _ => P::Unknown,
    }
}

fn pos_str(p: P) -> Option<&'static str> {
    Some(match p {
        P::Noun => "noun",
        P::Verb => "verb",
        P::Adj => "adj",
        P::Adv => "adv",
        P::Prep => "prep",
        P::Conj => "conj",
        P::Num => "num",
        P::Interj => "interj",
        P::Name => "name",
        P::Det => "det",
        P::Wh => "wh",
        _ => return None,
    })
}

#[derive(Debug, Clone)]
struct Reading {
    lemma: String,
    p: P,
    feat: Feat,
    /// For be/have/do/modals: the person the English form shows (is → 3sg).
    person: Option<Person>,
    /// For modals: Andouran lemma and the provisional rule it uses.
    rule: Option<&'static str>,
}

impl Reading {
    fn new(lemma: &str, p: P) -> Self {
        Reading {
            lemma: lemma.into(),
            p,
            feat: Feat::default(),
            person: None,
            rule: None,
        }
    }
    fn feat(mut self, f: Feat) -> Self {
        self.feat = f;
        self
    }
    fn person(mut self, n: u8, plural: bool) -> Self {
        self.person = Some(Person { n, plural });
        self
    }
}

#[derive(Debug, Clone)]
struct Tok {
    surface: String,
    lower: String,
    genitive: bool,
    readings: Vec<Reading>,
    pick: usize,
    /// Gender asked for by the sentence: Some(true) feminine, Some(false) masculine.
    fem: Option<bool>,
}

impl Tok {
    fn r(&self) -> &Reading {
        &self.readings[self.pick]
    }
    fn p(&self) -> P {
        self.r().p
    }
    fn has(&self, p: P) -> bool {
        self.readings.iter().any(|r| r.p == p)
    }
}

struct Raw {
    text: String,
    word: bool,
    genitive: bool,
}

fn tokenize(text: &str) -> Vec<Raw> {
    let mut raw: Vec<(String, bool)> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let inner = (c == '\'' || c == '’' || c == '-')
            && !cur.is_empty()
            && (c != '-' || chars.get(i + 1).is_some_and(|n| n.is_alphanumeric()));
        if c.is_alphanumeric() || inner {
            cur.push(if c == '’' { '\'' } else { c });
        } else {
            if !cur.is_empty() {
                raw.push((std::mem::take(&mut cur), true));
            }
            if !c.is_whitespace() {
                raw.push((c.to_string(), false));
            }
        }
    }
    if !cur.is_empty() {
        raw.push((cur, true));
    }

    let mut out = Vec::new();
    let word = |t: &str| Raw {
        text: t.to_string(),
        word: true,
        genitive: false,
    };
    for (t, is_word) in raw {
        if !is_word {
            out.push(Raw {
                text: t,
                word: false,
                genitive: false,
            });
            continue;
        }
        let t = t.trim_end_matches('-').to_string();
        let l = t.to_lowercase();
        let keep = |n: usize| t[..t.len() - n].to_string();
        if l.ends_with("n't") {
            let base = match l.as_str() {
                "can't" => "can".to_string(),
                "won't" => "will".to_string(),
                "shan't" => "shall".to_string(),
                _ => keep(3),
            };
            let base = if t.starts_with(|c: char| c.is_uppercase()) {
                capitalize(&base)
            } else {
                base
            };
            out.push(word(&base));
            out.push(word("not"));
        } else if let Some((n, w)) = [
            ("'m", "am"),
            ("'re", "are"),
            ("'ve", "have"),
            ("'ll", "will"),
            ("'d", "would"),
        ]
        .iter()
        .find(|(s, _)| l.ends_with(s))
        .map(|(s, w)| (s.len(), *w))
        {
            out.push(word(&keep(n)));
            out.push(word(w));
        } else if l.ends_with("'s") {
            let base = keep(2);
            let bl = base.to_lowercase();
            if [
                "it", "he", "she", "that", "what", "who", "where", "there", "here", "how",
            ]
            .contains(&bl.as_str())
            {
                out.push(word(&base));
                out.push(word("is"));
            } else {
                out.push(Raw {
                    text: base,
                    word: true,
                    genitive: true,
                });
            }
        } else if l.ends_with("s'") {
            out.push(Raw {
                text: keep(1),
                word: true,
                genitive: true,
            });
        } else {
            out.push(word(t.trim_matches('\'')));
        }
    }
    out
}

const SUBORDINATORS: [&str; 10] = [
    "because", "if", "when", "while", "since", "although", "though", "until", "before", "after",
];

// ── Analysis ─────────────────────────────────────────────────────────────

impl Andur {
    fn readings(&self, lower: &str) -> Vec<Reading> {
        let sg = |n| Some(Person { n, plural: false });
        let mut v: Vec<Reading> = Vec::new();
        let f = |past: bool, part: bool, ing: bool| Feat {
            past,
            participle: part,
            ing,
            ..Default::default()
        };
        match lower {
            "am" => v.push(Reading::new("be", P::Be).person(1, false)),
            "is" => v.push(Reading::new("be", P::Be).person(3, false)),
            "are" => v.push(Reading::new("be", P::Be).person(1, true)),
            "was" => v.push(
                Reading::new("be", P::Be)
                    .feat(f(true, false, false))
                    .person(3, false),
            ),
            "were" => v.push(
                Reading::new("be", P::Be)
                    .feat(f(true, false, false))
                    .person(1, true),
            ),
            "be" => v.push(Reading::new("be", P::Be)),
            "been" => v.push(Reading::new("be", P::Be).feat(f(false, true, false))),
            "being" => v.push(Reading::new("be", P::Be).feat(f(false, false, true))),
            "have" => v.push(Reading::new("have", P::Have)),
            "has" => v.push(Reading::new("have", P::Have).person(3, false)),
            "had" => v.push(Reading::new("have", P::Have).feat(f(true, true, false))),
            "having" => v.push(Reading::new("have", P::Have).feat(f(false, false, true))),
            "do" => v.push(Reading::new("do", P::Do)),
            "does" => v.push(Reading::new("do", P::Do).person(3, false)),
            "did" => v.push(Reading::new("do", P::Do).feat(f(true, false, false))),
            "not" => v.push(Reading::new("not", P::Neg)),
            "the" => v.push(Reading::new("the", P::Det)),
            "a" | "an" => v.push(Reading::new("a", P::Det)),
            "to" => {
                v.push(Reading::new("to", P::To));
                v.push(Reading::new("to", P::Prep));
            }
            _ => {}
        }
        let modal = |lemma: &str, past: bool, rule: Option<&'static str>| {
            let mut r = Reading::new(lemma, P::Modal).feat(f(past, false, false));
            r.rule = rule;
            r
        };
        match lower {
            "can" => v.push(modal("can", false, None)),
            "could" => v.push(modal("can", true, None)),
            "shall" => v.push(modal("shall", false, None)),
            "should" => v.push(modal("shall", true, None)),
            "must" => v.push(modal("must", false, None)),
            "may" => v.push(modal("may", false, None)),
            "might" => v.push(modal("may", true, None)),
            "will" => v.push(modal("want", false, Some("future"))),
            "would" => v.push(modal("want", true, Some("future"))),
            _ => {}
        }
        if let Some(p) = self.grammar.pronouns.get(lower) {
            v.push(Reading::new(lower, P::Pron).person(p.person, p.plural));
        }
        if self.grammar.possessives.contains_key(lower) {
            v.push(Reading::new(lower, P::Poss));
        }
        if !v.is_empty() {
            let _ = sg;
            return v;
        }
        if lower.chars().all(|c| c.is_ascii_digit()) {
            return vec![Reading::new(lower, P::Num)];
        }

        for c in self.english.candidates(lower) {
            for pos in self.lexicon_pos(&c.lemma) {
                let ok = match c.pos_hint {
                    "" => true,
                    "adv" => pos == "adj",
                    hint => hint == pos,
                };
                if !ok {
                    continue;
                }
                let p = if c.pos_hint == "adv" {
                    P::Adv
                } else {
                    p_of(pos)
                };
                if !v
                    .iter()
                    .any(|r| r.lemma == c.lemma && r.p == p && r.feat == c.feat)
                {
                    v.push(Reading::new(&c.lemma, p).feat(c.feat));
                }
            }
        }
        if v.is_empty() {
            // Not listed anywhere: maybe it can be built from known parts.
            for c in self.english.candidates(lower) {
                let hint = match c.pos_hint {
                    "" => None,
                    "adv" => Some("adj"),
                    h => Some(h),
                };
                if let Some(r) = self.resolve(&c.lemma, hint) {
                    let p = if c.pos_hint == "adv" {
                        P::Adv
                    } else {
                        p_of(&r.word.pos)
                    };
                    v.push(Reading::new(&c.lemma, p).feat(c.feat));
                    break;
                }
            }
        }
        if v.is_empty() {
            v.push(Reading::new(lower, P::Unknown));
        }
        v
    }

    fn analyse(&self, raws: &[Raw]) -> Vec<Tok> {
        let mut toks = Vec::new();
        let mut i = 0;
        'outer: while i < raws.len() {
            let r = &raws[i];
            if !r.word {
                toks.push(Tok {
                    surface: r.text.clone(),
                    lower: r.text.clone(),
                    genitive: false,
                    readings: vec![Reading::new(&r.text, P::Punct)],
                    pick: 0,
                    fem: None,
                });
                i += 1;
                continue;
            }
            // Multi-word entries: "crown prince", "auxiliary legion".
            for n in (2..=self.longest_phrase).rev() {
                if i + n > raws.len() || !raws[i..i + n].iter().all(|r| r.word) {
                    continue;
                }
                // keep "'s" inside a phrase ("master's mate")
                let words: Vec<String> = raws[i..i + n]
                    .iter()
                    .enumerate()
                    .map(|(k, r)| {
                        let w = r.text.to_lowercase();
                        if r.genitive && k + 1 < n {
                            format!("{w}'s")
                        } else {
                            w
                        }
                    })
                    .collect();
                let phrase = words.join(" ");
                let hit = if self.by_en.contains_key(&phrase) {
                    Some((phrase.clone(), false))
                } else {
                    // plural of the last word: "able seamen" → "able seaman"
                    let (head, last) = phrase.rsplit_once(' ').unwrap_or(("", &phrase));
                    self.english
                        .singulars_of(last)
                        .into_iter()
                        .map(|sg| format!("{head} {sg}"))
                        .find(|s| self.by_en.contains_key(s))
                        .map(|s| (s, true))
                };
                if let Some((lemma, plural)) = hit {
                    let pos = self.lexicon_pos(&lemma)[0];
                    let feat = Feat {
                        plural,
                        ..Default::default()
                    };
                    let surface = raws[i..i + n]
                        .iter()
                        .map(|r| r.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    toks.push(Tok {
                        lower: surface.to_lowercase(),
                        surface,
                        genitive: raws[i + n - 1].genitive,
                        readings: vec![Reading::new(&lemma, p_of(pos)).feat(feat)],
                        pick: 0,
                        fem: None,
                    });
                    i += n;
                    continue 'outer;
                }
            }
            let lower = r.text.to_lowercase();
            toks.push(Tok {
                surface: r.text.clone(),
                readings: self.readings(&lower),
                lower,
                genitive: r.genitive,
                pick: 0,
                fem: None,
            });
            i += 1;
        }
        toks
    }
}

/// Pick one reading per word, using the words around it.
fn disambiguate(toks: &mut [Tok]) {
    let mut verb_seen = false;
    for i in 0..toks.len() {
        let prev = (0..i).rev().map(|j| toks[j].p()).next();
        if matches!(prev, Some(P::Conj) | Some(P::Punct)) {
            verb_seen = false;
        }
        // "will never surrender": look past adverbs for the word that decides.
        let before_adv = (0..i).rev().map(|j| toks[j].p()).find(|&p| p != P::Adv);
        let prev = match before_adv {
            Some(P::Pron | P::Modal | P::Do | P::To | P::Neg) => before_adv,
            _ => prev,
        };
        if toks[i].readings.len() > 1 {
            let next = toks.get(i + 1).cloned();
            let start = prev.is_none() || prev == Some(P::Punct);
            let mut best = 0;
            let mut best_score = i32::MIN;
            for (k, r) in toks[i].readings.iter().enumerate() {
                let mut s = 0;
                let verbish = matches!(r.p, P::Verb);
                match prev {
                    Some(P::Det | P::Poss | P::Adj | P::Num) => {
                        s += match r.p {
                            P::Noun => 3,
                            P::Adj => 2,
                            P::Verb => -3,
                            _ => 0,
                        }
                    }
                    Some(P::Pron | P::Modal | P::Do | P::To | P::Neg) => {
                        if verbish {
                            s += 3
                        }
                    }
                    Some(P::Be | P::Have) => {
                        s += match r.p {
                            P::Verb if r.feat.ing || r.feat.participle => 3,
                            P::Adj => 2,
                            P::Noun => 1,
                            _ => 0,
                        }
                    }
                    Some(P::Noun | P::Name) if !verb_seen => {
                        if verbish {
                            s += if r.feat.third || r.feat.past { 3 } else { 2 }
                        }
                    }
                    Some(P::Prep) => {
                        if r.p == P::Noun {
                            s += 3
                        }
                    }
                    _ => {}
                }
                if start && verbish && !r.feat.third && !r.feat.past {
                    s += 1; // imperative
                }
                if r.p == P::Noun {
                    s += 1; // gentle default
                }
                // "the deep sea": an adjective when a noun follows. Not in "the general
                // orders …", where the next word can be the verb of the sentence.
                if r.p == P::Adj
                    && matches!(prev, Some(P::Det | P::Poss | P::Adj | P::Num))
                    && next.as_ref().is_some_and(|n| {
                        n.has(P::Noun)
                            && !n
                                .readings
                                .iter()
                                .any(|x| x.p == P::Verb && (x.feat.third || x.feat.past))
                    })
                {
                    s += 3;
                }
                // to + verb is an infinitive marker; to + anything else is a preposition.
                if r.p == P::To || (r.p == P::Prep && toks[i].lower == "to") {
                    let next_verb = next.as_ref().is_some_and(|n| {
                        n.readings
                            .iter()
                            .any(|x| x.p == P::Verb && x.feat == Feat::default())
                            && !n.has(P::Det)
                            && !n.has(P::Pron)
                    });
                    s += if (r.p == P::To) == next_verb { 5 } else { 0 };
                }
                // her ship → possessive; see her → pronoun.
                if r.p == P::Poss || (r.p == P::Pron && toks[i].has(P::Poss)) {
                    let next_nounish = next.as_ref().is_some_and(|n| {
                        n.readings.iter().any(|x| {
                            matches!(x.p, P::Noun | P::Adj | P::Num | P::Unknown | P::Name)
                        })
                    });
                    s += if (r.p == P::Poss) == next_nounish {
                        5
                    } else {
                        0
                    };
                }
                if s > best_score {
                    best = k;
                    best_score = s;
                }
            }
            toks[i].pick = best;
        }
        if matches!(toks[i].p(), P::Verb | P::Be | P::Have | P::Do | P::Modal) {
            verb_seen = true;
        }
    }
}

impl Andur {
    fn has_feminine(&self, t: &Tok) -> bool {
        t.p() == P::Noun
            && self
                .resolve(&t.r().lemma, Some("noun"))
                .is_some_and(|r| r.word.feminine.is_some())
    }

    /// Titles with a feminine form (eirl → eirlja): "female/lady earl" and
    /// "she is an earl" ask for it, "male earl" and "he is an earl" for the plain form.
    /// The words "female", "lady" and "male" themselves are dropped.
    fn mark_gender(&self, toks: &mut Vec<Tok>) {
        let mut drop = vec![false; toks.len()];
        for i in 0..toks.len() {
            let fem = match toks[i].lower.as_str() {
                "female" | "lady" => true,
                "male" => false,
                _ => continue,
            };
            let mut j = i + 1;
            while j < toks.len() && toks[j].p() == P::Adj {
                j += 1;
            }
            if j < toks.len() && self.has_feminine(&toks[j]) {
                toks[j].fem = Some(fem);
                drop[i] = true;
            }
        }
        // she/he + to be + (article) (adjectives) title
        for i in 0..toks.len() {
            let fem = match (toks[i].p(), toks[i].lower.as_str()) {
                (P::Pron, "she") => true,
                (P::Pron, "he") => false,
                _ => continue,
            };
            let mut j = i + 1;
            if j < toks.len() && toks[j].p() == P::Neg {
                j += 1;
            }
            if j >= toks.len() || toks[j].p() != P::Be {
                continue;
            }
            j += 1;
            while j < toks.len()
                && matches!(toks[j].p(), P::Neg | P::Det | P::Poss | P::Adj | P::Adv)
            {
                j += 1;
            }
            if j < toks.len() && self.has_feminine(&toks[j]) && toks[j].fem.is_none() {
                toks[j].fem = Some(fem);
            }
        }
        let mut k = 0;
        toks.retain(|_| {
            k += 1;
            !drop[k - 1]
        });
    }
}

// ── Clause structure ─────────────────────────────────────────────────────

#[derive(Debug, Clone)]
enum Item {
    Tok {
        i: usize,
        vf: Option<VerbForm>,
        lemma: Option<&'static str>,
        rule: Option<&'static str>,
    },
    Neg,
}

fn tok(i: usize) -> Item {
    Item::Tok {
        i,
        vf: None,
        lemma: None,
        rule: None,
    }
}
fn vtok(i: usize, vf: VerbForm) -> Item {
    Item::Tok {
        i,
        vf: Some(vf),
        lemma: None,
        rule: None,
    }
}

fn is_aux(p: P) -> bool {
    matches!(p, P::Be | P::Have | P::Do | P::Modal)
}

fn nounish(p: P) -> bool {
    matches!(p, P::Noun | P::Name | P::Unknown)
}

impl Andur {
    fn pron_person(&self, t: &Tok) -> Person {
        t.r().person.unwrap_or(Person::THIRD_SG)
    }

    /// Subject ending right before `f`, searching no further back than `lo`.
    fn subject_back(&self, t: &[Tok], lo: usize, f: usize) -> Option<(usize, Person)> {
        if f <= lo {
            return None;
        }
        let j = f - 1;
        let (start, person) = match t[j].p() {
            P::Pron => (j, self.pron_person(&t[j])),
            p if nounish(p) => {
                let mut s = j;
                while s > lo
                    && matches!(
                        t[s - 1].p(),
                        P::Noun | P::Name | P::Adj | P::Num | P::Unknown
                    )
                {
                    s -= 1;
                }
                if s > lo && matches!(t[s - 1].p(), P::Det | P::Poss) {
                    s -= 1;
                }
                (
                    s,
                    Person {
                        n: 3,
                        plural: t[j].r().feat.plural,
                    },
                )
            }
            _ => return None,
        };
        // "the ship hands of the free guild": a noun after a preposition belongs to
        // the noun before it, so the subject starts further back.
        if start >= lo + 2 && t[start - 1].p() == P::Prep && t[start - 1].lower == "of" {
            if let Some(found) = self.subject_back(t, lo, start - 1) {
                return Some(found);
            }
        }
        // "the king and the queen", "you and I"
        if start >= lo + 2
            && t[start - 1].p() == P::Conj
            && matches!(t[start - 1].lower.as_str(), "and" | "or")
        {
            if let Some((s2, p2)) = self.subject_back(t, lo, start - 1) {
                return Some((
                    s2,
                    Person {
                        n: person.n.min(p2.n),
                        plural: true,
                    },
                ));
            }
        }
        Some((start, person))
    }

    /// Subject starting at `i` (after an inverted auxiliary in a question).
    fn subject_fwd(&self, t: &[Tok], i: usize, hi: usize) -> Option<(usize, Person)> {
        if i >= hi {
            return None;
        }
        if t[i].p() == P::Pron {
            return Some((i + 1, self.pron_person(&t[i])));
        }
        let mut k = i;
        if matches!(t[k].p(), P::Det | P::Poss) {
            k += 1;
        }
        while k < hi && matches!(t[k].p(), P::Adj | P::Num) {
            k += 1;
        }
        let noun_start = k;
        while k < hi && nounish(t[k].p()) {
            k += 1;
        }
        if k == noun_start {
            return None;
        }
        Some((
            k,
            Person {
                n: 3,
                plural: t[k - 1].r().feat.plural,
            },
        ))
    }

    fn is_finite_candidate(&self, t: &[Tok], i: usize) -> bool {
        let r = t[i].r();
        match r.p {
            P::Be | P::Have | P::Do | P::Modal => true,
            P::Verb => {
                let after_to = i > 0 && t[i - 1].p() == P::To;
                let nonfinite = r.feat.ing || (r.feat.participle && !r.feat.past);
                !after_to && !nonfinite
            }
            _ => false,
        }
    }

    fn clause(&self, t: &[Tok], lo: usize, hi: usize, question: bool) -> Vec<Item> {
        let mut out = Vec::new();
        let mut start = lo;
        let mut subordinate = false;
        while start < hi && matches!(t[start].p(), P::Conj | P::Punct) {
            if t[start].p() == P::Conj && SUBORDINATORS.contains(&t[start].lower.as_str()) {
                subordinate = true;
            }
            out.push(tok(start));
            start += 1;
        }
        if start < hi && t[start].p() == P::Wh && !question {
            subordinate = true;
        }
        let Some(f) = (start..hi).find(|&i| self.is_finite_candidate(t, i)) else {
            out.extend((start..hi).map(|i| self.rest_item(t, i)));
            return out;
        };

        let only_wh_before = (start..f).all(|i| matches!(t[i].p(), P::Wh | P::Punct | P::Interj));
        let inverted_subject = if question && is_aux(t[f].p()) && only_wh_before {
            self.subject_fwd(t, f + 1, hi)
        } else {
            None
        };

        // Read the verb group.
        let mut auxes: Vec<usize> = Vec::new();
        let mut neg = false;
        let mut advs: Vec<usize> = Vec::new();
        let mut main: Option<usize> = None;
        let mut subj: Option<(usize, usize, Person)> = None;
        let mut i = f;
        if let Some((end, p)) = inverted_subject {
            auxes.push(f);
            i = f + 1;
            subj = Some((i, end, p));
            i = end;
        }
        while i < hi {
            let p = t[i].p();
            if is_aux(p)
                && main.is_none()
                && (auxes.is_empty() || subj.is_none() || !auxes.contains(&i))
            {
                if i != f
                    && !auxes.is_empty()
                    && !is_aux_chainable(t[*auxes.last().unwrap()].p(), p)
                {
                    break;
                }
                auxes.push(i);
            } else if p == P::Neg {
                neg = true;
            } else if p == P::Adv && !auxes.is_empty() && main.is_none() {
                advs.push(i);
            } else if main.is_none()
                && (p == P::Verb
                    || (p == P::Unknown
                        && auxes
                            .last()
                            .is_some_and(|&a| matches!(t[a].p(), P::Do | P::Modal))))
            {
                main = Some(i);
                i += 1;
                break;
            } else {
                break;
            }
            i += 1;
        }
        // Adverbs we swallowed but no verb followed: give them back.
        if main.is_none() && !advs.is_empty() {
            i = advs[0];
            advs.clear();
        }
        let rest = i;

        if subj.is_none() {
            if let Some((s, p)) = self.subject_back(t, start, f) {
                subj = Some((s, f, p));
            }
        }
        let first = t[f].r();
        let person = subj
            .map(|s| s.2)
            .or(first.person)
            .unwrap_or(Person::THIRD_SG);
        let past = first.feat.past;
        let fin = if past {
            VerbForm::Past(person)
        } else {
            VerbForm::Present(person)
        };

        // Rebuild the verb group.
        let mut chain: Vec<Item> = Vec::new();
        let aux_ps: Vec<P> = auxes.iter().map(|&a| t[a].p()).collect();
        match aux_ps.first() {
            None => {
                let m = main.unwrap_or(f);
                let r = t[m].r();
                let imperative = subj.is_none()
                    && !question
                    && !r.feat.third
                    && !r.feat.past
                    && t[m].p() == P::Verb;
                chain.push(vtok(
                    m,
                    if imperative {
                        VerbForm::Imperative
                    } else {
                        fin
                    },
                ));
            }
            Some(P::Do) => match main {
                Some(m) => chain.push(vtok(m, fin)),
                None => chain.push(Item::Tok {
                    i: auxes[0],
                    vf: Some(fin),
                    lemma: Some("do"),
                    rule: None,
                }),
            },
            Some(P::Be) => match main {
                Some(m) if t[m].r().feat.ing => chain.push(vtok(m, fin)),
                Some(m) if t[m].r().feat.participle => {
                    chain.push(vtok(auxes[0], fin));
                    chain.push(Item::Tok {
                        i: m,
                        vf: Some(VerbForm::Participle),
                        lemma: None,
                        rule: Some("passive"),
                    });
                }
                Some(m) => {
                    chain.push(vtok(auxes[0], fin));
                    chain.push(vtok(m, VerbForm::Infinitive));
                }
                // "Be brave!": a bare "be" with no subject is a command.
                None if subj.is_none()
                    && !question
                    && t[auxes[0]].surface.eq_ignore_ascii_case("be") =>
                {
                    chain.push(vtok(auxes[0], VerbForm::Imperative))
                }
                None => chain.push(vtok(auxes[0], fin)),
            },
            Some(P::Have) => {
                chain.push(vtok(auxes[0], fin));
                match main {
                    Some(m) => chain.push(vtok(m, VerbForm::Participle)),
                    None if aux_ps.get(1) == Some(&P::Be) => {
                        chain.push(vtok(auxes[1], VerbForm::Participle))
                    }
                    None => {}
                }
            }
            Some(_) => {
                // modal
                let rule = t[auxes[0]].r().rule;
                chain.push(Item::Tok {
                    i: auxes[0],
                    vf: Some(fin),
                    lemma: None,
                    rule,
                });
                let second = aux_ps.get(1).copied();
                match (second, main) {
                    (Some(P::Have), Some(m)) => {
                        chain.push(vtok(auxes[1], VerbForm::Infinitive));
                        chain.push(vtok(m, VerbForm::Participle));
                    }
                    (Some(P::Be), Some(m)) if t[m].r().feat.participle && !t[m].r().feat.ing => {
                        chain.push(vtok(auxes[1], VerbForm::Infinitive));
                        chain.push(Item::Tok {
                            i: m,
                            vf: Some(VerbForm::Participle),
                            lemma: None,
                            rule: Some("passive"),
                        });
                    }
                    (_, Some(m)) => chain.push(vtok(m, VerbForm::Infinitive)),
                    (Some(_), None) => chain.push(vtok(auxes[1], VerbForm::Infinitive)),
                    (None, None) => {}
                }
            }
        }
        let mut finite = Vec::new();
        if neg {
            finite.push(Item::Neg);
        }
        finite.push(chain.remove(0));
        let advs: Vec<Item> = advs.into_iter().map(tok).collect();

        match subj {
            Some((ss, se, _)) if inverted_subject.is_some() => {
                out.extend((start..f).map(tok));
                out.extend(finite);
                out.extend((ss..se).map(tok));
                out.extend(advs);
                out.extend(chain);
            }
            _ => {
                let (ss, se) = subj.map(|s| (s.0, s.1)).unwrap_or((f, f));
                let fronted =
                    (start..ss).any(|i| !matches!(t[i].p(), P::Punct | P::Interj | P::Conj));
                if fronted && subj.is_some() && !subordinate {
                    // V2: the verb comes second, after whatever was put first.
                    let mut pre_end = ss;
                    while pre_end > start
                        && t[pre_end - 1].p() == P::Punct
                        && t[pre_end - 1].lower == ","
                    {
                        pre_end -= 1;
                    }
                    out.extend((start..pre_end).map(tok));
                    out.extend(finite);
                    out.extend((ss..se).map(tok));
                } else {
                    out.extend((start..ss).map(tok));
                    out.extend((ss..se).map(tok));
                    out.extend(finite);
                }
                out.extend(advs);
                out.extend(chain);
            }
        }
        out.extend((rest..hi).map(|i| self.rest_item(t, i)));
        out
    }

    fn rest_item(&self, t: &[Tok], i: usize) -> Item {
        match t[i].p() {
            P::Verb => {
                let r = t[i].r();
                let vf = if r.feat.participle && !r.feat.past {
                    VerbForm::Participle
                } else {
                    VerbForm::Infinitive
                };
                vtok(i, vf)
            }
            P::Be | P::Have | P::Do | P::Modal => vtok(i, VerbForm::Infinitive),
            _ => tok(i),
        }
    }
}

fn is_aux_chainable(prev: P, next: P) -> bool {
    matches!(
        (prev, next),
        (P::Modal, P::Have | P::Be) | (P::Have, P::Be) | (P::Do, _)
    )
}

// ── Output ───────────────────────────────────────────────────────────────

struct Out {
    text: String,
    kind: Kind,
    notes: Vec<String>,
}

impl Andur {
    fn word_out(&self, r: &Resolved, text: String, rule: Option<&str>) -> Out {
        let mut kind = r.kind;
        let mut notes = r.notes.clone();
        if let Some(n) = rule.and_then(|id| self.provisional(id)) {
            if kind == Kind::Canon {
                kind = Kind::Provisional;
            }
            notes.insert(0, n);
        }
        Out { text, kind, notes }
    }

    fn rule_out(&self, text: String, rule: Option<&str>) -> Out {
        match rule.and_then(|id| self.provisional(id)) {
            Some(n) => Out {
                text,
                kind: Kind::Provisional,
                notes: vec![n],
            },
            None => Out {
                text,
                kind: Kind::Canon,
                notes: vec![],
            },
        }
    }

    fn unknown(&self, t: &Tok) -> Out {
        Out {
            text: format!("[{}]", t.surface),
            kind: Kind::Unknown,
            notes: vec![format!(
                "'{}' isn't in the lexicon, roots or loans. Add it to data/lexicon.toml, roots.toml or loans.toml.",
                t.r().lemma
            )],
        }
    }

    fn realize(&self, t: &[Tok], items: &[Item], k: usize, sentence_start: bool) -> Out {
        let (i, vf, lemma_override, rule) = match &items[k] {
            Item::Neg => {
                return Out {
                    text: self.grammar.verb.negation.clone(),
                    kind: Kind::Canon,
                    notes: vec![],
                }
            }
            Item::Tok { i, vf, lemma, rule } => (*i, *vf, *lemma, *rule),
        };
        let tk = &t[i];
        let r = tk.r();
        let vform = vf.unwrap_or(VerbForm::Infinitive);
        let verb = |lemma: &str| -> Out {
            match self.resolve(lemma, Some("verb")) {
                Some(res) => {
                    let (form, vrule) = self.verb(&res.word, vform);
                    self.word_out(&res, form, rule.or(vrule))
                }
                None => self.unknown(tk),
            }
        };
        let mut out = match r.p {
            P::Punct => Out {
                text: tk.surface.clone(),
                kind: Kind::Punct,
                notes: vec![],
            },
            P::Num if r.lemma.chars().all(|c| c.is_ascii_digit()) => Out {
                text: r.lemma.clone(),
                kind: Kind::Canon,
                notes: vec![],
            },
            P::Pron => {
                let p = &self.grammar.pronouns[&r.lemma];
                self.rule_out(p.an.clone(), p.rule.as_deref())
            }
            P::Poss => {
                let p = &self.grammar.possessives[&r.lemma];
                self.rule_out(p.an.clone(), p.rule.as_deref())
            }
            P::Det if r.lemma == "the" => {
                // det before a neuter singular noun, de otherwise
                let noun = items[k + 1..]
                    .iter()
                    .filter_map(|it| match it {
                        Item::Tok { i, .. } => Some(*i),
                        Item::Neg => None,
                    })
                    .take_while(|&j| {
                        matches!(
                            t[j].p(),
                            P::Noun | P::Adj | P::Num | P::Adv | P::Name | P::Unknown
                        )
                    })
                    .find(|&j| t[j].p() == P::Noun && !t[j].genitive);
                let neuter = noun.is_some_and(|j| {
                    !t[j].r().feat.plural
                        && self
                            .resolve(&t[j].r().lemma, Some("noun"))
                            .is_some_and(|res| res.word.is_neuter())
                });
                if neuter {
                    self.rule_out(
                        self.grammar.article.definite_neuter.clone(),
                        Some("neuter-article"),
                    )
                } else {
                    Out {
                        text: self.grammar.article.definite.clone(),
                        kind: Kind::Canon,
                        notes: vec![],
                    }
                }
            }
            P::Det if r.lemma == "a" => Out {
                text: self.grammar.article.indefinite.clone(),
                kind: Kind::Canon,
                notes: vec![],
            },
            P::Be => {
                let (form, rl) = self.be(vform);
                self.rule_out(form, rule.or(rl))
            }
            P::Have => verb("have"),
            P::Do => verb(lemma_override.unwrap_or("do")),
            P::Modal => verb(&r.lemma),
            P::To => Out {
                text: self.grammar.verb.infinitive_marker.clone(),
                kind: Kind::Canon,
                notes: vec![],
            },
            P::Neg => Out {
                text: self.grammar.verb.negation.clone(),
                kind: Kind::Canon,
                notes: vec![],
            },
            P::Verb => verb(&r.lemma),
            P::Noun => match self.resolve(&r.lemma, Some("noun")) {
                Some(res) => {
                    let w = &res.word;
                    let form_of = |an: &str| {
                        let w2 = Word {
                            an: an.to_string(),
                            plural: None,
                            ..w.clone()
                        };
                        if r.feat.plural && w.pos == "noun" {
                            if an == w.an {
                                self.noun_plural(w)
                            } else {
                                self.noun_plural(&w2)
                            }
                        } else {
                            an.to_string()
                        }
                    };
                    let form = match (&w.feminine, tk.fem) {
                        (Some(f), Some(true)) => form_of(f),
                        (Some(f), None) if w.show_both => {
                            format!("{}/{}", form_of(&w.an), form_of(f))
                        }
                        _ => form_of(&w.an),
                    };
                    let mut o = self.word_out(&res, form, None);
                    if w.feminine.is_some() && tk.fem.is_none() && w.show_both {
                        o.notes.insert(0, "Masculine/feminine: English doesn't say which. Write 'female' or 'she is …' to choose.".into());
                    }
                    o
                }
                None => self.unknown(tk),
            },
            P::Unknown => {
                let capital = tk.surface.starts_with(|c: char| c.is_uppercase());
                if capital && !sentence_start {
                    Out {
                        text: tk.surface.clone(),
                        kind: Kind::MaybeName,
                        notes: vec![
                            "Not in the dictionary. Kept as it is because it's capitalised, so it may be a name. If it's an ordinary word, it has no translation yet.".into(),
                        ],
                    }
                } else {
                    self.unknown(tk)
                }
            }
            p => match self.resolve(&r.lemma, pos_str(p)) {
                Some(res) => {
                    let kind_name = res.word.pos == "name" && res.kind == Kind::Canon;
                    let mut o = self.word_out(&res, res.word.an.clone(), None);
                    if kind_name {
                        o.kind = Kind::Name;
                    }
                    if p == P::Adv && res.word.pos == "adj" && res.kind == Kind::Canon {
                        o.kind = Kind::Derived;
                        o.notes.insert(
                            0,
                            format!(
                                "Adverb made from the adjective {} (like snēl).",
                                res.word.an
                            ),
                        );
                    }
                    o
                }
                None => self.unknown(tk),
            },
        };
        if tk.genitive && out.kind != Kind::Unknown {
            out.text = self.noun_genitive(&out.text);
        }
        out
    }
}

// ── Driver ───────────────────────────────────────────────────────────────

pub(crate) fn translate(a: &Andur, text: &str, opts: &Options) -> Translation {
    let raws = tokenize(text);
    let mut pieces: Vec<Piece> = Vec::new();

    // Split into sentences after . ! ?
    let mut sentences: Vec<&[Raw]> = Vec::new();
    let mut s = 0;
    for i in 0..raws.len() {
        let end = !raws[i].word && matches!(raws[i].text.as_str(), "." | "!" | "?");
        let next_also_end = raws.get(i + 1).is_some_and(|n| {
            !n.word && matches!(n.text.as_str(), "." | "!" | "?" | "\"" | "”" | ")")
        });
        if end && !next_also_end {
            sentences.push(&raws[s..=i]);
            s = i + 1;
        }
    }
    if s < raws.len() {
        sentences.push(&raws[s..]);
    }

    for sent in sentences {
        let mut toks = a.analyse(sent);
        disambiguate(&mut toks);
        a.mark_gender(&mut toks);
        let question = toks
            .iter()
            .rev()
            .find(|t| t.p() == P::Punct)
            .is_some_and(|t| t.lower == "?");

        // Clauses: split at ; : and at conjunctions or commas once a verb has been seen.
        let mut items: Vec<Item> = Vec::new();
        let mut lo = 0;
        let mut verb_seen = false;
        for i in 0..toks.len() {
            let p = toks[i].p();
            let boundary = (p == P::Punct && matches!(toks[i].lower.as_str(), ";" | ":"))
                || (verb_seen && (p == P::Conj || (p == P::Punct && toks[i].lower == ",")));
            if boundary && i > lo {
                items.extend(a.clause(&toks, lo, i, question));
                lo = i;
                verb_seen = false;
            }
            if a.is_finite_candidate(&toks, i) {
                verb_seen = true;
            }
        }
        items.extend(a.clause(&toks, lo, toks.len(), question));

        let mut first = true;
        for k in 0..items.len() {
            let mut o = a.realize(&toks, &items, k, first);
            let src = match &items[k] {
                Item::Tok { i, .. } => toks[*i].surface.clone(),
                Item::Neg => "not".into(),
            };
            if o.kind == Kind::Punct {
                let glue = !matches!(o.text.as_str(), "(" | "“" | "\"" | "'");
                pieces.push(Piece {
                    text: o.text,
                    kind: o.kind,
                    source: src,
                    notes: o.notes,
                    glue,
                });
                continue;
            }
            if first {
                o.text = capitalize(&o.text);
                first = false;
            }
            if opts.no_macrons {
                o.text = fold(&o.text);
            }
            let glue = pieces
                .last()
                .is_some_and(|p| matches!(p.text.as_str(), "(" | "“"));
            pieces.push(Piece {
                text: o.text,
                kind: o.kind,
                source: src,
                notes: o.notes,
                glue,
            });
        }
    }

    let mut text = String::new();
    for p in &pieces {
        if !text.is_empty() && !p.glue {
            text.push(' ');
        }
        text.push_str(&p.text);
    }
    Translation { text, pieces }
}

#[cfg(test)]
mod tests {
    use crate::Andur;

    fn tr(s: &str) -> String {
        Andur::embedded().translate(s, &Default::default()).text
    }

    #[test]
    fn doc_examples() {
        assert_eq!(tr("I see the stone."), "Ik sē de stēn.");
        assert_eq!(tr("That house is big."), "Dat hūs is grōt.");
        assert_eq!(tr("You are a great friend."), "Dū bist en mikil frend.");
        assert_eq!(tr("What are you doing?"), "Wat makē dū?");
        assert_eq!(
            tr("The sun shines over the sea."),
            "De sunne skīnt ofer de sē."
        );
        assert_eq!(
            tr("I have seen a big ship."),
            "Ik habē gesēn en grōt schip."
        );
        assert_eq!(tr("I do not go."), "Ik nē gān.");
        assert_eq!(tr("That is my house."), "Dat is mīn hūs.");
    }

    #[test]
    fn verbs() {
        assert_eq!(tr("He sees the king."), "Hi sēt de kuning.");
        assert_eq!(tr("We see the ships."), "Wī sēen de schipen.");
        assert_eq!(tr("I saw the sea."), "Ik gesē de sē.");
        assert_eq!(tr("They went."), "Hī gegān.");
        assert_eq!(tr("She doesn't come."), "Sī nē komt.");
        assert_eq!(
            tr("The king and the queen see the ship."),
            "De kuning and de kuningja sēen det schip."
        );
    }

    #[test]
    fn word_order() {
        assert_eq!(tr("Today I see the stone."), "Hūt sē ik de stēn.");
        assert_eq!(tr("Now, we go."), "Nu gān wī.");
        assert_eq!(tr("Do you see the stone?"), "Sē dū de stēn?");
        assert_eq!(tr("Where is the king?"), "Wār is de kuning?");
        assert_eq!(tr("Give us strength."), "Giv uns kraft.");
        assert_eq!(tr("Be brave!"), "Bē dapper!");
        assert_eq!(
            tr("The captain of the ship sees the coast."),
            "De kapitān fon det schip sēt de kūste."
        );
        assert_eq!(
            tr("In the morning the king goes."),
            "In de mōrgen gāt de kuning."
        );
    }

    #[test]
    fn word_class_from_context() {
        // past an adverb: still a verb
        assert_eq!(tr("They will never fight."), "Hī wiljen nigē fechtē.");
        // adjective before a noun, noun before a verb
        assert_eq!(tr("The deep sea is calm."), "De dīp sē is stil.");
        assert_eq!(
            tr("The noble knight sees the ship."),
            "De ēdel rīttār sēt det schip."
        );
        assert_eq!(
            tr("The general attacks the fort."),
            "De generāl angreift de fort."
        );
    }

    #[test]
    fn feminine_titles() {
        assert_eq!(
            tr("The earl sees the ship."),
            "De eirl/eirlja sēt det schip."
        );
        assert_eq!(
            tr("The female earl sees the ship."),
            "De eirlja sēt det schip."
        );
        assert_eq!(tr("She is an earl."), "Sī is en eirlja.");
        assert_eq!(tr("He is an earl."), "Hi is en eirl.");
        assert_eq!(
            tr("The lady jarl and the male jarl came."),
            "De jarlja and de jarl gekom."
        );
        assert_eq!(tr("The king sees the ship."), "De kuning sēt det schip.");
        assert_eq!(tr("She is the captain."), "Sī is de kapitān.");
    }

    #[test]
    fn fallbacks() {
        let a = Andur::embedded();
        let t = a.translate("The duchess has a musket.", &Default::default());
        assert_eq!(t.text, "De hertugja habt en muskete.");
        let t = a.translate("I see the wolf.", &Default::default());
        assert!(t
            .pieces
            .iter()
            .any(|p| p.text == "wulf" && p.kind == crate::Kind::Generated));
        let t = a.translate("I see the xylophone.", &Default::default());
        assert!(t.text.contains("[xylophone]"));
    }
}
