//! Application state and orchestration: windows, hotkeys, tray, capture loop.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicI64;
use std::time::Duration;

use gpui::*;
use gpui_component::Root;
use parking_lot::RwLock;

use crate::capture::{self, CaptureEvent, CaptureShared};
use crate::db::Db;
use crate::hotkey::{HotkeyAction, Hotkeys};
use crate::model::Kind;
use crate::platform;
use crate::settings::{PopupPosition, Settings};
use crate::theme;
use crate::tray::{Tray, TrayCmd};
use crate::ui::onboarding::Onboarding;
use crate::ui::panel::{COMPACT_W, EXPANDED_W, PANEL_H, Panel, Tab};
use crate::ui::settings_view::SettingsView;
use crate::ui::toast::Toast;

const DEFAULT_IPC_PORT: u16 = 47_329;

/// `CLIPX_IPC_PORT` lets a test instance run beside the installed app.
pub fn ipc_port() -> u16 {
    std::env::var("CLIPX_IPC_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_IPC_PORT)
}

pub struct AppState {
    pub db: Db,
    pub shared: Arc<CaptureShared>,
    pub dir: PathBuf,
    hotkeys: Hotkeys,
    tray: Option<Tray>,
    panel: Option<(WindowHandle<Root>, WeakEntity<Panel>)>,
    settings_win: Option<AnyWindowHandle>,
    onboard_win: Option<AnyWindowHandle>,
    toast_win: Option<AnyWindowHandle>,
    toast_task: Option<Task<()>>,
    tray_tx: async_channel::Sender<TrayCmd>,
    pub hotkey_errors: Vec<HotkeyAction>,
    pub hotkeys_suspended: bool,
    captures_since_cleanup: u32,
    pub last_pin: Option<AnyWindowHandle>,
    pins: Vec<(i64, bool, AnyWindowHandle)>,
    viewer: Option<AnyWindowHandle>,
    viewer_pending: bool,
}

impl Global for AppState {}

pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("CLIPX_DATA_DIR") {
        return PathBuf::from(d);
    }
    directories::ProjectDirs::from("app", "clipx", "clipx")
        .map(|p| p.data_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("clipx"))
}

/// If another instance is running, forward the command to it and return true.
pub fn forward_to_running_instance(cmd: &str) -> bool {
    match TcpStream::connect_timeout(&([127, 0, 0, 1], ipc_port()).into(), Duration::from_millis(300)) {
        Ok(mut s) => {
            let _ = writeln!(s, "{cmd}");
            true
        }
        Err(_) => false,
    }
}

fn spawn_ipc(tx: async_channel::Sender<(String, TcpStream)>) {
    let Ok(listener) = TcpListener::bind(("127.0.0.1", ipc_port())) else {
        log::warn!("ipc port busy");
        return;
    };
    std::thread::Builder::new()
        .name("ipc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut line = String::new();
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let Ok(reader_stream) = stream.try_clone() else { continue };
                if BufReader::new(reader_stream).read_line(&mut line).is_ok() {
                    let _ = tx.send_blocking((line.trim().to_string(), stream));
                }
            }
        })
        .ok();
}

pub fn settings(cx: &App) -> Settings {
    cx.global::<AppState>().shared.settings.read().clone()
}

pub fn settings_ref(cx: &App) -> Settings {
    settings(cx)
}

fn hotkey_bindings(s: &Settings) -> Vec<(String, HotkeyAction)> {
    vec![
        (s.hotkey_history.clone(), HotkeyAction::History),
        (s.hotkey_favorites.clone(), HotkeyAction::Favorites),
        (s.hotkey_pause.clone(), HotkeyAction::Pause),
    ]
}

fn apply_autostart(enabled: bool) {
    let Ok(exe) = std::env::current_exe() else { return };
    let path = exe.to_string_lossy().to_string();
    let al = auto_launch::AutoLaunchBuilder::new()
        .set_app_name("clipx")
        .set_app_path(&path)
        .set_use_launch_agent(true)
        .build();
    match al {
        Ok(al) => {
            let res = if enabled { al.enable() } else { al.disable() };
            if let Err(e) = res {
                log::warn!("autostart: {e}");
            }
        }
        Err(e) => log::warn!("autostart: {e}"),
    }
}

