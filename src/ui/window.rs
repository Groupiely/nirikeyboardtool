use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use adw::{Application, ApplicationWindow, HeaderBar, Toast, ToastOverlay};
use gtk4::{
    Align, Box as GtkBox, Button, Entry, EventControllerKey, EventControllerMotion, FileDialog,
    FlowBox, Label, ListBox, MenuButton, Orientation, Paned, Popover, Revealer,
    RevealerTransitionType, ScrolledWindow, SelectionMode, ToggleButton, UriLauncher,
    Window as GtkWindow,
};

use crate::core::discovery::{ensure_baseline_backup, NiriPaths};
use crate::core::include_graph::stage_workspace;
use crate::core::layouts::{import_layout_json, LayoutRegistry};
use crate::core::organizer::{
    action_priority, apply_niri_changes, categorize_action, extract_keybinds, render_keybinds_kdl,
    should_default_allow_inhibiting_false, should_default_repeat_false, unified_diff_lines,
    write_wip_outputs, ActionPriority, BindCategory, KeybindEntry,
};
use crate::core::validate_config;
use crate::env::{discover_desktop_apps, list_niri_actions, lookup_cached_device, probe_environment};
use crate::i18n::tr;
use crate::ui::dialogs::{
    show_keybind_guide_popup, show_startup_backup_dialog, show_uninstall_dialog, url_encode_simple,
};
use crate::ui::keyboard_view::{normalize_key_token, KeyClickCallback, KeyHoverCallback, KeyboardOverview};
use crate::ui::layout_probe::show_layout_probe_dialog;
use crate::ui::theme::{apply_theme, load_prefs, save_prefs, ThemePreset, UserPrefs};
use crate::ui::timewatch_capture::TimewatchCapture;
use crate::ui::{
    append_all, clear_children, flat_btn, hbox, left_lbl, muted_lbl, popover_menu, section_hdr,
    vbox,
};

const GH_REPO_URL: &str = "https://github.com/Groupiely/nirikeyboardtool";
const GH_NEW_ISSUE_BASE: &str = "https://github.com/Groupiely/nirikeyboardtool/issues/new";

type RebuildSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
type ActiveKbdSlot = Rc<RefCell<Option<(Rc<KeyboardOverview>, KeyHoverCallback)>>>;

