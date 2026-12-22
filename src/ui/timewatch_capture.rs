use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::gdk::{Key, ModifierType};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DrawingArea, EventControllerKey, EventControllerScroll,
    EventControllerScrollFlags, GestureClick, Label, Orientation, PropagationPhase, ToggleButton,
};

use crate::i18n::tr;

const CAPTURE_DURATION_MS: f64 = 10_000.0;
const TICK_MS: u64 = 50;
type FinishFn = Rc<dyn Fn(Option<(&str, ModifierType)>)>;
const MOD_SPECS: [(&str, ModifierType); 4] = [
    ("Mod", ModifierType::SUPER_MASK),
    ("Ctrl", ModifierType::CONTROL_MASK),
    ("Alt", ModifierType::ALT_MASK),
    ("Shift", ModifierType::SHIFT_MASK),
];

/// Stylized Timewatch Keybind Capture widget:
/// turns red with a linear grid sweep while capturing, exposes clickable `[Mod][Ctrl][Alt][Shift]`
/// chips so Niri doesn't steal `Mod+...`, supports mouse buttons/wheel, and warns on bare typing keys.
pub struct TimewatchCapture {
    pub root: GtkBox,
}

impl TimewatchCapture {
    pub fn new<F: Fn(String) + 'static>(initial_hotkey: &str, on_defined: F) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 4);
        root.add_css_class("nkt-timewatch");
        root.set_valign(Align::Center);

        let top_row = GtkBox::new(Orientation::Horizontal, 6);
        let key_btn = Button::with_label(initial_hotkey);
        key_btn.add_css_class("nkt-kbd-badge");
        let redo_btn = Button::with_label(tr("redo"));
        redo_btn.set_visible(false);
        redo_btn.add_css_class("flat");
        top_row.append(&key_btn);
        top_row.append(&redo_btn);

        let mods_row = GtkBox::new(Orientation::Horizontal, 4);
        mods_row.set_visible(false);
        let mod_chips: Rc<Vec<(&'static str, ToggleButton)>> = Rc::new(
            MOD_SPECS
                .iter()
                .map(|(name, _)| {
                    let tb = ToggleButton::with_label(name);
                    tb.add_css_class("nkt-mod-chip");
                    tb.set_can_focus(false);
                    mods_row.append(&tb);
                    (*name, tb)
                })
                .collect(),
        );

        let grid_bar = DrawingArea::new();
        grid_bar.set_content_height(8);
        grid_bar.set_hexpand(true);
        grid_bar.set_visible(false);

        let status_lbl = Label::new(None);
        status_lbl.add_css_class("nkt-timewatch-status");
        status_lbl.set_halign(Align::Start);
        status_lbl.set_wrap(true);
        status_lbl.set_visible(false);

        for w in [
            top_row.upcast_ref::<gtk4::Widget>(),
            mods_row.upcast_ref(),
            grid_bar.upcast_ref(),
            status_lbl.upcast_ref(),
        ] {
            root.append(w);
        }

        let active = Rc::new(Cell::new(false));
        let progress = Rc::new(Cell::new(0.0_f64));
        let elapsed = Rc::new(Cell::new(0.0_f64));
        let timer_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let last_label = Rc::new(RefCell::new(initial_hotkey.to_string()));
        let callback = Rc::new(on_defined);

        grid_bar.set_draw_func({
            let p = Rc::clone(&progress);
            move |_, cr, w, h| {
                let (wf, hf) = (f64::from(w), f64::from(h));
                cr.set_source_rgba(0.25, 0.12, 0.12, 0.6);
                cr.rectangle(0.0, 0.0, wf, hf);
                let _ = cr.fill();
                cr.set_source_rgba(0.95, 0.25, 0.27, 0.95);
                cr.rectangle(0.0, 0.0, wf * p.get().clamp(0.0, 1.0), hf);
                let _ = cr.fill();
                cr.set_source_rgba(0.08, 0.08, 0.1, 0.85);
                cr.set_line_width(1.5);
                for i in 1..12 {
                    let x = (wf / 12.0) * f64::from(i);
                    cr.move_to(x, 0.0);
                    cr.line_to(x, hf);
                    let _ = cr.stroke();
                }
            }
        });

        let preview_label = {
            let (chips, kb) = (Rc::clone(&mod_chips), key_btn.clone());
            Rc::new(move || {
                let armed: Vec<&str> = chips.iter().filter(|(_, b)| b.is_active()).map(|(n, _)| *n).collect();
                if armed.is_empty() {
                    kb.set_label("Press 1 key or scroll...");
                } else {
                    kb.set_label(&format!("{}+...", armed.join("+")));
                }
            })
        };