pub fn init(cx: &mut App) -> anyhow::Result<()> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let s = Settings::load(&dir);
    crate::i18n::set_english(s.english());
    theme::apply(cx, s.theme, s.accent, s.blur);

    let db = Db::open(&dir)?;
    if let Err(e) = db.enforce_retention(s.max_items, s.max_days) {
        log::warn!("retention: {e}");
    }

    let shared = Arc::new(CaptureShared {
        settings: RwLock::new(s.clone()),
        // the watcher reports the current clipboard once at start; that is not a new copy
        ignore_until: AtomicI64::new(crate::db::now_ms() + 1500),
        locked: Default::default(),
        dir: dir.clone(),
        own_key: platform::own_app_key(),
    });

    let (cap_tx, cap_rx) = async_channel::unbounded::<CaptureEvent>();
    let (hk_tx, hk_rx) = async_channel::unbounded::<global_hotkey::GlobalHotKeyEvent>();
    let (tray_tx, tray_rx) = async_channel::unbounded::<TrayCmd>();
    let (ipc_tx, ipc_rx) = async_channel::unbounded::<(String, TcpStream)>();

    capture::spawn_watcher(shared.clone(), cap_tx);
    spawn_ipc(ipc_tx);

    global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(move |e| {
        let _ = hk_tx.send_blocking(e);
    }));
    let mut hotkeys = Hotkeys::new();
    let hotkey_errors = hotkeys.register(&hotkey_bindings(&s));

    let recent = recent_for_tray(&db);
    let tray = match Tray::new(&s, &recent, tray_tx.clone()) {
        Ok(t) => Some(t),
        Err(e) => {
            log::error!("tray: {e}");
            None
        }
    };

    cx.set_global(AppState {
        db,
        shared,
        dir,
        hotkeys,
        tray,
        panel: None,
        settings_win: None,
        onboard_win: None,
        toast_win: None,
        toast_task: None,
        tray_tx,
        hotkey_errors,
        hotkeys_suspended: false,
        captures_since_cleanup: 0,
        last_pin: None,
        pins: Vec::new(),
        viewer: None,
        viewer_pending: false,
    });

    if s.launch_at_login {
        apply_autostart(true);
    }

    cx.spawn(async move |cx| {
        while let Ok(CaptureEvent::New(c)) = cap_rx.recv().await {
            cx.update(|cx| on_capture(c, cx));
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok(e) = hk_rx.recv().await {
            cx.update(|cx| {
                let action = cx.global::<AppState>().hotkeys.action_for(e.id(), e.state());
                if cx.global::<AppState>().hotkeys_suspended {
                    return;
                }
                match action {
                    Some(HotkeyAction::History) => open_panel(Tab::History, cx),
                    Some(HotkeyAction::Favorites) => open_panel(Tab::Favorites, cx),
                    Some(HotkeyAction::Pause) => toggle_pause(cx),
                    None => {}
                }
            });
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok(cmd) = tray_rx.recv().await {
            cx.update(|cx| on_tray(cmd, cx));
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok((cmd, mut stream)) = ipc_rx.recv().await {
            cx.update(|cx| match cmd.as_str() {
                "favorites" => open_panel(Tab::Favorites, cx),
                "settings" => open_settings(cx),
                "quit" => cx.quit(),
                // status: is the panel open and does it hold keyboard focus? (used by tests)
                "status" => {
                    let key = cx
                        .global::<AppState>()
                        .panel
                        .clone()
                        .and_then(|(h, _)| h.update(cx, |_, w, _| w.is_window_active()).ok())
                        .unwrap_or(false);
                    let open = cx.global::<AppState>().panel.is_some();
                    let pins = settings(cx).pins.len();
                    let _ = writeln!(stream, "panel={} key={} pins={}", open as u8, key as u8, pins);
                }
                c if c.starts_with("test") && std::env::var("CLIPX_TEST").is_ok() => {
                    let out = test_cmd(c, cx);
                    let _ = writeln!(stream, "{out}");
                }
                "history" | "" => open_panel(Tab::History, cx),
                other => log::warn!("ignored ipc command: {other}"),
            });
        }
    })
    .detach();
    // hourly retention
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(3600)).await;
            cx.update(|cx| {
                let s = settings(cx);
                let _ = cx.global::<AppState>().db.enforce_retention(s.max_items, s.max_days);
                refresh_tray(cx);
            });
        }
    })
    .detach();

    restore_pins(cx);

    // macOS only lists an app under Privacy → Accessibility after it asks once;
    // the prompt also adds clipx to that list so the user can just flip the switch.
    if platform::needs_accessibility() && s.auto_paste && !platform::accessibility_trusted(false) {
        platform::accessibility_trusted(true);
    }

    if !s.onboarded || (platform::needs_accessibility() && !platform::accessibility_trusted(false) && s.auto_paste) {
        open_onboarding(cx);
    }
    Ok(())
}

fn recent_for_tray(db: &Db) -> Vec<(i64, String)> {
    db.recent_previews(crate::tray::RECENT).into_iter().map(|(id, _, label)| (id, label)).collect()
}

pub fn refresh_tray(cx: &mut App) {
    let recent = recent_for_tray(&cx.global::<AppState>().db);
    if let Some(t) = cx.global_mut::<AppState>().tray.as_mut() {
        t.set_recent(&recent);
    }
}

