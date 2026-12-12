//! Duplicate files page (T-U6): criteria, search with progress, groups with keep/delete ticks.

use crate::app::GolfDiskApp;
use crate::icons::{self, Icon};
use crate::pages::common::checkbox;
use crate::popups::check_row;
use crate::theme::{self, Palette};
use crate::{fmt, fonts, widgets};
use eframe::egui;
use egui::{pos2, vec2, Align2, CornerRadius, Margin, Rect, RichText, Sense, Stroke, StrokeKind};
use golfdisk_core::dupes::{
    start_find, DupCriteria, DupError, DupEvent, DupHandle, DupOptions, DupProgress, DupResult,
    DupSource, DupStage, HashKind, KeepRule,
};
use golfdisk_core::units::{format_size, group_digits};
use std::collections::HashSet;

const GROUP_HEAD: f32 = 42.0;
const FILE_ROW: f32 = 30.0;
const GROUP_GAP: f32 = 10.0;

pub struct DupsState {
    pub criteria: DupCriteria,
    /// "Similar name" tick (distance 0 = equal after dropping "(1)", "- Copy").
    similar: bool,
    pub rule: KeepRule,
    handle: Option<DupHandle>,
    progress: Option<DupProgress>,
    pub sources: Vec<DupSource>,
    pub result: Option<DupResult>,
    error: Option<DupError>,
    /// Files ticked for deletion: (group index, file index).
    pub checked: HashSet<(usize, usize)>,
}

impl Default for DupsState {
    fn default() -> Self {
        Self {
            criteria: DupCriteria::default(),
            similar: false,
            rule: KeepRule::Newest,
            handle: None,
            progress: None,
            sources: Vec::new(),
            result: None,
            error: None,
            checked: HashSet::new(),
        }
    }
}

impl DupsState {
    /// A new scan makes old results meaningless.
    pub fn reset(&mut self) {
        self.handle = None;
        self.progress = None;
        self.sources.clear();
        self.result = None;
        self.error = None;
        self.checked.clear();
    }

    pub fn is_running(&self) -> bool {
        self.handle.is_some()
    }

    /// Search the scanned tree for duplicates with the current criteria.
    pub fn start(
        &mut self,
        tree: std::sync::Arc<golfdisk_core::scan::ScanTree>,
        filter: golfdisk_core::filter::Filter,
    ) {
        self.sources = vec![DupSource { tree, scope: 0 }];
        self.result = None;
        self.error = None;
        self.checked.clear();
        self.handle = Some(start_find(
            self.sources.clone(),
            filter,
            self.criteria.clone(),
            DupOptions::default(),
        ));
    }

    fn reset_checks(&mut self) {
        self.checked.clear();
        if let Some(r) = &self.result {
            for (gi, g) in r.groups.iter().enumerate() {
                for fi in 0..g.files.len() {
                    if fi != g.keeper {
                        self.checked.insert((gi, fi));
                    }
                }
            }
        }
    }

    /// Drain search events; true when the screen needs a repaint.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let Some(h) = &self.handle else {
            return false;
        };
        let mut finished = false;
        let mut changed = false;
        while let Ok(ev) = h.events.try_recv() {
            changed = true;
            match ev {
                DupEvent::Progress(p) => self.progress = Some(p),
                DupEvent::Done(r) => {
                    self.result = Some(*r);
                    finished = true;
                }
                DupEvent::Cancelled => finished = true,
                DupEvent::Failed(e) => {
                    self.error = Some(e);
                    finished = true;
                }
            }
        }
        if finished {
            self.handle = None;
            self.progress = None;
            if let Some(r) = &mut self.result {
                r.apply_keep_rule(&self.rule, &self.sources);
            }
            self.reset_checks();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        changed
    }

    /// The ticked files as file-operation items.
    pub fn ticked_items(&self) -> Vec<golfdisk_core::ops::OpItem> {
        let mut items = Vec::new();
        if let Some(res) = &self.result {
            let mut ticked: Vec<_> = self.checked.iter().copied().collect();
            ticked.sort_unstable();
            for (gi, fi) in ticked {
                let f = &res.groups[gi].files[fi];
                let t = &self.sources[f.r.src as usize].tree;
                items.push(golfdisk_core::ops::OpItem {
                    path: t.path(f.r.id),
                    size: Some(f.size),
                });
            }
        }
        items
    }

    /// Bytes on disk that deleting the ticked files would free.
    fn ticked(&self) -> (usize, u64) {
        let Some(r) = &self.result else {
            return (0, 0);
        };
        let mut bytes = 0;
        for &(gi, fi) in &self.checked {
            bytes += r.groups[gi].files[fi].allocated;
        }
        (self.checked.len(), bytes)
    }
}

