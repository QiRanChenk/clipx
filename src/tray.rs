//! Menu-bar / notification-area icon. Recent items are live-updated in place.

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::settings::Settings;

pub const RECENT: usize = 5;

#[derive(Clone, Debug)]
pub enum TrayCmd {
    OpenHistory,
    OpenFavorites,
    Recent(usize),
    TogglePause,
    ToggleAutoPaste,
    ToggleSensitive,
    ToggleBlur,
    ToggleLaunch,
    Settings,
    Quit,
}

pub struct Tray {
    icon: TrayIcon,
    recent: Vec<MenuItem>,
    recent_ids: Vec<i64>,
    pause: CheckMenuItem,
    auto_paste: CheckMenuItem,
    sensitive: CheckMenuItem,
    blur: CheckMenuItem,
    launch: CheckMenuItem,
    history: MenuItem,
    favorites: MenuItem,
}

/// Draw the 22pt clipboard glyph procedurally (template image: black + alpha).
fn draw_icon(paused: bool) -> Icon {
    let s = 44u32;
    let mut px = vec![0u8; (s * s * 4) as usize];
    let mut put = |x: i32, y: i32, a: u8| {
        if x >= 0 && y >= 0 && (x as u32) < s && (y as u32) < s {
            let i = ((y as u32 * s + x as u32) * 4) as usize;
            px[i + 3] = px[i + 3].max(a);
        }
    };
    let rounded = |px_: f32, py_: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| -> f32 {
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hx, hy) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
        let qx = (px_ - cx).abs() - hx;
        let qy = (py_ - cy).abs() - hy;
        let (ox, oy) = (qx.max(0.0), qy.max(0.0));
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
    };
    for y in 0..s as i32 {
        for x in 0..s as i32 {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // board outline
            let d = rounded(fx, fy, 9.0, 7.0, 35.0, 40.0, 5.0);
            let stroke = 3.4;
            let a_outline = (1.0 - ((d.abs() - stroke / 2.0).max(0.0))).clamp(0.0, 1.0);
            // clip on top
            let dc = rounded(fx, fy, 15.0, 3.0, 29.0, 11.0, 2.5);
            let a_clip = (0.5 - dc).clamp(0.0, 1.0);
            // lines
            let mut a_lines = 0.0f32;
            if !paused {
                for (ly, lx1) in [(19.0f32, 29.0f32), (26.0, 29.0), (33.0, 24.0)] {
                    let dl = rounded(fx, fy, 15.0, ly - 1.5, lx1, ly + 1.5, 1.5);
                    a_lines = a_lines.max((0.5 - dl).clamp(0.0, 1.0));
                }
            } else {
                for lx in [18.0f32, 26.0] {
                    let dl = rounded(fx, fy, lx - 1.8, 18.0, lx + 1.8, 33.0, 1.8);
                    a_lines = a_lines.max((0.5 - dl).clamp(0.0, 1.0));
                }
            }
            let a = a_outline.max(a_clip).max(a_lines);
            if a > 0.0 {
                put(x, y, (a * 255.0) as u8);
            }
        }
    }
    Icon::from_rgba(px, s, s).expect("tray icon")
}

