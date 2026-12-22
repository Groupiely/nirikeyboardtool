pub mod dialogs;
pub mod keyboard_view;
pub mod layout_probe;
pub mod theme;
pub mod timewatch_capture;
pub mod window;

pub fn load_css() {
    let prefs = theme::load_prefs();
    theme::apply_theme(prefs.theme);
}
