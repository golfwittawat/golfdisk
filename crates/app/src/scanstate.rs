//! Running/last scan as the UI sees it. All reading is done by core on its own threads.

use eframe::egui;
use golfdisk_core::scan::{start_scan, Progress, ScanEvent, ScanHandle, ScanOptions, ScanTree};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default)]
pub struct ScanState {
    handle: Option<ScanHandle>,
    pub progress: Progress,
    pub tree: Option<Arc<ScanTree>>,
    /// Bumped whenever a new tree arrives so pages can rebuild cached views.
    pub generation: u64,
    pub error: Option<String>,
    /// Bytes the volume reports as used, to turn byte counts into a progress fraction (0 = unknown).
    pub expect_bytes: u64,
}

impl ScanState {
    pub fn is_scanning(&self) -> bool {
        self.handle.is_some()
    }

    pub fn start(&mut self, root: PathBuf, opts: ScanOptions, expect_bytes: u64) {
        // Dropping the old handle cancels a scan that is still running.
        self.handle = Some(start_scan(root, opts));
        self.progress = Progress::default();
        self.error = None;
        self.expect_bytes = expect_bytes;
    }

    pub fn cancel(&mut self) {
        if let Some(h) = &self.handle {
            h.cancel();
        }
    }

    /// Drain events. Returns true when something changed (repaint needed).
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let Some(h) = &self.handle else {
            return false;
        };
        let mut changed = false;
        let mut finished = false;
        while let Ok(ev) = h.events.try_recv() {
            changed = true;
            match ev {
                ScanEvent::Progress(p) => self.progress = p,
                ScanEvent::Done(tree) => {
                    self.tree = Some(Arc::new(*tree));
                    self.generation += 1;
                    finished = true;
                }
                ScanEvent::Cancelled => finished = true,
                ScanEvent::Failed(e) => {
                    self.error = Some(e.to_string());
                    finished = true;
                }
            }
        }
        if finished {
            self.handle = None;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        changed
    }

    /// 0..=1 while scanning, `None` when unknown (animate instead).
    pub fn fraction(&self) -> Option<f32> {
        (self.expect_bytes > 0)
            .then(|| (self.progress.bytes as f64 / self.expect_bytes as f64).min(0.99) as f32)
    }
}