        for (_, chip) in mod_chips.iter() {
            let (pv, el, pr, kb) = (Rc::clone(&preview_label), Rc::clone(&elapsed), Rc::clone(&progress), key_btn.clone());
            chip.connect_toggled(move |_| {
                el.set(0.0);
                pr.set(0.0);
                pv();
                kb.grab_focus();
            });
        }

        let finish_capture: FinishFn = {
            let (root, key_btn, redo_btn, mods_row, grid_bar, status_lbl) = (
                root.clone(), key_btn.clone(), redo_btn.clone(), mods_row.clone(), grid_bar.clone(), status_lbl.clone(),
            );
            let (active, timer_id, chips, last_lbl, cb) = (
                Rc::clone(&active), Rc::clone(&timer_id), Rc::clone(&mod_chips), Rc::clone(&last_label), Rc::clone(&callback),
            );
            Rc::new(move |captured| {
                active.set(false);
                if let Some(id) = timer_id.borrow_mut().take() { id.remove(); }
                root.remove_css_class("capture-active");
                mods_row.set_visible(false);
                grid_bar.set_visible(false);
                status_lbl.remove_css_class("nkt-priority-yellow");

                let Some((trigger, phys_state)) = captured else {
                    key_btn.set_label(&last_lbl.borrow());
                    status_lbl.set_text("Cancelled");
                    redo_btn.set_visible(true);
                    return;
                };

                let chip_mods: Vec<&str> = chips.iter().filter(|(_, b)| b.is_active()).map(|(n, _)| *n).collect();
                let fmt = build_hotkey(&chip_mods, phys_state, trigger);
                let has_mods = fmt.contains('+');
                *last_lbl.borrow_mut() = fmt.clone();
                root.add_css_class("capture-done");
                key_btn.set_label(&fmt);
                if !has_mods && is_bare_typing_key(trigger) {
                    status_lbl.add_css_class("nkt-priority-yellow");
                    status_lbl.set_text("Bare key hijacks typing — toggle Mod/Ctrl/Alt/Shift & Redo");
                } else {
                    status_lbl.set_text(tr("keybind_defined"));
                }
                status_lbl.set_visible(true);
                redo_btn.set_visible(true);
                cb(fmt);
            })
        };

