use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

const EMBEDDED_LAYOUTS_JSON: &str = include_str!("../../assets/layouts.json");

#[derive(Debug, Clone, Deserialize)]
pub struct KeyDef {
    pub l: String,
    pub k: String,
    #[serde(default)]
    pub w: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KeyboardLayoutDef {
    pub id: String,
    pub label: String,
    #[allow(dead_code)]
    pub standard: String,
    pub rows: Vec<Vec<KeyDef>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MouseLayoutDef {
    pub id: String,
    pub label: String,
    pub rows: Vec<Vec<KeyDef>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LayoutRegistry {
    pub keyboards: Vec<KeyboardLayoutDef>,
    pub mice: Vec<MouseLayoutDef>,
}

impl LayoutRegistry {
    /// Loads runtime DB (`~/.config/nirikeyboardtool/layouts.json`, `/usr/local/share/...`,
    /// `/usr/share/...`) with embedded fallback, plus extra VIA/QMK JSONs.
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
            .find_map(|p| fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_else(|| serde_json::from_str(EMBEDDED_LAYOUTS_JSON).expect("valid embedded layouts.json"));

        let extra_dirs: Vec<PathBuf> = [
            dirs::config_dir().map(|d| d.join("nirikeyboardtool/layouts")),
            dirs::data_dir().map(|d| d.join("via/definitions")),
        ]
        .into_iter()
        .flatten()
        .collect();

        for dir in extra_dirs {
            if let Ok(entries) = fs::read_dir(dir) {
                for path in entries.flatten().map(|e| e.path()) {
                    if path.extension().and_then(|e| e.to_str()) == Some("json") {
                        if let Ok(raw) = fs::read_to_string(&path) {
                            reg.try_ingest_json(&path, &raw);
                        }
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

    pub fn keyboard_by_id(&self, id: &str) -> &KeyboardLayoutDef {
        self.keyboards.iter().find(|k| k.id == id).unwrap_or(&self.keyboards[0])
    }

    pub fn mouse_by_id(&self, id: &str) -> &MouseLayoutDef {
        self.mice.iter().find(|m| m.id == id).unwrap_or(&self.mice[0])
    }
}

pub fn import_layout_json(src: &Path) -> Result<Option<String>, std::io::Error> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() || meta.len() > 1_048_576 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "layout file must be a regular file <= 1 MiB"));
    }
    let raw = fs::read_to_string(src)?;
    let mut probe = LayoutRegistry { keyboards: Vec::new(), mice: Vec::new() };
    probe.try_ingest_json(src, &raw);
    let imported_id = probe.keyboards.first().map(|k| k.id.clone());

    if let Some(dst_dir) = dirs::config_dir().map(|d| d.join("nirikeyboardtool/layouts")) {
        fs::create_dir_all(&dst_dir)?;
        if let Some(fname) = src.file_name() {
            fs::copy(src, dst_dir.join(fname))?;
        }
    }
    Ok(imported_id)
}

pub fn parse_via_or_qmk_json(path: &Path, raw: &str) -> Option<KeyboardLayoutDef> {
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
            let rows: Vec<Vec<KeyDef>> = rows_map.into_values().map(|mut r| { r.sort_by_key(|(x, _)| *x); r.into_iter().map(|(_, kd)| kd).collect() }).collect();
            if !rows.is_empty() {
                return Some(KeyboardLayoutDef { id: format!("qmk-{stem}-{lname}"), label: format!("{display} ({lname} — QMK)"), standard: "QMK".into(), rows });
            }
        }
    }

    let keymap = layouts_obj.get("keymap")?.as_array()?;
    let rows: Vec<Vec<KeyDef>> = keymap.iter().filter_map(|rv| {
        let mut next_w = 1.0_f64;
        let rk: Vec<KeyDef> = rv.as_array()?.iter().filter_map(|item| {
            if let Some(w) = item.as_object().and_then(|o| o.get("w")).and_then(|w| w.as_f64()) {
                next_w = w;
                None
            } else {
                let s = item.as_str()?;
                let lbl = s.lines().next().unwrap_or(s).to_string();
                let kd = KeyDef { k: lbl.to_lowercase(), l: lbl, w: width_to_token(next_w) };
                next_w = 1.0;
                Some(kd)
            }
        }).collect();
        (!rk.is_empty()).then_some(rk)
    }).collect();

    (!rows.is_empty()).then(|| KeyboardLayoutDef { id: format!("via-{stem}"), label: format!("{display} (VIA JSON)"), standard: "VIA".into(), rows })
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
        return match key_id {
            "q" => "A", "w" => "Z", "a" => "Q", "z" => "W", "m" => ",", "semicolon" => "M", _ => default_label,
        };
    }
    if ["german", "qwertz", "swiss"].iter().any(|k| lower.contains(k)) {
        return match key_id { "y" => "Z", "z" => "Y", _ => default_label };
    }
    default_label
}
