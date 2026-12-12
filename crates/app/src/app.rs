//! Main window: top bar, left menu, status bar, page area.

use crate::icons::{self, Icon};
use crate::scanstate::ScanState;
use crate::theme::{self, Palette};
use crate::widgets;
use crate::{fonts, pages};
use eframe::egui;
use egui::{vec2, Align, CornerRadius, Frame, Layout, Margin, Panel, RichText, Sense, Stroke};
use golfdisk_core::drives::{list_drives, Drive};
pub use golfdisk_core::i18n::fmt as tfmt;
use golfdisk_core::i18n::{tr, Lang};
use golfdisk_core::scan::ScanOptions;
use golfdisk_core::settings::{Settings, Theme};
use golfdisk_core::units::{format_size, group_digits, UnitMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Drives,
    Folders,
    Search,
    Types,
    Sizes,
    Dups,
    Network,
    About,
}

impl Page {
    pub fn key(self) -> &'static str {
        match self {
            Page::Drives => "nav.drives",
            Page::Folders => "nav.folders",
            Page::Search => "nav.search",
            Page::Types => "nav.types",
            Page::Sizes => "nav.sizes",
            Page::Dups => "nav.dups",
            Page::Network => "nav.network",
            Page::About => "about.title",
        }
    }
    pub fn icon(self) -> Icon {
        match self {
            Page::Drives => Icon::Drive,
            Page::Folders => Icon::Folder,
            Page::Search => Icon::Search,
            Page::Types => Icon::Types,
            Page::Sizes => Icon::Sizes,
            Page::Dups => Icon::Dups,
            Page::Network => Icon::Network,
            Page::About => Icon::About,
        }
    }
    /// Command-line name of the page.
    pub fn code(self) -> &'static str {
        match self {
            Page::Drives => "drives",
            Page::Folders => "folders",
            Page::Search => "search",
            Page::Types => "types",
            Page::Sizes => "sizes",
            Page::Dups => "dups",
            Page::Network => "network",
            Page::About => "about",
        }
    }
    pub fn from_code(s: &str) -> Option<Page> {
        Some(match s {
            "drives" => Page::Drives,
            "folders" => Page::Folders,
            "search" => Page::Search,
            "types" => Page::Types,
            "sizes" => Page::Sizes,
            "dups" => Page::Dups,
            "network" => Page::Network,
            "about" => Page::About,
            _ => return None,
        })
    }
}

/// Menu groups: (heading key, pages).
const NAV: [(&str, &[Page]); 3] = [
    ("nav.group.overview", &[Page::Drives, Page::Folders]),
    (
        "nav.group.analyze",
        &[Page::Search, Page::Types, Page::Sizes, Page::Dups],
    ),
    ("nav.group.system", &[Page::Network, Page::About]),
];

/// Optional start-up overrides (CLI / screenshot tool).
#[derive(Default, Clone)]
pub struct Startup {
    pub page: Option<Page>,
    pub theme: Option<Theme>,
    pub lang: Option<Lang>,
    pub shot: Option<std::path::PathBuf>,
    /// Scan this path right after start (CLI / screenshots).
    pub scan: Option<String>,
    /// Open a pop-up at start (screenshots): "settings".
    pub popup: Option<String>,
    /// Run the duplicate search once the scan is done (visual checks).
    pub find_dups: bool,
    /// Open the delete pop-up for the ticked duplicates once found (test builds only).
    #[cfg(feature = "test-hooks")]
    pub th: crate::testhooks::Args,
    #[cfg(feature = "test-hooks")]
    pub delete_dups: bool,
    /// Press the confirm button by itself (test builds only).
    #[cfg(feature = "test-hooks")]
    pub auto_yes: bool,
    /// Initial filter text (visual checks).
    pub wild: Option<String>,
    pub min_mb: Option<String>,
}

pub struct GolfDiskApp {
    pub settings: Settings,
    pub page: Page,
    pub path: String,
    pub drive: String,
    pub drives: Vec<Drive>,
    pub drives_loading: bool,
    pub sel_drive: usize,
    /// Root the user asked to scan ("scan this drive"); the folders page consumes it.
    pub pending_scan: Option<String>,
    drive_rx: Option<std::sync::mpsc::Receiver<Vec<Drive>>>,
    pub scan: ScanState,
    pub folders: pages::FoldersState,
    pub search: pages::SearchState,
    pub filter: pages::FilterUi,
    pub dups: pages::DupsState,
    pub net: pages::NetState,
    pub stats: Option<pages::StatsEntry>,
    pub popup: Option<crate::popups::Popup>,
    pub op: crate::opsui::OpRun,
    applied_theme: Option<Theme>,
    shot: Option<std::path::PathBuf>,
    frames: u32,
    auto_dups: bool,
    #[cfg(feature = "test-hooks")]
    pub th: crate::testhooks::State,
    #[cfg(feature = "test-hooks")]
    auto_delete: bool,
    #[cfg(feature = "test-hooks")]
    pub auto_yes: bool,
}