fn on_capture(mut c: crate::model::Capture, cx: &mut App) {
    let s = settings(cx);
    if !capture::attach_app(&mut c, &cx.global::<AppState>().shared) {
        if let Some(img) = &c.image {
            if cx.global::<AppState>().db.content_hash_exists(&c.hash) == false {
                let _ = std::fs::remove_file(cx.global::<AppState>().db.images_dir().join(img));
                if let Some(t) = &c.thumb {
                    let _ = std::fs::remove_file(cx.global::<AppState>().db.thumbs_dir().join(t));
                }
            }
        }
        return;
    }
    let state = cx.global_mut::<AppState>();
    if let Err(e) = state.db.insert_capture(&c) {
        log::error!("insert capture: {e}");
        return;
    }
    state.captures_since_cleanup += 1;
    if state.captures_since_cleanup >= 50 {
        state.captures_since_cleanup = 0;
        let _ = state.db.enforce_retention(s.max_items, s.max_days);
    }
    data_changed(cx);
}

/// Something in the database changed: refresh the open panel and the tray.
/// Deferred: callers are often inside the panel's own update, and re-entering
/// an entity that is being updated aborts the process.
pub fn data_changed(cx: &mut App) {
    cx.defer(|cx| {
        refresh_tray(cx);
        if let Some((_, weak)) = cx.global::<AppState>().panel.clone() {
            let _ = weak.update(cx, |p, cx| p.reload(cx));
        }
        if let Some(w) = cx.global::<AppState>().settings_win {
            let _ = w.update(cx, |_, window, _| window.refresh());
        }
    });
}

fn on_tray(cmd: TrayCmd, cx: &mut App) {
    match cmd {
        TrayCmd::OpenHistory => open_panel(Tab::History, cx),
        TrayCmd::OpenFavorites => open_panel(Tab::Favorites, cx),
        TrayCmd::Recent(i) => {
            let id = cx.global::<AppState>().tray.as_ref().and_then(|t| t.recent_id(i));
            if let Some(id) = id {
                let kind = cx
                    .global::<AppState>()
                    .db
                    .recent_previews(crate::tray::RECENT)
                    .into_iter()
                    .find(|r| r.0 == id)
                    .map(|r| r.1)
                    .unwrap_or(Kind::Text);
                paste(id, false, kind, PasteOpts { copy_only: true, ..Default::default() }, cx);
            }
        }
        TrayCmd::TogglePause => toggle_pause(cx),
        TrayCmd::ToggleAutoPaste => update_settings(cx, |s| s.auto_paste = !s.auto_paste),
        TrayCmd::ToggleSensitive => update_settings(cx, |s| s.skip_sensitive = !s.skip_sensitive),
        TrayCmd::ToggleBlur => update_settings(cx, |s| s.blur = !s.blur),
        TrayCmd::ToggleLaunch => update_settings(cx, |s| s.launch_at_login = !s.launch_at_login),
        TrayCmd::Settings => open_settings(cx),
        TrayCmd::Quit => cx.quit(),
    }
}

pub fn toggle_pause(cx: &mut App) {
    update_settings(cx, |s| s.paused = !s.paused);
}

pub fn remember_expanded(expanded: bool, cx: &mut App) {
    update_settings(cx, |s| s.preview_default = expanded);
}

/// Mutate settings, persist, and apply every side effect that changed.
pub fn update_settings(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    let (old, new) = {
        let state = cx.global::<AppState>();
        let mut guard = state.shared.settings.write();
        let old = guard.clone();
        f(&mut guard);
        (old, guard.clone())
    };
    new.save(&cx.global::<AppState>().dir);

    if old.english() != new.english() || old.language != new.language {
        crate::i18n::set_english(new.english());
        // rebuild the tray so every label is re-translated
        let recent = recent_for_tray(&cx.global::<AppState>().db);
        let tx = cx.global::<AppState>().tray_tx.clone();
        cx.global_mut::<AppState>().tray = None;
        match Tray::new(&new, &recent, tx) {
            Ok(t) => cx.global_mut::<AppState>().tray = Some(t),
            Err(e) => log::error!("tray: {e}"),
        }
    }
    if old.theme != new.theme || old.accent != new.accent || old.blur != new.blur {
        theme::apply(cx, new.theme, new.accent, new.blur);
    }
    if old.hotkey_history != new.hotkey_history
        || old.hotkey_favorites != new.hotkey_favorites
        || old.hotkey_pause != new.hotkey_pause
    {
        let errs = cx.global_mut::<AppState>().hotkeys.register(&hotkey_bindings(&new));
        cx.global_mut::<AppState>().hotkey_errors = errs;
    }
    if old.launch_at_login != new.launch_at_login {
        apply_autostart(new.launch_at_login);
    }
    if old.max_items != new.max_items || old.max_days != new.max_days {
        let _ = cx.global::<AppState>().db.enforce_retention(new.max_items, new.max_days);
    }
    if let Some(t) = cx.global::<AppState>().tray.as_ref() {
        t.sync(&new);
    }
    // repaint every open window
    for w in cx.windows() {
        let _ = w.update(cx, |_, window, _| window.refresh());
    }
    if old.max_items != new.max_items || old.max_days != new.max_days {
        data_changed(cx);
    }
}

