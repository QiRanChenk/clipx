//! Small stateless building blocks styled after `design/style.html`.

use gpui::prelude::*;
use gpui::*;

use crate::model::Kind;
use crate::theme::Palette;

pub fn icon(path: &'static str, size: f32, color: Hsla) -> Svg {
    svg().path(path).size(px(size)).flex_none().text_color(color)
}

pub fn kbd(p: &Palette, label: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .min_w(px(18.))
        .h(px(18.))
        .px(px(5.))
        .rounded(px(4.))
        .bg(p.bg_subtle)
        .border_1()
        .border_color(p.border)
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text2)
        .child(label.into())
}

/// Keyboard hint pair used in the footer: `[key] label`.
pub fn hint(p: &Palette, key: impl Into<SharedString>, label: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(kbd(p, key))
        .child(div().text_size(px(11.)).text_color(p.text3).child(label.into()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerGhost,
}

pub fn button(
    p: &Palette,
    id: impl Into<ElementId>,
    kind: BtnKind,
    small: bool,
    icon_path: Option<&'static str>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    let (bg, fg, border, hover) = match kind {
        BtnKind::Primary => (p.accent, p.accent_fg, None, p.accent_hover),
        BtnKind::Secondary => (p.pane_bg(), p.text, Some(p.border_strong), p.bg_hover),
        BtnKind::Ghost => (transparent_black(), p.text2, None, p.bg_hover),
        BtnKind::Danger => (p.danger, gpui::white(), None, p.danger),
        BtnKind::DangerGhost => (transparent_black(), p.danger, None, p.danger_soft),
    };
    let mut d = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .h(px(if small { 24. } else { 28. }))
        .px(px(if small { 8. } else { 12. }))
        .rounded(px(6.))
        .bg(bg)
        .text_color(fg)
        .text_size(px(if small { 12. } else { 13. }))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(hover));
    if let Some(b) = border {
        d = d.border_1().border_color(b);
    }
    if let Some(ic) = icon_path {
        d = d.child(icon(ic, 14., fg));
    }
    d.child(label.into())
}

pub fn icon_button(p: &Palette, id: impl Into<ElementId>, path: &'static str, color: Option<Hsla>) -> Stateful<Div> {
    let c = color.unwrap_or(p.text2);
    let hover = p.bg_hover;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(icon(path, 16., c))
}

pub fn chip(p: &Palette, id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    let hover = p.bg_hover;
    let mut d = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .h(px(24.))
        .px(px(9.))
        .rounded(px(12.))
        .text_size(px(12.))
        .cursor_pointer();
    if on {
        d = d.bg(p.accent_soft).text_color(p.accent).font_weight(FontWeight::MEDIUM);
    } else {
        d = d.border_1().border_color(p.border).text_color(p.text2).hover(move |s| s.bg(hover));
    }
    d
}

pub fn tag(p: &Palette, label: impl Into<SharedString>, accent: bool, small: bool) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(if small { 15. } else { 18. }))
        .px(px(if small { 5. } else { 6. }))
        .rounded(px(4.))
        .text_size(px(if small { 10. } else { 11. }))
        .font_weight(FontWeight::MEDIUM)
        .bg(if accent { p.accent_soft } else { p.bg_subtle })
        .text_color(if accent { p.accent } else { p.text2 })
        .child(label.into())
}

pub fn toggle(p: &Palette, id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .w(px(30.))
        .h(px(18.))
        .rounded(px(9.))
        .bg(if on { p.accent } else { p.border_strong })
        .cursor_pointer()
        .relative()
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(px(if on { 14. } else { 2. }))
                .size(px(14.))
                .rounded(px(7.))
                .bg(gpui::white())
                .shadow_sm(),
        )
}

pub fn checkbox(p: &Palette, on: bool) -> Div {
    let d = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.))
        .rounded(px(4.));
    if on {
        d.bg(p.accent).child(icon("icons/check.svg", 12., p.accent_fg))
    } else {
        d.border_1().border_color(p.border_strong)
    }
}

