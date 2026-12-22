use std::collections::HashMap;
use std::sync::OnceLock;

use crate::core::read_regular_capped;

const EN_JSON: &str = include_str!("../locales/en.json");
const FR_JSON: &str = include_str!("../locales/fr.json");
const JA_JSON: &str = include_str!("../locales/ja.json");
const RU_JSON: &str = include_str!("../locales/ru.json");
const MAX_LOCALE_BYTES: u64 = 262_144;

struct I18nState {
    active: HashMap<String, String>,
    fallback: HashMap<String, String>,
}

static STATE: OnceLock<I18nState> = OnceLock::new();

pub fn sanitize_lang_code(raw: &str) -> String {
    let base = raw.split('.').next().unwrap_or("en").split('_').next().unwrap_or("en").to_lowercase();
    if !base.is_empty()
        && base.len() <= 16
        && base.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
    {
        base
    } else {
        "en".to_string()
    }
}

fn detect_lang_code() -> String {
    let raw = std::env::var("LC_ALL")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("LANG").ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "en".into());
    sanitize_lang_code(&raw)
}

fn load_state() -> I18nState {
    let fallback: HashMap<String, String> = serde_json::from_str(EN_JSON).expect("valid en.json");
    let lang = detect_lang_code();

    if let Some(path) = dirs::config_dir().map(|d| d.join("nirikeyboardtool/locales").join(format!("{lang}.json"))) {
        if let Ok(raw) = read_regular_capped(&path, MAX_LOCALE_BYTES) {
            if let Ok(active) = serde_json::from_str::<HashMap<String, String>>(&raw) {
                return I18nState { active, fallback };
            }
        }
    }

    let embedded = match lang.as_str() {
        "fr" => FR_JSON,
        "ja" | "jp" => JA_JSON,
        "ru" => RU_JSON,
        _ => EN_JSON,
    };
    let active = serde_json::from_str(embedded).unwrap_or_else(|_| fallback.clone());
    I18nState { active, fallback }
}

pub fn tr(key: &str) -> &'static str {
    let st = STATE.get_or_init(load_state);
    st.active.get(key).or_else(|| st.fallback.get(key)).map(String::as_str).unwrap_or("?")
}

#[cfg(test)]
mod tests {
    use super::sanitize_lang_code;

    #[test]
    fn rejects_path_traversal_and_bad_lang_codes() {
        assert_eq!(sanitize_lang_code("../../etc/passwd"), "en");
        assert_eq!(sanitize_lang_code("../fr"), "en");
        assert_eq!(sanitize_lang_code("en\0evil"), "en");
        assert_eq!(sanitize_lang_code("aaaaaaaaaaaaaaaaa"), "en");
        assert_eq!(sanitize_lang_code("fr_FR.UTF-8"), "fr");
        assert_eq!(sanitize_lang_code("pt-BR.UTF-8"), "pt-br");
    }
}
