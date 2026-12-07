//! English morphology: finding the dictionary form of an English word, and
//! inflecting English words again for gloss mode.

use crate::data::EnglishFile;
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct English {
    /// past form → lemma
    past: HashMap<String, String>,
    /// participle form → lemma
    participle: HashMap<String, String>,
    /// lemma → (past, participle)
    forms: HashMap<String, (String, String)>,
    /// plural → singular
    singular: HashMap<String, String>,
    /// singular → plural
    plural: HashMap<String, String>,
}

/// What an English suffix told us about a word.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Feat {
    pub plural: bool,
    pub third: bool,
    pub past: bool,
    pub participle: bool,
    pub ing: bool,
}

/// One possible reading of an English word form: lemma + what the ending meant.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub lemma: String,
    pub feat: Feat,
    /// "noun", "verb", "adj", "adv" or "" when the ending doesn't say.
    pub pos_hint: &'static str,
}

impl English {
    pub(crate) fn new(f: EnglishFile) -> Self {
        let mut e = English::default();
        for (lemma, [past, part]) in f.verbs {
            e.past.insert(past.clone(), lemma.clone());
            e.participle.insert(part.clone(), lemma.clone());
            e.forms.insert(lemma, (past, part));
        }
        for (sg, pl) in f.plurals {
            e.singular.insert(pl.clone(), sg.clone());
            e.plural.insert(sg, pl);
        }
        e
    }

    /// All the ways `w` (lowercase) could be an inflected form. The plain word
    /// itself always comes first.
    pub fn candidates(&self, w: &str) -> Vec<Candidate> {
        let mut out = vec![Candidate {
            lemma: w.to_string(),
            feat: Feat::default(),
            pos_hint: "",
        }];
        let mut push = |lemma: String, feat: Feat, pos_hint: &'static str| {
            if !lemma.is_empty() && lemma != w {
                out.push(Candidate {
                    lemma,
                    feat,
                    pos_hint,
                });
            }
        };
        if let Some(l) = self.past.get(w) {
            let both = self.participle.get(w) == Some(l);
            push(
                l.clone(),
                Feat {
                    past: true,
                    participle: both,
                    ..Default::default()
                },
                "verb",
            );
        }
        if let Some(l) = self.participle.get(w) {
            push(
                l.clone(),
                Feat {
                    participle: true,
                    ..Default::default()
                },
                "verb",
            );
        }
        if let Some(l) = self.singular.get(w) {
            push(
                l.clone(),
                Feat {
                    plural: true,
                    ..Default::default()
                },
                "noun",
            );
        }
        let plural_s = Feat {
            plural: true,
            ..Default::default()
        };
        let third_s = Feat {
            third: true,
            ..Default::default()
        };
        let ed = Feat {
            past: true,
            participle: true,
            ..Default::default()
        };
        let ing = Feat {
            ing: true,
            ..Default::default()
        };

        if let Some(stem) = w.strip_suffix("ies") {
            push(format!("{stem}y"), plural_s, "noun");
            push(format!("{stem}y"), third_s, "verb");
        }
        if let Some(stem) = w.strip_suffix("ves") {
            push(format!("{stem}f"), plural_s, "noun");
            push(format!("{stem}fe"), plural_s, "noun");
        }
        if let Some(stem) = w.strip_suffix("es") {
            push(stem.to_string(), plural_s, "noun");
            push(stem.to_string(), third_s, "verb");
        }
        if let Some(stem) = w.strip_suffix('s') {
            if !w.ends_with("ss") && !w.ends_with("us") {
                push(stem.to_string(), plural_s, "noun");
                push(stem.to_string(), third_s, "verb");
            }
        }
        if let Some(stem) = w.strip_suffix("ied") {
            push(format!("{stem}y"), ed, "verb");
        }
        if let Some(stem) = w.strip_suffix("ed") {
            push(stem.to_string(), ed, "verb");
            push(format!("{stem}e"), ed, "verb");
            push(undouble(stem), ed, "verb");
        }
        if let Some(stem) = w.strip_suffix("ing") {
            if stem.len() >= 2 {
                push(stem.to_string(), ing, "verb");
                push(format!("{stem}e"), ing, "verb");
                push(undouble(stem), ing, "verb");
                if let Some(s2) = stem.strip_suffix('y') {
                    push(format!("{s2}ie"), ing, "verb");
                }
            }
        }
        if let Some(stem) = w.strip_suffix("ily") {
            push(format!("{stem}y"), Feat::default(), "adv");
        }
        if let Some(stem) = w.strip_suffix("ly") {
            if stem.len() >= 3 {
                push(stem.to_string(), Feat::default(), "adv");
            }
        }
        out
    }

    /// Possible singulars of a plural noun: irregular (seamen → seaman) or -s / -es.
    pub fn singulars_of(&self, w: &str) -> Vec<String> {
        let mut v = Vec::new();
        if let Some(s) = self.singular.get(w) {
            v.push(s.clone());
        }
        if let Some(stem) = w.strip_suffix("men") {
            v.push(format!("{stem}man"));
        }
        if let Some(stem) = w.strip_suffix("es") {
            v.push(stem.to_string());
        }
        if let Some(stem) = w.strip_suffix('s') {
            v.push(stem.to_string());
        }
        v
    }

    pub fn plural_of(&self, w: &str) -> String {
        // "senior seaman" → "senior seamen": pluralise the last word
        if let Some((head, last)) = w.rsplit_once(' ') {
            return format!("{head} {}", self.plural_of(last));
        }
        if let Some(p) = self.plural.get(w) {
            return p.clone();
        }
        if let Some(stem) = w.strip_suffix("man") {
            return format!("{stem}men");
        }
        if w.ends_with('s') || w.ends_with("sh") || w.ends_with("ch") || w.ends_with('x') {
            format!("{w}es")
        } else if w.ends_with('y') && !w.ends_with("ay") && !w.ends_with("ey") && !w.ends_with("oy")
        {
            format!("{}ies", &w[..w.len() - 1])
        } else {
            format!("{w}s")
        }
    }

    pub fn third_of(&self, w: &str) -> String {
        match w {
            "be" => "is".into(),
            "have" => "has".into(),
            "do" => "does".into(),
            "go" => "goes".into(),
            "can" | "must" | "shall" | "may" => w.into(),
            _ => self.plural_of(w),
        }
    }

    pub fn past_of(&self, w: &str) -> String {
        if let Some((p, _)) = self.forms.get(w) {
            return p.clone();
        }
        regular_ed(w)
    }

    pub fn participle_of(&self, w: &str) -> String {
        if let Some((_, p)) = self.forms.get(w) {
            return p.clone();
        }
        regular_ed(w)
    }
}

fn undouble(stem: &str) -> String {
    let b = stem.as_bytes();
    if b.len() >= 3 && b[b.len() - 1] == b[b.len() - 2] {
        stem[..stem.len() - 1].to_string()
    } else {
        String::new()
    }
}

fn regular_ed(w: &str) -> String {
    if w.ends_with('e') {
        format!("{w}d")
    } else if w.ends_with('y') && !w.ends_with("ay") && !w.ends_with("ey") {
        format!("{}ied", &w[..w.len() - 1])
    } else {
        format!("{w}ed")
    }
}
