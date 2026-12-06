//! Thin OS layer. Everything above this module is platform-neutral.

#[derive(Clone, Debug)]
pub struct FrontApp {
    /// Stable identity: bundle id on macOS, lower-cased exe path on Windows.
    pub key: String,
    pub name: String,
    /// Bundle path / exe path, used to extract the icon.
    pub path: String,
    pub pid: i64,
}

/// Screen rectangle used to place the panel, in gpui coordinates of `display`
/// (macOS: relative to that display's top-left; Windows: global logical pixels).
#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub display: u64,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Why an automatic paste was not attempted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteBlock {
    NoPermission,
    SecureInput,
    Elevated,
    NoTarget,
}

impl PasteBlock {
    pub fn message(self) -> &'static str {
        match self {
            PasteBlock::NoPermission => crate::tr!("未授权辅助功能，已复制到剪贴板", "Accessibility not granted — copied to clipboard"),
            PasteBlock::SecureInput => crate::tr!("当前处于安全输入状态，已复制到剪贴板", "Secure input is active — copied to clipboard"),
            PasteBlock::Elevated => crate::tr!("目标程序以管理员权限运行，已复制到剪贴板", "Target app runs elevated — copied to clipboard"),
            PasteBlock::NoTarget => crate::tr!("当前窗口无法自动粘贴，已复制到剪贴板", "Can't paste here — copied to clipboard"),
        }
    }
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(any(target_os = "macos", windows)))]
mod fallback {
    use super::*;
    pub fn preferred_language() -> Option<String> { None }
    pub fn frontmost_app() -> Option<FrontApp> { None }
    pub fn save_app_icon(_path: &str, _out: &std::path::Path) -> bool { false }
    pub fn cursor_display_id() -> Option<u64> { None }
    pub fn accessibility_trusted(_prompt: bool) -> bool { true }
    pub fn open_accessibility_settings() {}
    pub fn screen_locked() -> bool { false }
    pub fn remember_foreground() {}
    pub fn restore_foreground() {}
    pub fn can_paste() -> Result<(), PasteBlock> { Err(PasteBlock::NoTarget) }
    pub fn simulate_paste() {}
    pub fn set_window_width_centered(_w: &gpui::Window, _width: f32) {}
    pub fn running_apps() -> Vec<FrontApp> { vec![] }
    pub fn needs_accessibility() -> bool { false }
    pub fn own_app_key() -> String { String::new() }
    pub fn focus_released() -> bool { true }
    pub fn yield_focus(_w: &gpui::Window) {}
    pub fn make_no_activate(_w: &gpui::Window) {}
    pub fn caret_anchor() -> Option<Anchor> { None }
    pub fn pointer_anchor() -> Option<Anchor> { None }
}
#[cfg(not(any(target_os = "macos", windows)))]
pub use fallback::*;

/// Downscale + save an RGBA icon as a 64px PNG.
pub(crate) fn save_icon_png(img: image::DynamicImage, out: &std::path::Path) -> bool {
    let img = if img.width() > 64 || img.height() > 64 {
        img.resize(64, 64, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    img.save_with_format(out, image::ImageFormat::Png).is_ok()
}
