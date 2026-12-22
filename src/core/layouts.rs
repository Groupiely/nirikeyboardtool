use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::core::read_regular_capped;

const EMBEDDED_LAYOUTS_JSON: &str = include_str!("../../assets/layouts.json");
const MAX_LAYOUT_BYTES: u64 = 1_048_576;

#[derive(Debug, Clone, Deserialize)]
pub struct KeyDef {
    pub l: String,
    pub k: String,
    #[serde(default)]
    pub w: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeviceLayout {
    pub id: String,
    pub label: String,
    pub rows: Vec<Vec<KeyDef>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LayoutRegistry {
    pub keyboards: Vec<DeviceLayout>,
    pub mice: Vec<DeviceLayout>,
}

impl LayoutRegistry {
    pub fn load() -> Self {
        let mut candidates: Vec<PathBuf> = [dirs::config_dir(), dirs::data_dir()]
            .into_iter()
            .flatten()
            .map(|d| d.join("nirikeyboardtool/layouts.json"))
            .collect();
        candidates.push(PathBuf::from("/usr/local/share/nirikeyboardtool/layouts.json"));
        candidates.push(PathBuf::from("/usr/share/nirikeyboardtool/layouts.json"));

        let mut reg: Self = candidates
            .into_iter()
            .find_map(|p| read_regular_capped(&p, MAX_LAYOUT_BYTES).ok())
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_else(|| serde_json::from_str(EMBEDDED_LAYOUTS_JSON).expect("valid embedded layouts.json"));

        for dir in [
            dirs::config_dir().map(|d| d.join("nirikeyboardtool/layouts")),
            dirs::data_dir().map(|d| d.join("via/definitions")),
        ]
        .into_iter()
        .flatten()
        {
            let Ok(entries) = fs::read_dir(dir) else { continue };
            for path in entries.flatten().map(|e| e.path()) {
                if path.extension().and_then(|e| e.to_str()) == Some("json") {
                    if let Ok(raw) = read_regular_capped(&path, MAX_LAYOUT_BYTES) {
                        reg.try_ingest_json(&path, &raw);
                    }
                }
            }
        }
        reg
    }

    fn try_ingest_json(&mut self, path: &Path, raw: &str) {
        if let Ok(extra) = serde_json::from_str::<LayoutRegistry>(raw) {
            self.keyboards.extend(extra.keyboards);
            self.mice.extend(extra.mice);
        } else if let Some(kb) = parse_via_or_qmk_json(path, raw) {
            self.keyboards.push(kb);
        }
    }

    pub fn keyboard_by_id(&self, id: &str) -> &DeviceLayout {
        self.keyboards.iter().find(|k| k.id == id).unwrap_or(&self.keyboards[0])
    }

    pub fn mouse_by_id(&self, id: &str) -> &DeviceLayout {
        self.mice.iter().find(|m| m.id == id).unwrap_or(&self.mice[0])
    }
}

/// Validates and imports a native, QMK, or VIA layout JSON (never copies invalid files).
pub fn import_layout_json(src: &Path) -> Result<Option<String>, std::io::Error> {
    let raw = read_regular_capped(src, MAX_LAYOUT_BYTES)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e.to_string()))?;
    let mut probe = LayoutRegistry { keyboards: Vec::new(), mice: Vec::new() };
    probe.try_ingest_json(src, &raw);
    let Some(imported_id) = probe.keyboards.first().map(|k| k.id.clone()) else {
        return Ok(None);
    };

    let safe_name: String = src
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("custom.json")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();
    let final_name = if safe_name.ends_with(".json") && !safe_name.starts_with('.') {
        safe_name
    } else {
        format!("{imported_id}.json")
    };

    if let Some(dst_dir) = dirs::config_dir().map(|d| d.join("nirikeyboardtool/layouts")) {
        fs::create_dir_all(&dst_dir)?;
        fs::write(dst_dir.join(final_name), raw)?;
    }
    Ok(Some(imported_id))
}

