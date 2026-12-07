//! WebAssembly bindings. The web page calls these and gets JSON back.

use andur_core::{Andur, Options};
use serde::Serialize;
use std::sync::OnceLock;
use wasm_bindgen::prelude::*;

fn andur() -> &'static Andur {
    static A: OnceLock<Andur> = OnceLock::new();
    A.get_or_init(Andur::embedded)
}

fn json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"))
}

/// English → Andouran. Returns `{ text, pieces: [{ text, kind, source, notes, glue }] }`.
#[wasm_bindgen]
pub fn translate(text: &str, no_macrons: bool) -> String {
    json(&andur().translate(text, &Options { no_macrons }))
}

/// Andouran → English gloss. Returns `{ words: [...], readable }`.
#[wasm_bindgen]
pub fn gloss(text: &str) -> String {
    json(&andur().gloss(text))
}

#[derive(Serialize)]
struct Entry<'a> {
    en: &'a str,
    an: String,
    pos: &'a str,
    kind: &'static str,
    note: Option<String>,
    variants: &'a [String],
}

/// The whole wordbook: lexicon entries plus generated and loan words.
#[wasm_bindgen]
pub fn wordbook() -> String {
    let a = andur();
    let mut out: Vec<Entry> = a
        .words()
        .iter()
        .map(|w| Entry {
            en: &w.en,
            an: w.an.clone(),
            pos: &w.pos,
            kind: if w.is_canon() { "canon" } else { "proposed" },
            note: w.note.clone(),
            variants: &w.variants,
        })
        .collect();
    for r in a.roots() {
        if let Some(res) = a.resolve(&r.en, Some(&r.pos)) {
            if res.kind == andur_core::Kind::Generated {
                out.push(Entry {
                    en: &r.en,
                    an: res.word.an,
                    pos: &r.pos,
                    kind: "generated",
                    note: Some(format!("From Proto-Germanic *{}", r.pgmc)),
                    variants: &[],
                });
            }
        }
    }
    for l in a.loans() {
        if let Some(res) = a.resolve(&l.en, Some(&l.pos)) {
            if res.kind == andur_core::Kind::Loan {
                out.push(Entry {
                    en: &l.en,
                    an: res.word.an,
                    pos: &l.pos,
                    kind: "loan",
                    note: Some(format!("From German {}", l.de)),
                    variants: &[],
                });
            }
        }
    }
    json(&out)
}

/// How a single English word is translated, step by step.
#[wasm_bindgen]
pub fn explain(word: &str) -> String {
    json(&andur().explain(word))
}
