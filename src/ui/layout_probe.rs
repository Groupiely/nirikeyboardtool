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

/// BrakeTools-inspired 3-step guided probe + opt-in model lookup.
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
    vbox.append(&HeaderBar::new());
    let body = GtkBox::new(Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_bottom(16);

    let hw_info = detect_hardware_keyboard();
    let hw_vid_pid = hw_info.as_ref().and_then(|(_, vp, _)| vp.clone());
    let hw_summary = match &hw_info {
        Some((name, Some(vp), _)) => format!("Detected hardware: {name} ({vp})"),
        Some((name, None, _)) => format!("Detected hardware: {name}"),
        None => "Detected hardware: Generic Keyboard".into(),
    };
    let hw_lbl = muted_lbl(&hw_summary);

    let model_lbl = left_lbl("Optional: Enter keyboard model (e.g. AULA F75, Keychron K2):");
    let model_row = GtkBox::new(Orientation::Horizontal, 6);
    let model_entry = Entry::new();
    model_entry.set_placeholder_text(Some("e.g. aula f75, keychron/k2, wooting 60he"));
    model_entry.set_hexpand(true);
    let lookup_btn = Button::with_label("Lookup & Cache");
    model_row.append(&model_entry);
    model_row.append(&lookup_btn);

    let allow_online = CheckButton::with_label("Allow 1-time online lookup (QMK DB) if not matched locally");
    let allow_share = CheckButton::with_label("Share anonymized VID:PID -> layout mapping with community DB (opt-in)");
    let lookup_status = muted_lbl("");

    let step1_lbl = left_lbl("1. Press the key directly to the right of Left Shift:");
    let iso_status = muted_lbl("Detected standard: ANSI (wide Enter)");
    let probe_btn = Button::with_label("Click here & press key right of Left Shift...");
    let is_iso = Rc::new(Cell::new(false));
    let key_ctrl = EventControllerKey::new();
    key_ctrl.connect_key_pressed({
        let (iso, st, pb) = (Rc::clone(&is_iso), iso_status.clone(), probe_btn.clone());
        move |_, key, _, _| {
            let detected_iso = matches!(key, Key::less | Key::greater | Key::bar | Key::backslash);
            iso.set(detected_iso);
            st.set_text(if detected_iso { "Detected standard: ISO (tall Enter + 102nd key)" } else { "Detected standard: ANSI (wide Enter)" });
            pb.set_label(if detected_iso { "Captured: ISO 102nd key" } else { "Captured: ANSI Z/key" });
            glib::Propagation::Stop
        }
    });
    probe_btn.add_controller(key_ctrl);

    let step2_lbl = left_lbl("2. Which physical clusters does your keyboard have?");
    let has_frow = CheckButton::with_label("Dedicated F1–F12 row");
    let has_nav = CheckButton::with_label("Dedicated Arrows + Nav column (Del/PgUp/PgDn)");
    has_nav.set_active(true);
    let has_tkl = CheckButton::with_label("Separated 3x2 Nav cluster (TKL 80%)");
    let has_numpad = CheckButton::with_label("Dedicated Numpad (100% Full)");

    let step3_lbl = left_lbl("3. Mouse button layout:");
    let mouse_row = GtkBox::new(Orientation::Horizontal, 6);
    let sel_mouse = Rc::new(RefCell::new(prefs.borrow().mouse_layout_id.clone()));
    for (id, lbl) in [("3-btn", "3-btn"), ("5-btn", "5-btn"), ("6-btn", "6-btn"), ("8-btn", "8-btn"), ("9plus-btn", "9+ btn")] {
        let b = Button::with_label(lbl);
        let (sm, ids) = (Rc::clone(&sel_mouse), id.to_string());
        b.connect_clicked(move |_| *sm.borrow_mut() = ids.clone());
        mouse_row.append(&b);
    }

    lookup_btn.connect_clicked({
        let (me, ls, ao, ash, vp, pr, oa, wc) = (
            model_entry.clone(), lookup_status.clone(), allow_online.clone(), allow_share.clone(),
            hw_vid_pid.clone(), Rc::clone(prefs), Rc::clone(&on_apply), win.clone(),
        );
        move |_| {
            let q = me.text().trim().to_string();
            if q.is_empty() { return; }
            let resolved = match_known_model(&q).map(ToString::to_string)
                .or_else(|| ao.is_active().then(|| fetch_qmk_model_layout(&q)).flatten());
            if let Some(kb_id) = resolved {
                let mouse_id = pr.borrow().mouse_layout_id.clone();
                pr.borrow_mut().kb_layout_id = kb_id.clone();
                save_prefs(&pr.borrow());
                if let Some(ref v) = vp {
                    let entry = DeviceCacheEntry { vid_pid: v.clone(), model_name: q, kb_layout_id: kb_id, mouse_layout_id: mouse_id };
                    save_device_cache_entry(entry.clone());
                    if ash.is_active() { let _ = submit_community_mapping(&entry); }
                }
                oa();
                wc.close();
            } else {
                ls.set_text("Not found locally (enable online lookup or use the 3-step probe below).");
            }
        }
    });

    let apply_btn = Button::with_label("Apply Detected Layout");
    apply_btn.add_css_class("suggested-action");
    apply_btn.connect_clicked({
        let (wc, pr, iso, fr, nav, tkl, num, sm, oa) = (
            win.clone(), Rc::clone(prefs), Rc::clone(&is_iso), has_frow.clone(),
            has_nav.clone(), has_tkl.clone(), has_numpad.clone(), Rc::clone(&sel_mouse), Rc::clone(&on_apply),
        );
        move |_| {
            let kb_id = if num.is_active() { "104-key-full-ansi" }
                else if tkl.is_active() { "87-key-tkl-ansi" }
                else if fr.is_active() { "84-key-75pct-ansi" }
                else if nav.is_active() { if iso.get() { "69-key-65pct-iso" } else { "68-key-65pct-ansi" } }
                else { "61-key-60pct-ansi" };
            {
                let mut p = pr.borrow_mut();
                p.kb_layout_id = kb_id.into();
                p.mouse_layout_id = sm.borrow().clone();
                save_prefs(&p);
            }
            oa();
            wc.close();
        }
    });

    for w in [
        hw_lbl.upcast_ref::<gtk4::Widget>(), model_lbl.upcast_ref(), model_row.upcast_ref(),
        allow_online.upcast_ref(), allow_share.upcast_ref(), lookup_status.upcast_ref(),
        step1_lbl.upcast_ref(), probe_btn.upcast_ref(), iso_status.upcast_ref(),
        step2_lbl.upcast_ref(), has_frow.upcast_ref(), has_nav.upcast_ref(), has_tkl.upcast_ref(),
        has_numpad.upcast_ref(), step3_lbl.upcast_ref(), mouse_row.upcast_ref(), apply_btn.upcast_ref(),
    ] {
        body.append(w);
    }
    vbox.append(&body);
    win.set_content(Some(&vbox));
    win.present();
}