pub fn build_ui(app: &Application) {
    let env = probe_environment();
    let entries: Rc<RefCell<Vec<KeybindEntry>>> = Rc::new(RefCell::new(Vec::new()));
    let initial_status = match NiriPaths::discover() {
        Ok(paths) => match stage_workspace(&paths.config_dir).and_then(|s| extract_keybinds(&s.files)) {
            Ok(loaded) => {
                *entries.borrow_mut() = loaded;
                format!("Loaded {} binds from {}", entries.borrow().len(), paths.main_config.display())
            }
            Err(e) => format!("Config scan error: {e}"),
        },
        Err(e) => format!("No Niri config found yet ({e})"),
    };

    let (loaded_prefs, prefs_existed) = load_prefs();
    let prefs = Rc::new(RefCell::new(loaded_prefs));
    if !prefs_existed {
        if let Some(cached) = env.hardware_vid_pid.as_deref().and_then(lookup_cached_device) {
            let mut p = prefs.borrow_mut();
            p.kb_layout_id = cached.kb_layout_id;
            p.mouse_layout_id = cached.mouse_layout_id;
        }
    }
    let registry = Rc::new(RefCell::new(LayoutRegistry::load()));

    let toast_overlay = ToastOverlay::new();
    let window = ApplicationWindow::builder()
        .application(app)
        .title("Niri Keybind Tool")
        .default_width(1100)
        .default_height(720)
        .build();
    window.add_css_class("nkt-window");

    let root_box = vbox(10);
    root_box.set_margin_top(8);
    root_box.set_margin_bottom(12);
    root_box.set_margin_start(12);
    root_box.set_margin_end(12);

    let header = HeaderBar::new();
    let unused_toggle = ToggleButton::with_label(tr("unused_actions"));
    let report_btn = build_report_menu(
        &window, &prefs,
        env.hardware_vid_pid.as_deref().unwrap_or("unknown"),
        env.hardware_name.as_deref().unwrap_or("unknown"),
    );
    let save_btn = Button::with_label(tr("backup_validate"));
    save_btn.add_css_class("suggested-action");

    let hw_part = match (&env.hardware_name, &env.hardware_vid_pid) {
        (Some(h), Some(vp)) => format!(" | Device: {h} ({vp})"),
        (Some(h), None) => format!(" | Device: {h}"),
        _ => String::new(),
    };
    let env_label = muted_lbl(&format!(
        "Layout: {}{} | Sensor Guess: {} | Outputs: {} | Layers: {} | {}",
        env.active_layout, hw_part, env.estimated_form_factor, env.output_count, env.layer_count, initial_status
    ));
    env_label.set_wrap(true);

    let workspace_split = Paned::new(Orientation::Horizontal);
    workspace_split.set_vexpand(true);
    workspace_split.set_wide_handle(true);
    workspace_split.set_resize_start_child(false);
    workspace_split.set_shrink_start_child(false);
    workspace_split.set_position(260);

    let sidebar_box = vbox(8);
    sidebar_box.add_css_class("nkt-sidebar");
    sidebar_box.set_visible(false);
    unused_toggle.connect_toggled({ let sb = sidebar_box.clone(); move |b| sb.set_visible(b.is_active()) });
    let sidebar_title = left_lbl("Unused Niri Actions");
    sidebar_title.add_css_class("nkt-category-title");
    let sidebar_scroll = ScrolledWindow::new();
    sidebar_scroll.set_vexpand(true);
    let sidebar_list = ListBox::new();
    sidebar_list.set_selection_mode(SelectionMode::None);
    sidebar_scroll.set_child(Some(&sidebar_list));
    append_all(&sidebar_box, &[sidebar_title.upcast_ref(), sidebar_scroll.upcast_ref()]);

    let right_col = vbox(10);
    right_col.set_hexpand(true);
    right_col.set_vexpand(true);

    let add_card = hbox(8);
    add_card.add_css_class("nkt-card");
    let new_hotkey: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let add_capture = TimewatchCapture::new(tr("click_to_bind"), {
        let nh = Rc::clone(&new_hotkey);
        move |hk| *nh.borrow_mut() = Some(hk)
    });
    let cmd_entry = Entry::new();
    cmd_entry.set_placeholder_text(Some("Type app/script or Niri action (auto-detected)..."));
    cmd_entry.set_hexpand(true);
    let mode_lbl = muted_lbl(tr("mode_app"));
    let choose_app_btn = build_app_picker(&cmd_entry);
    let add_btn = Button::with_label(tr("add_keybind"));
    add_btn.add_css_class("suggested-action");
    append_all(&add_card, &[
        add_capture.root.upcast_ref(), cmd_entry.upcast_ref(), choose_app_btn.upcast_ref(),
        mode_lbl.upcast_ref(), add_btn.upcast_ref(),
    ]);

    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    let content_box = vbox(4);
    scroller.set_child(Some(&content_box));
    append_all(&right_col, &[add_card.upcast_ref(), scroller.upcast_ref()]);
    workspace_split.set_start_child(Some(&sidebar_box));
    workspace_split.set_end_child(Some(&right_col));

    let all_niri_actions = Rc::new(list_niri_actions());
    let known_actions: Rc<HashSet<String>> = Rc::new(all_niri_actions.iter().map(|(n, _)| n.clone()).collect());
    cmd_entry.connect_changed({
        let (known, ml) = (Rc::clone(&known_actions), mode_lbl.clone());
        move |e| {
            let first = e.text().split_whitespace().next().unwrap_or("").to_string();
            ml.set_text(if known.contains(&first) { tr("mode_niri") } else { tr("mode_app") });
        }
    });

    let layout_name = env.active_layout.clone();
    let collapsed_cats: Rc<RefCell<HashSet<BindCategory>>> = Rc::new(RefCell::new(HashSet::new()));
    let active_kbd: ActiveKbdSlot = Rc::new(RefCell::new(None));
    let rebuild_slot: RebuildSlot = Rc::new(RefCell::new(None));
    let rebuild_ui: Rc<dyn Fn()> = {
        let (entries, content_box, sidebar_list, toast_overlay, registry) = (
            Rc::clone(&entries), content_box.clone(), sidebar_list.clone(), toast_overlay.clone(), Rc::clone(&registry),
        );
    let (all_actions, cmd_e, prefs_ui, slot, collapsed, ak, window) = (
            Rc::clone(&all_niri_actions), cmd_entry.clone(), Rc::clone(&prefs), Rc::clone(&rebuild_slot),
            Rc::clone(&collapsed_cats), Rc::clone(&active_kbd), window.clone(),
        );
        Rc::new(move || {
            clear_children(&content_box);
            clear_children(&sidebar_list);

            let row_widgets: Rc<RefCell<Vec<(usize, GtkBox)>>> = Rc::new(RefCell::new(Vec::new()));
            let cat_headers: Rc<RefCell<Vec<(BindCategory, GtkBox)>>> = Rc::new(RefCell::new(Vec::new()));
            let on_hover: KeyHoverCallback = {
                let (rw, ch, eh) = (Rc::clone(&row_widgets), Rc::clone(&cat_headers), Rc::clone(&entries));
                Rc::new(move |hk| {
                    let g = eh.borrow();
                    let mut matched_cats = HashSet::new();
                    for (idx, rb) in rw.borrow().iter() {
                        let matched = hk.is_some_and(|k| g.get(*idx).is_some_and(|e| e.hotkey.split('+').any(|t| normalize_key_token(t) == k)));
                        if matched {
                            rb.add_css_class("nkt-row-highlight");
                            if let Some(e) = g.get(*idx) { matched_cats.insert(e.category); }
                        } else {
                            rb.remove_css_class("nkt-row-highlight");
                        }
                    }
                    for (cat, hb) in ch.borrow().iter() {
                        if matched_cats.contains(cat) { hb.add_css_class("nkt-row-highlight"); } else { hb.remove_css_class("nkt-row-highlight"); }
                    }
                })
            };

            let on_key_click: KeyClickCallback = {
                let (ec, ov, sl, ce, win_c) = (
                    Rc::clone(&entries), toast_overlay.clone(), Rc::clone(&slot), cmd_e.clone(), window.clone(),
                );
                Rc::new(move |key_id, cap| {
                    let norm = normalize_key_token(key_id);
                    let matches: Vec<(usize, String, String)> = ec
                        .borrow()
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| e.hotkey.split('+').any(|t| normalize_key_token(t) == norm))
                        .map(|(i, e)| (i, e.hotkey.clone(), e.action.clone()))
                        .collect();

                    let pop = Popover::new();
                    pop.set_parent(cap);
                    let box_v = vbox(6);
                    box_v.set_margin_top(8);
                    box_v.set_margin_bottom(8);
                    box_v.set_margin_start(10);
                    box_v.set_margin_end(10);

                    if matches.is_empty() {
                        box_v.append(&muted_lbl(&format!("No shortcut uses '{key_id}'")));
                        let add_b = flat_btn("+ Add new shortcut...");
                        let (p, c) = (pop.clone(), ce.clone());
                        add_b.connect_clicked(move |_| { p.popdown(); c.grab_focus(); });
                        box_v.append(&add_b);
                    } else {
                        box_v.append(&section_hdr(&format!("Shortcuts on '{key_id}'")));
                        for (idx, hk, action) in matches {
                            let row = hbox(8);
                            let lbl = left_lbl(&format!("{hk}  →  {action}"));
                            lbl.set_hexpand(true);
                            let edit_b = Button::with_label("Change...");
                            edit_b.add_css_class("suggested-action");
                            let (p, e_ref, ov_c, sl_c, w_c) = (
                                pop.clone(), Rc::clone(&ec), ov.clone(), Rc::clone(&sl), win_c.clone(),
                            );
                            edit_b.connect_clicked(move |_| {
                                p.popdown();
                                show_quick_rebind_dialog(&w_c, idx, &e_ref, &ov_c, &sl_c);
                            });
                            append_all(&row, &[lbl.upcast_ref(), edit_b.upcast_ref()]);
                            box_v.append(&row);
                        }
                    }
                    pop.set_child(Some(&box_v));
                    pop.connect_closed(|p| p.unparent());
                    pop.popup();
                })
            };

            let (kb_id, m_id) = (prefs_ui.borrow().kb_layout_id.clone(), prefs_ui.borrow().mouse_layout_id.clone());
            let kbd_overview = Rc::new(KeyboardOverview::new(&registry.borrow(), &entries.borrow(), &layout_name, &kb_id, &m_id, Rc::clone(&on_hover), on_key_click));
            *ak.borrow_mut() = Some((Rc::clone(&kbd_overview), on_hover));
            content_box.append(&kbd_overview.root);
            populate_unused_sidebar(&sidebar_list, &entries.borrow(), &all_actions, &cmd_e);

            for cat in BindCategory::ALL {
                let indices: Vec<usize> = entries.borrow().iter().enumerate().filter_map(|(i, e)| (e.category == cat).then_some(i)).collect();
                if indices.is_empty() { continue; }
                let count = indices.len();
                let is_collapsed = collapsed.borrow().contains(&cat);

                let card = vbox(4);
                card.add_css_class("nkt-section");
                if !is_collapsed { card.add_css_class("expanded"); }
                let hdr_row = hbox(8);
                let cat_lbl = left_lbl(&format!("{} {} ({count})", if is_collapsed { "▸" } else { "▾" }, cat.title()));
                cat_lbl.add_css_class("nkt-category-title");
                cat_lbl.set_hexpand(true);
                let toggle_btn = Button::new();
                toggle_btn.add_css_class("flat");
                toggle_btn.set_hexpand(true);
                toggle_btn.set_child(Some(&cat_lbl));
                toggle_btn.set_tooltip_text(Some("Click to collapse or expand category"));
                hdr_row.append(&toggle_btn);
                if cat == BindCategory::Window {
                    let tip = muted_lbl(tr("window_tip"));
                    tip.set_halign(Align::End);
                    hdr_row.append(&tip);
                }
                cat_headers.borrow_mut().push((cat, hdr_row.clone()));
                card.append(&hdr_row);

                let grid = FlowBox::new();
                grid.set_selection_mode(SelectionMode::None);
                grid.set_homogeneous(true);
                grid.set_min_children_per_line(1);
                grid.set_max_children_per_line(2);
                grid.set_column_spacing(10);
                grid.set_row_spacing(2);
                grid.set_valign(Align::Start);
                for idx in indices {
                    let row = build_bind_row(idx, &entries, &toast_overlay, &kbd_overview, &slot);
                    row_widgets.borrow_mut().push((idx, row.clone()));
                    grid.insert(&row, -1);
                }

                let revealer = Revealer::new();
                revealer.set_transition_type(RevealerTransitionType::SlideDown);
                revealer.set_transition_duration(120);
                revealer.set_child(Some(&grid));
                revealer.set_reveal_child(!is_collapsed);
                toggle_btn.connect_clicked({
                    let (col, rev, lbl, sec) = (Rc::clone(&collapsed), revealer.clone(), cat_lbl.clone(), card.clone());
                    move |_| {
                        let now_collapsed = {
                            let mut set = col.borrow_mut();
                            if !set.remove(&cat) { set.insert(cat); true } else { false }
                        };
                        rev.set_reveal_child(!now_collapsed);
                        if now_collapsed { sec.remove_css_class("expanded"); } else { sec.add_css_class("expanded"); }
                        lbl.set_text(&format!("{} {} ({count})", if now_collapsed { "▸" } else { "▾" }, cat.title()));
                    }
                });
                card.append(&revealer);
                content_box.append(&card);
            }
        })
    };
    *rebuild_slot.borrow_mut() = Some(Rc::clone(&rebuild_ui));
    rebuild_ui();

    add_btn.connect_clicked({
        let (entries, new_hotkey, cmd_entry, known_actions, toast_overlay, rebuild_ui) = (
            Rc::clone(&entries), Rc::clone(&new_hotkey), cmd_entry.clone(),
            Rc::clone(&known_actions), toast_overlay.clone(), Rc::clone(&rebuild_ui),
        );
        move |_| {
            let Some(hk) = new_hotkey.borrow().clone() else { toast_overlay.add_toast(Toast::new("Capture a keybind first.")); return; };
            let raw_cmd = cmd_entry.text().trim().to_string();
            if raw_cmd.is_empty() { toast_overlay.add_toast(Toast::new("Enter an app/script or Niri action.")); return; }
            let first = raw_cmd.split_whitespace().next().unwrap_or("");
            let (action, args) = if known_actions.contains(first) {
                let mut p = raw_cmd.split_whitespace();
                (p.next().unwrap_or("").to_string(), p.map(ToString::to_string).collect())
            } else if raw_cmd.contains(' ') { ("spawn-sh".into(), vec![raw_cmd]) }
            else { ("spawn".into(), vec![raw_cmd]) };
            let entry = KeybindEntry {
                hotkey: hk.clone(), category: categorize_action(&action),
                repeat_false: should_default_repeat_false(&hk, &action),
                allow_inhibiting_false: should_default_allow_inhibiting_false(&action, &args),
                allow_when_locked: false, action, args, action_props: Vec::new(),
                cooldown_ms: None, hotkey_overlay_title: None,
                source_file: PathBuf::from("WIP-KB.kdl"), device_tag: None,
            };
            let is_quit = entry.is_quit_bind();
            entries.borrow_mut().push(entry);
            cmd_entry.set_text("");
            *new_hotkey.borrow_mut() = None;
            rebuild_ui();
            toast_overlay.add_toast(Toast::new(&format!("Added keybind {hk}")));
            if is_quit { toast_overlay.add_toast(Toast::new("Heads up: Quit/Close Niri bind added (confirmation stays active by default).")); }
        }
    });

    let help_btn = build_help_menu(app, &window, &entries, &prefs, &registry, &toast_overlay, &rebuild_ui);
    header.pack_start(&unused_toggle);
    header.pack_start(&report_btn);
    header.pack_end(&save_btn);
    header.pack_end(&help_btn);
    append_all(&root_box, &[header.upcast_ref(), env_label.upcast_ref(), workspace_split.upcast_ref()]);

    save_btn.connect_clicked({
        let (win, entries, overlay) = (window.clone(), Rc::clone(&entries), toast_overlay.clone());
        move |_| save_and_validate(&win, &entries.borrow(), &overlay)
    });

    let win_keys = EventControllerKey::new();
    win_keys.connect_key_pressed({
        let (ak, ce) = (Rc::clone(&active_kbd), cmd_entry.clone());
        move |_, keyval, _, _| {
            if ce.has_focus() { return gtk4::glib::Propagation::Proceed; }
            if let Some(name) = keyval.name() {
                let tok = normalize_key_token(&name);
                if let Some((ref kbd, ref hover_cb)) = *ak.borrow() {
                    kbd.highlight_hotkey(&tok);
                    hover_cb(Some(&tok));
                }
            }
            gtk4::glib::Propagation::Proceed
        }
    });
    win_keys.connect_key_released({
        let ak = Rc::clone(&active_kbd);
        move |_, _, _, _| {
            if let Some((ref kbd, ref hover_cb)) = *ak.borrow() {
                kbd.clear_highlight();
                hover_cb(None);
            }
        }
    });
    window.add_controller(win_keys);

    toast_overlay.set_child(Some(&root_box));
    window.set_content(Some(&toast_overlay));
    window.present();
    if !prefs.borrow().skip_startup_prompt {
        show_startup_backup_dialog(&window, app, &toast_overlay, &prefs);
    }
}

