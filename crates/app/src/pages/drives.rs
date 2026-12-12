//! Drives page (T-U2): 4 KPI cards, drive rows with meters, detail panel with donut.

use crate::app::{GolfDiskApp, Page};
use crate::fonts;
use crate::icons::{self, Icon};
use crate::theme::{self, Palette};
use crate::widgets;
use eframe::egui;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind};
use golfdisk_core::drives::{Drive, DriveKind};
use golfdisk_core::units::{format_size, UnitMode};

const SIDE_W: f32 = 320.0;
const GAP: f32 = 14.0;

/// Used-space state as (meter color, stripe color if not "ok"). >= 90 bad, >= 80 warn.
fn severity(p: &Palette, pct: f64) -> (Color32, Option<Color32>) {
    if pct >= 90.0 {
        (p.bad_c(), Some(p.bad_c()))
    } else if pct >= 80.0 {
        (p.warn_c(), Some(p.warn_c()))
    } else {
        (p.accent_c(), None)
    }
}

fn icon_for(kind: DriveKind) -> Icon {
    match kind {
        DriveKind::Network => Icon::Network,
        _ => Icon::Drive,
    }
}

pub fn show(app: &mut GolfDiskApp, ui: &mut egui::Ui) {
    let p = app.pal();
    let unit = app.settings.unit;
    let title = app.t("nav.drives");
    let sub = app.t("page.drives.sub");
    let mut go_network = false;
    let mut refresh = false;
    widgets::page_header(ui, p, &title, &sub, |ui| {
        if widgets::icon_button(ui, p, Icon::Refresh, &app.t("action.refresh")).clicked() {
            refresh = true;
        }
        if widgets::icon_button(ui, p, Icon::Network, &app.t("action.map_network")).clicked() {
            go_network = true;
        }
    });
    if refresh {
        let ctx = ui.ctx().clone();
        app.reload_drives(&ctx);
    }
    if go_network {
        app.page = Page::Network;
    }

    // KPI row.
    let ready: Vec<&Drive> = app.drives.iter().filter(|d| d.ready).collect();
    let total: u64 = ready.iter().map(|d| d.total).sum();
    let free: u64 = ready.iter().map(|d| d.free).sum();
    let nearly = ready.iter().filter(|d| d.used_pct() >= 90.0).count();
    let w = (ui.available_width() - 3.0 * 12.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        widgets::kpi(
            ui,
            p,
            w,
            &app.t("kpi.drive_count"),
            &app.drives.len().to_string(),
            None,
            None,
        );
        widgets::kpi(
            ui,
            p,
            w,
            &app.t("kpi.total"),
            &format_size(total, unit),
            None,
            None,
        );
        widgets::kpi(
            ui,
            p,
            w,
            &app.t("kpi.free_total"),
            &format_size(free, unit),
            Some(p.ok_c()),
            Some(p.ok_c()),
        );
        let (c, st) = if nearly > 0 {
            (Some(p.bad_c()), Some(p.bad_c()))
        } else {
            (None, None)
        };
        widgets::kpi(
            ui,
            p,
            w,
            &app.t("kpi.nearly_full"),
            &nearly.to_string(),
            c,
            st,
        );
    });
    ui.add_space(14.0);

    let left_w = (ui.available_width() - SIDE_W - GAP).max(300.0);
    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.allocate_ui_with_layout(
            vec2(left_w, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        if app.drives.is_empty() {
                            let msg = if app.drives_loading {
                                "…".to_owned()
                            } else {
                                app.t("drive.unavailable")
                            };
                            ui.label(
                                RichText::new(msg)
                                    .font(fonts::semibold(13.0))
                                    .color(p.mute_c()),
                            );
                        }
                        let mut picked = None;
                        for (i, d) in app.drives.iter().enumerate() {
                            if drive_row(ui, app, d, i == app.sel_drive, unit).clicked() {
                                picked = Some(i);
                            }
                        }
                        if let Some(i) = picked {
                            app.sel_drive = i;
                        }
                    });
            },
        );
        ui.allocate_ui_with_layout(
            vec2(SIDE_W, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                side_panel(ui, app, unit);
            },
        );
    });
}

