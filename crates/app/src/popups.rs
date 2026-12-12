//! Pop-ups. Every pop-up is 90% x 90% of the window (workspace rule): header, scrolling body, footer.

use crate::app::GolfDiskApp;
use crate::icons::Icon;
use crate::pages::common::checkbox;
use crate::theme::{self, Palette};
use crate::{fonts, widgets};
use eframe::egui;
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, Sense, Stroke,
    UiBuilder,
};
use golfdisk_core::i18n::Lang;
use golfdisk_core::settings::{Settings, Theme};

pub const HEADER_H: f32 = 56.0;
pub const FOOTER_H: f32 = 56.0;

pub enum Popup {
    /// Export the current page.
    Export(Box<crate::exportui::ExportDraft>),
    /// Confirm a delete / move / copy (file operations).
    Op(Box<crate::opsui::OpDraft>),
    /// A batch is running.
    Running,
    /// What the batch did.
    Report(Box<crate::opsui::ReportView>),
    /// Editing copy of the settings; applied by "Save".
    Settings(Box<Settings>),
}

/// Backdrop: `rgba(15,18,40,.32)` in the mockup.
fn backdrop() -> Color32 {
    Color32::from_rgba_unmultiplied(15, 18, 40, 82)
}

/// Draw one 90% x 90% pop-up. Returns true when it should close (Esc, backdrop click or the X).
pub fn modal(
    ctx: &egui::Context,
    p: &Palette,
    id: &str,
    title: &str,
    body: impl FnOnce(&mut egui::Ui),
    footer: impl FnOnce(&mut egui::Ui),
) -> bool {
    let size = ctx.content_rect().size() * 0.9;
    let frame = Frame::new()
        .fill(p.panel_c())
        .stroke(Stroke::new(1.0, p.line_c()))
        .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
        .inner_margin(Margin::ZERO);
    let mut close = false;
    let resp = egui::Modal::new(egui::Id::unique(id))
        .backdrop_color(backdrop())
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            let full = Rect::from_min_size(ui.max_rect().min, size);
            let head = Rect::from_min_size(full.min, vec2(size.x, HEADER_H));
            let foot = Rect::from_min_size(
                pos2(full.left(), full.bottom() - FOOTER_H),
                vec2(size.x, FOOTER_H),
            );
            let main = Rect::from_min_max(
                pos2(full.left(), head.bottom()),
                pos2(full.right(), foot.top()),
            );

            ui.painter()
                .hline(full.x_range(), head.bottom(), Stroke::new(1.0, p.line_c()));
            ui.painter()
                .hline(full.x_range(), foot.top(), Stroke::new(1.0, p.line_c()));

            ui.scope_builder(
                UiBuilder::new().max_rect(head.shrink2(vec2(20.0, 0.0))),
                |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.label(
                            RichText::new(title)
                                .font(fonts::bold(17.0))
                                .color(p.ink_c()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_button(ui, p, Icon::Close, "").clicked() {
                                close = true;
                            }
                        });
                    });
                },
            );
            ui.scope_builder(
                UiBuilder::new().max_rect(main.shrink2(vec2(20.0, 18.0))),
                |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, body);
                },
            );
            ui.scope_builder(
                UiBuilder::new().max_rect(foot.shrink2(vec2(20.0, 0.0))),
                |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), footer);
                },
            );
        });
    close || resp.should_close()
}

/// Checkbox followed by its label; returns the new value.
pub fn check_row(ui: &mut egui::Ui, p: &Palette, on: bool, label: &str) -> bool {
    let mut v = on;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(22.0, 24.0), Sense::hover());
        if checkbox(ui, p, rect, ui.scope_id().with(label), on) {
            v = !on;
        }
        let r = ui.add(
            egui::Label::new(
                RichText::new(label)
                    .font(fonts::semibold(13.0))
                    .color(p.dim_c()),
            )
            .sense(Sense::click()),
        );
        if r.clicked() {
            v = !on;
        }
    });
    v
}