fn stage_key(s: DupStage) -> &'static str {
    match s {
        DupStage::Collecting => "dup.stage.collecting",
        DupStage::Grouping => "dup.stage.grouping",
        DupStage::PartialHash => "dup.stage.partial",
        DupStage::FullHash => "dup.stage.full",
        DupStage::Verify => "dup.stage.verify",
        DupStage::Done => "dup.stage.done",
    }
}

fn rule_key(r: &KeepRule) -> &'static str {
    match r {
        KeepRule::Newest => "dup.rule.newest",
        KeepRule::Oldest => "dup.rule.oldest",
        KeepRule::ShortestPath => "dup.rule.shortest_path",
        KeepRule::DriveOrder(_) => "dup.rule.drive_order",
    }
}

pub fn show(app: &mut GolfDiskApp, ui: &mut egui::Ui) {
    let p = app.pal();
    let unit = app.settings.unit;
    let lang = app.settings.lang;
    let tree = app.scan.tree.clone();
    let n_ticked = app.dups.ticked();
    let mut apply_rule: Option<KeepRule> = None;
    let mut del_dups = false;

    widgets::page_header(ui, p, &app.t("nav.dups"), &app.t("page.dups.sub"), |ui| {
        // right_to_left: first added is rightmost.
        let label = crate::app::tfmt(
            &app.t("dup.delete_selected"),
            &[
                &group_digits(n_ticked.0 as u64),
                &format_size(n_ticked.1, unit),
            ],
        );
        ui.add_enabled_ui(n_ticked.0 > 0, |ui| {
            if widgets::icon_button_tint(ui, p, Icon::Trash, &label, p.bad_c()).clicked() {
                del_dups = true;
            }
        });
        let cur = app.t(rule_key(&app.dups.rule));
        egui::ComboBox::from_id_salt("keep_rule")
            .selected_text(
                RichText::new(format!("{}: {}", app.t("dup.keeper_rule"), cur))
                    .font(fonts::semibold(13.0)),
            )
            .show_ui(ui, |ui| {
                for r in [KeepRule::Newest, KeepRule::Oldest, KeepRule::ShortestPath] {
                    if ui
                        .selectable_label(app.dups.rule == r, app.t(rule_key(&r)))
                        .clicked()
                    {
                        apply_rule = Some(r);
                    }
                }
            });
    });
    if del_dups {
        let items = app.dups.ticked_items();
        let shift = ui.input(|i| i.modifiers.shift);
        app.ask_delete(items, shift);
    }
    if let Some(r) = apply_rule {
        app.dups.rule = r.clone();
        let sources = app.dups.sources.clone();
        if let Some(res) = &mut app.dups.result {
            res.apply_keep_rule(&r, &sources);
        }
        app.dups.reset_checks();
    }

    let Some(tree) = tree else {
        super::empty_state(ui, app);
        return;
    };

    // Criteria card.
    let mut start = false;
    let mut stop = false;
    widgets::card(p)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.label(
                    RichText::new(app.t("dup.criteria"))
                        .font(fonts::bold(13.0))
                        .color(p.ink_c()),
                );
                let l_content = app.t("dup.same_content");
                let l_size = app.t("dup.same_size");
                let l_name = app.t("dup.same_name");
                let l_date = app.t("dup.same_date");
                let l_sim = app.t("dup.similar_name");
                let l_empty = app.t("dup.skip_empty");
                let l_case = app.t("dup.case_sensitive");
                let d = &mut app.dups;
                let content = check_row(ui, p, d.criteria.content.is_some(), &l_content);
                d.criteria.content =
                    content.then_some(d.criteria.content.unwrap_or(HashKind::Blake3));
                d.criteria.same_size = check_row(ui, p, d.criteria.same_size, &l_size);
                d.criteria.same_name = check_row(ui, p, d.criteria.same_name, &l_name);
                d.criteria.same_date = check_row(ui, p, d.criteria.same_date, &l_date);
                d.similar = check_row(ui, p, d.similar, &l_sim);
                d.criteria.similar_name = d.similar.then_some(d.criteria.similar_name.unwrap_or(0));
                d.criteria.skip_empty = check_row(ui, p, d.criteria.skip_empty, &l_empty);
                d.criteria.case_sensitive = check_row(ui, p, d.criteria.case_sensitive, &l_case);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if let Some(pr) = &app.dups.progress {
                    ui.label(
                        RichText::new(app.t(stage_key(pr.stage)))
                            .font(fonts::semibold(12.5))
                            .color(p.mute_c()),
                    );
                    let (r, _) = ui.allocate_exact_size(vec2(240.0, 9.0), Sense::hover());
                    let f = if pr.total > 0 {
                        pr.done as f32 / pr.total as f32
                    } else {
                        0.0
                    };
                    widgets::meter(ui, p, r, f, p.accent_c());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if app.dups.is_running() {
                        if widgets::danger_button(ui, p, &format!("■ {}", app.t("action.stop")))
                            .clicked()
                        {
                            stop = true;
                        }
                    } else if widgets::primary_button(ui, p, &app.t("dup.search")).clicked() {
                        start = true;
                    }
                });
            });
            if app.dups.error.is_some() {
                ui.label(
                    RichText::new(app.t("dup.need_criteria"))
                        .font(fonts::semibold(12.5))
                        .color(p.bad_c()),
                );
            }
        });
    if stop {
        app.dups.handle = None;
        app.dups.progress = None;
    }
    if start {
        let flt = app.filter.filter.clone();
        app.dups.start(tree.clone(), flt);
    }
    ui.add_space(12.0);

    // KPI row.
    let (groups, in_groups, secs) = app.dups.result.as_ref().map_or((0, 0, 0.0), |r| {
        (
            r.groups.len() as u64,
            r.files_in_groups,
            r.elapsed.as_secs_f64(),
        )
    });
    let w = (ui.available_width() - 3.0 * 12.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        widgets::kpi(
            ui,
            p,
            w,
            &app.t("dup.groups"),
            &group_digits(groups),
            None,
            None,
        );
        widgets::kpi(
            ui,
            p,
            w,
            &app.t("dup.files_in_groups"),
            &group_digits(in_groups),
            None,
            None,
        );
        widgets::kpi(
            ui,
            p,
            w,
            &app.t("dup.reclaimable"),
            &format_size(n_ticked.1, unit),
            Some(p.warn_c()),
            Some(p.warn_c()),
        );
        widgets::kpi(
            ui,
            p,
            w,
            &app.t("status.elapsed"),
            &format!("{secs:.1} s"),
            None,
            None,
        );
    });
    ui.add_space(12.0);

    let Some(res) = app.dups.result.as_ref() else {
        return;
    };
    // Heights are known up front, so only the groups in view are drawn.
    let heights: Vec<f32> = res
        .groups
        .iter()
        .map(|g| GROUP_HEAD + FILE_ROW * g.files.len() as f32 + GROUP_GAP)
        .collect();
    let mut toggles: Vec<(usize, usize)> = Vec::new();
    let mut make_keeper: Vec<(usize, usize)> = Vec::new();
    let total_h: f32 = heights.iter().sum();
    let checked = &app.dups.checked;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, view| {
            ui.set_height(total_h);
            let mut y = 0.0;
            for (gi, g) in res.groups.iter().enumerate() {
                let h = heights[gi];
                if y + h < view.top() || y > view.bottom() {
                    y += h;
                    continue;
                }
                let origin = ui.min_rect().min + vec2(0.0, y);
                let rect = Rect::from_min_size(origin, vec2(ui.available_width(), h - GROUP_GAP));
                draw_group(
                    ui,
                    p,
                    rect,
                    gi,
                    g,
                    &tree,
                    checked,
                    unit,
                    lang,
                    &app.t("dup.keeper"),
                    &mut toggles,
                    &mut make_keeper,
                    |k, a| crate::app::tfmt(&app.t(k), a),
                );
                y += h;
            }
        });
    for (gi, fi) in toggles {
        let g = &res.groups[gi];
        if app.dups.checked.contains(&(gi, fi)) {
            app.dups.checked.remove(&(gi, fi));
        } else {
            // At least one file in the group must stay unticked.
            let others_unticked =
                (0..g.files.len()).any(|j| j != fi && !app.dups.checked.contains(&(gi, j)));
            if others_unticked {
                app.dups.checked.insert((gi, fi));
            }
        }
    }
    for (gi, fi) in make_keeper {
        let old = app.dups.result.as_ref().map(|r| r.groups[gi].keeper);
        if let (Some(r), Some(old)) = (app.dups.result.as_mut(), old) {
            r.groups[gi].keeper = fi;
            app.dups.checked.remove(&(gi, fi));
            app.dups.checked.insert((gi, old));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_group(
    ui: &mut egui::Ui,
    p: &Palette,
    rect: Rect,
    gi: usize,
    g: &golfdisk_core::dupes::DupGroup,
    tree: &golfdisk_core::scan::ScanTree,
    checked: &HashSet<(usize, usize)>,
    unit: golfdisk_core::units::UnitMode,
    lang: golfdisk_core::i18n::Lang,
    keep_label: &str,
    toggles: &mut Vec<(usize, usize)>,
    make_keeper: &mut Vec<(usize, usize)>,
    t: impl Fn(&str, &[&str]) -> String,
) {
    let rr = CornerRadius::same(theme::RADIUS_CARD);
    ui.painter().rect_filled(rect, rr, p.panel_c());
    ui.painter()
        .rect_stroke(rect, rr, Stroke::new(1.0, p.line_c()), StrokeKind::Inside);
    let first = &g.files[0];
    let name = tree.node(first.r.id).name.to_string();
    let cy = rect.top() + GROUP_HEAD / 2.0;
    icons::paint(
        ui.painter(),
        pos2(rect.left() + 20.0, cy),
        p.accent_c(),
        Icon::Dups,
    );
    let nm = ui.painter().text(
        pos2(rect.left() + 38.0, cy),
        Align2::LEFT_CENTER,
        name,
        fonts::bold(14.0),
        p.ink_c(),
    );
    ui.painter().text(
        pos2(nm.right() + 12.0, cy),
        Align2::LEFT_CENTER,
        t(
            "dup.each_file",
            &[&g.files.len().to_string(), &format_size(first.size, unit)],
        ),
        fonts::semibold(13.0),
        p.mute_c(),
    );
    ui.painter().text(
        pos2(rect.right() - 14.0, cy),
        Align2::RIGHT_CENTER,
        t("dup.reclaim_n", &[&format_size(g.reclaimable(), unit)]),
        fonts::bold(13.0),
        p.warn_c(),
    );
    ui.painter().hline(
        rect.x_range(),
        rect.top() + GROUP_HEAD,
        Stroke::new(1.0, p.line_c()),
    );
    for (fi, f) in g.files.iter().enumerate() {
        let top = rect.top() + GROUP_HEAD + fi as f32 * FILE_ROW;
        let row = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), FILE_ROW));
        let on = checked.contains(&(gi, fi));
        if on {
            ui.painter().rect_filled(
                row.shrink2(vec2(1.0, 0.0)),
                CornerRadius::ZERO,
                p.accent_sk(),
            );
        }
        if fi > 0 {
            ui.painter()
                .hline(rect.x_range(), top, Stroke::new(1.0, p.line_c()));
        }
        let cb = Rect::from_min_size(row.min, vec2(36.0, FILE_ROW));
        if checkbox(ui, p, cb, ui.scope_id().with(("dupcb", gi, fi)), on) {
            toggles.push((gi, fi));
        }
        let path = tree.path(f.r.id).to_string_lossy().into_owned();
        ui.painter().text(
            pos2(row.left() + 40.0, row.center().y),
            Align2::LEFT_CENTER,
            path,
            fonts::semibold(13.0),
            p.ink_c(),
        );
        let date = fmt::date(f.modified, lang);
        let keep_w = 70.0;
        let dx = row.right() - 14.0 - keep_w - 10.0;
        ui.painter().text(
            pos2(dx, row.center().y),
            Align2::RIGHT_CENTER,
            date,
            fonts::semibold(13.0),
            p.mute_c(),
        );
        let kr = Rect::from_min_size(
            pos2(row.right() - 14.0 - keep_w, row.center().y - 10.0),
            vec2(keep_w, 20.0),
        );
        if fi == g.keeper {
            ui.painter()
                .rect_filled(kr, CornerRadius::same(theme::RADIUS_CTRL), p.tint(p.ok));
            ui.painter().text(
                kr.center(),
                Align2::CENTER_CENTER,
                keep_label,
                fonts::bold(11.0),
                p.ok_c(),
            );
        } else {
            let resp = ui.interact(kr, ui.scope_id().with(("keepbtn", gi, fi)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_stroke(
                    kr,
                    CornerRadius::same(theme::RADIUS_CTRL),
                    Stroke::new(1.0, p.ok_c()),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    kr.center(),
                    Align2::CENTER_CENTER,
                    keep_label,
                    fonts::semibold(11.0),
                    p.ok_c(),
                );
            }
            if resp.clicked() {
                make_keeper.push((gi, fi));
            }
        }
    }
}
