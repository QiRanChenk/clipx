//! Large viewer for one item: zoomable image, or scrollable selectable text.

use gpui::prelude::*;
use gpui::*;
use gpui_component::input::{Textarea, TextareaState};

use crate::app::{self, AppState, PasteOpts};
use crate::i18n;
use crate::model::{Content, Kind, Row};
use crate::theme::Palette;
use crate::tr;
use crate::ui::widgets::*;

pub const BAR_H: f32 = 44.;
const MAX_TEXT: usize = 200_000;

enum Body {
    Image {
        path: std::path::PathBuf,
        /// natural size in logical pixels
        nat: (f32, f32),
        fit: bool,
        scale: f32,
        /// image center offset from the viewport center
        offset: Point<f32>,
        drag: Option<Point<Pixels>>,
    },
    Text(Entity<TextareaState>),
}

pub struct Viewer {
    row: Row,
    content: Content,
    body: Body,
    focus: FocusHandle,
    truncated: bool,
    modal: bool,
    _subs: Vec<Subscription>,
}

fn cmd(m: &Modifiers) -> bool {
    if cfg!(target_os = "macos") { m.platform } else { m.control }
}

impl Viewer {
    pub fn new(row: Row, content: Content, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let mut truncated = false;
        let body = if row.kind == Kind::Image {
            let path = cx.global::<AppState>().db.images_dir().join(content.image.clone().unwrap_or_default());
            let sf = window.scale_factor().max(1.0);
            Body::Image {
                path,
                nat: (row.width as f32 / sf, row.height as f32 / sf),
                fit: true,
                scale: 1.0,
                offset: point(0., 0.),
                drag: None,
            }
        } else {
            let mut text = content.text.clone();
            if text.chars().count() > MAX_TEXT {
                text = text.chars().take(MAX_TEXT).collect();
                truncated = true;
            }
            let state = cx.new(|cx| TextareaState::new(window, cx).default_value(text));
            Body::Text(state)
        };
        match &body {
            Body::Text(t) => t.update(cx, |s, cx| s.focus(window, cx)),
            Body::Image { .. } => focus.focus(window, cx),
        }
        let mut subs = Vec::new();
        subs.push(cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() && !this.modal {
                cx.defer(|cx| app::viewer_lost_focus(cx));
            }
        }));
        let handle = window.window_handle();
        let weak = cx.entity().downgrade();
        subs.push(cx.intercept_keystrokes(move |ev, window, cx| {
            if window.window_handle() != handle {
                return;
            }
            let ks = ev.keystroke.clone();
            if weak.update(cx, |this, cx| this.on_key(&ks, window, cx)).unwrap_or(false) {
                cx.stop_propagation();
            }
        }));
        Self { row, content, body, focus, truncated, modal: false, _subs: subs }
    }

    fn is_image(&self) -> bool {
        matches!(self.body, Body::Image { .. })
    }

    fn on_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = ks.modifiers;
        let c = cmd(&m);
        let image = self.is_image();
        match ks.key.as_str() {
            "escape" => {
                cx.defer(|cx| app::close_viewer(true, cx));
                true
            }
            "space" if image => {
                cx.defer(|cx| app::close_viewer(true, cx));
                true
            }
            "w" if c => {
                cx.defer(|cx| app::close_viewer(true, cx));
                true
            }
            "enter" if image || c => {
                self.act(false, m.shift, cx);
                true
            }
            "c" if c && image => {
                self.act(true, false, cx);
                true
            }
            "s" if c => {
                self.save(window, cx);
                true
            }
            "t" if c => {
                let (id, fav) = (self.row.id, self.row.fav);
                cx.defer(move |cx| {
                    app::close_viewer(true, cx);
                    app::open_pin(id, fav, None, None, cx);
                });
                true
            }
            "=" | "+" if c && image => {
                self.zoom_by(1.25, None, window);
                cx.notify();
                true
            }
            "-" if c && image => {
                self.zoom_by(0.8, None, window);
                cx.notify();
                true
            }
            "0" if c && image => {
                self.set_fit(cx);
                true
            }
            "1" if c && image => {
                self.set_actual(window, cx);
                true
            }
            _ => false,
        }
    }

    fn viewport(window: &Window) -> (f32, f32) {
        let s = window.viewport_size();
        (f32::from(s.width), (f32::from(s.height) - BAR_H).max(1.0))
    }

    fn fit_scale(nat: (f32, f32), window: &Window) -> f32 {
        let (vw, vh) = Self::viewport(window);
        let pad = 24.0;
        ((vw - pad * 2.0) / nat.0).min((vh - pad * 2.0) / nat.1).min(1.0).max(0.01)
    }

    fn current_scale(&self, window: &Window) -> f32 {
        match &self.body {
            Body::Image { nat, fit: true, .. } => Self::fit_scale(*nat, window),
            Body::Image { scale, .. } => *scale,
            _ => 1.0,
        }
    }

    /// Zoom around `at` (window coordinates); `None` = viewport center.
    fn zoom_by(&mut self, factor: f32, at: Option<Point<Pixels>>, window: &Window) {
        let cur = self.current_scale(window);
        let (vw, vh) = Self::viewport(window);
        if let Body::Image { fit, scale, offset, .. } = &mut self.body {
            let new = (cur * factor).clamp(0.05, 16.0);
            let p = at.map(|p| point(f32::from(p.x) - vw / 2.0, f32::from(p.y) - vh / 2.0)).unwrap_or(point(0., 0.));
            let k = new / cur;
            *offset = point(p.x - (p.x - offset.x) * k, p.y - (p.y - offset.y) * k);
            *scale = new;
            *fit = false;
        }
    }

    fn set_fit(&mut self, cx: &mut Context<Self>) {
        if let Body::Image { fit, offset, .. } = &mut self.body {
            *fit = true;
            *offset = point(0., 0.);
        }
        cx.notify();
    }

    fn set_actual(&mut self, window: &Window, cx: &mut Context<Self>) {
        let sf = window.scale_factor().max(1.0);
        if let Body::Image { fit, scale, offset, .. } = &mut self.body {
            // 100% = one image pixel per screen pixel
            *scale = 1.0 / sf * sf;
            *fit = false;
            *offset = point(0., 0.);
        }
        cx.notify();
    }

    fn toggle_fit(&mut self, window: &Window, cx: &mut Context<Self>) {
        let fitting = matches!(self.body, Body::Image { fit: true, .. });
        if fitting { self.set_actual(window, cx) } else { self.set_fit(cx) }
    }

    fn act(&self, copy_only: bool, plain: bool, cx: &mut Context<Self>) {
        let (id, fav, kind) = (self.row.id, self.row.fav, self.row.kind);
        cx.defer(move |cx| {
            app::close_viewer(false, cx);
            app::paste(id, fav, kind, PasteOpts { plain, copy_only, ..Default::default() }, cx);
        });
    }

    fn save(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let dir = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(|d| d.to_path_buf()))
            .unwrap_or_else(std::env::temp_dir);
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let name = if self.is_image() { format!("clipx-{stamp}.png") } else { format!("clipx-{stamp}.txt") };
        self.modal = true;
        cx.activate(true);
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        let image = match &self.body {
            Body::Image { path, .. } => Some(path.clone()),
            _ => None,
        };
        let text = self.content.text.clone();
        cx.spawn(async move |this, cx| {
            let res = rx.await;
            let _ = this.update(cx, |this, cx| {
                this.modal = false;
                if let Ok(Ok(Some(dest))) = res {
                    let r = match &image {
                        Some(src) => std::fs::copy(src, &dest).map(|_| ()),
                        None => std::fs::write(&dest, text.as_bytes()),
                    };
                    let msg = match r {
                        Ok(()) => format!("{} {}", tr!("已保存到", "Saved to"), dest.display()),
                        Err(e) => format!("{}: {e}", tr!("保存失败", "Save failed")),
                    };
                    cx.defer(move |cx| app::show_toast(msg.into(), cx));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_image(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (vw, vh) = Self::viewport(window);
        let scale = self.current_scale(window);
        let Body::Image { path, nat, offset, drag, .. } = &self.body else { return div().into_any_element() };
        let (w, h) = (nat.0 * scale, nat.1 * scale);
        let left = vw / 2.0 + offset.x - w / 2.0;
        let top = vh / 2.0 + offset.y - h / 2.0;
        let dragging = drag.is_some();
        let checker = p.bg_subtle;
        div()
            .id("viewer-canvas")
            .flex_1()
            .relative()
            .overflow_hidden()
            .when(dragging, |d| d.cursor_grabbing())
            .when(!dragging, |d| d.cursor_grab())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    if ev.click_count >= 2 {
                        this.toggle_fit(window, cx);
                        return;
                    }
                    let cur = this.current_scale(window);
                    if let Body::Image { drag, fit, scale, .. } = &mut this.body {
                        *drag = Some(ev.position);
                        if *fit {
                            *scale = cur;
                            *fit = false;
                        }
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if let Body::Image { drag: Some(last), offset, .. } = &mut this.body {
                    if ev.pressed_button == Some(MouseButton::Left) {
                        let d = ev.position - *last;
                        *offset = point(offset.x + f32::from(d.x), offset.y + f32::from(d.y));
                        *last = ev.position;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if let Body::Image { drag, .. } = &mut this.body {
                        *drag = None;
                    }
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|this, ev: &ScrollWheelEvent, window, cx| {
                let d = ev.delta.pixel_delta(px(20.));
                if cmd(&ev.modifiers) {
                    let f = (-f32::from(d.y) * 0.01).exp();
                    this.zoom_by(f, Some(ev.position), window);
                } else {
                    let cur = this.current_scale(window);
                    if let Body::Image { offset, fit, scale, .. } = &mut this.body {
                        if *fit {
                            *scale = cur;
                            *fit = false;
                        }
                        *offset = point(offset.x + f32::from(d.x), offset.y + f32::from(d.y));
                    }
                }
                cx.notify();
            }))
            .child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(w))
                    .h(px(h))
                    .bg(checker)
                    .shadow_lg()
                    .child(img(path.clone()).size_full()),
            )
            .into_any_element()
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.global::<Palette>().clone();
        let state = cx.global::<AppState>();
        let r = self.row.clone();
        let app_info = r.app_id.and_then(|id| state.db.apps().ok()?.into_iter().find(|a| a.id == id));
        let icon_path = app_info.as_ref().and_then(|a| a.icon.clone()).map(|i| state.db.icons_dir().join(i));
        let app_name = app_info.map(|a| a.name).unwrap_or_else(|| tr!("未知来源", "Unknown").into());
        let image = self.is_image();
        let meta = match r.kind {
            Kind::Image => format!("{}×{} · {}", r.width, r.height, i18n::human_bytes(r.size)),
            _ => {
                let n = if i18n::is_english() { format!("{} chars · {} lines", r.chars, r.lines) } else { format!("{} 字 · {} 行", r.chars, r.lines) };
                if self.truncated { format!("{n} · {}", tr!("仅显示前 20 万字", "first 200k chars shown")) } else { n }
            }
        };
        let body = if image {
            self.render_image(&p, window, cx)
        } else if let Body::Text(t) = &self.body {
            let mono = r.kind == Kind::Code;
            div()
                .flex_1()
                .min_h(px(0.))
                .p(px(12.))
                .text_size(px(if mono { 12. } else { 14. }))
                .line_height(px(if mono { 19. } else { 22. }))
                .when(mono, |d| d.font_family(crate::theme::mono_font()))
                .child(Textarea::new(t).readonly(true).h_full())
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let zoom_label = format!("{:.0}%", self.current_scale(window) * window.scale_factor().max(1.0) * 100.0 / window.scale_factor().max(1.0));
        let mut bar = div()
            .id("viewer-bar")
            .h(px(BAR_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .border_t_1()
            .border_color(p.border)
            .bg(p.pane_bg())
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(small_app_icon(icon_path))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(11.))
                    .text_color(p.text3)
                    .child(format!("{app_name} · {} · {meta}", i18n::relative_time(r.ts))),
            );
        if image {
            bar = bar
                .child(icon_button(&p, "z-out", "icons/zoom-out.svg", None).on_click(cx.listener(|this, _, w, cx| {
                    this.zoom_by(0.8, None, w);
                    cx.notify();
                })))
                .child(
                    div()
                        .id("z-label")
                        .w(px(48.))
                        .text_center()
                        .text_size(px(11.))
                        .text_color(p.text2)
                        .cursor_pointer()
                        .child(zoom_label)
                        .on_click(cx.listener(|this, _, w, cx| this.toggle_fit(w, cx))),
                )
                .child(icon_button(&p, "z-in", "icons/zoom-in.svg", None).on_click(cx.listener(|this, _, w, cx| {
                    this.zoom_by(1.25, None, w);
                    cx.notify();
                })))
                .child(div().w(px(1.)).h(px(18.)).bg(p.border));
        }
        bar = bar
            .child(button(&p, "v-paste", BtnKind::Primary, true, Some("icons/paste.svg"), tr!("粘贴", "Paste")).on_click(cx.listener(|this, _, _, cx| this.act(false, false, cx))))
            .child(
                button(&p, "v-copy", BtnKind::Secondary, true, Some("icons/copy.svg"), if image { tr!("复制", "Copy") } else { tr!("复制全部", "Copy all") })
                    .on_click(cx.listener(|this, _, _, cx| this.act(true, false, cx))),
            )
            .child(icon_button(&p, "v-save", "icons/download.svg", None).tooltip(|_, cx| cx.new(|_| Tip(tr!("另存为…", "Save as…").into())).into()).on_click(cx.listener(|this, _, w, cx| this.save(w, cx))))
            .child(icon_button(&p, "v-pin", "icons/pin.svg", None).tooltip(|_, cx| cx.new(|_| Tip(tr!("固定为便签", "Pin as note").into())).into()).on_click(cx.listener(|this, _, _, cx| {
                let (id, fav) = (this.row.id, this.row.fav);
                cx.defer(move |cx| {
                    app::close_viewer(true, cx);
                    app::open_pin(id, fav, None, None, cx);
                });
            })))
            .child(icon_button(&p, "v-close", "icons/x.svg", None).on_click(|_, _, cx| cx.defer(|cx| app::close_viewer(true, cx))));

        // Pinch is taken at window level: gpui's per-element pinch needs a hover state that
        // only exists after the mouse moved, and the viewer opens under a still cursor.
        let weak = cx.entity().downgrade();
        let pinch = canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                window.on_mouse_event(move |ev: &PinchEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        if matches!(ev.phase, TouchPhase::Started) {
                            log::info!("viewer pinch gesture started");
                        }
                        let _ = weak.update(cx, |this, cx| {
                            if this.is_image() {
                                this.zoom_by(1.0 + ev.delta, Some(ev.position), window);
                                cx.notify();
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0();

        div()
            .id("viewer")
            .track_focus(&self.focus)
            .child(pinch)
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(12.))
            .overflow_hidden()
            .border_1()
            .border_color(p.border_strong)
            .bg(if image { if p.dark { p.bg.opacity(0.92) } else { p.bg_elev.opacity(0.94) } } else { p.window_bg() })
            .text_color(p.text)
            .font_family(crate::theme::ui_font())
            .child(body)
            .child(bar)
    }
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.global::<Palette>().clone();
        div().px(px(8.)).py(px(4.)).rounded(px(6.)).bg(p.toast_bg).text_color(p.toast_fg).text_size(px(11.)).child(self.0.clone())
    }
}
