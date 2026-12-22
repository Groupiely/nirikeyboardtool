use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use adw::{AlertDialog, Application, ApplicationWindow, HeaderBar, ResponseAppearance, Toast, ToastOverlay};
use gtk4::{
    Align, Box as GtkBox, Button, Entry, EventControllerMotion, FileDialog, FlowBox, Label,
    ListBox, MenuButton, Orientation, Paned, Popover, ScrolledWindow, SelectionMode, TextView,
    ToggleButton, UriLauncher,
};

use crate::core::discovery::{create_backup, create_backup_to, NiriPaths};
use crate::core::ext_port::{ExternalToolPort, NoopExternalPort, ToolEvent};
use crate::core::include_graph::stage_workspace;
use crate::core::layouts::{import_layout_json, LayoutRegistry};
use crate::i18n::tr;
use crate::core::organizer::{
    action_priority, categorize_action, extract_keybinds, render_comment_result_md,
    render_keybinds_kdl, should_default_allow_inhibiting_false, should_default_repeat_false,
    write_wip_outputs, ActionPriority, BindCategory, KeybindEntry,
};
use crate::core::validator::validate_config;
use crate::env::probe::{
    discover_desktop_apps, list_niri_actions, lookup_cached_device, probe_environment,
};
use crate::ui::keyboard_view::{normalize_key_token, KeyHoverCallback, KeyboardOverview};
use crate::ui::layout_probe::show_layout_probe_dialog;
use crate::ui::theme::{apply_theme, load_prefs, save_prefs, ThemePreset, UserPrefs};
use crate::ui::timewatch_capture::TimewatchCapture;

const GH_REPO_URL: &str = "https://github.com/Groupiely/nirikeyboardtool";
const GH_NEW_ISSUE_BASE: &str = "https://github.com/Groupiely/nirikeyboardtool/issues/new";

