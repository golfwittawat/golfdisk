//! Folder sizes page (T-U3): virtual tree table, breadcrumb, side chart.

use super::common::{cell_text, hairline, header_label, paint_chevron, ROW_H};
use crate::app::GolfDiskApp;
use crate::icons::{self, Icon};
use crate::theme::{self, Palette};
use crate::widgets;
use crate::{fmt, fonts};
use eframe::egui;
use egui::{pos2, vec2, Align2, CornerRadius, Margin, Rect, RichText, Sense, Stroke};
use egui_extras::{Column, TableBuilder};
use golfdisk_core::filter::{aggregate, Agg, Compiled, Filter};
use golfdisk_core::i18n::fmt as tfmt;
use golfdisk_core::scan::{NodeId, ScanTree, F_REMOVED};
use golfdisk_core::units::{format_size, group_digits};
use std::collections::HashSet;

const SIDE_W: f32 = 320.0;
const GAP: f32 = 14.0;
const INDENT: f32 = 22.0;
const TOP_N: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Node(NodeId),
    /// "(files in this folder)": the files sitting directly in the folder.
    FilesHere(NodeId),
}

#[derive(Clone, Copy, Debug)]
struct Row {
    kind: Kind,
    depth: u16,
    /// Position among its siblings (colors the bar).
    rank: u16,
    parent: NodeId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortCol {
    Name,
    Size,
    Allocated,
    Files,
    Pct,
    Modified,
}

/// Numbers shown for one row.
#[derive(Clone, Copy, Default)]
struct Cells {
    size: u64,
    allocated: u64,
    files: u64,
    modified: i64,
}

pub struct FoldersState {
    /// Folder the table is rooted at (double-click drills in, breadcrumb goes back).
    pub view_root: NodeId,
    pub expanded: HashSet<NodeId>,
    pub selected: Option<Kind>,
    pub sort: SortCol,
    pub asc: bool,
    /// Side chart: false = by size, true = by file count.
    pub chart_files: bool,
    /// Active filter totals per node (None = no filter).
    agg: Option<Vec<Agg>>,
    compiled: Option<Compiled>,
    applied: Option<(u64, Filter)>,
    rows: Vec<Row>,
    built_for: Option<(u64, NodeId, SortCol, bool, u64)>,
    version: u64,
}

impl Default for FoldersState {
    fn default() -> Self {
        Self {
            view_root: 0,
            expanded: HashSet::from([0]),
            selected: None,
            sort: SortCol::Size,
            asc: false,
            chart_files: false,
            agg: None,
            compiled: None,
            applied: None,
            rows: Vec::new(),
            built_for: None,
            version: 0,
        }
    }
}

impl FoldersState {
    /// Forget everything tied to the previous tree.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn touch(&mut self) {
        self.version += 1;
    }

    fn drill(&mut self, id: NodeId) {
        self.view_root = id;
        self.expanded.clear();
        self.expanded.insert(id);
        self.selected = None;
        self.touch();
    }

    /// Show `levels` levels below the view root.
    fn expand_levels(&mut self, tree: &ScanTree, levels: u16) {
        self.expanded.clear();
        let mut frontier = vec![self.view_root];
        for _ in 0..levels {
            let mut next = Vec::new();
            for id in frontier {
                self.expanded.insert(id);
                next.extend(tree.live_children(id).filter(|&c| tree.node(c).is_dir()));
            }
            frontier = next;
        }
        self.touch();
    }

    pub fn expand_all(&mut self, tree: &ScanTree) {
        self.expanded.clear();
        let mut stack = vec![self.view_root];
        while let Some(id) = stack.pop() {
            self.expanded.insert(id);
            stack.extend(tree.live_children(id).filter(|&c| tree.node(c).is_dir()));
        }
        self.touch();
    }

    /// Bring the per-node totals in line with the active filter (cheap when unchanged).
    pub fn apply_filter(&mut self, tree: &ScanTree, generation: u64, filter: &Filter) {
        if self.applied.as_ref().map(|(g, f)| (*g, f)) == Some((generation, filter)) {
            return;
        }
        if filter.is_empty() {
            self.agg = None;
            self.compiled = None;
        } else {
            self.agg = Some(aggregate(tree, filter));
            self.compiled = Some(filter.compile());
        }
        self.applied = Some((generation, filter.clone()));
        self.touch();
    }

