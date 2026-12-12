//! GolfDisk entry point: command line first, window otherwise.
#![cfg_attr(not(test), windows_subsystem = "windows")]

use clap::Parser;
use golfdisk_app::app::{GolfDiskApp, Startup};
use golfdisk_app::cli::{self, Cli};
use golfdisk_app::egui;
use golfdisk_core::settings::Settings;

fn main() -> eframe::Result {
    if Cli::has_args() {
        cli::attach_parent_console();
    }
    let cli = Cli::parse();

    // A path that does not exist is exit code 3 for every mode.
    if let Some(p) = &cli.scan {
        if !std::path::Path::new(p).exists() {
            eprintln!("path not found: {p}");
            std::process::exit(3);
        }
    }
    if cli.export.is_some() {
        std::process::exit(cli::run_headless(&cli));
    }

    let start = Startup {
        page: cli.page.map(cli::PageArg::page),
        theme: cli.theme(),
        lang: cli.lang(),
        shot: cli.shot.clone(),
        scan: cli.scan.clone(),
        popup: cli.popup.clone(),
        find_dups: cli.find_dups,
        #[cfg(feature = "test-hooks")]
        delete_dups: cli.delete_dups,
        #[cfg(feature = "test-hooks")]
        auto_yes: cli.yes,
        #[cfg(feature = "test-hooks")]
        th: golfdisk_app::testhooks::Args {
            op: cli.th_op.clone(),
            dest: cli.th_dest.clone(),
            folder: cli.th_folder.clone(),
            verify_out: cli.th_verify_out.clone(),
            permanent: cli.th_permanent,
            export_fmt: cli.th_export_fmt,
            export_out: cli.th_export_out.clone(),
            net_map: cli.th_net_map.clone(),
            net_disconnect: cli.th_net_disconnect,
            bench: cli.th_bench.clone(),
            bench_out: cli.th_bench_out.clone(),
        },
        wild: cli.wild.clone(),
        min_mb: cli.min_mb.clone(),
    };
    let settings = if start.shot.is_some() {
        Settings::default()
    } else {
        Settings::load()
    };
    let w = &settings.window;
    let mut vp = egui::ViewportBuilder::default()
        .with_title("GolfDisk")
        .with_inner_size([w.width.max(1100.0), w.height.max(700.0)])
        .with_min_inner_size([1100.0, 700.0])
        .with_maximized(w.maximized);
    if let (Some(x), Some(y)) = (w.x, w.y) {
        vp = vp.with_position([x, y]);
    }
    let opts = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };
    eframe::run_native(
        "GolfDisk",
        opts,
        Box::new(move |cc| Ok(Box::new(GolfDiskApp::new(cc, settings, start)))),
    )
}
