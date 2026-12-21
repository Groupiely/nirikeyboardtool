# Translating `nirikeyboardtool` (i18n Guide)

`nirikeyboardtool` uses flat UTF-8 JSON locale bundles in [`locales/`](locales/) with [`locales/en.json`](locales/en.json) as the source of truth and automatic fallback to English.

## Included Reference Locales
- `en` — English ([`locales/en.json`](locales/en.json))
- `fr` — Français ([`locales/fr.json`](locales/fr.json))
- `ja` — 日本語 ([`locales/ja.json`](locales/ja.json))
- `ru` — Русский ([`locales/ru.json`](locales/ru.json))

## How to Add or Update a Translation (PR Guide)
1. Copy `locales/en.json` to `locales/<bcp47-code>.json` (e.g. `de.json`, `es.json`, `pt-BR.json`).
2. Translate **only the values**, never the keys.
3. Preserve any `{placeholder}` tokens verbatim and keep labels concise so GTK4 buttons stay compact (allow ~30% width headroom for French/Russian/German).
4. Register the embedded locale in `src/i18n.rs` (or test locally without recompiling by placing `<lang>.json` in `~/.config/nirikeyboardtool/locales/`).
5. Test your translation live:
   ```bash
   LANG=fr_FR.UTF-8 nirikeyboardtool
   ```
6. Validate all locale files before opening your PR:
   ```bash
   cargo test --offline
   ```