fn build_report_menu(win: &ApplicationWindow, prefs: &Rc<RefCell<UserPrefs>>, vp: &str, hw: &str) -> MenuButton {
    let box_v = vbox(4);
    let (b_bug, b_kb, b_m) = (flat_btn("Report Bug"), flat_btn("Report Wrong KB Layout"), flat_btn("Report Wrong Mouse Layout"));
    append_all(&box_v, &[b_bug.upcast_ref(), b_kb.upcast_ref(), b_m.upcast_ref()]);
    let (menu_btn, pop) = popover_menu(tr("report"), &box_v);

    let launch = |btn: &Button, url_fn: Rc<dyn Fn() -> String>| {
        let (w, p) = (win.clone(), pop.clone());
        btn.connect_clicked(move |_| {
            p.popdown();
            UriLauncher::new(&url_fn()).launch(Some(&w), None::<&gtk4::gio::Cancellable>, |_| {});
        });
    };
    launch(&b_bug, Rc::new(|| format!("{GH_NEW_ISSUE_BASE}?template=bug_report.yml&labels=bug&version={}", url_encode_simple(&format!("nirikeyboardtool {}", env!("CARGO_PKG_VERSION"))))));
    let (pr_k, vp_k, hw_k) = (Rc::clone(prefs), vp.to_string(), hw.to_string());
    launch(&b_kb, Rc::new(move || format!("{GH_NEW_ISSUE_BASE}?template=kb_layout.yml&labels=kb-layout&kb_id={}&model={}", url_encode_simple(&format!("{} / {vp_k}", pr_k.borrow().kb_layout_id)), url_encode_simple(&hw_k))));
    let (pr_m, vp_m, hw_m) = (Rc::clone(prefs), vp.to_string(), hw.to_string());
    launch(&b_m, Rc::new(move || format!("{GH_NEW_ISSUE_BASE}?template=mouse_layout.yml&labels=mouse-layout&mouse_id={}&model={}", url_encode_simple(&format!("{} / {vp_m}", pr_m.borrow().mouse_layout_id)), url_encode_simple(&hw_m))));
    menu_btn
}

