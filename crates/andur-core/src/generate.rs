//! Word generation: Proto-Germanic roots through the doc's sound changes, and
//! German loans adapted to Andouran spelling.
//!
//! Every step is recorded so `andur word <english>` can show exactly how a word
//! was built. The rules follow the doc's section "How to construct words that
//! aren't in this document"; the few extra rules it needs are marked as such.

use crate::text::{is_long, is_vowel, lengthen, shorten};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub rule: String,
    pub result: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Generated {
    pub form: String,
    pub steps: Vec<Step>,
}

struct Trace {
    s: String,
    steps: Vec<Step>,
}

impl Trace {
    fn new(start: &str, what: &str) -> Self {
        Trace {
            s: start.to_string(),
            steps: vec![Step {
                rule: what.into(),
                result: start.into(),
            }],
        }
    }
    /// Apply `f`; record the step only if it changed the word.
    fn step(&mut self, rule: &str, f: impl FnOnce(&str) -> String) {
        let next = f(&self.s);
        if next != self.s {
            self.s = next;
            self.steps.push(Step {
                rule: rule.into(),
                result: self.s.clone(),
            });
        }
    }
    fn done(self) -> Generated {
        Generated {
            form: self.s,
            steps: self.steps,
        }
    }
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

fn is_cons(c: char) -> bool {
    c.is_alphabetic() && !is_vowel(c)
}

fn first_vowel(v: &[char]) -> Option<usize> {
    v.iter().position(|&c| is_vowel(c))
}

/// Proto-Germanic root → Modern Andouran.
pub fn from_pgmc(root: &str, pos: &str) -> Generated {
    let start = root
        .trim()
        .to_lowercase()
        .replace('ƀ', "b")
        .replace('ǥ', "g")
        .replace('*', "");
    let mut t = Trace::new(&start, "Proto-Germanic root");
    let verb = pos == "verb";

    // Step 2 of the doc: remove the Proto-Germanic endings.
    if verb {
        t.step(
            "Drop the Proto-Germanic verb ending (-aną, -janą, -ōną …)",
            |s| {
                for e in ["ijaną", "janą", "ōną", "āną", "aną", "an"] {
                    if s.ends_with(e) && s.chars().count() > e.chars().count() + 1 {
                        return s[..s.len() - e.len()].to_string();
                    }
                }
                s.to_string()
            },
        );
    } else {
        t.step("Drop the Proto-Germanic ending (-az, -ą, -iz, -uz)", |s| {
            for e in ["az", "ą", "iz", "uz"] {
                if s.ends_with(e) && s.chars().count() > e.chars().count() + 1 {
                    return s[..s.len() - e.len()].to_string();
                }
            }
            s.to_string()
        });
        t.step("o at the end of a word becomes a", |s| {
            for e in ["ǭ", "ô", "ō"] {
                if let Some(stem) = s.strip_suffix(e) {
                    return format!("{stem}a");
                }
            }
            s.to_string()
        });
        t.step("Final -z is lost", |s| match s.strip_suffix('z') {
            Some(stem) if !stem.is_empty() => stem.to_string(),
            _ => s.to_string(),
        });
        t.step("Final -s of root nouns is lost", |s| {
            let v = chars(s);
            if v.len() > 3 && v[v.len() - 1] == 's' && is_cons(v[v.len() - 2]) {
                v[..v.len() - 1].iter().collect()
            } else {
                s.to_string()
            }
        });
    }
    t.step(
        "j or w after a consonant at the end of the stem is lost",
        |s| {
            let v = chars(s);
            if v.len() > 2 && matches!(v[v.len() - 1], 'j' | 'w') && is_cons(v[v.len() - 2]) {
                v[..v.len() - 1].iter().collect()
            } else {
                s.to_string()
            }
        },
    );

    // Not in the doc, but every West Germanic language has it and Andouran
    // spelling has no z for this sound.
    t.step("z becomes r (West Germanic change, not in the doc)", |s| {
        s.replace('z', "r")
    });

    // Step 3: vowel changes. ē → ī must come before ai → ē, or stainaz would end up stīn.
    t.step("ē becomes ī (in the stressed syllable)", |s| {
        let mut v = chars(s);
        if let Some(i) = first_vowel(&v) {
            if v[i] == 'ē' {
                v[i] = 'ī';
            }
        }
        v.into_iter().collect()
    });
    t.step("ai becomes ē", |s| s.replace("ai", "ē"));
    t.step("au becomes ō", |s| s.replace("au", "ō"));
    t.step("ei, eu and iu become ī", |s| {
        s.replace("ei", "ī").replace("eu", "ī").replace("iu", "ī")
    });
    t.step("Nasal vowels lose their nasality", |s| {
        s.replace('ą', "a")
            .replace('į', "i")
            .replace('ǫ', "o")
            .replace('ǭ', "o")
            .replace('ô', "o")
    });
    t.step("Long vowels shorten in unstressed syllables", |s| {
        let mut v = chars(s);
        if let Some(first) = first_vowel(&v) {
            // skip the whole first vowel group
            let mut i = first;
            while i < v.len() && is_vowel(v[i]) {
                i += 1;
            }
            let last = v.len().saturating_sub(1);
            for j in i..v.len() {
                if is_long(v[j]) && j != last {
                    v[j] = shorten(v[j]);
                }
            }
        }
        v.into_iter().collect()
    });

    // Step 4: consonant changes.
    t.step("þ and ð become d", |s| s.replace(['þ', 'ð'], "d"));
    t.step("hw becomes w", |s| s.replace("hw", "w"));
    t.step("h before l, r, n is lost (like hw → w)", |s| {
        for p in ["hl", "hr", "hn"] {
            if let Some(rest) = s.strip_prefix(p) {
                return format!("{}{rest}", &p[1..]);
            }
        }
        s.to_string()
    });
    t.step("ht becomes cht (as in nacht, licht)", |s| {
        s.replace("ht", "cht")
    });
    t.step("b between vowels becomes v (as in givē, havē)", |s| {
        let mut v = chars(s);
        for i in 1..v.len().saturating_sub(1) {
            if v[i] == 'b' && is_vowel(v[i - 1]) && is_vowel(v[i + 1]) {
                v[i] = 'v';
            }
        }
        v.into_iter().collect()
    });
    t.step(
        "b at the end of a word becomes f (as in laubą → lōf)",
        |s| match s.strip_suffix('b') {
            Some(stem) => format!("{stem}f"),
            None => s.to_string(),
        },
    );
    t.step("w at the end of a word after a vowel is lost", |s| {
        let v = chars(s);
        if v.len() > 2 && v[v.len() - 1] == 'w' && is_vowel(v[v.len() - 2]) {
            v[..v.len() - 1].iter().collect()
        } else {
            s.to_string()
        }
    });
    t.step(
        "sk before a front vowel becomes sch (Low German influence)",
        |s| {
            let v = chars(s);
            if v.len() > 2
                && v[0] == 's'
                && v[1] == 'k'
                && matches!(v[2], 'e' | 'i' | 'ē' | 'ī' | 'y')
            {
                format!("sch{}", v[2..].iter().collect::<String>())
            } else {
                s.to_string()
            }
        },
    );
    // Short vowels lengthen in one-syllable words before a single voiced
    // consonant: dagaz → dāg, but skipą → schip. Must run before double
    // consonants are simplified, so fullaz stays ful.
    t.step(
        "The vowel of a one-syllable stem lengthens before a voiced consonant (dagaz → dāg)",
        |s| {
            let mut v = chars(s);
            let vowels: Vec<usize> = (0..v.len()).filter(|&i| is_vowel(v[i])).collect();
            if vowels.len() == 1 && !is_long(v[vowels[0]]) {
                let i = vowels[0];
                let tail: Vec<char> = v[i + 1..].to_vec();
                let ok = tail.is_empty()
                    || (tail.len() == 1
                        && matches!(tail[0], 'b' | 'd' | 'g' | 'v' | 'l' | 'r' | 'm' | 'n'));
                if ok {
                    v[i] = lengthen(v[i]);
                }
            }
            v.into_iter().collect()
        },
    );
    if !verb {
        t.step("Double consonants at the end are simplified", |s| {
            let v = chars(s);
            let n = v.len();
            if n > 2 && v[n - 1] == v[n - 2] && is_cons(v[n - 1]) {
                v[..n - 1].iter().collect()
            } else {
                s.to_string()
            }
        });
    }
    t.step(
        "A vowel is inserted before a final l, r or n after a consonant",
        |s| {
            let v = chars(s);
            let n = v.len();
            if n > 2
                && matches!(v[n - 1], 'l' | 'r' | 'n')
                && is_cons(v[n - 2])
                && !matches!(v[n - 2], 'l' | 'r' | 'n' | 'm')
            {
                let mut out: String = v[..n - 1].iter().collect();
                out.push('e');
                out.push(v[n - 1]);
                out
            } else {
                s.to_string()
            }
        },
    );

    if verb {
        t.step("Verbs take the infinitive ending -ē", |s| format!("{s}ē"));
    }
    t.done()
}

/// German word → Andouran spelling.
pub fn from_german(de: &str, pos: &str) -> Generated {
    let start = de.trim().to_string();
    let mut t = Trace::new(&start, "German source word");
    t.step("Lowercase", |s| s.to_lowercase());
    t.step("ß becomes ss", |s| s.replace('ß', "ss"));
    t.step("ck and c become k (sch and ch stay)", |s| {
        s.replace("sch", "\u{1}")
            .replace("ch", "\u{2}")
            .replace("ck", "k")
            .replace('c', "k")
            .replace('\u{2}', "ch")
            .replace('\u{1}', "sch")
    });
    t.step("z becomes ts", |s| s.replace("tz", "ts").replace('z', "ts"));
    t.step("eu and äu become oi", |s| {
        s.replace("äu", "oi").replace("eu", "oi")
    });
    t.step("ie becomes ī", |s| s.replace("ie", "ī"));
    t.step("ä, ö, ü become e, ō, ū", |s| {
        s.replace('ä', "e").replace('ö', "ō").replace('ü', "ū")
    });
    t.step("Double vowels and vowel + h become long vowels", |s| {
        let mut out = s.replace("aa", "ā").replace("ee", "ē").replace("oo", "ō");
        for (a, b) in [("ah", "ā"), ("eh", "ē"), ("oh", "ō"), ("uh", "ū")] {
            // only before a consonant or the end, and not 'ch'
            let mut res = String::new();
            let v: Vec<char> = out.chars().collect();
            let a0 = a.chars().next().unwrap();
            let mut i = 0;
            while i < v.len() {
                if i + 1 < v.len()
                    && v[i] == a0
                    && v[i + 1] == 'h'
                    && (i + 2 >= v.len() || !is_vowel(v[i + 2]))
                    && (i == 0 || v[i - 1] != 'c')
                {
                    res.push_str(b);
                    i += 2;
                } else {
                    res.push(v[i]);
                    i += 1;
                }
            }
            out = res;
        }
        out
    });
    t.step("ph, th, qu become f, t, kw", |s| {
        s.replace("ph", "f").replace("th", "t").replace("qu", "kw")
    });
    if pos == "verb" {
        t.step("German -en infinitive becomes Andouran -ē", |s| {
            match s.strip_suffix("en") {
                Some(stem) => format!("{stem}ē"),
                None => format!("{s}ē"),
            }
        });
    }
    t.done()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words from the doc that come from a known Proto-Germanic root: the generator
    /// must reproduce them, or the rules are wrong.
    #[test]
    fn doc_words_regenerate() {
        for (root, pos, want) in [
            ("stainaz", "noun", "stēn"),
            ("laubą", "noun", "lōf"),
            ("hērą", "noun", "hīr"),
            ("dagaz", "noun", "dāg"),
            ("kuningaz", "noun", "kuning"),
            ("grautaz", "adj", "grōt"),
            ("kaldaz", "adj", "kald"),
            ("gōdaz", "adj", "gōd"),
            ("hūsą", "noun", "hūs"),
            ("skipą", "noun", "schip"),
            ("nahts", "noun", "nacht"),
            ("saiwiz", "noun", "sē"),
            ("fullaz", "adj", "ful"),
            ("drinkaną", "verb", "drinkē"),
        ] {
            let g = from_pgmc(root, pos);
            assert_eq!(g.form, want, "{root}: {:#?}", g.steps);
        }
    }

    #[test]
    fn german_loans() {
        assert_eq!(from_german("Kanone", "noun").form, "kanone");
        assert_eq!(from_german("Straße", "noun").form, "strasse");
        assert_eq!(from_german("Offizier", "noun").form, "offitsīr");
        assert_eq!(from_german("marschieren", "verb").form, "marschīrē");
    }
}