impl GolfDiskApp {
    pub fn new(cc: &eframe::CreationContext<'_>, mut settings: Settings, start: Startup) -> Self {
        fonts::install(&cc.egui_ctx);
        if let Some(t) = start.theme {
            settings.theme = t;
        }
        if let Some(l) = start.lang {
            settings.lang = l;
        }
        let path = settings.last_path.clone();
        let mut app = Self {
            settings,
            page: start.page.unwrap_or(Page::Drives),
            path,
            drive: "C:".into(),
            drives: Vec::new(),
            drives_loading: false,
            sel_drive: 0,
            pending_scan: None,
            drive_rx: None,
            scan: ScanState::default(),
            folders: pages::FoldersState::default(),
            search: pages::SearchState::default(),
            filter: pages::FilterUi::default(),
            dups: pages::DupsState::default(),
            net: pages::NetState::default(),
            stats: None,
            popup: None,
            op: crate::opsui::OpRun::default(),
            applied_theme: None,
            shot: start.shot,
            frames: 0,
            #[cfg(feature = "test-hooks")]
            auto_dups: start.find_dups || start.delete_dups,
            #[cfg(not(feature = "test-hooks"))]
            auto_dups: start.find_dups,
            #[cfg(feature = "test-hooks")]
            th: crate::testhooks::State::new(start.th.clone()),
            #[cfg(feature = "test-hooks")]
            auto_delete: start.delete_dups,
            #[cfg(feature = "test-hooks")]
            auto_yes: start.auto_yes,
        };
        app.reload_drives(&cc.egui_ctx);
        if start.popup.as_deref() == Some("export") {
            app.popup = Some(crate::popups::Popup::Export(Box::default()));
        }
        if start.popup.as_deref() == Some("settings") {
            app.popup = Some(crate::popups::Popup::Settings(Box::new(
                app.settings.clone(),
            )));
        }
        if start.wild.is_some() || start.min_mb.is_some() {
            app.filter.set_text(
                start.wild.unwrap_or_default(),
                start.min_mb.unwrap_or_default(),
            );
        }
        if let Some(p) = start.scan {
            app.path = p;
            app.pending_scan = Some(app.path.clone());
        }
        app
    }