fn drive_row(
    ui: &mut egui::Ui,
    app: &GolfDiskApp,
    d: &Drive,
    selected: bool,
    unit: UnitMode,
) -> egui::Response {
    let p = app.pal();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 70.0), Sense::click());
    let radius = CornerRadius::same(theme::RADIUS_CARD);
    let pct = d.used_pct();
    let (fill, stripe) = if d.ready {
        severity(p, pct)
    } else {
        (p.mute_c(), None)
    };
    ui.painter().rect_filled(rect, radius, p.panel_c());
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, p.line_c()),
        StrokeKind::Inside,
    );
    widgets::stripe(
        ui,
        rect,
        if d.ready {
            stripe.unwrap_or(p.ok_c())
        } else {
            p.line_c()
        },
    );
    if selected {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(2.0, p.accent_c()),
            StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, p.accent_c()),
            StrokeKind::Inside,
        );
    }

    // Icon box 44 x 44 (4 px corners, accent tint).
    let ib = Rect::from_min_size(
        pos2(rect.left() + 16.0, rect.center().y - 22.0),
        vec2(44.0, 44.0),
    );
    ui.painter()
        .rect_filled(ib, CornerRadius::same(theme::RADIUS_CTRL), p.accent_sk());
    icons::paint(ui.painter(), ib.center(), p.accent_c(), icon_for(d.kind));

    // Title: "D:" + muted label; tags below.
    let tx = ib.right() + 14.0;
    let title_pos = pos2(tx, rect.top() + 22.0);
    let head = ui.painter().text(
        title_pos,
        Align2::LEFT_CENTER,
        format!("{}:", d.letter),
        fonts::bold(15.0),
        p.ink_c(),
    );
    if !d.label.is_empty() {
        ui.painter().text(
            pos2(head.right() + 6.0, title_pos.y),
            Align2::LEFT_CENTER,
            &d.label,
            fonts::semibold(15.0),
            p.mute_c(),
        );
    }
    let mut x = tx;
    let kind = app.t(d.kind.i18n_key());
    let tags: Vec<&str> = if d.ready && !d.fs.is_empty() {
        vec![kind.as_str(), d.fs.as_str()]
    } else {
        vec![kind.as_str()]
    };
    for t in tags {
        let g = ui
            .painter()
            .layout_no_wrap(t.to_owned(), fonts::semibold(11.0), p.accent_c());
        let r = Rect::from_min_size(pos2(x, rect.top() + 36.0), vec2(g.size().x + 16.0, 18.0));
        ui.painter()
            .rect_filled(r, CornerRadius::same(theme::RADIUS_CTRL), p.accent_sk());
        ui.painter().galley(
            pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0),
            g,
            p.accent_c(),
        );
        x = r.right() + 6.0;
    }

    // Right side: percent, then a 210 px meter with captions.
    let pct_right = rect.right() - 16.0;
    if d.ready {
        let pct_col = if fill == p.accent_c() {
            p.ink_c()
        } else {
            fill
        };
        ui.painter().text(
            pos2(pct_right, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{}%", pct.round() as u32),
            fonts::bold(18.0),
            pct_col,
        );
        let mx1 = pct_right - 52.0 - 14.0;
        let mr = Rect::from_min_size(pos2(mx1 - 210.0, rect.top() + 20.0), vec2(210.0, 9.0));
        widgets::meter(ui, p, mr, (pct / 100.0) as f32, fill);
        let cap = fonts::semibold(12.0);
        let free_t = format!("{} {}", app.t("drive.free"), format_size(d.free, unit));
        ui.painter().text(
            pos2(mr.left(), mr.bottom() + 14.0),
            Align2::LEFT_CENTER,
            free_t,
            cap.clone(),
            p.mute_c(),
        );
        ui.painter().text(
            pos2(mr.right(), mr.bottom() + 14.0),
            Align2::RIGHT_CENTER,
            format_size(d.total, unit),
            cap,
            p.mute_c(),
        );
    } else {
        ui.painter().text(
            pos2(pct_right, rect.center().y),
            Align2::RIGHT_CENTER,
            app.t("drive.unavailable"),
            fonts::semibold(13.0),
            p.mute_c(),
        );
    }
    resp
}

fn side_panel(ui: &mut egui::Ui, app: &mut GolfDiskApp, unit: UnitMode) {
    let p = app.pal();
    let Some(d) = app.drives.get(app.sel_drive).cloned() else {
        return;
    };
    let mut scan = false;
    let mut open = false;
    widgets::card(p).show(ui, |ui| {
        ui.set_width(SIDE_W - 34.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        let name = if d.label.is_empty() {
            format!("{}:", d.letter)
        } else {
            format!("{}: {}", d.letter, d.label)
        };
        ui.horizontal(|ui| {
            let (ir, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
            icons::paint(ui.painter(), ir.center(), p.accent_c(), icon_for(d.kind));
            ui.label(RichText::new(name).font(fonts::bold(16.0)).color(p.ink_c()));
        });
        if d.ready {
            let used = d.used();
            ui.vertical_centered(|ui| {
                widgets::donut(
                    ui,
                    p,
                    180.0,
                    &[
                        (used as f64, Palette::chart(0)),
                        (d.free as f64, p.line_c()),
                    ],
                    &format!("{}%", d.used_pct().round() as u32),
                    &app.t("drive.used"),
                );
            });
            widgets::legend_row(
                ui,
                p,
                Palette::chart(0),
                &app.t("drive.used"),
                &format_size(used, unit),
            );
            widgets::legend_row(
                ui,
                p,
                p.line_c(),
                &app.t("drive.free"),
                &format_size(d.free, unit),
            );
            ui.add_space(4.0);
            widgets::kv_row(ui, p, &app.t("drive.type"), &app.t(d.kind.i18n_key()));
            widgets::kv_row(ui, p, &app.t("drive.fs"), &d.fs);
            widgets::kv_row(ui, p, &app.t("drive.serial"), &d.serial_text());
            widgets::kv_row(ui, p, &app.t("drive.total"), &format_size(d.total, unit));
            widgets::kv_row(
                ui,
                p,
                &app.t("drive.cluster"),
                &format_size(d.cluster_size as u64, UnitMode::Auto),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if widgets::primary_button(ui, p, &app.t("action.scan_drive")).clicked() {
                    scan = true;
                }
                if widgets::button(ui, p, &app.t("action.open_explorer")).clicked() {
                    open = true;
                }
            });
        } else {
            widgets::kv_row(ui, p, &app.t("drive.type"), &app.t(d.kind.i18n_key()));
            ui.label(
                RichText::new(app.t("drive.unavailable"))
                    .font(fonts::semibold(13.0))
                    .color(p.mute_c()),
            );
        }
    });
    if scan {
        app.drive = format!("{}:", d.letter);
        app.path = d.root.clone();
        app.pending_scan = Some(d.root.clone());
        app.page = Page::Folders;
    }
    if open {
        // Read-only: just show the drive in Explorer.
        let _ = std::process::Command::new("explorer.exe")
            .arg(&d.root)
            .spawn();
    }
}
