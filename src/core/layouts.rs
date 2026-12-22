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
    /// Loads the canonical KB/Mouse database at runtime without requiring a rebuild:
    /// 1. User override (`~/.config/nirikeyboardtool/layouts.json` or `~/.local/share/nirikeyboardtool/layouts.json`)
    /// 2. System-installed DB (`/usr/local/share/nirikeyboardtool/layouts.json` or `/usr/share/nirikeyboardtool/layouts.json`)
    /// 3. Embedded `assets/layouts.json` fallback
    ///
    /// Plus any extra `*.json` files in `~/.config/nirikeyboardtool/layouts/` and `~/.local/share/via/definitions/`.
    pub fn load() -> Self {
        let mut base_candidates: Vec<PathBuf> = Vec::new();
        if let Some(cfg) = dirs::config_dir() {
            base_candidates.push(cfg.join("nirikeyboardtool").join("layouts.json"));
        }
        if let Some(data) = dirs::data_dir() {
            base_candidates.push(data.join("nirikeyboardtool").join("layouts.json"));
        }
        base_candidates.push(PathBuf::from("/usr/local/share/nirikeyboardtool/layouts.json"));
        base_candidates.push(PathBuf::from("/usr/share/nirikeyboardtool/layouts.json"));

        let mut reg: Self = base_candidates
            .into_iter()
            .find_map(|p| fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_else(|| {
                serde_json::from_str(EMBEDDED_LAYOUTS_JSON)
                    .expect("embedded layouts.json must be valid")
            });

        let mut dirs_to_scan = Vec::new();
        if let Some(cfg_dir) = dirs::config_dir() {
            dirs_to_scan.push(cfg_dir.join("nirikeyboardtool").join("layouts"));
        }
        if let Some(data_dir) = dirs::data_dir() {
            dirs_to_scan.push(data_dir.join("via").join("definitions"));
        }

        for dir in dirs_to_scan {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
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
            return;
        }
        if let Some(kb) = parse_via_or_qmk_json(path, raw) {
            self.keyboards.push(kb);
        }
    }

    pub fn keyboard_by_id(&self, id: &str) -> &KeyboardLayoutDef {
        self.keyboards
            .iter()
            .find(|k| k.id == id)
            .unwrap_or(&self.keyboards[0])
    }

    pub fn mouse_by_id(&self, id: &str) -> &MouseLayoutDef {
        self.mice
            .iter()
            .find(|m| m.id == id)
            .unwrap_or(&self.mice[0])
    }
}

/// Copies a user-selected `layout.json` (native, QMK `info.json`, or VIA JSON) into
/// `~/.config/nirikeyboardtool/layouts/` and returns the parsed keyboard layout ID if valid.
pub fn import_layout_json(src: &Path) -> Result<Option<String>, std::io::Error> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() || meta.len() > 1_048_576 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "layout file must be a regular file <= 1 MiB",
        ));
    }
    let raw = fs::read_to_string(src)?;
    let mut probe = LayoutRegistry {
        keyboards: Vec::new(),
        mice: Vec::new(),
    };
    probe.try_ingest_json(src, &raw);
    let imported_id = probe.keyboards.first().map(|k| k.id.clone());

    if let Some(cfg_dir) = dirs::config_dir() {
        let dst_dir: PathBuf = cfg_dir.join("nirikeyboardtool").join("layouts");
        fs::create_dir_all(&dst_dir)?;
        if let Some(fname) = src.file_name() {
            fs::copy(src, dst_dir.join(fname))?;
        }
    }
    Ok(imported_id)
}