pub fn build_ui(app: &Application) {
    let env = probe_environment();
    let paths_res = NiriPaths::discover();

    let entries: Rc<RefCell<Vec<KeybindEntry>>> = Rc::new(RefCell::new(Vec::new()));
    let initial_status = match &paths_res {
        Ok(paths) => match stage_workspace(&paths.config_dir)
            .and_then(|staged| extract_keybinds(&staged.files))
        {
            Ok(loaded) => {
                NoopExternalPort.on_event(ToolEvent::BindsLoaded(&loaded));
                *entries.borrow_mut() = loaded;
                format!(
                    "Loaded {} binds from {}",
                    entries.borrow().len(),
                    paths.main_config.display()
                )
            }
            Err(e) => format!("Config scan error: {e}"),
        },
        Err(e) => format!("No Niri config found yet ({e})"),
    };

    let toast_overlay = ToastOverlay::new();
    let window = ApplicationWindow::builder()
        .application(app)
        .title("nirikeyboardtool")
        .default_width(1100)
        .default_height(720)
        .build();
    window.add_css_class("nkt-window");

    let root_box = GtkBox::new(Orientation::Vertical, 10);
    root_box.set_margin_top(8);
    root_box.set_margin_bottom(12);
    root_box.set_margin_start(12);
    root_box.set_margin_end(12);

    let prefs = Rc::new(RefCell::new(load_prefs()));
    if let Some(ref vp) = env.hardware_vid_pid {
        if let Some(cached) = lookup_cached_device(vp) {
            let mut p = prefs.borrow_mut();
            p.kb_layout_id = cached.kb_layout_id;
            p.mouse_layout_id = cached.mouse_layout_id;
        }
    }

    // Header bar — Unused Actions + Report (Bug / KB Layout / Mouse Layout) + Help + Backup & Validate
    let header = HeaderBar::new();

    let report_popover = Popover::new();
    let report_box = GtkBox::new(Orientation::Vertical, 4);
    let r_bug_btn = Button::with_label("Report Bug");
    r_bug_btn.add_css_class("flat");
    let r_kb_btn = Button::with_label("Report Wrong KB Layout");
    r_kb_btn.add_css_class("flat");
    let r_mouse_btn = Button::with_label("Report Wrong Mouse Layout");
    r_mouse_btn.add_css_class("flat");
    report_box.append(&r_bug_btn);
    report_box.append(&r_kb_btn);
    report_box.append(&r_mouse_btn);
    report_popover.set_child(Some(&report_box));

    let report_btn = MenuButton::builder()
        .label(tr("report"))
        .popover(&report_popover)
        .build();

    let vid_pid_str = env
        .hardware_vid_pid
        .clone()
        .unwrap_or_else(|| "unknown".to_string());
    let hw_name_str = env
        .hardware_name
        .clone()
        .unwrap_or_else(|| "unknown".to_string());

    r_bug_btn.connect_clicked({
        let win = window.clone();
        let pop = report_popover.clone();
        move |_| {
            pop.popdown();
            let url = format!(
                "{GH_NEW_ISSUE_BASE}?template=bug_report.yml&labels=bug&version={}",
                url_encode_simple(&format!("nirikeyboardtool {}", env!("CARGO_PKG_VERSION")))
            );
            UriLauncher::new(&url).launch(Some(&win), None::<&gtk4::gio::Cancellable>, |_| {});
        }
    });

    r_kb_btn.connect_clicked({
        let win = window.clone();
        let pop = report_popover.clone();
        let prefs_r = Rc::clone(&prefs);
        let vp = vid_pid_str.clone();
        let hw = hw_name_str.clone();
        move |_| {
            pop.popdown();
            let kb_id = prefs_r.borrow().kb_layout_id.clone();
            let url = format!(
                "{GH_NEW_ISSUE_BASE}?template=kb_layout.yml&labels=kb-layout&kb_id={}&model={}",
                url_encode_simple(&format!("{kb_id} / {vp}")),
                url_encode_simple(&hw)
            );
            UriLauncher::new(&url).launch(Some(&win), None::<&gtk4::gio::Cancellable>, |_| {});
        }
    });

    r_mouse_btn.connect_clicked({
        let win = window.clone();
        let pop = report_popover.clone();
        let prefs_r = Rc::clone(&prefs);
        let vp = vid_pid_str;
        let hw = hw_name_str;
        move |_| {
            pop.popdown();
            let m_id = prefs_r.borrow().mouse_layout_id.clone();
            let url = format!(
                "{GH_NEW_ISSUE_BASE}?template=mouse_layout.yml&labels=mouse-layout&mouse_id={}&model={}",
                url_encode_simple(&format!("{m_id} / {vp}")),
                url_encode_simple(&hw)
            );
            UriLauncher::new(&url).launch(Some(&win), None::<&gtk4::gio::Cancellable>, |_| {});
        }
    });

    let help_popover = Popover::new();
    let help_box = GtkBox::new(Orientation::Vertical, 4);
    let guide_btn = Button::with_label("Keybind Guide (KEYBIND-GUIDE.md)");
    guide_btn.add_css_class("flat");
    let first_prompt_btn = Button::with_label("First-Prompt Info (Backup Wizard)");
    first_prompt_btn.add_css_class("flat");
    let detect_layout_btn = Button::with_label("Detect Layout (3-Key Probe)");
    detect_layout_btn.add_css_class("flat");
    let add_layout_json_btn = Button::with_label("Add layout.json (VIA/QMK)...");
    add_layout_json_btn.add_css_class("flat");
    let uninstall_btn = Button::with_label("Uninstall nirikeyboardtool...");
    uninstall_btn.add_css_class("flat");
    let gh_repo_btn = Button::with_label("GitHub Repository");
    gh_repo_btn.add_css_class("flat");

    let theme_hdr = Label::new(Some("Theme"));
    theme_hdr.add_css_class("nkt-muted");
    theme_hdr.set_halign(Align::Start);
    theme_hdr.set_margin_top(6);

    help_box.append(&guide_btn);
    help_box.append(&first_prompt_btn);
    help_box.append(&detect_layout_btn);
    help_box.append(&add_layout_json_btn);
    help_box.append(&uninstall_btn);
    help_box.append(&gh_repo_btn);
    help_box.append(&theme_hdr);

    for preset in ThemePreset::ALL {
        let t_btn = Button::with_label(preset.label());
        t_btn.add_css_class("flat");
        let pop = help_popover.clone();
        let prefs_ref = Rc::clone(&prefs);
        let overlay_t = toast_overlay.clone();
        t_btn.connect_clicked(move |_| {
            apply_theme(preset);
            prefs_ref.borrow_mut().theme = preset;
            save_prefs(&prefs_ref.borrow());
            pop.popdown();
            overlay_t.add_toast(Toast::new(&format!("Theme: {}", preset.label())));
        });
        help_box.append(&t_btn);
    }

    help_popover.set_child(Some(&help_box));

    let help_btn = MenuButton::builder()
        .label(tr("help"))
        .popover(&help_popover)
        .build();

    gh_repo_btn.connect_clicked({
        let win = window.clone();
        let pop = help_popover.clone();
        move |_| {
            pop.popdown();
            UriLauncher::new(GH_REPO_URL).launch(Some(&win), None::<&gtk4::gio::Cancellable>, |_| {})
        }
    });

    let save_btn = Button::with_label(tr("backup_validate"));
    save_btn.add_css_class("suggested-action");

    let unused_toggle = ToggleButton::with_label(tr("unused_actions"));
    unused_toggle.set_active(false);

    header.pack_start(&unused_toggle);
    header.pack_start(&report_btn);
    header.pack_end(&save_btn);
    header.pack_end(&help_btn);
    root_box.append(&header);

    // Environment & status strip
    let hw_part = match (&env.hardware_name, &env.hardware_vid_pid) {
        (Some(h), Some(vp)) => format!(" | Device: {h} ({vp})"),
        (Some(h), None) => format!(" | Device: {h}"),
        _ => String::new(),
    };
    let env_label = Label::new(Some(&format!(
        "Layout: {}{} | Sensor Guess: {} | Outputs: {} | Layers: {} | {}",
        env.active_layout,
        hw_part,
        env.estimated_form_factor,
        env.output_count,
        env.layer_count,
        initial_status
    )));
    env_label.add_css_class("nkt-muted");
    env_label.set_halign(Align::Start);
    env_label.set_wrap(true);
    root_box.append(&env_label);

    // Resizable Paned split: Left sidebar (hidden by default) + Right main editor (100% width by default)
    let workspace_split = Paned::new(Orientation::Horizontal);
    workspace_split.set_vexpand(true);
    workspace_split.set_wide_handle(true);
    workspace_split.set_resize_start_child(false);
    workspace_split.set_shrink_start_child(false);
    workspace_split.set_position(260);

    let sidebar_box = GtkBox::new(Orientation::Vertical, 8);
    sidebar_box.add_css_class("nkt-sidebar");
    sidebar_box.set_visible(false);

    unused_toggle.connect_toggled({
        let sidebar_box = sidebar_box.clone();
        move |btn| {
            sidebar_box.set_visible(btn.is_active());
        }
    });

    let sidebar_title = Label::new(Some("Unused Niri Actions"));
    sidebar_title.add_css_class("nkt-category-title");
    sidebar_title.set_halign(Align::Start);
    sidebar_box.append(&sidebar_title);

    let sidebar_hint = Label::new(Some("Click any unused action to bind it:"));
    sidebar_hint.add_css_class("nkt-muted");
    sidebar_hint.set_halign(Align::Start);
    sidebar_hint.set_wrap(true);
    sidebar_box.append(&sidebar_hint);

    let sidebar_scroll = ScrolledWindow::new();
    sidebar_scroll.set_vexpand(true);
    let sidebar_list = ListBox::new();
    sidebar_list.set_selection_mode(SelectionMode::None);
    sidebar_scroll.set_child(Some(&sidebar_list));
    sidebar_box.append(&sidebar_scroll);

    // Right side: "+ Add Keybind" bar + Visual Keyboard + Categorized List
    let right_col = GtkBox::new(Orientation::Vertical, 10);
    right_col.set_hexpand(true);
    right_col.set_vexpand(true);

    // "+ Add Your Keybind" bar
    let add_card = GtkBox::new(Orientation::Horizontal, 8);
    add_card.add_css_class("nkt-card");

    let new_hotkey: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let add_capture = TimewatchCapture::new(tr("click_to_bind"), {
        let new_hotkey = Rc::clone(&new_hotkey);
        move |hk| {
            *new_hotkey.borrow_mut() = Some(hk);
        }
    });

    let cmd_entry = Entry::new();
    cmd_entry.set_placeholder_text(Some("Type app/script or Niri action (auto-detected)..."));
    cmd_entry.set_hexpand(true);

    let mode_lbl = Label::new(Some(tr("mode_app")));
    mode_lbl.add_css_class("nkt-muted");

    let app_popover = Popover::new();
    let app_pop_box = GtkBox::new(Orientation::Vertical, 6);
    app_pop_box.set_size_request(280, 320);
    let app_search = Entry::new();
    app_search.set_placeholder_text(Some("Filter .desktop apps..."));
    let app_scroll = ScrolledWindow::new();
    app_scroll.set_vexpand(true);
    let app_list = ListBox::new();
    app_list.set_selection_mode(SelectionMode::None);
    app_scroll.set_child(Some(&app_list));
    app_pop_box.append(&app_search);
    app_pop_box.append(&app_scroll);
    app_popover.set_child(Some(&app_pop_box));

    let desktop_apps = Rc::new(discover_desktop_apps());
    let populate_apps: Rc<dyn Fn(&str)> = {
        let app_list = app_list.clone();
        let desktop_apps = Rc::clone(&desktop_apps);
        let cmd_entry = cmd_entry.clone();
        let app_popover = app_popover.clone();
        Rc::new(move |query: &str| {
            while let Some(child) = app_list.first_child() {
                app_list.remove(&child);
            }
            let q = query.trim().to_lowercase();
            for app_item in desktop_apps.iter() {
                if !q.is_empty() && !app_item.name.to_lowercase().contains(&q) {
                    continue;
                }
                let btn = Button::with_label(&app_item.name);
                btn.add_css_class("flat");
                btn.set_halign(Align::Fill);
                let exec_str = app_item.exec.clone();
                let cmd_e = cmd_entry.clone();
                let pop = app_popover.clone();
                btn.connect_clicked(move |_| {
                    cmd_e.set_text(&exec_str);
                    pop.popdown();
                });
                app_list.append(&btn);
            }
        })
    };
    populate_apps("");
    app_search.connect_changed({
        let populate_apps = Rc::clone(&populate_apps);
        move |entry| {
            populate_apps(&entry.text());
        }
    });

    let choose_app_btn = MenuButton::builder()
        .label(tr("choose_app"))
        .popover(&app_popover)
        .build();

    let add_btn = Button::with_label(tr("add_keybind"));
    add_btn.add_css_class("suggested-action");

    add_card.append(&add_capture.root);
    add_card.append(&cmd_entry);
    add_card.append(&choose_app_btn);
    add_card.append(&mode_lbl);
    add_card.append(&add_btn);
    right_col.append(&add_card);

    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    let content_box = GtkBox::new(Orientation::Vertical, 12);
    scroller.set_child(Some(&content_box));
    right_col.append(&scroller);

    workspace_split.set_start_child(Some(&sidebar_box));
    workspace_split.set_end_child(Some(&right_col));

    // Helper to rebuild the keyboard map, categorized list, and unused Niri actions sidebar
    let all_niri_actions = Rc::new(list_niri_actions());
    let layout_name = env.active_layout.clone();

    // Auto-detect Niri action vs App/Script as user types
    let known_action_set: Rc<HashSet<String>> = Rc::new(
        all_niri_actions
            .iter()
            .map(|(n, _)| n.clone())
            .collect(),
    );
    cmd_entry.connect_changed({
        let known_action_set = Rc::clone(&known_action_set);
        let mode_lbl = mode_lbl.clone();
        move |entry| {
            let text = entry.text();
            let first = text.split_whitespace().next().unwrap_or("");
            if known_action_set.contains(first) {
                mode_lbl.set_text(tr("mode_niri"));
            } else {
                mode_lbl.set_text(tr("mode_app"));
            }
        }
    });

    let rebuild_ui: Rc<dyn Fn()> = {
        let entries = Rc::clone(&entries);
        let content_box = content_box.clone();
        let sidebar_list = sidebar_list.clone();
        let toast_overlay = toast_overlay.clone();
        let all_niri_actions = Rc::clone(&all_niri_actions);
        let cmd_entry = cmd_entry.clone();
        let prefs_ui = Rc::clone(&prefs);

        Rc::new(move || {
            while let Some(child) = content_box.first_child() {
                content_box.remove(&child);
            }
            while let Some(child) = sidebar_list.first_child() {
                sidebar_list.remove(&child);
            }

            let kb_id = prefs_ui.borrow().kb_layout_id.clone();
            let mouse_id = prefs_ui.borrow().mouse_layout_id.clone();
            let row_widgets: Rc<RefCell<Vec<(usize, GtkBox)>>> = Rc::new(RefCell::new(Vec::new()));

            let on_key_hover: KeyHoverCallback = {
                let row_widgets = Rc::clone(&row_widgets);
                let entries_h = Rc::clone(&entries);
                Rc::new(move |hovered_key| {
                    let entries_guard = entries_h.borrow();
                    for (idx, row_box) in row_widgets.borrow().iter() {
                        let matched = hovered_key.is_some_and(|hk| {
                            entries_guard.get(*idx).is_some_and(|e| {
                                e.hotkey
                                    .split('+')
                                    .any(|tok| normalize_key_token(tok) == hk)
                            })
                        });
                        if matched {
                            row_box.add_css_class("nkt-row-highlight");
                        } else {
                            row_box.remove_css_class("nkt-row-highlight");
                        }
                    }
                })
            };

            let kbd_overview = Rc::new(KeyboardOverview::new(
                &entries.borrow(),
                &layout_name,
                &kb_id,
                &mouse_id,
                on_key_hover,
            ));
            content_box.append(&kbd_overview.root);

            // Populate unused default Niri actions in left sidebar (sorted: Red TO BE SET -> Yellow SHOULD BE SET -> Default)
            let used_actions: HashSet<String> = entries
                .borrow()
                .iter()
                .map(|e| e.action.clone())
                .collect();

            let mut unused: Vec<(&String, &String, ActionPriority)> = all_niri_actions
                .iter()
                .filter(|(name, _)| !used_actions.contains(name))
                .map(|(name, desc)| (name, desc, action_priority(name)))
                .collect();
            unused.sort_by_key(|(name, _, prio)| (*prio, *name));

            for (act_name, act_desc, prio) in unused {
                let btn = Button::new();
                btn.add_css_class("flat");
                let text = match prio {
                    ActionPriority::ToBeSet => format!("[TO BE SET] {act_name}"),
                    ActionPriority::ShouldBeSet => format!("[SHOULD BE SET] {act_name}"),
                    ActionPriority::Optional => act_name.clone(),
                };
                let lbl = Label::new(Some(&text));
                lbl.set_halign(Align::Start);
                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                match prio {
                    ActionPriority::ToBeSet => lbl.add_css_class("nkt-priority-red"),
                    ActionPriority::ShouldBeSet => lbl.add_css_class("nkt-priority-yellow"),
                    ActionPriority::Optional => {}
                }
                btn.set_child(Some(&lbl));
                btn.set_tooltip_text(Some(act_desc));

                let cmd_e = cmd_entry.clone();
                let act_copy = act_name.clone();
                btn.connect_clicked(move |_| {
                    cmd_e.set_text(&act_copy);
                    cmd_e.grab_focus();
                });
                sidebar_list.append(&btn);
            }

            // Populate 5-category list
            for cat in BindCategory::ALL {
                let indices: Vec<usize> = entries
                    .borrow()
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| (e.category == cat).then_some(i))
                    .collect();

                if indices.is_empty() {
                    continue;
                }

                let card = GtkBox::new(Orientation::Vertical, 8);
                card.add_css_class("nkt-card");

                let hdr_row = GtkBox::new(Orientation::Horizontal, 8);
                let cat_lbl = Label::new(Some(cat.title()));
                cat_lbl.add_css_class("nkt-category-title");
                cat_lbl.set_halign(Align::Start);
                cat_lbl.set_hexpand(true);
                hdr_row.append(&cat_lbl);

                if cat == BindCategory::Window {
                    let tip_lbl = Label::new(Some(tr("window_tip")));
                    tip_lbl.add_css_class("nkt-muted");
                    tip_lbl.set_halign(Align::End);
                    hdr_row.append(&tip_lbl);
                }
                card.append(&hdr_row);

                let grid = FlowBox::new();
                grid.set_selection_mode(SelectionMode::None);
                grid.set_homogeneous(true);
                grid.set_min_children_per_line(1);
                grid.set_max_children_per_line(2);
                grid.set_column_spacing(12);
                grid.set_row_spacing(4);

                for idx in indices {
                    let item = entries.borrow()[idx].clone();
                    let row = GtkBox::new(Orientation::Horizontal, 8);
                    row.set_margin_top(2);
                    row.set_margin_bottom(2);

                    let entries_ref = Rc::clone(&entries);
                    let overlay_ref = toast_overlay.clone();
                    let capture = TimewatchCapture::new(&item.hotkey, move |new_hk| {
                        let mut guard = entries_ref.borrow_mut();
                        if let Some(target) = guard.get_mut(idx) {
                            target.hotkey = new_hk;
                            NoopExternalPort.on_event(ToolEvent::BindUpdated(target));
                            if target.is_quit_bind() {
                                overlay_ref.add_toast(Toast::new(
                                    "Heads up: Quit/Close Niri bind updated (confirmation dialog stays active by default).",
                                ));
                            }
                        }
                    });

                    let info_box = GtkBox::new(Orientation::Vertical, 2);
                    info_box.set_hexpand(true);
                    let action_text = if item.args.is_empty() {
                        item.action.clone()
                    } else {
                        format!("{} {}", item.action, item.args.join(" "))
                    };
                    let action_lbl = Label::new(Some(&action_text));
                    action_lbl.set_halign(Align::Start);
                    action_lbl.set_wrap(true);
                    match action_priority(&item.action) {
                        ActionPriority::ToBeSet => action_lbl.add_css_class("nkt-priority-red"),
                        ActionPriority::ShouldBeSet => action_lbl.add_css_class("nkt-priority-yellow"),
                        ActionPriority::Optional => {}
                    }

                    let mut meta_parts = vec![item.eli5_comment()];
                    if item.repeat_false {
                        meta_parts.push("[repeat=false]".into());
                    }
                    if item.allow_inhibiting_false {
                        meta_parts.push("[allow-inhibiting=false]".into());
                    }
                    let meta_lbl = Label::new(Some(&meta_parts.join(" ")));
                    meta_lbl.add_css_class("nkt-muted");
                    meta_lbl.set_halign(Align::Start);
                    meta_lbl.set_wrap(true);

                    info_box.append(&action_lbl);
                    info_box.append(&meta_lbl);

                    row.append(&capture.root);
                    row.append(&info_box);

                    let motion = EventControllerMotion::new();
                    let kbd_enter = Rc::clone(&kbd_overview);
                    let entries_hover = Rc::clone(&entries);
                    motion.connect_enter(move |_, _, _| {
                        if let Some(cur) = entries_hover.borrow().get(idx) {
                            kbd_enter.highlight_hotkey(&cur.hotkey);
                        }
                    });
                    let kbd_leave = Rc::clone(&kbd_overview);
                    motion.connect_leave(move |_| {
                        kbd_leave.clear_highlight();
                    });
                    row.add_controller(motion);

                    row_widgets.borrow_mut().push((idx, row.clone()));
                    grid.insert(&row, -1);
                }

                card.append(&grid);
                content_box.append(&card);
            }

            if entries.borrow().is_empty() {
                let empty = Label::new(Some(
                    "No existing keybinds loaded (no default outbind/inbind added).",
                ));
                empty.add_css_class("nkt-muted");
                content_box.append(&empty);
            }
        })
    };

    rebuild_ui();

    // Handle "+ Add Keybind" (auto-detects Niri action vs App/Script)
    add_btn.connect_clicked({
        let entries = Rc::clone(&entries);
        let new_hotkey = Rc::clone(&new_hotkey);
        let cmd_entry = cmd_entry.clone();
        let known_action_set = Rc::clone(&known_action_set);
        let toast_overlay = toast_overlay.clone();
        let rebuild_ui = Rc::clone(&rebuild_ui);
        move |_| {
            let Some(hk) = new_hotkey.borrow().clone() else {
                toast_overlay.add_toast(Toast::new("Capture a keybind first using the red timewatch button."));
                return;
            };
            let raw_cmd = cmd_entry.text().trim().to_string();
            if raw_cmd.is_empty() {
                toast_overlay.add_toast(Toast::new("Enter an app/script command or Niri action."));
                return;
            }

            let first_tok = raw_cmd.split_whitespace().next().unwrap_or("");
            let (action, args) = if known_action_set.contains(first_tok) {
                let mut parts = raw_cmd.split_whitespace();
                let act = parts.next().unwrap_or("").to_string();
                let a: Vec<String> = parts.map(ToString::to_string).collect();
                (act, a)
            } else if raw_cmd.contains(' ') {
                ("spawn-sh".to_string(), vec![raw_cmd])
            } else {
                ("spawn".to_string(), vec![raw_cmd])
            };

            let entry = KeybindEntry {
                hotkey: hk.clone(),
                category: categorize_action(&action),
                repeat_false: should_default_repeat_false(&hk, &action),
                allow_inhibiting_false: should_default_allow_inhibiting_false(&action, &args),
                action,
                args,
                cooldown_ms: None,
                hotkey_overlay_title: None,
                source_file: PathBuf::from("WIP-KB.kdl"),
                device_tag: None,
            };

            let is_quit = entry.is_quit_bind();
            entries.borrow_mut().push(entry);
            cmd_entry.set_text("");
            *new_hotkey.borrow_mut() = None;
            rebuild_ui();

            toast_overlay.add_toast(Toast::new(&format!("Added keybind {hk}")));
            if is_quit {
                toast_overlay.add_toast(Toast::new(
                    "Heads up: Quit/Close Niri bind added (confirmation dialog stays active by default).",
                ));
            }
        }
    });

    // KEYBIND-GUIDE.md popup window (with external $EDITOR / xdg-open launcher)
    guide_btn.connect_clicked({
        let entries = Rc::clone(&entries);
        let parent_win = window.clone();
        let overlay = toast_overlay.clone();
        let pop = help_popover.clone();
        move |_| {
            pop.popdown();
            show_keybind_guide_popup(&parent_win, &entries.borrow(), &overlay);
        }
    });

    // Backup -> Stage -> niri validate -> Write WIP-KB.kdl + KEYBIND-GUIDE.md
    save_btn.connect_clicked({
        let entries = Rc::clone(&entries);
        let overlay = toast_overlay.clone();
        move |_| {
            let Ok(paths) = NiriPaths::discover() else {
                overlay.add_toast(Toast::new("No ~/.config/niri/config.kdl found."));
                return;
            };
            let (backup_dir, verified_count) = match create_backup(&paths.config_dir) {
                Ok(res) => res,
                Err(e) => {
                    overlay.add_toast(Toast::new(&format!("Backup failed: {e}")));
                    return;
                }
            };
            let Ok(staged) = stage_workspace(&paths.config_dir) else {
                overlay.add_toast(Toast::new("Staging in /tmp failed."));
                return;
            };
            let wip_staged = staged.staging_dir.join("WIP-KB.kdl");
            if let Err(e) = std::fs::write(&wip_staged, render_keybinds_kdl(&entries.borrow())) {
                overlay.add_toast(Toast::new(&format!("Failed writing staged WIP-KB.kdl: {e}")));
                return;
            }
            match validate_config(&staged.niri_copy_kdl).and_then(|()| validate_config(&wip_staged)) {
                Ok(()) => {
                    NoopExternalPort.on_event(ToolEvent::ConfigValidated);
                    match write_wip_outputs(&paths.config_dir, &entries.borrow()) {
                        Ok(()) => overlay.add_toast(Toast::new(&format!(
                            "Validated! Verified {verified_count} backup files in {} & wrote WIP-KB.kdl + KEYBIND-GUIDE.md.",
                            backup_dir.display()
                        ))),
                        Err(e) => overlay.add_toast(Toast::new(&format!("Write failed: {e}"))),
                    }
                }
                Err(e) => {
                    overlay.add_toast(Toast::new(&format!(
                        "niri validate failed — original config untouched: {e}"
                    )));
                }
            }
        }
    });

    root_box.append(&workspace_split);

    toast_overlay.set_child(Some(&root_box));
    window.set_content(Some(&toast_overlay));
    window.present();

    let registry = LayoutRegistry::load();

    let form_hdr = Label::new(Some("Keyboard Layout"));
    form_hdr.add_css_class("nkt-muted");
    form_hdr.set_halign(Align::Start);
    form_hdr.set_margin_top(6);
    help_box.append(&form_hdr);

    for kb in &registry.keyboards {
        let f_btn = Button::with_label(&kb.label);
        f_btn.add_css_class("flat");
        let pop = help_popover.clone();
        let prefs_ref = Rc::clone(&prefs);
        let rebuild_ref = Rc::clone(&rebuild_ui);
        let kb_id = kb.id.clone();
        f_btn.connect_clicked(move |_| {
            prefs_ref.borrow_mut().kb_layout_id = kb_id.clone();
            save_prefs(&prefs_ref.borrow());
            pop.popdown();
            rebuild_ref();
        });
        help_box.append(&f_btn);
    }

    let mouse_hdr = Label::new(Some("Mouse Button Tier"));
    mouse_hdr.add_css_class("nkt-muted");
    mouse_hdr.set_halign(Align::Start);
    mouse_hdr.set_margin_top(6);
    help_box.append(&mouse_hdr);

    for m in &registry.mice {
        let m_btn = Button::with_label(&m.label);
        m_btn.add_css_class("flat");
        let pop = help_popover.clone();
        let prefs_ref = Rc::clone(&prefs);
        let rebuild_ref = Rc::clone(&rebuild_ui);
        let m_id = m.id.clone();
        m_btn.connect_clicked(move |_| {
            prefs_ref.borrow_mut().mouse_layout_id = m_id.clone();
            save_prefs(&prefs_ref.borrow());
            pop.popdown();
            rebuild_ref();
        });
        help_box.append(&m_btn);
    }

    detect_layout_btn.connect_clicked({
        let win = window.clone();
        let pop = help_popover.clone();
        let prefs_ref = Rc::clone(&prefs);
        let rebuild_ref = Rc::clone(&rebuild_ui);
        move |_| {
            pop.popdown();
            show_layout_probe_dialog(&win, &prefs_ref, Rc::clone(&rebuild_ref));
        }
    });

    add_layout_json_btn.connect_clicked({
        let win = window.clone();
        let pop = help_popover.clone();
        let prefs_ref = Rc::clone(&prefs);
        let rebuild_ref = Rc::clone(&rebuild_ui);
        let overlay = toast_overlay.clone();
        move |_| {
            pop.popdown();
            let picker = FileDialog::builder()
                .title("Select VIA / QMK / nirikeyboardtool layout.json")
                .build();
            let prefs_c = Rc::clone(&prefs_ref);
            let rebuild_c = Rc::clone(&rebuild_ref);
            let overlay_c = overlay.clone();
            picker.open(Some(&win), None::<&gtk4::gio::Cancellable>, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        match import_layout_json(&path) {
                            Ok(Some(new_id)) => {
                                prefs_c.borrow_mut().kb_layout_id = new_id.clone();
                                save_prefs(&prefs_c.borrow());
                                rebuild_c();
                                overlay_c.add_toast(Toast::new(&format!("Loaded layout: {new_id}")));
                            }
                            Ok(None) => overlay_c.add_toast(Toast::new(
                                "File copied, but no valid VIA/QMK/niri layout found inside.",
                            )),
                            Err(e) => overlay_c.add_toast(Toast::new(&format!("Import failed: {e}"))),
                        }
                    }
                }
            });
        }
    });

    // Uninstall nirikeyboardtool from Help menu
    uninstall_btn.connect_clicked({
        let win = window.clone();
        let app_c = app.clone();
        let pop = help_popover.clone();
        move |_| {
            pop.popdown();
            show_uninstall_dialog(&win, &app_c);
        }
    });

    // Re-open First-Prompt Info from Help menu
    first_prompt_btn.connect_clicked({
        let win = window.clone();
        let app_c = app.clone();
        let overlay = toast_overlay.clone();
        let pop = help_popover.clone();
        let prefs_ref = Rc::clone(&prefs);
        move |_| {
            pop.popdown();
            show_startup_backup_dialog(&win, &app_c, &overlay, &prefs_ref);
        }
    });

    // Launch onboarding & verified backup popup before editing (unless skipped)
    if !prefs.borrow().skip_startup_prompt {
        show_startup_backup_dialog(&window, app, &toast_overlay, &prefs);
    }
}