    /// Read the drive list on a worker thread (a dead network share can take seconds).
    pub fn reload_drives(&mut self, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(list_drives());
            ctx.request_repaint();
        });
        self.drive_rx = Some(rx);
        self.drives_loading = true;
    }

    fn poll_drives(&mut self) {
        if let Some(rx) = &self.drive_rx {
            if let Ok(list) = rx.try_recv() {
                self.drives = list;
                self.drives_loading = false;
                self.drive_rx = None;
                if self.sel_drive >= self.drives.len() {
                    self.sel_drive = 0;
                }
                if let Some(i) = self
                    .drives
                    .iter()
                    .position(|d| d.root.starts_with(&self.drive))
                {
                    self.sel_drive = i;
                }
            }
        }
    }

    /// Start scanning `self.path` (or the selected drive when empty).
    pub fn begin_scan(&mut self) {
        let mut root = self.path.trim().to_owned();
        if root.is_empty() {
            if let Some(d) = self.drives.get(self.sel_drive) {
                root = d.root.clone();
            }
        }
        if root.is_empty() {
            return;
        }
        let normal = golfdisk_core::scan::normalize_root(std::path::Path::new(&root));
        // Progress fraction is only meaningful for a whole-drive scan.
        let expect = self
            .drives
            .iter()
            .find(|d| std::path::Path::new(&d.root) == normal.as_path())
            .map_or(0, |d| d.used());
        self.settings.last_path = root.clone();
        self.folders.reset();
        self.search.reset_tree();
        self.dups.reset();
        let opts = ScanOptions::from(&self.settings.scan);
        self.scan.start(normal, opts, expect);
    }

    pub fn pal(&self) -> &'static Palette {
        theme::palette(self.settings.theme)
    }

    pub fn t(&self, key: &str) -> String {
        tr(self.settings.lang, key).to_owned()
    }

    fn remember_window(&mut self, ctx: &egui::Context) {
        ctx.input(|i| {
            let vp = i.viewport();
            let maximized = vp.maximized.unwrap_or(false);
            self.settings.window.maximized = maximized;
            if !maximized {
                if let Some(r) = vp.inner_rect {
                    self.settings.window.width = r.width();
                    self.settings.window.height = r.height();
                }
                if let Some(r) = vp.outer_rect {
                    self.settings.window.x = Some(r.min.x);
                    self.settings.window.y = Some(r.min.y);
                }
            }
        });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let frame = Frame::new()
            .fill(p.panel_c())
            .inner_margin(Margin::symmetric(18, 10))
            .stroke(Stroke::NONE);
        Panel::top("top").frame(frame).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // Logo: accent square with a white G.
                let (r, _) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
                ui.painter()
                    .rect_filled(r, CornerRadius::same(theme::RADIUS_CARD), p.accent_c());
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    "G",
                    fonts::bold(20.0),
                    p.on_accent(),
                );
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        RichText::new("GolfDisk")
                            .font(fonts::bold(17.0))
                            .color(p.ink_c()),
                    );
                    ui.label(
                        RichText::new(self.t("app.tagline"))
                            .font(fonts::semibold(11.5))
                            .color(p.mute_c()),
                    );
                });
                ui.add_space(18.0);

                egui::ComboBox::from_id_salt("drive")
                    .selected_text(RichText::new(self.drive.clone()).font(fonts::semibold(13.5)))
                    .width(64.0)
                    .show_ui(ui, |ui| {
                        let mut pick = None;
                        for (i, d) in self.drives.iter().enumerate().filter(|(_, d)| d.ready) {
                            let l = format!("{}:", d.letter);
                            if ui.selectable_label(self.drive == l, l.clone()).clicked() {
                                pick = Some((i, l, d.root.clone()));
                            }
                        }
                        if let Some((i, l, root)) = pick {
                            self.sel_drive = i;
                            self.drive = l;
                            self.path = root;
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut self.path)
                        .desired_width(300.0)
                        .margin(Margin::symmetric(10, 6))
                        .font(fonts::semibold(13.5)),
                );
                widgets::icon_button(ui, p, Icon::Folder, "")
                    .on_hover_text(self.t("action.browse"));
                if self.scan.is_scanning() {
                    if widgets::danger_button(ui, p, &format!("■ {}", self.t("action.stop")))
                        .clicked()
                    {
                        self.scan.cancel();
                    }
                } else if widgets::primary_button(ui, p, &format!("▶ {}", self.t("action.scan")))
                    .clicked()
                {
                    self.begin_scan();
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::icon_button(ui, p, Icon::Theme, "").clicked() {
                        self.settings.theme = match self.settings.theme {
                            Theme::Light => Theme::Dark,
                            Theme::Dark => Theme::Light,
                        };
                    }
                    let other = if self.settings.lang == Lang::Th {
                        "EN"
                    } else {
                        "TH"
                    };
                    if widgets::button(ui, p, other).clicked() {
                        self.settings.lang = self.settings.lang.toggled();
                    }
                    if widgets::icon_button(ui, p, Icon::Gear, "")
                        .on_hover_text(self.t("settings.title"))
                        .clicked()
                    {
                        self.popup = Some(crate::popups::Popup::Settings(Box::new(
                            self.settings.clone(),
                        )));
                    }
                    if widgets::icon_button(ui, p, Icon::Export, &self.t("action.export")).clicked()
                    {
                        self.popup = Some(crate::popups::Popup::Export(Box::default()));
                    }
                    let auto = self.t("unit.auto");
                    let units = [UnitMode::Auto, UnitMode::Kb, UnitMode::Mb, UnitMode::Gb];
                    let labels: Vec<&str> = units
                        .iter()
                        .map(|u| {
                            if *u == UnitMode::Auto {
                                auto.as_str()
                            } else {
                                u.label()
                            }
                        })
                        .collect();
                    let sel = units
                        .iter()
                        .position(|u| *u == self.settings.unit)
                        .unwrap_or(0);
                    if let Some(i) = widgets::segmented(ui, p, &labels, sel) {
                        self.settings.unit = units[i];
                    }
                });
            });
        });
    }

    fn nav(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let frame = Frame::new()
            .fill(p.panel_c())
            .inner_margin(Margin::symmetric(12, 16));
        Panel::left("nav")
            .frame(frame)
            .exact_size(220.0)
            .resizable(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (gi, (heading, pages)) in NAV.iter().enumerate() {
                    if gi > 0 {
                        ui.add_space(12.0);
                    }
                    ui.label(
                        RichText::new(self.t(heading).to_uppercase())
                            .font(fonts::bold(10.5))
                            .color(p.mute_c()),
                    );
                    ui.add_space(4.0);
                    for &pg in *pages {
                        self.nav_item(ui, pg);
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(
                        RichText::new("Rust + egui")
                            .font(fonts::semibold(11.5))
                            .color(p.mute_c()),
                    );
                    ui.label(
                        RichText::new(format!("GolfDisk v{} · Windows", golfdisk_core::VERSION))
                            .font(fonts::semibold(11.5))
                            .color(p.mute_c()),
                    );
                    ui.separator();
                });
            });
    }

    fn nav_item(&mut self, ui: &mut egui::Ui, pg: Page) {
        let p = self.pal();
        let on = self.page == pg;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        if on {
            ui.painter().rect_filled(
                rect,
                CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: theme::RADIUS_CTRL,
                    se: theme::RADIUS_CTRL,
                },
                p.accent_sk(),
            );
            let bar = egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height()));
            ui.painter()
                .rect_filled(bar, CornerRadius::ZERO, p.accent_c());
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(theme::RADIUS_CTRL), p.accent_sk());
        }
        let col = if on { p.accent_c() } else { p.dim_c() };
        let font = if on {
            fonts::bold(14.0)
        } else {
            fonts::semibold(14.0)
        };
        icons::paint(
            ui.painter(),
            egui::pos2(rect.left() + 24.0, rect.center().y),
            col,
            pg.icon(),
        );
        ui.painter().text(
            egui::pos2(rect.left() + 44.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            self.t(pg.key()),
            font,
            col,
        );
        if let Some(n) = self.nav_count(pg) {
            ui.painter().text(
                egui::pos2(rect.right() - 12.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                n,
                fonts::semibold(11.0),
                p.mute_c(),
            );
        }
        if resp.clicked() {
            self.page = pg;
        }
    }

    /// Small number at the right of a menu entry (like the mockup), when it is known.
    fn nav_count(&self, pg: Page) -> Option<String> {
        let n = match pg {
            Page::Drives => self.drives.len() as u64,
            Page::Search => u64::from(self.scan.tree.as_ref()?.root().files),
            Page::Types => self.stats.as_ref()?.2.types.len() as u64,
            Page::Dups => self.dups.result.as_ref()?.groups.len() as u64,
            Page::Network => self.net.count() as u64,
            _ => return None,
        };
        (n > 0 || pg == Page::Network).then(|| group_digits(n))
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let unit = self.settings.unit;
        let frame = Frame::new()
            .fill(p.panel_c())
            .inner_margin(Margin::symmetric(18, 7));
        Panel::bottom("status").frame(frame).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let small = |s: String| {
                    RichText::new(s)
                        .font(fonts::semibold(12.0))
                        .color(p.mute_c())
                };
                let scanning = self.scan.is_scanning();
                let tree = self.scan.tree.clone();
                let (lamp_c, text) = if scanning {
                    (p.accent_c(), self.t("status.scanning"))
                } else if let Some(e) = &self.scan.error {
                    (p.bad_c(), e.clone())
                } else if tree.is_some() {
                    (p.ok_c(), self.t("status.scan_done"))
                } else {
                    (p.ok_c(), self.t("status.idle"))
                };
                let (lamp, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                ui.painter().circle_filled(lamp.center(), 4.0, lamp_c);
                ui.label(small(text));

                let (items, files, secs, skipped) = if scanning {
                    let g = &self.scan.progress;
                    (
                        g.files + g.dirs,
                        g.files,
                        g.elapsed.as_secs_f64(),
                        g.skipped,
                    )
                } else if let Some(t) = &tree {
                    // Counts come from the tree itself so they follow deletes and moves.
                    let s = &t.stats;
                    let (files, dirs) = (u64::from(t.root().files), u64::from(t.root().dirs) + 1);
                    (files + dirs, files, s.elapsed.as_secs_f64(), s.skipped)
                } else {
                    (0, 0, 0.0, 0)
                };
                if scanning || tree.is_some() {
                    let mut line = format!(
                        "{} {} · {} {} · {:.1} s",
                        group_digits(items),
                        self.t("status.items"),
                        group_digits(files),
                        self.t("status.files"),
                        secs
                    );
                    if skipped > 0 {
                        line.push_str(&format!(
                            " · {} {}",
                            self.t("status.skipped"),
                            group_digits(skipped)
                        ));
                    }
                    ui.label(small(line));
                } else {
                    ui.label(small("—".into()));
                }

                // Progress meter: 160 px; filled when idle-with-result, fraction or sweep while scanning.
                let (r, _) = ui.allocate_exact_size(vec2(160.0, 9.0), Sense::hover());
                if scanning {
                    match self.scan.fraction() {
                        Some(f) => widgets::meter(ui, p, r, f, p.accent_c()),
                        None => {
                            widgets::meter(ui, p, r, 0.0, p.accent_c());
                            let t = ui.input(|i| i.time) as f32;
                            let w = 48.0;
                            let x = r.left() + (r.width() - w) * (0.5 + 0.5 * (t * 2.5).sin());
                            let seg = egui::Rect::from_min_size(
                                egui::pos2(x, r.top()),
                                vec2(w, r.height()),
                            );
                            ui.painter().rect_filled(
                                seg,
                                CornerRadius::same(theme::RADIUS_CTRL),
                                p.accent_c(),
                            );
                        }
                    }
                } else {
                    widgets::meter(
                        ui,
                        p,
                        r,
                        if tree.is_some() { 1.0 } else { 0.0 },
                        p.accent_c(),
                    );
                }

                if let Some(t) = &tree {
                    if !scanning {
                        let root = t.root();
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(small(format!(
                                "{} {} · {} {} · Cluster {}",
                                self.t("col.size"),
                                format_size(root.size, unit),
                                self.t("col.wasted"),
                                format_size(root.wasted(), unit),
                                format_size(t.stats.cluster_size as u64, UnitMode::Auto),
                            )));
                        });
                    }
                }
            });
        });
    }
}

