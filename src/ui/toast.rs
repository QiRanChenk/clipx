use gpui::prelude::*;
use gpui::*;

use crate::theme::Palette;
use crate::ui::widgets::icon;

/// A small non-focusable window at the bottom of the screen.
pub struct Toast {
    pub msg: SharedString,
}

impl Render for Toast {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.global::<Palette>().clone();
        div().size_full().flex().items_center().justify_center().font_family(crate::theme::ui_font()).child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(36.))
                .px(px(16.))
                .rounded(px(18.))
                .bg(p.toast_bg)
                .text_color(p.toast_fg)
                .text_size(px(12.))
                .child(icon("icons/info.svg", 14., p.star))
                .child(self.msg.clone()),
        )
    }
}
