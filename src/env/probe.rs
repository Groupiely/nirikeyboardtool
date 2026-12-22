use std::process::Command;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct KeyboardLayoutsInfo {
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub current_idx: usize,
}

#[derive(Debug, Clone)]
pub struct EnvironmentSnapshot {
    pub active_layout: String,
    pub layout_count: usize,
    pub layer_count: usize,
    pub output_count: usize,
    pub hardware_name: Option<String>,
    pub hardware_vid_pid: Option<String>,
    pub estimated_form_factor: &'static str,
    pub niri_running: bool,
}

impl Default for EnvironmentSnapshot {
    fn default() -> Self {
        Self {
            active_layout: "Unknown (XKB default)".into(),
            layout_count: 1,
            layer_count: 0,
            output_count: 1,
            hardware_name: None,
            hardware_vid_pid: None,
            estimated_form_factor: "65% / 68% or 75% (HID generic)",
            niri_running: false,
        }
    }
}

/// Probes `niri msg -j` (keyboard-layouts, layers, outputs) and `/proc/bus/input/devices`.
pub fn probe_environment() -> EnvironmentSnapshot {
    let mut snap = EnvironmentSnapshot::default();

    if let Some((hw_name, vid_pid, hw_form)) = detect_hardware_keyboard() {
        snap.hardware_name = Some(hw_name);
        snap.hardware_vid_pid = vid_pid;
        snap.estimated_form_factor = hw_form;
    }

    if let Some(kb) = run_niri_json::<KeyboardLayoutsInfo>("keyboard-layouts") {
        snap.niri_running = true;
        snap.layout_count = kb.names.len().max(1);
        if let Some(name) = kb.names.get(kb.current_idx) {
            snap.active_layout = name.clone();
        }
    } else if let Some(lang) = fallback_locale() {
        snap.active_layout = lang;
    }

    if let Some(layers) = run_niri_json::<Vec<serde_json::Value>>("layers") {
        snap.niri_running = true;
        snap.layer_count = layers.len();
    }

    if let Some(outputs) = run_niri_json::<serde_json::Map<String, serde_json::Value>>("outputs") {
        snap.niri_running = true;
        snap.output_count = outputs.len().max(1);
    }

    snap
}

fn run_niri_json<T: for<'de> Deserialize<'de>>(subcmd: &str) -> Option<T> {
    let output = Command::new("niri")
        .args(["msg", "-j", subcmd])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}

fn fallback_locale() -> Option<String> {
    std::env::var("LANG")
        .ok()
        .filter(|s| !s.is_empty())
        .map(|s| format!("System locale: {s}"))
}

/// Queries `niri msg action` for all built-in Niri actions and their descriptions
/// (excluding `spawn`, `spawn-sh`, and `help`).
pub fn list_niri_actions() -> Vec<(String, String)> {
    let Ok(output) = Command::new("niri").args(["msg", "action"]).output() else {
        return Vec::new();
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let mut actions = Vec::new();
    let mut in_actions = false;
    let mut current_name: Option<String> = None;

    for line in text.lines() {
        if line.trim() == "Actions:" {
            in_actions = true;
            continue;
        }
        if !in_actions {
            continue;
        }
        if let Some(rest) = line.strip_prefix("          ") {
            if let Some(name) = current_name.take() {
                if !matches!(name.as_str(), "spawn" | "spawn-sh" | "help") {
                    actions.push((name, rest.trim().to_string()));
                }
            }
        } else if let Some(rest) = line.strip_prefix("  ") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() && !trimmed.starts_with('-') {
                current_name = Some(trimmed.to_string());
            }
        }
    }
    actions
}

#[derive(Debug, Clone)]
pub struct DesktopApp {
    pub name: String,
    pub exec: String,
}

/// Scans standard XDG application directories for visible `.desktop` entries.
pub fn discover_desktop_apps() -> Vec<DesktopApp> {
    let mut dirs_to_scan = vec![std::path::PathBuf::from("/usr/share/applications")];
    if let Some(data_dir) = dirs::data_dir() {
        dirs_to_scan.push(data_dir.join("applications"));
    }

    let mut seen = std::collections::HashSet::new();
    let mut apps = Vec::new();

    for dir in dirs_to_scan {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(app) = parse_desktop_entry(&content) {
                if seen.insert(app.name.clone()) {
                    apps.push(app);
                }
            }
        }
    }

    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Reads `/proc/bus/input/devices` (rootless) to identify the physical keyboard name,
