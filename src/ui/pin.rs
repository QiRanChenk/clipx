//! Sticky note: one item floating above other windows. Click to paste.

use gpui::prelude::*;
use gpui::*;

use crate::app::{self, AppState, PasteOpts};
use crate::i18n;
use crate::model::{Kind, Row};
use crate::theme::Palette;
use crate::tr;
use crate::ui::widgets::*;

pub struct PinView {
    row: Row,
    text: String,
    _subs: Vec<Subscription>,
}

impl PinView {
    pub fn new(row: Row, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx
            .global::<AppState>()
            .db
            .content(row.id, row.fav)
            .map(|c| c.text.chars().take(600).collect::<String>())
            .unwrap_or_default();
        let (id, fav) = (row.id, row.fav);
        let subs = vec![cx.observe_window_bounds(window, move |_, window, cx| {
            let origin = window.bounds().origin;
            let display = window.display(cx).map(|d| u64::from(d.id()));
            app::pin_moved(id, fav, display, origin, cx);
        })];
        Self { row, text, _subs: subs }
    }

    fn act(&self, copy_only: bool, plain: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (id, fav, kind) = (self.row.id, self.row.fav, self.row.kind);
        let opts = PasteOpts { plain, copy_only, keep_open: true, source: Some(window.window_handle()) };
        cx.defer(move |cx| app::paste(id, fav, kind, opts, cx));
    }

    fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (id, fav) = (self.row.id, self.row.fav);
        window.remove_window();
        cx.defer(move |cx| app::pin_closed(id, fav, cx));
    }
}

impl Render for PinView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.global::<Palette>().clone();
        let state = cx.global::<AppState>();
        let r = &self.row;
        let apps = state.db.apps().unwrap_or_default();
        let app = r.app_id.and_then(|id| apps.into_iter().find(|a| a.id == id));
        let icon_path = app.as_ref().and_then(|a| a.icon.clone()).map(|i| state.db.icons_dir().join(i));
        let title = r.title.clone().unwrap_or_else(|| match r.kind {
            Kind::Image => format!("{} {}×{}", tr!("图片", "Image"), r.width, r.height),
            _ => app.as_ref().map(|a| a.name.clone()).unwrap_or_else(|| tr!("便签", "Note").into()),
        });
        let image = r.image.as_ref().map(|i| state.db.images_dir().join(i));
        let tc = type_color(&p, r.kind);

        let header = div()
            .id("pin-head")
            .h(px(30.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .pl(px(10.))
            .pr(px(4.))
            .cursor_grab()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(match icon_path {
                Some(pth) => img(pth).size(px(14.)).rounded(px(3.)).flex_none().into_any_element(),
                None => icon(r.kind.icon(), 13., tc.fg).into_any_element(),
            })
            .child(div().flex_1().min_w(px(0.)).truncate().text_size(px(11.)).font_weight(FontWeight::MEDIUM).text_color(p.text2).child(title))
            .child(div().text_size(px(10.)).text_color(p.text3).child(i18n::relative_time(r.ts)))
            .child(
                div()
                    .id("pin-close")
                    .size(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .hover({
                        let h = p.bg_hover;
                        move |s| s.bg(h)
                    })
                    .child(icon("icons/x.svg", 12., p.text3))
                    .on_click(cx.listener(|this, _, w, cx| this.close(w, cx))),
            );

        let hover = p.bg_hover;
        let body: AnyElement = match (r.kind, image) {
            (Kind::Image, Some(path)) => div()
                .flex_1()
                .mx(px(8.))
                .rounded(px(6.))
                .bg(p.bg_subtle)
                .overflow_hidden()
                .child(img(path).size_full().object_fit(ObjectFit::Contain))
                .into_any_element(),
            _ => div()
                .flex_1()
                .px(px(10.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(p.text)
                .when(r.kind == Kind::Code, |d| d.font_family(crate::theme::mono_font()).text_size(px(11.)))
                .overflow_hidden()
                .child(div().line_clamp(4).child(self.text.clone()))
                .into_any_element(),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .border_1()
            .border_color(p.border_strong)
            .bg(p.window_bg())
            .text_color(p.text)
            .font_family(crate::theme::ui_font())
            .child(header)
            .child(
                div()
                    .id("pin-body")
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .rounded(px(6.))
                    .mx(px(2.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(|this, _, w, cx| this.act(false, false, w, cx)))
                    .child(body),
            )
            .child(
                div()
                    .h(px(36.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(8.))
                    .child(button(&p, "pin-paste", BtnKind::Primary, true, Some("icons/paste.svg"), tr!("粘贴", "Paste")).on_click(cx.listener(
                        |this, _, w, cx| this.act(false, false, w, cx),
                    )))
                    .child(button(&p, "pin-copy", BtnKind::Secondary, true, Some("icons/copy.svg"), tr!("复制", "Copy")).on_click(cx.listener(
                        |this, _, w, cx| this.act(true, false, w, cx),
                    )))
                    .when(r.kind.is_textual(), |d| {
                        d.child(button(&p, "pin-plain", BtnKind::Ghost, true, None, tr!("纯文本", "Plain")).on_click(cx.listener(
                            |this, _, w, cx| this.act(false, true, w, cx),
                        )))
                    }),
            )
    }
}
