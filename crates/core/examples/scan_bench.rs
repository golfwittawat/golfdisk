//! Benchmark / manual check: `cargo run --release -p golfdisk-core --example scan_bench -- C:\ [threads] [cancel_ms]`
//! Read-only. Prints time, totals, and compares with the drive's used space.

use golfdisk_core::drives::drive_info;
use golfdisk_core::scan::{start_scan, ScanEvent, ScanOptions};
use golfdisk_core::units::{format_size, UnitMode};
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().unwrap_or_else(|| "C:\\".into());
    let threads: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let cancel_ms: Option<u64> = args.next().and_then(|s| s.parse().ok());

    let opts = ScanOptions {
        threads,
        ..Default::default()
    };
    let t0 = Instant::now();
    let h = start_scan(root.clone().into(), opts);
    let mut cancelled_at: Option<Instant> = None;
    let mut last_print = Instant::now();
    for ev in h.events.iter() {
        match ev {
            ScanEvent::Progress(p) => {
                if let Some(ms) = cancel_ms {
                    if cancelled_at.is_none() && t0.elapsed() >= Duration::from_millis(ms) {
                        h.cancel();
                        cancelled_at = Some(Instant::now());
                    }
                }
                if last_print.elapsed() >= Duration::from_secs(5) {
                    eprintln!("  .. {} files, {} dirs", p.files, p.dirs);
                    last_print = Instant::now();
                }
            }
            ScanEvent::Cancelled => {
                println!(
                    "cancelled; stop latency = {:?}",
                    cancelled_at.map(|t| t.elapsed())
                );
                return;
            }
            ScanEvent::Failed(e) => {
                println!("failed: {e}");
                return;
            }
            ScanEvent::Done(t) => {
                let el = t0.elapsed();
                let r = t.root();
                println!("root      : {}", t.root_path.display());
                println!("threads   : {}", if threads == 0 { "auto" } else { "set" });
                println!("elapsed   : {el:?}");
                println!(
                    "files/dirs: {} / {}   skipped {}",
                    t.stats.files, t.stats.dirs, t.stats.skipped
                );
                println!(
                    "size      : {} ({} B)",
                    format_size(r.size, UnitMode::Auto),
                    r.size
                );
                println!(
                    "allocated : {} ({} B)",
                    format_size(r.allocated, UnitMode::Auto),
                    r.allocated
                );
                println!(
                    "files/sec : {:.0}",
                    t.stats.files as f64 / el.as_secs_f64().max(1e-9)
                );
                println!(
                    "node bytes: ~{} MB ({} nodes, sizeof Node = {})",
                    t.len() * std::mem::size_of::<golfdisk_core::scan::Node>() / (1 << 20),
                    t.len(),
                    std::mem::size_of::<golfdisk_core::scan::Node>()
                );
                let b = root.as_bytes();
                if b.len() <= 3 && b.len() >= 2 && b[1] == b':' {
                    let d = drive_info(b[0] as char);
                    let diff = (r.allocated as f64 - d.used() as f64).abs() / d.used() as f64;
                    println!(
                        "drive used: {} -> allocated differs {:.2}%",
                        format_size(d.used(), UnitMode::Auto),
                        diff * 100.0
                    );
                }
                return;
            }
        }
    }
}
