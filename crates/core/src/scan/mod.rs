//! Disk scan (T-C2). Read-only. Multi-threaded. Cancellable. Progress every 100 ms.
//!
//! ```no_run
//! use golfdisk_core::scan::{start_scan, ScanOptions, ScanEvent};
//! let h = start_scan("D:\\".into(), ScanOptions::default());
//! for ev in h.events.iter() {
//!     match ev {
//!         ScanEvent::Progress(p) => println!("{} files", p.files),
//!         ScanEvent::Done(tree) => { println!("{} bytes", tree.root().size); break; }
//!         ScanEvent::Cancelled | ScanEvent::Failed(_) => break,
//!     }
//! }
//! ```

mod tree;
mod walk;

pub use tree::*;
pub(crate) use walk::verbatim;

use crate::settings::ScanSettings;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct ScanOptions {
    /// Enter junctions / symlinked folders (default false: avoids loops and double counting).
    pub follow_junctions: bool,
    /// Skip folders that carry the System attribute (`System Volume Information`, `$Recycle.Bin`...).
    pub skip_system_dirs: bool,
    /// Hidden files and folders are part of the result (default true).
    pub include_hidden: bool,
    /// Worker threads; 0 = automatic.
    pub threads: usize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            follow_junctions: false,
            skip_system_dirs: false,
            include_hidden: true,
            threads: 0,
        }
    }
}

