use std::collections::HashMap;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, EventControllerMotion, Grid, Label, Orientation};

use crate::core::layouts::{apply_xkb_legend, KeyDef, LayoutRegistry};
use crate::core::organizer::KeybindEntry;

pub type KeyHoverCallback = Rc<dyn Fn(Option<&str>)>;

pub struct KeyboardOverview {
    pub root: GtkBox,
    keycaps: HashMap<String, Vec<Label>>,
}

impl KeyboardOverview {
    /// Renders any canonical keyboard matrix + mouse button tier from `LayoutRegistry`,
    /// applying XKB legends (QWERTY/AZERTY/QWERTZ) and live bound/hover highlights.
    pub fn new(
        entries: &[KeybindEntry],
        xkb_layout_name: &str,
        kb_id: &str,
        mouse_id: &str,
        on_key_hover: KeyHoverCallback,
    ) -> Self {
        let registry = LayoutRegistry::load();
        let kb_def = registry.keyboard_by_id(kb_id);
        let mouse_def = registry.mouse_by_id(mouse_id);

        let root = GtkBox::new(Orientation::Vertical, 8);
        root.add_css_class("nkt-card");

        let title = Label::new(Some(&format!(
            "Keyboard & Mouse Map — {} | {} | {}",
            xkb_layout_name, kb_def.label, mouse_def.label
        )));
        title.add_css_class("nkt-category-title");
        title.set_halign(Align::Start);
        root.append(&title);

        let mut by_key: HashMap<String, Vec<String>> = HashMap::new();
        for e in entries {
            let summary = format!("{} → {}", e.hotkey, e.action);
            for raw_tok in e.hotkey.split('+') {
                let norm = normalize_key_token(raw_tok);
                by_key.entry(norm).or_default().push(summary.clone());
            }
        }

        let devices_row = GtkBox::new(Orientation::Horizontal, 16);
        devices_row.set_halign(Align::Center);

        let mut keycaps: HashMap<String, Vec<Label>> = HashMap::new();

        // === Left: Canonical Keyboard Matrix (gtk4::Grid, 1 grid col = 0.25u) ===
        let kbd_grid = Grid::new();
        kbd_grid.add_css_class("nkt-device-plate");
        kbd_grid.set_column_homogeneous(true);
        kbd_grid.set_column_spacing(3);
        kbd_grid.set_row_spacing(4);

        for (row_idx, row) in kb_def.rows.iter().enumerate() {
            let mut col = 0_i32;
            for key_def in row {
                let span = unit_cols(key_def.w.as_deref());
                let legend = apply_xkb_legend(&key_def.l, &key_def.k, xkb_layout_name);
                let cap = make_cap(legend, key_def, &by_key, false, Rc::clone(&on_key_hover));
                keycaps
                    .entry(key_def.k.clone())
                    .or_default()
                    .push(cap.clone());
                kbd_grid.attach(&cap, col, row_idx as i32, span, 1);
                col += span;
            }
        }

        // === Right: Canonical Mouse Button Tier ===
        let mouse_box = GtkBox::new(Orientation::Vertical, 5);
        mouse_box.add_css_class("nkt-device-plate");
        mouse_box.set_valign(Align::Center);

        let mouse_lbl = Label::new(Some(&mouse_def.label));
        mouse_lbl.add_css_class("nkt-muted");
        mouse_box.append(&mouse_lbl);

        for mrow in &mouse_def.rows {
            let row_box = GtkBox::new(Orientation::Horizontal, 5);
            row_box.set_halign(Align::Center);
            for btn_def in mrow {
                let cap = make_cap(&btn_def.l, btn_def, &by_key, true, Rc::clone(&on_key_hover));
                keycaps
                    .entry(btn_def.k.clone())
                    .or_default()
                    .push(cap.clone());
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
            let norm = normalize_key_token(tok);
            if let Some(caps) = self.keycaps.get(&norm) {
                for cap in caps {
                    cap.add_css_class("nkt-keycap-hover");
                }
            }
        }
    }

    pub fn clear_highlight(&self) {
        for caps in self.keycaps.values() {
            for cap in caps {
                cap.remove_css_class("nkt-keycap-hover");
            }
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
    on_key_hover: KeyHoverCallback,
) -> Label {
    let cap = Label::new(Some(label));
    cap.add_css_class("nkt-keycap");
    if is_mouse {
        cap.add_css_class("nkt-mouse-cap");
    }
    if let Some(binds) = by_key.get(&def.k) {
        cap.add_css_class("nkt-keycap-bound");
        cap.set_tooltip_text(Some(&binds.join("\n")));
    }

    let motion = EventControllerMotion::new();
    let key_id = def.k.clone();
    let cb_enter = Rc::clone(&on_key_hover);
    motion.connect_enter(move |_, _, _| {
        cb_enter(Some(&key_id));
    });
    let cb_leave = Rc::clone(&on_key_hover);
    motion.connect_leave(move |_| {
        cb_leave(None);
    });
    cap.add_controller(motion);

    cap
}

pub fn normalize_key_token(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "control" | "ctrl" | "control_l" | "control_r" => "ctrl".to_string(),
        "super" | "win" | "mod" | "super_l" | "super_r" => "mod".to_string(),
        "alt" | "alt_l" | "alt_r" => "alt".to_string(),
        "shift" | "shift_l" | "shift_r" => "shift".to_string(),
        "esc" | "escape" => "escape".to_string(),
        "enter" | "return" => "return".to_string(),
        other => other.to_string(),
    }
}