pub fn show(app: &mut GolfDiskApp, ctx: &egui::Context) {
    let p = app.pal();
    let Some(popup) = app.popup.take() else {
        return;
    };
    match popup {
        Popup::Export(d) => {
            app.popup = crate::exportui::show(app, ctx, d);
        }
        Popup::Op(d) => {
            app.popup = crate::opsui::show_draft(app, ctx, d);
        }
        Popup::Running => {
            if crate::opsui::show_running(app, ctx) {
                app.popup = Some(Popup::Running);
            }
        }
        Popup::Report(v) => {
            if crate::opsui::show_report(app, ctx, &v) {
                app.popup = Some(Popup::Report(v));
            }
        }
        Popup::Settings(mut draft) => {
            let mut save = false;
            let mut close = false;
            let title = app.t("settings.title");
            let mut cancel_c = false;
            let dr = &mut *draft;
            let lang = app.settings.lang;
            let t = |k: &str| golfdisk_core::i18n::tr(lang, k).to_owned();
            close |= modal(
                ctx,
                p,
                "popup_settings",
                &title,
                |ui| {
                    ui.set_max_width(520.0);
                    ui.spacing_mut().item_spacing.y = 12.0;
                    label(ui, p, &t("settings.language"));
                    let langs = ["ไทย", "English"];
                    if let Some(i) =
                        widgets::segmented(ui, p, &langs, usize::from(dr.lang == Lang::En))
                    {
                        dr.lang = if i == 0 { Lang::Th } else { Lang::En };
                    }
                    label(ui, p, &t("settings.theme"));
                    let themes = [t("theme.light"), t("theme.dark")];
                    let themes_ref: Vec<&str> = themes.iter().map(String::as_str).collect();
                    if let Some(i) =
                        widgets::segmented(ui, p, &themes_ref, usize::from(dr.theme == Theme::Dark))
                    {
                        dr.theme = if i == 0 { Theme::Light } else { Theme::Dark };
                    }
                    ui.add_space(4.0);
                    section(ui, p, &t("settings.scan_section"));
                    dr.scan.skip_system_dirs =
                        check_row(ui, p, dr.scan.skip_system_dirs, &t("settings.skip_system"));
                    dr.scan.follow_junctions = check_row(
                        ui,
                        p,
                        dr.scan.follow_junctions,
                        &t("settings.follow_junctions"),
                    );
                    dr.scan.include_hidden =
                        check_row(ui, p, dr.scan.include_hidden, &t("settings.include_hidden"));
                    ui.add_space(4.0);
                    section(ui, p, &t("settings.delete_section"));
                    dr.delete.confirm =
                        check_row(ui, p, dr.delete.confirm, &t("settings.confirm_delete"));
                    ui.label(
                        RichText::new(t("settings.recycle_default"))
                            .font(fonts::semibold(12.5))
                            .color(p.mute_c()),
                    );
                    ui.add_space(4.0);
                    section(ui, p, &t("settings.data_folder"));
                    ui.label(
                        RichText::new(
                            golfdisk_core::settings::app_data_dir()
                                .display()
                                .to_string(),
                        )
                        .font(fonts::semibold(12.5))
                        .color(p.mute_c()),
                    );
                },
                |ui| {
                    if widgets::primary_button(ui, p, &t("action.save")).clicked() {
                        save = true;
                    }
                    if widgets::button(ui, p, &t("action.close")).clicked() {
                        cancel_c = true;
                    }
                },
            );
            if save {
                app.settings.lang = draft.lang;
                app.settings.theme = draft.theme;
                app.settings.scan = draft.scan.clone();
                app.settings.delete = draft.delete.clone();
                let _ = app.settings.save();
            } else if !(close || cancel_c) {
                app.popup = Some(Popup::Settings(draft));
            }
        }
    }
}

fn label(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(
        RichText::new(text)
            .font(fonts::semibold(13.0))
            .color(p.dim_c()),
    );
}

fn section(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(fonts::bold(10.5))
            .color(p.mute_c()),
    );
}
