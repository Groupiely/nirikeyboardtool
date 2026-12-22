use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use adw::{Application, ApplicationWindow, HeaderBar, Toast, ToastOverlay};
use gtk4::{
    Align, Box as GtkBox, Button, Entry, EventControllerMotion, FileDialog, FlowBox, Label,
    ListBox, MenuButton, Orientation, Paned, ScrolledWindow, SelectionMode, ToggleButton,
    UriLauncher,
};

use crate::core::discovery::{create_backup, NiriPaths};
use crate::core::include_graph::stage_workspace;
use crate::core::layouts::{import_layout_json, LayoutRegistry};
use crate::core::organizer::{
    action_priority, categorize_action, extract_keybinds, render_keybinds_kdl,
    should_default_allow_inhibiting_false, should_default_repeat_false, write_wip_outputs,
    ActionPriority, BindCategory, KeybindEntry,
};
use crate::core::validate_config;
use crate::env::{discover_desktop_apps, list_niri_actions, lookup_cached_device, probe_environment};
use crate::i18n::tr;
use crate::ui::dialogs::{
    show_keybind_guide_popup, show_startup_backup_dialog, show_uninstall_dialog, url_encode_simple,
};
use crate::ui::keyboard_view::{normalize_key_token, KeyHoverCallback, KeyboardOverview};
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
        .title("nirikeyboardtool")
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
    let content_box = vbox(12);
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
    let rebuild_slot: RebuildSlot = Rc::new(RefCell::new(None));
    let rebuild_ui: Rc<dyn Fn()> = {
        let (entries, content_box, sidebar_list, toast_overlay, registry) = (
            Rc::clone(&entries), content_box.clone(), sidebar_list.clone(), toast_overlay.clone(), Rc::clone(&registry),
        );
        let (all_actions, cmd_e, prefs_ui, slot) = (
            Rc::clone(&all_niri_actions), cmd_entry.clone(), Rc::clone(&prefs), Rc::clone(&rebuild_slot),
        );
        Rc::new(move || {
            clear_children(&content_box);
            clear_children(&sidebar_list);

            let row_widgets: Rc<RefCell<Vec<(usize, GtkBox)>>> = Rc::new(RefCell::new(Vec::new()));
            let on_hover: KeyHoverCallback = {
                let (rw, eh) = (Rc::clone(&row_widgets), Rc::clone(&entries));
                Rc::new(move |hk| {
                    let g = eh.borrow();
                    for (idx, rb) in rw.borrow().iter() {
                        let matched = hk.is_some_and(|k| g.get(*idx).is_some_and(|e| e.hotkey.split('+').any(|t| normalize_key_token(t) == k)));
                        if matched { rb.add_css_class("nkt-row-highlight"); } else { rb.remove_css_class("nkt-row-highlight"); }
                    }
                })
            };

            let (kb_id, m_id) = (prefs_ui.borrow().kb_layout_id.clone(), prefs_ui.borrow().mouse_layout_id.clone());
            let kbd_overview = Rc::new(KeyboardOverview::new(&registry.borrow(), &entries.borrow(), &layout_name, &kb_id, &m_id, on_hover));
            content_box.append(&kbd_overview.root);
            populate_unused_sidebar(&sidebar_list, &entries.borrow(), &all_actions, &cmd_e);

            for cat in BindCategory::ALL {
                let indices: Vec<usize> = entries.borrow().iter().enumerate().filter_map(|(i, e)| (e.category == cat).then_some(i)).collect();
                if indices.is_empty() { continue; }
                let card = vbox(8);
                card.add_css_class("nkt-card");
                let hdr_row = hbox(8);
                let cat_lbl = left_lbl(cat.title());
                cat_lbl.add_css_class("nkt-category-title");
                cat_lbl.set_hexpand(true);
                hdr_row.append(&cat_lbl);
                if cat == BindCategory::Window {
                    let tip = muted_lbl(tr("window_tip"));
                    tip.set_halign(Align::End);
                    hdr_row.append(&tip);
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
                    let row = build_bind_row(idx, &entries, &toast_overlay, &kbd_overview, &slot);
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
        let (entries, overlay) = (Rc::clone(&entries), toast_overlay.clone());
        move |_| save_and_validate(&entries.borrow(), &overlay)
    });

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
    let hbox_v = vbox(4);
    let (guide_b, first_b, detect_b, json_b, uninst_b, repo_b) = (
        flat_btn("Keybind Guide (KEYBIND-GUIDE.md)"),
        flat_btn("First-Prompt Info (Backup Wizard)"),
        flat_btn("Detect Layout (3-Key Probe)"),
        flat_btn("Add layout.json (VIA/QMK)..."),
        flat_btn("Uninstall nirikeyboardtool..."),
        flat_btn("GitHub Repository"),
    );
    append_all(&hbox_v, &[
        guide_b.upcast_ref(), first_b.upcast_ref(), detect_b.upcast_ref(),
        json_b.upcast_ref(), uninst_b.upcast_ref(), repo_b.upcast_ref(),
    ]);
    let (menu_btn, pop) = popover_menu(tr("help"), &hbox_v);

    hbox_v.append(&section_hdr("Theme"));
    for preset in ThemePreset::ALL {
        let b = flat_btn(preset.label());
        let (p, pr, ov) = (pop.clone(), Rc::clone(prefs), overlay.clone());
        b.connect_clicked(move |_| {
            apply_theme(preset);
            pr.borrow_mut().theme = preset;
            save_prefs(&pr.borrow());
            p.popdown();
            ov.add_toast(Toast::new(&format!("Theme: {}", preset.label())));
        });
        hbox_v.append(&b);
    }

    let reg_snap = registry.borrow().clone();
    hbox_v.append(&section_hdr("Keyboard Layout"));
    for kb in &reg_snap.keyboards {
        let b = flat_btn(&kb.label);
        let (p, pr, rb, id) = (pop.clone(), Rc::clone(prefs), Rc::clone(rebuild_ui), kb.id.clone());
        b.connect_clicked(move |_| { pr.borrow_mut().kb_layout_id = id.clone(); save_prefs(&pr.borrow()); p.popdown(); rb(); });
        hbox_v.append(&b);
    }
    hbox_v.append(&section_hdr("Mouse Button Tier"));
    for m in &reg_snap.mice {
        let b = flat_btn(&m.label);
        let (p, pr, rb, id) = (pop.clone(), Rc::clone(prefs), Rc::clone(rebuild_ui), m.id.clone());
        b.connect_clicked(move |_| { pr.borrow_mut().mouse_layout_id = id.clone(); save_prefs(&pr.borrow()); p.popdown(); rb(); });
        hbox_v.append(&b);
    }

    repo_b.connect_clicked({ let (w, p) = (win.clone(), pop.clone()); move |_| { p.popdown(); UriLauncher::new(GH_REPO_URL).launch(Some(&w), None::<&gtk4::gio::Cancellable>, |_| {}); } });
    guide_b.connect_clicked({ let (e, w, o, p) = (Rc::clone(entries), win.clone(), overlay.clone(), pop.clone()); move |_| { p.popdown(); show_keybind_guide_popup(&w, &e.borrow(), &o); } });
    detect_b.connect_clicked({ let (w, p, pr, rb, rg) = (win.clone(), pop.clone(), Rc::clone(prefs), Rc::clone(rebuild_ui), Rc::clone(registry)); move |_| { p.popdown(); let rb_wrap = Rc::new({ let (rb, rg) = (Rc::clone(&rb), Rc::clone(&rg)); move || { *rg.borrow_mut() = LayoutRegistry::load(); rb(); } }); show_layout_probe_dialog(&w, &pr, rb_wrap); } });
    uninst_b.connect_clicked({ let (w, a, o, p) = (win.clone(), app.clone(), overlay.clone(), pop.clone()); move |_| { p.popdown(); show_uninstall_dialog(&w, &a, &o); } });
    first_b.connect_clicked({ let (w, a, o, p, pr) = (win.clone(), app.clone(), overlay.clone(), pop.clone(), Rc::clone(prefs)); move |_| { p.popdown(); show_startup_backup_dialog(&w, &a, &o, &pr); } });
    json_b.connect_clicked({
        let (w, p, pr, rb, rg, ov) = (win.clone(), pop.clone(), Rc::clone(prefs), Rc::clone(rebuild_ui), Rc::clone(registry), overlay.clone());
        move |_| {
            p.popdown();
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
    menu_btn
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
    let row = hbox(8);
    row.set_margin_top(2);
    row.set_margin_bottom(2);

    let capture = TimewatchCapture::new(&item.hotkey, {
        let (er, ov) = (Rc::clone(entries), overlay.clone());
        move |new_hk| {
            if let Some(t) = er.borrow_mut().get_mut(idx) {
                t.hotkey = new_hk;
                if t.is_quit_bind() {
                    ov.add_toast(Toast::new("Heads up: Quit/Close Niri bind updated (confirmation stays active by default)."));
                }
            }
        }
    });

    let info_box = vbox(2);
    info_box.set_hexpand(true);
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

fn save_and_validate(entries: &[KeybindEntry], overlay: &ToastOverlay) {
    let Ok(paths) = NiriPaths::discover() else { overlay.add_toast(Toast::new("No ~/.config/niri/config.kdl found.")); return; };
    let (backup_dir, verified) = match create_backup(&paths.config_dir) {
        Ok(res) => res,
        Err(e) => { overlay.add_toast(Toast::new(&format!("Backup failed: {e}"))); return; }
    };
    let Ok(staged) = stage_workspace(&paths.config_dir) else { overlay.add_toast(Toast::new("Staging failed.")); return; };
    let wip = staged.staging_dir.join("WIP-KB.kdl");
    if let Err(e) = std::fs::write(&wip, render_keybinds_kdl(entries)) {
        overlay.add_toast(Toast::new(&format!("Failed writing staged WIP-KB.kdl: {e}")));
        return;
    }
    match validate_config(&staged.niri_copy_kdl).and_then(|()| validate_config(&wip)) {
        Ok(()) => match write_wip_outputs(&paths.config_dir, entries) {
            Ok(()) => overlay.add_toast(Toast::new(&format!("Validated! Verified {verified} backup files in {} & wrote WIP-KB.kdl + KEYBIND-GUIDE.md.", backup_dir.display()))),
            Err(e) => overlay.add_toast(Toast::new(&format!("Write failed: {e}"))),
        },
        Err(e) => overlay.add_toast(Toast::new(&format!("niri validate failed — original config untouched: {e}"))),
    }
}