        let start_capture: Rc<dyn Fn()> = {
            let (root, key_btn, redo_btn, mods_row, grid_bar, status_lbl) = (
                root.clone(), key_btn.clone(), redo_btn.clone(), mods_row.clone(), grid_bar.clone(), status_lbl.clone(),
            );
            let (active, progress, elapsed, timer_id, chips, last_lbl, pv) = (
                Rc::clone(&active), Rc::clone(&progress), Rc::clone(&elapsed), Rc::clone(&timer_id),
                Rc::clone(&mod_chips), Rc::clone(&last_label), Rc::clone(&preview_label),
            );
            Rc::new(move || {
                if let Some(id) = timer_id.borrow_mut().take() { id.remove(); }
                let existing_tokens: Vec<String> = last_lbl.borrow().split('+').map(str::to_lowercase).collect();
                for (name, chip) in chips.iter() {
                    let want = existing_tokens.iter().any(|t| t == &name.to_lowercase() || (*name == "Mod" && matches!(t.as_str(), "super" | "win")));
                    chip.set_active(want);
                }
                active.set(true);
                progress.set(0.0);
                elapsed.set(0.0);
                root.remove_css_class("capture-done");
                root.add_css_class("capture-active");
                mods_row.set_visible(true);
                redo_btn.set_visible(false);
                grid_bar.set_visible(true);
                status_lbl.remove_css_class("nkt-priority-yellow");
                status_lbl.set_text("Niri uses Mod/Ctrl/Alt/Shift + 1 key (toggle chips, then press key or scroll)");
                status_lbl.set_visible(true);
                pv();
                key_btn.grab_focus();

                let (r, g, m, s, k, rd, ll) = (
                    root.clone(), grid_bar.clone(), mods_row.clone(), status_lbl.clone(),
                    key_btn.clone(), redo_btn.clone(), Rc::clone(&last_lbl),
                );
                let (act, pr, el, tr_ref) = (Rc::clone(&active), Rc::clone(&progress), Rc::clone(&elapsed), Rc::clone(&timer_id));
                let id = glib::timeout_add_local(std::time::Duration::from_millis(TICK_MS), move || {
                    if !act.get() { return glib::ControlFlow::Break; }
                    let next = el.get() + TICK_MS as f64;
                    el.set(next);
                    pr.set((next / CAPTURE_DURATION_MS).min(1.0));
                    g.queue_draw();
                    if next >= CAPTURE_DURATION_MS {
                        act.set(false);
                        r.remove_css_class("capture-active");
                        m.set_visible(false);
                        g.set_visible(false);
                        s.set_text("Timed out — click to retry");
                        k.set_label(&ll.borrow());
                        rd.set_visible(true);
                        *tr_ref.borrow_mut() = None;
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
                *timer_id.borrow_mut() = Some(id);
            })
        };

        key_btn.connect_clicked({ let s = Rc::clone(&start_capture); move |_| s() });
        redo_btn.connect_clicked({ let s = Rc::clone(&start_capture); move |_| s() });

        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(PropagationPhase::Capture);
        key_ctrl.connect_key_pressed({
            let (act, fin, chips) = (Rc::clone(&active), Rc::clone(&finish_capture), Rc::clone(&mod_chips));
            move |_, keyval, _, state| {
                if !act.get() { return glib::Propagation::Proceed; }
                if is_modifier_only(keyval) { return glib::Propagation::Stop; }
                let any_mod = chips.iter().any(|(_, b)| b.is_active())
                    || state.intersects(ModifierType::SUPER_MASK | ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::SHIFT_MASK);
                if keyval == Key::Escape && !any_mod {
                    fin(None);
                    return glib::Propagation::Stop;
                }
                if let Some(name) = normalize_key_name(keyval) {
                    fin(Some((&name, state)));
                }
                glib::Propagation::Stop
            }
        });
        root.add_controller(key_ctrl);

        let scroll_ctrl = EventControllerScroll::new(EventControllerScrollFlags::BOTH_AXES | EventControllerScrollFlags::DISCRETE);
        scroll_ctrl.connect_scroll({
            let (act, fin) = (Rc::clone(&active), Rc::clone(&finish_capture));
            move |ctrl, dx, dy| {
                if !act.get() { return glib::Propagation::Proceed; }
                let trigger = if dy < 0.0 { "WheelScrollUp" }
                    else if dy > 0.0 { "WheelScrollDown" }
                    else if dx < 0.0 { "WheelScrollLeft" }
                    else if dx > 0.0 { "WheelScrollRight" }
                    else { return glib::Propagation::Proceed; };
                fin(Some((trigger, ctrl.current_event_state())));
                glib::Propagation::Stop
            }
        });
        root.add_controller(scroll_ctrl);

        let mouse_click = GestureClick::new();
        mouse_click.set_button(0);
        mouse_click.connect_pressed({
            let (act, fin) = (Rc::clone(&active), Rc::clone(&finish_capture));
            move |g, _, _, _| {
                if !act.get() { return; }
                let trigger = match g.current_button() {
                    2 => "MouseMiddle",
                    8 => "MouseBack",
                    9 => "MouseForward",
                    _ => return,
                };
                fin(Some((trigger, g.current_event_state())));
            }
        });
        root.add_controller(mouse_click);

        Self { root }
    }
}

fn is_modifier_only(key: Key) -> bool {
    matches!(
        key,
        Key::Shift_L | Key::Shift_R | Key::Control_L | Key::Control_R
            | Key::Alt_L | Key::Alt_R | Key::Super_L | Key::Super_R
            | Key::Meta_L | Key::Meta_R | Key::ISO_Level3_Shift
    )
}

fn normalize_key_name(keyval: Key) -> Option<String> {
    if keyval == Key::ISO_Left_Tab {
        return Some("Tab".into());
    }
    let name = keyval.name()?.to_string();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_lowercase() {
        Some(name.to_ascii_uppercase())
    } else {
        Some(name)
    }
}

fn build_hotkey(chip_mods: &[&str], state: ModifierType, trigger: &str) -> String {
    let mut parts: Vec<&str> = MOD_SPECS
        .iter()
        .filter_map(|(name, mask)| (chip_mods.contains(name) || state.contains(*mask)).then_some(*name))
        .collect();
    parts.push(trigger);
    parts.join("+")
}

fn is_bare_typing_key(trigger: &str) -> bool {
    if trigger.starts_with("XF86") || trigger.starts_with("Wheel") || trigger.starts_with("Mouse")
        || matches!(trigger, "Print" | "Pause" | "Insert" | "Delete" | "Home" | "End" | "Page_Up" | "Page_Down")
    {
        return false;
    }
    if trigger.starts_with('F') && trigger[1..].parse::<u8>().is_ok() {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_deduped_niri_combos_and_flags_bare_typing_keys() {
        assert_eq!(build_hotkey(&["Mod", "Shift"], ModifierType::SHIFT_MASK, "Left"), "Mod+Shift+Left");
        assert_eq!(build_hotkey(&["Mod"], ModifierType::empty(), "WheelScrollDown"), "Mod+WheelScrollDown");
        assert!(is_bare_typing_key("Z"));
        assert!(!is_bare_typing_key("F12"));
        assert!(!is_bare_typing_key("XF86AudioRaiseVolume"));
        assert!(!is_bare_typing_key("MouseBack"));
    }
}
