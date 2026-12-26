//! Interface language.
//!
//! Strings in the code stay English: the English text is also the key that the settings logic
//! compares against (row titles, tab names, search). [`tr`] returns the translation for the
//! current language, or the English text when there is none, so a missing entry never breaks
//! a screen.
//!
//! To add a language: write `data/i18n/<code>.json` as `{"English text": "translation"}`, add
//! it to [`TABLES`] and to [`LANGUAGES`]. `scripts/i18n-missing.py <code>` lists what is still
//! untranslated.

use std::collections::HashMap;
use std::sync::{Mutex, RwLock};

/// Compiled-in translation tables: (language code, JSON). English needs no table.
const TABLES: &[(&str, &str)] = &[("ru", include_str!("../../../data/i18n/ru.json"))];

/// Languages offered in Settings: (config value, name shown in the list). Each name is written
/// in its own language so it can be found whatever the current one is.
pub const LANGUAGES: &[(&str, &str)] = &[("auto", "Auto"), ("en", "English"), ("ru", "Русский")];

static CURRENT: RwLock<&'static str> = RwLock::new("en");

type Table = HashMap<String, String>;

fn parse(src: &str) -> Table {
    match serde_json::from_str(src) {
        Ok(map) => map,
        Err(e) => {
            eprintln!("[i18n] bad translation table: {e}");
            Table::new()
        }
    }
}

/// The parsed table for `code`, built once on first use (tables are kept for the whole run).
fn table(code: &str) -> Option<&'static Table> {
    static CACHE: Mutex<Vec<(&'static str, &'static Table)>> = Mutex::new(Vec::new());
    let mut cache = CACHE.lock().unwrap();
    if let Some((_, t)) = cache.iter().find(|(c, _)| *c == code) {
        return Some(t);
    }
    let (_, src) = TABLES.iter().find(|(c, _)| *c == code)?;
    let t: &'static Table = Box::leak(Box::new(parse(src)));
    cache.push((TABLES.iter().find(|(c, _)| *c == code)?.0, t));
    Some(t)
}

/// The translation of `s` in language `code`, or `s` itself.
fn lookup<'a>(code: &str, s: &'a str) -> &'a str {
    match table(code).and_then(|t| t.get(s)) {
        Some(v) => v.as_str(),
        None => s,
    }
}

/// The language code a setting resolves to. "auto" (and anything unknown) follows the system
/// locale (LC_ALL, LC_MESSAGES, then LANG); a code with no table resolves to English.
pub fn resolve(setting: &str) -> &'static str {
    let code = match setting {
        "auto" | "" => system_language(),
        other => other,
    };
    TABLES.iter().find(|(c, _)| *c == code).map_or("en", |(c, _)| c)
}

fn system_language() -> &'static str {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() && v != "C" && v != "POSIX" {
                return match v.split(['_', '.', '@']).next() {
                    Some("ru") => "ru",
                    _ => "en",
                };
            }
        }
    }
    "en"
}

/// Set the language from the config value (`"auto"`, `"en"`, `"ru"`, ...). Cheap: call it
/// whenever the config is loaded or changed.
pub fn set_language(setting: &str) {
    *CURRENT.write().unwrap() = resolve(setting);
}

/// The text to draw for an English string in the current language.
pub fn tr(s: &str) -> &str {
    let code = *CURRENT.read().unwrap();
    lookup(code, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_table_loads() {
        assert!(table("ru").is_some_and(|t| !t.is_empty()));
    }

    #[test]
    fn lookup_translates_known_and_keeps_unknown() {
        assert_eq!(lookup("ru", "Undo"), "Отменить");
        assert_eq!(lookup("ru", "Not a key in the table"), "Not a key in the table");
        assert_eq!(lookup("en", "Undo"), "Undo");
        assert_eq!(lookup("xx", "Undo"), "Undo");
    }

    #[test]
    fn explicit_codes_resolve() {
        assert_eq!(resolve("ru"), "ru");
        assert_eq!(resolve("en"), "en");
        assert_eq!(resolve("xx"), "en");
    }

    #[test]
    fn every_translation_is_non_empty() {
        for (code, _) in TABLES {
            for (k, v) in table(code).unwrap() {
                assert!(!k.is_empty() && !v.trim().is_empty(), "{code}: empty entry for {k:?}");
            }
        }
    }

    #[test]
    fn every_language_option_is_known() {
        for (code, _) in LANGUAGES {
            assert!(*code == "auto" || *code == "en" || TABLES.iter().any(|(c, _)| c == code), "{code} has no table");
        }
    }
}
