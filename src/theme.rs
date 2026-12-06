//! Design tokens from `design/base.css`, mapped 1:1 into GPUI colors.

use gpui::{App, Global, Hsla, Rgba, WindowAppearance};

use crate::settings::ThemeMode;

fn hex(v: u32) -> Hsla {
    Rgba {
        r: ((v >> 16) & 0xff) as f32 / 255.0,
        g: ((v >> 8) & 0xff) as f32 / 255.0,
        b: (v & 0xff) as f32 / 255.0,
        a: 1.0,
    }
    .into()
}

fn hexa(v: u32, a: f32) -> Hsla {
    let mut c = hex(v);
    c.a = a;
    c
}

pub const ACCENTS: [(u32, u32); 5] = [
    (0x4C5FF5, 0x6B7CFF),
    (0x0E9F8E, 0x3FCDB9),
    (0xE8780C, 0xFFA04D),
    (0xD63E7A, 0xFF77AC),
    (0x6B7280, 0xA0A6B1),
];

#[derive(Clone, Copy)]
pub struct TypeColor {
    pub fg: Hsla,
    pub bg: Hsla,
}

#[derive(Clone)]
pub struct Palette {
    pub dark: bool,
    pub glass: bool,
    pub bg: Hsla,
    pub bg_glass: Hsla,
    pub bg_elev: Hsla,
    pub bg_elev_glass: Hsla,
    pub bg_subtle: Hsla,
    pub bg_hover: Hsla,
    pub bg_selected: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub text: Hsla,
    pub text2: Hsla,
    pub text3: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_fg: Hsla,
    pub accent_soft: Hsla,
    pub star: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub success: Hsla,
    pub overlay: Hsla,
    pub toast_bg: Hsla,
    pub toast_fg: Hsla,
    pub mark: Hsla,
    pub t_text: TypeColor,
    pub t_link: TypeColor,
    pub t_image: TypeColor,
    pub t_file: TypeColor,
    pub t_rich: TypeColor,
    pub t_code: TypeColor,
}

impl Global for Palette {}

impl Palette {
    pub fn new(dark: bool, accent_ix: usize, glass: bool) -> Self {
        let (al, ad) = ACCENTS[accent_ix.min(ACCENTS.len() - 1)];
        let accent = hex(if dark { ad } else { al });
        let mut accent_hover = accent;
        accent_hover.l = (accent_hover.l + if dark { 0.05 } else { -0.05 }).clamp(0.0, 1.0);
        let mut accent_soft = accent;
        accent_soft.a = if dark { 0.28 } else { 0.13 };
        if dark {
            Self {
                dark,
                glass,
                bg: hex(0x1C1D21),
                bg_glass: hexa(0x1C1D21, 0.72),
                bg_elev: hex(0x24252A),
                bg_elev_glass: hexa(0x24252A, 0.55),
                bg_subtle: hexa(0xFFFFFF, 0.07),
                bg_hover: hexa(0xFFFFFF, 0.08),
                bg_selected: accent_soft,
                border: hexa(0xFFFFFF, 0.09),
                border_strong: hexa(0xFFFFFF, 0.16),
                text: hex(0xECEDF0),
                text2: hex(0xA6AAB5),
                text3: hex(0x6F7480),
                accent,
                accent_hover,
                accent_fg: hex(0xFFFFFF),
                accent_soft,
                star: hex(0xF5B83D),
                danger: hex(0xF2555A),
                danger_soft: hexa(0xF2555A, 0.16),
                success: hex(0x3CC287),
                overlay: hexa(0x000000, 0.45),
                toast_bg: hex(0xECEDF0),
                toast_fg: hex(0x1B1D22),
                mark: hexa(0xF5B83D, 0.35),
                t_text: TypeColor { fg: hex(0xA0A6B1), bg: hex(0x2F3137) },
                t_link: TypeColor { fg: hex(0x6AA5FF), bg: hex(0x1F2E48) },
                t_image: TypeColor { fg: hex(0xB095FF), bg: hex(0x2E2645) },
                t_file: TypeColor { fg: hex(0x3FCDB9), bg: hex(0x183A36) },
                t_rich: TypeColor { fg: hex(0xFFA04D), bg: hex(0x3D2A18) },
                t_code: TypeColor { fg: hex(0xFF77AC), bg: hex(0x3D1E2B) },
            }
        } else {
            Self {
                dark,
                glass,
                bg: hex(0xFBFBFC),
                bg_glass: hexa(0xFBFBFC, 0.72),
                bg_elev: hex(0xFFFFFF),
                bg_elev_glass: hexa(0xFFFFFF, 0.55),
                bg_subtle: hexa(0x000000, 0.05),
                bg_hover: hexa(0x000000, 0.055),
                bg_selected: accent_soft,
                border: hexa(0x000000, 0.09),
                border_strong: hexa(0x000000, 0.17),
                text: hex(0x1B1D22),
                text2: hex(0x5C6170),
                text3: hex(0x9298A4),
                accent,
                accent_hover,
                accent_fg: hex(0xFFFFFF),
                accent_soft,
                star: hex(0xF2A516),
                danger: hex(0xE5484D),
                danger_soft: hexa(0xE5484D, 0.10),
                success: hex(0x2BA471),
                overlay: hexa(0x14161C, 0.28),
                toast_bg: hex(0x1B1D22),
                toast_fg: hex(0xFFFFFF),
                mark: hexa(0xF2A516, 0.35),
                t_text: TypeColor { fg: hex(0x6B7280), bg: hex(0xEEF0F3) },
                t_link: TypeColor { fg: hex(0x2F7BF5), bg: hex(0xE5EFFF) },
                t_image: TypeColor { fg: hex(0x8B5CF6), bg: hex(0xF0EAFF) },
                t_file: TypeColor { fg: hex(0x0E9F8E), bg: hex(0xE0F5F2) },
                t_rich: TypeColor { fg: hex(0xE8780C), bg: hex(0xFDEEDD) },
                t_code: TypeColor { fg: hex(0xD63E7A), bg: hex(0xFCE7EF) },
            }
        }
    }

