//! File search page (T-U4): every file of the last scan, virtual table, multi-select.

use super::common::{cell_text, checkbox, hairline, header_label, ROW_H};
use crate::app::GolfDiskApp;
use crate::icons::{self, Icon};
use crate::widgets;
use crate::{fmt, fonts};
use eframe::egui;
use egui::{pos2, vec2, Align2, Margin, RichText, Sense};
use egui_extras::{Column, TableBuilder};
use golfdisk_core::filter::Filter;
use golfdisk_core::scan::{NodeId, ScanTree, F_REMOVED};
use golfdisk_core::units::format_size;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortCol {
    Name,
    Folder,
    Size,
    Allocated,
    Wasted,
    Type,
    Modified,
    Accessed,
}

/// What the cached `shown` list was built from.
type BuildKey = (
    u64,
    String,
    Option<String>,
    Option<(u64, u64)>,
    SortCol,
    bool,
    Filter,
);

pub struct SearchState {
    /// Free-text filter on the file name (case-insensitive).
    pub query: String,
    /// Only this extension (lower case, no dot). Set by the file-types page.
    pub ext: Option<String>,
    /// Only files with `lo <= size < hi`. Set by the size-range page.
    pub size_range: Option<(u64, u64)>,
    pub sort: SortCol,
    pub asc: bool,
    pub selected: HashSet<NodeId>,
    anchor: Option<usize>,
    shown: Vec<NodeId>,
    built_for: Option<BuildKey>,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            ext: None,
            size_range: None,
            sort: SortCol::Size,
            asc: false,
            selected: HashSet::new(),
            anchor: None,
            shown: Vec::new(),
            built_for: None,
        }
    }
}

impl SearchState {
    /// Files shown now, in table order.
    pub fn shown_ids(&self) -> &[NodeId] {
        &self.shown
    }

    /// Forget everything tied to the previous tree (filters stay).
    pub fn reset_tree(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.shown.clear();
        self.built_for = None;
    }

    fn rebuild(&mut self, tree: &ScanTree, generation: u64, filter: &Filter) {
        let key = (
            generation,
            self.query.clone(),
            self.ext.clone(),
            self.size_range,
            self.sort,
            self.asc,
            filter.clone(),
        );
        if self.built_for.as_ref() == Some(&key) {
            return;
        }
        let mut f = filter.clone();
        if !self.query.trim().is_empty() {
            f.name_contains = self.query.trim().to_owned();
        }
        let mut ids: Vec<NodeId> = golfdisk_core::filter::search(tree, 0, &f)
            .into_iter()
            .filter(|&id| {
                let n = tree.node(id);
                if n.is_dir() || n.flags & F_REMOVED != 0 {
                    return false;
                }
                if let Some((lo, hi)) = self.size_range {
                    if n.size < lo || n.size >= hi {
                        return false;
                    }
                }
                self.ext.as_ref().is_none_or(|e| n.extension() == *e)
            })
            .collect();
        match self.sort {
            SortCol::Name => ids.sort_by_cached_key(|&i| tree.node(i).name.to_lowercase()),
            SortCol::Folder => ids.sort_by_cached_key(|&i| {
                tree.path(tree.node(i).parent)
                    .to_string_lossy()
                    .to_lowercase()
            }),
            SortCol::Size => ids.sort_by_key(|&i| tree.node(i).size),
            SortCol::Allocated => ids.sort_by_key(|&i| tree.node(i).allocated),
            SortCol::Wasted => ids.sort_by_key(|&i| tree.node(i).wasted()),
            SortCol::Type => ids.sort_by_cached_key(|&i| tree.node(i).extension()),
            SortCol::Modified => ids.sort_by_key(|&i| tree.node(i).modified),
            SortCol::Accessed => ids.sort_by_key(|&i| tree.node(i).accessed),
        }
        // Everything above sorted ascending; `asc == false` flips it.
        if !self.asc {
            ids.reverse();
        }
        // Never keep a selection the user can no longer see.
        let visible: HashSet<NodeId> = ids.iter().copied().collect();
        self.selected.retain(|id| visible.contains(id));
        self.shown = ids;
        self.anchor = None;
        self.built_for = Some(key);
    }
}

