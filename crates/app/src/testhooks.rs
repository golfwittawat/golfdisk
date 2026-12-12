//! Hooks that drive the window by themselves for automated checks (screenshots, file operations,
//! export, network map, frame-time bench). Compiled only with `--features test-hooks`; a normal or
//! release build contains none of this and rejects every flag that belongs to it.

use crate::app::{GolfDiskApp, Page};
use eframe::egui;
use golfdisk_core::ops::OpKind;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Default, Clone)]
pub struct Args {
    /// "delete" | "move" | "copy": act on every file shown on the search page.
    pub op: Option<String>,
    pub dest: Option<String>,
    /// With op "delete-folder": name of the top-level folder to delete from the folders page.
    pub folder: Option<String>,
    /// After a file operation finished, write tree / search / stats / duplicate counts here.
    pub verify_out: Option<PathBuf>,
    /// Open the delete pop-up in its red (permanent) state.
    pub permanent: bool,
    /// Export pop-up: press "go" by itself with this format index (0 CSV .. 4 xlsx, 5 clipboard).
    pub export_fmt: Option<usize>,
    pub export_out: Option<PathBuf>,
    /// `L=\\server\share`: map once.
    pub net_map: Option<String>,
    /// Drive letter to disconnect once.
    pub net_disconnect: Option<char>,
    /// "folders" | "search": scroll the big table and record frame times.
    pub bench: Option<String>,
    pub bench_out: Option<PathBuf>,
}

#[derive(Default)]
pub struct State {
    pub args: Args,
    op_done: bool,
    verify_done: bool,
    export_done: bool,
    net_done: bool,
    bench_frame: u32,
    work_ms: Vec<f64>,
    dt_ms: Vec<f64>,
    frame_start: Option<Instant>,
    rows: usize,
}

const BENCH_FRAMES: u32 = 360;
const BENCH_WARMUP: u32 = 30;
const SCROLL_PER_FRAME: f32 = 90.0;

impl State {
    pub fn new(args: Args) -> Self {
        Self {
            args,
            ..Default::default()
        }
    }

    pub fn take_export(&mut self) -> Option<(usize, Option<PathBuf>)> {
        if self.export_done {
            return None;
        }
        let f = self.args.export_fmt?;
        self.export_done = true;
        Some((f, self.args.export_out.clone()))
    }

    pub fn take_net_map(&mut self) -> Option<(char, String)> {
        let spec = self.args.net_map.clone()?;
        if self.net_done {
            return None;
        }
        self.net_done = true;
        let (l, r) = spec.split_once('=')?;
        Some((l.chars().next()?, r.to_owned()))
    }

    pub fn take_net_disconnect(&mut self) -> Option<char> {
        if self.net_done {
            return None;
        }
        let c = self.args.net_disconnect?;
        self.net_done = true;
        Some(c)
    }

    /// Absolute scroll offset the big table should use this frame (bench only).
    pub fn scroll_offset(&self, page: Page) -> Option<f32> {
        let want = match self.args.bench.as_deref() {
            Some("folders") => Page::Folders,
            Some("search") => Page::Search,
            _ => return None,
        };
        (page == want && self.bench_frame > 0).then_some(self.bench_frame as f32 * SCROLL_PER_FRAME)
    }

    pub fn frame_begin(&mut self) {
        self.frame_start = Some(Instant::now());
    }
}

impl GolfDiskApp {
    /// Called at the start of every frame.
    pub fn th_begin(&mut self) {
        self.th.frame_begin();
    }

    /// Called at the end of every frame. Returns true while it wants more frames.
    pub fn th_end(&mut self, ctx: &egui::Context) {
        let ready = !self.scan.is_scanning() && self.scan.tree.is_some() && !self.drives_loading;
        // File operation on everything the search page shows.
        if let Some(op) = self.th.args.op.clone() {
            if ready
                && !self.th.op_done
                && self.page == Page::Search
                && self.popup.is_none()
                && !self.op.is_running()
            {
                let ids = self.search.shown_ids().to_vec();
                if !ids.is_empty() {
                    self.th.op_done = true;
                    let items = self.items_of(ids);
                    match op.as_str() {
                        "delete" => self.ask_delete(items, self.th.args.permanent),
                        "move" => self.ask_transfer(OpKind::Move, items),
                        _ => self.ask_transfer(OpKind::Copy, items),
                    }
                }
            }
        }
        if let Some(name) = self.th.args.folder.clone() {
            if self.th.args.op.as_deref() == Some("delete-folder")
                && ready
                && !self.th.op_done
                && self.popup.is_none()
                && !self.op.is_running()
            {
                if let Some(t) = self.scan.tree.clone() {
                    let hit = t.live_children(0).find(|&c| {
                        t.node(c).is_dir() && t.node(c).name.eq_ignore_ascii_case(&name)
                    });
                    if let Some(id) = hit {
                        self.th.op_done = true;
                        let items = self.items_of([id]);
                        self.ask_delete(items, false);
                    }
                }
            }
        }
        if let Some(out) = self.th.args.verify_out.clone() {
            if !self.th.verify_done && matches!(self.popup, Some(crate::popups::Popup::Report(_))) {
                self.th.verify_done = true;
                if let Some(t) = self.scan.tree.clone() {
                    let _ = std::fs::write(&out, verify_report(&t));
                }
            }
        }
        if self.th.args.bench.is_some() && ready {
            self.th_bench(ctx);
        }
    }