    /// Rows the table shows right now.
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn filtering(&self) -> bool {
        self.agg.is_some()
    }

    /// Files that sit directly in `id` and pass the filter: (count, size, allocated).
    fn direct(&self, tree: &ScanTree, id: NodeId) -> (u64, u64, u64) {
        let Some(c) = &self.compiled else {
            return tree.direct_files(id);
        };
        let (mut n, mut s, mut a) = (0, 0, 0);
        for f in tree.children_nodes(id) {
            if !f.is_dir() && f.flags & F_REMOVED == 0 && c.matches(f) {
                n += 1;
                s += f.size;
                a += f.allocated;
            }
        }
        (n, s, a)
    }

    fn cells(&self, tree: &ScanTree, kind: Kind) -> Cells {
        match kind {
            Kind::Node(id) => {
                let n = tree.node(id);
                if let Some(agg) = &self.agg {
                    let a = agg[id as usize];
                    return Cells {
                        size: a.size,
                        allocated: a.allocated,
                        files: a.files,
                        modified: n.modified,
                    };
                }
                Cells {
                    size: n.size,
                    allocated: n.allocated,
                    files: if n.is_dir() { n.files as u64 } else { 1 },
                    modified: n.modified,
                }
            }
            Kind::FilesHere(id) => {
                let (c, s, a) = self.direct(tree, id);
                Cells {
                    size: s,
                    allocated: a,
                    files: c,
                    modified: 0,
                }
            }
        }
    }

    fn rebuild(&mut self, tree: &ScanTree, generation: u64) {
        let key = (
            generation,
            self.view_root,
            self.sort,
            self.asc,
            self.version,
        );
        if self.built_for == Some(key) {
            return;
        }
        self.rows.clear();
        self.rows.push(Row {
            kind: Kind::Node(self.view_root),
            depth: 0,
            rank: 0,
            parent: self.view_root,
        });
        if self.expanded.contains(&self.view_root) {
            self.push_children(tree, self.view_root, 1);
        }
        self.built_for = Some(key);
    }

    fn sorted_children(&self, tree: &ScanTree, parent: NodeId) -> Vec<Kind> {
        let mut items: Vec<Kind> = tree
            .live_children(parent)
            .filter(|&c| tree.node(c).is_dir())
            .filter(|&c| self.agg.as_ref().is_none_or(|a| a[c as usize].files > 0))
            .map(Kind::Node)
            .collect();
        if self.direct(tree, parent).0 > 0 {
            items.push(Kind::FilesHere(parent));
        }
        let key = |k: &Kind| -> (u64, i64) {
            let c = self.cells(tree, *k);
            match self.sort {
                SortCol::Size | SortCol::Pct => (c.size, 0),
                SortCol::Allocated => (c.allocated, 0),
                SortCol::Files => (c.files, 0),
                SortCol::Modified => (0, c.modified),
                SortCol::Name => (0, 0),
            }
        };
        if self.sort == SortCol::Name {
            items.sort_by_cached_key(|k| match k {
                Kind::Node(id) => (1u8, tree.node(*id).name.to_lowercase()),
                Kind::FilesHere(_) => (0u8, String::new()),
            });
        } else {
            items.sort_by_cached_key(key);
        }
        // Largest first is the natural order for numbers.
        let numeric_desc = self.sort != SortCol::Name;
        if numeric_desc != self.asc {
            items.reverse();
        }
        items
    }

    fn push_children(&mut self, tree: &ScanTree, parent: NodeId, depth: u16) {
        let items = self.sorted_children(tree, parent);
        for (i, k) in items.into_iter().enumerate() {
            self.rows.push(Row {
                kind: k,
                depth,
                rank: i as u16,
                parent,
            });
            if let Kind::Node(id) = k {
                if self.expanded.contains(&id) {
                    self.push_children(tree, id, depth + 1);
                }
            }
        }
    }
}

fn row_name(app: &GolfDiskApp, tree: &ScanTree, kind: Kind) -> String {
    match kind {
        Kind::Node(id) => {
            let n = tree.node(id);
            n.name.to_string()
        }
        Kind::FilesHere(_) => app.t("folder.files_here"),
    }
}

