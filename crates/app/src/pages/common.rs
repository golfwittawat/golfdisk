//! Pieces shared by the table pages (folders, search, types, dups).

use crate::fonts;
use crate::theme::Palette;
use eframe::egui;
use egui::{pos2, vec2, Align, Align2, Color32, Layout, Pos2, Rect, RichText, Sense, Stroke};

pub const ROW_H: f32 = 30.0;

/// 1 px line on the top edge of a cell (`td { border-top }`).
pub fn hairline(ui: &egui::Ui, p: &Palette) {
    let r = ui.max_rect();
    ui.painter().hline(
        r.x_range().expand(12.0),
        r.top(),
        Stroke::new(1.0, p.line_c()),
    );
}

/// Sortable column header (uppercase, 10.5 px). Returns true when clicked.
pub fn header_label(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    active: bool,
    asc: bool,
    right: bool,
) -> bool {
    let arrow = if !active {
        ""
    } else if asc {
        " ▲"
    } else {
        " ▼"
    };
    let color = if active { p.ink_c() } else { p.mute_c() };
    let layout = if right {
        Layout::right_to_left(Align::Center)
    } else {
        Layout::left_to_right(Align::Center)
    };
    ui.with_layout(layout, |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(format!("{}{}", label.to_uppercase(), arrow))
                    .font(fonts::bold(10.5))
                    .color(color),
            )
            .sense(Sense::click()),
        )
        .clicked()
    })
    .inner
}

/// One text cell painted by hand (no layout wrapping), vertically centered.
pub fn cell_text(
    row: &mut egui_extras::TableRow<'_, '_>,
    p: &Palette,
    text: &str,
    color: Color32,
    right: bool,
) {
    row.col(|ui| {
        hairline(ui, p);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
        let (pos, al) = if right {
            (pos2(rect.right(), rect.center().y), Align2::RIGHT_CENTER)
        } else {
            (pos2(rect.left(), rect.center().y), Align2::LEFT_CENTER)
        };
        ui.painter()
            .text(pos, al, text, fonts::semibold(13.0), color);
    });
}

pub fn paint_chevron(ui: &egui::Ui, c: Pos2, open: bool, color: Color32) {
    let s = Stroke::new(1.5, color);
    let pts = if open {
        [
            pos2(c.x - 3.5, c.y - 2.0),
            pos2(c.x, c.y + 2.0),
            pos2(c.x + 3.5, c.y - 2.0),
        ]
    } else {
        [
            pos2(c.x - 2.0, c.y - 3.5),
            pos2(c.x + 2.0, c.y),
            pos2(c.x - 2.0, c.y + 3.5),
        ]
    };
    ui.painter().line_segment([pts[0], pts[1]], s);
    ui.painter().line_segment([pts[1], pts[2]], s);
}

/// Square checkbox (accent fill + white tick when on). Returns true when clicked.
pub fn checkbox(ui: &mut egui::Ui, p: &Palette, rect: Rect, id: egui::Id, on: bool) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    let b = Rect::from_center_size(rect.center(), vec2(15.0, 15.0));
    let r = egui::CornerRadius::same(3);
    if on {
        ui.painter().rect_filled(b, r, p.accent_c());
        let s = Stroke::new(1.8, p.on_accent());
        ui.painter().line_segment(
            [
                pos2(b.left() + 3.5, b.center().y),
                pos2(b.center().x - 1.0, b.bottom() - 4.0),
            ],
            s,
        );
        ui.painter().line_segment(
            [
                pos2(b.center().x - 1.0, b.bottom() - 4.0),
                pos2(b.right() - 3.0, b.top() + 4.0),
            ],
            s,
        );
    } else {
        ui.painter().rect_filled(b, r, p.panel_c());
        let edge = if resp.hovered() {
            p.accent_c()
        } else {
            p.mute_c()
        };
        ui.painter()
            .rect_stroke(b, r, Stroke::new(1.3, edge), egui::StrokeKind::Inside);
    }
    resp.clicked()
}
