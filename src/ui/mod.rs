pub mod dialogs;
pub mod keyboard_view;
pub mod layout_probe;
pub mod theme;
pub mod timewatch_capture;
pub mod window;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, ListBox, MenuButton, Orientation, Popover, Widget};

pub fn load_css() {
    let (prefs, _) = theme::load_prefs();
    theme::apply_theme(prefs.theme);
}

pub fn vbox(spacing: i32) -> GtkBox {
    GtkBox::new(Orientation::Vertical, spacing)
}

pub fn hbox(spacing: i32) -> GtkBox {
    GtkBox::new(Orientation::Horizontal, spacing)
}

pub fn left_lbl(text: &str) -> Label {
    let l = Label::new(Some(text));
    l.set_halign(Align::Start);
    l
}

pub fn muted_lbl(text: &str) -> Label {
    let l = left_lbl(text);
    l.add_css_class("nkt-muted");
    l
}

pub fn section_hdr(title: &str) -> Label {
    let l = muted_lbl(title);
    l.set_margin_top(6);
    l
}

pub fn flat_btn(label: &str) -> Button {
    let b = Button::with_label(label);
    b.add_css_class("flat");
    b
}

pub fn popover_menu(label: &str, child: &impl IsA<Widget>) -> (MenuButton, Popover) {
    let pop = Popover::new();
    pop.set_child(Some(child));
    let btn = MenuButton::builder().label(label).popover(&pop).build();
    (btn, pop)
}

pub fn append_all(parent: &GtkBox, children: &[&Widget]) {
    for child in children {
        parent.append(*child);
    }
}

pub fn clear_children(container: &impl IsA<Widget>) {
    let w = container.upcast_ref::<Widget>();
    while let Some(child) = w.first_child() {
        if let Some(b) = w.downcast_ref::<GtkBox>() { b.remove(&child); }
        else if let Some(l) = w.downcast_ref::<ListBox>() { l.remove(&child); }
        else { break; }
    }
}
