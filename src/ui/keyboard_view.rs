use std::collections::HashMap;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, EventControllerMotion, GestureClick, Grid, Label};

use crate::core::layouts::{apply_xkb_legend, KeyDef, LayoutRegistry};
use crate::core::organizer::KeybindEntry;
use crate::ui::{hbox, left_lbl, muted_lbl, vbox};

pub type KeyHoverCallback = Rc<dyn Fn(Option<&str>)>;
pub type KeyClickCallback = Rc<dyn Fn(&str, &Label)>;

pub struct KeyboardOverview {
    pub root: GtkBox,
    keycaps: HashMap<String, Vec<Label>>,
}

impl KeyboardOverview {
    pub fn new(
        registry: &LayoutRegistry,
        entries: &[KeybindEntry],
        xkb_layout_name: &str,
        kb_id: &str,
        mouse_id: &str,
        on_key_hover: KeyHoverCallback,
        on_key_click: KeyClickCallback,
    ) -> Self {
        let (kb_def, mouse_def) = (registry.keyboard_by_id(kb_id), registry.mouse_by_id(mouse_id));
        let root = vbox(8);
        root.add_css_class("nkt-card");

        let title = left_lbl(&format!("Keyboard & Mouse Map — {xkb_layout_name} | {} | {}", kb_def.label, mouse_def.label));
        title.add_css_class("nkt-category-title");
        root.append(&title);

        let mut by_key: HashMap<String, Vec<String>> = HashMap::new();
        for e in entries {
            let summary = format!("{} → {}", e.hotkey, e.action);
            for tok in e.hotkey.split('+') {
                by_key.entry(normalize_key_token(tok)).or_default().push(summary.clone());
            }
        }

        let devices_row = hbox(16);
        devices_row.set_halign(Align::Center);
        let mut keycaps: HashMap<String, Vec<Label>> = HashMap::new();

        // Left: Canonical Keyboard Matrix (gtk4::Grid, 1 grid col = 0.25u)
        let kbd_grid = Grid::new();
        kbd_grid.add_css_class("nkt-device-plate");
        kbd_grid.set_column_homogeneous(true);
        kbd_grid.set_column_spacing(3);
        kbd_grid.set_row_spacing(4);
        for (row_idx, row) in kb_def.rows.iter().enumerate() {
            let mut col = 0_i32;
            for kd in row {
                let span = unit_cols(kd.w.as_deref());
                let cap = make_cap(apply_xkb_legend(&kd.l, &kd.k, xkb_layout_name), kd, &by_key, false, &on_key_hover, &on_key_click);
                keycaps.entry(kd.k.clone()).or_default().push(cap.clone());
                kbd_grid.attach(&cap, col, row_idx as i32, span, 1);
                col += span;
            }
        }

        // Right: Canonical Mouse Button Tier
        let mouse_box = vbox(5);
        mouse_box.add_css_class("nkt-device-plate");
        mouse_box.set_valign(Align::Center);
        mouse_box.append(&muted_lbl(&mouse_def.label));
        for mrow in &mouse_def.rows {
            let row_box = hbox(5);
            row_box.set_halign(Align::Center);
            for bd in mrow {
                let cap = make_cap(&bd.l, bd, &by_key, true, &on_key_hover, &on_key_click);
                keycaps.entry(bd.k.clone()).or_default().push(cap.clone());
                row_box.append(&cap);
            }
            mouse_box.append(&row_box);
        }

        devices_row.append(&kbd_grid);
        devices_row.append(&mouse_box);
        root.append(&devices_row);
        Self { root, keycaps }
    }

    pub fn highlight_hotkey(&self, hotkey: &str) {
        self.clear_highlight();
        for tok in hotkey.split('+') {
            if let Some(caps) = self.keycaps.get(&normalize_key_token(tok)) {
                caps.iter().for_each(|c| c.add_css_class("nkt-keycap-hover"));
            }
        }
    }

    pub fn clear_highlight(&self) {
        for cap in self.keycaps.values().flatten() {
            cap.remove_css_class("nkt-keycap-hover");
        }
    }
}

fn unit_cols(w: Option<&str>) -> i32 {
    match w {
        Some("u125") => 5,
        Some("u15") | Some("mod") => 6,
        Some("u175") => 7,
        Some("u2") | Some("wide") => 8,
        Some("u225") => 9,
        Some("u625") | Some("space") => 25,
        _ => 4,
    }
}

fn make_cap(
    label: &str,
    def: &KeyDef,
    by_key: &HashMap<String, Vec<String>>,
    is_mouse: bool,
    on_hover: &KeyHoverCallback,
    on_click: &KeyClickCallback,
) -> Label {
    let cap = Label::new(Some(label));
    cap.add_css_class("nkt-keycap");
    if is_mouse { cap.add_css_class("nkt-mouse-cap"); }
    if let Some(binds) = by_key.get(&def.k) {
        cap.add_css_class("nkt-keycap-bound");
        cap.set_tooltip_text(Some(&format!("{}\n(Click to edit)", binds.join("\n"))));
    }
    let motion = EventControllerMotion::new();
    let (key_id, cb_e, cb_l) = (def.k.clone(), Rc::clone(on_hover), Rc::clone(on_hover));
    motion.connect_enter(move |_, _, _| cb_e(Some(&key_id)));
    motion.connect_leave(move |_| cb_l(None));
    cap.add_controller(motion);

    let click = GestureClick::new();
    let (ck, cc, cap_c) = (def.k.clone(), Rc::clone(on_click), cap.clone());
    click.connect_released(move |_, _, _, _| cc(&ck, &cap_c));
    cap.add_controller(click);
    cap
}

pub fn normalize_key_token(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "control" | "ctrl" | "control_l" | "control_r" => "ctrl".into(),
        "super" | "win" | "mod" | "super_l" | "super_r" => "mod".into(),
        "alt" | "alt_l" | "alt_r" => "alt".into(),
        "shift" | "shift_l" | "shift_r" => "shift".into(),
        "esc" | "escape" => "escape".into(),
        "enter" | "return" => "return".into(),
        "iso_left_tab" => "tab".into(),
        "prior" => "page_up".into(),
        "next" => "page_down".into(),
        other => other.into(),
    }
}
