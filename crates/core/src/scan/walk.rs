//! Parallel directory walk. Each folder is read by one task; sub-folders are handed to rayon.
//! Read-only: only `read_dir`, metadata and `GetCompressedFileSizeW` are used.

use super::tree::*;
use super::{ScanOptions, Shared};
use crate::winutil::wide;
use rayon::prelude::*;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, NO_ERROR};
use windows::Win32::Storage::FileSystem::GetCompressedFileSizeW;

const ATTR_HIDDEN: u32 = 0x2;
const ATTR_SYSTEM: u32 = 0x4;
const ATTR_DIR: u32 = 0x10;
const ATTR_SPARSE: u32 = 0x200;
const ATTR_REPARSE: u32 = 0x400;
const ATTR_COMPRESSED: u32 = 0x800;
const ATTR_OFFLINE: u32 = 0x1000;

pub(super) struct TmpFile {
    name: Box<str>,
    size: u64,
    allocated: u64,
    modified: i64,
    accessed: i64,
    created: i64,
    flags: u8,
}

pub(super) struct TmpDir {
    pub name: Box<str>,
    modified: i64,
    accessed: i64,
    created: i64,
    flags: u8,
    files: Vec<TmpFile>,
    dirs: Vec<TmpDir>,
    // totals (whole subtree)
    size: u64,
    allocated: u64,
    file_total: u32,
    dir_total: u32,
}

pub(super) fn filetime_to_unix(ft: u64) -> i64 {
    if ft == 0 {
        0
    } else {
        (ft / 10_000_000) as i64 - 11_644_473_600
    }
}

fn flags_from_attr(attr: u32) -> u8 {
    let mut f = 0;
    if attr & ATTR_HIDDEN != 0 {
        f |= F_HIDDEN;
    }
    if attr & ATTR_SYSTEM != 0 {
        f |= F_SYSTEM;
    }
    if attr & ATTR_REPARSE != 0 {
        f |= F_REPARSE;
    }
    f
}

/// `\\?\` form for paths over the old 260 limit (needed by our direct Win32 calls).
pub(crate) fn verbatim(p: &Path) -> PathBuf {
    let s = p.as_os_str().to_string_lossy();
    if s.len() < 240 || s.starts_with(r"\\?\") {
        return p.to_path_buf();
    }
    if let Some(unc) = s.strip_prefix(r"\\") {
        PathBuf::from(format!(r"\\?\UNC\{unc}"))
    } else {
        PathBuf::from(format!(r"\\?\{s}"))
    }
}

/// Bytes the disk reserves for a compressed/sparse file; `None` if the call fails.
fn compressed_size(path: &Path) -> Option<u64> {
    let w = wide(verbatim(path));
    let mut high = 0u32;
    // SAFETY: NUL-terminated path and a valid out-pointer for the duration of the call.
    let low = unsafe { GetCompressedFileSizeW(PCWSTR(w.as_ptr()), Some(&mut high)) };
    if low == u32::MAX && unsafe { GetLastError() } != NO_ERROR {
        return None;
    }
    Some(((high as u64) << 32) | low as u64)
}

pub(crate) fn round_up(size: u64, cluster: u64) -> u64 {
    if cluster == 0 || size == 0 {
        size
    } else {
        size.div_ceil(cluster) * cluster
    }
}

pub(super) fn walk_root(root: &Path, name: &str, opts: &ScanOptions, sh: &Shared) -> TmpDir {
    let meta = std::fs::metadata(root).ok();
    let mut d = new_dir(name.into(), meta.as_ref());
    d.flags &= !F_REPARSE; // the folder the user asked for is always entered
    fill_dir(&mut d, root, opts, sh, &[]);
    d
}