fn build_help_menu(
    app: &Application,
    win: &ApplicationWindow,
    entries: &Rc<RefCell<Vec<KeybindEntry>>>,
    prefs: &Rc<RefCell<UserPrefs>>,
    registry: &Rc<RefCell<LayoutRegistry>>,
    overlay: &ToastOverlay,
    rebuild_ui: &Rc<dyn Fn()>,
) -> MenuButton {
    let menu_v = vbox(4);
    let (settings_b, guide_b, first_b, repo_b, uninst_b) = (
        flat_btn("Settings (Theme & Layouts)..."),
        flat_btn("Keybind Guide (KEYBIND-GUIDE.md)"),
        flat_btn("Backup Wizard"),
        flat_btn("GitHub Repository"),
        flat_btn("Uninstall Niri Keybind Tool..."),
    );
    append_all(&menu_v, &[
        settings_b.upcast_ref(), guide_b.upcast_ref(), first_b.upcast_ref(),
        repo_b.upcast_ref(), uninst_b.upcast_ref(),
    ]);
    let (menu_btn, pop) = popover_menu(tr("help"), &menu_v);

    settings_b.connect_clicked({
        let (w, p, pr, rg, ov, rb) = (win.clone(), pop.clone(), Rc::clone(prefs), Rc::clone(registry), overlay.clone(), Rc::clone(rebuild_ui));
        move |_| { p.popdown(); show_settings_dialog(&w, &pr, &rg, &ov, &rb); }
    });
    guide_b.connect_clicked({ let (e, w, o, p) = (Rc::clone(entries), win.clone(), overlay.clone(), pop.clone()); move |_| { p.popdown(); show_keybind_guide_popup(&w, &e.borrow(), &o); } });
    first_b.connect_clicked({ let (w, a, o, p, pr) = (win.clone(), app.clone(), overlay.clone(), pop.clone(), Rc::clone(prefs)); move |_| { p.popdown(); show_startup_backup_dialog(&w, &a, &o, &pr); } });
    repo_b.connect_clicked({ let (w, p) = (win.clone(), pop.clone()); move |_| { p.popdown(); UriLauncher::new(GH_REPO_URL).launch(Some(&w), None::<&gtk4::gio::Cancellable>, |_| {}); } });
    uninst_b.connect_clicked({ let (w, a, o, p) = (win.clone(), app.clone(), overlay.clone(), pop.clone()); move |_| { p.popdown(); show_uninstall_dialog(&w, &a, &o); } });
    menu_btn
}