pub fn suspend_hotkeys(suspend: bool, cx: &mut App) {
    let s = settings(cx);
    let state = cx.global_mut::<AppState>();
    state.hotkeys_suspended = suspend;
    if suspend {
        state.hotkeys.unregister_all();
    } else {
        state.hotkey_errors = state.hotkeys.register(&hotkey_bindings(&s));
    }
}

/// Place a `w×h` window next to an anchor rect (caret / pointer), flipping above
/// when there is no room below and keeping it inside the display.
fn place_near(cx: &App, a: platform::Anchor, w: f32, h: f32) -> Option<(std::rc::Rc<dyn PlatformDisplay>, Bounds<Pixels>)> {
    let display = cx.find_display(DisplayId::new(a.display)).or_else(|| cx.primary_display())?;
    let db = display.bounds();
    let (left, top) = if cfg!(target_os = "macos") { (0.0, 0.0) } else { (f32::from(db.origin.x), f32::from(db.origin.y)) };
    let right = left + f32::from(db.size.width);
    let bottom = top + f32::from(db.size.height);
    let margin = 8.0;
    let mut x = a.x - 18.0;
    let mut y = a.y + a.h + 6.0;
    if y + h > bottom - margin - 40.0 {
        y = a.y - h - 6.0;
    }
    // leave room for the preview to expand to the right
    let max_w = w.max(crate::ui::panel::EXPANDED_W);
    x = x.min(right - max_w.min(right - left - 2.0 * margin) - margin).max(left + margin);
    y = y.clamp(top + margin + 24.0, (bottom - h - margin).max(top + margin));
    Some((display, Bounds { origin: point(px(x), px(y)), size: size(px(w), px(h)) }))
}

fn target_display(cx: &App, pos: PopupPosition) -> Option<std::rc::Rc<dyn PlatformDisplay>> {
    let by_cursor = || platform::cursor_display_id().and_then(|id| cx.find_display(DisplayId::new(id)));
    match pos {
        PopupPosition::CursorScreen | PopupPosition::Caret => by_cursor().or_else(|| cx.primary_display()),
        PopupPosition::PrimaryScreen => cx.primary_display(),
    }
}

fn place(display: &dyn PlatformDisplay, w: f32, h: f32, top_ratio: f32) -> Bounds<Pixels> {
    let db = display.bounds();
    let dw = f32::from(db.size.width);
    let dh = f32::from(db.size.height);
    let x = ((dw - w) / 2.0).max(0.0);
    let y = (dh * top_ratio).min((dh - h - 40.0).max(0.0));
    let rel = point(px(x), px(y));
    let origin = if cfg!(target_os = "macos") { rel } else { db.origin + rel };
    Bounds { origin, size: size(px(w), px(h)) }
}

fn background(blur: bool) -> WindowBackgroundAppearance {
    if blur { WindowBackgroundAppearance::Blurred } else { WindowBackgroundAppearance::Transparent }
}

pub fn open_panel(tab: Tab, cx: &mut App) {
    if let Some((handle, weak)) = cx.global::<AppState>().panel.clone() {
        let alive = handle
            .update(cx, |_, window, cx| {
                let same = weak.read_with(cx, |p, _| p.tab == tab).unwrap_or(true);
                if same {
                    window.remove_window();
                } else {
                    let _ = weak.update(cx, |p, cx| {
                        p.switch_tab(tab, window, cx);
                        p.focus_search(window, cx);
                    });
                }
                same
            })
            .ok();
        match alive {
            Some(true) => {
                cx.global_mut::<AppState>().panel = None;
                return;
            }
            Some(false) => return,
            None => cx.global_mut::<AppState>().panel = None,
        }
    }
    let s = settings(cx);
    theme::apply(cx, s.theme, s.accent, s.blur);
    platform::remember_foreground();
    let expanded = s.preview_default;
    let w = if expanded { EXPANDED_W } else { COMPACT_W };
    let near = if s.popup_position == PopupPosition::Caret {
        platform::caret_anchor().or_else(platform::pointer_anchor).and_then(|a| place_near(cx, a, w, PANEL_H))
    } else {
        None
    };
    let (display, bounds) = match near {
        Some(v) => v,
        None => {
            let Some(display) = target_display(cx, s.popup_position) else { return };
            let b = place(display.as_ref(), w, PANEL_H, 0.2);
            (display, b)
        }
    };
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display.id()),
        window_background: background(s.blur),
        app_id: Some("clipx".into()),
        ..Default::default()
    };
    let mut weak_panel = None;
    let res = cx.open_window(opts, |window, cx| {
        let panel = cx.new(|cx| Panel::new(tab, expanded, window, cx));
        panel.update(cx, |p, cx| p.focus_search(window, cx));
        weak_panel = Some(panel.downgrade());
        cx.new(|cx| Root::new(panel, window, cx))
    });
    match res {
        Ok(handle) => {
            if let Some(w) = weak_panel {
                cx.global_mut::<AppState>().panel = Some((handle, w));
            }
            #[cfg(windows)]
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        }
        Err(e) => log::error!("open panel: {e}"),
    }
}

