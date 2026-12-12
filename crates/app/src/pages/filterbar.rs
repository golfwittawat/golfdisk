//! Filter bar shared by the folder-size and file-search pages (one filter for the whole scan).

use crate::app::GolfDiskApp;
use crate::popups::check_row;
use crate::{fonts, widgets};
use eframe::egui;
use egui::{Margin, RichText};
use golfdisk_core::category::Category;
use golfdisk_core::filter::{parse_date, Filter};

/// Editing state: the text boxes hold what the user typed, `filter` is what they mean.
#[derive(Default)]
pub struct FilterUi {
    pub filter: Filter,
    min_mb: String,
    before: String,
    /// Index into `Category::PRESETS`.
    preset: Option<usize>,
}

impl FilterUi {
    /// Preset the text boxes (command line / screenshots).
    pub fn set_text(&mut self, wildcards: String, min_mb: String) {
        self.filter.wildcards = wildcards;
        self.min_mb = min_mb;
        self.sync();
    }

    /// Turn the text boxes into `filter`. Unreadable text means "no limit".
    fn sync(&mut self) {
        self.filter.min_size = self
            .min_mb
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0)
            .map(|v| (v * 1024.0 * 1024.0) as u64);
        self.filter.modified_before = parse_date(self.before.trim());
        self.filter.presets = self
            .preset
            .map(|i| vec![Category::PRESETS[i]])
            .unwrap_or_default();
    }
}

pub fn show(ui: &mut egui::Ui, app: &mut GolfDiskApp) {
    let p = app.pal();
    let t = |k: &str| app.t(k);
    let (l_filter, l_all, l_sub, l_hidden, l_min, l_before, l_preset) = (
        t("filter.wildcard"),
        t("filter.preset_all"),
        t("filter.subfolders"),
        t("filter.hidden"),
        t("filter.min_size"),
        t("filter.modified_before"),
        t("filter.preset"),
    );
    let preset_names: Vec<String> = Category::PRESETS
        .iter()
        .map(|c| app.t(c.i18n_key()))
        .collect();
    let st = &mut app.filter;
    widgets::card(p)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let lab = |ui: &mut egui::Ui, s: &str| {
                    ui.label(
                        RichText::new(s)
                            .font(fonts::semibold(13.0))
                            .color(p.dim_c()),
                    );
                };
                ui.add(
                    egui::TextEdit::singleline(&mut st.filter.wildcards)
                        .hint_text("*.jpg;*.png")
                        .desired_width(130.0)
                        .margin(Margin::symmetric(10, 5)),
                )
                .on_hover_text(&l_filter);
                lab(ui, &l_preset);
                let cur = st.preset.map_or(l_all.clone(), |i| preset_names[i].clone());
                egui::ComboBox::from_id_salt("preset")
                    .selected_text(RichText::new(cur).font(fonts::semibold(13.0)))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(st.preset.is_none(), &l_all).clicked() {
                            st.preset = None;
                        }
                        for (i, n) in preset_names.iter().enumerate() {
                            if ui.selectable_label(st.preset == Some(i), n).clicked() {
                                st.preset = Some(i);
                            }
                        }
                    });
                st.filter.include_subfolders =
                    check_row(ui, p, st.filter.include_subfolders, &l_sub);
                st.filter.include_hidden = check_row(ui, p, st.filter.include_hidden, &l_hidden);
                lab(ui, &format!("{l_min} (MB)"));
                ui.add(
                    egui::TextEdit::singleline(&mut st.min_mb)
                        .desired_width(56.0)
                        .margin(Margin::symmetric(10, 5)),
                );
                lab(ui, &l_before);
                ui.add(
                    egui::TextEdit::singleline(&mut st.before)
                        .hint_text("YYYY-MM-DD")
                        .desired_width(96.0)
                        .margin(Margin::symmetric(10, 5)),
                );
            });
        });
    st.sync();
    ui.add_space(10.0);
}
