//! Design B (Flat Industrial) tokens. Values are copied from the mockup block
//! `html[data-skin="flat"]` in `projects/fortune-mockup/golfdisk/golfdisk-mockup.html`.
//! Do not tune colors here by eye: change the mockup first, then this file (design test compares them).

use eframe::egui;
use egui::{Color32, CornerRadius, Stroke};
use golfdisk_core::settings::Theme;

/// One full set of colors (RGB, as written in the mockup).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub page: [u8; 3],
    pub panel: [u8; 3],
    /// Not in the mockup flat block; from design.md 1.1 (table header / selected row).
    pub raised: [u8; 3],
    pub line: [u8; 3],
    pub ink: [u8; 3],
    pub dim: [u8; 3],
    pub mute: [u8; 3],
    pub accent: [u8; 3],
    pub ok: [u8; 3],
    pub warn: [u8; 3],
    pub bad: [u8; 3],
    /// Text on a solid accent/bad fill. Light = white (mockup). Dark = the page color: Q10 (CEO, 11 Dec 2026)
    /// replaced the mockup's white, which is only ~2:1 on the light-blue accent.
    pub on_solid: [u8; 3],
    /// Alpha of the `*-sk` tint (accent/ok/warn/bad over the panel), 0..=255. Mockup: .10 light, .12 dark.
    pub tint_alpha: u8,
}

pub const LIGHT: Palette = Palette {
    page: [245, 247, 250],
    panel: [255, 255, 255],
    raised: [248, 250, 252],
    line: [226, 232, 240],
    ink: [0, 0, 0],
    dim: [15, 23, 42],
    mute: [71, 85, 105],
    accent: [3, 105, 161],
    ok: [21, 128, 61],
    warn: [180, 83, 9],
    bad: [190, 18, 60],
    on_solid: [255, 255, 255],
    tint_alpha: 26,
};

pub const DARK: Palette = Palette {
    page: [11, 15, 22],
    panel: [18, 24, 33],
    raised: [23, 31, 43],
    line: [35, 45, 59],
    ink: [255, 255, 255],
    dim: [241, 245, 249],
    mute: [154, 169, 189],
    accent: [56, 189, 248],
    ok: [52, 211, 153],
    warn: [251, 191, 36],
    bad: [248, 113, 113],
    on_solid: [11, 15, 22],
    tint_alpha: 31,
};

/// Chart colors in slice order (`PAL` in the mockup).
pub const CHART: [[u8; 3]; 7] = [
    [0x02, 0x84, 0xc7],
    [0x06, 0xb6, 0xd4],
    [0x16, 0xa3, 0x4a],
    [0xd9, 0x77, 0x06],
    [0xe1, 0x1d, 0x48],
    [0x7c, 0x3a, 0xed],
    [0x64, 0x74, 0x8b],
];

/// Corner radius: cards 6 px, buttons/inputs 4 px (`--radius` / `--radius-s`).
pub const RADIUS_CARD: u8 = 6;
pub const RADIUS_CTRL: u8 = 4;
/// Status stripe on the card's left edge.
pub const STRIPE_W: f32 = 3.0;

pub fn palette(theme: Theme) -> &'static Palette {
    match theme {
        Theme::Light => &LIGHT,
        Theme::Dark => &DARK,
    }
}

fn c(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

impl Palette {
    pub fn page_c(&self) -> Color32 {
        c(self.page)
    }
    pub fn panel_c(&self) -> Color32 {
        c(self.panel)
    }
    pub fn raised_c(&self) -> Color32 {
        c(self.raised)
    }
    pub fn line_c(&self) -> Color32 {
        c(self.line)
    }
    pub fn ink_c(&self) -> Color32 {
        c(self.ink)
    }
    pub fn dim_c(&self) -> Color32 {
        c(self.dim)
    }
    pub fn mute_c(&self) -> Color32 {
        c(self.mute)
    }
    pub fn accent_c(&self) -> Color32 {
        c(self.accent)
    }
    pub fn ok_c(&self) -> Color32 {
        c(self.ok)
    }
    pub fn warn_c(&self) -> Color32 {
        c(self.warn)
    }
    pub fn bad_c(&self) -> Color32 {
        c(self.bad)
    }
    /// Translucent tint of `rgb` (the mockup's `--accent-sk`, `--good-sk` ...), pre-blended over the panel.
    pub fn tint(&self, rgb: [u8; 3]) -> Color32 {
        let a = self.tint_alpha as u32;
        let mix = |f: u8, b: u8| ((f as u32 * a + b as u32 * (255 - a)) / 255) as u8;
        Color32::from_rgb(
            mix(rgb[0], self.panel[0]),
            mix(rgb[1], self.panel[1]),
            mix(rgb[2], self.panel[2]),
        )
    }
    pub fn accent_sk(&self) -> Color32 {
        self.tint(self.accent)
    }
    /// Text on a solid accent or bad fill (buttons, selected segment).
    pub fn on_accent(&self) -> Color32 {
        c(self.on_solid)
    }
    pub fn chart(i: usize) -> Color32 {
        c(CHART[i % CHART.len()])
    }
}

/// Apply the palette to egui's visuals. Call whenever the theme changes.
pub fn apply(ctx: &egui::Context, theme: Theme) {
    let p = palette(theme);
    let mut v = match theme {
        Theme::Light => egui::Visuals::light(),
        Theme::Dark => egui::Visuals::dark(),
    };
    let r = CornerRadius::same(RADIUS_CTRL);
    v.panel_fill = p.page_c();
    v.window_fill = p.panel_c();
    v.window_stroke = Stroke::new(1.0, p.line_c());
    v.window_corner_radius = CornerRadius::same(RADIUS_CARD);
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    v.menu_corner_radius = r;
    v.extreme_bg_color = p.panel_c();
    v.faint_bg_color = p.raised_c();
    v.hyperlink_color = p.accent_c();
    v.warn_fg_color = p.warn_c();
    v.error_fg_color = p.bad_c();
    v.override_text_color = Some(p.ink_c());
    v.selection.bg_fill = p.accent_sk();
    v.selection.stroke = Stroke::new(1.0, p.accent_c());

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel_c();
    w.noninteractive.weak_bg_fill = p.panel_c();
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.line_c());
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.ink_c());
    w.noninteractive.corner_radius = r;

    w.inactive.bg_fill = p.panel_c();
    w.inactive.weak_bg_fill = p.panel_c();
    w.inactive.bg_stroke = Stroke::new(1.0, p.line_c());
    w.inactive.fg_stroke = Stroke::new(1.0, p.dim_c());
    w.inactive.corner_radius = r;

    w.hovered.bg_fill = p.panel_c();
    w.hovered.weak_bg_fill = p.panel_c();
    w.hovered.bg_stroke = Stroke::new(1.0, p.accent_c());
    w.hovered.fg_stroke = Stroke::new(1.0, p.ink_c());
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = p.accent_sk();
    w.active.weak_bg_fill = p.accent_sk();
    w.active.bg_stroke = Stroke::new(1.0, p.accent_c());
    w.active.fg_stroke = Stroke::new(1.0, p.ink_c());
    w.active.corner_radius = r;
    w.active.expansion = 0.0;

    w.open = w.active;
    w.open.corner_radius = r;

    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size.y = 28.0;
    });
}