fn new_dir(name: Box<str>, meta: Option<&std::fs::Metadata>) -> TmpDir {
    let (m, a, c, flags) = match meta {
        Some(m) => (
            filetime_to_unix(m.last_write_time()),
            filetime_to_unix(m.last_access_time()),
            filetime_to_unix(m.creation_time()),
            flags_from_attr(m.file_attributes()) | F_DIR,
        ),
        None => (0, 0, 0, F_DIR),
    };
    TmpDir {
        name,
        modified: m,
        accessed: a,
        created: c,
        flags,
        files: Vec::new(),
        dirs: Vec::new(),
        size: 0,
        allocated: 0,
        file_total: 0,
        dir_total: 0,
    }
}

/// Real folder a followed junction leads to, or `None` when following it would loop:
/// the target is the current folder or one of its ancestors, was already entered through
/// another junction on this way down, or too many junctions are stacked.
fn followed_target(link: &Path, current: &Path, chain: &[PathBuf]) -> Option<PathBuf> {
    const MAX_HOPS: usize = 16;
    if chain.len() >= MAX_HOPS {
        return None;
    }
    let target = std::fs::canonicalize(link).ok()?;
    if chain.contains(&target) {
        return None;
    }
    let here = std::fs::canonicalize(current).ok()?;
    if here.starts_with(&target) {
        return None;
    }
    Some(target)
}

