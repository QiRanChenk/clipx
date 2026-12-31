//! The main popup: history (⌥Z) and favorites (⌥X) share one panel.

use std::collections::HashMap;
use std::time::Duration;

use gpui::prelude::*;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};

use crate::app::{self, AppState};
use crate::i18n;
use crate::model::*;
use crate::theme::Palette;
use crate::tr;
use crate::ui::widgets::*;

pub const COMPACT_W: f32 = 520.;
pub const EXPANDED_W: f32 = 780.;
pub const PANEL_H: f32 = 500.;
const ROW_H: f32 = 48.;
const HEADER_H: f32 = 28.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    History,
    Favorites,
}

#[derive(Clone)]
enum Item {
    Header(SharedString),
    Row(usize),
}

#[derive(Clone, Debug, PartialEq)]
enum Sugg {
    App(i64),
    Type(TypeFilter),
}

#[derive(Clone)]
enum Confirm {
    Unfavorite(Vec<i64>),
    DeleteGroup(i64),
    DeleteMany(Vec<i64>, bool),
    DiscardEdit,
}

#[derive(Clone)]
enum Overlay {
    None,
    RowMenu(usize, Point<Pixels>),
    AppFilter,
    GroupMenu(i64, Point<Pixels>),
    GroupPicker,
    Confirm(Confirm),
}

struct EditState {
    fav_id: i64,
    kind: Kind,
    app_icon: Option<std::path::PathBuf>,
    title: Entity<InputState>,
    content: Option<Entity<TextareaState>>,
    tag_input: Entity<InputState>,
    tags: Vec<String>,
    group: Option<i64>,
    group_open: bool,
    orig: (String, String, Option<i64>, Vec<String>),
    thumb: Option<std::path::PathBuf>,
}

#[derive(Clone)]
struct DragRow {
    id: i64,
    fav: bool,
    label: SharedString,
}

struct DragPreview {
    label: SharedString,
}

impl Render for DragPreview {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.global::<Palette>().clone();
        div()
            .px(px(10.))
            .py(px(6.))
            .rounded(px(6.))
            .bg(p.bg_elev)
            .border_1()
            .border_color(p.accent)
            .shadow_lg()
            .text_size(px(12.))
            .text_color(p.text)
            .max_w(px(260.))
            .truncate()
            .child(self.label.clone())
    }
}

pub struct Panel {
    search: Entity<InputState>,
    pub tab: Tab,
    rows: Vec<Row>,
    items: Vec<Item>,
    list: ListState,
    sel: usize,
    multi: Vec<i64>,
    anchor: Option<usize>,
    types: TypeFilter,
    apps_filter: Vec<i64>,
    group: GroupSel,
    apps: HashMap<i64, AppInfo>,
    apps_sorted: Vec<AppInfo>,
    groups: Vec<Group>,
    suggestions: Vec<Sugg>,
    sugg_sel: Option<usize>,
    pub expanded: bool,
    preview: Option<(i64, bool, Content)>,
    overlay: Overlay,
    edit: Option<EditState>,
    group_input: Option<(Option<i64>, Entity<InputState>)>,
    notice: Option<(SharedString, Option<i64>)>,
    notice_task: Option<Task<()>>,
    search_task: Option<Task<()>>,
    total_history: i64,
    swallow_space: bool,
    last_query: String,
    pub pinned: bool,
    drag_track: Option<(i64, bool, Point<Pixels>)>,
    _subs: Vec<Subscription>,
}

fn cmd(m: &Modifiers) -> bool {
    if cfg!(target_os = "macos") { m.platform } else { m.control }
}

