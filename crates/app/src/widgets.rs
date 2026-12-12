//! Small flat widgets shared by every page (design B: no shadow, 1 px line, 4/6 px corners).

use crate::fonts;
use crate::icons::{self, Icon};
use crate::theme::{self, Palette};
use eframe::egui;
use egui::{
    vec2, Align2, Color32, CornerRadius, Frame, Margin, Response, RichText, Sense, Stroke,
    StrokeKind, Ui,
};

pub fn text(s: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(s).font(fonts::semibold(size)).color(color)
}

/// Normal button (`.btn`): panel fill, 1 px line, hover = accent border.
pub fn button(ui: &mut Ui, p: &Palette, label: &str) -> Response {
    let b = egui::Button::new(text(label, 13.5, p.dim_c()))
        .fill(p.panel_c())
        .stroke(Stroke::new(1.0, p.line_c()))
        .corner_radius(CornerRadius::same(theme::RADIUS_CTRL));
    ui.add(b)
}

/// Primary button (`.btn.primary`): solid accent, white text.
pub fn primary_button(ui: &mut Ui, p: &Palette, label: &str) -> Response {
    let b = egui::Button::new(text(label, 13.5, p.on_accent()))
        .fill(p.accent_c())
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(theme::RADIUS_CTRL));
    ui.add(b)
}

/// Segmented control (`.seg`). Returns the index that was clicked, if any.
pub fn segmented(ui: &mut Ui, p: &Palette, labels: &[&str], selected: usize) -> Option<usize> {
    let mut clicked = None;
    let font = fonts::semibold(12.5);
    let pad = vec2(10.0, 5.0);
    let h = 28.0;
    let galleys: Vec<_> = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap((*l).to_owned(), font.clone(), p.mute_c())
        })
        .collect();
    let total_w: f32 = galleys.iter().map(|g| g.size().x + pad.x * 2.0).sum();
    let (rect, _) = ui.allocate_exact_size(vec2(total_w, h), Sense::hover());
    let radius = CornerRadius::same(theme::RADIUS_CTRL);
    ui.painter().rect_filled(rect, radius, p.panel_c());
    let mut x = rect.left();
    for (i, g) in galleys.iter().enumerate() {
        let w = g.size().x + pad.x * 2.0;
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(w, h));
        let resp = ui.interact(
            r,
            ui.scope_id()
                .with(("seg", i, rect.min.x as i32, rect.min.y as i32)),
            Sense::click(),
        );
        let on = i == selected;
        if on {
            let rr = if i == 0 {
                CornerRadius {
                    nw: radius.nw,
                    sw: radius.sw,
                    ne: 0,
                    se: 0,
                }
            } else if i == labels.len() - 1 {
                CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: radius.ne,
                    se: radius.se,
                }
            } else {
                CornerRadius::ZERO
            };
            ui.painter().rect_filled(r, rr, p.accent_c());
        }
        let col = if on {
            p.on_accent()
        } else if resp.hovered() {
            p.ink_c()
        } else {
            p.mute_c()
        };
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            labels[i],
            font.clone(),
            col,
        );
        if resp.clicked() {
            clicked = Some(i);
        }
        x += w;
    }
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, p.line_c()),
        StrokeKind::Inside,
    );
    clicked
}

/// Card (`.card`): panel fill, 1 px line, 6 px corners, no shadow.
pub fn card(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.panel_c())
        .stroke(Stroke::new(1.0, p.line_c()))
        .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
        .inner_margin(Margin::same(16))
}

/// Draw the 3 px status stripe on the left edge of a card rect (`st-ok/warn/bad`).
pub fn stripe(ui: &Ui, rect: egui::Rect, color: Color32) {
    let r = egui::Rect::from_min_size(rect.min, vec2(theme::STRIPE_W, rect.height()));
    ui.painter().rect_filled(
        r,
        CornerRadius {
            nw: theme::RADIUS_CARD,
            sw: theme::RADIUS_CARD,
            ne: 0,
            se: 0,
        },
        color,
    );
}

/// Button with a drawn icon and an optional label (`.btn`). `label` empty = square icon button.
pub fn icon_button(ui: &mut Ui, p: &Palette, icon: Icon, label: &str) -> Response {
    icon_button_tint(ui, p, icon, label, p.dim_c())
}

/// Same as `icon_button` with its own icon and text color (`.btn.danger` uses the bad color).
pub fn icon_button_tint(
    ui: &mut Ui,
    p: &Palette,
    icon: Icon,
    label: &str,
    color: Color32,
) -> Response {
    let font = fonts::semibold(13.5);
    let galley =
        (!label.is_empty()).then(|| ui.painter().layout_no_wrap(label.to_owned(), font, color));
    let text_w = galley.as_ref().map_or(0.0, |g| g.size().x + 8.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(16.0 + text_w + 24.0, 30.0), Sense::click());
    let radius = CornerRadius::same(theme::RADIUS_CTRL);
    ui.painter().rect_filled(rect, radius, p.panel_c());
    let edge = if resp.hovered() {
        p.accent_c()
    } else {
        p.line_c()
    };
    ui.painter()
        .rect_stroke(rect, radius, Stroke::new(1.0, edge), StrokeKind::Inside);
    let ix = rect.left() + 12.0 + 8.0;
    icons::paint(ui.painter(), egui::pos2(ix, rect.center().y), color, icon);
    if let Some(g) = galley {
        ui.painter().galley(
            egui::pos2(ix + 8.0 + 8.0, rect.center().y - g.size().y / 2.0),
            g,
            color,
        );
    }
    resp
}

