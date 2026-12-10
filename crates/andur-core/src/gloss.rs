//! Andouran → English gloss: a word-by-word breakdown plus a rough readable line.
//!
//! Matching ignores macrons and case, and knows every spelling variant, so
//! "Ik se de sten", "dag" and "dagh" all work.

use crate::data::Word;
use crate::text::{capitalize, key};
use crate::{Andur, Kind};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub(crate) struct Hit {
    /// English dictionary form
    lemma: String,
    /// What the ending says: "", "plural", "3rd sg", "past" …
    tag: &'static str,
    /// The English word as it reads in this form ("sees")
    readable: String,
    kind: Kind,
    pos: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GlossWord {
    /// The Andouran word as written
    pub an: String,
    /// English dictionary form, or "?" if unknown
    pub en: String,
    /// What the form means: "plural", "3rd sg", "past" …
    pub tag: String,
    /// The word in the readable line
    pub readable: String,
    pub kind: Kind,
    /// Other possible meanings
    pub alternatives: Vec<String>,
    pub punct: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Gloss {
    pub words: Vec<GlossWord>,
    pub readable: String,
}

pub(crate) fn build_index(a: &Andur) -> HashMap<String, Vec<Hit>> {
    let mut idx: HashMap<String, Vec<Hit>> = HashMap::new();
    let mut add =
        |form: &str, lemma: &str, tag: &'static str, readable: String, kind: Kind, pos: &str| {
            let k = key(form);
            let v = idx.entry(k).or_default();
            if !v.iter().any(|h| h.lemma == lemma && h.tag == tag) {
                v.push(Hit {
                    lemma: lemma.into(),
                    tag,
                    readable,
                    kind,
                    pos: pos.into(),
                });
            }
        };

    // Grammar words first, so they win over lexicon homographs.
    let g = &a.grammar;
    let subject = ["i", "you", "he", "she", "it", "we", "they", "ye", "us"];
    for en in subject {
        if let Some(p) = g.pronouns.get(en) {
            let readable = if en == "i" {
                "I".to_string()
            } else {
                en.to_string()
            };
            add(&p.an, en, "", readable, Kind::Canon, "gram");
        }
    }
    for (en, p) in &g.possessives {
        if !matches!(en.as_str(), "mine" | "yours") {
            add(&p.an, en, "possessive", en.clone(), Kind::Canon, "gram");
        }
    }
    add(
        &g.article.definite,
        "the",
        "",
        "the".into(),
        Kind::Canon,
        "gram",
    );
    add(
        &g.article.definite_neuter,
        "the",
        "neuter",
        "the".into(),
        Kind::Canon,
        "gram",
    );
    add(
        &g.article.indefinite,
        "a",
        "",
        "a".into(),
        Kind::Canon,
        "gram",
    );
    for v in &g.article.definite_variants {
        add(v, "the", "old form", "the".into(), Kind::Canon, "gram");
    }
    add(
        &g.verb.negation,
        "not",
        "",
        "not".into(),
        Kind::Canon,
        "gram",
    );
    add(
        &g.be.first_singular,
        "be",
        "1st sg",
        "am".into(),
        Kind::Canon,
        "gram",
    );
    add(
        &g.be.second_singular,
        "be",
        "2nd sg",
        "are".into(),
        Kind::Canon,
        "gram",
    );
    add(
        &g.be.third_singular,
        "be",
        "3rd sg",
        "is".into(),
        Kind::Canon,
        "gram",
    );
    add(
        &g.be.plural,
        "be",
        "plural",
        "are".into(),
        Kind::Canon,
        "gram",
    );
    add(&g.be.past, "be", "past", "was".into(), Kind::Canon, "gram");

    let mut add_word = |w: &Word, kind: Kind| {
        let en = w.en.clone();
        let mut forms = vec![w.an.clone()];
        forms.extend(w.variants.iter().cloned());
        for f in &forms {
            let alt = Word {
                an: f.clone(),
                ..w.clone()
            };
            let plain = if w.pos == "name" {
                capitalize(&en)
            } else {
                en.clone()
            };
            add(f, &en, "", plain, kind, &w.pos);
            match w.pos.as_str() {
                "noun" => {
                    let pl = a.noun_plural(if f == &w.an { w } else { &alt });
                    add(&pl, &en, "plural", a.english.plural_of(&en), kind, &w.pos);
                    add(
                        &a.noun_genitive(f),
                        &en,
                        "genitive",
                        format!("{en}'s"),
                        kind,
                        &w.pos,
                    );
                    add(
                        &a.noun_genitive(&pl),
                        &en,
                        "plural genitive",
                        format!("{}'", a.english.plural_of(&en)),
                        kind,
                        &w.pos,
                    );
                }
                "name" => add(
                    &a.noun_genitive(f),
                    &en,
                    "genitive",
                    format!("{}'s", capitalize(&en)),
                    kind,
                    &w.pos,
                ),
                "verb" => {
                    use crate::{Person, VerbForm::*};
                    let src = if f == &w.an { w } else { &alt };
                    let third = a.verb(src, Present(Person::THIRD_SG)).0;
                    let plural = a.verb(src, Present(Person { n: 3, plural: true })).0;
                    let past = a.verb(src, Past(Person::THIRD_SG)).0;
                    let part = a.verb(src, Participle).0;
                    add(&third, &en, "3rd sg", a.english.third_of(&en), kind, &w.pos);
                    add(&plural, &en, "plural", en.clone(), kind, &w.pos);
                    add(&past, &en, "past", a.english.past_of(&en), kind, &w.pos);
                    add(
                        &part,
                        &en,
                        "participle",
                        a.english.participle_of(&en),
                        kind,
                        &w.pos,
                    );
                }
                _ => {}
            }
        }
    };
    for w in a.words() {
        add_word(
            w,
            if w.is_canon() {
                Kind::Canon
            } else {
                Kind::Proposed
            },
        );
    }
    // Generated and loan words, so the translator's own output can be read back.
    for r in a.roots() {
        if let Some(res) = a.resolve(&r.en, Some(&r.pos)) {
            if res.kind == Kind::Generated {
                add_word(&res.word, Kind::Generated);
            }
        }
    }
    for l in a.loans() {
        if let Some(res) = a.resolve(&l.en, Some(&l.pos)) {
            if res.kind == Kind::Loan {
                add_word(&res.word, Kind::Loan);
            }
        }
    }
    // Feminine titles: eirlja → "female earl", jarljan → "female jarls".
    for w in a.words() {
        if let Some(f) = &w.feminine {
            let kind = if w.is_canon() {
                Kind::Canon
            } else {
                Kind::Proposed
            };
            let fw = Word {
                an: f.clone(),
                plural: None,
                ..w.clone()
            };
            for (form, tag, readable) in [
                (f.clone(), "feminine", format!("female {}", w.en)),
                (
                    a.noun_plural(&fw),
                    "feminine plural",
                    format!("female {}", a.english.plural_of(&w.en)),
                ),
            ] {
                let v = idx.entry(key(&form)).or_default();
                if v.is_empty() {
                    v.push(Hit {
                        lemma: w.en.clone(),
                        tag,
                        readable,
                        kind,
                        pos: w.pos.clone(),
                    });
                }
            }
        }
    }
    // Prefer canon readings when a form has several.
    for v in idx.values_mut() {
        v.sort_by_key(|h| match h.kind {
            Kind::Canon => 0,
            Kind::Proposed => 1,
            _ => 2,
        });
    }
    idx
}

impl Andur {
    fn gloss_lookup(&self, word: &str) -> Option<Vec<Hit>> {
        let k = key(word);
        if let Some(h) = self.gloss_index.get(&k) {
            return Some(h.clone());
        }
        // Forms the index doesn't list: strip a prefix or ending and try again.
        let mut out = Vec::new();
        let try_base =
            |base: &str, pos: &[&str], tag: &'static str, f: &dyn Fn(&str) -> String| -> Vec<Hit> {
                self.gloss_index
                    .get(base)
                    .map(|hs| {
                        hs.iter()
                            .filter(|h| h.tag.is_empty() && pos.contains(&h.pos.as_str()))
                            .map(|h| Hit {
                                lemma: h.lemma.clone(),
                                tag,
                                readable: f(&h.lemma),
                                kind: h.kind,
                                pos: h.pos.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };
        if let Some(b) = k.strip_prefix("ge") {
            out.extend(try_base(b, &["verb"], "past", &|l| self.english.past_of(l)));
        }
        // Bare imperative: giv → givē, lūter → lūterē (keys are macron-free).
        out.extend(try_base(&format!("{k}e"), &["verb"], "command", &|l| l.to_string()));
        if let Some(b) = k.strip_suffix("en") {
            out.extend(try_base(b, &["noun"], "plural", &|l| {
                self.english.plural_of(l)
            }));
            out.extend(try_base(b, &["verb"], "plural", &|l| l.to_string()));
            out.extend(try_base(b, &["adj"], "inflected", &|l| l.to_string()));
        }
        if let Some(b) = k.strip_suffix("es") {
            out.extend(try_base(b, &["noun", "name"], "genitive", &|l| {
                format!("{l}'s")
            }));
        }
        if let Some(b) = k.strip_suffix('s') {
            out.extend(try_base(b, &["noun", "name"], "genitive", &|l| {
                format!("{l}'s")
            }));
        }
        if let Some(b) = k.strip_suffix('t') {
            out.extend(try_base(b, &["verb"], "3rd sg", &|l| {
                self.english.third_of(l)
            }));
        }
        (!out.is_empty()).then_some(out)
    }
}

pub(crate) fn gloss(a: &Andur, text: &str) -> Gloss {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut toks: Vec<(String, bool)> = Vec::new();
    for c in text.chars() {
        if c.is_alphanumeric()
            || (c == '-' && !cur.is_empty())
            || ((c == '\'' || c == '’') && !cur.is_empty())
        {
            cur.push(c);
        } else {
            if !cur.is_empty() {
                toks.push((std::mem::take(&mut cur), true));
            }
            if !c.is_whitespace() {
                toks.push((c.to_string(), false));
            }
        }
    }
    if !cur.is_empty() {
        toks.push((cur, true));
    }

    // Word class of the previous word, to pick between homographs (sē = see / sea).
    let mut prev = String::new();
    let mut after_conj = false;
    for (t, is_word) in toks {
        if !is_word {
            prev.clear();
            words.push(GlossWord {
                readable: t.clone(),
                an: t,
                en: String::new(),
                tag: String::new(),
                kind: Kind::Punct,
                alternatives: vec![],
                punct: true,
            });
            continue;
        }
        match a.gloss_lookup(&t) {
            Some(mut hits) => {
                let want: &[&str] = match prev.as_str() {
                    "noun" | "name" if after_conj => &["noun", "name"],
                    "det" | "prep" | "adj" | "num" => &["noun", "name", "adj"],
                    "pron" | "noun" | "name" => &["verb", "gram"],
                    _ => &[],
                };
                if let Some(i) = hits.iter().position(|h| want.contains(&h.pos.as_str())) {
                    let h = hits.remove(i);
                    hits.insert(0, h);
                }
                let h = &hits[0];
                after_conj = h.pos == "conj";
                // "det schip": det before a noun or adjective is the article, not "it"
                if matches!(h.pos.as_str(), "noun" | "adj") {
                    if let Some(last) = words.last_mut().filter(|w| !w.punct && w.en == "it") {
                        let it = std::mem::take(&mut last.en);
                        last.alternatives.retain(|a| !a.starts_with("the"));
                        last.alternatives.insert(0, it);
                        last.en = "the".into();
                        last.tag = "neuter".into();
                        last.readable = "the".into();
                        prev = "det".into();
                    }
                }
                // "land and sē": a conjunction keeps the class of the word before it
                if h.pos != "conj" {
                    prev = match (h.pos.as_str(), h.lemma.as_str()) {
                        ("gram", "the" | "a") => "det".into(),
                        ("gram", _) if h.tag == "possessive" => "det".into(),
                        ("gram", "not") => "neg".into(),
                        ("gram", l) if !l.starts_with("be") => "pron".into(),
                        (p, _) => p.into(),
                    };
                }
                let alternatives = hits[1..]
                    .iter()
                    .map(|x| {
                        if x.tag.is_empty() {
                            x.lemma.clone()
                        } else {
                            format!("{} ({})", x.lemma, x.tag)
                        }
                    })
                    .fold(Vec::<String>::new(), |mut v, s| {
                        if !v.contains(&s) {
                            v.push(s);
                        }
                        v
                    });
                words.push(GlossWord {
                    an: t,
                    en: h.lemma.clone(),
                    tag: h.tag.into(),
                    readable: h.readable.clone(),
                    kind: h.kind,
                    alternatives,
                    punct: false,
                });
            }
            None => {
                prev.clear();
                let name = t.starts_with(|c: char| c.is_uppercase());
                words.push(GlossWord {
                    readable: if name { t.clone() } else { format!("[{t}]") },
                    an: t,
                    en: "?".into(),
                    tag: String::new(),
                    kind: if name { Kind::Name } else { Kind::Unknown },
                    alternatives: vec![],
                    punct: false,
                });
            }
        }
    }

    let mut readable = String::new();
    let mut start = true;
    for w in &words {
        if w.punct {
            readable.push_str(&w.readable);
            if matches!(w.readable.as_str(), "." | "!" | "?") {
                start = true;
            }
            continue;
        }
        if !readable.is_empty() {
            readable.push(' ');
        }
        readable.push_str(&if start {
            capitalize(&w.readable)
        } else {
            w.readable.clone()
        });
        start = false;
    }
    Gloss { words, readable }
}

#[cfg(test)]
mod tests {
    use crate::Andur;

    #[test]
    fn doc_sentences() {
        let a = Andur::embedded();
        assert_eq!(a.gloss("Ik sē de stēn.").readable, "I see the stone.");
        assert_eq!(
            a.gloss("De sunne skīnt ofer sē.").readable,
            "The sun shines over sea."
        );
        assert_eq!(a.gloss("Ik se de sten.").readable, "I see the stone.");
        assert_eq!(
            a.gloss("bring uns dagh and wermt").readable,
            "Bring us day and warmth"
        );
        assert_eq!(
            a.gloss("Ik havē gesēn en grōten schip.").readable,
            "I have seen a big ship."
        );
    }
}