impl Tray {
    pub fn new(settings: &Settings, recent: &[(i64, String)], tx: async_channel::Sender<TrayCmd>) -> anyhow::Result<Self> {
        let menu = Menu::new();
        let head = MenuItem::with_id("head", crate::tr!("最近复制", "Recent"), false, None);
        menu.append(&head)?;
        let mut items = Vec::new();
        for i in 0..RECENT {
            let it = MenuItem::with_id(format!("recent-{i}"), "", false, None);
            menu.append(&it)?;
            items.push(it);
        }
        menu.append(&PredefinedMenuItem::separator())?;
        let hk = |s: &str| {
            let p = crate::hotkey::display_parts(s);
            if p.is_empty() { String::new() } else { format!("    {}", p.join("")) }
        };
        let history = MenuItem::with_id("history", format!("{}{}", crate::tr!("打开历史", "Open History"), hk(&settings.hotkey_history)), true, None);
        let favorites = MenuItem::with_id("favorites", format!("{}{}", crate::tr!("打开收藏", "Open Favorites"), hk(&settings.hotkey_favorites)), true, None);
        menu.append(&history)?;
        menu.append(&favorites)?;
        menu.append(&PredefinedMenuItem::separator())?;
        let pause = CheckMenuItem::with_id("pause", crate::tr!("暂停记录", "Pause Recording"), true, settings.paused, None);
        menu.append(&pause)?;
        let quick = Submenu::new(crate::tr!("快速设置", "Quick Settings"), true);
        let auto_paste = CheckMenuItem::with_id("auto_paste", crate::tr!("选中后自动粘贴", "Auto Paste on Select"), true, settings.auto_paste, None);
        let sensitive = CheckMenuItem::with_id("sensitive", crate::tr!("跳过密码类内容", "Skip Passwords"), true, settings.skip_sensitive, None);
        let blur = CheckMenuItem::with_id("blur", crate::tr!("毛玻璃背景", "Translucent Background"), true, settings.blur, None);
        let launch = CheckMenuItem::with_id("launch", crate::tr!("开机自启", "Launch at Login"), true, settings.launch_at_login, None);
        quick.append(&auto_paste)?;
        quick.append(&sensitive)?;
        quick.append(&blur)?;
        quick.append(&launch)?;
        menu.append(&quick)?;
        menu.append(&MenuItem::with_id("settings", crate::tr!("设置…", "Settings…"), true, None))?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&MenuItem::with_id("quit", crate::tr!("退出 clipx", "Quit clipx"), true, None))?;

        let icon = TrayIconBuilder::new()
            .with_icon(draw_icon(settings.paused))
            .with_icon_as_template(true)
            .with_tooltip("clipx")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;

        let tx2 = tx.clone();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            let id: &MenuId = &e.id;
            let cmd = match id.as_ref() {
                "history" => Some(TrayCmd::OpenHistory),
                "favorites" => Some(TrayCmd::OpenFavorites),
                "pause" => Some(TrayCmd::TogglePause),
                "auto_paste" => Some(TrayCmd::ToggleAutoPaste),
                "sensitive" => Some(TrayCmd::ToggleSensitive),
                "blur" => Some(TrayCmd::ToggleBlur),
                "launch" => Some(TrayCmd::ToggleLaunch),
                "settings" => Some(TrayCmd::Settings),
                "quit" => Some(TrayCmd::Quit),
                other => other.strip_prefix("recent-").and_then(|n| n.parse().ok()).map(TrayCmd::Recent),
            };
            if let Some(c) = cmd {
                let _ = tx2.send_blocking(c);
            }
        }));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                let _ = tx.send_blocking(TrayCmd::OpenHistory);
            }
        }));

        let mut tray = Self {
            icon,
            recent: items,
            recent_ids: vec![],
            pause,
            auto_paste,
            sensitive,
            blur,
            launch,
            history,
            favorites,
        };
        tray.set_recent(recent);
        Ok(tray)
    }

    pub fn set_recent(&mut self, recent: &[(i64, String)]) {
        self.recent_ids = recent.iter().map(|r| r.0).collect();
        for (i, item) in self.recent.iter().enumerate() {
            match recent.get(i) {
                Some((_, label)) => {
                    item.set_text(label);
                    item.set_enabled(true);
                }
                None => {
                    item.set_text(if i == 0 { crate::tr!("（暂无）", "(empty)") } else { "" });
                    item.set_enabled(false);
                }
            }
        }
    }

    pub fn recent_id(&self, ix: usize) -> Option<i64> {
        self.recent_ids.get(ix).copied()
    }

    pub fn sync(&self, s: &Settings) {
        self.pause.set_checked(s.paused);
        self.auto_paste.set_checked(s.auto_paste);
        self.sensitive.set_checked(s.skip_sensitive);
        self.blur.set_checked(s.blur);
        self.launch.set_checked(s.launch_at_login);
        let hk = |x: &str| {
            let p = crate::hotkey::display_parts(x);
            if p.is_empty() { String::new() } else { format!("    {}", p.join("")) }
        };
        self.history.set_text(format!("{}{}", crate::tr!("打开历史", "Open History"), hk(&s.hotkey_history)));
        self.favorites.set_text(format!("{}{}", crate::tr!("打开收藏", "Open Favorites"), hk(&s.hotkey_favorites)));
        let _ = self.icon.set_icon_with_as_template(Some(draw_icon(s.paused)), true);
    }
}