fn path_of(tree: &ScanTree, kind: Kind) -> std::path::PathBuf {
    match kind {
        Kind::Node(id) | Kind::FilesHere(id) => tree.path(id),
    }
}

pub fn show(app: &mut GolfDiskApp, ui: &mut egui::Ui) {
    let p = app.pal();
    let title = app.t("nav.folders");
    let sub = app.t("page.folders.sub");
    let tree = app.scan.tree.clone();

    let mut action: Option<Act> = None;
    widgets::page_header(ui, p, &title, &sub, |ui| {
        if tree.is_none() {
            return;
        }
        // right_to_left: last added is leftmost; add in reverse of the visual order.
        for n in [3u16, 2, 1] {
            if widgets::button(ui, p, &tfmt(&app.t("level.n"), &[&n.to_string()])).clicked() {
                action = Some(Act::Levels(n));
            }
        }
        if widgets::button(ui, p, &app.t("action.expand_all")).clicked() {
            action = Some(Act::ExpandAll);
        }
        if widgets::button(ui, p, &app.t("action.collapse_all")).clicked() {
            action = Some(Act::Collapse);
        }
    });

    let Some(tree) = tree else {
        empty_state(ui, app);
        return;
    };
    match action {
        Some(Act::Levels(n)) => app.folders.expand_levels(&tree, n),
        Some(Act::ExpandAll) => app.folders.expand_all(&tree),
        Some(Act::Collapse) => {
            let v = app.folders.view_root;
            app.folders.expanded.clear();
            app.folders.expanded.insert(v);
            app.folders.touch();
        }
        None => {}
    }
    super::filterbar::show(ui, app);
    let flt = app.filter.filter.clone();
    app.folders.apply_filter(&tree, app.scan.generation, &flt);
    app.folders.rebuild(&tree, app.scan.generation);

    breadcrumb(ui, app, &tree);

    let full = ui.available_rect_before_wrap();
    let left = Rect::from_min_max(
        full.min,
        pos2(
            (full.right() - SIDE_W - GAP).max(full.left() + 400.0),
            full.bottom(),
        ),
    );
    let right = Rect::from_min_max(pos2(full.right() - SIDE_W, full.top()), full.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
        table(ui, app, &tree)
    });
    ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| side(ui, app, &tree));
    });
}

enum Act {
    Levels(u16),
    ExpandAll,
    Collapse,
}

fn empty_state(ui: &mut egui::Ui, app: &GolfDiskApp) {
    let p = app.pal();
    widgets::card(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add_space(24.0);
        let msg = if app.scan.is_scanning() {
            app.t("status.scanning")
        } else {
            app.t("state.no_scan")
        };
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(msg)
                    .font(fonts::semibold(14.0))
                    .color(p.mute_c()),
            );
        });
        ui.add_space(24.0);
    });
}

fn breadcrumb(ui: &mut egui::Ui, app: &mut GolfDiskApp, tree: &ScanTree) {
    let p = app.pal();
    let chain = tree.ancestors(app.folders.view_root);
    let mut go = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, id) in chain.iter().enumerate() {
            if i > 0 {
                ui.label(
                    RichText::new("›")
                        .font(fonts::semibold(13.0))
                        .color(p.mute_c()),
                );
            }
            let name = if i == 0 {
                tree.root_path
                    .to_string_lossy()
                    .trim_end_matches('\\')
                    .to_owned()
            } else {
                tree.node(*id).name.to_string()
            };
            let last = i + 1 == chain.len();
            let r = ui.add(
                egui::Label::new(
                    RichText::new(name)
                        .font(fonts::semibold(13.0))
                        .color(if last { p.ink_c() } else { p.accent_c() }),
                )
                .sense(Sense::click()),
            );
            if r.clicked() && !last {
                go = Some(*id);
            }
        }
    });
    ui.add_space(8.0);
    if let Some(id) = go {
        app.folders.drill(id);
    }
}

fn header_cell(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    col: SortCol,
    st: &mut FoldersState,
    right: bool,
) {
    if header_label(ui, p, label, st.sort == col, st.asc, right) {
        if st.sort == col {
            st.asc = !st.asc;
        } else {
            st.sort = col;
            st.asc = col == SortCol::Name;
        }
        st.touch();
    }
}