fn show_quick_rebind_dialog(
    win: &ApplicationWindow,
    idx: usize,
    entries: &Rc<RefCell<Vec<KeybindEntry>>>,
    overlay: &ToastOverlay,
    slot: &RebuildSlot,
) {
    let Some(item) = entries.borrow().get(idx).cloned() else { return };
    let dialog = GtkWindow::builder()
        .title(format!("Rebind — {}", item.action))
        .transient_for(win)
        .modal(true)
        .default_width(380)
        .build();
    dialog.add_css_class("nkt-window");

    let body = vbox(10);
    body.set_margin_top(14);
    body.set_margin_bottom(14);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.append(&left_lbl(&format!("Action: {}", item.action)));
    body.append(&muted_lbl(&item.eli5_comment()));

    let capture = TimewatchCapture::new(&item.hotkey, {
        let (er, ov, sl, d) = (Rc::clone(entries), overlay.clone(), Rc::clone(slot), dialog.clone());
        move |new_hk| {
            if let Some(t) = er.borrow_mut().get_mut(idx) {
                t.hotkey = new_hk.clone();
                if t.is_quit_bind() {
                    ov.add_toast(Toast::new("Heads up: Quit/Close Niri bind updated (confirmation stays active by default)."));
                }
            }
            ov.add_toast(Toast::new(&format!("Updated shortcut to {new_hk}")));
            let sl_c = Rc::clone(&sl);
            gtk4::glib::idle_add_local_once(move || {
                if let Some(ref f) = *sl_c.borrow() { f(); }
            });
            d.close();
        }
    });
    body.append(&capture.root);
    dialog.set_child(Some(&body));
    dialog.present();
}

