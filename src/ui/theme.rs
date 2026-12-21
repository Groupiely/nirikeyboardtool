use std::fs;
use std::path::PathBuf;

use gtk4::gdk::Display;
use gtk4::{CssProvider, STYLE_PROVIDER_PRIORITY_APPLICATION, STYLE_PROVIDER_PRIORITY_USER};
use serde::{Deserialize, Serialize};

const BASE_LAYOUT_CSS: &str = include_str!("../../assets/style.css");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    CatppuccinMochaLavender,
    CatppuccinLatte,
    Nord,
    BreezeDark,
    Noctalia,
    System24,
    GruvboxDark,
    SystemMatugen,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 8] = [
        ThemePreset::CatppuccinMochaLavender,
        ThemePreset::CatppuccinLatte,
        ThemePreset::Nord,
        ThemePreset::BreezeDark,
        ThemePreset::Noctalia,
        ThemePreset::System24,
        ThemePreset::GruvboxDark,
        ThemePreset::SystemMatugen,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CatppuccinMochaLavender => "Catppuccin Mocha (Lavender)",
            Self::CatppuccinLatte => "Catppuccin Latte (Light)",
            Self::Nord => "Nord",
            Self::BreezeDark => "Breeze Dark",
            Self::Noctalia => "Noctalia",
            Self::System24 => "System24",
            Self::GruvboxDark => "Gruvbox Dark",
            Self::SystemMatugen => "System / Matugen (DE Native)",
        }
    }

    pub fn palette_css(self) -> &'static str {
        match self {
            Self::CatppuccinMochaLavender => {
                "@define-color nkt_bg #1e1e2e;
                 @define-color nkt_surface #181825;
                 @define-color nkt_surface_elevated #313244;
                 @define-color nkt_plate #11111b;
                 @define-color nkt_border #45475a;
                 @define-color nkt_text #cdd6f4;
                 @define-color nkt_muted #a6adc8;
                 @define-color nkt_accent #b4befe;
                 @define-color nkt_link #89b4fa;
                 @define-color nkt_capture_red #f38ba8;
                 @define-color nkt_capture_red_glow #eba0ac;
                 @define-color nkt_success #a6e3a1;
                 @define-color nkt_warning #f9e2af;"
            }
            Self::CatppuccinLatte => {
                "@define-color nkt_bg #eff1f5;
                 @define-color nkt_surface #e6e9ef;
                 @define-color nkt_surface_elevated #ccd0da;
                 @define-color nkt_plate #dce0e8;
                 @define-color nkt_border #bcc0cc;
                 @define-color nkt_text #4c4f69;
                 @define-color nkt_muted #6c6f85;
                 @define-color nkt_accent #7287fd;
                 @define-color nkt_link #1e66f5;
                 @define-color nkt_capture_red #d20f39;
                 @define-color nkt_capture_red_glow #e64553;
                 @define-color nkt_success #40a02b;
                 @define-color nkt_warning #df8e1d;"
            }
            Self::Nord => {
                "@define-color nkt_bg #2e3440;
                 @define-color nkt_surface #272c36;
                 @define-color nkt_surface_elevated #3b4252;
                 @define-color nkt_plate #222730;
                 @define-color nkt_border #4c566a;
                 @define-color nkt_text #eceff4;
                 @define-color nkt_muted #d8dee9;
                 @define-color nkt_accent #88c0d0;
                 @define-color nkt_link #81a1c1;
                 @define-color nkt_capture_red #bf616a;
                 @define-color nkt_capture_red_glow #d08770;
                 @define-color nkt_success #a3be8c;
                 @define-color nkt_warning #ebcb8b;"
            }
            Self::BreezeDark => {
                "@define-color nkt_bg #232629;
                 @define-color nkt_surface #1b1e20;
                 @define-color nkt_surface_elevated #31363b;
                 @define-color nkt_plate #16181a;
                 @define-color nkt_border #4d5359;
                 @define-color nkt_text #eff0f1;
                 @define-color nkt_muted #bdc3c7;
                 @define-color nkt_accent #3daee9;
                 @define-color nkt_link #2980b9;
                 @define-color nkt_capture_red #da4453;
                 @define-color nkt_capture_red_glow #ed1515;
                 @define-color nkt_success #27ae60;
                 @define-color nkt_warning #f67400;"
            }
            Self::Noctalia => {
                "@define-color nkt_bg #111218;
                 @define-color nkt_surface #161720;
                 @define-color nkt_surface_elevated #202230;
                 @define-color nkt_plate #0c0d12;
                 @define-color nkt_border #2f3348;
                 @define-color nkt_text #c0caf5;
                 @define-color nkt_muted #8b95c9;
                 @define-color nkt_accent #7aa2f7;
                 @define-color nkt_link #7dcfff;
                 @define-color nkt_capture_red #f7768e;
                 @define-color nkt_capture_red_glow #ff9e64;
                 @define-color nkt_success #9ece6a;
                 @define-color nkt_warning #e0af68;"
            }
            Self::System24 => {
                "@define-color nkt_bg #0c0c0e;
                 @define-color nkt_surface #121215;
                 @define-color nkt_surface_elevated #1b1b20;
                 @define-color nkt_plate #08080a;
                 @define-color nkt_border #2d2d35;
                 @define-color nkt_text #e2e2e8;
                 @define-color nkt_muted #8e8e9c;
                 @define-color nkt_accent #a6da95;
                 @define-color nkt_link #8aadf4;
                 @define-color nkt_capture_red #ed8796;
                 @define-color nkt_capture_red_glow #ee99a0;
                 @define-color nkt_success #a6da95;
                 @define-color nkt_warning #eed49f;"
            }
            Self::GruvboxDark => {
                "@define-color nkt_bg #282828;
                 @define-color nkt_surface #1d2021;
                 @define-color nkt_surface_elevated #3c3836;
                 @define-color nkt_plate #181a1b;
                 @define-color nkt_border #504945;
                 @define-color nkt_text #ebdbb2;
                 @define-color nkt_muted #a89984;
                 @define-color nkt_accent #d3869b;
                 @define-color nkt_link #83a598;
                 @define-color nkt_capture_red #fb4934;
                 @define-color nkt_capture_red_glow #fe8019;
                 @define-color nkt_success #b8bb26;
                 @define-color nkt_warning #fabd2f;"
            }
            Self::SystemMatugen => {
                "@define-color nkt_bg @window_bg_color;
                 @define-color nkt_surface @view_bg_color;
                 @define-color nkt_surface_elevated @headerbar_bg_color;
                 @define-color nkt_plate @window_bg_color;
                 @define-color nkt_border @borders;
                 @define-color nkt_text @window_fg_color;
                 @define-color nkt_muted @insensitive_fg_color;
                 @define-color nkt_accent @accent_bg_color;
                 @define-color nkt_link @accent_fg_color;
                 @define-color nkt_capture_red @error_color;
                 @define-color nkt_capture_red_glow @error_bg_color;
                 @define-color nkt_success @success_color;
                 @define-color nkt_warning @warning_color;"
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPrefs {
    pub theme: ThemePreset,
    pub skip_startup_prompt: bool,
    #[serde(default = "default_kb_layout")]
    pub kb_layout_id: String,
    #[serde(default = "default_mouse_layout")]
    pub mouse_layout_id: String,
}

fn default_kb_layout() -> String {
    "84-key-75pct-ansi".to_string()
}

fn default_mouse_layout() -> String {
    "5-btn".to_string()
}

impl Default for UserPrefs {
    fn default() -> Self {
        let is_dark = adw::StyleManager::default().is_dark();
        Self {
            theme: if is_dark {
                ThemePreset::CatppuccinMochaLavender
            } else {
                ThemePreset::CatppuccinLatte
            },
            skip_startup_prompt: false,
            kb_layout_id: default_kb_layout(),
            mouse_layout_id: default_mouse_layout(),
        }
    }
}

fn prefs_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("nirikeyboardtool").join("prefs.json"))
}

