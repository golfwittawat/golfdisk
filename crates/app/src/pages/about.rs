//! About page (T-U7): version, what it is built with, third-party libraries and licenses.

use crate::app::GolfDiskApp;
use crate::{fonts, widgets};
use eframe::egui;
use egui::{vec2, Align2, CornerRadius, RichText, Sense};

/// (name, license). Keep in step with `docs/third-party-licenses.md`.
const LIBRARIES: &[(&str, &str)] = &[
    ("egui / eframe / egui_extras", "MIT OR Apache-2.0"),
    ("windows (windows-rs)", "MIT OR Apache-2.0"),
    ("rayon", "MIT OR Apache-2.0"),
    ("serde / toml", "MIT OR Apache-2.0"),
    ("png", "MIT OR Apache-2.0"),
    ("Sarabun (font)", "SIL OFL 1.1"),
];

pub fn show(app: &mut GolfDiskApp, ui: &mut egui::Ui) {
    let p = app.pal();
    widgets::page_header(ui, p, &app.t("about.title"), "", |_| {});
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            widgets::card(p).show(ui, |ui| {
                ui.set_max_width(640.0);
                ui.set_width(ui.available_width().min(640.0));
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
                    ui.painter().rect_filled(
                        r,
                        CornerRadius::same(crate::theme::RADIUS_CARD),
                        p.accent_c(),
                    );
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "G",
                        fonts::bold(26.0),
                        p.on_accent(),
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("GolfDisk")
                                .font(fonts::bold(20.0))
                                .color(p.ink_c()),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} {} · Windows 10/11 (x64)",
                                app.t("about.version"),
                                golfdisk_core::VERSION
                            ))
                            .font(fonts::semibold(13.0))
                            .color(p.mute_c()),
                        );
                    });
                });
                ui.add_space(6.0);
                widgets::kv_row(ui, p, &app.t("about.built_with"), "Rust + egui");
                widgets::kv_row(
                    ui,
                    p,
                    &app.t("about.cli"),
                    "--scan --page --export --lang --theme",
                );
                widgets::kv_row(ui, p, &app.t("about.data_out"), &app.t("about.none"));
                ui.label(
                    RichText::new(app.t("about.local_only"))
                        .font(fonts::semibold(13.0))
                        .color(p.ok_c()),
                );
            });
            ui.add_space(14.0);
            widgets::card(p).show(ui, |ui| {
                ui.set_max_width(640.0);
                ui.set_width(ui.available_width().min(640.0));
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(
                    RichText::new(app.t("about.libraries").to_uppercase())
                        .font(fonts::bold(10.5))
                        .color(p.mute_c()),
                );
                for (name, license) in LIBRARIES {
                    widgets::kv_row(ui, p, name, license);
                }
            });
        });
}
