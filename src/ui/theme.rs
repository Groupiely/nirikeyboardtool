use std::fs;
use std::path::PathBuf;

use gtk4::gdk::Display;
use gtk4::{CssProvider, STYLE_PROVIDER_PRIORITY_APPLICATION, STYLE_PROVIDER_PRIORITY_USER};
use serde::{Deserialize, Serialize};

const BASE_LAYOUT_CSS: &str = include_str!("../../assets/style.css");

const TOKEN_NAMES: [&str; 13] = [
    "nkt_bg",
    "nkt_surface",
    "nkt_surface_elevated",
    "nkt_plate",
    "nkt_border",
    "nkt_text",
    "nkt_muted",
    "nkt_accent",
    "nkt_link",
    "nkt_capture_red",
    "nkt_capture_red_glow",
    "nkt_success",
    "nkt_warning",
];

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
        Self::CatppuccinMochaLavender,
        Self::CatppuccinLatte,
        Self::Nord,
        Self::BreezeDark,
        Self::Noctalia,
        Self::System24,
        Self::GruvboxDark,
        Self::SystemMatugen,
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

    pub fn palette_css(self) -> String {
        let vals: [&str; 13] = match self {
            Self::CatppuccinMochaLavender => [
                "#1e1e2e", "#181825", "#313244", "#11111b", "#45475a", "#cdd6f4", "#a6adc8",
                "#b4befe", "#89b4fa", "#f38ba8", "#eba0ac", "#a6e3a1", "#f9e2af",
            ],
            Self::CatppuccinLatte => [
                "#eff1f5", "#e6e9ef", "#ccd0da", "#dce0e8", "#bcc0cc", "#4c4f69", "#6c6f85",
                "#7287fd", "#1e66f5", "#d20f39", "#e64553", "#40a02b", "#df8e1d",
            ],
            Self::Nord => [
                "#2e3440", "#272c36", "#3b4252", "#222730", "#4c566a", "#eceff4", "#d8dee9",
                "#88c0d0", "#81a1c1", "#bf616a", "#d08770", "#a3be8c", "#ebcb8b",
            ],
            Self::BreezeDark => [
                "#232629", "#1b1e20", "#31363b", "#16181a", "#4d5359", "#eff0f1", "#bdc3c7",
                "#3daee9", "#2980b9", "#da4453", "#ed1515", "#27ae60", "#f67400",
            ],
            Self::Noctalia => [
                "#111218", "#161720", "#202230", "#0c0d12", "#2f3348", "#c0caf5", "#8b95c9",
                "#7aa2f7", "#7dcfff", "#f7768e", "#ff9e64", "#9ece6a", "#e0af68",
            ],
            Self::System24 => [
                "#0c0c0e", "#121215", "#1b1b20", "#08080a", "#2d2d35", "#e2e2e8", "#8e8e9c",
                "#a6da95", "#8aadf4", "#ed8796", "#ee99a0", "#a6da95", "#eed49f",
            ],
            Self::GruvboxDark => [
                "#282828", "#1d2021", "#3c3836", "#181a1b", "#504945", "#ebdbb2", "#a89984",
                "#d3869b", "#83a598", "#fb4934", "#fe8019", "#b8bb26", "#fabd2f",
            ],
            Self::SystemMatugen => [
                "@window_bg_color", "@view_bg_color", "@headerbar_bg_color", "@window_bg_color",
                "@borders", "@window_fg_color", "@insensitive_fg_color", "@accent_bg_color",
                "@accent_fg_color", "@error_color", "@error_bg_color", "@success_color",
                "@warning_color",
            ],
        };
        TOKEN_NAMES
            .iter()
            .zip(vals)
            .map(|(k, v)| format!("@define-color {k} {v};"))
            .collect::<Vec<_>>()
            .join("\n")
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
        Self {
            theme: if adw::StyleManager::default().is_dark() {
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
    prefs_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_prefs(prefs: &UserPrefs) {
    let Some(path) = prefs_path() else { return };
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
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
    let Some(display) = Display::default() else { return };

    ACTIVE_PROVIDER.with(|cell| {
        if let Some(old) = cell.borrow_mut().take() {
            gtk4::style_context_remove_provider_for_display(&display, &old);
        }
        let provider = CssProvider::new();
        provider.load_from_string(&format!("{}\n{}", preset.palette_css(), BASE_LAYOUT_CSS));
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        *cell.borrow_mut() = Some(provider);
    });

    if let Some(custom) = dirs::config_dir()
        .and_then(|d| fs::read_to_string(d.join("nirikeyboardtool/style.css")).ok())
    {
        let user_provider = CssProvider::new();
        user_provider.load_from_string(&custom);
        gtk4::style_context_add_provider_for_display(
            &display,
            &user_provider,
            STYLE_PROVIDER_PRIORITY_USER,
        );
    }
}
