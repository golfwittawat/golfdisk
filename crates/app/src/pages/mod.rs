//! Page bodies. Each page lands with its T-U task; unfinished pages show only their header.

use eframe::egui;

mod about;
pub mod common;
mod drives;
mod dups;
mod filterbar;
mod folders;
mod network;
mod search;
mod sizes;
mod types;

pub use dups::DupsState;
pub use filterbar::FilterUi;
pub use folders::FoldersState;
pub use network::NetState;
pub use search::SearchState;

use crate::app::{GolfDiskApp, Page};
use crate::widgets;

pub fn show(app: &mut GolfDiskApp, ui: &mut egui::Ui) {
    match app.page {
        Page::Drives => drives::show(app, ui),
        Page::Folders => folders::show(app, ui),
        Page::Search => search::show(app, ui),
        Page::About => about::show(app, ui),
        Page::Network => network::show(app, ui),
        Page::Types => types::show(app, ui),
        Page::Dups => dups::show(app, ui),
        Page::Sizes => sizes::show(app, ui),
    }
}

/// Page-level empty state: no scan yet, or one running.
pub(crate) fn empty_state(ui: &mut egui::Ui, app: &GolfDiskApp) {
    let p = app.pal();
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
                egui::RichText::new(msg)
                    .font(crate::fonts::semibold(14.0))
                    .color(p.mute_c()),
            );
        });
        ui.add_space(24.0);
    });
}

/// What the cached statistics were computed from.
pub type StatsEntry = (
    u64,
    golfdisk_core::filter::Filter,
    std::sync::Arc<golfdisk_core::stats::Stats>,
);

/// Statistics for the current scan + filter, recomputed only when either changes.
pub(crate) fn stats_for(
    app: &mut GolfDiskApp,
    tree: &golfdisk_core::scan::ScanTree,
) -> std::sync::Arc<golfdisk_core::stats::Stats> {
    let flt = app.filter.filter.clone();
    if let Some((g, f, s)) = &app.stats {
        if *g == app.scan.generation && *f == flt {
            return s.clone();
        }
    }
    let s = std::sync::Arc::new(golfdisk_core::stats::analyze(tree, 0, &flt, 20));
    app.stats = Some((app.scan.generation, flt, s.clone()));
    s
}