fn table(ui: &mut egui::Ui, app: &mut GolfDiskApp, tree: &ScanTree) {
    let p = app.pal();
    let unit = app.settings.unit;
    let lang = app.settings.lang;
    let rows_len = app.folders.rows.len();
    // The bar column only fits when the table is wide enough (about 1420 px window and up).
    let show_bar = ui.available_width() >= 800.0;

    // Card behind the table.
    let outer = ui.available_rect_before_wrap();
    ui.painter()
        .rect_filled(outer, CornerRadius::same(theme::RADIUS_CARD), p.panel_c());
    ui.painter().rect_stroke(
        outer,
        CornerRadius::same(theme::RADIUS_CARD),
        Stroke::new(1.0, p.line_c()),
        egui::StrokeKind::Inside,
    );

    let mut clicked: Option<Kind> = None;
    let mut dbl: Option<Kind> = None;
    let mut toggled: Option<NodeId> = None;
    let mut menu_act: Option<(Kind, MenuAct)> = None;
    let mut st = std::mem::take(&mut app.folders);

    egui::Frame::new().inner_margin(Margin::symmetric(0, 0)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let table = TableBuilder::new(ui)
            .id_salt("folders_table")
            .striped(false)
            .resizable(false)
            .sense(Sense::click())
            .cell_margin(Margin::symmetric(8, 0))
            .column(Column::remainder().at_least(150.0).clip(true))
            .columns(Column::exact(108.0), usize::from(show_bar))
            .column(Column::exact(84.0))
            .column(Column::exact(92.0))
            .column(Column::exact(54.0))
            .column(Column::exact(68.0))
            .column(Column::exact(84.0))
    ;
    #[cfg(feature = "test-hooks")]
    let table = match app.th.scroll_offset(crate::app::Page::Folders) {
        Some(o) => table.vertical_scroll_offset(o),
        None => table,
    };
    table
            .header(30.0, |mut h| {
                h.col(|ui| header_cell(ui, p, &app.t("col.folder"), SortCol::Name, &mut st, false));
                if show_bar {
                    h.col(|_| {});
                }
                h.col(|ui| header_cell(ui, p, &app.t("col.size"), SortCol::Size, &mut st, true));
                h.col(|ui| header_cell(ui, p, &app.t("col.allocated"), SortCol::Allocated, &mut st, true));
                h.col(|ui| header_cell(ui, p, &app.t("col.files"), SortCol::Files, &mut st, true));
                h.col(|ui| header_cell(ui, p, &app.t("col.pct_parent"), SortCol::Pct, &mut st, true));
                h.col(|ui| header_cell(ui, p, &app.t("col.modified"), SortCol::Modified, &mut st, false));
            })
            .body(|body| {
                body.rows(ROW_H, rows_len, |mut row| {
                    let row_idx = row.index();
                    let r = st.rows[row_idx];
                    let cells = st.cells(tree, r.kind);
                    let parent_size = st.cells(tree, Kind::Node(r.parent)).size.max(1);
                    let pct = if r.depth == 0 { 100.0 } else { cells.size as f64 * 100.0 / parent_size as f64 };
                    let selected = st.selected == Some(r.kind) || (st.selected.is_none() && r.depth == 0);
                    row.set_selected(selected);

                    // Name cell: indent, toggle, icon, name (painted by hand: no layout wrapping).
                    row.col(|ui| {
                        hairline(ui, p);
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                        let cy = rect.center().y;
                        let x0 = rect.left() + r.depth as f32 * INDENT;
                        let expandable = matches!(r.kind, Kind::Node(id) if tree.children_nodes(id).iter().any(|c| c.is_dir()));
                        if expandable {
                            let hit = Rect::from_center_size(pos2(x0 + 7.0, cy), vec2(18.0, ROW_H));
                            let open = matches!(r.kind, Kind::Node(id) if st.expanded.contains(&id));
                            paint_chevron(ui, hit.center(), open, p.mute_c());
                            if ui.interact(hit, ui.scope_id().with(("tw", row_idx)), Sense::click()).clicked() {
                                if let Kind::Node(id) = r.kind {
                                    toggled = Some(id);
                                }
                            }
                        }
                        icons::paint(
                            ui.painter(),
                            pos2(x0 + 14.0 + 12.0, cy),
                            if r.depth == 0 { p.accent_c() } else { p.dim_c() },
                            Icon::Folder,
                        );
                        let col = if matches!(r.kind, Kind::FilesHere(_)) { p.mute_c() } else { p.ink_c() };
                        ui.painter().text(
                            pos2(x0 + 14.0 + 28.0, cy),
                            Align2::LEFT_CENTER,
                            row_name(app, tree, r.kind),
                            fonts::semibold(13.0),
                            col,
                        );
                    });
                    if show_bar {
                    row.col(|ui| {
                        hairline(ui, p);
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                        let bar = Rect::from_min_size(pos2(rect.left(), rect.center().y - 3.5), vec2(108.0, 7.0));
                        widgets::meter(ui, p, bar, (pct / 100.0) as f32, Palette::chart(if r.depth == 0 { 0 } else { r.rank as usize }));
                    });
                    }
                    cell_text(&mut row, p, &format_size(cells.size, unit), p.ink_c(), true);
                    cell_text(&mut row, p, &format_size(cells.allocated, unit), p.mute_c(), true);
                    cell_text(&mut row, p, &group_digits(cells.files), p.ink_c(), true);
                    cell_text(&mut row, p, &format!("{pct:.1} %"), p.ink_c(), true);
                    cell_text(&mut row, p, &fmt::date(cells.modified, lang), p.mute_c(), false);

                    let resp = row.response();
                    if resp.clicked() {
                        clicked = Some(r.kind);
                    }
                    if resp.double_clicked() {
                        dbl = Some(r.kind);
                    }
                    resp.context_menu(|ui| {
                        if let Some(a) = context_items(ui, app, r.kind) {
                            menu_act = Some((r.kind, a));
                            ui.close();
                        }
                    });
                });
            });
    });
    app.folders = st;

    if let Some(k) = clicked {
        app.folders.selected = Some(k);
    }
    if let Some(id) = toggled {
        if !app.folders.expanded.remove(&id) {
            app.folders.expanded.insert(id);
        }
        app.folders.touch();
    }
    if let Some(Kind::Node(id)) = dbl {
        if tree.node(id).is_dir() && id != app.folders.view_root {
            app.folders.drill(id);
        }
    }
    if let Some((k, a)) = menu_act {
        run_menu(ui, app, tree, k, a);
    }
}

