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

        let grid_bar = DrawingArea::new();
        grid_bar.set_content_height(8);
        grid_bar.set_hexpand(true);
        grid_bar.set_visible(false);

        let status_lbl = Label::new(None);
        status_lbl.add_css_class("nkt-timewatch-status");
        status_lbl.set_halign(Align::Start);
        status_lbl.set_visible(false);

        for w in [top_row.upcast_ref::<gtk4::Widget>(), grid_bar.upcast_ref(), status_lbl.upcast_ref()] {
            root.append(w);
        }

        let active = Rc::new(Cell::new(false));
        let progress = Rc::new(Cell::new(0.0_f64));
        let timer_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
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

        let start_capture: Rc<dyn Fn()> = {
            let (root, key_btn, redo_btn, grid_bar, status_lbl) = (
                root.clone(), key_btn.clone(), redo_btn.clone(), grid_bar.clone(), status_lbl.clone(),
            );
            let (active, progress, timer_id) = (Rc::clone(&active), Rc::clone(&progress), Rc::clone(&timer_id));
            Rc::new(move || {
                if let Some(id) = timer_id.borrow_mut().take() { id.remove(); }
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

                let (r, g, s, k, rd) = (root.clone(), grid_bar.clone(), status_lbl.clone(), key_btn.clone(), redo_btn.clone());
                let (act, pr, tr_ref, elapsed) = (Rc::clone(&active), Rc::clone(&progress), Rc::clone(&timer_id), Rc::new(Cell::new(0.0)));
                let id = glib::timeout_add_local(std::time::Duration::from_millis(TICK_MS), move || {
                    if !act.get() { return glib::ControlFlow::Break; }
                    let next = elapsed.get() + TICK_MS as f64;
                    elapsed.set(next);
                    pr.set((next / CAPTURE_DURATION_MS).min(1.0));
                    g.queue_draw();
                    if next >= CAPTURE_DURATION_MS {
                        act.set(false);
                        r.remove_css_class("capture-active");
                        g.set_visible(false);
                        s.set_text("Timed out — click to retry");
                        k.set_label("Unchanged");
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
        let (root_k, key_k) = (root.clone(), key_btn.clone());
        key_ctrl.connect_key_pressed(move |_, keyval, _, state| {
            if !active.get() { return glib::Propagation::Proceed; }
            if is_modifier_only(keyval) { return glib::Propagation::Stop; }
            let Some(fmt) = format_niri_hotkey(state, keyval) else { return glib::Propagation::Stop; };
            active.set(false);
            if let Some(id) = timer_id.borrow_mut().take() { id.remove(); }
            root_k.remove_css_class("capture-active");
            root_k.add_css_class("capture-done");
            grid_bar.set_visible(false);
            key_k.set_label(&fmt);
            status_lbl.set_text(tr("keybind_defined"));
            status_lbl.set_visible(true);
            redo_btn.set_visible(true);
            callback(fmt);
            glib::Propagation::Stop
        });
        key_btn.add_controller(key_ctrl);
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

fn format_niri_hotkey(state: ModifierType, keyval: Key) -> Option<String> {
    let mut parts: Vec<&str> = [
        (ModifierType::SUPER_MASK, "Mod"),
        (ModifierType::CONTROL_MASK, "Ctrl"),
        (ModifierType::ALT_MASK, "Alt"),
        (ModifierType::SHIFT_MASK, "Shift"),
    ]
    .into_iter()
    .filter_map(|(m, n)| state.contains(m).then_some(n))
    .collect();
    let name = keyval.name()?;
    parts.push(&name);
    Some(parts.join("+"))
}