/// Close the panel. Deferred: this is often called from inside the panel's own
/// event handlers, where the window is borrowed and can't be removed directly.
pub fn close_panel(cx: &mut App) {
    close_viewer(false, cx);
    if let Some((handle, _)) = cx.global_mut::<AppState>().panel.take() {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        });
    }
}

pub fn panel_open(cx: &App) -> bool {
    cx.global::<AppState>().panel.is_some()
}

#[derive(Clone, Copy, Default)]
pub struct PasteOpts {
    pub plain: bool,
    pub copy_only: bool,
    /// Keep the source window open (pinned panel, sticky note).
    pub keep_open: bool,
    pub source: Option<AnyWindowHandle>,
}

/// Write an item to the clipboard and (unless `copy_only`) paste it into the
/// previously focused app, falling back to a toast when that is not possible.
pub fn paste(id: i64, fav: bool, kind: Kind, opts: PasteOpts, cx: &mut App) {
    let s = settings(cx);
    let state = cx.global::<AppState>();
    let content = match state.db.content(id, fav) {
        Ok(c) => c,
        Err(e) => {
            log::error!("load content: {e}");
            return;
        }
    };
    if let Err(e) = capture::write_clipboard(&state.shared, kind, &content, opts.plain) {
        log::error!("write clipboard: {e}");
        if !opts.keep_open {
            close_panel(cx);
        }
        show_toast(crate::tr!("写入剪贴板失败", "Failed to write clipboard").into(), cx);
        return;
    }
    let _ = state.db.mark_pasted(id, fav, s.move_to_top);
    if opts.keep_open {
        if let Some(w) = opts.source {
            let _ = w.update(cx, |_, window, _| platform::yield_focus(window));
        }
    } else {
        close_panel(cx);
    }
    data_changed(cx);
    if opts.copy_only || !s.auto_paste {
        show_toast(crate::tr!("已复制到剪贴板", "Copied to clipboard").into(), cx);
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(40)).await;
        cx.update(|_| platform::restore_foreground());
        // Wait until clipx really gave up keyboard focus, so ⌘V can't land in our own window.
        for _ in 0..30 {
            cx.background_executor().timer(Duration::from_millis(20)).await;
            if platform::focus_released() {
                break;
            }
        }
        cx.background_executor().timer(Duration::from_millis(30)).await;
        cx.update(|cx| {
            if !platform::focus_released() {
                show_toast(crate::platform::PasteBlock::NoTarget.message().into(), cx);
                return;
            }
            match platform::can_paste() {
                Ok(()) => platform::simulate_paste(),
                Err(b) => show_toast(b.message().into(), cx),
            }
        });
    })
    .detach();
}

// ---------------- large viewer ----------------

pub fn viewer_active(cx: &App) -> bool {
    let st = cx.global::<AppState>();
    st.viewer.is_some() || st.viewer_pending
}

/// Open the large viewer (zoomable image / scrollable text) for an item.
pub fn open_viewer(id: i64, fav: bool, cx: &mut App) {
    close_viewer(false, cx);
    let state = cx.global::<AppState>();
    let Some(row) = state.db.row(id, fav) else { return };
    if row.kind == Kind::Files {
        return;
    }
    let Ok(content) = state.db.content(id, fav) else { return };
    let panel = state.panel.clone();
    let (display, sf) = panel
        .as_ref()
        .and_then(|(h, _)| h.update(cx, |_, w, cx| (w.display(cx), w.scale_factor())).ok())
        .unwrap_or((None, 1.0));
    let Some(display) = display.or_else(|| target_display(cx, PopupPosition::CursorScreen)) else { return };
    let db = display.bounds();
    let (dw, dh) = (f32::from(db.size.width), f32::from(db.size.height));
    let (w, h) = if row.kind == Kind::Image {
        let sf = sf.max(1.0);
        let (nw, nh) = (row.width as f32 / sf, row.height as f32 / sf);
        ((nw + 48.0).clamp(600.0, dw * 0.85), (nh + 48.0 + crate::ui::viewer::BAR_H).clamp(320.0, dh * 0.85))
    } else {
        (760f32.min(dw * 0.85), 600f32.min(dh * 0.85))
    };
    let bounds = place(display.as_ref(), w, h, ((dh - h) / 2.0 / dh).max(0.05));
    let s = settings(cx);
    // mark active before the window opens: the panel loses focus during open_window
    cx.global_mut::<AppState>().viewer_pending = true;
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display.id()),
        window_background: background(s.blur),
        app_id: Some("clipx".into()),
        ..Default::default()
    };
    match cx.open_window(opts, |window, cx| {
        let view = cx.new(|cx| crate::ui::viewer::Viewer::new(row.clone(), content.clone(), window, cx));
        cx.new(|cx| Root::new(view, window, cx))
    }) {
        Ok(h) => {
            cx.global_mut::<AppState>().viewer = Some(h.into());
            // Trackpad gestures (pinch) are only delivered to the active app, and our
            // panels are non-activating — so make clipx active while the viewer is up.
            #[cfg(target_os = "macos")]
            cx.activate(true);
        }
        Err(e) => log::error!("open viewer: {e}"),
    }
    cx.global_mut::<AppState>().viewer_pending = false;
}