fn fill_dir(d: &mut TmpDir, path: &Path, opts: &ScanOptions, sh: &Shared, chain: &[PathBuf]) {
    if sh.cancel.load(Ordering::Relaxed) {
        return;
    }
    let rd = match std::fs::read_dir(path) {
        Ok(r) => r,
        Err(_) => {
            d.flags |= F_DENIED;
            sh.skipped.fetch_add(1, Ordering::Relaxed);
            return;
        }
    };

    // Show the current folder now and then (try_lock: never wait for the progress reader).
    let n = sh.dirs.fetch_add(1, Ordering::Relaxed);
    if n.is_multiple_of(32) {
        if let Ok(mut cur) = sh.current.try_lock() {
            *cur = path.to_string_lossy().into_owned();
        }
    }

    let mut sub: Vec<(PathBuf, TmpDir, Option<PathBuf>)> = Vec::new();
    let mut batch = 0u64;
    for entry in rd {
        let Ok(entry) = entry else {
            sh.skipped.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        batch += 1;
        if batch.is_multiple_of(512) && sh.cancel.load(Ordering::Relaxed) {
            return;
        }
        let Ok(meta) = entry.metadata() else {
            sh.skipped.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        let attr = meta.file_attributes();
        if attr & ATTR_HIDDEN != 0 && !opts.include_hidden {
            continue;
        }
        let name: Box<str> = entry.file_name().to_string_lossy().into();

        if attr & ATTR_DIR != 0 {
            if attr & ATTR_SYSTEM != 0 && opts.skip_system_dirs {
                continue;
            }
            let child = new_dir(name, Some(&meta));
            if attr & ATTR_REPARSE != 0 && !opts.follow_junctions {
                // keep the entry (size 0), do not descend: avoids loops and double counting
                d.dirs.push(child);
            } else if attr & ATTR_REPARSE != 0 {
                match followed_target(&entry.path(), path, chain) {
                    Some(target) => sub.push((entry.path(), child, Some(target))),
                    // would loop: keep the entry empty, like an unfollowed junction
                    None => d.dirs.push(child),
                }
            } else {
                sub.push((entry.path(), child, None));
            }
        } else {
            let size = meta.file_size();
            let mut flags = flags_from_attr(attr);
            let cluster = sh.cluster as u64;
            let allocated =
                if attr & (ATTR_COMPRESSED | ATTR_SPARSE | ATTR_OFFLINE | ATTR_REPARSE) != 0 {
                    match compressed_size(&entry.path()) {
                        Some(v) => {
                            flags |= F_COMPRESSED;
                            v
                        }
                        None => round_up(size, cluster),
                    }
                } else {
                    round_up(size, cluster)
                };
            d.files.push(TmpFile {
                name,
                size,
                allocated,
                modified: filetime_to_unix(meta.last_write_time()),
                accessed: filetime_to_unix(meta.last_access_time()),
                created: filetime_to_unix(meta.creation_time()),
                flags,
            });
        }
    }
    sh.files.fetch_add(d.files.len() as u64, Ordering::Relaxed);
    sh.bytes
        .fetch_add(d.files.iter().map(|f| f.size).sum(), Ordering::Relaxed);

    // Sub-folders in parallel.
    let done: Vec<TmpDir> = sub
        .into_par_iter()
        .map(|(p, mut child, hop)| {
            match hop {
                Some(target) => {
                    let mut next = chain.to_vec();
                    next.push(target);
                    fill_dir(&mut child, &p, opts, sh, &next);
                }
                None => fill_dir(&mut child, &p, opts, sh, chain),
            }
            child
        })
        .collect();
    d.dirs.extend(done);
    if sh.cancel.load(Ordering::Relaxed) {
        return; // result is thrown away: skip totals and sorting
    }

    // Totals + sort (biggest first) so the flatten step can emit contiguous sorted children.
    let mut size = 0u64;
    let mut alloc = 0u64;
    let mut files = d.files.len() as u32;
    let mut dirs = d.dirs.len() as u32;
    for f in &d.files {
        size += f.size;
        alloc += f.allocated;
    }
    for c in &d.dirs {
        size += c.size;
        alloc += c.allocated;
        files += c.file_total;
        dirs += c.dir_total;
    }
    d.size = size;
    d.allocated = alloc;
    d.file_total = files;
    d.dir_total = dirs;
    d.files
        .sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    d.dirs
        .sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
}

/// Turn the temporary tree into the arena. Consumes folders as it goes to keep peak memory low.
pub(super) fn flatten(root: TmpDir) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::with_capacity((root.file_total + root.dir_total) as usize + 1);
    nodes.push(dir_node(&root, NO_NODE));
    // queue of (id, folder) whose children are not emitted yet
    let mut queue: std::collections::VecDeque<(NodeId, TmpDir)> = std::collections::VecDeque::new();
    queue.push_back((0, root));
    while let Some((id, mut d)) = queue.pop_front() {
        let files = std::mem::take(&mut d.files);
        let dirs = std::mem::take(&mut d.dirs);
        let first = nodes.len() as NodeId;
        let count = (files.len() + dirs.len()) as u32;
        {
            let me = &mut nodes[id as usize];
            me.first_child = first;
            me.child_count = count;
        }
        // merge the two sorted lists by size desc
        let mut fi = files.into_iter().peekable();
        let mut di = dirs.into_iter().peekable();
        loop {
            let take_file = match (fi.peek(), di.peek()) {
                (Some(f), Some(c)) => f.size > c.size || (f.size == c.size && f.name <= c.name),
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => break,
            };
            if take_file {
                let f = fi.next().expect("peeked");
                nodes.push(Node {
                    name: f.name,
                    parent: id,
                    first_child: 0,
                    child_count: 0,
                    files: 0,
                    dirs: 0,
                    size: f.size,
                    allocated: f.allocated,
                    modified: f.modified,
                    accessed: f.accessed,
                    created: f.created,
                    flags: f.flags,
                });
            } else {
                let c = di.next().expect("peeked");
                let cid = nodes.len() as NodeId;
                nodes.push(dir_node(&c, id));
                queue.push_back((cid, c));
            }
        }
    }
    nodes
}

fn dir_node(d: &TmpDir, parent: NodeId) -> Node {
    Node {
        name: d.name.clone(),
        parent,
        first_child: 0,
        child_count: 0,
        files: d.file_total,
        dirs: d.dir_total,
        size: d.size,
        allocated: d.allocated,
        modified: d.modified,
        accessed: d.accessed,
        created: d.created,
        flags: d.flags,
    }
}