impl From<&ScanSettings> for ScanOptions {
    fn from(s: &ScanSettings) -> Self {
        Self {
            follow_junctions: s.follow_junctions,
            skip_system_dirs: s.skip_system_dirs,
            include_hidden: s.include_hidden,
            threads: 0,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub files: u64,
    pub dirs: u64,
    /// Sum of content sizes seen so far.
    pub bytes: u64,
    pub skipped: u64,
    /// Folder being read right now (approximate).
    pub current: String,
    pub elapsed: Duration,
}

#[derive(Debug)]
pub enum ScanEvent {
    Progress(Progress),
    Done(Box<ScanTree>),
    Cancelled,
    Failed(ScanError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScanError {
    /// Path does not exist.
    NotFound(PathBuf),
    /// Path exists but is not a folder.
    NotADirectory(PathBuf),
    Other(String),
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::NotFound(p) => write!(f, "path not found: {}", p.display()),
            ScanError::NotADirectory(p) => write!(f, "not a folder: {}", p.display()),
            ScanError::Other(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for ScanError {}

/// State shared by all workers.
pub(crate) struct Shared {
    pub cancel: Arc<AtomicBool>,
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    pub skipped: AtomicU64,
    pub current: Mutex<String>,
    pub cluster: u32,
}

impl Shared {
    fn snapshot(&self, started: Instant) -> Progress {
        Progress {
            files: self.files.load(Ordering::Relaxed),
            dirs: self.dirs.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            skipped: self.skipped.load(Ordering::Relaxed),
            current: self.current.lock().map(|c| c.clone()).unwrap_or_default(),
            elapsed: started.elapsed(),
        }
    }
}

/// Handle of a running scan. Dropping it cancels the scan.
pub struct ScanHandle {
    pub events: Receiver<ScanEvent>,
    cancel: Arc<AtomicBool>,
}

impl ScanHandle {
    /// Ask the scan to stop; a `Cancelled` event follows (normally within 0.5 s).
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for ScanHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Start scanning `root` on background threads.
pub fn start_scan(root: PathBuf, opts: ScanOptions) -> ScanHandle {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    std::thread::Builder::new()
        .name("golfdisk-scan".into())
        .spawn(move || {
            let result = run(&root, &opts, &c2, &tx);
            let _ = tx.send(match result {
                Ok(Some(t)) => ScanEvent::Done(Box::new(t)),
                Ok(None) => ScanEvent::Cancelled,
                Err(e) => ScanEvent::Failed(e),
            });
        })
        .expect("spawn scan thread");
    ScanHandle { events: rx, cancel }
}

/// Scan on the calling thread (CLI, tests). `Err(Cancelled)` is reported as `Ok(None)`.
pub fn scan_blocking(
    root: &Path,
    opts: &ScanOptions,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<ScanTree>, ScanError> {
    let (tx, _rx) = mpsc::channel();
    run(root, opts, cancel, &tx)
}

/// `D:` -> `D:\`, trailing separators trimmed (except a drive root).
pub fn normalize_root(root: &Path) -> PathBuf {
    let s = root.to_string_lossy().replace('/', "\\");
    let bytes = s.as_bytes();
    if bytes.len() == 2 && bytes[1] == b':' {
        return PathBuf::from(format!("{s}\\"));
    }
    let t = s.trim_end_matches('\\');
    if t.len() == 2 && t.as_bytes()[1] == b':' {
        return PathBuf::from(format!("{t}\\"));
    }
    if t.is_empty() {
        return PathBuf::from(s);
    }
    PathBuf::from(t)
}

fn cluster_for(root: &Path) -> u32 {
    let s = root.to_string_lossy();
    let b = s.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        let d = crate::drives::drive_info(b[0] as char);
        if d.cluster_size > 0 {
            return d.cluster_size;
        }
    }
    4096
}

fn default_threads() -> usize {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    (n * 2).clamp(4, 32)
}

fn run(
    root: &Path,
    opts: &ScanOptions,
    cancel: &Arc<AtomicBool>,
    tx: &Sender<ScanEvent>,
) -> Result<Option<ScanTree>, ScanError> {
    let root = normalize_root(root);
    let meta = std::fs::metadata(&root).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => ScanError::NotFound(root.clone()),
        _ => ScanError::Other(format!("{}: {e}", root.display())),
    })?;
    if !meta.is_dir() {
        return Err(ScanError::NotADirectory(root));
    }

    let started = Instant::now();
    let cluster = cluster_for(&root);
    let shared = Arc::new(Shared {
        cancel: cancel.clone(),
        files: AtomicU64::new(0),
        dirs: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        skipped: AtomicU64::new(0),
        current: Mutex::new(String::new()),
        cluster,
    });

    let threads = if opts.threads == 0 {
        default_threads()
    } else {
        opts.threads
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .stack_size(64 << 20)
        .build()
        .map_err(|e| ScanError::Other(e.to_string()))?;

    // Progress ticker: every 100 ms until the walk is over.
    let finished = Arc::new(AtomicBool::new(false));
    let ticker = {
        let (sh, fin, tx, cancel) = (shared.clone(), finished.clone(), tx.clone(), cancel.clone());
        std::thread::spawn(move || {
            // always sends at least one Progress, even for a scan that ends at once
            loop {
                if tx.send(ScanEvent::Progress(sh.snapshot(started))).is_err() {
                    // receiver gone: nobody wants the result
                    cancel.store(true, Ordering::Relaxed);
                    break;
                }
                // sleep in small steps so the ticker stops quickly when the walk ends
                for _ in 0..10 {
                    if fin.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                if fin.load(Ordering::Relaxed) {
                    break;
                }
            }
        })
    };

    // The walk runs on its own thread so a cancel is answered at once, even when a worker is
    // stuck inside a slow directory read (antivirus, dead share). Workers see the flag and stop.
    let (done_tx, done_rx) = mpsc::channel();
    {
        let root = root.clone();
        let opts = opts.clone();
        let shared = shared.clone();
        std::thread::spawn(move || {
            let name = root.to_string_lossy().into_owned();
            let tmp = pool.install(|| walk::walk_root(&root, &name, &opts, &shared));
            drop(pool);
            let _ = done_tx.send(tmp);
        });
    }
    let tmp = loop {
        match done_rx.recv_timeout(Duration::from_millis(10)) {
            Ok(tmp) => break Some(tmp),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if cancel.load(Ordering::Relaxed) {
                    break None;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break None,
        }
    };
    finished.store(true, Ordering::Relaxed);
    let _ = ticker.join();

    let tmp = match tmp {
        Some(t) if !cancel.load(Ordering::Relaxed) => t,
        Some(t) => {
            // Freeing millions of names takes a while: do it off the caller's path.
            std::thread::spawn(move || drop(t));
            return Ok(None);
        }
        None if cancel.load(Ordering::Relaxed) => return Ok(None),
        None => return Err(ScanError::Other("scan worker stopped unexpectedly".into())),
    };

    let nodes = walk::flatten(tmp);
    let root_node = &nodes[0];
    let stats = ScanStats {
        files: root_node.files as u64,
        dirs: root_node.dirs as u64 + 1,
        skipped: shared.skipped.load(Ordering::Relaxed),
        elapsed: started.elapsed(),
        cluster_size: cluster,
    };
    Ok(Some(ScanTree {
        root_path: root,
        nodes,
        stats,
    }))
}

#[cfg(test)]
mod tests;
