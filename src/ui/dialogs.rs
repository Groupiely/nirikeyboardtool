use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::{AlertDialog, Application, ApplicationWindow, HeaderBar, ResponseAppearance, Toast, ToastOverlay};
use gtk4::{Button, FileDialog, ScrolledWindow, TextView};

use crate::core::discovery::{create_backup, create_backup_to, NiriPaths};
use crate::core::organizer::{render_comment_result_md, KeybindEntry};
use crate::core::{create_private_run_dir, write_private_file};
use crate::ui::theme::{save_prefs, UserPrefs};
use crate::ui::vbox;

pub fn show_startup_backup_dialog(
    window: &ApplicationWindow,
    app: &Application,
    overlay: &ToastOverlay,
    prefs: &Rc<RefCell<UserPrefs>>,
) {
    let dialog = AlertDialog::builder()
        .heading("Welcome to Niri Keybind Tool")
        .body(
            "This tool lets you view defined Niri keybinds, browse unused default Niri actions, \
             edit or remove existing binds, and create binds for apps or scripts.\n\n\
             Click YES to back up your Niri config into niri-backup/ with 100% file-diff verification, \
             or choose a custom backup folder outside ~/.config/niri/.",
        )
        .build();
    dialog.add_responses(&[
        ("cancel", "Quit"),
        ("custom", "Define Backup Path..."),
        ("yes", "Yes (Backup)"),
        ("yes_dont_ask", "Yes — Don't ask again"),
    ]);
    dialog.set_response_appearance("yes_dont_ask", ResponseAppearance::Suggested);
    dialog.set_default_response(Some("yes"));
    dialog.set_close_response("cancel");

    let (win_r, app_r, ov_r, pr_r) = (window.clone(), app.clone(), overlay.clone(), Rc::clone(prefs));
    dialog.choose(window, None::<&gtk4::gio::Cancellable>, move |resp| match resp.as_str() {
        "yes" | "yes_dont_ask" => {
            if resp == "yes_dont_ask" {
                pr_r.borrow_mut().skip_startup_prompt = true;
                save_prefs(&pr_r.borrow());
            }
            match NiriPaths::discover().and_then(|p| create_backup(&p.config_dir)) {
                Ok((dir, n)) => ov_r.add_toast(Toast::new(&format!("Backup verified ({n} files): {}", dir.display()))),
                Err(e) => ov_r.add_toast(Toast::new(&format!("Backup failed: {e}"))),
            }
        }
        "custom" => {
            let ov_c = ov_r.clone();
            FileDialog::builder().title("Choose Backup Folder").build().select_folder(
                Some(&win_r),
                None::<&gtk4::gio::Cancellable>,
                move |res| {
                    if let Some(path) = res.ok().and_then(|f| f.path()) {
                        match NiriPaths::discover().and_then(|p| create_backup_to(&p.config_dir, &path)) {
                            Ok(n) => ov_c.add_toast(Toast::new(&format!("Custom backup verified ({n} files): {}", path.display()))),
                            Err(e) => ov_c.add_toast(Toast::new(&format!("Custom backup failed: {e}"))),
                        }
                    }
                },
            );
        }
        _ => app_r.quit(),
    });
}

pub fn show_keybind_guide_popup(
    parent: &ApplicationWindow,
    entries: &[KeybindEntry],
    overlay: &ToastOverlay,
) {
    let md_text = render_comment_result_md(entries);
    let priv_dir = create_private_run_dir("guide").ok();
    let guide_path = priv_dir.as_ref().map(|d| {
        let p = d.join("KEYBIND-GUIDE.md");
        let _ = write_private_file(&p, &md_text);
        p
    });

    let popup = adw::Window::builder()
        .transient_for(parent)
        .title("KEYBIND-GUIDE.md")
        .default_width(780)
        .default_height(580)
        .build();
    popup.add_css_class("nkt-window");

    let box_root = vbox(8);
    let header = HeaderBar::new();
    let open_btn = Button::with_label("Open in xdg-open");
    open_btn.add_css_class("suggested-action");
    header.pack_end(&open_btn);
    box_root.append(&header);

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_margin_start(12);
    scroll.set_margin_end(12);
    scroll.set_margin_bottom(12);
    let view = TextView::new();
    view.set_editable(false);
    view.set_monospace(true);
    view.set_wrap_mode(gtk4::WrapMode::WordChar);
    view.buffer().set_text(&md_text);
    scroll.set_child(Some(&view));
    box_root.append(&scroll);

    let (ov_r, gp_open) = (overlay.clone(), guide_path);
    open_btn.connect_clicked(move |_| {
        let ok = gp_open.as_ref().is_some_and(|p| std::process::Command::new("xdg-open").arg(p).spawn().is_ok());
        if !ok {
            ov_r.add_toast(Toast::new("Could not launch xdg-open for KEYBIND-GUIDE.md."));
        }
    });

    popup.set_content(Some(&box_root));
    popup.connect_close_request(move |_| {
        if let Some(ref d) = priv_dir { let _ = std::fs::remove_dir_all(d); }
        gtk4::glib::Propagation::Proceed
    });
    popup.present();
}

pub fn show_uninstall_dialog(window: &ApplicationWindow, app: &Application, overlay: &ToastOverlay) {
    let dialog = AlertDialog::builder()
        .heading("Uninstall Niri Keybind Tool")
        .body(
            "Removes only files installed by nirikeyboardtool (~/.local/bin, .desktop, manpage, \
             and ~/.config/nirikeyboardtool/). Other tools and PATH entries are untouched.\n\n\
             Reminder: Your Niri config lives in ~/.config/niri/ (backups in niri-backup/). \
             Back them up with chezmoi, Pika Backup, or Déjà Dup.",
        )
        .build();
    dialog.add_responses(&[
        ("cancel", "Cancel"),
        ("keep", "Uninstall (Keep Niri Config)"),
        ("restore", "Uninstall & Restore Pre-Tool Backup"),
    ]);
    dialog.set_response_appearance("restore", ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let (app_r, ov_r) = (app.clone(), overlay.clone());
    dialog.choose(window, None::<&gtk4::gio::Cancellable>, move |resp| {
        if matches!(resp.as_str(), "keep" | "restore") {
            match crate::uninstall_tool_files(resp == "restore") {
                Ok(_) => app_r.quit(),
                Err(e) => ov_r.add_toast(Toast::new(&format!("Uninstall failed: {e}"))),
            }
        }
    });
}

pub fn url_encode_simple(s: &str) -> String {
    s.bytes().fold(String::with_capacity(s.len()), |mut out, b| {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { out.push(b as char); }
        else if b == b' ' { out.push('+'); }
        else { out.push_str(&format!("%{b:02X}")); }
        out
    })
}
