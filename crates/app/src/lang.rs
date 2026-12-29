//! The interface's language. A text is written in English where it is shown, inside `t!`, and shown in the language
//! chosen (View > Language): `t!("Save")`, `t!("and {more} more", more)`, `t!("{n} of {all}", n = done, all = total)`.
//! The translations are in `words/<language>.json`, kept with `tools/words.py`; a text without one stays in English.
//!
//! Only what is shown is translated: never a name a model, a setting, a pane's place or a comparison holds.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    Portuguese,
    Spanish,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::English, Language::Portuguese, Language::Spanish];

    /// Its name in itself.
    pub fn name(self) -> &'static str {
        ["English", "Português (Brasil)", "Español"][self as usize]
    }

    /// What the settings hold.
    pub fn code(self) -> &'static str {
        ["en", "pt", "es"][self as usize]
    }

    /// The language of a code (`pt`, `pt-BR`, `es_419`); English for any other.
    pub fn of(code: &str) -> Language {
        let two = code.get(..2).unwrap_or_default().to_lowercase();
        Self::ALL.into_iter().find(|l| l.code() == two).unwrap_or(Language::English)
    }
}

static NOW: AtomicU8 = AtomicU8::new(0);

pub fn now() -> Language {
    Language::ALL[NOW.load(Ordering::Relaxed) as usize]
}

/// The interface in this language from the next frame on.
pub fn set(language: Language) {
    NOW.store(language as u8, Ordering::Relaxed);
}

type Words = HashMap<String, String>;

fn words(language: Language) -> Option<&'static Words> {
    static PT: OnceLock<Words> = OnceLock::new();
    static ES: OnceLock<Words> = OnceLock::new();
    let (kept, file) = match language {
        Language::English => return None,
        Language::Portuguese => (&PT, include_str!("../words/pt.json")),
        Language::Spanish => (&ES, include_str!("../words/es.json")),
    };
    Some(kept.get_or_init(|| serde_json::from_str(file).unwrap_or_default()))
}

/// A text in the interface's language: through `t!`, or one of a table, written there inside `mark!` (for
/// `tools/words.py` to find it) and translated where it is shown.
pub fn tr(text: &str) -> &str {
    words(now()).and_then(|w| w.get(text)).map_or(text, String::as_str)
}

/// A text with its `{places}` filled.
pub fn fill(text: &str, values: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let place = rest.find('}').map(|end| &rest[1..end]);
        match place.and_then(|p| values.iter().find(|(name, _)| *name == p)) {
            Some((name, value)) => {
                out.push_str(&value.to_string());
                rest = &rest[name.len() + 2..];
            }
            // (a brace that is none of the places)
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A text of the interface in its language: `t!("Save")` (a `&'static str`), or with places (a `String`): `t!("and
/// {more} more", more)`, `t!("{n} of {all}", n = done, all = total)`. A number is given as it is shown: `share =
/// format!("{x:.1}")`.
#[macro_export]
macro_rules! t {
    ($text:literal) => {
        $crate::lang::tr($text)
    };
    ($text:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {
        $crate::lang::fill($crate::lang::tr($text), &[$((stringify!($name), &$crate::t!(@ $name $(= $value)?))),+])
    };
    (@ $name:ident) => { $name };
    (@ $name:ident = $value:expr) => { $value };
}

/// A text of the interface written in a table or a constant: itself, in English, `lang::tr` where it is shown.
#[macro_export]
macro_rules! mark {
    ($text:literal) => {
        $text
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts inside `t!` and `mark!` in a source, as the program has them.
    fn told(source: &str) -> Vec<String> {
        use regex::Regex;
        use std::sync::LazyLock;
        static START: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"(?s)\b(?:t|mark)!\(\s*("(?:[^"\\]|\\.)*")"#).unwrap());
        static NEXT_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\\r?\n\s*").unwrap());
        static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\u\{([0-9a-fA-F]+)\}").unwrap());
        START
            .captures_iter(source)
            .map(|c| {
                let text = NEXT_LINE.replace_all(&c[1], "").replace("\\'", "'");
                // (JSON's escapes are those used here, but for \u{...})
                let text = CODE.replace_all(&text, |c: &regex::Captures| {
                    char::from_u32(u32::from_str_radix(&c[1], 16).unwrap()).unwrap().to_string()
                });
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{text}: {e}"))
            })
            .collect()
    }

    fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                sources(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("lang.rs") {
                out.push(p);
            }
        }
    }

    fn places(text: &str) -> Vec<String> {
        static PLACE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new(r"\{\w*\}").unwrap());
        let mut p: Vec<String> = PLACE.find_iter(text).map(|m| m.as_str().to_string()).collect();
        p.sort();
        p
    }

    #[test]
    fn every_text_is_translated() {
        let mut files = Vec::new();
        sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let mut wrong = Vec::new();
        for f in files {
            for text in told(&std::fs::read_to_string(&f).unwrap()) {
                for l in [Language::Portuguese, Language::Spanish] {
                    let name = f.file_name().unwrap().to_string_lossy();
                    match words(l).unwrap().get(&text) {
                        None => wrong.push(format!("{name}: no {} for {text:?}", l.code())),
                        Some(w) if places(w) != places(&text) => {
                            wrong.push(format!("{name}: the places of {text:?} in {}: {w:?}", l.code()));
                        }
                        Some(_) => {}
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "python tools/words.py app --missing...\n{}", wrong.join("\n"));
    }

    #[test]
    fn places_filled_and_codes_read() {
        let (n, name) = (3, "a {b}");
        assert_eq!(
            fill("{n} of {all} in {name}, {other}", &[("n", &n), ("all", &7), ("name", &name)]),
            "3 of 7 in a {b}, {other}"
        );
        assert_eq!(fill("50 {", &[("n", &n)]), "50 {");
        assert_eq!(Language::of("pt-BR"), Language::Portuguese);
        assert_eq!(Language::of("ES_419"), Language::Spanish);
        assert_eq!(Language::of("fr"), Language::English);
        assert_eq!(Language::of(""), Language::English);
        assert_eq!(
            told(
                r#"t!("one \"two\" \u{2713} \
              three", x)"#
            ),
            ["one \"two\" ✓ three"]
        );
    }
}