impl eframe::App for GolfDiskApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(feature = "test-hooks")]
        self.th_begin();
        if self.applied_theme != Some(self.settings.theme) {
            theme::apply(&ctx, self.settings.theme);
            self.applied_theme = Some(self.settings.theme);
        }
        self.remember_window(&ctx);
        self.poll_drives();
        if self.poll_op() {
            ctx.request_repaint();
        }
        if self.dups.poll(&ctx) {
            ctx.request_repaint();
        }
        if self.scan.poll(&ctx) {
            ctx.request_repaint();
        }
        #[cfg(feature = "test-hooks")]
        {
            if self.auto_delete
                && !self.auto_dups
                && !self.dups.is_running()
                && self.dups.result.is_some()
                && self.popup.is_none()
                && !self.op.is_running()
            {
                self.auto_delete = false;
                let items = self.dups.ticked_items();
                self.ask_delete(items, false);
            }
        }
        if self.auto_dups && !self.scan.is_scanning() && self.pending_scan.is_none() {
            if let Some(t) = self.scan.tree.clone() {
                self.auto_dups = false;
                let f = self.filter.filter.clone();
                self.dups.start(t, f);
            }
        }
        if let Some(root) = self.pending_scan.take() {
            self.path = root;
            self.begin_scan();
        }

        self.top_bar(ui);
        self.status_bar(ui);
        self.nav(ui);
        let p = self.pal();
        let work = Frame::new()
            .fill(p.page_c())
            .inner_margin(Margin::symmetric(22, 18));
        egui::CentralPanel::default().frame(work).show(ui, |ui| {
            pages::show(self, ui);
        });
        crate::popups::show(self, &ctx);
        #[cfg(feature = "test-hooks")]
        self.th_end(&ctx);

        // Screenshot hook for the visual check (T-Q5): wait a few frames, save, quit.
        self.frames += 1;
        if let Some(path) = self.shot.clone() {
            // Wait for any requested scan to finish so the picture shows real data.
            if self.frames >= 6
                && !self.scan.is_scanning()
                && self.pending_scan.is_none()
                && !self.auto_dups
                && !self.dups.is_running()
                && !self.op.is_running()
                && !self.net.busy()
                && !self.drives_loading
                && (self.page != Page::Network || self.net.loaded())
            {
                #[cfg(feature = "test-hooks")]
                if self.auto_delete
                    || (self.auto_yes
                        && !matches!(self.popup, Some(crate::popups::Popup::Report(_))))
                {
                    ctx.request_repaint();
                    return;
                }
                ctx.request_screenshot(move |img| {
                    let _ = crate::save_png(&path, &img);
                    std::process::exit(0);
                });
            }
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.shot.is_none() {
            let _ = self.settings.save();
        }
    }
}