fn show_settings_dialog(
    win: &ApplicationWindow,
    prefs: &Rc<RefCell<UserPrefs>>,
    registry: &Rc<RefCell<LayoutRegistry>>,
    overlay: &ToastOverlay,
    rebuild_ui: &Rc<dyn Fn()>,
) {
    let dialog = GtkWindow::builder()
        .title("Settings — Niri Keybind Tool")
        .transient_for(win)
        .modal(true)
        .default_width(420)
        .default_height(520)
        .build();
    dialog.add_css_class("nkt-window");

    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    let body = vbox(10);
    body.set_margin_top(14);
    body.set_margin_bottom(14);
    body.set_margin_start(16);
    body.set_margin_end(16);

    body.append(&section_hdr("Theme"));
    let theme_box = vbox(2);
    theme_box.add_css_class("nkt-card");
    for preset in ThemePreset::ALL {
        let b = flat_btn(preset.label());
        let (pr, ov) = (Rc::clone(prefs), overlay.clone());
        b.connect_clicked(move |_| {
            apply_theme(preset);
            pr.borrow_mut().theme = preset;
            save_prefs(&pr.borrow());
            ov.add_toast(Toast::new(&format!("Theme: {}", preset.label())));
        });
        theme_box.append(&b);
    }
    body.append(&theme_box);

    let reg_snap = registry.borrow().clone();
    body.append(&section_hdr("Keyboard Layout"));
    let kb_box = vbox(2);
    kb_box.add_css_class("nkt-card");
    for kb in &reg_snap.keyboards {
        let b = flat_btn(&kb.label);
        let (pr, rb, id, ov) = (Rc::clone(prefs), Rc::clone(rebuild_ui), kb.id.clone(), overlay.clone());
        b.connect_clicked(move |_| {
            pr.borrow_mut().kb_layout_id = id.clone();
            save_prefs(&pr.borrow());
            rb();
            ov.add_toast(Toast::new(&format!("Keyboard layout: {id}")));
        });
        kb_box.append(&b);
    }
    body.append(&kb_box);

    body.append(&section_hdr("Mouse Button Tier"));
    let mouse_box = vbox(2);
    mouse_box.add_css_class("nkt-card");
    for m in &reg_snap.mice {
        let b = flat_btn(&m.label);
        let (pr, rb, id, ov) = (Rc::clone(prefs), Rc::clone(rebuild_ui), m.id.clone(), overlay.clone());
        b.connect_clicked(move |_| {
            pr.borrow_mut().mouse_layout_id = id.clone();
            save_prefs(&pr.borrow());
            rb();
            ov.add_toast(Toast::new(&format!("Mouse layout: {id}")));
        });
        mouse_box.append(&b);
    }
    body.append(&mouse_box);

    body.append(&section_hdr("Hardware Tools"));
    let tools_row = hbox(8);
    let detect_b = Button::with_label("Detect Layout (3-Key Probe)");
    let json_b = Button::with_label("Add layout.json...");
    append_all(&tools_row, &[detect_b.upcast_ref(), json_b.upcast_ref()]);
    body.append(&tools_row);

    detect_b.connect_clicked({
        let (d, w, pr, rb, rg) = (dialog.clone(), win.clone(), Rc::clone(prefs), Rc::clone(rebuild_ui), Rc::clone(registry));
        move |_| {
            d.close();
            let rb_wrap = Rc::new({
                let (rb, rg) = (Rc::clone(&rb), Rc::clone(&rg));
                move || { *rg.borrow_mut() = LayoutRegistry::load(); rb(); }
            });
            show_layout_probe_dialog(&w, &pr, rb_wrap);
        }
    });
    json_b.connect_clicked({
        let (d, w, pr, rb, rg, ov) = (dialog.clone(), win.clone(), Rc::clone(prefs), Rc::clone(rebuild_ui), Rc::clone(registry), overlay.clone());
        move |_| {
            d.close();
            let (pr_c, rb_c, rg_c, ov_c) = (Rc::clone(&pr), Rc::clone(&rb), Rc::clone(&rg), ov.clone());
            FileDialog::builder().title("Select VIA / QMK / nirikeyboardtool layout.json").build().open(
                Some(&w),
                None::<&gtk4::gio::Cancellable>,
                move |res| {
                    if let Some(path) = res.ok().and_then(|f| f.path()) {
                        match import_layout_json(&path) {
                            Ok(Some(id)) => {
                                *rg_c.borrow_mut() = LayoutRegistry::load();
                                pr_c.borrow_mut().kb_layout_id = id.clone();
                                save_prefs(&pr_c.borrow());
                                rb_c();
                                ov_c.add_toast(Toast::new(&format!("Loaded layout: {id}")));
                            }
                            Ok(None) => ov_c.add_toast(Toast::new("No valid layout found (file not copied).")),
                            Err(e) => ov_c.add_toast(Toast::new(&format!("Import failed: {e}"))),
                        }
                    }
                },
            );
        }
    });

    scroller.set_child(Some(&body));
    dialog.set_child(Some(&scroller));
    dialog.present();
}