    /// Window background: translucent when the platform blurs behind us.
    pub fn window_bg(&self) -> Hsla {
        if self.glass { self.bg_glass } else { self.bg }
    }

    pub fn pane_bg(&self) -> Hsla {
        if self.glass { self.bg_elev_glass } else { self.bg_elev }
    }

    pub fn group_color(&self, ix: i64) -> Hsla {
        const C: [u32; 6] = [0x6B7CFF, 0x3CC287, 0xF5B83D, 0xF2555A, 0x9B6BFF, 0x2FA8D8];
        hex(C[(ix.max(0) as usize) % C.len()])
    }
}

pub const GROUP_COLORS: usize = 6;

pub fn is_dark(mode: ThemeMode, appearance: WindowAppearance) -> bool {
    match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark),
    }
}

/// Rebuild the palette from settings + OS appearance and sync gpui-component's
/// theme so the text inputs share our colors.
pub fn apply(cx: &mut App, mode: ThemeMode, accent: usize, blur: bool) {
    let dark = is_dark(mode, cx.window_appearance());
    let p = Palette::new(dark, accent, blur);
    {
        use gpui_component::{Theme, ThemeMode as CMode};
        Theme::change(if dark { CMode::Dark } else { CMode::Light }, None, cx);
        let t = Theme::global_mut(cx);
        t.font_size = gpui::px(13.);
        t.radius = gpui::px(6.);
        t.radius_lg = gpui::px(10.);
        t.font_family = ui_font().into();
        t.mono_font_family = mono_font().into();
        let c = &mut t.colors;
        c.background = p.bg_elev;
        c.foreground = p.text;
        c.border = p.border_strong;
        c.input = p.border_strong;
        c.ring = p.accent;
        c.caret = p.accent;
        c.selection = p.accent_soft;
        c.muted = p.bg_subtle;
        c.muted_foreground = p.text3;
        c.primary = p.accent;
        c.primary_foreground = p.accent_fg;
        c.accent = p.bg_hover;
        c.accent_foreground = p.text;
        c.popover = p.bg_elev;
        c.popover_foreground = p.text;
        c.scrollbar = gpui::transparent_black();
        c.scrollbar_thumb = p.border_strong;
        c.scrollbar_thumb_hover = p.text3;
    }
    cx.set_global(p);
}

pub fn ui_font() -> &'static str {
    ".SystemUIFont"
}

pub fn mono_font() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Menlo"
    }
    #[cfg(not(target_os = "macos"))]
    {
        "Consolas"
    }
}
