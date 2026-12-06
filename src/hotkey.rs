use std::str::FromStr;

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyManager, HotKeyState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyAction {
    History,
    Favorites,
    Pause,
}

pub struct Hotkeys {
    manager: Option<GlobalHotKeyManager>,
    registered: Vec<(HotKey, HotkeyAction)>,
}

pub fn parse(s: &str) -> Option<HotKey> {
    if s.trim().is_empty() {
        return None;
    }
    HotKey::from_str(s).ok()
}

impl Hotkeys {
    pub fn new() -> Self {
        let manager = match GlobalHotKeyManager::new() {
            Ok(m) => Some(m),
            Err(e) => {
                log::error!("global hotkey manager: {e}");
                None
            }
        };
        Self { manager, registered: Vec::new() }
    }

    pub fn unregister_all(&mut self) {
        if let Some(m) = &self.manager {
            for (hk, _) in self.registered.drain(..) {
                let _ = m.unregister(hk);
            }
        }
    }

    /// Register all bindings; returns the actions that failed (conflicts).
    pub fn register(&mut self, bindings: &[(String, HotkeyAction)]) -> Vec<HotkeyAction> {
        self.unregister_all();
        let mut failed = Vec::new();
        let Some(m) = &self.manager else {
            return bindings.iter().map(|b| b.1).collect();
        };
        for (s, action) in bindings {
            let Some(hk) = parse(s) else { continue };
            match m.register(hk) {
                Ok(()) => self.registered.push((hk, *action)),
                Err(e) => {
                    log::warn!("register hotkey {s}: {e}");
                    failed.push(*action);
                }
            }
        }
        failed
    }

    pub fn action_for(&self, id: u32, state: HotKeyState) -> Option<HotkeyAction> {
        if state != HotKeyState::Pressed {
            return None;
        }
        self.registered.iter().find(|(hk, _)| hk.id() == id).map(|(_, a)| *a)
    }
}

/// Pretty form for UI, e.g. "Alt+Z" → ["⌥", "Z"] on macOS, ["Alt", "Z"] on Windows.
pub fn display_parts(s: &str) -> Vec<String> {
    if s.trim().is_empty() {
        return vec![];
    }
    s.split('+')
        .map(|t| {
            let t = t.trim();
            let up = t.to_uppercase();
            let mac = cfg!(target_os = "macos");
            match up.as_str() {
                "ALT" | "OPTION" => if mac { "⌥" } else { "Alt" }.to_string(),
                "CTRL" | "CONTROL" => if mac { "⌃" } else { "Ctrl" }.to_string(),
                "SHIFT" => if mac { "⇧" } else { "Shift" }.to_string(),
                "SUPER" | "CMD" | "COMMAND" => if mac { "⌘" } else { "Win" }.to_string(),
                _ => {
                    let k = t.strip_prefix("Key").or_else(|| t.strip_prefix("Digit")).unwrap_or(t);
                    match k {
                        "Space" => "Space".into(),
                        "Backquote" => "`".into(),
                        other => other.to_uppercase(),
                    }
                }
            }
        })
        .collect()
}

/// Convert a gpui keystroke into the global-hotkey string syntax.
/// Requires at least one of Ctrl / Alt / Cmd so plain typing is never stolen.
pub fn from_keystroke(ks: &gpui::Keystroke) -> Option<String> {
    let m = &ks.modifiers;
    if !(m.control || m.alt || m.platform) {
        return None;
    }
    let key = ks.key.to_lowercase();
    let code = match key.as_str() {
        k if k.len() == 1 && k.chars().all(|c| c.is_ascii_lowercase()) => format!("Key{}", k.to_uppercase()),
        k if k.len() == 1 && k.chars().all(|c| c.is_ascii_digit()) => format!("Digit{k}"),
        "space" => "Space".into(),
        "`" => "Backquote".into(),
        k if k.starts_with('f') && k[1..].parse::<u8>().map(|n| (1..=12).contains(&n)).unwrap_or(false) => k.to_uppercase(),
        _ => return None,
    };
    let mut parts = Vec::new();
    if m.control {
        parts.push("Ctrl".to_string());
    }
    if m.alt {
        parts.push("Alt".to_string());
    }
    if m.shift {
        parts.push("Shift".to_string());
    }
    if m.platform {
        parts.push("Super".to_string());
    }
    parts.push(code);
    let s = parts.join("+");
    parse(&s).map(|_| s)
}
