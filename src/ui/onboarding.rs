use std::time::Duration;

use gpui::prelude::*;
use gpui::*;

use crate::app;
use crate::hotkey;
use crate::platform;
use crate::theme::Palette;
use crate::tr;
use crate::ui::widgets::*;

pub struct Onboarding {
    trusted: bool,
    _poll: Task<()>,
}

impl Onboarding {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let trusted = !platform::needs_accessibility() || platform::accessibility_trusted(false);
        // Poll the permission once a second so the step ticks itself when granted.
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let ok = !platform::needs_accessibility() || platform::accessibility_trusted(false);
                if this
                    .update(cx, |this, cx| {
                        if this.trusted != ok {
                            this.trusted = ok;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        Self { trusted, _poll: poll }
    }

    fn step(p: &Palette, n: &str, state: u8, title: &str, sub: &str, right: AnyElement) -> Div {
        // state: 0 todo, 1 current, 2 done
        let (badge_bg, badge_fg) = match state {
            2 => (p.success, gpui::white()),
            1 => (p.accent, gpui::white()),
            _ => (p.bg_subtle, p.text2),
        };
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .p(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(if state == 1 { p.accent } else { p.border })
            .bg(p.bg_elev)
            .child(
                div()
                    .size(px(22.))
                    .rounded(px(11.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(badge_bg)
                    .text_color(badge_fg)
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if state == 2 { "✓".to_string() } else { n.to_string() }),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title.to_string()))
                    .child(div().text_size(px(12.)).text_color(p.text3).child(sub.to_string())),
            )
            .child(right)
    }
}

impl Render for Onboarding {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.global::<Palette>().clone();
        let s = app::settings(cx);
        let keys = format!(
            "{} {} · {} {}",
            hotkey::display_parts(&s.hotkey_history).join(""),
            tr!("打开历史", "history"),
            hotkey::display_parts(&s.hotkey_favorites).join(""),
            tr!("打开收藏", "favorites")
        );
        let mac = platform::needs_accessibility();
        let mut steps = div().flex().flex_col().gap(px(8.)).w_full().mt(px(10.));
        steps = steps.child(Self::step(
            &p,
            "1",
            2,
            tr!("快捷键", "Shortcuts"),
            &keys,
            button(&p, "ob-keys", BtnKind::Ghost, true, None, tr!("修改", "Change"))
                .on_click(|_, _, cx| app::open_settings(cx))
                .into_any_element(),
        ));
        if mac {
            let right = if self.trusted {
                div().text_size(px(12.)).text_color(p.success).child(tr!("已授权", "Granted")).into_any_element()
            } else {
                button(&p, "ob-ax", BtnKind::Primary, true, None, tr!("打开系统设置", "Open System Settings"))
                    .on_click(|_, _, _| {
                        platform::accessibility_trusted(true);
                        platform::open_accessibility_settings();
                    })
                    .into_any_element()
            };
            steps = steps.child(Self::step(
                &p,
                "2",
                if self.trusted { 2 } else { 1 },
                tr!("允许辅助功能", "Allow Accessibility"),
                tr!("用于把内容直接粘贴到当前应用；未授权时只复制", "Lets clipx paste into the current app; otherwise it only copies"),
                right,
            ));
        }
        let launch = s.launch_at_login;
        steps = steps.child(Self::step(
            &p,
            if mac { "3" } else { "2" },
            if launch { 2 } else { 0 },
            tr!("开机自启", "Launch at login"),
            tr!("登录后自动在后台运行", "Run quietly in the background after login"),
            toggle(&p, "ob-launch", launch)
                .on_click(|_, _, cx| app::update_settings(cx, |s| s.launch_at_login = !s.launch_at_login))
                .into_any_element(),
        ));
        div()
            .size_full()
            .bg(p.bg)
            .text_color(p.text)
            .font_family(crate::theme::ui_font())
            .flex()
            .flex_col()
            .items_center()
            .pt(px(48.))
            .px(px(32.))
            .gap(px(10.))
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
            .child(div().mt(px(6.)).text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(tr!("几步完成设置", "A few quick steps")))
            .child(
                div()
                    .max_w(px(400.))
                    .text_size(px(13.))
                    .text_color(p.text2)
                    .text_center()
                    .child(tr!(
                        "clipx 在后台记录你复制的内容，按快捷键随时找回并直接粘贴。所有数据只保存在本机。",
                        "clipx remembers what you copy. Press a shortcut to find it again and paste. Everything stays on this computer."
                    )),
            )
            .child(steps)
            .child(
                div()
                    .flex()
                    .w_full()
                    .mt(px(10.))
                    .child(button(&p, "ob-later", BtnKind::Ghost, false, None, tr!("稍后", "Later")).on_click(|_, window, cx| {
                        app::update_settings(cx, |s| s.onboarded = true);
                        window.remove_window();
                    }))
                    .child(div().flex_1())
                    .child(button(&p, "ob-done", BtnKind::Primary, false, None, tr!("完成", "Done")).on_click(|_, window, cx| {
                        app::update_settings(cx, |s| s.onboarded = true);
                        window.remove_window();
                        app::open_panel(crate::ui::panel::Tab::History, cx);
                    })),
            )
    }
}