/// Close the viewer; with `refocus` keyboard focus goes back to the panel.
pub fn close_viewer(refocus: bool, cx: &mut App) {
    let Some(h) = cx.global_mut::<AppState>().viewer.take() else { return };
    let panel = cx.global::<AppState>().panel.clone();
    cx.defer(move |cx| {
        let _ = h.update(cx, |_, window, _| window.remove_window());
        if refocus {
            // hand activation back to the user's app; the panel can stay key without it.
            // Activation is asynchronous, so re-key the panel once it has settled.
            platform::restore_foreground();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_millis(150)).await;
                cx.update(|cx| {
                    if let Some((ph, weak)) = panel {
                        let _ = ph.update(cx, |_, window, cx| {
                            window.activate_window();
                            let _ = weak.update(cx, |p, cx| p.focus_search(window, cx));
                        });
                    }
                });
            })
            .detach();
        }
    });
}

/// The viewer lost focus. If it went back to the panel keep the panel;
/// if the user clicked into another app, hide everything (unless pinned).
pub fn viewer_lost_focus(cx: &mut App) {
    close_viewer(false, cx);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(150)).await;
        cx.update(|cx| {
            let Some((ph, weak)) = cx.global::<AppState>().panel.clone() else { return };
            let active = ph.update(cx, |_, w, _| w.is_window_active()).unwrap_or(false);
            let pinned = weak.read_with(cx, |p, _| p.pinned).unwrap_or(false);
            if !active && !pinned {
                close_panel(cx);
            }
        });
    })
    .detach();
}

// ---------------- sticky notes ----------------

const PIN_W: f32 = 260.;

pub fn pin_height(kind: Kind) -> f32 {
    if kind == Kind::Image { 178. } else { 150. }
}

/// Open a floating sticky note for an item at `origin` (gpui coordinates of `display`).
pub fn open_pin(id: i64, fav: bool, display: Option<u64>, origin: Option<Point<Pixels>>, cx: &mut App) {
    let Some(row) = cx.global::<AppState>().db.row(id, fav) else { return };
    // one note per item: re-pinning moves it
    let old: Vec<AnyWindowHandle> = {
        let st = cx.global_mut::<AppState>();
        let (same, keep): (Vec<_>, Vec<_>) = st.pins.drain(..).partition(|p| p.0 == id && p.1 == fav);
        st.pins = keep;
        same.into_iter().map(|p| p.2).collect()
    };
    for w in old {
        let _ = w.update(cx, |_, window, _| window.remove_window());
    }
    let s = settings(cx);
    let h = pin_height(row.kind);
    let disp = display
        .and_then(|d| cx.find_display(DisplayId::new(d)))
        .or_else(|| target_display(cx, PopupPosition::CursorScreen));
    let Some(disp) = disp else { return };
    let origin = origin.unwrap_or_else(|| {
        let b = place(disp.as_ref(), PIN_W, h, 0.3);
        b.origin
    });
    // keep the note fully on screen
    let db = disp.bounds();
    let (left, top) = if cfg!(target_os = "macos") { (0.0, 0.0) } else { (f32::from(db.origin.x), f32::from(db.origin.y)) };
    let right = left + f32::from(db.size.width);
    let bottom = top + f32::from(db.size.height);
    let ox = f32::from(origin.x).min(right - PIN_W - 8.0).max(left + 8.0);
    let oy = f32::from(origin.y).min(bottom - h - 8.0).max(top + 30.0);
    let origin = point(px(ox), px(oy));
    let bounds = Bounds { origin, size: size(px(PIN_W), px(h)) };
    let display_id = disp.id();
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display_id),
        window_background: background(s.blur),
        app_id: Some("clipx".into()),
        ..Default::default()
    };
    match cx.open_window(opts, |window, cx| {
        platform::make_no_activate(window);
        let view = cx.new(|cx| crate::ui::pin::PinView::new(row.clone(), window, cx));
        cx.new(|cx| Root::new(view, window, cx))
    }) {
        Ok(h) => {
            cx.global_mut::<AppState>().last_pin = Some(h.into());
            cx.global_mut::<AppState>().pins.push((id, fav, h.into()));
            let st = crate::settings::PinState {
                id,
                fav,
                display: Some(u64::from(display_id)),
                x: f32::from(origin.x),
                y: f32::from(origin.y),
            };
            update_settings(cx, move |s| {
                s.pins.retain(|p| !(p.id == st.id && p.fav == st.fav));
                s.pins.push(st);
            });
        }
        Err(e) => log::error!("open pin: {e}"),
    }
}