fn left_lbl(t: &str) -> Label {
    let l = Label::new(Some(t));
    l.set_halign(Align::Start);
    l
}

fn muted_lbl(t: &str) -> Label {
    let l = left_lbl(t);
    l.add_css_class("nkt-muted");
    l
}

fn match_known_model(query: &str) -> Option<&'static str> {
    let q = query.to_lowercase();
    if ["f75", "k2", "3084", "84", "75"].iter().any(|k| q.contains(k)) { Some("84-key-75pct-ansi") }
    else if ["f68", "k6", "68", "65"].iter().any(|k| q.contains(k)) { Some("68-key-65pct-ansi") }
    else if ["60", "61", "rk61"].iter().any(|k| q.contains(k)) { Some("61-key-60pct-ansi") }
    else if ["tkl", "87", "80"].iter().any(|k| q.contains(k)) { Some("87-key-tkl-ansi") }
    else if ["104", "108", "full"].iter().any(|k| q.contains(k)) { Some("104-key-full-ansi") }
    else { None }
}

fn is_safe_qmk_slug(slug: &str) -> bool {
    !slug.is_empty()
        && !slug.contains("..")
        && !slug.starts_with('/')
        && !slug.ends_with('/')
        && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'/' | b'_' | b'-'))
}

fn fetch_qmk_model_layout(query: &str) -> Option<String> {
    let slug = query.trim().to_lowercase().replace(' ', "/");
    if !is_safe_qmk_slug(&slug) { return None; }
    let url = format!("https://api.qmk.fm/v1/keyboards/{slug}/info.json");
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--max-time", "4", "--max-filesize", "262144", &url])
        .output()
        .ok()?;
    if !out.status.success() { return None; }
    let raw = String::from_utf8(out.stdout).ok()?;
    let tmp_name = format!("{}.json", slug.replace('/', "_"));
    let kb = parse_via_or_qmk_json(std::path::Path::new(&tmp_name), &raw)?;
    if let Some(dir) = dirs::config_dir().map(|d| d.join("nirikeyboardtool/layouts")) {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(&tmp_name), raw);
    }
    Some(kb.id)
}