    fn th_bench(&mut self, ctx: &egui::Context) {
        let which = self.th.args.bench.clone().unwrap_or_default();
        let want = if which == "search" {
            Page::Search
        } else {
            Page::Folders
        };
        if self.page != want {
            self.page = want;
            return;
        }
        if self.th.bench_frame == 0 {
            if which == "folders" {
                if let Some(t) = self.scan.tree.clone() {
                    self.folders.expand_all(&t);
                }
            }
            self.th.bench_frame = 1;
            ctx.request_repaint();
            return;
        }
        // Record the cost of the frame that just ended.
        if let Some(t0) = self.th.frame_start {
            let work = t0.elapsed().as_secs_f64() * 1000.0;
            let dt = ctx.input(|i| i.unstable_dt) as f64 * 1000.0;
            if self.th.bench_frame > BENCH_WARMUP {
                self.th.work_ms.push(work);
                self.th.dt_ms.push(dt);
            }
        }
        self.th.rows = if which == "search" {
            self.search.shown_ids().len()
        } else {
            self.folders.row_count()
        };
        self.th.bench_frame += 1;
        if self.th.bench_frame >= BENCH_FRAMES {
            let nodes = self.scan.tree.as_ref().map_or(0, |t| t.len());
            let out = self
                .th
                .args
                .bench_out
                .clone()
                .unwrap_or_else(|| PathBuf::from("bench.txt"));
            let _ = std::fs::write(
                &out,
                summary(
                    &which,
                    nodes,
                    self.th.rows,
                    &self.th.work_ms,
                    &self.th.dt_ms,
                ),
            );
            std::process::exit(0);
        }
        ctx.request_repaint();
    }
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    s.get(((s.len() as f64 - 1.0) * p) as usize)
        .copied()
        .unwrap_or(0.0)
}

fn summary(which: &str, nodes: usize, rows: usize, work: &[f64], dt: &[f64]) -> String {
    let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    format!(
        "page={which}\nnodes={nodes}\ntable_rows={rows}\nframes={}\nwork_ms avg={:.2} p95={:.2} max={:.2}\nframe_interval_ms avg={:.2} p95={:.2} max={:.2}\nfps_from_interval={:.1}\nfps_if_uncapped_from_work={:.1}\n",
        work.len(),
        avg(work),
        pct(work, 0.95),
        pct(work, 1.0),
        avg(dt),
        pct(dt, 0.95),
        pct(dt, 1.0),
        1000.0 / avg(dt).max(0.001),
        1000.0 / avg(work).max(0.001),
    )
}

/// Numbers every page would show for this tree, plus a fresh duplicate search.
fn verify_report(t: &std::sync::Arc<golfdisk_core::scan::ScanTree>) -> String {
    use golfdisk_core::dupes::{start_find, DupCriteria, DupEvent, DupOptions, DupSource};
    use golfdisk_core::filter::{search, Filter};
    use golfdisk_core::scan::F_REMOVED;
    let f = Filter::default();
    let found = search(t, 0, &f);
    let live_files = found
        .iter()
        .filter(|&&i| !t.node(i).is_dir() && t.node(i).flags & F_REMOVED == 0)
        .count();
    let ghost = found
        .iter()
        .filter(|&&i| t.node(i).flags & F_REMOVED != 0)
        .count();
    let st = golfdisk_core::stats::analyze(t, 0, &f, 10);
    let types: u64 = st.types.iter().map(|r| r.count).sum();
    let sizes: u64 = st.sizes.iter().map(|r| r.count).sum();
    let h = start_find(
        vec![DupSource {
            tree: t.clone(),
            scope: 0,
        }],
        f.clone(),
        DupCriteria::default(),
        DupOptions::default(),
    );
    let mut groups = None;
    let mut ghost_in_dups = 0usize;
    for ev in h.events.iter() {
        if let DupEvent::Done(r) = ev {
            groups = Some(r.groups.len());
            ghost_in_dups = r
                .groups
                .iter()
                .flat_map(|g| g.files.iter())
                .filter(|d| t.node(d.r.id).flags & F_REMOVED != 0)
                .count();
            break;
        }
    }
    format!(
        "root_files={}
root_size={}
search_live_files={live_files}
search_ghost_nodes={ghost}
stats_files={}
stats_types_count_sum={types}
stats_sizes_count_sum={sizes}
dup_groups={groups:?}
dup_ghost_files={ghost_in_dups}
",
        t.root().files,
        t.root().size,
        st.files,
    )
}
