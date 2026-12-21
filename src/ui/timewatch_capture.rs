use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::gdk::{Key, ModifierType};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, DrawingArea, EventControllerKey, Label, Orientation};

use crate::i18n::tr;

const CAPTURE_DURATION_MS: f64 = 5000.0;
const TICK_MS: u64 = 50;

/// Stylized Timewatch Keybind Capture widget:
/// turns red with a linear grid sweep while capturing, then displays "Keybind defined" + Redo.
pub struct TimewatchCapture {
    pub root: GtkBox,
}

impl TimewatchCapture {
    pub fn new<F>(initial_hotkey: &str, on_defined: F) -> Self
    where
        F: Fn(String) + 'static,
    {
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

        let grid_bar = DrawingArea::new();
        grid_bar.set_content_height(8);
        grid_bar.set_hexpand(true);
        grid_bar.set_visible(false);

        let status_lbl = Label::new(None);
        status_lbl.add_css_class("nkt-timewatch-status");
        status_lbl.set_halign(Align::Start);
        status_lbl.set_visible(false);

        root.append(&top_row);
        root.append(&grid_bar);
        root.append(&status_lbl);

        let active = Rc::new(Cell::new(false));
        let progress = Rc::new(Cell::new(0.0_f64));
        let timer_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let callback = Rc::new(on_defined);

        // Draw linear grid timewatch progress
        let prog_draw = Rc::clone(&progress);
        grid_bar.set_draw_func(move |_area, cr, width, height| {
            let w = f64::from(width);
            let h = f64::from(height);
            let frac = prog_draw.get().clamp(0.0, 1.0);

            // Background track
            cr.set_source_rgba(0.25, 0.12, 0.12, 0.6);
            cr.rectangle(0.0, 0.0, w, h);
            let _ = cr.fill();

            // Linear fill in bright red
            cr.set_source_rgba(0.95, 0.25, 0.27, 0.95);
            cr.rectangle(0.0, 0.0, w * frac, h);
            let _ = cr.fill();

            // Stylized vertical grid ticks
            cr.set_source_rgba(0.08, 0.08, 0.1, 0.85);
            cr.set_line_width(1.5);
            let cells = 12;
            for i in 1..cells {
                let x = (w / f64::from(cells)) * f64::from(i);
                cr.move_to(x, 0.0);
                cr.line_to(x, h);
                let _ = cr.stroke();
            }
        });

        let start_capture = {
            let root = root.clone();
            let key_btn = key_btn.clone();
            let redo_btn = redo_btn.clone();
            let grid_bar = grid_bar.clone();
            let status_lbl = status_lbl.clone();
            let active = Rc::clone(&active);
            let progress = Rc::clone(&progress);
            let timer_id = Rc::clone(&timer_id);

            Rc::new(move || {
                if let Some(id) = timer_id.borrow_mut().take() {
                    id.remove();
                }
                active.set(true);
                progress.set(0.0);
                root.remove_css_class("capture-done");
                root.add_css_class("capture-active");
                key_btn.set_label("Press keys...");
                redo_btn.set_visible(false);
                grid_bar.set_visible(true);
                status_lbl.set_text("Listening...");
                status_lbl.set_visible(true);
                key_btn.grab_focus();

                let root_t = root.clone();
                let grid_t = grid_bar.clone();
                let status_t = status_lbl.clone();
                let key_t = key_btn.clone();
                let redo_t = redo_btn.clone();
                let active_t = Rc::clone(&active);
                let prog_t = Rc::clone(&progress);
                let timer_ref = Rc::clone(&timer_id);
                let elapsed = Rc::new(Cell::new(0.0_f64));

                let id = glib::timeout_add_local(
                    std::time::Duration::from_millis(TICK_MS),
                    move || {
                        if !active_t.get() {
                            return glib::ControlFlow::Break;
                        }
                        let next = elapsed.get() + TICK_MS as f64;
                        elapsed.set(next);
                        prog_t.set((next / CAPTURE_DURATION_MS).min(1.0));
                        grid_t.queue_draw();

                        if next >= CAPTURE_DURATION_MS {
                            active_t.set(false);
                            root_t.remove_css_class("capture-active");
                            grid_t.set_visible(false);
                            status_t.set_text("Timed out — click to retry");
                            key_t.set_label("Unchanged");
                            redo_t.set_visible(true);
                            *timer_ref.borrow_mut() = None;
                            return glib::ControlFlow::Break;
                        }
                        glib::ControlFlow::Continue
                    },
                );
                *timer_id.borrow_mut() = Some(id);
            })
        };

        let start_on_click = Rc::clone(&start_capture);
        key_btn.connect_clicked(move |_| {
            start_on_click();
        });

        let start_on_redo = Rc::clone(&start_capture);
        redo_btn.connect_clicked(move |_| {
            start_on_redo();
        });

        let key_ctrl = EventControllerKey::new();
        let root_k = root.clone();
        let key_k = key_btn.clone();
        let redo_k = redo_btn.clone();
        let grid_k = grid_bar.clone();
        let status_k = status_lbl.clone();
        let active_k = Rc::clone(&active);
        let timer_k = Rc::clone(&timer_id);
        let cb_k = Rc::clone(&callback);

        key_ctrl.connect_key_pressed(move |_ctrl, keyval, _keycode, state| {
            if !active_k.get() {
                return glib::Propagation::Proceed;
            }
            if is_modifier_only(keyval) {
                return glib::Propagation::Stop;
            }

            let Some(formatted) = format_niri_hotkey(state, keyval) else {
                return glib::Propagation::Stop;
            };

            active_k.set(false);
            if let Some(id) = timer_k.borrow_mut().take() {
                id.remove();
            }
            root_k.remove_css_class("capture-active");
            root_k.add_css_class("capture-done");
            grid_k.set_visible(false);
            key_k.set_label(&formatted);
            status_k.set_text(tr("keybind_defined"));
            status_k.set_visible(true);
            redo_k.set_visible(true);
            cb_k(formatted);

            glib::Propagation::Stop
        });

        key_btn.add_controller(key_ctrl);

        Self { root }
    }
}

fn is_modifier_only(key: Key) -> bool {
    matches!(
        key,
        Key::Shift_L
            | Key::Shift_R
            | Key::Control_L
            | Key::Control_R
            | Key::Alt_L
            | Key::Alt_R
            | Key::Super_L
            | Key::Super_R
            | Key::Meta_L
            | Key::Meta_R
            | Key::ISO_Level3_Shift
    )
}

fn format_niri_hotkey(state: ModifierType, keyval: Key) -> Option<String> {
    let key_name = keyval.name()?;
    let mut parts = Vec::new();
    if state.contains(ModifierType::SUPER_MASK) {
        parts.push("Mod".to_string());
    }
    if state.contains(ModifierType::CONTROL_MASK) {
        parts.push("Ctrl".to_string());
    }
    if state.contains(ModifierType::ALT_MASK) {
        parts.push("Alt".to_string());
    }
    if state.contains(ModifierType::SHIFT_MASK) {
        parts.push("Shift".to_string());
    }
    parts.push(key_name.to_string());
    Some(parts.join("+"))
}