pub fn load_prefs() -> UserPrefs {
    let Some(path) = prefs_path() else {
        return UserPrefs::default();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_prefs(prefs: &UserPrefs) {
    let Some(path) = prefs_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(prefs) {
        let _ = fs::write(path, json);
    }
}

thread_local! {
    static ACTIVE_PROVIDER: std::cell::RefCell<Option<CssProvider>> = const { std::cell::RefCell::new(None) };
}

pub fn apply_theme(preset: ThemePreset) {
    // Respect DE/WM light/dark portal by default
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);

    let Some(display) = Display::default() else {
        return;
    };

    ACTIVE_PROVIDER.with(|cell| {
        if let Some(old) = cell.borrow_mut().take() {
            gtk4::style_context_remove_provider_for_display(&display, &old);
        }
        let combined = format!("{}\n{}", preset.palette_css(), BASE_LAYOUT_CSS);
        let provider = CssProvider::new();
        provider.load_from_string(&combined);
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        *cell.borrow_mut() = Some(provider);
    });

    if let Some(cfg_dir) = dirs::config_dir() {
        let user_css = cfg_dir.join("nirikeyboardtool").join("style.css");
        if let Ok(custom) = fs::read_to_string(user_css) {
            let user_provider = CssProvider::new();
            user_provider.load_from_string(&custom);
            gtk4::style_context_add_provider_for_display(
                &display,
                &user_provider,
                STYLE_PROVIDER_PRIORITY_USER,
            );
        }
    }
}