#[derive(Clone, Copy)]
enum MenuAct {
    Open,
    Explorer,
    CopyPath,
    Delete,
    Move,
    Copy,
}

fn context_items(ui: &mut egui::Ui, app: &GolfDiskApp, kind: Kind) -> Option<MenuAct> {
    let mut out = None;
    if matches!(kind, Kind::Node(_)) && ui.button(app.t("action.open")).clicked() {
        out = Some(MenuAct::Open);
    }
    if ui.button(app.t("action.open_explorer")).clicked() {
        out = Some(MenuAct::Explorer);
    }
    if ui.button(app.t("action.copy_path")).clicked() {
        out = Some(MenuAct::CopyPath);
    }
    // Never offered for the scan root or the "(files in this folder)" row.
    if matches!(kind, Kind::Node(id) if id != 0) {
        ui.separator();
        if ui.button(app.t("action.copy_to")).clicked() {
            out = Some(MenuAct::Copy);
        }
        if ui.button(app.t("action.move_to")).clicked() {
            out = Some(MenuAct::Move);
        }
        if ui.button(app.t("action.delete")).clicked() {
            out = Some(MenuAct::Delete);
        }
    }
    out
}

fn run_menu(ui: &egui::Ui, app: &mut GolfDiskApp, tree: &ScanTree, kind: Kind, act: MenuAct) {
    let path = path_of(tree, kind);
    match act {
        MenuAct::Open => {
            if let Kind::Node(id) = kind {
                app.folders.drill(id);
            }
        }
        MenuAct::Explorer => {
            let _ = std::process::Command::new("explorer.exe")
                .arg(&path)
                .spawn();
        }
        MenuAct::CopyPath => ui.ctx().copy_text(path.to_string_lossy().into_owned()),
        MenuAct::Delete | MenuAct::Move | MenuAct::Copy => {
            if let Kind::Node(id) = kind {
                let items = app.items_of([id]);
                match act {
                    MenuAct::Delete => {
                        let shift = ui.input(|i| i.modifiers.shift);
                        app.ask_delete(items, shift);
                    }
                    MenuAct::Move => app.ask_transfer(golfdisk_core::ops::OpKind::Move, items),
                    _ => app.ask_transfer(golfdisk_core::ops::OpKind::Copy, items),
                }
            }
        }
    }
}