fn build_app_picker(cmd_entry: &Entry) -> MenuButton {
    let box_v = vbox(6);
    box_v.set_size_request(280, 320);
    let search = Entry::new();
    search.set_placeholder_text(Some("Filter .desktop apps..."));
    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    let list = ListBox::new();
    list.set_selection_mode(SelectionMode::None);
    scroll.set_child(Some(&list));
    append_all(&box_v, &[search.upcast_ref(), scroll.upcast_ref()]);
    let (menu_btn, pop) = popover_menu(tr("choose_app"), &box_v);

    let apps = Rc::new(discover_desktop_apps());
    let populate: Rc<dyn Fn(&str)> = {
        let (list, apps, cmd, pop) = (list.clone(), Rc::clone(&apps), cmd_entry.clone(), pop.clone());
        Rc::new(move |q| {
            clear_children(&list);
            let ql = q.trim().to_lowercase();
            for item in apps.iter().filter(|a| ql.is_empty() || a.name.to_lowercase().contains(&ql)) {
                let b = flat_btn(&item.name);
                let (ex, c, p) = (item.exec.clone(), cmd.clone(), pop.clone());
                b.connect_clicked(move |_| { c.set_text(&ex); p.popdown(); });
                list.append(&b);
            }
        })
    };
    populate("");
    search.connect_changed(move |e| populate(&e.text()));
    menu_btn
}

fn populate_unused_sidebar(sidebar_list: &ListBox, entries: &[KeybindEntry], all_actions: &[(String, String)], cmd_entry: &Entry) {
    let used: HashSet<&str> = entries.iter().map(|e| e.action.as_str()).collect();
    let mut unused: Vec<_> = all_actions.iter().filter(|(n, _)| !used.contains(n.as_str())).map(|(n, d)| (n, d, action_priority(n))).collect();
    unused.sort_by_key(|(n, _, p)| (*p, *n));

    for (name, desc, prio) in unused {
        let btn = Button::new();
        btn.add_css_class("flat");
        let text = match prio {
            ActionPriority::ToBeSet => format!("[TO BE SET] {name}"),
            ActionPriority::ShouldBeSet => format!("[SHOULD BE SET] {name}"),
            ActionPriority::Optional => name.clone(),
        };
        let lbl = left_lbl(&text);
        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        apply_priority_class(&lbl, prio);
        btn.set_child(Some(&lbl));
        btn.set_tooltip_text(Some(desc));
        let (ce, ac) = (cmd_entry.clone(), name.clone());
        btn.connect_clicked(move |_| { ce.set_text(&ac); ce.grab_focus(); });
        sidebar_list.append(&btn);
    }
}

fn build_bind_row(
    idx: usize,
    entries: &Rc<RefCell<Vec<KeybindEntry>>>,
    overlay: &ToastOverlay,
    kbd_overview: &Rc<KeyboardOverview>,
    slot: &RebuildSlot,
) -> GtkBox {
    let item = entries.borrow()[idx].clone();
    let row = hbox(6);
    row.set_margin_top(0);
    row.set_margin_bottom(0);
    row.set_valign(Align::Center);

    let capture = TimewatchCapture::new(&item.hotkey, {
        let (er, ov, sl) = (Rc::clone(entries), overlay.clone(), Rc::clone(slot));
        move |new_hk| {
            if let Some(t) = er.borrow_mut().get_mut(idx) {
                t.hotkey = new_hk.clone();
                if t.is_quit_bind() {
                    ov.add_toast(Toast::new("Heads up: Quit/Close Niri bind updated (confirmation stays active by default)."));
                }
            }
            ov.add_toast(Toast::new(&format!("Updated shortcut to {new_hk}")));
            let sl_c = Rc::clone(&sl);
            gtk4::glib::idle_add_local_once(move || {
                if let Some(ref f) = *sl_c.borrow() { f(); }
            });
        }
    });

    let info_box = vbox(0);
    info_box.set_hexpand(true);
    info_box.set_valign(Align::Center);
    let action_text = if item.args.is_empty() { item.action.clone() } else { format!("{} {}", item.action, item.args.join(" ")) };
    let action_lbl = left_lbl(&action_text);
    action_lbl.set_wrap(true);
    apply_priority_class(&action_lbl, action_priority(&item.action));

    let mut meta = vec![item.eli5_comment()];
    if item.repeat_false { meta.push("[repeat=false]".into()); }
    if item.allow_inhibiting_false { meta.push("[allow-inhibiting=false]".into()); }
    let meta_lbl = muted_lbl(&meta.join(" "));
    meta_lbl.set_wrap(true);
    append_all(&info_box, &[action_lbl.upcast_ref(), meta_lbl.upcast_ref()]);

    let del_btn = flat_btn("×");
    del_btn.set_tooltip_text(Some("Remove keybind"));
    del_btn.set_valign(Align::Center);
    del_btn.connect_clicked({
        let (ed, sl) = (Rc::clone(entries), Rc::clone(slot));
        move |_| {
            if idx < ed.borrow().len() {
                ed.borrow_mut().remove(idx);
                if let Some(ref f) = *sl.borrow() { f(); }
            }
        }
    });
    append_all(&row, &[capture.root.upcast_ref(), info_box.upcast_ref(), del_btn.upcast_ref()]);

    let motion = EventControllerMotion::new();
    motion.connect_enter({ let (ke, eh) = (Rc::clone(kbd_overview), Rc::clone(entries)); move |_, _, _| { if let Some(c) = eh.borrow().get(idx) { ke.highlight_hotkey(&c.hotkey); } } });
    motion.connect_leave({ let kl = Rc::clone(kbd_overview); move |_| kl.clear_highlight() });
    row.add_controller(motion);
    row
}

