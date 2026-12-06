use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    System,
    Zh,
    En,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PopupPosition {
    /// Next to the text caret of the focused app, like an input method.
    #[default]
    Caret,
    CursorScreen,
    PrimaryScreen,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedApp {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub path: String,
}

/// A sticky note dragged out of the panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinState {
    pub id: i64,
    pub fav: bool,
    pub display: Option<u64>,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Missing in files written before versioning existed → 0, so migrations run.
    #[serde(default)]
    pub version: u32,
    // general
    pub launch_at_login: bool,
    pub language: Language,
    pub auto_paste: bool,
    pub move_to_top: bool,
    pub plain_by_default: bool,
    // hotkeys (global-hotkey syntax, e.g. "Alt+Z")
    pub hotkey_history: String,
    pub hotkey_favorites: String,
    pub hotkey_pause: String,
    // storage
    pub max_items: u32,
    pub max_days: u32,
    pub max_item_mb: u32,
    pub record_images: bool,
    pub record_files: bool,
    // privacy
    pub skip_sensitive: bool,
    pub pause_on_lock: bool,
    pub blocked_apps: Vec<BlockedApp>,
    // appearance
    pub theme: ThemeMode,
    pub blur: bool,
    pub accent: usize,
    pub preview_default: bool,
    pub show_app_icons: bool,
    pub popup_position: PopupPosition,
    // state
    pub paused: bool,
    pub onboarded: bool,
    pub pins: Vec<PinState>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 3,
            launch_at_login: true,
            language: Language::System,
            auto_paste: true,
            move_to_top: true,
            plain_by_default: false,
            hotkey_history: "Alt+Z".into(),
            hotkey_favorites: "Alt+X".into(),
            hotkey_pause: String::new(),
            max_items: 5000,
            max_days: 30,
            max_item_mb: 10,
            record_images: true,
            record_files: true,
            skip_sensitive: true,
            pause_on_lock: true,
            blocked_apps: Vec::new(),
            theme: ThemeMode::System,
            blur: true,
            accent: 0,
            preview_default: false,
            show_app_icons: true,
            popup_position: PopupPosition::Caret,
            paused: false,
            onboarded: false,
            pins: Vec::new(),
        }
    }
}

impl Settings {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("settings.json")
    }

    pub fn load(dir: &Path) -> Self {
        let mut s: Settings = std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if s.version < 3 {
            // v3: follow the text caret by default
            s.popup_position = PopupPosition::Caret;
            s.version = 3;
        }
        s
    }

    pub fn save(&self, dir: &Path) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let tmp = dir.join("settings.json.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, Self::path(dir));
            }
        }
    }

    pub fn english(&self) -> bool {
        match self.language {
            Language::En => true,
            Language::Zh => false,
            Language::System => !crate::i18n::system_is_chinese(),
        }
    }

    pub fn is_blocked(&self, app_key: &str) -> bool {
        self.blocked_apps.iter().any(|b| b.key == app_key)
    }
}