/// Page header: title + subtitle on the left, `acts` right-aligned (`.ph`).
pub fn page_header(ui: &mut Ui, p: &Palette, title: &str, sub: &str, acts: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                RichText::new(title)
                    .font(fonts::bold(21.0))
                    .color(p.ink_c()),
            );
            if !sub.is_empty() {
                ui.label(
                    RichText::new(sub)
                        .font(fonts::semibold(13.0))
                        .color(p.mute_c()),
                );
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), acts);
    });
    ui.add_space(14.0);
}

/// KPI card (`.kpi`): small uppercase label over a 24 px number, optional status stripe.
pub fn kpi(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    label: &str,
    value: &str,
    color: Option<Color32>,
    stripe_c: Option<Color32>,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 72.0), Sense::hover());
    let radius = CornerRadius::same(theme::RADIUS_CARD);
    ui.painter().rect_filled(rect, radius, p.panel_c());
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, p.line_c()),
        StrokeKind::Inside,
    );
    if let Some(c) = stripe_c {
        stripe(ui, rect, c);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 16.0, rect.top() + 14.0),
        Align2::LEFT_CENTER,
        label.to_uppercase(),
        fonts::bold(10.5),
        p.mute_c(),
    );
    ui.painter().text(
        egui::pos2(rect.left() + 16.0, rect.top() + 43.0),
        Align2::LEFT_CENTER,
        value,
        fonts::bold(24.0),
        color.unwrap_or_else(|| p.ink_c()),
    );
}

/// Horizontal meter (`.meter`): 9 px track, 4 px corners, fill color by state.
pub fn meter(ui: &mut Ui, p: &Palette, rect: egui::Rect, frac: f32, fill: Color32) {
    let radius = CornerRadius::same(theme::RADIUS_CTRL);
    ui.painter().rect_filled(rect, radius, p.line_c());
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { 2.0 } else { 0.0 });
    if w > 0.0 {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, vec2(w, rect.height())),
            radius,
            fill,
        );
    }
}

/// Ring chart with centered text; slices are `(value, color)` drawn clockwise from 12 o'clock.
pub fn donut(
    ui: &mut Ui,
    p: &Palette,
    size: f32,
    parts: &[(f64, Color32)],
    big: &str,
    small: &str,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let c = rect.center();
    let r = size / 2.0 - 14.0;
    let sum: f64 = parts.iter().map(|x| x.0).sum();
    if sum > 0.0 {
        let mut start = -std::f32::consts::FRAC_PI_2;
        for (v, col) in parts {
            let sweep = (*v / sum) as f32 * std::f32::consts::TAU;
            if sweep <= 0.0 {
                continue;
            }
            let n = ((sweep / std::f32::consts::TAU) * 120.0).ceil().max(2.0) as usize;
            let pts: Vec<egui::Pos2> = (0..=n)
                .map(|i| {
                    let a = start + sweep * i as f32 / n as f32;
                    c + vec2(a.cos(), a.sin()) * r
                })
                .collect();
            ui.painter()
                .add(egui::Shape::line(pts, Stroke::new(22.0, *col)));
            start += sweep;
        }
    } else {
        ui.painter()
            .circle_stroke(c, r, Stroke::new(22.0, p.line_c()));
    }
    ui.painter().text(
        egui::pos2(c.x, c.y - size * 0.02),
        Align2::CENTER_CENTER,
        big,
        fonts::bold(18.0),
        p.ink_c(),
    );
    ui.painter().text(
        egui::pos2(c.x, c.y + size * 0.10),
        Align2::CENTER_CENTER,
        small,
        fonts::semibold(12.0),
        p.mute_c(),
    );
}

/// Legend row: 10 px swatch, label, bold value at right (`.legend div`).
pub fn legend_row(ui: &mut Ui, p: &Palette, color: Color32, label: &str, value: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(3), color);
        ui.label(
            RichText::new(label)
                .font(fonts::semibold(12.5))
                .color(p.dim_c()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .font(fonts::bold(12.5))
                    .color(p.ink_c()),
            );
        });
    });
}

/// Key/value row (`.kv`): muted key left, semibold value right.
pub fn kv_row(ui: &mut Ui, p: &Palette, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(key)
                .font(fonts::semibold(13.0))
                .color(p.mute_c()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .font(fonts::semibold(13.0))
                    .color(p.ink_c()),
            );
        });
    });
}

/// Destructive-state primary button (used for "Stop"): solid bad color, white text.
pub fn danger_button(ui: &mut Ui, p: &Palette, label: &str) -> Response {
    let b = egui::Button::new(text(label, 13.5, p.on_accent()))
        .fill(p.bad_c())
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(theme::RADIUS_CTRL));
    ui.add(b)
}