fn apply_priority_class(lbl: &Label, prio: ActionPriority) {
    match prio {
        ActionPriority::ToBeSet => lbl.add_css_class("nkt-priority-red"),
        ActionPriority::ShouldBeSet => lbl.add_css_class("nkt-priority-yellow"),
        ActionPriority::Optional => {}
    }
}

fn save_and_validate(win: &ApplicationWindow, entries: &[KeybindEntry], overlay: &ToastOverlay) {
    let Ok(paths) = NiriPaths::discover() else { overlay.add_toast(Toast::new("No ~/.config/niri/config.kdl found.")); return; };
    let (backup_dir, verified, created) = match ensure_baseline_backup(&paths.config_dir) {
        Ok(res) => res,
        Err(e) => { overlay.add_toast(Toast::new(&format!("Backup failed: {e}"))); return; }
    };
    let Ok(staged) = stage_workspace(&paths.config_dir) else { overlay.add_toast(Toast::new("Staging failed.")); return; };
    let orig_kdl = extract_keybinds(&staged.files).map(|e| render_keybinds_kdl(&e)).unwrap_or_default();
    let new_kdl = render_keybinds_kdl(entries);
    let diff = unified_diff_lines(&orig_kdl, &new_kdl);
    let wip = staged.staging_dir.join("WIP-KB.kdl");
    if let Err(e) = std::fs::write(&wip, &new_kdl) {
        overlay.add_toast(Toast::new(&format!("Failed writing staged WIP-KB.kdl: {e}")));
        return;
    }
    match validate_config(&staged.niri_copy_kdl).and_then(|()| validate_config(&wip)) {
        Ok(()) => match write_wip_outputs(&paths.config_dir, entries) {
            Ok(()) => {
                if let Some(diff_path) = backup_dir.parent().map(|p| p.join("changes.diff")) {
                    let _ = std::fs::write(&diff_path, &diff);
                }
                let msg = if created {
                    format!("Validated! Baseline backup verified ({verified} files) — diff saved, originals untouched.")
                } else {
                    "Validated! Reused baseline backup (no full copy) — diff saved, originals untouched.".into()
                };
                overlay.add_toast(Toast::new(&msg));
                show_diff_dialog(win, &diff, &backup_dir, paths.config_dir, entries.to_vec(), overlay.clone());
            }
            Err(e) => overlay.add_toast(Toast::new(&format!("Write failed: {e}"))),
        },
        Err(e) => overlay.add_toast(Toast::new(&format!("niri validate failed — original config untouched: {e}"))),
    }
}

fn show_diff_dialog(
    win: &ApplicationWindow,
    diff: &str,
    backup_dir: &std::path::Path,
    config_dir: PathBuf,
    entries: Vec<KeybindEntry>,
    overlay: ToastOverlay,
) {
    let dialog = GtkWindow::builder()
        .title("WIP-KB.kdl Diff (originals untouched)")
        .transient_for(win)
        .modal(true)
        .default_width(680)
        .default_height(420)
        .build();
    dialog.add_css_class("nkt-window");

    let body = vbox(8);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(14);
    body.set_margin_end(14);
    body.append(&muted_lbl(&format!("Backup verified at: {}", backup_dir.display())));
    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    let tv = gtk4::TextView::new();
    tv.set_editable(false);
    tv.set_monospace(true);
    tv.buffer().set_text(diff);
    scroller.set_child(Some(&tv));
    body.append(&scroller);
    let btn_row = hbox(8);
    btn_row.set_halign(Align::End);
    let apply_b = Button::with_label("Apply to Niri Config (./nkb/nirikbconfig.kdl)");
    apply_b.add_css_class("suggested-action");
    apply_b.connect_clicked({
        let d = dialog.clone();
        move |_| {
            match apply_niri_changes(&config_dir, &entries) {
                Ok((total, added)) => overlay.add_toast(Toast::new(&format!(
                    "Applied! Wrote {total} ordered binds ({added} marked [nkt-added]) to ./nkb/nirikbconfig.kdl."
                ))),
                Err(e) => overlay.add_toast(Toast::new(&format!("Apply failed (config untouched): {e}"))),
            }
            d.close();
        }
    });
    let close_b = Button::with_label("Close");
    close_b.connect_clicked({ let d = dialog.clone(); move |_| d.close() });
    append_all(&btn_row, &[close_b.upcast_ref(), apply_b.upcast_ref()]);
    body.append(&btn_row);
    dialog.set_child(Some(&body));
    dialog.present();
}
