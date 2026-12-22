use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use adw::{Application, ApplicationWindow, HeaderBar, Toast, ToastOverlay};
use gtk4::{
    Align, Box as GtkBox, Button, Entry, EventControllerMotion, FileDialog, FlowBox, Label,
    ListBox, MenuButton, Orientation, Paned, Popover, ScrolledWindow, SelectionMode, ToggleButton,
    UriLauncher,
};

use crate::core::discovery::{create_backup, NiriPaths};
use crate::core::ext_port::{ExternalToolPort, NoopExternalPort, ToolEvent};
use crate::core::include_graph::stage_workspace;
use crate::core::layouts::{import_layout_json, LayoutRegistry};
use crate::core::organizer::{
    action_priority, categorize_action, extract_keybinds, render_keybinds_kdl,
    should_default_allow_inhibiting_false, should_default_repeat_false, write_wip_outputs,
    ActionPriority, BindCategory, KeybindEntry,
};
use crate::core::validator::validate_config;
use crate::env::probe::{
    discover_desktop_apps, list_niri_actions, lookup_cached_device, probe_environment,
};
use crate::i18n::tr;
use crate::ui::dialogs::{
    show_keybind_guide_popup, show_startup_backup_dialog, show_uninstall_dialog, url_encode_simple,
};
use crate::ui::keyboard_view::{normalize_key_token, KeyHoverCallback, KeyboardOverview};
use crate::ui::layout_probe::show_layout_probe_dialog;
use crate::ui::theme::{apply_theme, load_prefs, save_prefs, ThemePreset};
use crate::ui::timewatch_capture::TimewatchCapture;

const GH_REPO_URL: &str = "https://github.com/Groupiely/nirikeyboardtool";
const GH_NEW_ISSUE_BASE: &str = "https://github.com/Groupiely/nirikeyboardtool/issues/new";

