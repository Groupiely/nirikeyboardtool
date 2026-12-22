use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::{ApplicationWindow, HeaderBar, Window as AdwWindow};
use gtk4::gdk::Key;
use gtk4::{
    glib, Align, Box as GtkBox, Button, CheckButton, Entry, EventControllerKey, Label, Orientation,
};

use crate::core::layouts::parse_via_or_qmk_json;
use crate::env::probe::{
    detect_hardware_keyboard, save_device_cache_entry, submit_community_mapping, DeviceCacheEntry,
};
use crate::ui::theme::{save_prefs, UserPrefs};

/// BrakeTools-inspired 3-step guided probe to detect exact canonical KB + Mouse layout
/// even when the USB HID controller reports generic 104-key capabilities.
pub fn show_layout_probe_dialog(
    parent: &ApplicationWindow,
    prefs: &Rc<RefCell<UserPrefs>>,
    on_apply: Rc<dyn Fn()>,
) {
    let win = AdwWindow::builder()
        .transient_for(parent)
        .modal(true)
        .title("Detect Keyboard & Mouse Layout")
        .default_width(480)
        .default_height(380)
        .build();
    win.add_css_class("nkt-window");

    let vbox = GtkBox::new(Orientation::Vertical, 12);
    let header = HeaderBar::new();
    vbox.append(&header);

    let body = GtkBox::new(Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_bottom(16);

    // Step 0: Hardware VID:PID + Opt-In Online Lookup & Community Share
    let hw_info = detect_hardware_keyboard();
    let hw_vid_pid = hw_info.as_ref().and_then(|(_, vp, _)| vp.clone());
    let hw_summary = match &hw_info {
        Some((name, Some(vp), _)) => format!("Detected hardware: {name} ({vp})"),
        Some((name, None, _)) => format!("Detected hardware: {name}"),
        None => "Detected hardware: Generic Keyboard".to_string(),
    };
    let hw_lbl = Label::new(Some(&hw_summary));
    hw_lbl.add_css_class("nkt-muted");
    hw_lbl.set_halign(Align::Start);

    let model_lbl = Label::new(Some("Optional: Enter keyboard model (e.g. AULA F75, Keychron K2):"));
    model_lbl.set_halign(Align::Start);
    let model_row = GtkBox::new(Orientation::Horizontal, 6);
    let model_entry = Entry::new();
    model_entry.set_placeholder_text(Some("e.g. aula f75, keychron/k2, wooting 60he"));
    model_entry.set_hexpand(true);
    let lookup_btn = Button::with_label("Lookup & Cache");
    model_row.append(&model_entry);
    model_row.append(&lookup_btn);

    let allow_online_chk = CheckButton::with_label(
        "Allow 1-time online lookup (QMK DB) if not matched locally",
    );
    let allow_share_chk = CheckButton::with_label(
        "Share anonymized VID:PID -> layout mapping with community DB (opt-in)",
    );

    let lookup_status = Label::new(None);
    lookup_status.add_css_class("nkt-muted");
    lookup_status.set_halign(Align::Start);

    // Step 1: ANSI vs ISO physical key probe
    let step1_lbl = Label::new(Some(
        "1. Press the key directly to the right of Left Shift:",
    ));
    step1_lbl.set_halign(Align::Start);
    let iso_status = Label::new(Some("Detected standard: ANSI (wide Enter)"));
    iso_status.add_css_class("nkt-muted");
    iso_status.set_halign(Align::Start);

    let probe_btn = Button::with_label("Click here & press key right of Left Shift...");
    let is_iso = Rc::new(Cell::new(false));
    let key_ctrl = EventControllerKey::new();
    key_ctrl.connect_key_pressed({
        let is_iso = Rc::clone(&is_iso);
        let iso_status = iso_status.clone();
        let probe_btn = probe_btn.clone();
        move |_, key, _, _| {
            if matches!(key, Key::less | Key::greater | Key::bar | Key::backslash) {
                is_iso.set(true);
                iso_status.set_text("Detected standard: ISO (tall Enter + 102nd key)");
                probe_btn.set_label("Captured: ISO 102nd key");
            } else {
                is_iso.set(false);
                iso_status.set_text("Detected standard: ANSI (wide Enter)");
                probe_btn.set_label("Captured: ANSI Z/key");
            }
            glib::Propagation::Stop
        }
    });
    probe_btn.add_controller(key_ctrl);

    // Step 2: Physical clusters
    let step2_lbl = Label::new(Some("2. Which physical clusters does your keyboard have?"));
    step2_lbl.set_halign(Align::Start);
    let has_frow = CheckButton::with_label("Dedicated F1–F12 row");
    let has_nav_arrows = CheckButton::with_label("Dedicated Arrows + Nav column (Del/PgUp/PgDn)");
    has_nav_arrows.set_active(true);
    let has_tkl_gap = CheckButton::with_label("Separated 3x2 Nav cluster (TKL 80%)");
    let has_numpad = CheckButton::with_label("Dedicated Numpad (100% Full)");

    // Step 3: Mouse button tier
    let step3_lbl = Label::new(Some("3. Mouse button layout:"));
    step3_lbl.set_halign(Align::Start);
    let mouse_row = GtkBox::new(Orientation::Horizontal, 6);
    let selected_mouse = Rc::new(RefCell::new(prefs.borrow().mouse_layout_id.clone()));
    for (id, lbl) in [
        ("3-btn", "3-btn"),
        ("5-btn", "5-btn"),
        ("6-btn", "6-btn"),
        ("8-btn", "8-btn"),
        ("9plus-btn", "9+ btn"),
    ] {
        let b = Button::with_label(lbl);
        let sel = Rc::clone(&selected_mouse);
        let id_s = id.to_string();
        b.connect_clicked(move |_| {
            *sel.borrow_mut() = id_s.clone();
        });
        mouse_row.append(&b);
    }

    let apply_btn = Button::with_label("Apply Detected Layout");
    apply_btn.add_css_class("suggested-action");
    apply_btn.connect_clicked({
        let win_c = win.clone();
        let prefs_c = Rc::clone(prefs);
        let is_iso = Rc::clone(&is_iso);
        let has_frow = has_frow.clone();
        let has_nav_arrows = has_nav_arrows.clone();
        let has_tkl_gap = has_tkl_gap.clone();
        let has_numpad = has_numpad.clone();
        let selected_mouse = Rc::clone(&selected_mouse);
        let on_apply = Rc::clone(&on_apply);
        move |_| {
            let kb_id = if has_numpad.is_active() {
                "104-key-full-ansi"
            } else if has_tkl_gap.is_active() {
                "87-key-tkl-ansi"
            } else if has_frow.is_active() {
                "84-key-75pct-ansi"
            } else if has_nav_arrows.is_active() {
                if is_iso.get() {
                    "69-key-65pct-iso"
                } else {
                    "68-key-65pct-ansi"
                }
            } else {
                "61-key-60pct-ansi"
            };

            {
                let mut p = prefs_c.borrow_mut();
                p.kb_layout_id = kb_id.to_string();
                p.mouse_layout_id = selected_mouse.borrow().clone();
                save_prefs(&p);
            }
            on_apply();
            win_c.close();
        }
    });

    lookup_btn.connect_clicked({
        let model_entry = model_entry.clone();
        let lookup_status = lookup_status.clone();
        let allow_online_chk = allow_online_chk.clone();
        let allow_share_chk = allow_share_chk.clone();
        let hw_vid_pid = hw_vid_pid.clone();
        let prefs_c = Rc::clone(prefs);
        let on_apply = Rc::clone(&on_apply);
        let win_c = win.clone();
        move |_| {
            let query = model_entry.text().trim().to_string();
            if query.is_empty() {
                return;
            }
            let resolved_id = match_known_model(&query)
                .map(ToString::to_string)
                .or_else(|| {
                    if allow_online_chk.is_active() {
                        fetch_qmk_model_layout(&query)
                    } else {
                        None
                    }
                });

            if let Some(kb_id) = resolved_id {
                let mouse_id = prefs_c.borrow().mouse_layout_id.clone();
                prefs_c.borrow_mut().kb_layout_id = kb_id.clone();
                save_prefs(&prefs_c.borrow());

                if let Some(ref vp) = hw_vid_pid {
                    let entry = DeviceCacheEntry {
                        vid_pid: vp.clone(),
                        model_name: query,
                        kb_layout_id: kb_id,
                        mouse_layout_id: mouse_id,
                    };
                    save_device_cache_entry(entry.clone());
                    if allow_share_chk.is_active() {
                        let _ = submit_community_mapping(&entry);
                    }
                }
                on_apply();
                win_c.close();
                return;
            }
            lookup_status.set_text(
                "Not found locally (enable online lookup or use the 3-step probe below).",
            );
        }
    });

    body.append(&hw_lbl);
    body.append(&model_lbl);
    body.append(&model_row);
    body.append(&allow_online_chk);
    body.append(&allow_share_chk);
    body.append(&lookup_status);
    body.append(&step1_lbl);
    body.append(&probe_btn);
    body.append(&iso_status);
    body.append(&step2_lbl);
    body.append(&has_frow);
    body.append(&has_nav_arrows);
    body.append(&has_tkl_gap);
    body.append(&has_numpad);
    body.append(&step3_lbl);
    body.append(&mouse_row);
    body.append(&apply_btn);

    vbox.append(&body);
    win.set_content(Some(&vbox));
    win.present();
}

fn match_known_model(query: &str) -> Option<&'static str> {
    let q = query.to_lowercase();
    if q.contains("f75") || q.contains("k2") || q.contains("3084") || q.contains("84") || q.contains("75") {
        Some("84-key-75pct-ansi")
    } else if q.contains("f68") || q.contains("k6") || q.contains("68") || q.contains("65") {
        Some("68-key-65pct-ansi")
    } else if q.contains("60") || q.contains("61") || q.contains("rk61") {
        Some("61-key-60pct-ansi")
    } else if q.contains("tkl") || q.contains("87") || q.contains("80") {
        Some("87-key-tkl-ansi")
    } else if q.contains("104") || q.contains("108") || q.contains("full") {
        Some("104-key-full-ansi")
    } else {
        None
    }
}

fn is_safe_qmk_slug(slug: &str) -> bool {
    !slug.is_empty()
        && !slug.contains("..")
        && !slug.starts_with('/')
        && !slug.ends_with('/')
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'/' | b'_' | b'-'))
}

fn fetch_qmk_model_layout(query: &str) -> Option<String> {
    let slug = query.trim().to_lowercase().replace(' ', "/");
    if !is_safe_qmk_slug(&slug) {
        return None;
    }
    let url = format!("https://api.qmk.fm/v1/keyboards/{slug}/info.json");
    let out = std::process::Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "4",
            "--max-filesize",
            "262144",
            &url,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8(out.stdout).ok()?;
    let safe_stem = slug.replace('/', "_");
    let tmp_name = format!("{safe_stem}.json");
    let kb = parse_via_or_qmk_json(std::path::Path::new(&tmp_name), &raw)?;
    if let Some(cfg_dir) = dirs::config_dir() {
        let dir = cfg_dir.join("nirikeyboardtool").join("layouts");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(&tmp_name), raw);
    }
    Some(kb.id)
}
