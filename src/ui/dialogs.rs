use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::{AlertDialog, Application, ApplicationWindow, HeaderBar, ResponseAppearance, Toast, ToastOverlay};
use gtk4::{Box as GtkBox, Button, FileDialog, Orientation, ScrolledWindow, TextView};

use crate::core::discovery::{create_backup, create_backup_to, NiriPaths};
use crate::core::organizer::{render_comment_result_md, KeybindEntry};
use crate::ui::theme::{save_prefs, UserPrefs};

pub fn show_startup_backup_dialog(
    window: &ApplicationWindow,
    app: &Application,
    overlay: &ToastOverlay,
    prefs: &Rc<RefCell<UserPrefs>>,
) {
    let dialog = AlertDialog::builder()
        .heading("Welcome to nirikeyboardtool")
        .body(
            "This tool lets you:\n\
             • View your defined Niri keybinds\n\
             • Browse all unused default Niri actions (left sidebar)\n\
             • Edit or remove existing keybinds\n\
             • Create your own keybinds for apps, tools, or scripts\n\n\
             Click YES to back up all your Niri config into niri-backup/ (inside your Niri folder) \
             with 100% file-diff verification, or choose a custom backup folder.",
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

    let win_ref = window.clone();
    let app_ref = app.clone();
    let overlay_ref = overlay.clone();
    let prefs_ref = Rc::clone(prefs);

    dialog.choose(window, None::<&gtk4::gio::Cancellable>, move |resp| {
        match resp.as_str() {
            "yes" | "yes_dont_ask" => {
                if resp == "yes_dont_ask" {
                    prefs_ref.borrow_mut().skip_startup_prompt = true;
                    save_prefs(&prefs_ref.borrow());
                }
                match NiriPaths::discover().and_then(|p| create_backup(&p.config_dir)) {
                    Ok((backup_dir, count)) => {
                        overlay_ref.add_toast(Toast::new(&format!(
                            "Backup verified (100% diff match across {count} files): {}",
                            backup_dir.display()
                        )));
                    }
                    Err(e) => overlay_ref.add_toast(Toast::new(&format!("Backup failed: {e}"))),
                }
            }
            "custom" => {
                let picker = FileDialog::builder().title("Choose Backup Folder").build();
                let overlay_c = overlay_ref.clone();
                picker.select_folder(
                    Some(&win_ref),
                    None::<&gtk4::gio::Cancellable>,
                    move |res| {
                        if let Ok(folder) = res {
                            if let Some(path) = folder.path() {
                                match NiriPaths::discover()
                                    .and_then(|p| create_backup_to(&p.config_dir, &path))
                                {
                                    Ok(count) => overlay_c.add_toast(Toast::new(&format!(
                                        "Custom backup verified (100% diff match across {count} files): {}",
                                        path.display()
                                    ))),
                                    Err(e) => overlay_c.add_toast(Toast::new(&format!(
                                        "Custom backup failed: {e}"
                                    ))),
                                }
                            }
                        }
                    },
                );
            }
            _ => app_ref.quit(),
        }
    });
}

pub fn show_keybind_guide_popup(
    parent: &ApplicationWindow,
    entries: &[KeybindEntry],
    overlay: &ToastOverlay,
) {
    let md_text = render_comment_result_md(entries);
    let tmp_guide =
        std::env::temp_dir().join(format!("nirikeyboardtool-{}-KEYBIND-GUIDE.md", std::process::id()));
    let _ = std::fs::write(&tmp_guide, &md_text);

    let popup = adw::Window::builder()
        .transient_for(parent)
        .modal(false)
        .title("KEYBIND-GUIDE.md")
        .default_width(780)
        .default_height(580)
        .build();
    popup.add_css_class("nkt-window");

    let vbox = GtkBox::new(Orientation::Vertical, 8);
    let header = HeaderBar::new();
    let open_ext_btn = Button::with_label("Open in $EDITOR / xdg-open");
    open_ext_btn.add_css_class("suggested-action");
    header.pack_end(&open_ext_btn);
    vbox.append(&header);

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
    vbox.append(&scroll);

    let overlay_ref = overlay.clone();
    let tmp_for_open = tmp_guide.clone();
    open_ext_btn.connect_clicked(move |_| {
        let opened = std::process::Command::new("xdg-open")
            .arg(&tmp_for_open)
            .spawn()
            .is_ok();
        if !opened {
            if let Ok(editor) = std::env::var("EDITOR") {
                let _ = std::process::Command::new(editor).arg(&tmp_for_open).spawn();
            } else {
                overlay_ref.add_toast(Toast::new("Could not launch xdg-open or $EDITOR."));
            }
        }
    });

    popup.set_content(Some(&vbox));
    let tmp_cleanup = tmp_guide.clone();
    popup.connect_close_request(move |_| {
        let _ = std::fs::remove_file(&tmp_cleanup);
        gtk4::glib::Propagation::Proceed
    });
    popup.present();
}

pub fn show_uninstall_dialog(window: &ApplicationWindow, app: &Application) {
    let dialog = AlertDialog::builder()
        .heading("Uninstall nirikeyboardtool")
        .body(
            "This removes only files installed by nirikeyboardtool (~/.local/bin/nirikeyboardtool, \
             .desktop, manpage, and ~/.config/nirikeyboardtool/).\n\
             Other tools and shared PATH entries are never touched.\n\n\
             Reminder: Your Niri config lives in ~/.config/niri/ (backups in niri-backup/). \
             Back them up with chezmoi, Pika Backup, or Déjà Dup.",
        )
        .build();

    dialog.add_responses(&[
        ("cancel", "Cancel"),
        ("keep", "Uninstall (Keep Current Niri Config)"),
        ("restore", "Uninstall & Restore Pre-Tool Backup"),
    ]);
    dialog.set_response_appearance("restore", ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let app_ref = app.clone();
    dialog.choose(window, None::<&gtk4::gio::Cancellable>, move |resp| {
        match resp.as_str() {
            "keep" => {
                crate::uninstall_tool_files(false);
                app_ref.quit();
            }
            "restore" => {
                crate::uninstall_tool_files(true);
                app_ref.quit();
            }
            _ => {}
        }
    });
}

pub fn url_encode_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
