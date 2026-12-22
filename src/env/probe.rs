use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};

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
    } else if let Some(lang) = std::env::var("LANG").ok().filter(|s| !s.is_empty()).map(|s| format!("System locale: {s}")) {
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
    let out = Command::new("niri").args(["msg", "-j", subcmd]).output().ok()?;
    out.status.success().then(|| serde_json::from_slice(&out.stdout).ok()).flatten()
}

/// Queries `niri msg action` for built-in Niri actions (excluding `spawn`, `spawn-sh`, `help`).
pub fn list_niri_actions() -> Vec<(String, String)> {
    let Ok(out) = Command::new("niri").args(["msg", "action"]).output() else { return Vec::new(); };
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let mut actions = Vec::new();
    let (mut in_actions, mut cur) = (false, None::<String>);

    for line in text.lines() {
        if line.trim() == "Actions:" { in_actions = true; continue; }
        if !in_actions { continue; }
        if let Some(desc) = line.strip_prefix("          ") {
            if let Some(name) = cur.take() {
                if !matches!(name.as_str(), "spawn" | "spawn-sh" | "help") {
                    actions.push((name, desc.trim().into()));
                }
            }
        } else if let Some(rest) = line.strip_prefix("  ") {
            let t = rest.trim();
            if !t.is_empty() && !t.starts_with('-') { cur = Some(t.into()); }
        }
    }
    actions
}

#[derive(Debug, Clone)]
pub struct DesktopApp {
    pub name: String,
    pub exec: String,
}

pub fn discover_desktop_apps() -> Vec<DesktopApp> {
    let mut dirs_to_scan = vec![PathBuf::from("/usr/share/applications")];
    if let Some(d) = dirs::data_dir() { dirs_to_scan.push(d.join("applications")); }
    let (mut seen, mut apps) = (HashSet::new(), Vec::new());

    for dir in dirs_to_scan {
        let Ok(entries) = std::fs::read_dir(dir) else { continue; };
        for path in entries.flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|e| e.to_str()) == Some("desktop")) {
            if let Some(app) = std::fs::read_to_string(path).ok().and_then(|c| parse_desktop_entry(&c)) {
                if seen.insert(app.name.clone()) { apps.push(app); }
            }
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

fn parse_desktop_entry(content: &str) -> Option<DesktopApp> {
    let (mut in_main, mut name, mut exec) = (false, None::<String>, None::<String>);
    for line in content.lines().map(str::trim) {
        if line.starts_with('[') { in_main = line == "[Desktop Entry]"; continue; }
        if !in_main { continue; }
        if line.eq_ignore_ascii_case("NoDisplay=true") || line.eq_ignore_ascii_case("Hidden=true") {
            return None;
        }
        if name.is_none() { name = line.strip_prefix("Name=").map(|v| v.trim().into()); }
        if exec.is_none() {
            if let Some(val) = line.strip_prefix("Exec=") {
                let cleaned: String = val.split_whitespace().filter(|t| !t.starts_with('%')).collect::<Vec<_>>().join(" ");
                if !cleaned.is_empty() { exec = Some(cleaned); }
            }
        }
    }
    Some(DesktopApp { name: name?, exec: exec? })
}

pub fn detect_hardware_keyboard() -> Option<(String, Option<String>, &'static str)> {
    let content = std::fs::read_to_string("/proc/bus/input/devices").ok()?;
    for block in content.split("\n\n") {
        let (mut name, mut vid_pid, mut is_kbd) = (None, None, false);
        for line in block.lines() {
            if let Some(i_line) = line.strip_prefix("I: ") {
                let v = i_line.split_whitespace().find_map(|t| t.strip_prefix("Vendor="));
                let p = i_line.split_whitespace().find_map(|t| t.strip_prefix("Product="));
                if let (Some(v), Some(p)) = (v, p) {
                    if v != "0000" { vid_pid = Some(format!("{v}:{p}")); }
                }
            } else if let Some(n) = line.strip_prefix("N: Name=") {
                name = Some(n.trim_matches('"').to_string());
            } else if line.starts_with("H: Handlers=") && line.contains("kbd") && line.contains("leds") {
                is_kbd = true;
            }
        }
        if is_kbd {
            if let Some(hw) = name {
                let l = hw.to_lowercase();
                let form = if l.contains("68") || l.contains("65") { "65% / 68%" }
                    else if l.contains("75") { "75%" }
                    else if l.contains("60") { "60%" }
                    else if l.contains("tkl") || l.contains("80") { "TKL (80%)" }
                    else { "65% / 68% or 75% (HID generic)" };
                return Some((hw, vid_pid, form));
            }
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCacheEntry {
    pub vid_pid: String,
    pub model_name: String,
    pub kb_layout_id: String,
    pub mouse_layout_id: String,
}

fn device_cache_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("nirikeyboardtool/device-cache.json"))
}

pub fn lookup_cached_device(vid_pid: &str) -> Option<DeviceCacheEntry> {
    let raw = std::fs::read_to_string(device_cache_path()?).ok()?;
    serde_json::from_str::<Vec<DeviceCacheEntry>>(&raw).ok()?.into_iter().find(|e| e.vid_pid == vid_pid)
}

pub fn save_device_cache_entry(entry: DeviceCacheEntry) {
    let Some(path) = device_cache_path() else { return };
    if let Some(p) = path.parent() { let _ = std::fs::create_dir_all(p); }
    let mut list: Vec<DeviceCacheEntry> = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    list.retain(|e| e.vid_pid != entry.vid_pid);
    list.push(entry);
    if let Ok(json) = serde_json::to_string_pretty(&list) { let _ = std::fs::write(path, json); }
}

pub fn submit_community_mapping(entry: &DeviceCacheEntry) -> bool {
    let Ok(endpoint) = std::env::var("NKT_COMMUNITY_DB_URL") else { return false };
    if !endpoint.starts_with("https://") { return false; }
    let Ok(payload) = serde_json::to_string(entry) else { return false };
    Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--max-time", "4", "--max-filesize", "65536", "-H", "Content-Type: application/json", "-d", &payload, &endpoint])
        .status()
        .is_ok_and(|s| s.success())
}
