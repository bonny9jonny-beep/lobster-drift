# Translations

Each `<code>.json` is a table of `"English text": "translation"`. The English text is the key
(it is what the code uses internally), so keep it exactly as written in the sources.

- `ru.json`: Russian. Covers Settings tab names, section headings, row titles, option labels
  and buttons. Row descriptions (subtitles) are still English, so they show in English.

Add a language:

1. `python3 scripts/i18n-missing.py <code>` lists the strings still to translate.
2. Create `data/i18n/<code>.json` with the translations.
3. Add it to `TABLES` in `crates/lobster-common/src/i18n.rs` and to `LANGUAGES` (name in its own language).
4. `cargo test -p lobster-common i18n` checks the tables.

Missing entries fall back to English, so a partial table is safe to ship.