fn side(ui: &mut egui::Ui, app: &mut GolfDiskApp, tree: &ScanTree) {
    let p = app.pal();
    let unit = app.settings.unit;
    // Chart subject: the selected folder, else the view root.
    let subject = match app.folders.selected {
        Some(Kind::Node(id)) if tree.node(id).is_dir() => id,
        Some(Kind::FilesHere(id)) => id,
        _ => app.folders.view_root,
    };
    let by_files = app.folders.chart_files;
    // (label, value for the chart, size for the legend)
    let mut parts: Vec<(String, f64, u64)> = Vec::new();
    for c in tree
        .live_children(subject)
        .filter(|&c| tree.node(c).is_dir())
    {
        let cc = app.folders.cells(tree, Kind::Node(c));
        if cc.files == 0 && app.folders.filtering() {
            continue;
        }
        parts.push((
            tree.node(c).name.to_string(),
            if by_files {
                cc.files as f64
            } else {
                cc.size as f64
            },
            cc.size,
        ));
    }
    let (fc, fs, _) = app.folders.direct(tree, subject);
    if fc > 0 {
        parts.push((
            app.t("folder.files_here"),
            if by_files { fc as f64 } else { fs as f64 },
            fs,
        ));
    }
    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
    if parts.len() > TOP_N + 1 {
        let rest = parts.split_off(TOP_N);
        let v: f64 = rest.iter().map(|x| x.1).sum();
        let s: u64 = rest.iter().map(|x| x.2).sum();
        parts.push((format!("+{}", rest.len()), v, s));
    }
    let total_v: f64 = parts.iter().map(|x| x.1).sum();
    let node = app.folders.cells(tree, Kind::Node(subject));

    widgets::card(p).show(ui, |ui| {
        ui.set_width(SIDE_W - 34.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(
            RichText::new(app.t("folder.chart_title"))
                .font(fonts::bold(15.0))
                .color(p.ink_c()),
        );
        let labels = [app.t("col.size"), app.t("col.files")];
        let labels_ref: Vec<&str> = labels.iter().map(String::as_str).collect();
        if let Some(i) = widgets::segmented(ui, p, &labels_ref, usize::from(by_files)) {
            app.folders.chart_files = i == 1;
        }
        let slices: Vec<(f64, egui::Color32)> = parts
            .iter()
            .enumerate()
            .map(|(i, x)| (x.1, Palette::chart(i)))
            .collect();
        let big = if by_files {
            group_digits(node.files)
        } else {
            format_size(node.size, unit)
        };
        ui.vertical_centered(|ui| {
            widgets::donut(ui, p, 200.0, &slices, &big, &app.t("folder.total"));
        });
        // Stacked bar.
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
        let rr = CornerRadius::same(theme::RADIUS_CTRL);
        ui.painter().rect_filled(bar, rr, p.line_c());
        let mut x = bar.left();
        for (i, part) in parts.iter().enumerate() {
            if total_v <= 0.0 {
                break;
            }
            let w = bar.width() * (part.1 / total_v) as f32;
            let seg = Rect::from_min_size(pos2(x, bar.top()), vec2(w, bar.height()));
            ui.painter()
                .rect_filled(seg, CornerRadius::ZERO, Palette::chart(i));
            x += w;
        }
        ui.add_space(4.0);
        for (i, part) in parts.iter().enumerate() {
            let value = if by_files {
                group_digits(part.1 as u64)
            } else {
                format_size(part.2, unit)
            };
            widgets::legend_row(ui, p, Palette::chart(i), &part.0, &value);
        }
    });
}