pub fn pin_moved(id: i64, fav: bool, display: Option<u64>, origin: Point<Pixels>, cx: &mut App) {
    let state = cx.global::<AppState>();
    let mut s = state.shared.settings.write();
    if let Some(p) = s.pins.iter_mut().find(|p| p.id == id && p.fav == fav) {
        p.x = f32::from(origin.x);
        p.y = f32::from(origin.y);
        p.display = display;
    }
    s.save(&state.dir);
}

pub fn pin_closed(id: i64, fav: bool, cx: &mut App) {
    cx.global_mut::<AppState>().pins.retain(|p| !(p.0 == id && p.1 == fav));
    update_settings(cx, move |s| s.pins.retain(|p| !(p.id == id && p.fav == fav)));
}

fn restore_pins(cx: &mut App) {
    let pins = settings(cx).pins;
    let mut alive = Vec::new();
    for p in pins {
        if cx.global::<AppState>().db.row(p.id, p.fav).is_some() {
            alive.push(p);
        }
    }
    update_settings(cx, |s| s.pins.clear());
    for p in alive {
        open_pin(p.id, p.fav, p.display, Some(point(px(p.x), px(p.y))), cx);
    }
}

pub fn show_toast(msg: SharedString, cx: &mut App) {
    if let Some(w) = cx.global_mut::<AppState>().toast_win.take() {
        let _ = w.update(cx, |_, window, _| window.remove_window());
    }
    let s = settings(cx);
    let Some(display) = target_display(cx, s.popup_position) else { return };
    let width = 40.0 + msg.chars().count() as f32 * 13.0;
    let width = width.clamp(220.0, 520.0);
    let bounds = place(display.as_ref(), width, 44.0, 0.82);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display.id()),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    match cx.open_window(opts, |_, cx| cx.new(|_| Toast { msg })) {
        Ok(h) => {
            let any: AnyWindowHandle = h.into();
            cx.global_mut::<AppState>().toast_win = Some(any);
            let task = cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_millis(2500)).await;
                cx.update(|cx| {
                    let _ = any.update(cx, |_, window, _| window.remove_window());
                    let st = cx.global_mut::<AppState>();
                    if st.toast_win == Some(any) {
                        st.toast_win = None;
                    }
                });
            });
            cx.global_mut::<AppState>().toast_task = Some(task);
        }
        Err(e) => log::error!("toast: {e}"),
    }
}

fn normal_window_options(cx: &App, w: f32, h: f32, title: &str) -> WindowOptions {
    let display = target_display(cx, PopupPosition::CursorScreen);
    let bounds = match &display {
        Some(d) => place(d.as_ref(), w, h, 0.16),
        None => Bounds::centered(None, size(px(w), px(h)), cx),
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.to_string().into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(13.))),
        }),
        focus: true,
        show: true,
        kind: WindowKind::Normal,
        is_movable: true,
        is_resizable: false,
        is_minimizable: true,
        display_id: display.map(|d| d.id()),
        window_background: WindowBackgroundAppearance::Opaque,
        app_id: Some("clipx".into()),
        ..Default::default()
    }
}

pub fn open_settings(cx: &mut App) {
    if let Some(w) = cx.global::<AppState>().settings_win {
        if w.update(cx, |_, window, _| window.activate_window()).is_ok() {
            cx.activate(true);
            return;
        }
    }
    let opts = normal_window_options(cx, 680., 540., crate::tr!("clipx 设置", "clipx Settings"));
    match cx.open_window(opts, |window, cx| {
        let view = cx.new(|cx| SettingsView::new(window, cx));
        cx.new(|cx| Root::new(view, window, cx))
    }) {
        Ok(h) => {
            cx.global_mut::<AppState>().settings_win = Some(h.into());
            cx.activate(true);
        }
        Err(e) => log::error!("settings window: {e}"),
    }
}

