//! Small text helpers shared by the rest of the crate.

/// Remove macrons and other length marks: "stēn" → "sten". Used for matching
/// (people often leave the accents out, as the doc says) and for the
/// "no macrons" output option.
pub fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ā' | 'á' | 'à' | 'â' => 'a',
            'ē' | 'é' | 'è' | 'ê' => 'e',
            'ī' | 'í' | 'ì' | 'î' => 'i',
            'ō' | 'ó' | 'ò' | 'ô' => 'o',
            'ū' | 'ú' | 'ù' | 'û' => 'u',
            'ȳ' | 'ý' => 'y',
            'Ā' => 'A',
            'Ē' => 'E',
            'Ī' => 'I',
            'Ō' => 'O',
            'Ū' => 'U',
            'ǣ' => 'æ',
            other => other,
        })
        .collect()
}

/// Lowercase and fold, for dictionary lookups.
pub fn key(s: &str) -> String {
    fold(&s.to_lowercase())
}

pub fn is_vowel(c: char) -> bool {
    matches!(
        c,
        'a' | 'e'
            | 'i'
            | 'o'
            | 'u'
            | 'y'
            | 'ā'
            | 'ē'
            | 'ī'
            | 'ō'
            | 'ū'
            | 'ȳ'
            | 'æ'
            | 'ǣ'
            | 'ą'
            | 'į'
            | 'ǫ'
            | 'ô'
            | 'ǭ'
    )
}

pub fn is_long(c: char) -> bool {
    matches!(c, 'ā' | 'ē' | 'ī' | 'ō' | 'ū' | 'ȳ' | 'ǣ' | 'ô' | 'ǭ')
}

pub fn lengthen(c: char) -> char {
    match c {
        'a' => 'ā',
        'e' => 'ē',
        'i' => 'ī',
        'o' => 'ō',
        'u' => 'ū',
        'y' => 'ȳ',
        other => other,
    }
}

pub fn shorten(c: char) -> char {
    match c {
        'ā' => 'a',
        'ē' => 'e',
        'ī' => 'i',
        'ō' => 'o',
        'ū' => 'u',
        'ȳ' => 'y',
        other => other,
    }
}

/// Number of vowel groups ("syllables", roughly).
pub fn syllables(s: &str) -> usize {
    let mut n = 0;
    let mut prev = false;
    for c in s.chars() {
        let v = is_vowel(c);
        if v && !prev {
            n += 1;
        }
        prev = v;
    }
    n
}

pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

pub fn ends_with_any<'a>(s: &str, list: &[&'a str]) -> Option<&'a str> {
    list.iter().copied().find(|e| s.ends_with(e))
}
