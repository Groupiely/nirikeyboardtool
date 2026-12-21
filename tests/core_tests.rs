use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn end_to_end_backup_categorize_and_niri_validate() {
    let tmp = std::env::temp_dir().join(format!("nkt-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let custom_dir = tmp.join("custom");
    fs::create_dir_all(&custom_dir).unwrap();

    // Main config.kdl with include
    fs::write(
        tmp.join("config.kdl"),
        r#"
include "custom/laptop.kdl"
binds {
    Mod+T { spawn "alacritty"; }
    Mod+Left { focus-column-left; }
    Mod+1 { focus-workspace 1; }
    Mod+WheelScrollDown { focus-workspace-down; }
    Mod+Escape { toggle-keyboard-shortcuts-inhibit; }
    Mod+Q { quit; }
}
"#,
    )
    .unwrap();

    fs::write(
        custom_dir.join("laptop.kdl"),
        r#"
binds {
    Mod+O { toggle-overview; }
}
"#,
    )
    .unwrap();

    // Run the actual nirikeyboardtool binary in headless mode against the temp dir
    let bin = env!("CARGO_BIN_EXE_nirikeyboardtool");
    let organize_status = Command::new(bin)
        .args(["--organize-only", "--config-dir"])
        .arg(&tmp)
        .status()
        .expect("failed to execute nirikeyboardtool");
    assert!(organize_status.success(), "--organize-only must succeed");

    // Verify niri-backup was created, WIP-KB.kdl & KEYBIND-GUIDE.md exist, and niri validates WIP-KB.kdl
    assert!(tmp.join("niri-backup").exists(), "niri-backup/ must exist");
    let wip_kb = tmp.join("WIP-KB.kdl");
    let guide_md = tmp.join("KEYBIND-GUIDE.md");
    assert!(wip_kb.exists(), "WIP-KB.kdl must exist");
    assert!(guide_md.exists(), "KEYBIND-GUIDE.md must exist");

    let wip_text = fs::read_to_string(&wip_kb).unwrap();
    assert!(wip_text.contains("repeat=false"), "should enforce repeat=false");
    assert!(
        wip_text.contains("allow-inhibiting=false"),
        "should enforce allow-inhibiting=false"
    );

    let status = Command::new("niri")
        .args(["validate", "-c"])
        .arg(&wip_kb)
        .status()
        .expect("niri binary must be installed");
    assert!(status.success(), "generated WIP-KB.kdl should pass niri validate");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn malformed_kdl_fails_niri_validate() {
    let tmp: PathBuf = std::env::temp_dir().join(format!("nkt-bad-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let bad = tmp.join("bad.kdl");
    fs::write(&bad, "binds { Mod+T { invalid-action-does-not-exist; } }").unwrap();

    let status = Command::new("niri")
        .args(["validate", "-c"])
        .arg(&bad)
        .status()
        .expect("niri binary must be installed");
    assert!(!status.success(), "malformed config must fail niri validate");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn canonical_layouts_json_is_valid() {
    let raw = fs::read_to_string("assets/layouts.json").expect("assets/layouts.json must exist");
    let v: serde_json::Value = serde_json::from_str(&raw).expect("layouts.json must be valid JSON");
    let kbs = v["keyboards"].as_array().expect("keyboards array");
    let mice = v["mice"].as_array().expect("mice array");
    assert!(kbs.len() >= 5, "should have canonical keyboard layouts");
    assert!(mice.len() >= 5, "should have canonical mouse button tiers");
}

#[test]
fn i18n_locales_have_all_en_keys() {
    let en: std::collections::HashMap<String, String> =
        serde_json::from_str(&fs::read_to_string("locales/en.json").unwrap()).unwrap();
    for lang in ["fr", "ja", "ru"] {
        let path = format!("locales/{lang}.json");
        let map: std::collections::HashMap<String, String> =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        for key in en.keys() {
            assert!(
                map.contains_key(key),
                "locale {path} is missing key '{key}'"
            );
        }
    }
}
