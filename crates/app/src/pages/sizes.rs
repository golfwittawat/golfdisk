//! File size ranges page (T-U5): horizontal bars, one per size range. Click a bar = see those files.

use crate::app::{GolfDiskApp, Page};
use crate::theme::{self, Palette};
use crate::{fonts, widgets};
use eframe::egui;
use egui::{pos2, vec2, Align2, CornerRadius, Rect, RichText, Sense};
use golfdisk_core::units::{format_size, group_digits};

pub fn show(app: &mut GolfDiskApp, ui: &mut egui::Ui) {
    let p = app.pal();
    widgets::page_header(
        ui,
        p,
        &app.t("page.sizes.title"),
        &app.t("page.sizes.sub"),
        |_| {},
    );
    let Some(tree) = app.scan.tree.clone() else {
        super::empty_state(ui, app);
        return;
    };
    super::filterbar::show(ui, app);
    let stats = super::stats_for(app, &tree);
    let unit = app.settings.unit;
    let max = stats
        .sizes
        .iter()
        .map(|s| s.count)
        .max()
        .unwrap_or(1)
        .max(1);
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            widgets::card(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(app.t("sizes.chart_title"))
                        .font(fonts::bold(15.0))
                        .color(p.ink_c()),
                );
                ui.add_space(8.0);
                for (i, s) in stats.sizes.iter().enumerate() {
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(theme::RADIUS_CTRL),
                            p.accent_sk(),
                        );
                    }
                    let cy = rect.center().y;
                    ui.painter().text(
                        pos2(rect.left() + 6.0, cy),
                        Align2::LEFT_CENTER,
                        s.bucket.label(),
                        fonts::semibold(13.0),
                        p.ink_c(),
                    );
                    let bar = Rect::from_min_max(
                        pos2(rect.left() + 150.0, cy - 7.0),
                        pos2(rect.right() - 206.0, cy + 7.0),
                    );
                    widgets::meter(ui, p, bar, s.count as f32 / max as f32, Palette::chart(i));
                    ui.painter().text(
                        pos2(rect.right() - 106.0, cy),
                        Align2::RIGHT_CENTER,
                        group_digits(s.count),
                        fonts::bold(13.0),
                        p.ink_c(),
                    );
                    ui.painter().text(
                        pos2(rect.right() - 6.0, cy),
                        Align2::RIGHT_CENTER,
                        format_size(s.size, unit),
                        fonts::semibold(13.0),
                        p.mute_c(),
                    );
                    if resp.clicked() && s.count > 0 {
                        clicked = Some(s.bucket.bounds());
                    }
                }
            });
        });
    if let Some((lo, hi)) = clicked {
        app.search.ext = None;
        // Search wants [lo, hi); bounds() gives an inclusive max.
        app.search.size_range = Some((lo, hi.map_or(u64::MAX, |m| m.saturating_add(1))));
        app.page = Page::Search;
    }
}