pub fn show(app: &mut GolfDiskApp, ui: &mut egui::Ui) {
    let p = app.pal();
    let title = app.t("nav.search");
    let sub = app.t("page.search.sub");
    let tree = app.scan.tree.clone();
    let n_sel = app.search.selected.len();
    let mut query = std::mem::take(&mut app.search.query);

    let mut op_act: Option<golfdisk_core::ops::OpKind> = None;
    widgets::page_header(ui, p, &title, &sub, |ui| {
        // right_to_left: first added is rightmost.
        let del = format!("{} ({})", app.t("action.delete_selected"), n_sel);
        ui.add_enabled_ui(n_sel > 0, |ui| {
            if widgets::icon_button_tint(ui, p, Icon::Trash, &del, p.bad_c()).clicked() {
                op_act = Some(golfdisk_core::ops::OpKind::Recycle);
            }
            if widgets::icon_button(ui, p, Icon::Move, &app.t("action.move_to")).clicked() {
                op_act = Some(golfdisk_core::ops::OpKind::Move);
            }
            if widgets::icon_button(ui, p, Icon::Copy, &app.t("action.copy_to")).clicked() {
                op_act = Some(golfdisk_core::ops::OpKind::Copy);
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut query)
                .hint_text(app.t("search.placeholder"))
                .desired_width(220.0)
                .margin(Margin::symmetric(10, 6))
                .font(fonts::semibold(13.5)),
        );
    });
    app.search.query = query;
    if let Some(kind) = op_act {
        let mut ids: Vec<_> = app.search.selected.iter().copied().collect();
        ids.sort_unstable();
        let items = app.items_of(ids);
        if kind == golfdisk_core::ops::OpKind::Recycle {
            let shift = ui.input(|i| i.modifiers.shift);
            app.ask_delete(items, shift);
        } else {
            app.ask_transfer(kind, items);
        }
    }

    let Some(tree) = tree else {
        let msg = if app.scan.is_scanning() {
            app.t("status.scanning")
        } else {
            app.t("state.no_scan")
        };
        widgets::card(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(msg)
                        .font(fonts::semibold(14.0))
                        .color(p.mute_c()),
                )
            });
            ui.add_space(24.0);
        });
        return;
    };
    super::filterbar::show(ui, app);
    // Chips for filters set from the types / sizes pages, each with a clear button.
    if app.search.ext.is_some() || app.search.size_range.is_some() {
        ui.horizontal(|ui| {
            let mut chips = Vec::new();
            if let Some(e) = &app.search.ext {
                let name = if e.is_empty() {
                    app.t("types.no_ext")
                } else {
                    format!(".{e}")
                };
                chips.push((0, format!("{}: {}", app.t("col.type"), name)));
            }
            if let Some((lo, hi)) = app.search.size_range {
                let unit = app.settings.unit;
                let top = if hi == u64::MAX {
                    "∞".to_owned()
                } else {
                    format_size(hi, unit)
                };
                chips.push((
                    1,
                    format!("{}: {} – {}", app.t("col.size"), format_size(lo, unit), top),
                ));
            }
            for (kind, text) in chips {
                if widgets::icon_button(ui, p, Icon::Close, &text).clicked() {
                    if kind == 0 {
                        app.search.ext = None;
                    } else {
                        app.search.size_range = None;
                    }
                }
            }
        });
        ui.add_space(8.0);
    }
    let flt = app.filter.filter.clone();
    app.search.rebuild(&tree, app.scan.generation, &flt);
    let total = app.search.shown.len();

    // Card behind the table.
    let outer = ui.available_rect_before_wrap();
    let rr = egui::CornerRadius::same(crate::theme::RADIUS_CARD);
    ui.painter().rect_filled(outer, rr, p.panel_c());
    ui.painter().rect_stroke(
        outer,
        rr,
        egui::Stroke::new(1.0, p.line_c()),
        egui::StrokeKind::Inside,
    );

    let unit = app.settings.unit;
    let lang = app.settings.lang;
    let st = std::mem::take(&mut app.search);
    let mut sort_click: Option<SortCol> = None;
    let mut row_click: Option<(usize, egui::Modifiers)> = None;
    let mut toggle: Option<(usize, NodeId)> = None;
    let mut select_all: Option<bool> = None;
    let mut open_row: Option<NodeId> = None;
    let mut copy_path: Option<NodeId> = None;
    let all_on = total > 0 && st.selected.len() == total;
    let show_acc = ui.available_width() >= 1100.0;

    ui.spacing_mut().item_spacing.x = 0.0;
    let table = TableBuilder::new(ui)
        .id_salt("search_table")
        .striped(false)
        .resizable(false)
        .sense(Sense::click())
        .cell_margin(Margin::symmetric(8, 0))
        .column(Column::exact(20.0))
        .column(Column::remainder().at_least(100.0).clip(true))
        .column(Column::remainder().at_least(100.0).clip(true))
        .column(Column::exact(84.0))
        .column(Column::exact(84.0))
        .column(Column::exact(76.0))
        .column(Column::exact(48.0))
        .column(Column::exact(84.0))
        .columns(Column::exact(94.0), usize::from(show_acc));
    #[cfg(feature = "test-hooks")]
    let table = match app.th.scroll_offset(crate::app::Page::Search) {
        Some(o) => table.vertical_scroll_offset(o),
        None => table,
    };
    table
        .header(30.0, |mut h| {
            h.col(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                if checkbox(ui, p, rect, ui.scope_id().with("all"), all_on) {
                    select_all = Some(!all_on);
                }
            });
            let mut head = |h: &mut egui_extras::TableRow<'_, '_>,
                            label: String,
                            col: SortCol,
                            right: bool| {
                h.col(|ui| {
                    if header_label(ui, p, &label, st.sort == col, st.asc, right) {
                        sort_click = Some(col);
                    }
                });
            };
            head(&mut h, app.t("col.name"), SortCol::Name, false);
            head(&mut h, app.t("col.folder"), SortCol::Folder, false);
            head(&mut h, app.t("col.size"), SortCol::Size, true);
            head(&mut h, app.t("col.allocated"), SortCol::Allocated, true);
            head(&mut h, app.t("col.wasted"), SortCol::Wasted, true);
            head(&mut h, app.t("col.type"), SortCol::Type, false);
            head(&mut h, app.t("col.modified"), SortCol::Modified, false);
            if show_acc {
                head(&mut h, app.t("col.accessed"), SortCol::Accessed, false);
            }
        })
        .body(|body| {
            body.rows(ROW_H, total, |mut row| {
                let idx = row.index();
                let id = st.shown[idx];
                let n = tree.node(id);
                let on = st.selected.contains(&id);
                row.set_selected(on);
                row.col(|ui| {
                    hairline(ui, p);
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                    if checkbox(ui, p, rect, ui.scope_id().with(("c", idx)), on) {
                        toggle = Some((idx, id));
                    }
                });
                row.col(|ui| {
                    hairline(ui, p);
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                    icons::paint(
                        ui.painter(),
                        pos2(rect.left() + 8.0, rect.center().y),
                        p.mute_c(),
                        Icon::File,
                    );
                    ui.painter().text(
                        pos2(rect.left() + 24.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        &*n.name,
                        fonts::semibold(13.0),
                        p.ink_c(),
                    );
                });
                let folder = tree.path(n.parent).to_string_lossy().into_owned();
                cell_text(&mut row, p, &folder, p.mute_c(), false);
                cell_text(&mut row, p, &format_size(n.size, unit), p.ink_c(), true);
                cell_text(
                    &mut row,
                    p,
                    &format_size(n.allocated, unit),
                    p.mute_c(),
                    true,
                );
                cell_text(
                    &mut row,
                    p,
                    &format_size(n.wasted(), unit),
                    p.mute_c(),
                    true,
                );
                cell_text(&mut row, p, &n.extension().to_uppercase(), p.ink_c(), false);
                cell_text(&mut row, p, &fmt::date(n.modified, lang), p.mute_c(), false);
                if show_acc {
                    cell_text(&mut row, p, &fmt::date(n.accessed, lang), p.mute_c(), false);
                }
                let resp = row.response();
                if resp.clicked() {
                    row_click = Some((idx, resp.ctx.input(|i| i.modifiers)));
                }
                if resp.double_clicked() {
                    open_row = Some(id);
                }
                resp.context_menu(|ui| {
                    if ui.button(app.t("action.open_explorer")).clicked() {
                        open_row = Some(id);
                        ui.close();
                    }
                    if ui.button(app.t("action.copy_path")).clicked() {
                        copy_path = Some(id);
                        ui.close();
                    }
                });
            });
        });

    app.search = st;
    if let Some(c) = sort_click {
        if app.search.sort == c {
            app.search.asc = !app.search.asc;
        } else {
            app.search.sort = c;
            app.search.asc = matches!(c, SortCol::Name | SortCol::Folder | SortCol::Type);
        }
    }
    if let Some(on) = select_all {
        app.search.selected = if on {
            app.search.shown.iter().copied().collect()
        } else {
            HashSet::new()
        };
    }
    if let Some((idx, id)) = toggle {
        if !app.search.selected.remove(&id) {
            app.search.selected.insert(id);
        }
        app.search.anchor = Some(idx);
    }
    if let Some((idx, m)) = row_click {
        let st = &mut app.search;
        if m.shift && st.anchor.is_some() {
            let a = st.anchor.unwrap_or(idx);
            let (lo, hi) = (a.min(idx), a.max(idx));
            if !m.command {
                st.selected.clear();
            }
            st.selected.extend(st.shown[lo..=hi].iter().copied());
        } else if m.command {
            let id = st.shown[idx];
            if !st.selected.remove(&id) {
                st.selected.insert(id);
            }
            st.anchor = Some(idx);
        } else {
            st.selected.clear();
            st.selected.insert(st.shown[idx]);
            st.anchor = Some(idx);
        }
    }
    if let Some(id) = open_row {
        // Read-only: reveal the file in Explorer.
        let _ = std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", tree.path(id).display()))
            .spawn();
    }
    if let Some(id) = copy_path {
        ui.ctx()
            .copy_text(tree.path(id).to_string_lossy().into_owned());
    }
}