/// Parses QMK `info.json` (`layouts.<name>.layout`) or VIA KLE (`layouts.keymap`) JSON.
pub fn parse_via_or_qmk_json(path: &Path, raw: &str) -> Option<KeyboardLayoutDef> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom-layout");
    let display_name = v
        .get("keyboard_name")
        .or_else(|| v.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or(stem)
        .to_string();

    // 1. QMK info.json: layouts.<first>.layout = [{ x, y, w?, label? }]
    if let Some(layouts_obj) = v.get("layouts").and_then(|l| l.as_object()) {
        for (layout_name, layout_val) in layouts_obj {
            if let Some(arr) = layout_val.get("layout").and_then(|a| a.as_array()) {
                let mut rows_map: std::collections::BTreeMap<i64, Vec<(i64, KeyDef)>> =
                    std::collections::BTreeMap::new();
                for (idx, item) in arr.iter().enumerate() {
                    let y = (item.get("y").and_then(|y| y.as_f64()).unwrap_or(0.0) * 4.0).round() as i64;
                    let x = (item.get("x").and_then(|x| x.as_f64()).unwrap_or(idx as f64) * 4.0).round() as i64;
                    let w = item.get("w").and_then(|w| w.as_f64()).unwrap_or(1.0);
                    let lbl = item
                        .get("label")
                        .and_then(|l| l.as_str())
                        .unwrap_or("Key")
                        .to_string();
                    let k = lbl.to_lowercase();
                    rows_map.entry(y).or_default().push((
                        x,
                        KeyDef {
                            l: lbl,
                            k,
                            w: width_to_token(w),
                        },
                    ));
                }
                let rows: Vec<Vec<KeyDef>> = rows_map
                    .into_values()
                    .map(|mut r| {
                        r.sort_by_key(|(x, _)| *x);
                        r.into_iter().map(|(_, kd)| kd).collect()
                    })
                    .collect();
                if !rows.is_empty() {
                    return Some(KeyboardLayoutDef {
                        id: format!("qmk-{stem}-{layout_name}"),
                        label: format!("{display_name} ({layout_name} — QMK)"),
                        standard: "QMK".to_string(),
                        rows,
                    });
                }
            }
        }

        // 2. VIA KLE keymap: layouts.keymap = [[...], [...]]
        if let Some(keymap) = layouts_obj.get("keymap").and_then(|k| k.as_array()) {
            let mut rows = Vec::new();
            for row_val in keymap {
                let Some(items) = row_val.as_array() else {
                    continue;
                };
                let mut row_keys = Vec::new();
                let mut next_w = 1.0_f64;
                for item in items {
                    if let Some(obj) = item.as_object() {
                        if let Some(w) = obj.get("w").and_then(|w| w.as_f64()) {
                            next_w = w;
                        }
                    } else if let Some(s) = item.as_str() {
                        let lbl = s.lines().next().unwrap_or(s).to_string();
                        let k = lbl.to_lowercase();
                        row_keys.push(KeyDef {
                            l: lbl,
                            k,
                            w: width_to_token(next_w),
                        });
                        next_w = 1.0;
                    }
                }
                if !row_keys.is_empty() {
                    rows.push(row_keys);
                }
            }
            if !rows.is_empty() {
                return Some(KeyboardLayoutDef {
                    id: format!("via-{stem}"),
                    label: format!("{display_name} (VIA JSON)"),
                    standard: "VIA".to_string(),
                    rows,
                });
            }
        }
    }
    None
}

fn width_to_token(w: f64) -> Option<String> {
    if (w - 1.25).abs() < 0.1 {
        Some("u125".to_string())
    } else if (w - 1.5).abs() < 0.1 {
        Some("u15".to_string())
    } else if (w - 1.75).abs() < 0.1 {
        Some("u175".to_string())
    } else if (w - 2.0).abs() < 0.1 {
        Some("u2".to_string())
    } else if (w - 2.25).abs() < 0.1 {
        Some("u225".to_string())
    } else if w >= 5.0 {
        Some("u625".to_string())
    } else {
        None
    }
}

/// Maps physical ANSI/ISO key IDs to XKB legend labels (QWERTY / AZERTY / QWERTZ).
pub fn apply_xkb_legend<'a>(default_label: &'a str, key_id: &str, xkb_name: &str) -> &'a str {
    let lower = xkb_name.to_lowercase();
    if lower.contains("french") || lower.contains("azerty") || lower.contains("belgian") {
        return match key_id {
            "q" => "A",
            "w" => "Z",
            "a" => "Q",
            "z" => "W",
            "m" => ",",
            "semicolon" => "M",
            _ => default_label,
        };
    }
    if lower.contains("german") || lower.contains("qwertz") || lower.contains("swiss") {
        return match key_id {
            "y" => "Z",
            "z" => "Y",
            _ => default_label,
        };
    }
    default_label
}
