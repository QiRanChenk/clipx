use gpui::prelude::*;
use gpui::*;

use crate::app::{self, AppState};
use crate::hotkey::{self, HotkeyAction};
use crate::i18n;
use crate::platform::{self, FrontApp};
use crate::settings::{Language, PopupPosition, Settings, ThemeMode};
use crate::theme::{ACCENTS, Palette};
use crate::tr;
use crate::ui::widgets::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Keys,
    Storage,
    Privacy,
    Look,
    About,
}

impl Page {
    const ALL: [Page; 6] = [Page::General, Page::Keys, Page::Storage, Page::Privacy, Page::Look, Page::About];
    fn label(self) -> &'static str {
        match self {
            Page::General => tr!("通用", "General"),
            Page::Keys => tr!("快捷键", "Shortcuts"),
            Page::Storage => tr!("历史与存储", "History & Storage"),
            Page::Privacy => tr!("隐私", "Privacy"),
            Page::Look => tr!("外观", "Appearance"),
            Page::About => tr!("关于", "About"),
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Page::General => "icons/gear.svg",
            Page::Keys => "icons/key.svg",
            Page::Storage => "icons/db.svg",
            Page::Privacy => "icons/shield.svg",
            Page::Look => "icons/palette.svg",
            Page::About => "icons/info.svg",
        }
    }
}

struct Stats {
    history: i64,
    favorites: i64,
    text: i64,
    images: i64,
    icons: i64,
}

pub struct SettingsView {
    focus: FocusHandle,
    page: Page,
    open: Option<&'static str>,
    recording: Option<HotkeyAction>,
    running: Vec<FrontApp>,
    stats: Option<Stats>,
    status: Option<SharedString>,
    confirm_clear: bool,
    _subs: Vec<Subscription>,
}