fn show_startup_backup_dialog(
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
             • Edit existing keybinds with the timewatch capture\n\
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
                    Err(e) => {
                        overlay_ref.add_toast(Toast::new(&format!("Backup failed: {e}")));
                    }
                }
            }
            "custom" => {
                let picker = FileDialog::builder()
                    .title("Choose Backup Folder")
                    .build();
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
                                    Ok(count) => {
                                        overlay_c.add_toast(Toast::new(&format!(
                                            "Custom backup verified (100% diff match across {count} files): {}",
                                            path.display()
                                        )));
                                    }
                                    Err(e) => {
                                        overlay_c.add_toast(Toast::new(&format!(
                                            "Custom backup failed: {e}"
                                        )));
                                    }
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

fn show_keybind_guide_popup(
    parent: &ApplicationWindow,
    entries: &[KeybindEntry],
    overlay: &ToastOverlay,
) {
    let md_text = render_comment_result_md(entries);
    let tmp_guide = std::env::temp_dir().join(format!("nirikeyboardtool-{}-KEYBIND-GUIDE.md", std::process::id()));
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
        // Prefer xdg-open (respects xdg-mime default markdown/text app), fallback to $EDITOR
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

fn url_encode_simple(s: &str) -> String {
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

fn show_uninstall_dialog(window: &ApplicationWindow, app: &Application) {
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