pub fn parse_via_or_qmk_json(path: &Path, raw: &str) -> Option<DeviceLayout> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("custom-layout");
    let display = v.get("keyboard_name").or_else(|| v.get("name")).and_then(|n| n.as_str()).unwrap_or(stem);
    let layouts_obj = v.get("layouts")?.as_object()?;

    for (lname, lval) in layouts_obj {
        if let Some(arr) = lval.get("layout").and_then(|a| a.as_array()) {
            let mut rows_map: BTreeMap<i64, Vec<(i64, KeyDef)>> = BTreeMap::new();
            for (idx, item) in arr.iter().enumerate() {
                let y = (item.get("y").and_then(|y| y.as_f64()).unwrap_or(0.0) * 4.0).round() as i64;
                let x = (item.get("x").and_then(|x| x.as_f64()).unwrap_or(idx as f64) * 4.0).round() as i64;
                let lbl = item.get("label").and_then(|l| l.as_str()).unwrap_or("Key").to_string();
                let w = width_to_token(item.get("w").and_then(|w| w.as_f64()).unwrap_or(1.0));
                rows_map.entry(y).or_default().push((x, KeyDef { k: lbl.to_lowercase(), l: lbl, w }));
            }
            let rows: Vec<Vec<KeyDef>> = rows_map
                .into_values()
                .map(|mut r| { r.sort_by_key(|(x, _)| *x); r.into_iter().map(|(_, kd)| kd).collect() })
                .collect();
            if !rows.is_empty() {
                return Some(DeviceLayout { id: format!("qmk-{stem}-{lname}"), label: format!("{display} ({lname} — QMK)"), rows });
            }
        }
    }

    let rows: Vec<Vec<KeyDef>> = layouts_obj.get("keymap")?.as_array()?.iter().filter_map(|rv| {
        let mut next_w = 1.0_f64;
        let rk: Vec<KeyDef> = rv.as_array()?.iter().filter_map(|item| {
            if let Some(w) = item.as_object().and_then(|o| o.get("w")).and_then(|w| w.as_f64()) {
                next_w = w;
                None
            } else {
                let lbl = item.as_str()?.lines().next()?.to_string();
                let kd = KeyDef { k: lbl.to_lowercase(), l: lbl, w: width_to_token(next_w) };
                next_w = 1.0;
                Some(kd)
            }
        }).collect();
        (!rk.is_empty()).then_some(rk)
    }).collect();

    (!rows.is_empty()).then(|| DeviceLayout { id: format!("via-{stem}"), label: format!("{display} (VIA JSON)"), rows })
}

fn width_to_token(w: f64) -> Option<String> {
    if w >= 5.0 { return Some("u625".into()); }
    [(1.25, "u125"), (1.5, "u15"), (1.75, "u175"), (2.0, "u2"), (2.25, "u225")]
        .into_iter()
        .find(|(target, _)| (w - target).abs() < 0.1)
        .map(|(_, tok)| tok.into())
}

pub fn apply_xkb_legend<'a>(default_label: &'a str, key_id: &str, xkb_name: &str) -> &'a str {
    let lower = xkb_name.to_lowercase();
    if ["french", "azerty", "belgian"].iter().any(|k| lower.contains(k)) {
        return match key_id { "q" => "A", "w" => "Z", "a" => "Q", "z" => "W", "m" => ",", "semicolon" => "M", _ => default_label };
    }
    if ["german", "qwertz", "swiss"].iter().any(|k| lower.contains(k)) {
        return match key_id { "y" => "Z", "z" => "Y", _ => default_label };
    }
    default_label
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::create_private_run_dir;

    #[test]
    fn import_rejects_invalid_json_without_copying() {
        let dir = create_private_run_dir("lay-test").unwrap();
        let bad = dir.join("not-a-layout.json");
        fs::write(&bad, r#"{"hello":"world"}"#).unwrap();
        assert_eq!(import_layout_json(&bad).unwrap(), None);
        let _ = fs::remove_dir_all(&dir);
    }
}