const ITEM_OPTS: [u32; 6] = [500, 1000, 5000, 10000, 50000, 0];
const DAY_OPTS: [u32; 6] = [1, 7, 30, 90, 365, 0];
const MB_OPTS: [u32; 5] = [1, 5, 10, 50, 100];

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut subs = Vec::new();
        subs.push(cx.observe_window_appearance(window, |_, _, cx| {
            let s = app::settings(cx);
            crate::theme::apply(cx, s.theme, s.accent, s.blur);
            cx.notify();
        }));
        Self {
            focus,
            page: Page::General,
            open: None,
            recording: None,
            running: vec![],
            stats: None,
            status: None,
            confirm_clear: false,
            _subs: subs,
        }
    }

    fn set(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Settings)) {
        app::update_settings(cx, f);
        cx.notify();
    }

    fn load_stats(&mut self, cx: &mut Context<Self>) {
        let st = cx.global::<AppState>();
        self.stats = Some(Stats {
            history: st.db.history_count(),
            favorites: st.db.favorites_count(),
            text: st.db.text_bytes(),
            images: crate::db::dir_size(&st.db.images_dir()) + crate::db::dir_size(&st.db.thumbs_dir()),
            icons: crate::db::dir_size(&st.db.icons_dir()),
        });
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        if let Some(action) = self.recording {
            match ks.key.as_str() {
                "escape" => self.stop_recording(cx),
                "backspace" | "delete" if !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform => {
                    self.apply_hotkey(action, String::new(), cx);
                    self.stop_recording(cx);
                }
                _ => {
                    if let Some(s) = hotkey::from_keystroke(ks) {
                        self.apply_hotkey(action, s, cx);
                        self.stop_recording(cx);
                    }
                }
            }
            cx.stop_propagation();
            return;
        }
        let cmd = if cfg!(target_os = "macos") { ks.modifiers.platform } else { ks.modifiers.control };
        if cmd && ks.key == "w" {
            window.remove_window();
        } else if ks.key == "escape" {
            if self.open.is_some() || self.confirm_clear {
                self.open = None;
                self.confirm_clear = false;
                cx.notify();
            }
        }
    }

    fn apply_hotkey(&mut self, action: HotkeyAction, s: String, cx: &mut Context<Self>) {
        self.set(cx, |st| match action {
            HotkeyAction::History => st.hotkey_history = s,
            HotkeyAction::Favorites => st.hotkey_favorites = s,
            HotkeyAction::Pause => st.hotkey_pause = s,
        });
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        self.recording = None;
        app::suspend_hotkeys(false, cx);
        cx.notify();
    }

    fn start_recording(&mut self, action: HotkeyAction, cx: &mut Context<Self>) {
        self.recording = Some(action);
        app::suspend_hotkeys(true, cx);
        cx.notify();
    }

    // ---------- building blocks ----------

    fn group(&self, p: &Palette, title: &str, rows: Vec<AnyElement>) -> Div {
        let mut g = div().flex().flex_col().rounded(px(8.)).border_1().border_color(p.border).bg(p.bg_elev);
        let n = rows.len();
        for (i, r) in rows.into_iter().enumerate() {
            let mut wrap = div().child(r);
            if i + 1 < n {
                wrap = wrap.border_b_1().border_color(p.border);
            }
            g = g.child(wrap);
        }
        div()
            .flex()
            .flex_col()
            .child(div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text3).mb(px(6.)).ml(px(2.)).child(title.to_string()))
            .child(g)
    }

    fn row(&self, p: &Palette, title: impl Into<SharedString>, sub: Option<SharedString>, ctl: impl IntoElement) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .min_h(px(48.))
            .px(px(14.))
            .py(px(8.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w(px(0.))
                    .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(p.text).child(title.into()))
                    .children(sub.map(|s| div().text_size(px(11.)).text_color(p.text3).child(s))),
            )
            .child(ctl)
            .into_any_element()
    }

    fn toggle_ctl(&self, p: &Palette, id: &'static str, on: bool, cx: &mut Context<Self>, f: fn(&mut Settings)) -> impl IntoElement {
        toggle(p, id, on).on_click(cx.listener(move |this, _, _, cx| this.set(cx, f)))
    }

    fn select<T: Copy + PartialEq + 'static>(
        &self,
        p: &Palette,
        id: &'static str,
        width: f32,
        current: T,
        options: Vec<(SharedString, T)>,
        cx: &mut Context<Self>,
        apply: fn(&mut Settings, T),
    ) -> impl IntoElement {
        let label = options.iter().find(|o| o.1 == current).map(|o| o.0.clone()).unwrap_or_default();
        let open = self.open == Some(id);
        let mut d = div()
            .id(id)
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .w(px(width))
            .h(px(28.))
            .px(px(10.))
            .rounded(px(6.))
            .border_1()
            .border_color(if open { p.accent } else { p.border_strong })
            .bg(p.bg_elev)
            .text_size(px(13.))
            .text_color(p.text)
            .cursor_pointer()
            .child(label)
            .child(icon("icons/chev.svg", 14., p.text3))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open = if this.open == Some(id) { None } else { Some(id) };
                cx.notify();
            }));
        if open {
            let mut menu = menu_container(p, width.max(160.));
            for (i, (l, v)) in options.into_iter().enumerate() {
                let on = v == current;
                menu = menu.child(
                    menu_item(p, (id, i), if on { Some("icons/check.svg") } else { None }, l, None, false)
                        .when(!on, |d| d.pl(px(30.)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open = None;
                            this.set(cx, |s| apply(s, v));
                        })),
                );
            }
            d = d.child(deferred(anchored().snap_to_window_with_margin(px(8.)).child(div().mt(px(30.)).child(menu))).with_priority(1));
        }
        d
    }

    fn hotkey_ctl(&self, p: &Palette, action: HotkeyAction, value: &str, failed: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let recording = self.recording == Some(action);
        let parts = hotkey::display_parts(value);
        let id: &'static str = match action {
            HotkeyAction::History => "hk-h",
            HotkeyAction::Favorites => "hk-f",
            HotkeyAction::Pause => "hk-p",
        };
        let mut d = div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(4.))
            .h(px(28.))
            .min_w(px(130.))
            .px(px(6.))
            .rounded(px(6.))
            .border_1()
            .bg(p.bg_elev)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.recording == Some(action) {
                    this.stop_recording(cx);
                } else {
                    this.start_recording(action, cx);
                }
            }));
        if recording {
            d = d
                .border_color(p.accent)
                .px(px(10.))
                .text_size(px(12.))
                .text_color(p.accent)
                .child(tr!("请按下组合键…", "Press a shortcut…"));
        } else if parts.is_empty() {
            d = d.border_color(p.border_strong).px(px(10.)).text_size(px(12.)).text_color(p.text3).child(tr!("点击设置", "Click to set"));
        } else {
            d = d.border_color(if failed { p.danger } else { p.border_strong });
            for part in parts {
                d = d.child(kbd(p, part));
            }
        }
        d
    }

    // ---------- pages ----------

    fn page_general(&self, p: &Palette, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let weak = cx.entity().downgrade();
        let auto_ix = if s.auto_paste { 0 } else { 1 };
        vec![
            self.group(
                p,
                tr!("启动", "Startup"),
                vec![self.row(p, tr!("开机自启", "Launch at login"), None, self.toggle_ctl(p, "t-launch", s.launch_at_login, cx, |s| s.launch_at_login = !s.launch_at_login))],
            )
            .into_any_element(),
            self.group(
                p,
                tr!("粘贴", "Paste"),
                vec![
                    self.row(
                        p,
                        tr!("选中后", "On select"),
                        Some(tr!("自动粘贴失败时会降级为复制", "Falls back to copying if pasting isn't possible").into()),
                        segmented(p, "seg-paste", &[tr!("自动粘贴", "Paste"), tr!("只复制", "Copy only")], auto_ix, true, move |i, _, cx| {
                            let _ = weak.update(cx, |this, cx| this.set(cx, |s| s.auto_paste = i == 0));
                        }),
                    ),
                    self.row(p, tr!("粘贴后移到最前", "Move to top after pasting"), None, self.toggle_ctl(p, "t-top", s.move_to_top, cx, |s| s.move_to_top = !s.move_to_top)),
                    self.row(
                        p,
                        tr!("默认粘贴为纯文本", "Paste as plain text by default"),
                        Some(format!("{} ↵ {} ⇧↵", tr!("开启后", "Swaps"), tr!("与", "and")).into()),
                        self.toggle_ctl(p, "t-plain", s.plain_by_default, cx, |s| s.plain_by_default = !s.plain_by_default),
                    ),
                ],
            )
            .into_any_element(),
            self.group(
                p,
                tr!("语言", "Language"),
                vec![self.row(
                    p,
                    tr!("界面语言", "Interface language"),
                    None,
                    self.select(
                        p,
                        "sel-lang",
                        150.,
                        s.language,
                        vec![
                            (tr!("跟随系统", "System").into(), Language::System),
                            ("简体中文".into(), Language::Zh),
                            ("English".into(), Language::En),
                        ],
                        cx,
                        |s, v| s.language = v,
                    ),
                )],
            )
            .into_any_element(),
        ]
    }

    fn page_keys(&self, p: &Palette, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let errs = cx.global::<AppState>().hotkey_errors.clone();
        let conflict = |a: HotkeyAction| -> Option<SharedString> {
            errs.contains(&a).then(|| SharedString::from(tr!("注册失败：可能已被其他程序占用", "Couldn't register: probably used by another app")))
        };
        let note = if cfg!(target_os = "macos") {
            tr!("⌥Z / ⌥X 会占用 Ω、≈ 两个特殊字符的输入。录入时按 Esc 取消，按 ⌫ 清除。", "⌥Z / ⌥X take over typing Ω and ≈. While recording: Esc cancels, ⌫ clears.")
        } else {
            tr!("Alt+Z 可能与 NVIDIA 浮层冲突。录入时按 Esc 取消，按 Backspace 清除。", "Alt+Z may conflict with the NVIDIA overlay. While recording: Esc cancels, Backspace clears.")
        };
        let ro = |keys: &[&str]| {
            let mut d = div().flex().gap(px(4.));
            for k in keys {
                d = d.child(kbd(p, shortcut(k)));
            }
            d
        };
        vec![
            self.group(
                p,
                tr!("全局快捷键", "Global shortcuts"),
                vec![
                    self.row(p, tr!("打开历史", "Open history"), conflict(HotkeyAction::History), self.hotkey_ctl(p, HotkeyAction::History, &s.hotkey_history, errs.contains(&HotkeyAction::History), cx)),
                    self.row(p, tr!("打开收藏", "Open favorites"), conflict(HotkeyAction::Favorites), self.hotkey_ctl(p, HotkeyAction::Favorites, &s.hotkey_favorites, errs.contains(&HotkeyAction::Favorites), cx)),
                    self.row(p, tr!("暂停 / 恢复记录", "Pause / resume"), conflict(HotkeyAction::Pause), self.hotkey_ctl(p, HotkeyAction::Pause, &s.hotkey_pause, errs.contains(&HotkeyAction::Pause), cx)),
                ],
            )
            .into_any_element(),
            div().text_size(px(11.)).text_color(p.text3).mt(px(-10.)).ml(px(2.)).child(note).into_any_element(),
            self.group(
                p,
                tr!("面板内（只读）", "In the panel (read-only)"),
                vec![
                    self.row(p, tr!("粘贴 / 纯文本", "Paste / plain text"), None, ro(&["↵", "⇧↵"])),
                    self.row(p, tr!("快速粘贴第 N 条", "Quick paste item N"), None, ro(&["⌘1–9"])),
                    self.row(p, tr!("收藏 / 编辑 / 删除", "Favorite / edit / delete"), None, ro(&["⌘D", "⌘E", "⌘⌫"])),
                    self.row(p, tr!("预览 / 切换标签 / 筛选", "Preview / switch tab / filter"), None, ro(&["Space", "Tab", "⌘←→"])),
                ],
            )
            .into_any_element(),
        ]
    }

    fn page_storage(&self, p: &Palette, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let items: Vec<(SharedString, u32)> = ITEM_OPTS
            .iter()
            .map(|n| (if *n == 0 { tr!("不限", "Unlimited").to_string() } else { format!("{} {}", fmt_num(*n as i64), tr!("条", "items")) }.into(), *n))
            .collect();
        let days: Vec<(SharedString, u32)> = DAY_OPTS
            .iter()
            .map(|n| (if *n == 0 { tr!("永久", "Forever").to_string() } else { format!("{} {}", n, tr!("天", "days")) }.into(), *n))
            .collect();
        let mbs: Vec<(SharedString, u32)> = MB_OPTS.iter().map(|n| (format!("{n} MB").into(), *n)).collect();
        let st = self.stats.as_ref();
        let (total, text, images, icons) = st.map(|s| (s.text + s.images + s.icons, s.text, s.images, s.icons)).unwrap_or((0, 0, 0, 0));
        let frac = |v: i64| if total > 0 { (v as f32 / total as f32).max(0.01) } else { 0.0 };
        let bar = div()
            .flex()
            .w(px(200.))
            .h(px(6.))
            .rounded(px(3.))
            .bg(p.bg_subtle)
            .overflow_hidden()
            .child(div().h_full().w(relative(frac(text))).bg(p.t_text.fg))
            .child(div().h_full().w(relative(frac(images))).bg(p.t_image.fg))
            .child(div().h_full().w(relative(frac(icons))).bg(p.t_file.fg));
        let usage_title = format!("{} {}", tr!("占用", "Using"), i18n::human_bytes(total));
        let usage_sub = format!(
            "{} {} · {} {} · {} {} · {} {}",
            tr!("历史", "History"),
            st.map(|s| s.history).unwrap_or(0),
            tr!("收藏", "Favorites"),
            st.map(|s| s.favorites).unwrap_or(0),
            tr!("图片", "Images"),
            i18n::human_bytes(images),
            tr!("文本", "Text"),
            i18n::human_bytes(text)
        );
        let mut out = vec![
            self.group(
                p,
                tr!("保留策略", "Retention"),
                vec![
                    self.row(p, tr!("最多保留", "Keep at most"), Some(tr!("收藏不计入", "Favorites don't count").into()), self.select(p, "sel-items", 140., s.max_items, items, cx, |s, v| s.max_items = v)),
                    self.row(p, tr!("保留时长", "Keep for"), None, self.select(p, "sel-days", 140., s.max_days, days, cx, |s, v| s.max_days = v)),
                    self.row(p, tr!("单条大小上限", "Max item size"), Some(tr!("超过则不记录", "Larger items are skipped").into()), self.select(p, "sel-mb", 140., s.max_item_mb, mbs, cx, |s, v| s.max_item_mb = v)),
                    self.row(p, tr!("记录图片", "Record images"), None, self.toggle_ctl(p, "t-img", s.record_images, cx, |s| s.record_images = !s.record_images)),
                    self.row(p, tr!("记录文件", "Record files"), None, self.toggle_ctl(p, "t-files", s.record_files, cx, |s| s.record_files = !s.record_files)),
                ],
            )
            .into_any_element(),
            self.group(
                p,
                tr!("存储", "Storage"),
                vec![
                    self.row(p, usage_title, Some(usage_sub.into()), bar),
                    self.row(
                        p,
                        tr!("备份", "Backup"),
                        Some(tr!("zip：JSON + 图片", "zip: JSON + images").into()),
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(button(p, "imp", BtnKind::Secondary, true, None, tr!("导入…", "Import…")).on_click(cx.listener(|this, _, _, cx| this.import(cx))))
                            .child(button(p, "exp", BtnKind::Secondary, true, None, tr!("导出…", "Export…")).on_click(cx.listener(|this, _, _, cx| this.export(cx)))),
                    ),
                    self.row(
                        p,
                        tr!("清空历史", "Clear history"),
                        Some(tr!("收藏不受影响", "Favorites are kept").into()),
                        button(p, "clr", BtnKind::DangerGhost, true, Some("icons/trash.svg"), tr!("清空", "Clear")).on_click(cx.listener(|this, _, _, cx| {
                            this.confirm_clear = true;
                            cx.notify();
                        })),
                    ),
                ],
            )
            .into_any_element(),
        ];
        if let Some(st) = &self.status {
            out.push(div().text_size(px(12.)).text_color(p.success).child(st.clone()).into_any_element());
        }
        out
    }

    fn page_privacy(&self, p: &Palette, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows: Vec<AnyElement> = Vec::new();
        for b in &s.blocked_apps {
            let key = b.key.clone();
            let icon_name = format!("{}.png", hex::encode(&sha2_16(&b.key)));
            let icon_path = cx.global::<AppState>().db.icons_dir().join(icon_name);
            let icon_el = if icon_path.exists() { small_app_icon(Some(icon_path)) } else { icon("icons/monitor.svg", 14., p.text3).into_any_element() };
            rows.push(self.row(
                p,
                b.name.clone(),
                None,
                icon_button(p, SharedString::from(format!("rm-{}", b.key)), "icons/x.svg", None).on_click(cx.listener(move |this, _, _, cx| {
                    let k = key.clone();
                    this.set(cx, move |s| s.blocked_apps.retain(|b| b.key != k));
                })),
            ));
            if let Some(last) = rows.pop() {
                rows.push(div().flex().items_center().pl(px(14.)).gap(px(0.)).child(icon_el).child(div().flex_1().child(last)).into_any_element());
            }
        }
        let open = self.open == Some("add-app");
        let mut add = div()
            .relative()
            .px(px(10.))
            .py(px(8.))
            .child(button(p, "add-app", BtnKind::Ghost, true, Some("icons/plus.svg"), tr!("从运行中的应用添加…", "Add from running apps…")).on_click(cx.listener(
                |this, _, _, cx| {
                    if this.open == Some("add-app") {
                        this.open = None;
                    } else {
                        this.running = platform::running_apps();
                        this.open = Some("add-app");
                    }
                    cx.notify();
                },
            )));
        if open {
            let blocked: Vec<String> = s.blocked_apps.iter().map(|b| b.key.clone()).collect();
            let mut list = div().id("run-list").flex().flex_col().max_h(px(240.)).overflow_y_scroll();
            for (i, a) in self.running.iter().filter(|a| !blocked.contains(&a.key)).enumerate() {
                let a = a.clone();
                list = list.child(menu_item(p, ("ra", i), None, a.name.clone(), None, false).on_click(cx.listener(move |this, _, _, cx| {
                    let a = a.clone();
                    this.open = None;
                    let dir = cx.global::<AppState>().db.icons_dir();
                    let icon_path = dir.join(format!("{}.png", hex::encode(&sha2_16(&a.key))));
                    if !icon_path.exists() {
                        platform::save_app_icon(&a.path, &icon_path);
                    }
                    this.set(cx, move |s| s.blocked_apps.push(crate::settings::BlockedApp { key: a.key.clone(), name: a.name.clone(), path: a.path.clone() }));
                })));
            }
            add = add.child(deferred(anchored().snap_to_window_with_margin(px(8.)).child(div().mt(px(30.)).child(menu_container(p, 260.).child(list)))).with_priority(1));
        }
        rows.push(add.into_any_element());
        vec![
            self.group(
                p,
                tr!("敏感内容", "Sensitive content"),
                vec![
                    self.row(
                        p,
                        tr!("跳过密码类内容", "Skip passwords"),
                        Some(tr!("密码管理器标记为隐藏 / 临时的内容不会被记录", "Content marked concealed/transient by password managers is never stored").into()),
                        self.toggle_ctl(p, "t-sens", s.skip_sensitive, cx, |s| s.skip_sensitive = !s.skip_sensitive),
                    ),
                    self.row(p, tr!("锁屏时暂停记录", "Pause while screen is locked"), None, self.toggle_ctl(p, "t-lock", s.pause_on_lock, cx, |s| s.pause_on_lock = !s.pause_on_lock)),
                    self.row(p, tr!("暂停记录", "Pause recording"), None, self.toggle_ctl(p, "t-pause", s.paused, cx, |s| s.paused = !s.paused)),
                ],
            )
            .into_any_element(),
            self.group(p, tr!("应用黑名单 · 来自这些应用的复制不记录", "Blocked apps · copies from these apps are ignored"), rows).into_any_element(),
            div().text_size(px(11.)).text_color(p.text3).ml(px(2.)).child(tr!("所有数据只保存在本机，不联网。", "All data stays on this computer. Nothing is sent anywhere.")).into_any_element(),
        ]
    }

    fn page_look(&self, p: &Palette, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let weak = cx.entity().downgrade();
        let theme_ix = match s.theme {
            ThemeMode::Light => 0,
            ThemeMode::Dark => 1,
            ThemeMode::System => 2,
        };
        let mut accents = div().flex().gap(px(8.));
        for (i, (l, d)) in ACCENTS.iter().enumerate() {
            let c = crate::theme::Palette::new(p.dark, i, false).accent;
            let _ = (l, d);
            let on = s.accent == i;
            accents = accents.child(
                div()
                    .id(("acc", i))
                    .size(px(18.))
                    .rounded(px(9.))
                    .bg(c)
                    .cursor_pointer()
                    .when(on, |d| d.border_2().border_color(p.bg_elev).shadow(vec![BoxShadow {
                        color: c,
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(0.),
                        spread_radius: px(1.5),
                        inset: false,
                    }]))
                    .on_click(cx.listener(move |this, _, _, cx| this.set(cx, move |s| s.accent = i))),
            );
        }
        vec![
            self.group(
                p,
                tr!("主题", "Theme"),
                vec![
                    self.row(
                        p,
                        tr!("外观", "Appearance"),
                        None,
                        segmented(p, "seg-theme", &[tr!("浅色", "Light"), tr!("深色", "Dark"), tr!("跟随系统", "System")], theme_ix, true, move |i, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.set(cx, move |s| {
                                    s.theme = match i {
                                        0 => ThemeMode::Light,
                                        1 => ThemeMode::Dark,
                                        _ => ThemeMode::System,
                                    }
                                })
                            });
                        }),
                    ),
                    self.row(
                        p,
                        tr!("毛玻璃背景", "Translucent background"),
                        Some(tr!("关闭可略降 GPU 占用", "Turn off to save a little GPU").into()),
                        self.toggle_ctl(p, "t-blur", s.blur, cx, |s| s.blur = !s.blur),
                    ),
                    self.row(p, tr!("强调色", "Accent color"), None, accents),
                ],
            )
            .into_any_element(),
            self.group(
                p,
                tr!("面板", "Panel"),
                vec![
                    self.row(
                        p,
                        tr!("默认展开预览", "Show preview by default"),
                        Some(tr!("关闭时按 Space 展开", "Otherwise press Space to expand").into()),
                        self.toggle_ctl(p, "t-pv", s.preview_default, cx, |s| s.preview_default = !s.preview_default),
                    ),
                    self.row(p, tr!("显示来源应用图标", "Show source app icons"), None, self.toggle_ctl(p, "t-icons", s.show_app_icons, cx, |s| s.show_app_icons = !s.show_app_icons)),
                    self.row(
                        p,
                        tr!("弹出位置", "Popup position"),
                        None,
                        self.select(
                            p,
                            "sel-pos",
                            200.,
                            s.popup_position,
                            vec![
                                (tr!("跟随输入光标", "Next to text caret").into(), PopupPosition::Caret),
                                (tr!("鼠标所在屏幕中央", "Center of screen with mouse").into(), PopupPosition::CursorScreen),
                                (tr!("主屏幕", "Primary screen").into(), PopupPosition::PrimaryScreen),
                            ],
                            cx,
                            |s, v| s.popup_position = v,
                        ),
                    ),
                ],
            )
            .into_any_element(),
        ]
    }

    fn page_about(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let dir = cx.global::<AppState>().dir.clone();
        let logs = dir.join("logs");
        let trusted = !platform::needs_accessibility() || platform::accessibility_trusted(false);
        vec![div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .pt(px(30.))
            .child(
                div()
                    .size(px(64.))
                    .rounded(px(16.))
                    .bg(p.accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("icons/paste.svg", 32., p.accent_fg)),
            )
            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child("clipx"))
            .child(div().text_size(px(11.)).text_color(p.text3).child(format!("{} {} · Rust + GPUI", tr!("版本", "Version"), env!("CARGO_PKG_VERSION"))))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(if trusted { p.success } else { p.star })
                    .child(if trusted { tr!("自动粘贴：可用", "Auto paste: ready") } else { tr!("自动粘贴：未授权辅助功能", "Auto paste: accessibility not granted") }),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .mt(px(8.))
                    .when(!trusted, |d| {
                        d.child(button(p, "ab-ax", BtnKind::Primary, true, None, tr!("授权辅助功能", "Grant accessibility")).on_click(|_, _, _| {
                            platform::accessibility_trusted(true);
                            platform::open_accessibility_settings();
                        }))
                    })
                    .child(button(p, "ab-data", BtnKind::Secondary, true, Some("icons/folder.svg"), tr!("打开数据目录", "Open data folder")).on_click(move |_, _, cx| cx.reveal_path(&dir)))
                    .child(button(p, "ab-logs", BtnKind::Ghost, true, None, tr!("打开日志", "Open logs")).on_click(move |_, _, cx| cx.reveal_path(&logs)))
                    .child(button(p, "ab-guide", BtnKind::Ghost, true, None, tr!("重新查看引导", "Show welcome")).on_click(|_, _, cx| app::open_onboarding(cx))),
            )
            .into_any_element()]
    }

    fn export(&mut self, cx: &mut Context<Self>) {
        let home = directories::UserDirs::new().and_then(|u| u.download_dir().map(|d| d.to_path_buf())).unwrap_or_else(std::env::temp_dir);
        let name = format!("clipx-backup-{}.zip", chrono::Local::now().format("%Y%m%d"));
        let rx = cx.prompt_for_new_path(&home, Some(&name));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    let r = cx.global::<AppState>().db.export_zip(&path);
                    this.status = Some(match r {
                        Ok(n) => format!("{} {} {} → {}", tr!("已导出", "Exported"), n, tr!("条", "items"), path.display()).into(),
                        Err(e) => format!("{}: {e}", tr!("导出失败", "Export failed")).into(),
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = this.update(cx, |this, cx| {
                        let r = cx.global::<AppState>().db.import_zip(&path);
                        this.status = Some(match r {
                            Ok(st) => format!("{} {} {} · {} {}", tr!("已导入历史", "Imported history"), st.entries, tr!("条，收藏", ", favorites"), st.favorites, tr!("条", "")).into(),
                            Err(e) => format!("{}: {e}", tr!("导入失败", "Import failed")).into(),
                        });
                        this.load_stats(cx);
                        app::data_changed(cx);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }
}

fn sha2_16(s: &str) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update((s.len() as u64).to_le_bytes());
    h.update(s.as_bytes());
    h.finalize()[..16].to_vec()
}

fn fmt_num(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.global::<Palette>().clone();
        let s = app::settings(cx);
        if self.page == Page::Storage && self.stats.is_none() {
            self.load_stats(cx);
        }
        let mut nav = div()
            .w(px(176.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .pt(px(44.))
            .px(px(8.))
            .border_r_1()
            .border_color(p.border)
            .bg(p.bg_subtle);
        for page in Page::ALL {
            let on = self.page == page;
            let hover = p.bg_hover;
            nav = nav.child(
                div()
                    .id(("nav", page as usize))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .text_size(px(13.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(p.accent).text_color(p.accent_fg))
                    .when(!on, |d| d.text_color(p.text2).hover(move |s| s.bg(hover)))
                    .child(icon(page.icon(), 15., if on { p.accent_fg } else { p.text2 }))
                    .child(page.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.page = page;
                        this.open = None;
                        this.status = None;
                        if page == Page::Storage {
                            this.load_stats(cx);
                        }
                        cx.notify();
                    })),
            );
        }
        let content = match self.page {
            Page::General => self.page_general(&p, &s, cx),
            Page::Keys => self.page_keys(&p, &s, cx),
            Page::Storage => self.page_storage(&p, &s, cx),
            Page::Privacy => self.page_privacy(&p, &s, cx),
            Page::Look => self.page_look(&p, &s, cx),
            Page::About => self.page_about(&p, cx),
        };
        let mut root = div()
            .id("settings")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, w, cx| this.on_key(ev, w, cx)))
            .relative()
            .size_full()
            .flex()
            .bg(p.bg)
            .text_color(p.text)
            .text_size(px(13.))
            .font_family(crate::theme::ui_font())
            .child(nav)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .min_w(px(0.))
                    .child(
                        div()
                            .h(px(38.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .px(px(24.))
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text2)
                            .child(self.page.label()),
                    )
                    .child(
                        div()
                            .id("settings-content")
                            .flex_1()
                            .overflow_y_scroll()
                            .px(px(24.))
                            .pb(px(24.))
                            .flex()
                            .flex_col()
                            .gap(px(18.))
                            .children(content),
                    ),
            );
        if self.open.is_some() {
            root = root.child(
                div().absolute().inset_0().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.open = None;
                        cx.notify();
                    }),
                ),
            );
        }
        if self.confirm_clear {
            let n = cx.global::<AppState>().db.history_count();
            root = root.child(
                div().absolute().inset_0().bg(p.overlay).occlude().flex().justify_center().pt(px(120.)).child(
                    div()
                        .w(px(340.))
                        .p(px(20.))
                        .rounded(px(10.))
                        .bg(p.bg_elev)
                        .border_1()
                        .border_color(p.border)
                        .shadow_lg()
                        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).mb(px(6.)).child(tr!("清空全部历史？", "Clear all history?")))
                        .child(div().text_size(px(13.)).text_color(p.text2).mb(px(18.)).child(format!(
                            "{} {} {}",
                            tr!("将删除", "This deletes"),
                            fmt_num(n),
                            tr!("条历史记录，收藏不受影响。此操作不可撤销。", "history items. Favorites are kept. This can't be undone.")
                        )))
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .child(button(&p, "cc-cancel", BtnKind::Secondary, false, None, tr!("取消", "Cancel")).on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm_clear = false;
                                    cx.notify();
                                })))
                                .child(button(&p, "cc-ok", BtnKind::Danger, false, None, tr!("清空", "Clear")).on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm_clear = false;
                                    let _ = cx.global::<AppState>().db.clear_history();
                                    this.load_stats(cx);
                                    this.status = Some(tr!("历史已清空", "History cleared").into());
                                    app::data_changed(cx);
                                    cx.notify();
                                }))),
                        ),
                ),
            );
        }
        root
    }
}
