//! Translations of the full-screen interface.
//!
//! The English text is the key, so the code stays readable and a missing
//! translation falls back to English. To add a language, copy one of the `.tsv`
//! files next to this one, translate the second column, and add the language to
//! [`LANGUAGES`]. A test lists anything that is missing.

use std::cell::Cell;
use std::fmt::Display;

/// Code, own name, and translations of each language.
pub const LANGUAGES: [(&str, &str, &str); 4] = [
    ("en", "English", ""),
    ("de", "Deutsch", include_str!("de.tsv")),
    ("es", "Español", include_str!("es.tsv")),
    ("fr", "Français", include_str!("fr.tsv")),
];

thread_local! {
    /// Position of the language in use. Only the thread that draws needs it.
    static CURRENT: Cell<usize> = const { Cell::new(0) };
}

/// Switches to a language by its code. Empty means the one of the system.
pub fn set(code: &str) {
    let system = crate::platform::locale();
    CURRENT.set(position(if code.is_empty() { &system } else { code }));
}

/// Finds a language by a code such as `de`, `de-AT` or `de_AT.UTF-8`.
fn position(code: &str) -> usize {
    let short = code.split(['-', '_', '.']).next().unwrap_or_default();
    LANGUAGES
        .iter()
        .position(|(known, ..)| known.eq_ignore_ascii_case(short))
        .unwrap_or(0)
}

/// The setting that follows `code` when cycling: system, then each language.
pub fn next(code: &str) -> &'static str {
    let next = match code {
        "" => 0,
        _ => position(code) + 1,
    };
    LANGUAGES.get(next).map_or("", |(code, ..)| code)
}

/// How the setting is shown.
pub fn name(code: &str) -> &'static str {
    if code.is_empty() {
        t("same as the system")
    } else {
        LANGUAGES[position(code)].1
    }
}

/// Marks a text for translation where [`t`] cannot be called, such as in a
/// constant. The text still has to pass through [`t`] when it is shown.
pub const fn n(text: &'static str) -> &'static str {
    text
}

/// Translates a text.
pub fn t(text: &'static str) -> &'static str {
    lookup(LANGUAGES[CURRENT.get()].2, text).unwrap_or(text)
}

/// Translates a text and fills each `{}` in turn.
pub fn tf(text: &'static str, values: &[&dyn Display]) -> String {
    let mut parts = t(text).split("{}");
    let mut out = parts.next().unwrap_or_default().to_string();
    for (i, part) in parts.enumerate() {
        if let Some(value) = values.get(i) {
            out.push_str(&value.to_string());
        }
        out.push_str(part);
    }
    out
}

/// Finds a translation in the contents of a `.tsv` file.
fn lookup(table: &'static str, text: &str) -> Option<&'static str> {
    table
        .lines()
        .find_map(|line| line.strip_prefix(text)?.strip_prefix('\t'))
        .filter(|found| !found.is_empty())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// Texts inside `t("…")`, `tf("…")` and `n("…")`.
    fn marked(source: &str) -> BTreeSet<String> {
        let source = source.split("#[cfg(test)]").next().unwrap();
        let mut out = BTreeSet::new();
        for call in ["t(", "tf(", "n("] {
            for (at, _) in source.match_indices(call) {
                let before = source[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                    continue;
                }
                if let Some(text) = source[at + call.len()..].trim_start().strip_prefix('"') {
                    let end = text.find('"').unwrap();
                    assert!(!text[..end].contains('\\'), "escapes are not supported");
                    out.insert(text[..end].to_string());
                }
            }
        }
        out
    }

    #[test]
    fn every_language_is_complete() {
        let mut texts = BTreeSet::new();
        for source in [
            include_str!("mod.rs"),
            include_str!("../config.rs"),
            include_str!("../engine.rs"),
            include_str!("../modules/mod.rs"),
            include_str!("../tui/mod.rs"),
            include_str!("../tui/view.rs"),
            include_str!("../tui/worker.rs"),
        ] {
            texts.extend(marked(source));
        }
        assert!(texts.len() > 80, "{}", texts.len());
        let mut problems = Vec::new();
        for (code, _, table) in &LANGUAGES[1..] {
            for text in &texts {
                match lookup(table, text) {
                    None => problems.push(format!("{code}: missing: {text}")),
                    Some(found) if found.matches("{}").count() != text.matches("{}").count() => {
                        problems.push(format!("{code}: wrong number of {{}}: {text}"));
                    }
                    Some(_) => {}
                }
            }
            for line in table.lines() {
                let key = line.split('\t').next().unwrap();
                if !texts.contains(key) {
                    problems.push(format!("{code}: no longer used: {key}"));
                }
            }
        }
        assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    }

    #[test]
    fn picks_languages_by_code() {
        assert_eq!(LANGUAGES[position("de_AT.UTF-8")].0, "de");
        assert_eq!(LANGUAGES[position("es-MX")].0, "es");
        assert_eq!(position("xx"), 0);
        assert_eq!(position(""), 0);
        let mut code = "";
        for _ in 0..=LANGUAGES.len() {
            code = next(code);
        }
        assert_eq!(code, "", "cycling comes back to the start");
    }

    #[test]
    fn fills_in_values() {
        set("en");
        assert_eq!(tf("{} of {}", &[&1, &"x"]), "1 of x");
    }
}