pub fn build_ui(app: &Application) {
    let env = probe_environment();
    let entries: Rc<RefCell<Vec<KeybindEntry>>> = Rc::new(RefCell::new(Vec::new()));
    let initial_status = match NiriPaths::discover() {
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

    // Header bar
    let header = HeaderBar::new();
    let unused_toggle = ToggleButton::with_label(tr("unused_actions"));
    unused_toggle.set_active(false);

    let report_popover = Popover::new();
    let report_box = GtkBox::new(Orientation::Vertical, 4);
    let r_bug_btn = flat_btn("Report Bug");
    let r_kb_btn = flat_btn("Report Wrong KB Layout");
    let r_mouse_btn = flat_btn("Report Wrong Mouse Layout");
    report_box.append(&r_bug_btn);
    report_box.append(&r_kb_btn);
    report_box.append(&r_mouse_btn);
    report_popover.set_child(Some(&report_box));
    let report_btn = MenuButton::builder()
        .label(tr("report"))
        .popover(&report_popover)
        .build();

    let vp_str = env
        .hardware_vid_pid
        .clone()
        .unwrap_or_else(|| "unknown".into());
    let hw_str = env
        .hardware_name
        .clone()
        .unwrap_or_else(|| "unknown".into());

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
        let (vp, hw) = (vp_str.clone(), hw_str.clone());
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
        move |_| {
            pop.popdown();
            let m_id = prefs_r.borrow().mouse_layout_id.clone();
            let url = format!(
                "{GH_NEW_ISSUE_BASE}?template=mouse_layout.yml&labels=mouse-layout&mouse_id={}&model={}",
                url_encode_simple(&format!("{m_id} / {vp_str}")),
                url_encode_simple(&hw_str)
            );
            UriLauncher::new(&url).launch(Some(&win), None::<&gtk4::gio::Cancellable>, |_| {});
        }
    });

    let help_popover = Popover::new();
    let help_box = GtkBox::new(Orientation::Vertical, 4);
    let guide_btn = flat_btn("Keybind Guide (KEYBIND-GUIDE.md)");
    let first_prompt_btn = flat_btn("First-Prompt Info (Backup Wizard)");
    let detect_layout_btn = flat_btn("Detect Layout (3-Key Probe)");
    let add_layout_json_btn = flat_btn("Add layout.json (VIA/QMK)...");
    let uninstall_btn = flat_btn("Uninstall nirikeyboardtool...");
    let gh_repo_btn = flat_btn("GitHub Repository");
    help_box.append(&guide_btn);
    help_box.append(&first_prompt_btn);
    help_box.append(&detect_layout_btn);
    help_box.append(&add_layout_json_btn);
    help_box.append(&uninstall_btn);
    help_box.append(&gh_repo_btn);

    let theme_hdr = section_hdr("Theme");
    help_box.append(&theme_hdr);
    for preset in ThemePreset::ALL {
        let t_btn = flat_btn(preset.label());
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
    let save_btn = Button::with_label(tr("backup_validate"));
    save_btn.add_css_class("suggested-action");

    header.pack_start(&unused_toggle);
    header.pack_start(&report_btn);
    header.pack_end(&save_btn);
    header.pack_end(&help_btn);
    root_box.append(&header);

    // Status strip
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

    // Resizable split: Left sidebar (hidden by default) + Right editor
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
        move |btn| sidebar_box.set_visible(btn.is_active())
    });

    let sidebar_title = Label::new(Some("Unused Niri Actions"));
    sidebar_title.add_css_class("nkt-category-title");
    sidebar_title.set_halign(Align::Start);
    sidebar_box.append(&sidebar_title);

    let sidebar_scroll = ScrolledWindow::new();
    sidebar_scroll.set_vexpand(true);
    let sidebar_list = ListBox::new();
    sidebar_list.set_selection_mode(SelectionMode::None);
    sidebar_scroll.set_child(Some(&sidebar_list));
    sidebar_box.append(&sidebar_scroll);

    // Right column: "+ Add Keybind" bar + Keyboard/Mouse Map + 5-Category FlowBox
    let right_col = GtkBox::new(Orientation::Vertical, 10);
    right_col.set_hexpand(true);
    right_col.set_vexpand(true);

    let add_card = GtkBox::new(Orientation::Horizontal, 8);
    add_card.add_css_class("nkt-card");
    let new_hotkey: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let add_capture = TimewatchCapture::new(tr("click_to_bind"), {
        let new_hotkey = Rc::clone(&new_hotkey);
        move |hk| *new_hotkey.borrow_mut() = Some(hk)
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
                let btn = flat_btn(&app_item.name);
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
    app_search.connect_changed(move |entry| populate_apps(&entry.text()));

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

    let all_niri_actions = Rc::new(list_niri_actions());
    let known_action_set: Rc<HashSet<String>> =
        Rc::new(all_niri_actions.iter().map(|(n, _)| n.clone()).collect());
    cmd_entry.connect_changed({
        let known_action_set = Rc::clone(&known_action_set);
        let mode_lbl = mode_lbl.clone();
        move |entry| {
            let text = entry.text();
            let first = text.split_whitespace().next().unwrap_or("");
            mode_lbl.set_text(if known_action_set.contains(first) {
                tr("mode_niri")
            } else {
                tr("mode_app")
            });
        }
    });

    let layout_name = env.active_layout.clone();
    type RebuildSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let rebuild_slot: RebuildSlot = Rc::new(RefCell::new(None));
    let rebuild_ui: Rc<dyn Fn()> = {
        let entries = Rc::clone(&entries);
        let content_box = content_box.clone();
        let sidebar_list = sidebar_list.clone();
        let toast_overlay = toast_overlay.clone();
        let all_niri_actions = Rc::clone(&all_niri_actions);
        let cmd_entry = cmd_entry.clone();
        let prefs_ui = Rc::clone(&prefs);
        let rebuild_slot_ref = Rc::clone(&rebuild_slot);

        Rc::new(move || {
            while let Some(child) = content_box.first_child() {
                content_box.remove(&child);
            }
            while let Some(child) = sidebar_list.first_child() {
                sidebar_list.remove(&child);
            }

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

            let kb_id = prefs_ui.borrow().kb_layout_id.clone();
            let mouse_id = prefs_ui.borrow().mouse_layout_id.clone();
            let kbd_overview = Rc::new(KeyboardOverview::new(
                &entries.borrow(),
                &layout_name,
                &kb_id,
                &mouse_id,
                on_key_hover,
            ));
            content_box.append(&kbd_overview.root);

            // Unused actions sidebar
            let used_actions: HashSet<String> =
                entries.borrow().iter().map(|e| e.action.clone()).collect();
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

            // 5-Category FlowBox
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

                    let del_btn = Button::with_label("×");
                    del_btn.add_css_class("flat");
                    del_btn.set_tooltip_text(Some("Remove keybind"));
                    del_btn.set_valign(Align::Center);
                    let entries_del = Rc::clone(&entries);
                    let slot_del = Rc::clone(&rebuild_slot_ref);
                    del_btn.connect_clicked(move |_| {
                        if idx < entries_del.borrow().len() {
                            entries_del.borrow_mut().remove(idx);
                            if let Some(ref f) = *slot_del.borrow() {
                                f();
                            }
                        }
                    });

                    row.append(&capture.root);
                    row.append(&info_box);
                    row.append(&del_btn);

                    let motion = EventControllerMotion::new();
                    let kbd_enter = Rc::clone(&kbd_overview);
                    let entries_hover = Rc::clone(&entries);
                    motion.connect_enter(move |_, _, _| {
                        if let Some(cur) = entries_hover.borrow().get(idx) {
                            kbd_enter.highlight_hotkey(&cur.hotkey);
                        }
                    });
                    let kbd_leave = Rc::clone(&kbd_overview);
                    motion.connect_leave(move |_| kbd_leave.clear_highlight());
                    row.add_controller(motion);

                    row_widgets.borrow_mut().push((idx, row.clone()));
                    grid.insert(&row, -1);
                }
                card.append(&grid);
                content_box.append(&card);
            }
        })
    };

    *rebuild_slot.borrow_mut() = Some(Rc::clone(&rebuild_ui));
    rebuild_ui();

    // "+ Add Keybind"
    add_btn.connect_clicked({
        let entries = Rc::clone(&entries);
        let new_hotkey = Rc::clone(&new_hotkey);
        let cmd_entry = cmd_entry.clone();
        let known_action_set = Rc::clone(&known_action_set);
        let toast_overlay = toast_overlay.clone();
        let rebuild_ui = Rc::clone(&rebuild_ui);
        move |_| {
            let Some(hk) = new_hotkey.borrow().clone() else {
                toast_overlay.add_toast(Toast::new("Capture a keybind first."));
                return;
            };
            let raw_cmd = cmd_entry.text().trim().to_string();
            if raw_cmd.is_empty() {
                toast_overlay.add_toast(Toast::new("Enter an app/script or Niri action."));
                return;
            }
            let first_tok = raw_cmd.split_whitespace().next().unwrap_or("");
            let (action, args) = if known_action_set.contains(first_tok) {
                let mut parts = raw_cmd.split_whitespace();
                let act = parts.next().unwrap_or("").to_string();
                (act, parts.map(ToString::to_string).collect())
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

    // Help menu actions
    let registry = LayoutRegistry::load();
    help_box.append(&section_hdr("Keyboard Layout"));
    for kb in &registry.keyboards {
        let b = flat_btn(&kb.label);
        let (pop, prefs_r, rebuild_r, id) = (
            help_popover.clone(),
            Rc::clone(&prefs),
            Rc::clone(&rebuild_ui),
            kb.id.clone(),
        );
        b.connect_clicked(move |_| {
            prefs_r.borrow_mut().kb_layout_id = id.clone();
            save_prefs(&prefs_r.borrow());
            pop.popdown();
            rebuild_r();
        });
        help_box.append(&b);
    }
    help_box.append(&section_hdr("Mouse Button Tier"));
    for m in &registry.mice {
        let b = flat_btn(&m.label);
        let (pop, prefs_r, rebuild_r, id) = (
            help_popover.clone(),
            Rc::clone(&prefs),
            Rc::clone(&rebuild_ui),
            m.id.clone(),
        );
        b.connect_clicked(move |_| {
            prefs_r.borrow_mut().mouse_layout_id = id.clone();
            save_prefs(&prefs_r.borrow());
            pop.popdown();
            rebuild_r();
        });
        help_box.append(&b);
    }

    gh_repo_btn.connect_clicked({
        let (win, pop) = (window.clone(), help_popover.clone());
        move |_| {
            pop.popdown();
            UriLauncher::new(GH_REPO_URL).launch(Some(&win), None::<&gtk4::gio::Cancellable>, |_| {});
        }
    });
    guide_btn.connect_clicked({
        let (entries, win, overlay, pop) = (
            Rc::clone(&entries),
            window.clone(),
            toast_overlay.clone(),
            help_popover.clone(),
        );
        move |_| {
            pop.popdown();
            show_keybind_guide_popup(&win, &entries.borrow(), &overlay);
        }
    });
    detect_layout_btn.connect_clicked({
        let (win, pop, prefs_r, rebuild_r) = (
            window.clone(),
            help_popover.clone(),
            Rc::clone(&prefs),
            Rc::clone(&rebuild_ui),
        );
        move |_| {
            pop.popdown();
            show_layout_probe_dialog(&win, &prefs_r, Rc::clone(&rebuild_r));
        }
    });
    add_layout_json_btn.connect_clicked({
        let (win, pop, prefs_r, rebuild_r, overlay) = (
            window.clone(),
            help_popover.clone(),
            Rc::clone(&prefs),
            Rc::clone(&rebuild_ui),
            toast_overlay.clone(),
        );
        move |_| {
            pop.popdown();
            let picker = FileDialog::builder()
                .title("Select VIA / QMK / nirikeyboardtool layout.json")
                .build();
            let (prefs_c, rebuild_c, overlay_c) =
                (Rc::clone(&prefs_r), Rc::clone(&rebuild_r), overlay.clone());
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
                            Ok(None) => overlay_c.add_toast(Toast::new("No valid layout found.")),
                            Err(e) => overlay_c.add_toast(Toast::new(&format!("Import failed: {e}"))),
                        }
                    }
                }
            });
        }
    });
    uninstall_btn.connect_clicked({
        let (win, app_c, pop) = (window.clone(), app.clone(), help_popover.clone());
        move |_| {
            pop.popdown();
            show_uninstall_dialog(&win, &app_c);
        }
    });
    first_prompt_btn.connect_clicked({
        let (win, app_c, overlay, pop, prefs_r) = (
            window.clone(),
            app.clone(),
            toast_overlay.clone(),
            help_popover.clone(),
            Rc::clone(&prefs),
        );
        move |_| {
            pop.popdown();
            show_startup_backup_dialog(&win, &app_c, &overlay, &prefs_r);
        }
    });

    save_btn.connect_clicked({
        let (entries, overlay) = (Rc::clone(&entries), toast_overlay.clone());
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
            match validate_config(&staged.niri_copy_kdl).and_then(|()| validate_config(&wip_staged))
            {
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
                Err(e) => overlay.add_toast(Toast::new(&format!(
                    "niri validate failed — original config untouched: {e}"
                ))),
            }
        }
    });

    root_box.append(&workspace_split);
    toast_overlay.set_child(Some(&root_box));
    window.set_content(Some(&toast_overlay));
    window.present();

    if !prefs.borrow().skip_startup_prompt {
        show_startup_backup_dialog(&window, app, &toast_overlay, &prefs);
    }
}

fn flat_btn(label: &str) -> Button {
    let b = Button::with_label(label);
    b.add_css_class("flat");
    b
}

fn section_hdr(title: &str) -> Label {
    let l = Label::new(Some(title));
    l.add_css_class("nkt-muted");
    l.set_halign(Align::Start);
    l.set_margin_top(6);
    l
}