pub fn open_onboarding(cx: &mut App) {
    if let Some(w) = cx.global::<AppState>().onboard_win {
        if w.update(cx, |_, window, _| window.activate_window()).is_ok() {
            cx.activate(true);
            return;
        }
    }
    let h = if platform::needs_accessibility() { 560. } else { 480. };
    let opts = normal_window_options(cx, 520., h, crate::tr!("欢迎使用 clipx", "Welcome to clipx"));
    match cx.open_window(opts, |window, cx| {
        let view = cx.new(|cx| Onboarding::new(window, cx));
        cx.new(|cx| Root::new(view, window, cx))
    }) {
        Ok(h) => {
            cx.global_mut::<AppState>().onboard_win = Some(h.into());
            cx.activate(true);
        }
        Err(e) => log::error!("onboarding window: {e}"),
    }
}

/// Test driver (only with CLIPX_TEST set): synthesizes input *inside* a clipx
/// window, so nothing ever reaches other applications.
/// `test[@panel|@pin|@settings] key cmd-d | type text | click x y [n] [cmd|shift] | rclick x y | drag x1 y1 x2 y2 | bounds`
fn test_cmd(c: &str, cx: &mut App) -> String {
    let (target, rest) = match c.split_once(' ') {
        Some((t, r)) => (t, r.trim()),
        None => (c, ""),
    };
    let handle: Option<AnyWindowHandle> = match target {
        "test@pin" => cx.global::<AppState>().last_pin,
        "test@settings" => cx.global::<AppState>().settings_win,
        "test@viewer" => cx.global::<AppState>().viewer,
        _ => cx.global::<AppState>().panel.clone().map(|(h, _)| h.into()),
    };
    let Some(handle) = handle else { return "no window".into() };
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let num = |i: usize| parts.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let mods = |name: Option<&&str>| {
        let mut m = Modifiers::default();
        if let Some(n) = name {
            m.platform = n.contains("cmd");
            m.shift = n.contains("shift");
            m.alt = n.contains("alt");
            m.control = n.contains("ctrl");
        }
        m
    };
    let rest_owned = rest.to_string();
    handle
        .update(cx, |_, window, cx| -> String {
            match parts.first().copied() {
                Some("bounds") => {
                    let b = window.bounds();
                    format!("{} {} {} {}", f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height))
                }
                Some("key") => {
                    let spec: &'static str = Box::leak(parts.get(1).unwrap_or(&"").to_string().into_boxed_str());
                    match Keystroke::parse(spec) {
                        Ok(k) => format!("ok {}", window.dispatch_keystroke(k, cx)),
                        Err(e) => format!("bad key: {e}"),
                    }
                }
                Some("type") => {
                    // `\s` = space, `\S` = full-width space (shell args lose plain spaces)
                    let text = rest_owned.trim_start_matches("type").trim_start().replace("\\s", " ").replace("\\S", "\u{3000}");
                    for ch in text.chars() {
                        let k = Keystroke { modifiers: Modifiers::default(), key: ch.to_string(), key_char: Some(ch.to_string()) };
                        window.dispatch_keystroke(k, cx);
                    }
                    "ok".into()
                }
                Some(b @ ("click" | "rclick")) => {
                    let pos = point(px(num(1)), px(num(2)));
                    let count = parts.get(3).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
                    let button = if b == "rclick" { MouseButton::Right } else { MouseButton::Left };
                    let modifiers = mods(parts.get(4));
                    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: pos, pressed_button: None, modifiers }), cx);
                    for n in 1..=count {
                        window.dispatch_event(
                            PlatformInput::MouseDown(MouseDownEvent { button, position: pos, modifiers, click_count: n, first_mouse: false }),
                            cx,
                        );
                        window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position: pos, modifiers, click_count: n }), cx);
                    }
                    "ok".into()
                }
                Some("pinch") => {
                    // pinch x y delta — e.g. 0.1 = zoom in 10%
                    let ev = PinchEvent { position: point(px(num(1)), px(num(2))), delta: num(3), ..Default::default() };
                    window.dispatch_event(PlatformInput::Pinch(ev), cx);
                    "ok".into()
                }
                Some("drag") => {
                    let (x1, y1, x2, y2) = (num(1), num(2), num(3), num(4));
                    let m = Modifiers::default();
                    let p1 = point(px(x1), px(y1));
                    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: p1, pressed_button: None, modifiers: m }), cx);
                    window.dispatch_event(
                        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: p1, modifiers: m, click_count: 1, first_mouse: false }),
                        cx,
                    );
                    for i in 1..=12 {
                        let t = i as f32 / 12.0;
                        let p = point(px(x1 + (x2 - x1) * t), px(y1 + (y2 - y1) * t));
                        window.dispatch_event(
                            PlatformInput::MouseMove(MouseMoveEvent { position: p, pressed_button: Some(MouseButton::Left), modifiers: m }),
                            cx,
                        );
                    }
                    let p2 = point(px(x2), px(y2));
                    window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: p2, modifiers: m, click_count: 1 }), cx);
                    window.refresh();
                    "ok".into()
                }
                _ => "unknown".into(),
            }
        })
        .unwrap_or_else(|e| format!("err {e}"))
}