/// Segmented control. Returns the container; each segment gets its own id.
pub fn segmented<F>(p: &Palette, id: &'static str, items: &[&str], on: usize, small: bool, on_pick: F) -> Div
where
    F: Fn(usize, &mut Window, &mut App) + Clone + 'static,
{
    let mut d = div().flex().flex_none().p(px(2.)).gap(px(2.)).rounded(px(8.)).bg(p.bg_subtle);
    for (i, label) in items.iter().enumerate() {
        let f = on_pick.clone();
        let active = i == on;
        let mut seg = div()
            .id((id, i))
            .flex()
            .items_center()
            .h(px(if small { 22. } else { 24. }))
            .px(px(10.))
            .rounded(px(6.))
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .text_color(if active { p.text } else { p.text2 })
            .on_click(move |_, w, cx| f(i, w, cx))
            .child(label.to_string());
        if active {
            seg = seg.bg(if p.dark { p.bg_hover } else { p.bg_elev }).shadow_sm();
        }
        d = d.child(seg);
    }
    d
}

pub fn type_color(p: &Palette, kind: Kind) -> crate::theme::TypeColor {
    match kind {
        Kind::Text => p.t_text,
        Kind::Link => p.t_link,
        Kind::Code => p.t_code,
        Kind::Rich => p.t_rich,
        Kind::Image => p.t_image,
        Kind::Files => p.t_file,
    }
}

/// 28px app icon with a small type badge, or a type tile when the icon is unknown.
pub fn app_tile(p: &Palette, icon_path: Option<std::path::PathBuf>, kind: Kind, show_icon: bool) -> Div {
    let tc = type_color(p, kind);
    let base = div().relative().flex_none().size(px(28.));
    match icon_path.filter(|_| show_icon) {
        Some(path) => base
            .child(img(path).size(px(28.)).rounded(px(6.)))
            .child(
                div()
                    .absolute()
                    .right(px(-4.))
                    .bottom(px(-4.))
                    .size(px(15.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.bg)
                    .bg(tc.fg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(kind.icon(), 9., gpui::white())),
            ),
        None => base
            .rounded(px(6.))
            .bg(tc.bg)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(kind.icon(), 16., tc.fg)),
    }
}

pub fn small_app_icon(icon_path: Option<std::path::PathBuf>) -> AnyElement {
    match icon_path {
        Some(p) => img(p).size(px(14.)).rounded(px(3.)).flex_none().into_any_element(),
        None => div().size(px(0.)).into_any_element(),
    }
}

pub fn separator(p: &Palette) -> Div {
    div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(p.border)
}

pub fn menu_container(p: &Palette, width: f32) -> Div {
    div()
        .w(px(width))
        .p(px(4.))
        .rounded(px(8.))
        .bg(p.bg_elev)
        .border_1()
        .border_color(p.border)
        .shadow_lg()
        .flex()
        .flex_col()
}

pub fn menu_item(
    p: &Palette,
    id: impl Into<ElementId>,
    icon_path: Option<&'static str>,
    label: impl Into<SharedString>,
    shortcut: Option<SharedString>,
    danger: bool,
) -> Stateful<Div> {
    let fg = if danger { p.danger } else { p.text };
    let ic = if danger { p.danger } else { p.text2 };
    let hover_bg = p.accent;
    let hover_fg = p.accent_fg;
    let mut d = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(28.))
        .px(px(8.))
        .rounded(px(4.))
        .text_size(px(13.))
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg));
    if let Some(i) = icon_path {
        d = d.child(icon(i, 14., ic));
    }
    d = d.child(div().flex_1().child(label.into()));
    if let Some(sc) = shortcut {
        d = d.child(div().text_size(px(11.)).text_color(p.text3).child(sc));
    }
    d
}

pub fn mod_key() -> &'static str {
    if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" }
}

pub fn shortcut(s: &str) -> SharedString {
    if cfg!(target_os = "macos") {
        s.to_string().into()
    } else {
        s.replace('⌘', "Ctrl+").replace('⇧', "Shift+").replace('⌥', "Alt+").replace('⌫', "Del").replace('↵', "Enter").into()
    }
}