/// USB `VID:PID`, and any layout hint from the device string.
pub fn detect_hardware_keyboard() -> Option<(String, Option<String>, &'static str)> {
    let content = std::fs::read_to_string("/proc/bus/input/devices").ok()?;
    for block in content.split("\n\n") {
        let mut name = None;
        let mut vid_pid = None;
        let mut is_real_kbd = false;
        for line in block.lines() {
            if let Some(i_line) = line.strip_prefix("I: ") {
                let mut v = None;
                let mut p = None;
                for tok in i_line.split_whitespace() {
                    if let Some(val) = tok.strip_prefix("Vendor=") {
                        v = Some(val);
                    } else if let Some(val) = tok.strip_prefix("Product=") {
                        p = Some(val);
                    }
                }
                if let (Some(v), Some(p)) = (v, p) {
                    if v != "0000" {
                        vid_pid = Some(format!("{v}:{p}"));
                    }
                }
            } else if let Some(n) = line.strip_prefix("N: Name=") {
                name = Some(n.trim_matches('"').to_string());
            } else if line.starts_with("H: Handlers=")
                && line.contains("kbd")
                && line.contains("leds")
            {
                is_real_kbd = true;
            }
        }
        if is_real_kbd {
            if let Some(hw) = name {
                let lower = hw.to_lowercase();
                let form = if lower.contains("68") || lower.contains("65") {
                    "65% / 68%"
                } else if lower.contains("75") {
                    "75%"
                } else if lower.contains("60") {
                    "60%"
                } else if lower.contains("tkl") || lower.contains("80") {
                    "TKL (80%)"
                } else {
                    "65% / 68% or 75% (HID generic)"
                };
                return Some((hw, vid_pid, form));
            }
        }
    }
    None
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DeviceCacheEntry {
    pub vid_pid: String,
    pub model_name: String,
    pub kb_layout_id: String,
    pub mouse_layout_id: String,
}

fn device_cache_path() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|d| d.join("nirikeyboardtool").join("device-cache.json"))
}

pub fn lookup_cached_device(vid_pid: &str) -> Option<DeviceCacheEntry> {
    let path = device_cache_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    let list: Vec<DeviceCacheEntry> = serde_json::from_str(&raw).ok()?;
    list.into_iter().find(|e| e.vid_pid == vid_pid)
}

pub fn save_device_cache_entry(entry: DeviceCacheEntry) {
    let Some(path) = device_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut list: Vec<DeviceCacheEntry> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    list.retain(|e| e.vid_pid != entry.vid_pid);
    list.push(entry);
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = std::fs::write(path, json);
    }
}

/// Optional opt-in submission of anonymized `VID:PID -> layout_id` to a configured
/// community DB endpoint (`NKT_COMMUNITY_DB_URL`). Never runs unless user explicitly opts in.
pub fn submit_community_mapping(entry: &DeviceCacheEntry) -> bool {
    let Ok(endpoint) = std::env::var("NKT_COMMUNITY_DB_URL") else {
        return false;
    };
    if !endpoint.starts_with("https://") {
        return false;
    }
    let Ok(payload) = serde_json::to_string(entry) else {
        return false;
    };
    Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "4",
            "--max-filesize",
            "65536",
            "-H",
            "Content-Type: application/json",
            "-d",
            &payload,
            &endpoint,
        ])
        .status()
        .is_ok_and(|s| s.success())
}

fn parse_desktop_entry(content: &str) -> Option<DesktopApp> {
    let mut in_main = false;
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut hidden = false;

    for raw in content.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        if line.eq_ignore_ascii_case("NoDisplay=true") || line.eq_ignore_ascii_case("Hidden=true") {
            hidden = true;
        } else if let Some(val) = line.strip_prefix("Name=") {
            if name.is_none() {
                name = Some(val.trim().to_string());
            }
        } else if let Some(val) = line.strip_prefix("Exec=") {
            if exec.is_none() {
                let cleaned = val
                    .split_whitespace()
                    .filter(|tok| !tok.starts_with('%'))
                    .collect::<Vec<_>>()
                    .join(" ");
                if !cleaned.is_empty() {
                    exec = Some(cleaned);
                }
            }
        }
    }

    if hidden {
        return None;
    }
    Some(DesktopApp {
        name: name?,
        exec: exec?,
    })
}