impl Panel {
    pub fn new(tab: Tab, expanded: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("搜索剪贴板历史…", "Search clipboard history…")));
        let mut subs = Vec::new();
        subs.push(cx.subscribe_in(&search, window, |this: &mut Self, input, ev: &InputEvent, window, cx| {
            if let InputEvent::Change = ev {
                let v = input.read(cx).value().to_string();
                // A lone space typed into an empty box is the "toggle preview" key.
                // Real key presses go through the input method first (and Chinese IMEs
                // produce a full-width space), so handle it here rather than as a keystroke.
                if this.last_query.is_empty() && (v == " " || v == "\u{3000}") {
                    let already = std::mem::take(&mut this.swallow_space);
                    input.update(cx, |s, cx| s.set_value("", window, cx));
                    if !already {
                        this.toggle_expanded(window, cx);
                    }
                    return;
                }
                this.swallow_space = false;
                this.last_query = v;
                this.schedule_search(cx);
            }
        }));
        subs.push(cx.observe_window_activation(window, |this, window, cx| {
            let testing = std::env::var_os("CLIPX_TEST").is_some();
            if !window.is_window_active() && this.edit.is_none() && !this.pinned && !cx.has_active_drag() && !testing && !app::viewer_active(cx) {
                app::close_panel(cx);
            }
        }));
        let handle = window.window_handle();
        let weak = cx.entity().downgrade();
        subs.push(cx.intercept_keystrokes(move |ev, window, cx| {
            if window.window_handle() != handle {
                return;
            }
            let ks = ev.keystroke.clone();
            let handled = weak.update(cx, |this, cx| this.on_key(&ks, window, cx)).unwrap_or(false);
            if handled {
                cx.stop_propagation();
            }
        }));
        let mut this = Self {
            search,
            tab,
            rows: vec![],
            items: vec![],
            list: ListState::new(0, ListAlignment::Top, px(300.)),
            sel: 0,
            multi: vec![],
            anchor: None,
            types: TypeFilter::All,
            apps_filter: vec![],
            group: GroupSel::All,
            apps: HashMap::new(),
            apps_sorted: vec![],
            groups: vec![],
            suggestions: vec![],
            sugg_sel: None,
            expanded,
            preview: None,
            overlay: Overlay::None,
            edit: None,
            group_input: None,
            notice: None,
            notice_task: None,
            search_task: None,
            total_history: 0,
            swallow_space: false,
            last_query: String::new(),
            pinned: false,
            drag_track: None,
            _subs: subs,
        };
        this.set_placeholder(window, cx);
        this.reload(cx);
        this
    }

    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.focus(window, cx));
    }

    fn set_placeholder(&self, window: &mut Window, cx: &mut Context<Self>) {
        let ph = match self.tab {
            Tab::History => tr!("搜索剪贴板历史…", "Search clipboard history…"),
            Tab::Favorites => tr!("搜索收藏…", "Search favorites…"),
        };
        self.search.update(cx, |s, cx| s.set_placeholder(ph, window, cx));
    }

    pub fn switch_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.sel = 0;
        self.multi.clear();
        self.overlay = Overlay::None;
        self.apps_filter.clear();
        self.types = TypeFilter::All;
        self.sugg_sel = None;
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.last_query.clear();
        self.set_placeholder(window, cx);
        self.reload(cx);
        self.list.scroll_to(ListOffset::default());
    }

    fn query_text(&self, cx: &App) -> String {
        self.search.read(cx).value().to_string()
    }

    fn schedule_search(&mut self, cx: &mut Context<Self>) {
        self.search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(60)).await;
            let _ = this.update(cx, |this, cx| {
                this.sel = 0;
                this.sugg_sel = None;
                this.multi.clear();
                this.reload(cx);
                this.list.scroll_to(ListOffset::default());
            });
        }));
    }

    /// Re-run the query with the current filters and rebuild the flat item list.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let text = self.query_text(cx);
        let state = cx.global::<AppState>();
        let q = Query {
            id: None,
            fav: self.tab == Tab::Favorites,
            text: text.clone(),
            types: self.types,
            apps: self.apps_filter.clone(),
            group: if self.tab == Tab::Favorites { self.group } else { GroupSel::All },
        };
        // An open row menu belongs to one entry; new captures must not move it to another.
        let menu_row = match self.overlay {
            Overlay::RowMenu(ri, _) => self.rows.get(ri).map(|r| r.id),
            _ => None,
        };
        let rows = state.db.query(&q).unwrap_or_else(|e| {
            log::error!("query: {e}");
            vec![]
        });
        let apps = state.db.apps().unwrap_or_default();
        self.groups = state.db.groups().unwrap_or_default();
        self.total_history = state.db.history_count();
        if let GroupSel::Id(g) = self.group {
            if !self.groups.iter().any(|x| x.id == g) {
                self.group = GroupSel::All;
            }
        }
        self.apps = apps.iter().map(|a| (a.id, a.clone())).collect();
        self.apps_sorted = apps.into_iter().filter(|a| a.count > 0).collect();
        self.rows = rows;
        self.multi.retain(|id| self.rows.iter().any(|r| r.id == *id));
        if let Overlay::RowMenu(_, pos) = self.overlay {
            match menu_row.and_then(|id| self.rows.iter().position(|r| r.id == id)) {
                Some(ri) => {
                    self.overlay = Overlay::RowMenu(ri, pos);
                    self.sel = ri;
                }
                None => self.overlay = Overlay::None,
            }
        }

        // flat items with day headers (history) or result count (search)
        let mut items = Vec::with_capacity(self.rows.len() + 4);
        let searching = !text.trim().is_empty() || !self.apps_filter.is_empty() || self.types != TypeFilter::All;
        if self.tab == Tab::History && !self.rows.is_empty() {
            if searching {
                items.push(Item::Header(format!("{} {}", self.rows.len(), tr!("条结果", "results")).into()));
                items.extend((0..self.rows.len()).map(Item::Row));
            } else {
                let mut last = u8::MAX;
                for (i, r) in self.rows.iter().enumerate() {
                    let b = i18n::day_bucket(r.ts);
                    if b != last {
                        let count = self.rows.iter().filter(|x| i18n::day_bucket(x.ts) == b).count();
                        items.push(Item::Header(format!("{} · {}", i18n::bucket_label(b), count).into()));
                        last = b;
                    }
                    items.push(Item::Row(i));
                }
            }
        } else {
            items.extend((0..self.rows.len()).map(Item::Row));
        }
        self.items = items;
        self.list.reset(self.items.len());
        if self.sel >= self.rows.len() {
            self.sel = self.rows.len().saturating_sub(1);
        }
        self.suggestions = self.compute_suggestions(&text);
        if self.sugg_sel.map(|s| s >= self.suggestions.len()).unwrap_or(false) {
            self.sugg_sel = None;
        }
        self.refresh_preview(cx);
        cx.notify();
    }

    fn compute_suggestions(&self, text: &str) -> Vec<Sugg> {
        let q = text.trim().to_lowercase();
        if q.is_empty() {
            return vec![];
        }
        let mut out = Vec::new();
        let type_words: [(TypeFilter, &[&str]); 4] = [
            (TypeFilter::Image, &["图片", "图像", "截图", "image", "images", "img", "picture", "screenshot"]),
            (TypeFilter::Link, &["链接", "网址", "link", "links", "url"]),
            (TypeFilter::Files, &["文件", "file", "files"]),
            (TypeFilter::Text, &["文本", "文字", "text"]),
        ];
        if self.types == TypeFilter::All {
            for (t, words) in type_words {
                if words.iter().any(|w| w.starts_with(&q) && (q.chars().count() >= 2 || !q.is_ascii())) {
                    out.push(Sugg::Type(t));
                }
            }
        }
        if q.chars().count() >= 2 || !q.is_ascii() {
            for a in self.apps_sorted.iter().filter(|a| !self.apps_filter.contains(&a.id)) {
                let name = a.name.to_lowercase();
                let key_tail = a.key.rsplit(['.', '\\', '/']).next().unwrap_or("").to_lowercase();
                if name.contains(&q) || key_tail.starts_with(&q) {
                    out.push(Sugg::App(a.id));
                }
                if out.len() >= 4 {
                    break;
                }
            }
        }
        out
    }

    fn apply_suggestion(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.suggestions.get(ix).cloned() else { return };
        match s {
            Sugg::App(id) => {
                if !self.apps_filter.contains(&id) {
                    self.apps_filter.push(id);
                }
            }
            Sugg::Type(t) => self.types = t,
        }
        self.sugg_sel = None;
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.last_query.clear();
        self.sel = 0;
        self.reload(cx);
    }

    fn selected(&self) -> Option<&Row> {
        self.rows.get(self.sel)
    }

    fn item_index_of_row(&self, row: usize) -> usize {
        self.items.iter().position(|it| matches!(it, Item::Row(r) if *r == row)).unwrap_or(0)
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        self.sel = ix.min(self.rows.len() - 1);
        self.list.scroll_to_reveal_item(self.item_index_of_row(self.sel));
        self.refresh_preview(cx);
        cx.notify();
    }

    fn refresh_preview(&mut self, cx: &mut Context<Self>) {
        if !self.expanded {
            return;
        }
        let Some(r) = self.selected().cloned() else {
            self.preview = None;
            return;
        };
        if self.preview.as_ref().map(|p| p.0 == r.id && p.1 == r.fav).unwrap_or(false) {
            return;
        }
        let content = cx.global::<AppState>().db.content(r.id, r.fav).unwrap_or_default();
        self.preview = Some((r.id, r.fav, content));
    }

    pub fn toggle_expanded(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.expanded = !self.expanded;
        app::remember_expanded(self.expanded, cx);
        crate::platform::set_window_width_centered(window, if self.expanded { EXPANDED_W } else { COMPACT_W });
        self.refresh_preview(cx);
        cx.notify();
    }

    fn show_notice(&mut self, msg: SharedString, fav: Option<i64>, cx: &mut Context<Self>) {
        self.notice = Some((msg, fav));
        self.notice_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(2600)).await;
            let _ = this.update(cx, |this, cx| {
                this.notice = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    // ---------------- actions ----------------

    fn paste_selected(&mut self, plain: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.selected().cloned() else { return };
        self.paste_row(&r, plain, window, cx);
    }

    fn paste_row(&mut self, r: &Row, plain: bool, window: &mut Window, cx: &mut Context<Self>) {
        let plain = plain ^ app::settings(cx).plain_by_default;
        let (id, fav, kind) = (r.id, r.fav, r.kind);
        let opts = app::PasteOpts { plain, copy_only: false, keep_open: self.pinned, source: Some(window.window_handle()) };
        cx.defer(move |cx| app::paste(id, fav, kind, opts, cx));
    }

    fn copy_selected(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.selected().cloned() else { return };
        let (id, fav, kind) = (r.id, r.fav, r.kind);
        let opts = app::PasteOpts { copy_only: true, keep_open: self.pinned, ..Default::default() };
        cx.defer(move |cx| app::paste(id, fav, kind, opts, cx));
    }

    /// Open the large viewer (zoomable image / full text) for the selection.
    fn open_viewer(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.selected().cloned() else { return };
        if r.kind == Kind::Files {
            return;
        }
        cx.defer(move |cx| app::open_viewer(r.id, r.fav, cx));
    }

    /// Turn the selected item into a floating sticky note next to the panel.
    fn pin_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.selected().cloned() else { return };
        let b = window.bounds();
        let origin = point(b.origin.x + b.size.width + px(12.), b.origin.y + px(40.));
        let display = window.display(cx).map(|d| u64::from(d.id()));
        self.overlay = Overlay::None;
        cx.defer(move |cx| app::open_pin(r.id, r.fav, display, Some(origin), cx));
        cx.notify();
    }

    fn toggle_favorite(&mut self, cx: &mut Context<Self>) {
        let ids = self.target_ids();
        if ids.is_empty() {
            return;
        }
        match self.tab {
            Tab::History => {
                let db = &cx.global::<AppState>().db;
                let mut added = None;
                for id in &ids {
                    if let Ok(Some(f)) = db.toggle_favorite_for_entry(*id) {
                        added = Some(f);
                    }
                }
                self.multi.clear();
                self.reload(cx);
                if let Some(f) = added {
                    self.show_notice(tr!("已收藏", "Saved to favorites").into(), Some(f), cx);
                } else {
                    self.show_notice(tr!("已取消收藏", "Removed from favorites").into(), None, cx);
                }
                app::data_changed(cx);
            }
            Tab::Favorites => {
                self.overlay = Overlay::Confirm(Confirm::Unfavorite(ids));
                cx.notify();
            }
        }
    }

    fn target_ids(&self) -> Vec<i64> {
        if !self.multi.is_empty() {
            self.multi.clone()
        } else {
            self.selected().map(|r| vec![r.id]).unwrap_or_default()
        }
    }

    fn delete_selected(&mut self, cx: &mut Context<Self>) {
        let ids = self.target_ids();
        if ids.is_empty() {
            return;
        }
        let fav = self.tab == Tab::Favorites;
        if ids.len() > 1 || fav {
            self.overlay = Overlay::Confirm(Confirm::DeleteMany(ids, fav));
            cx.notify();
            return;
        }
        let _ = cx.global::<AppState>().db.delete(&ids, false);
        self.reload(cx);
        app::data_changed(cx);
    }

    fn run_confirm(&mut self, c: Confirm, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = Overlay::None;
        let db = &cx.global::<AppState>().db;
        match c {
            Confirm::Unfavorite(ids) | Confirm::DeleteMany(ids, true) => {
                let _ = db.delete(&ids, true);
                self.multi.clear();
            }
            Confirm::DeleteMany(ids, false) => {
                let _ = db.delete(&ids, false);
                self.multi.clear();
            }
            Confirm::DeleteGroup(id) => {
                let _ = db.delete_group(id);
                self.group = GroupSel::All;
            }
            Confirm::DiscardEdit => {
                self.edit = None;
                self.focus_search(window, cx);
            }
        }
        self.reload(cx);
        app::data_changed(cx);
    }

    fn open_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.selected().cloned() else { return };
        let fav_id = if r.fav {
            r.id
        } else {
            match cx.global::<AppState>().db.add_favorite(r.id, None) {
                Ok(id) => id,
                Err(_) => return,
            }
        };
        self.open_editor_for(fav_id, window, cx);
    }

    fn open_editor_for(&mut self, fav_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let state = cx.global::<AppState>();
        let Ok((title, text, group, tags, kind)) = state.db.favorite_editable(fav_id) else { return };
        let row = state.db.query(&Query { fav: true, ..Default::default() }).ok().and_then(|v| v.into_iter().find(|r| r.id == fav_id));
        let app_icon = row.as_ref().and_then(|r| self.app_icon_path(r.app_id, cx));
        let thumb = row.as_ref().and_then(|r| r.thumb.clone()).map(|t| cx.global::<AppState>().db.thumbs_dir().join(t));
        let tags: Vec<String> = tags.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        let title_s = title.clone().unwrap_or_default();
        let title_in = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr!("可选，参与搜索", "Optional, searchable")).default_value(title_s.clone())
        });
        let content = if kind.is_textual() {
            let t = text.clone();
            Some(cx.new(|cx| TextareaState::new(window, cx).default_value(t)))
        } else {
            None
        };
        let tag_input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("添加…", "Add…")));
        self._subs.push(cx.subscribe_in(&tag_input, window, |this: &mut Self, input, ev: &InputEvent, window, cx| {
            let v = input.read(cx).value().to_string();
            let commit = match ev {
                InputEvent::PressEnter { .. } => true,
                InputEvent::Change => v.ends_with(',') || v.ends_with('，'),
                _ => false,
            };
            if commit {
                let t = v.trim_end_matches([',', '，']).trim().to_string();
                if let Some(e) = this.edit.as_mut() {
                    if !t.is_empty() && !e.tags.contains(&t) {
                        e.tags.push(t);
                    }
                }
                input.update(cx, |s, cx| s.set_value("", window, cx));
                cx.notify();
            }
        }));
        title_in.update(cx, |s, cx| s.focus(window, cx));
        self.edit = Some(EditState {
            fav_id,
            kind,
            app_icon,
            title: title_in,
            content,
            tag_input,
            tags: tags.clone(),
            group,
            group_open: false,
            orig: (title_s, text, group, tags),
            thumb,
        });
        self.overlay = Overlay::None;
        cx.notify();
    }

    fn edit_dirty(&self, cx: &App) -> bool {
        let Some(e) = &self.edit else { return false };
        let title = e.title.read(cx).value().to_string();
        let text = e.content.as_ref().map(|c| c.read(cx).value().to_string()).unwrap_or_else(|| e.orig.1.clone());
        title != e.orig.0 || text != e.orig.1 || e.group != e.orig.2 || e.tags != e.orig.3
    }

    fn save_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.edit.take() else { return };
        let title = e.title.read(cx).value().to_string();
        let text = e.content.as_ref().map(|c| c.read(cx).value().to_string());
        let mut tags = e.tags.clone();
        let pending = e.tag_input.read(cx).value().trim().to_string();
        if !pending.is_empty() && !tags.contains(&pending) {
            tags.push(pending);
        }
        if let Err(err) = cx.global::<AppState>().db.update_favorite(e.fav_id, &title, text.as_deref(), e.group, &tags) {
            log::error!("update favorite: {err}");
        }
        self.focus_search(window, cx);
        self.reload(cx);
        if self.tab == Tab::Favorites {
            if let Some(ix) = self.rows.iter().position(|r| r.id == e.fav_id) {
                self.select(ix, cx);
            }
        }
        app::data_changed(cx);
    }

    fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit_dirty(cx) {
            self.overlay = Overlay::Confirm(Confirm::DiscardEdit);
        } else {
            self.edit = None;
            self.focus_search(window, cx);
        }
        cx.notify();
    }

    fn move_selected_fav(&mut self, dir: i32, cx: &mut Context<Self>) {
        if self.tab != Tab::Favorites || self.rows.len() < 2 {
            return;
        }
        let Some(r) = self.selected().cloned() else { return };
        let ix = self.sel as i32 + dir;
        if ix < 0 || ix as usize >= self.rows.len() {
            return;
        }
        let ix = ix as usize;
        let before = if dir < 0 { Some(self.rows[ix].id) } else { self.rows.get(ix + 1).map(|r| r.id) };
        let _ = cx.global::<AppState>().db.move_favorite(r.id, before);
        self.reload(cx);
        if let Some(n) = self.rows.iter().position(|x| x.id == r.id) {
            self.select(n, cx);
        }
    }

    fn cycle_filter(&mut self, dir: i32, cx: &mut Context<Self>) {
        match self.tab {
            Tab::History => {
                let all = TypeFilter::ALL;
                let i = all.iter().position(|t| *t == self.types).unwrap_or(0) as i32;
                let n = all.len() as i32;
                self.types = all[((i + dir).rem_euclid(n)) as usize];
            }
            Tab::Favorites => {
                let mut opts = vec![GroupSel::All];
                opts.extend(self.groups.iter().map(|g| GroupSel::Id(g.id)));
                let i = opts.iter().position(|g| *g == self.group).unwrap_or(0) as i32;
                let n = opts.len() as i32;
                self.group = opts[((i + dir).rem_euclid(n)) as usize];
            }
        }
        self.sel = 0;
        self.reload(cx);
    }

    fn commit_group_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((target, input)) = self.group_input.take() else { return };
        let name = input.read(cx).value().trim().to_string();
        if !name.is_empty() {
            let db = &cx.global::<AppState>().db;
            match target {
                Some(id) => {
                    let _ = db.rename_group(id, &name);
                }
                None => {
                    if let Ok(id) = db.create_group(&name) {
                        self.group = GroupSel::Id(id);
                    }
                }
            }
        }
        self.focus_search(window, cx);
        self.reload(cx);
    }

    fn start_group_input(&mut self, target: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        let init = target.and_then(|id| self.groups.iter().find(|g| g.id == id)).map(|g| g.name.clone()).unwrap_or_default();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("分组名称", "Group name")).default_value(init));
        input.update(cx, |s, cx| s.focus(window, cx));
        self.group_input = Some((target, input));
        self.overlay = Overlay::None;
        cx.notify();
    }

    // ---------------- keyboard ----------------

    fn on_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = ks.modifiers;
        let key = ks.key.as_str();
        let c = cmd(&m);

        // modal layers first
        if let Overlay::Confirm(conf) = self.overlay.clone() {
            match key {
                "escape" => {
                    self.overlay = Overlay::None;
                    cx.notify();
                }
                "enter" => self.run_confirm(conf, window, cx),
                _ => {}
            }
            return true;
        }
        if !matches!(self.overlay, Overlay::None) && key == "escape" {
            self.overlay = Overlay::None;
            cx.notify();
            return true;
        }
        if self.edit.is_some() {
            match key {
                "escape" => {
                    if self.edit.as_ref().map(|e| e.group_open).unwrap_or(false) {
                        if let Some(e) = self.edit.as_mut() {
                            e.group_open = false;
                        }
                        cx.notify();
                    } else {
                        self.close_editor(window, cx);
                    }
                    return true;
                }
                "enter" if c => {
                    self.save_editor(window, cx);
                    return true;
                }
                "s" if c => {
                    self.save_editor(window, cx);
                    return true;
                }
                _ => return false,
            }
        }
        if self.group_input.is_some() {
            match key {
                "enter" => {
                    self.commit_group_input(window, cx);
                    return true;
                }
                "escape" => {
                    self.group_input = None;
                    self.focus_search(window, cx);
                    cx.notify();
                    return true;
                }
                _ => return false,
            }
        }

        let query_empty = self.query_text(cx).is_empty();
        match key {
            "escape" => {
                if self.sugg_sel.is_some() {
                    self.sugg_sel = None;
                    cx.notify();
                } else if !query_empty {
                    self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.last_query.clear();
                } else if !self.multi.is_empty() {
                    self.multi.clear();
                    cx.notify();
                } else {
                    app::close_panel(cx);
                }
                true
            }
            "up" => {
                if m.alt {
                    self.move_selected_fav(-1, cx);
                } else if m.shift {
                    self.extend_multi(-1, cx);
                } else if let Some(s) = self.sugg_sel {
                    let _ = s;
                } else if self.sel == 0 && !self.suggestions.is_empty() {
                    self.sugg_sel = Some(0);
                    cx.notify();
                } else if c {
                    self.select(0, cx);
                } else {
                    self.select(self.sel.saturating_sub(1), cx);
                }
                true
            }
            "down" => {
                if m.alt {
                    self.move_selected_fav(1, cx);
                } else if m.shift {
                    self.extend_multi(1, cx);
                } else if self.sugg_sel.is_some() {
                    self.sugg_sel = None;
                    cx.notify();
                } else if c {
                    self.select(self.rows.len().saturating_sub(1), cx);
                } else {
                    self.select(self.sel + 1, cx);
                }
                true
            }
            "pageup" => {
                self.select(self.sel.saturating_sub(8), cx);
                true
            }
            "pagedown" => {
                self.select(self.sel + 8, cx);
                true
            }
            "left" | "right" => {
                let dir = if key == "left" { -1 } else { 1 };
                if let Some(s) = self.sugg_sel {
                    let n = self.suggestions.len() as i32;
                    self.sugg_sel = Some(((s as i32 + dir).rem_euclid(n)) as usize);
                    cx.notify();
                    true
                } else if c {
                    self.cycle_filter(dir, cx);
                    true
                } else {
                    false
                }
            }
            "enter" => {
                if let Some(s) = self.sugg_sel {
                    self.apply_suggestion(s, window, cx);
                } else if c && self.tab == Tab::History {
                    self.open_editor(window, cx);
                } else {
                    self.paste_selected(m.shift, window, cx);
                }
                true
            }
            "tab" => {
                let t = if self.tab == Tab::History { Tab::Favorites } else { Tab::History };
                self.switch_tab(t, window, cx);
                true
            }
            "space" if query_empty && !c => {
                self.toggle_expanded(window, cx);
                // The platform text path may still insert the space; swallow it.
                self.swallow_space = true;
                true
            }
            "p" if c => {
                self.toggle_expanded(window, cx);
                true
            }
            "backspace" if c => {
                self.delete_selected(cx);
                true
            }
            "delete" if query_empty => {
                self.delete_selected(cx);
                true
            }
            "backspace" if query_empty && (!self.apps_filter.is_empty() || self.types != TypeFilter::All) => {
                if self.apps_filter.pop().is_none() {
                    self.types = TypeFilter::All;
                }
                self.reload(cx);
                true
            }
            "d" if c => {
                self.toggle_favorite(cx);
                true
            }
            "t" if c => {
                self.pin_selected(window, cx);
                true
            }
            "y" if c => {
                self.open_viewer(cx);
                true
            }
            "e" if c => {
                self.open_editor(window, cx);
                true
            }
            "c" if c && query_empty => {
                self.copy_selected(cx);
                true
            }
            "a" if c && query_empty => {
                self.multi = self.rows.iter().map(|r| r.id).collect();
                cx.notify();
                true
            }
            "," if c => {
                cx.defer(|cx| {
                    app::close_panel(cx);
                    app::open_settings(cx);
                });
                true
            }
            k if c && k.len() == 1 && k.chars().all(|ch| ('1'..='9').contains(&ch)) => {
                let n = k.parse::<usize>().unwrap_or(1) - 1;
                if let Some(r) = self.rows.get(n).cloned() {
                    self.paste_row(&r, m.shift, window, cx);
                }
                true
            }
            _ => false,
        }
    }

    fn extend_multi(&mut self, dir: i32, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let anchor = *self.anchor.get_or_insert(self.sel);
        let next = (self.sel as i32 + dir).clamp(0, self.rows.len() as i32 - 1) as usize;
        let (a, b) = if anchor <= next { (anchor, next) } else { (next, anchor) };
        self.multi = self.rows[a..=b].iter().map(|r| r.id).collect();
        self.select(next, cx);
    }

    fn click_row(&mut self, ix: usize, ev: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = ev.modifiers();
        if cmd(&m) {
            let id = self.rows[ix].id;
            if let Some(p) = self.multi.iter().position(|x| *x == id) {
                self.multi.remove(p);
            } else {
                if self.multi.is_empty() {
                    if let Some(cur) = self.selected() {
                        if cur.id != id {
                            self.multi.push(cur.id);
                        }
                    }
                }
                self.multi.push(id);
            }
            self.select(ix, cx);
        } else if m.shift {
            let anchor = self.anchor.unwrap_or(self.sel);
            let (a, b) = if anchor <= ix { (anchor, ix) } else { (ix, anchor) };
            self.anchor = Some(anchor);
            self.multi = self.rows[a..=b].iter().map(|r| r.id).collect();
            self.select(ix, cx);
        } else if !self.expanded || ev.click_count() >= 2 {
            // list-only mode: one click pastes; preview mode: click selects, double-click pastes
            let r = self.rows[ix].clone();
            self.paste_row(&r, false, window, cx);
        } else {
            self.multi.clear();
            self.anchor = None;
            self.select(ix, cx);
        }
    }

    // ---------------- rendering helpers ----------------

    fn app_icon_path(&self, app_id: Option<i64>, cx: &App) -> Option<std::path::PathBuf> {
        let a = self.apps.get(&app_id?)?;
        let icon = a.icon.as_ref()?;
        Some(cx.global::<AppState>().db.icons_dir().join(icon))
    }

    fn app_name(&self, app_id: Option<i64>) -> String {
        app_id.and_then(|id| self.apps.get(&id)).map(|a| a.name.clone()).unwrap_or_else(|| tr!("未知来源", "Unknown").into())
    }

    fn row_meta_size(r: &Row) -> String {
        match r.kind {
            Kind::Image => format!("{}×{} · {}", r.width, r.height, i18n::human_bytes(r.size)),
            Kind::Files => {
                let n = r.lines.max(1);
                if i18n::is_english() { format!("{n} file(s)") } else { format!("{n} 个文件") }
            }
            Kind::Link => link_host(&r.preview),
            Kind::Code => {
                if i18n::is_english() { format!("{} lines", r.lines) } else { format!("{} 行", r.lines) }
            }
            Kind::Rich => tr!("富文本", "Rich text").into(),
            Kind::Text => {
                if i18n::is_english() { format!("{} chars", r.chars) } else { format!("{} 字", r.chars) }
            }
        }
    }

    fn row_title(&self, r: &Row) -> String {
        if let Some(t) = &r.title {
            return t.clone();
        }
        match r.kind {
            Kind::Image => format!("{} {} × {}", tr!("图片", "Image"), r.width, r.height),
            Kind::Files => r
                .preview
                .split(' ')
                .map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p))
                .collect::<Vec<_>>()
                .join(", "),
            _ => r.preview.clone(),
        }
    }

    fn highlighted(&self, text: &str, p: &Palette, cx: &App) -> StyledText {
        let q = self.query_text(cx);
        let terms: Vec<String> = q.split_whitespace().map(|s| s.to_lowercase()).collect();
        let mut highlights = Vec::new();
        if !terms.is_empty() {
            let lower = text.to_lowercase();
            if lower.len() == text.len() {
                for t in &terms {
                    let mut start = 0;
                    while let Some(pos) = lower[start..].find(t.as_str()) {
                        let s = start + pos;
                        let e = s + t.len();
                        if text.is_char_boundary(s) && text.is_char_boundary(e) {
                            highlights.push((s..e, HighlightStyle { background_color: Some(p.mark), ..Default::default() }));
                        }
                        start = e;
                        if highlights.len() > 20 {
                            break;
                        }
                    }
                }
                highlights.sort_by_key(|h| h.0.start);
                let mut merged: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
                for h in highlights {
                    if let Some(last) = merged.last_mut() {
                        if h.0.start < last.0.end {
                            last.0.end = last.0.end.max(h.0.end);
                            continue;
                        }
                    }
                    merged.push(h);
                }
                highlights = merged;
            }
        }
        StyledText::new(text.to_string()).with_highlights(highlights)
    }

    fn render_item(&mut self, ix: usize, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.global::<Palette>().clone();
        let Some(item) = self.items.get(ix).cloned() else { return div().into_any_element() };
        match item {
            Item::Header(label) => div()
                .h(px(HEADER_H))
                .px(px(16.))
                .flex()
                .items_end()
                .pb(px(4.))
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text3)
                .child(label)
                .into_any_element(),
            Item::Row(ri) => div().w_full().flex().px(px(6.)).child(self.render_row(ri, &p, cx)).into_any_element(),
        }
    }

    fn render_row(&self, ri: usize, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let r = &self.rows[ri];
        let state = cx.global::<AppState>();
        let show_icons = state.shared.settings.read().show_app_icons;
        let selected = ri == self.sel;
        let in_multi = self.multi.contains(&r.id);
        let multi_mode = !self.multi.is_empty();
        let icon_path = self.app_icon_path(r.app_id, cx);
        let thumb = r.thumb.as_ref().map(|t| state.db.thumbs_dir().join(t));
        let title = self.row_title(r);
        let mono = r.kind == Kind::Code && r.title.is_none();
        let bg = if selected || in_multi { p.bg_selected } else { transparent_black() };
        let hover = p.bg_hover;
        let fav_tab = self.tab == Tab::Favorites;

        let meta: AnyElement = if r.fav && (r.title.is_some() || !r.tags.is_empty()) {
            let mut d = div().flex().items_center().gap(px(4.)).min_w(px(0.));
            for t in r.tags.iter().take(3) {
                d = d.child(tag(p, t.clone(), false, true));
            }
            let sub = if r.title.is_some() {
                match r.kind {
                    Kind::Image => format!("{}×{}", r.width, r.height),
                    _ => r.preview.clone(),
                }
            } else {
                Self::row_meta_size(r)
            };
            d.child(div().truncate().child(sub)).into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .min_w(px(0.))
                .child(self.app_name(r.app_id))
                .child(div().opacity(0.6).child("·"))
                .child(i18n::relative_time(r.ts))
                .child(div().opacity(0.6).child("·"))
                .child(div().truncate().child(Self::row_meta_size(r)))
                .into_any_element()
        };

        let title_el = div()
            .truncate()
            .text_size(px(if mono { 12. } else { 13. }))
            .line_height(px(18.))
            .text_color(p.text)
            .when(mono, |d| d.font_family(crate::theme::mono_font()))
            .child(self.highlighted(&title, p, cx));

        let mut row = div()
            .id(("row", r.id as u64 * 2 + r.fav as u64))
            .group("row")
            .flex_1()
            .h(px(ROW_H))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(8.))
            .bg(bg)
            .when(!(selected || in_multi), move |d| d.hover(move |s| s.bg(hover)))
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| this.click_row(ri, ev, window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                    this.select(ri, cx);
                    this.overlay = Overlay::RowMenu(ri, ev.position);
                    cx.notify();
                }),
            );

        {
            let id = r.id;
            let label: SharedString = title.chars().take(40).collect::<String>().into();
            row = row.on_drag(DragRow { id, fav: r.fav, label }, |d, _, _, cx| cx.new(|_| DragPreview { label: d.label.clone() }));
        }
        if fav_tab {
            let id = r.id;
            let accent = p.accent_soft;
            row = row
                .drag_over::<DragRow>(move |s, _, _, _| s.bg(accent))
                .on_drop(cx.listener(move |this, d: &DragRow, _w, cx| {
                    this.drag_track = None;
                    if d.id != id && d.fav {
                        let _ = cx.global::<AppState>().db.move_favorite(d.id, Some(id));
                        this.reload(cx);
                    }
                }))
                .child(
                    div()
                        .w(px(10.))
                        .flex_none()
                        .invisible()
                        .group_hover("row", |s| s.visible())
                        .when(selected, |d| d.visible())
                        .child(icon("icons/grip.svg", 12., p.text3)),
                );
        }
        if multi_mode {
            row = row.child(checkbox(p, in_multi));
        }
        row = row
            .child(app_tile(p, icon_path, r.kind, show_icons))
            .child(div().flex_1().min_w(px(0.)).flex().flex_col().child(title_el).child(
                div().text_size(px(11.)).line_height(px(15.)).text_color(p.text3).whitespace_nowrap().overflow_hidden().child(meta),
            ));
        let mut right = div().flex().flex_none().items_center().gap(px(6.));
        if let Some(t) = thumb.filter(|_| r.kind == Kind::Image) {
            right = right.child(img(t).w(px(44.)).h(px(30.)).rounded(px(5.)).object_fit(ObjectFit::Cover));
        }
        if r.starred && !fav_tab {
            right = right.child(icon("icons/star-fill.svg", 14., p.star));
        }
        if ri < 9 {
            right = right.child(
                div()
                    .invisible()
                    .group_hover("row", |s| s.visible())
                    .when(selected, |d| d.visible())
                    .child(kbd(p, shortcut(&format!("⌘{}", ri + 1)))),
            );
        }
        row.child(right)
    }

    fn render_search(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tokens = div().flex().items_center().gap(px(4.)).flex_none();
        if self.types != TypeFilter::All && self.tab == Tab::History {
            tokens = tokens.child(
                chip(p, "tok-type", true)
                    .child(self.types.label())
                    .child(icon("icons/x.svg", 10., p.accent))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.types = TypeFilter::All;
                        this.reload(cx);
                    })),
            );
        }
        for id in &self.apps_filter {
            let id = *id;
            let name = self.app_name(Some(id));
            tokens = tokens.child(
                chip(p, ("tok-app", id as u64), true)
                    .child(small_app_icon(self.app_icon_path(Some(id), cx)))
                    .child(name)
                    .child(icon("icons/x.svg", 10., p.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apps_filter.retain(|x| *x != id);
                        this.reload(cx);
                    })),
            );
        }
        let tab_ix = if self.tab == Tab::History { 0 } else { 1 };
        let weak = cx.entity().downgrade();
        div()
            .h(px(48.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(14.))
            .border_b_1()
            .border_color(p.border)
            .child(icon("icons/search.svg", 18., p.text3))
            .child(tokens)
            .child(
                div()
                    .flex_1()
                    .text_size(px(15.))
                    .child(Input::new(&self.search).appearance(false).bordered(false).focus_bordered(false)),
            )
            .child(segmented(p, "tabs", &[tr!("历史", "History"), tr!("收藏", "Favorites")], tab_ix, false, move |i, w, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.switch_tab(if i == 0 { Tab::History } else { Tab::Favorites }, w, cx);
                });
            }))
    }

    fn render_suggestions(&self, p: &Palette, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.suggestions.is_empty() {
            return None;
        }
        let mut d = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px(px(14.))
            .py(px(6.))
            .border_b_1()
            .border_color(p.border)
            .child(div().text_size(px(11.)).text_color(p.text3).child(tr!("筛选建议", "Filter")));
        for (i, s) in self.suggestions.iter().enumerate() {
            let on = self.sugg_sel == Some(i);
            let mut c = chip(p, ("sugg", i), on);
            c = match s {
                Sugg::App(id) => {
                    let a = self.apps.get(id);
                    c.child(small_app_icon(self.app_icon_path(Some(*id), cx)))
                        .child(format!("{} {}", tr!("只看", "Only"), a.map(|a| a.name.clone()).unwrap_or_default()))
                        .child(div().text_color(p.text3).child(a.map(|a| a.count.to_string()).unwrap_or_default()))
                }
                Sugg::Type(t) => c.child(icon(type_icon(*t), 12., if on { p.accent } else { p.text2 })).child(format!(
                    "{}{}",
                    tr!("只看", "Only "),
                    t.label()
                )),
            };
            d = d.child(c.on_click(cx.listener(move |this, _, w, cx| this.apply_suggestion(i, w, cx))));
        }
        d = d.child(div().flex_1()).child(hint(p, "↑", tr!("选择", "select")));
        Some(d)
    }

    fn render_filter_bar(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = div()
            .h(px(40.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .border_b_1()
            .border_color(p.border);
        match self.tab {
            Tab::History => {
                for t in TypeFilter::ALL {
                    let on = self.types == t;
                    bar = bar.child(
                        chip(p, ("type", t as usize), on).child(t.label()).on_click(cx.listener(move |this, _, _, cx| {
                            this.types = t;
                            this.sel = 0;
                            this.reload(cx);
                        })),
                    );
                }
                let label = if self.apps_filter.is_empty() {
                    tr!("来源应用", "Source app").to_string()
                } else {
                    self.apps_filter.iter().map(|id| self.app_name(Some(*id))).collect::<Vec<_>>().join(", ")
                };
                let on = !self.apps_filter.is_empty();
                bar = bar.child(
                    chip(p, "apps", on)
                        .max_w(px(160.))
                        .child(icon("icons/filter.svg", 12., if on { p.accent } else { p.text2 }))
                        .child(div().truncate().child(label))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.overlay = if matches!(this.overlay, Overlay::AppFilter) { Overlay::None } else { Overlay::AppFilter };
                            cx.notify();
                        })),
                );
            }
            Tab::Favorites => {
                let total: i64 = cx.global::<AppState>().db.favorites_count();
                bar = bar.child(
                    chip(p, "g-all", self.group == GroupSel::All)
                        .child(format!("{} · {}", tr!("全部", "All"), total))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.group = GroupSel::All;
                            this.sel = 0;
                            this.reload(cx);
                        })),
                );
                for g in &self.groups {
                    let id = g.id;
                    if let Some((Some(target), input)) = &self.group_input {
                        if *target == id {
                            bar = bar.child(self.group_input_chip(p, input));
                            continue;
                        }
                    }
                    let on = self.group == GroupSel::Id(id);
                    let accent = p.accent_soft;
                    bar = bar.child(
                        chip(p, ("g", id as u64), on)
                            .child(div().size(px(7.)).rounded(px(4.)).bg(p.group_color(g.color)))
                            .child(g.name.clone())
                            .drag_over::<DragRow>(move |s, _, _, _| s.bg(accent))
                            .on_drop(cx.listener(move |this, d: &DragRow, _, cx| {
                                this.drag_track = None;
                                let _ = cx.global::<AppState>().db.set_favorite_group(&[d.id], Some(id));
                                this.reload(cx);
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.group = GroupSel::Id(id);
                                this.sel = 0;
                                this.reload(cx);
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                    this.overlay = Overlay::GroupMenu(id, ev.position);
                                    cx.notify();
                                }),
                            ),
                    );
                }
                if let Some((None, input)) = &self.group_input {
                    bar = bar.child(self.group_input_chip(p, input));
                } else {
                    bar = bar.child(
                        chip(p, "g-add", false)
                            .px(px(7.))
                            .child(icon("icons/plus.svg", 12., p.text2))
                            .on_click(cx.listener(|this, _, w, cx| this.start_group_input(None, w, cx))),
                    );
                }
            }
        }
        let paused = app::settings(cx).paused;
        let pinned = self.pinned;
        bar.child(div().flex_1())
            .child(
                icon_button(p, "pin-panel", if pinned { "icons/pin-fill.svg" } else { "icons/pin.svg" }, Some(if pinned { p.accent } else { p.text2 }))
                    .tooltip(|_, cx| cx.new(|_| TipView(tr!("固定面板：失焦时不自动隐藏", "Pin panel: don't hide when focus leaves").into())).into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pinned = !this.pinned;
                        cx.notify();
                    })),
            )
            .child(
                icon_button(p, "pv", "icons/eye.svg", Some(if self.expanded { p.accent } else { p.text2 }))
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_expanded(w, cx))),
            )
            .child(
                icon_button(p, "pause", if paused { "icons/play.svg" } else { "icons/pause.svg" }, Some(if paused { p.star } else { p.text2 }))
                    .on_click(cx.listener(|_, _, _, cx| {
                        app::toggle_pause(cx);
                        cx.notify();
                    })),
            )
            .child(icon_button(p, "gear", "icons/gear.svg", None).on_click(|_, _, cx| {
                cx.defer(|cx| {
                    app::close_panel(cx);
                    app::open_settings(cx);
                })
            }))
    }

    fn group_input_chip(&self, p: &Palette, input: &Entity<InputState>) -> impl IntoElement {
        div()
            .flex_none()
            .w(px(120.))
            .h(px(24.))
            .px(px(6.))
            .rounded(px(12.))
            .border_1()
            .border_color(p.accent)
            .flex()
            .items_center()
            .text_size(px(12.))
            .child(Input::new(input).appearance(false).bordered(false).focus_bordered(false))
    }

    fn render_preview(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut pane = div().flex_1().min_w(px(0.)).flex().flex_col().bg(p.pane_bg());
        let Some(r) = self.selected().cloned() else {
            return pane.child(div().flex_1());
        };
        let state = cx.global::<AppState>();
        let content = self.preview.as_ref().filter(|x| x.0 == r.id && x.1 == r.fav).map(|x| x.2.clone()).unwrap_or_default();
        let body: AnyElement = match r.kind {
            Kind::Image => {
                let path = r.image.as_ref().map(|i| state.db.images_dir().join(i));
                div()
                    .id("pv-image")
                    .flex_1()
                    .m(px(14.))
                    .rounded(px(8.))
                    .bg(p.bg_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, ev: &ClickEvent, _, cx| {
                        if ev.click_count() >= 2 {
                            this.open_viewer(cx);
                        }
                    }))
                    .children(path.map(|pth| img(pth).size_full().object_fit(ObjectFit::Contain)))
                    .into_any_element()
            }
            Kind::Files => {
                let mut list = div().flex().flex_col().gap(px(6.)).p(px(16.));
                for line in content.text.lines() {
                    let exists = std::path::Path::new(line).exists();
                    list = list.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(icon(if exists { "icons/file.svg" } else { "icons/alert.svg" }, 14., if exists { p.t_file.fg } else { p.danger }))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(if exists { p.text } else { p.text3 })
                                    .when(!exists, |d| d.line_through())
                                    .child(line.to_string()),
                            ),
                    );
                }
                div().id("pv-files").flex_1().overflow_y_scroll().child(list).into_any_element()
            }
            _ => {
                let text: String = content.text.chars().take(20_000).collect();
                let mono = r.kind == Kind::Code;
                div()
                    .id("pv-text")
                    .flex_1()
                    .overflow_y_scroll()
                    .p(px(16.))
                    .on_click(cx.listener(|this, ev: &ClickEvent, _, cx| {
                        if ev.click_count() >= 2 {
                            this.open_viewer(cx);
                        }
                    }))
                    .child(
                        div()
                            .text_size(px(if mono { 12. } else { 13. }))
                            .line_height(px(if mono { 19. } else { 20. }))
                            .text_color(p.text)
                            .when(mono, |d| d.font_family(crate::theme::mono_font()))
                            .child(text),
                    )
                    .into_any_element()
            }
        };
        let icon_path = self.app_icon_path(r.app_id, cx);
        let mut meta = div().flex().flex_col().gap(px(4.)).px(px(16.)).py(px(10.)).border_t_1().border_color(p.border);
        let row = |k: &str, v: AnyElement| {
            div()
                .flex()
                .gap(px(8.))
                .text_size(px(11.))
                .child(div().w(px(56.)).flex_none().text_color(p.text3).child(k.to_string()))
                .child(div().flex().items_center().gap(px(6.)).text_color(p.text2).child(v))
        };
        meta = meta
            .child(row(
                tr!("来源", "Source"),
                div().flex().items_center().gap(px(6.)).child(small_app_icon(icon_path)).child(self.app_name(r.app_id)).into_any_element(),
            ))
            .child(row(tr!("时间", "Time"), div().child(i18n::full_time(r.ts)).into_any_element()))
            .child(row(
                tr!("大小", "Size"),
                div().child(format!("{} · {}", Self::row_meta_size(&r), i18n::human_bytes(r.size))).into_any_element(),
            ))
            .child(row(tr!("粘贴", "Pasted"), div().child(format!("{}", r.paste_count)).into_any_element()));
        let star_icon = if r.starred { "icons/star-fill.svg" } else { "icons/star.svg" };
        let actions = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(10.))
            .border_t_1()
            .border_color(p.border)
            .child(button(p, "pv-paste", BtnKind::Primary, true, Some("icons/paste.svg"), tr!("粘贴", "Paste")).on_click(cx.listener(
                |this, _, w, cx| this.paste_selected(false, w, cx),
            )))
            .child(button(p, "pv-copy", BtnKind::Secondary, true, Some("icons/copy.svg"), tr!("仅复制", "Copy")).on_click(cx.listener(
                |this, _, _, cx| this.copy_selected(cx),
            )))
            .child(div().flex_1())
            .child(
                icon_button(p, "pv-star", star_icon, Some(if r.starred { p.star } else { p.text2 }))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_favorite(cx))),
            )
            .when(r.kind != Kind::Files, |d| {
                d.child(
                    icon_button(p, "pv-zoom", "icons/maximize.svg", None)
                        .tooltip(|_, cx| cx.new(|_| TipView(format!("{} {}", tr!("放大查看", "Open large view"), shortcut("⌘Y")).into())).into())
                        .on_click(cx.listener(|this, _, _, cx| this.open_viewer(cx))),
                )
            })
            .child(icon_button(p, "pv-edit", "icons/edit.svg", None).on_click(cx.listener(|this, _, w, cx| this.open_editor(w, cx))))
            .child(icon_button(p, "pv-del", "icons/trash.svg", None).on_click(cx.listener(|this, _, _, cx| this.delete_selected(cx))));
        // Spreading two fingers over the preview opens the large viewer.
        let weak = cx.entity().downgrade();
        let pinch = canvas(
            |bounds, _, _| bounds,
            move |_, bounds, window, _| {
                window.on_mouse_event(move |ev: &PinchEvent, phase, _window, cx| {
                    if phase == DispatchPhase::Bubble && ev.delta > 0.02 && bounds.contains(&ev.position) && !app::viewer_active(cx) {
                        let _ = weak.update(cx, |this, cx| this.open_viewer(cx));
                    }
                });
            },
        )
        .absolute()
        .size_full();
        pane = pane.relative().border_l_1().border_color(p.border).child(pinch).child(body).child(meta).child(actions);
        pane
    }

    fn render_empty(&self, p: &Palette, cx: &App) -> impl IntoElement {
        let q = self.query_text(cx);
        let (title, sub): (String, String) = if !q.is_empty() {
            (
                format!("{} “{}”", tr!("没有找到", "No results for"), q),
                tr!("换个关键词，或者清除筛选条件", "Try another keyword or clear filters").into(),
            )
        } else if self.tab == Tab::Favorites && self.group != GroupSel::All {
            (
                tr!("这个分组还是空的", "This group is empty").into(),
                tr!("把收藏拖到上方的分组标签上即可移入", "Drag a favorite onto a group chip above to move it here").into(),
            )
        } else if self.tab == Tab::Favorites {
            (
                tr!("还没有收藏", "No favorites yet").into(),
                format!("{} {}", tr!("在历史中选中一条按", "Select an item in history and press"), shortcut("⌘D")),
            )
        } else {
            let keys = crate::hotkey::display_parts(&app::settings_ref(cx).hotkey_history).join("");
            (
                tr!("复制任意内容即可开始记录", "Copy anything to start").into(),
                format!("{} {} {}", tr!("之后随时按", "Press"), keys, tr!("找回", "anytime to bring it back")),
            )
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .child(
                div()
                    .size(px(40.))
                    .rounded(px(12.))
                    .bg(p.bg_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(if q.is_empty() { "icons/paste.svg" } else { "icons/search.svg" }, 20., p.text3)),
            )
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title))
            .child(div().text_size(px(12.)).text_color(p.text3).child(sub))
    }

    fn render_footer(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        if self.multi.len() > 1 {
            let n = self.multi.len();
            let fav = self.tab == Tab::Favorites;
            let mut bar = div()
                .h(px(40.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(12.))
                .border_t_1()
                .border_color(p.border)
                .child(div().flex_1().text_size(px(12.)).text_color(p.text2).child(format!(
                    "{} {} {}",
                    tr!("已选", "Selected"),
                    n,
                    tr!("项", "")
                )));
            if fav {
                bar = bar.child(
                    button(p, "m-group", BtnKind::Secondary, true, Some("icons/folder.svg"), tr!("移到分组", "Move to group"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.overlay = Overlay::GroupPicker;
                            cx.notify();
                        })),
                );
            } else {
                bar = bar.child(
                    button(p, "m-fav", BtnKind::Secondary, true, Some("icons/star.svg"), tr!("收藏", "Favorite"))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_favorite(cx))),
                );
            }
            bar = bar
                .child(
                    button(p, "m-del", BtnKind::DangerGhost, true, Some("icons/trash.svg"), tr!("删除", "Delete"))
                        .on_click(cx.listener(|this, _, _, cx| this.delete_selected(cx))),
                )
                .child(button(p, "m-cancel", BtnKind::Ghost, true, None, tr!("取消", "Cancel")).on_click(cx.listener(|this, _, _, cx| {
                    this.multi.clear();
                    cx.notify();
                })));
            return bar.into_any_element();
        }
        let fav = self.tab == Tab::Favorites;
        let q_empty = self.query_text(cx).is_empty();
        div()
            .h(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(12.))
            .border_t_1()
            .border_color(p.border)
            .child(hint(p, shortcut("↵"), tr!("粘贴", "Paste")))
            .child(hint(p, shortcut("⇧↵"), tr!("纯文本", "Plain")))
            .child(hint(p, shortcut(if fav { "⌘E" } else { "⌘D" }), if fav { tr!("编辑", "Edit") } else { tr!("收藏", "Favorite") }))
            .child(hint(
                p,
                if q_empty { "Space".to_string() } else { shortcut("⌘P").to_string() },
                if self.expanded { tr!("收起", "Collapse") } else { tr!("预览", "Preview") },
            ))
            .child(div().flex_1())
            .child(hint(p, "Tab", if fav { tr!("历史", "History") } else { tr!("收藏", "Favorites") }))
            .child(hint(p, "Esc", tr!("关闭", "Close")))
            .into_any_element()
    }

    fn render_overlay(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let catcher = |cx: &mut Context<Self>| {
            div().absolute().inset_0().occlude().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.overlay = Overlay::None;
                    cx.notify();
                }),
            )
        };
        match self.overlay.clone() {
            Overlay::None => None,
            Overlay::RowMenu(ri, pos) => {
                let r = self.rows.get(ri)?.clone();
                let fav = r.fav;
                let starred = r.starred;
                let menu = menu_container(p, 210.)
                    .child(menu_item(p, "m-paste", Some("icons/paste.svg"), tr!("粘贴", "Paste"), Some(shortcut("↵")), false).on_click(
                        cx.listener(move |this, _, w, cx| {
                            this.overlay = Overlay::None;
                            this.paste_selected(false, w, cx)
                        }),
                    ))
                    .child(
                        menu_item(p, "m-plain", Some("icons/text.svg"), tr!("粘贴为纯文本", "Paste as plain text"), Some(shortcut("⇧↵")), false)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.overlay = Overlay::None;
                                this.paste_selected(true, w, cx)
                            })),
                    )
                    .child(menu_item(p, "m-copy", Some("icons/copy.svg"), tr!("仅复制", "Copy only"), Some(shortcut("⌘C")), false).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.overlay = Overlay::None;
                            this.copy_selected(cx)
                        }),
                    ))
                    .child(separator(p))
                    .child(
                        menu_item(
                            p,
                            "m-fav",
                            Some("icons/star.svg"),
                            if fav || starred { tr!("取消收藏", "Unfavorite") } else { tr!("收藏", "Favorite") },
                            Some(shortcut("⌘D")),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.overlay = Overlay::None;
                            this.toggle_favorite(cx)
                        })),
                    )
                    .child(
                        menu_item(p, "m-edit", Some("icons/edit.svg"), tr!("编辑收藏", "Edit favorite"), Some(shortcut("⌘E")), false)
                            .on_click(cx.listener(move |this, _, w, cx| this.open_editor(w, cx))),
                    )
                    // files have no large view
                    .when(r.kind != Kind::Files, |d| {
                        d.child(
                            menu_item(p, "m-view", Some("icons/maximize.svg"), tr!("放大查看", "Large view"), Some(shortcut("⌘Y")), false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.overlay = Overlay::None;
                                    this.open_viewer(cx)
                                })),
                        )
                    })
                    .child(
                        menu_item(p, "m-pin", Some("icons/pin.svg"), tr!("固定到桌面", "Pin to desktop"), Some(shortcut("⌘T")), false)
                            .on_click(cx.listener(move |this, _, w, cx| this.pin_selected(w, cx))),
                    )
                    .child(separator(p))
                    .child(menu_item(p, "m-del", Some("icons/trash.svg"), tr!("删除", "Delete"), Some(shortcut("⌘⌫")), true).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.overlay = Overlay::None;
                            this.delete_selected(cx)
                        }),
                    ));
                Some(
                    div()
                        .absolute()
                        .inset_0()
                        .child(catcher(cx))
                        .child(deferred(anchored().position(pos).snap_to_window_with_margin(px(8.)).child(menu)))
                        .into_any_element(),
                )
            }
            Overlay::GroupMenu(id, pos) => {
                let mut colors = div().flex().gap(px(6.)).px(px(8.)).py(px(6.));
                for c in 0..crate::theme::GROUP_COLORS as i64 {
                    colors = colors.child(
                        div()
                            .id(("gc", c as u64))
                            .size(px(14.))
                            .rounded(px(7.))
                            .bg(p.group_color(c))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let _ = cx.global::<AppState>().db.set_group_color(id, c);
                                this.overlay = Overlay::None;
                                this.reload(cx);
                            })),
                    );
                }
                // greyed out at the ends of the bar, where there is nowhere to move
                let shift = |item: &'static str, icon: &'static str, label: &'static str, dir: i32, can: bool| -> AnyElement {
                    if !can {
                        return menu_item_disabled(p, icon, label).into_any_element();
                    }
                    menu_item(p, item, Some(icon), label, None, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let _ = cx.global::<AppState>().db.shift_group(id, dir);
                            this.overlay = Overlay::None;
                            this.reload(cx);
                        }))
                        .into_any_element()
                };
                let menu = menu_container(p, 200.)
                    .child(menu_item(p, "gm-rename", Some("icons/edit.svg"), tr!("重命名", "Rename"), None, false).on_click(cx.listener(
                        move |this, _, w, cx| this.start_group_input(Some(id), w, cx),
                    )))
                    .child(colors)
                    .child(shift("gm-left", "icons/chev-left.svg", tr!("左移", "Move left"), -1, self.groups.first().map(|g| g.id) != Some(id)))
                    .child(shift("gm-right", "icons/chev-right.svg", tr!("右移", "Move right"), 1, self.groups.last().map(|g| g.id) != Some(id)))
                    .child(separator(p))
                    .child(menu_item(p, "gm-del", Some("icons/trash.svg"), tr!("删除分组…", "Delete group…"), None, true).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.overlay = Overlay::Confirm(Confirm::DeleteGroup(id));
                            cx.notify();
                        }),
                    ));
                Some(
                    div()
                        .absolute()
                        .inset_0()
                        .child(catcher(cx))
                        .child(deferred(anchored().position(pos).snap_to_window_with_margin(px(8.)).child(menu)))
                        .into_any_element(),
                )
            }
            Overlay::AppFilter => {
                let mut menu = menu_container(p, 240.).max_h(px(320.));
                let mut list = div().id("app-list").flex().flex_col().overflow_y_scroll().max_h(px(270.));
                for a in &self.apps_sorted {
                    let id = a.id;
                    let on = self.apps_filter.contains(&id);
                    list = list.child(
                        menu_item(p, ("af", id as u64), None, a.name.clone(), Some(format!("{}{}", if on { "✓ " } else { "" }, a.count).into()), false)
                            .child(div())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(i) = this.apps_filter.iter().position(|x| *x == id) {
                                    this.apps_filter.remove(i);
                                } else {
                                    this.apps_filter.push(id);
                                }
                                this.sel = 0;
                                this.reload(cx);
                            })),
                    );
                }
                if self.apps_sorted.is_empty() {
                    list = list.child(div().p(px(10.)).text_size(px(12.)).text_color(p.text3).child(tr!("暂无来源", "No sources yet")));
                }
                menu = menu.child(list).child(separator(p)).child(
                    menu_item(p, "af-clear", None, tr!("清除筛选", "Clear filter"), None, false).on_click(cx.listener(|this, _, _, cx| {
                        this.apps_filter.clear();
                        this.overlay = Overlay::None;
                        this.reload(cx);
                    })),
                );
                Some(
                    div()
                        .absolute()
                        .inset_0()
                        .child(catcher(cx))
                        .child(div().absolute().top(px(88.)).left(px(250.)).child(menu))
                        .into_any_element(),
                )
            }
            Overlay::GroupPicker => {
                let mut menu = menu_container(p, 200.).child(
                    menu_item(p, "gp-none", None, tr!("未分组", "No group"), None, false).on_click(cx.listener(|this, _, _, cx| {
                        let ids = this.multi.clone();
                        let _ = cx.global::<AppState>().db.set_favorite_group(&ids, None);
                        this.overlay = Overlay::None;
                        this.multi.clear();
                        this.reload(cx);
                    })),
                );
                for g in &self.groups {
                    let id = g.id;
                    menu = menu.child(
                        menu_item(p, ("gp", id as u64), Some("icons/folder.svg"), g.name.clone(), None, false).on_click(cx.listener(
                            move |this, _, _, cx| {
                                let ids = this.multi.clone();
                                let _ = cx.global::<AppState>().db.set_favorite_group(&ids, Some(id));
                                this.overlay = Overlay::None;
                                this.multi.clear();
                                this.reload(cx);
                            },
                        )),
                    );
                }
                Some(
                    div()
                        .absolute()
                        .inset_0()
                        .child(catcher(cx))
                        .child(div().absolute().bottom(px(46.)).right(px(150.)).child(menu))
                        .into_any_element(),
                )
            }
            Overlay::Confirm(c) => {
                let (title, body, ok, danger): (String, String, &str, bool) = match &c {
                    Confirm::Unfavorite(ids) => (
                        tr!("取消收藏？", "Remove from favorites?").into(),
                        format!("{} {} {}", tr!("将移除", "This removes"), ids.len(), tr!("条收藏，历史记录不受影响。", "favorite(s). History is not affected.")),
                        tr!("取消收藏", "Remove"),
                        true,
                    ),
                    Confirm::DeleteMany(ids, fav) => (
                        format!("{} {} {}？", tr!("删除", "Delete"), ids.len(), tr!("项", "item(s)")),
                        if *fav { tr!("收藏将被永久删除。", "Favorites will be permanently deleted.").into() } else { tr!("历史记录将被删除，收藏不受影响。", "History will be deleted; favorites are kept.").into() },
                        tr!("删除", "Delete"),
                        true,
                    ),
                    Confirm::DeleteGroup(id) => (
                        format!("{} “{}”？", tr!("删除分组", "Delete group"), self.groups.iter().find(|g| g.id == *id).map(|g| g.name.clone()).unwrap_or_default()),
                        tr!("分组内的收藏会移到「未分组」，不会被删除。", "Favorites in it move to “No group”; nothing is deleted.").into(),
                        tr!("删除分组", "Delete group"),
                        true,
                    ),
                    Confirm::DiscardEdit => (
                        tr!("放弃修改？", "Discard changes?").into(),
                        tr!("未保存的修改将丢失。", "Unsaved changes will be lost.").into(),
                        tr!("放弃", "Discard"),
                        true,
                    ),
                };
                let c2 = c.clone();
                let dialog = div()
                    .w(px(340.))
                    .p(px(20.))
                    .rounded(px(10.))
                    .bg(p.bg_elev)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).mb(px(6.)).child(title))
                    .child(div().text_size(px(13.)).text_color(p.text2).mb(px(18.)).child(body))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(button(p, "cf-cancel", BtnKind::Secondary, false, None, tr!("取消", "Cancel")).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.overlay = Overlay::None;
                                    cx.notify();
                                },
                            )))
                            .child(
                                button(p, "cf-ok", if danger { BtnKind::Danger } else { BtnKind::Primary }, false, None, ok)
                                    .on_click(cx.listener(move |this, _, w, cx| this.run_confirm(c2.clone(), w, cx))),
                            ),
                    );
                Some(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(p.overlay)
                        .occlude()
                        .flex()
                        .justify_center()
                        .pt(px(90.))
                        .child(dialog)
                        .into_any_element(),
                )
            }
        }
    }

    fn render_editor(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let e = self.edit.as_ref()?;
        let group_name = e
            .group
            .and_then(|g| self.groups.iter().find(|x| x.id == g))
            .map(|g| g.name.clone())
            .unwrap_or_else(|| tr!("未分组", "No group").into());
        let field = |label: &str| div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(p.text2).mb(px(5.)).child(label.to_string());
        let mut tags = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(5.))
            .min_h(px(28.))
            .px(px(6.))
            .py(px(3.))
            .rounded(px(6.))
            .border_1()
            .border_color(p.border_strong)
            .bg(p.bg_elev);
        for (i, t) in e.tags.iter().enumerate() {
            tags = tags.child(
                div()
                    .id(("etag", i))
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .h(px(18.))
                    .px(px(6.))
                    .rounded(px(4.))
                    .bg(p.accent_soft)
                    .text_color(p.accent)
                    .text_size(px(11.))
                    .cursor_pointer()
                    .child(t.clone())
                    .child(icon("icons/x.svg", 9., p.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(e) = this.edit.as_mut() {
                            if i < e.tags.len() {
                                e.tags.remove(i);
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        tags = tags.child(div().flex_1().min_w(px(60.)).text_size(px(12.)).child(Input::new(&e.tag_input).appearance(false).bordered(false).focus_bordered(false)));

        let content_el: AnyElement = match (&e.content, &e.thumb) {
            (Some(c), _) => div()
                .h(px(120.))
                .text_size(px(12.))
                .font_family(crate::theme::mono_font())
                .child(Textarea::new(c).h_full())
                .into_any_element(),
            (None, Some(t)) => div()
                .h(px(120.))
                .rounded(px(6.))
                .bg(p.bg_subtle)
                .flex()
                .items_center()
                .justify_center()
                .child(img(t.clone()).max_h(px(110.)).object_fit(ObjectFit::Contain))
                .into_any_element(),
            _ => div()
                .p(px(10.))
                .rounded(px(6.))
                .bg(p.bg_subtle)
                .text_size(px(12.))
                .text_color(p.text3)
                .child(tr!("此类型内容不可编辑", "This content type can't be edited"))
                .into_any_element(),
        };

        let mut group_select = div()
            .id("eg")
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .h(px(28.))
            .px(px(10.))
            .rounded(px(6.))
            .border_1()
            .border_color(p.border_strong)
            .bg(p.bg_elev)
            .text_size(px(13.))
            .text_color(p.text)
            .cursor_pointer()
            .child(group_name)
            .child(icon("icons/chev.svg", 14., p.text3))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(e) = this.edit.as_mut() {
                    e.group_open = !e.group_open;
                }
                cx.notify();
            }));
        if e.group_open {
            let mut menu = menu_container(p, 180.).child(
                menu_item(p, "eg-none", None, tr!("未分组", "No group"), None, false).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(e) = this.edit.as_mut() {
                        e.group = None;
                        e.group_open = false;
                    }
                    cx.notify();
                })),
            );
            for g in &self.groups {
                let id = g.id;
                menu = menu.child(
                    menu_item(p, ("eg", id as u64), Some("icons/folder.svg"), g.name.clone(), None, false).on_click(cx.listener(
                        move |this, _, _, cx| {
                            if let Some(e) = this.edit.as_mut() {
                                e.group = Some(id);
                                e.group_open = false;
                            }
                            cx.notify();
                        },
                    )),
                );
            }
            group_select = group_select.child(deferred(anchored().anchor(Anchor::TopLeft).child(div().mt(px(30.)).child(menu))));
        }

        let sheet = div()
            .w(px(440.))
            .rounded(px(10.))
            .bg(p.bg_elev)
            .border_1()
            .border_color(p.border)
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(16.))
                    .pt(px(14.))
                    .pb(px(6.))
                    .child(app_tile(p, e.app_icon.clone(), e.kind, true))
                    .child(div().flex_1().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(tr!("编辑收藏", "Edit favorite")))
                    .child(icon_button(p, "e-close", "icons/x.svg", None).on_click(cx.listener(|this, _, w, cx| this.close_editor(w, cx)))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .px(px(16.))
                    .pt(px(8.))
                    .pb(px(4.))
                    .child(div().child(field(tr!("标题", "Title"))).child(Input::new(&e.title)))
                    .child(div().child(field(tr!("内容", "Content"))).child(content_el))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .child(div().flex_1().child(field(tr!("分组", "Group"))).child(group_select))
                            .child(div().flex_1().child(field(tr!("标签", "Tags"))).child(tags)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .p(px(16.))
                    .child(
                        button(p, "e-unfav", BtnKind::DangerGhost, true, Some("icons/trash.svg"), tr!("取消收藏", "Unfavorite")).on_click(
                            cx.listener(|this, _, _, cx| {
                                if let Some(e) = this.edit.take() {
                                    this.overlay = Overlay::Confirm(Confirm::Unfavorite(vec![e.fav_id]));
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .child(div().flex_1())
                    .child(button(p, "e-cancel", BtnKind::Ghost, false, None, tr!("取消", "Cancel")).on_click(cx.listener(
                        |this, _, w, cx| this.close_editor(w, cx),
                    )))
                    .child(
                        button(p, "e-save", BtnKind::Primary, false, None, tr!("保存", "Save"))
                            .child(kbd(p, shortcut("⌘↵")).bg(transparent_black()).text_color(p.accent_fg).border_color(p.accent_fg.opacity(0.4)))
                            .on_click(cx.listener(|this, _, w, cx| this.save_editor(w, cx))),
                    ),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .bg(p.overlay)
                .occlude()
                .flex()
                .justify_center()
                .pt(px(40.))
                .child(sheet)
                .into_any_element(),
        )
    }
}

fn type_icon(t: TypeFilter) -> &'static str {
    match t {
        TypeFilter::All | TypeFilter::Text => "icons/text.svg",
        TypeFilter::Link => "icons/link.svg",
        TypeFilter::Image => "icons/image.svg",
        TypeFilter::Files => "icons/file.svg",
    }
}

/// Plain tooltip.
struct TipView(SharedString);

impl Render for TipView {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.global::<Palette>().clone();
        div().px(px(8.)).py(px(4.)).rounded(px(6.)).bg(p.toast_bg).text_color(p.toast_fg).text_size(px(11.)).child(self.0.clone())
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.global::<Palette>().clone();
        // A row dragged and released outside the panel becomes a sticky note.
        if let Some((id, fav, pos)) = self.drag_track {
            if !cx.has_active_drag() {
                self.drag_track = None;
                let b = window.bounds();
                let outside = pos.x < px(0.) || pos.y < px(0.) || pos.x > b.size.width || pos.y > b.size.height;
                if outside {
                    let origin = point(b.origin.x + pos.x - px(24.), b.origin.y + pos.y - px(14.));
                    let display = window.display(cx).map(|d| u64::from(d.id()));
                    cx.defer(move |cx| app::open_pin(id, fav, display, Some(origin), cx));
                }
            }
        }
        let list_el: AnyElement = if self.rows.is_empty() {
            self.render_empty(&p, cx).into_any_element()
        } else {
            list(self.list.clone(), cx.processor(|this, ix, window, cx| this.render_item(ix, window, cx)))
                .flex_1()
                .size_full()
                .into_any_element()
        };
        let mut main = div().flex_1().min_h(px(0.)).flex();
        let list_col = div().flex().flex_col().min_h(px(0.)).pb(px(6.)).child(list_el);
        let compact = window.bounds().size.width < px(EXPANDED_W - 40.);
        if self.expanded && !compact {
            main = main.child(list_col.w(px(360.)).flex_none()).child(self.render_preview(&p, cx));
        } else {
            main = main.child(list_col.flex_1());
        }
        let mut root = div()
            .id("panel")
            .on_drag_move::<DragRow>(cx.listener(|this, ev: &DragMoveEvent<DragRow>, _, cx| {
                let d = ev.drag(cx);
                this.drag_track = Some((d.id, d.fav, ev.event.position));
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.window_bg())
            .rounded(px(12.))
            .text_color(p.text)
            .text_size(px(13.))
            .font_family(crate::theme::ui_font())
            .child(self.render_search(&p, cx))
            .children(self.render_suggestions(&p, cx))
            .child(self.render_filter_bar(&p, cx));
        if app::settings(cx).paused {
            root = root.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(7.))
                    .text_size(px(12.))
                    .bg(p.star.opacity(0.14))
                    .border_b_1()
                    .border_color(p.border)
                    .child(icon("icons/pause.svg", 14., p.star))
                    .child(tr!("已暂停记录", "Recording paused"))
                    .child(div().flex_1())
                    .child(button(&p, "resume", BtnKind::Secondary, true, None, tr!("恢复", "Resume")).on_click(cx.listener(|_, _, _, cx| {
                        app::toggle_pause(cx);
                        cx.notify();
                    }))),
            );
        }
        root = root.child(main);
        if let Some((msg, fav)) = self.notice.clone() {
            let mut n = div()
                .absolute()
                .bottom(px(44.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child({
                    let mut pill = div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .h(px(32.))
                        .px(px(14.))
                        .rounded(px(16.))
                        .bg(p.toast_bg)
                        .text_color(p.toast_fg)
                        .text_size(px(12.))
                        .shadow_lg()
                        .child(icon("icons/check.svg", 14., p.success))
                        .child(msg);
                    if let Some(f) = fav {
                        pill = pill.child(
                            div()
                                .id("notice-edit")
                                .cursor_pointer()
                                .text_color(p.accent)
                                .child(format!("{} {}", shortcut("⌘E"), tr!("编辑", "Edit")))
                                .on_click(cx.listener(move |this, _, w, cx| this.open_editor_for(f, w, cx))),
                        );
                    }
                    pill
                });
            n = n.occlude();
            root = root.child(n);
        }
        root = root.child(self.render_footer(&p, cx));
        if let Some(ed) = self.render_editor(&p, cx) {
            root = root.child(ed);
        }
        if let Some(ov) = self.render_overlay(&p, cx) {
            root = root.child(ov);
        }
        root
    }
}
