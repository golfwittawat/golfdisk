//! File types page (T-U5): per-extension table, category donut. Click a row = see those files.

use super::common::{cell_text, hairline, ROW_H};
use crate::app::{GolfDiskApp, Page};
use crate::theme::{self, Palette};
use crate::{fonts, widgets};
use eframe::egui;
use egui::{pos2, vec2, Align, Layout, Margin, Rect, RichText, Sense};
use egui_extras::{Column, TableBuilder};
use golfdisk_core::units::{format_size, group_digits};

const SIDE_W: f32 = 320.0;
const GAP: f32 = 14.0;

pub fn show(app: &mut GolfDiskApp, ui: &mut egui::Ui) {
    let p = app.pal();
    widgets::page_header(ui, p, &app.t("nav.types"), &app.t("page.types.sub"), |_| {});
    let Some(tree) = app.scan.tree.clone() else {
        super::empty_state(ui, app);
        return;
    };
    super::filterbar::show(ui, app);
    let stats = super::stats_for(app, &tree);
    let unit = app.settings.unit;
    let max = stats.types.iter().map(|t| t.size).max().unwrap_or(1).max(1);
    let full = ui.available_rect_before_wrap();
    let left = Rect::from_min_max(full.min, pos2(full.right() - SIDE_W - GAP, full.bottom()));
    let right = Rect::from_min_max(pos2(full.right() - SIDE_W, full.top()), full.max);
    let mut clicked: Option<String> = None;
    let show_bar = left.width() >= 800.0;

    ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
        let rr = egui::CornerRadius::same(theme::RADIUS_CARD);
        ui.painter().rect_filled(left, rr, p.panel_c());
        ui.painter().rect_stroke(
            left,
            rr,
            egui::Stroke::new(1.0, p.line_c()),
            egui::StrokeKind::Inside,
        );
        ui.spacing_mut().item_spacing.x = 0.0;
        TableBuilder::new(ui)
            .id_salt("types_table")
            .striped(false)
            .resizable(false)
            .sense(Sense::click())
            .cell_margin(Margin::symmetric(8, 0))
            .column(Column::remainder().at_least(80.0).clip(true))
            .column(Column::exact(84.0))
            .column(Column::exact(56.0))
            .column(Column::exact(80.0))
            .column(Column::exact(84.0))
            .column(Column::exact(84.0))
            .column(Column::exact(74.0))
            .columns(Column::exact(108.0), usize::from(show_bar))
            .header(30.0, |mut h| {
                let heads = [
                    ("col.ext", false),
                    ("col.category", false),
                    ("col.count", true),
                    ("col.avg_size", true),
                    ("col.size", true),
                    ("col.allocated", true),
                    ("col.wasted", true),
                ];
                for (k, right) in heads {
                    h.col(|ui| {
                        let layout = if right {
                            Layout::right_to_left(Align::Center)
                        } else {
                            Layout::left_to_right(Align::Center)
                        };
                        ui.with_layout(layout, |ui| {
                            ui.label(
                                RichText::new(app.t(k).to_uppercase())
                                    .font(fonts::bold(10.5))
                                    .color(p.mute_c()),
                            );
                        });
                    });
                }
                if show_bar {
                    h.col(|_| {});
                }
            })
            .body(|body| {
                body.rows(ROW_H, stats.types.len(), |mut row| {
                    let i = row.index();
                    let t = &stats.types[i];
                    let name = if t.ext.is_empty() {
                        app.t("types.no_ext")
                    } else {
                        format!(".{}", t.ext)
                    };
                    cell_text(&mut row, p, &name, p.ink_c(), false);
                    cell_text(
                        &mut row,
                        p,
                        &app.t(t.category.i18n_key()),
                        p.mute_c(),
                        false,
                    );
                    cell_text(&mut row, p, &group_digits(t.count), p.ink_c(), true);
                    cell_text(
                        &mut row,
                        p,
                        &format_size(t.avg_size(), unit),
                        p.ink_c(),
                        true,
                    );
                    cell_text(&mut row, p, &format_size(t.size, unit), p.ink_c(), true);
                    cell_text(
                        &mut row,
                        p,
                        &format_size(t.allocated, unit),
                        p.mute_c(),
                        true,
                    );
                    cell_text(
                        &mut row,
                        p,
                        &format_size(t.wasted(), unit),
                        p.mute_c(),
                        true,
                    );
                    if show_bar {
                        row.col(|ui| {
                            hairline(ui, p);
                            let (rect, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), ROW_H),
                                Sense::hover(),
                            );
                            let bar = Rect::from_min_size(
                                pos2(rect.left(), rect.center().y - 3.5),
                                vec2(108.0, 7.0),
                            );
                            widgets::meter(
                                ui,
                                p,
                                bar,
                                t.size as f32 / max as f32,
                                Palette::chart(i),
                            );
                        });
                    }
                    if row.response().clicked() {
                        clicked = Some(t.ext.clone());
                    }
                });
            });
    });

    ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
        widgets::card(p).show(ui, |ui| {
            ui.set_width(SIDE_W - 34.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(
                RichText::new(app.t("types.by_category"))
                    .font(fonts::bold(15.0))
                    .color(p.ink_c()),
            );
            let cats: Vec<_> = stats.categories.iter().filter(|c| c.count > 0).collect();
            let slices: Vec<_> = cats
                .iter()
                .enumerate()
                .map(|(i, c)| (c.size as f64, Palette::chart(i)))
                .collect();
            ui.vertical_centered(|ui| {
                widgets::donut(
                    ui,
                    p,
                    200.0,
                    &slices,
                    &group_digits(stats.types.len() as u64),
                    &app.t("col.type"),
                );
            });
            for (i, c) in cats.iter().enumerate() {
                widgets::legend_row(
                    ui,
                    p,
                    Palette::chart(i),
                    &app.t(c.category.i18n_key()),
                    &format_size(c.size, unit),
                );
            }
        });
    });

    if let Some(ext) = clicked {
        app.search.size_range = None;
        app.search.ext = Some(ext);
        app.page = Page::Search;
    }
}
