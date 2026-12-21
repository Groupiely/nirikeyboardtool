use std::collections::HashMap;
use std::fs;
use std::sync::OnceLock;

const EN_JSON: &str = include_str!("../locales/en.json");
const FR_JSON: &str = include_str!("../locales/fr.json");
const JA_JSON: &str = include_str!("../locales/ja.json");
const RU_JSON: &str = include_str!("../locales/ru.json");

struct I18nState {
    active: HashMap<String, String>,
    fallback: HashMap<String, String>,
}

static STATE: OnceLock<I18nState> = OnceLock::new();

fn detect_lang_code() -> String {
    let raw = std::env::var("LC_ALL")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("LANG").ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "en".to_string());
    let base = raw.split('.').next().unwrap_or("en");
    base.split('_').next().unwrap_or("en").to_lowercase()
}

fn load_state() -> I18nState {
    let fallback: HashMap<String, String> =
        serde_json::from_str(EN_JSON).expect("embedded en.json must be valid");
    let lang = detect_lang_code();

    // Optional user/translator override in ~/.config/nirikeyboardtool/locales/<lang>.json
    if let Some(cfg_dir) = dirs::config_dir() {
        let user_locale = cfg_dir
            .join("nirikeyboardtool")
            .join("locales")
            .join(format!("{lang}.json"));
        if let Ok(raw) = fs::read_to_string(user_locale) {
            if let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&raw) {
                return I18nState {
                    active: map,
                    fallback,
                };
            }
        }
    }

    let embedded = match lang.as_str() {
        "fr" => FR_JSON,
        "ja" | "jp" => JA_JSON,
        "ru" => RU_JSON,
        _ => EN_JSON,
    };
    let active: HashMap<String, String> =
        serde_json::from_str(embedded).unwrap_or_else(|_| fallback.clone());

    I18nState { active, fallback }
}

/// Looks up a localized UI string by key, falling back to `en.json` if missing.
pub fn tr(key: &str) -> &'static str {
    let st = STATE.get_or_init(load_state);
    st.active
        .get(key)
        .or_else(|| st.fallback.get(key))
        .map(String::as_str)
        .unwrap_or("?")
}
