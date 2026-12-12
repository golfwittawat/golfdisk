//! Duplicate finder (T-C5). Read-only: it only opens files for reading.
//!
//! A file lands in a group only if it satisfies EVERY selected criterion against the others.
//! Content comparison is staged to avoid reading whole files whenever possible:
//! size -> hash of first+last 64 KB -> hash of the whole file (only for survivors).
//! CRC32 mode ends with a byte-for-byte check, so a CRC collision can never create a false group.

use crate::category::ext_of;
use crate::filter::{search, Filter};
use crate::scan::{NodeId, ScanTree};
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CHUNK: u64 = 64 * 1024;
const READ_BUF: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HashKind {
    /// Fast; groups are confirmed byte-for-byte afterwards.
    Crc32,
    /// 256-bit, collisions are not a practical concern.
    Blake3,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DupCriteria {
    /// Compare file content (implies same size).
    pub content: Option<HashKind>,
    pub same_size: bool,
    /// Identical file name (with extension).
    pub same_name: bool,
    /// Identical last-modified time (to the second).
    pub same_date: bool,
    /// Similar name: same extension and names (without extension, after dropping " (1)",
    /// "- Copy", "Copy of") within this Levenshtein distance. `Some(0)` = equal after cleanup.
    pub similar_name: Option<u32>,
    pub skip_empty: bool,
    /// Name comparisons care about upper/lower case.
    pub case_sensitive: bool,
}

impl Default for DupCriteria {
    fn default() -> Self {
        Self {
            content: Some(HashKind::Blake3),
            same_size: true,
            same_name: false,
            same_date: false,
            similar_name: None,
            skip_empty: true,
            case_sensitive: false,
        }
    }
}

impl DupCriteria {
    fn any(&self) -> bool {
        self.content.is_some()
            || self.same_size
            || self.same_name
            || self.same_date
            || self.similar_name.is_some()
    }
}

#[derive(Clone, Debug)]
pub struct DupOptions {
    /// Threads reading files; 0 = 4 (more threads just make a spinning disk seek).
    pub threads: usize,
    /// Largest candidate set for the pairwise "similar name" comparison; above it the
    /// comparison falls back to equal-after-cleanup and `DupResult::similar_truncated` is set.
    pub max_similar_bucket: usize,
}

impl Default for DupOptions {
    fn default() -> Self {
        Self {
            threads: 0,
            max_similar_bucket: 20_000,
        }
    }
}

/// A scanned tree (or a folder of it) to search in. Several sources = cross-drive search.
#[derive(Clone)]
pub struct DupSource {
    pub tree: Arc<ScanTree>,
    pub scope: NodeId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileRef {
    /// Index into the `sources` slice given to the search.
    pub src: u16,
    pub id: NodeId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DupFile {
    pub r: FileRef,
    pub size: u64,
    pub allocated: u64,
    pub modified: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DupGroup {
    /// Sorted by full path.
    pub files: Vec<DupFile>,
    /// Index into `files` of the file that is kept (never offered for deletion).
    pub keeper: usize,
}

impl DupGroup {
    /// On-disk bytes freed by deleting every file except the keeper.
    pub fn reclaimable(&self) -> u64 {
        self.files
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != self.keeper)
            .map(|(_, f)| f.allocated)
            .sum()
    }

    /// Content bytes of the files except the keeper.
    pub fn reclaimable_size(&self) -> u64 {
        self.files
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != self.keeper)
            .map(|(_, f)| f.size)
            .sum()
    }

    /// Files offered for deletion (everything but the keeper).
    pub fn deletable(&self) -> impl Iterator<Item = &DupFile> + '_ {
        self.files
            .iter()
            .enumerate()
            .filter(move |(i, _)| *i != self.keeper)
            .map(|(_, f)| f)
    }

    pub fn choose_keeper(&mut self, rule: &KeepRule, sources: &[DupSource]) {
        let path_len = |f: &DupFile| {
            let s = &sources[f.r.src as usize];
            s.tree.path(f.r.id).as_os_str().len()
        };
        let drive_rank = |f: &DupFile| -> usize {
            let KeepRule::DriveOrder(order) = rule else {
                return 0;
            };
            let root = sources[f.r.src as usize].tree.root_path.to_string_lossy();
            let letter = root.chars().next().map(|c| c.to_ascii_uppercase());
            order
                .iter()
                .position(|c| Some(c.to_ascii_uppercase()) == letter)
                .unwrap_or(usize::MAX)
        };
        let best = self
            .files
            .iter()
            .enumerate()
            .min_by(|(ia, a), (ib, b)| {
                let primary = match rule {
                    KeepRule::Newest => b.modified.cmp(&a.modified),
                    KeepRule::Oldest => a.modified.cmp(&b.modified),
                    KeepRule::ShortestPath => path_len(a).cmp(&path_len(b)),
                    KeepRule::DriveOrder(_) => drive_rank(a).cmp(&drive_rank(b)),
                };
                primary
                    .then_with(|| path_len(a).cmp(&path_len(b)))
                    .then_with(|| a.modified.cmp(&b.modified))
                    .then_with(|| ia.cmp(ib))
            })
            .map(|(i, _)| i);
        if let Some(i) = best {
            self.keeper = i;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeepRule {
    Newest,
    Oldest,
    ShortestPath,
    /// Prefer the first drive letter in the list that holds a copy.
    DriveOrder(Vec<char>),
}

#[derive(Clone, Debug, Default)]
pub struct DupResult {
    /// Biggest `reclaimable()` first.
    pub groups: Vec<DupGroup>,
    pub files_in_groups: u64,
    /// On-disk bytes freed if every non-keeper is deleted.
    pub reclaimable: u64,
    pub reclaimable_size: u64,
    /// Candidate files that could not be opened or read (left out of the result).
    pub unreadable: u64,
    pub similar_truncated: bool,
    pub elapsed: Duration,
}

impl DupResult {
    pub fn apply_keep_rule(&mut self, rule: &KeepRule, sources: &[DupSource]) {
        for g in &mut self.groups {
            g.choose_keeper(rule, sources);
        }
        self.recount();
    }

    /// Recompute the totals after changing a keeper by hand (`group.keeper = i`).
    pub fn recount(&mut self) {
        self.files_in_groups = self.groups.iter().map(|g| g.files.len() as u64).sum();
        self.reclaimable = self.groups.iter().map(|g| g.reclaimable()).sum();
        self.reclaimable_size = self.groups.iter().map(|g| g.reclaimable_size()).sum();
        self.groups
            .sort_by_key(|g| std::cmp::Reverse(g.reclaimable()));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DupStage {
    Collecting,
    Grouping,
    PartialHash,
    FullHash,
    Verify,
    Done,
}

#[derive(Clone, Copy, Debug)]
pub struct DupProgress {
    pub stage: DupStage,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Default)]
pub struct DupMeter {
    stage: AtomicU8,
    done: AtomicU64,
    total: AtomicU64,
}

impl DupMeter {
    fn set(&self, stage: DupStage, total: u64) {
        self.done.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
        self.stage.store(stage as u8, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> DupProgress {
        let stage = match self.stage.load(Ordering::Relaxed) {
            0 => DupStage::Collecting,
            1 => DupStage::Grouping,
            2 => DupStage::PartialHash,
            3 => DupStage::FullHash,
            4 => DupStage::Verify,
            _ => DupStage::Done,
        };
        DupProgress {
            stage,
            done: self.done.load(Ordering::Relaxed),
            total: self.total.load(Ordering::Relaxed),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DupError {
    /// No criterion selected.
    NoCriteria,
    Cancelled,
}

impl std::fmt::Display for DupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DupError::NoCriteria => f.write_str("no duplicate criteria selected"),
            DupError::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for DupError {}

struct Cand {
    r: FileRef,
    size: u64,
    allocated: u64,
    modified: i64,
}

#[derive(Hash, PartialEq, Eq)]
struct Key {
    size: u64,
    name: String,
    date: i64,
    ext: String,
}

type Hash = [u8; 32];

/// Blocking search. `meter` may be read from another thread for progress.
pub fn find_duplicates(
    sources: &[DupSource],
    filter: &Filter,
    criteria: &DupCriteria,
    opts: &DupOptions,
    cancel: &AtomicBool,
    meter: &DupMeter,
) -> Result<DupResult, DupError> {
    if !criteria.any() {
        return Err(DupError::NoCriteria);
    }
    let started = Instant::now();
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err(DupError::Cancelled)
        } else {
            Ok(())
        }
    };

    // ---- collect candidates
    meter.set(DupStage::Collecting, 0);
    let mut cands: Vec<Cand> = Vec::new();
    for (si, s) in sources.iter().enumerate() {
        for id in search(&s.tree, s.scope, filter) {
            let n = s.tree.node(id);
            if criteria.skip_empty && n.size == 0 {
                continue;
            }
            cands.push(Cand {
                r: FileRef { src: si as u16, id },
                size: n.size,
                allocated: n.allocated,
                modified: n.modified,
            });
        }
        check()?;
    }

    // ---- stage 1: cheap keys
    meter.set(DupStage::Grouping, cands.len() as u64);
    let use_size = criteria.same_size || criteria.content.is_some();
    let similar = criteria.similar_name;
    let mut buckets: HashMap<Key, Vec<usize>> = HashMap::new();
    for (i, c) in cands.iter().enumerate() {
        if i % 4096 == 0 {
            check()?;
        }
        let name = &sources[c.r.src as usize].tree.node(c.r.id).name;
        let key = Key {
            size: if use_size { c.size } else { 0 },
            name: if criteria.same_name {
                fold(name, criteria.case_sensitive)
            } else {
                String::new()
            },
            date: if criteria.same_date { c.modified } else { 0 },
            ext: if similar.is_some() {
                fold(ext_of(name), false)
            } else {
                String::new()
            },
        };
        buckets.entry(key).or_default().push(i);
        meter.done.fetch_add(1, Ordering::Relaxed);
    }
    let mut groups: Vec<Vec<usize>> = buckets.into_values().filter(|g| g.len() > 1).collect();

    // ---- similar names
    let mut similar_truncated = false;
    if let Some(k) = similar {
        let mut out = Vec::new();
        for g in groups {
            check()?;
            let (parts, trunc) = cluster_similar(
                &g,
                |i| {
                    let c = &cands[i];
                    clean_stem(
                        &sources[c.r.src as usize].tree.node(c.r.id).name,
                        criteria.case_sensitive,
                    )
                },
                k,
                opts.max_similar_bucket,
            );
            similar_truncated |= trunc;
            out.extend(parts);
        }
        groups = out;
    }

    // ---- one physical file seen through several paths (hard link, followed junction) is not
    // a duplicate of itself: keep a single path per identity
    {
        let paths = |i: usize| sources[cands[i].r.src as usize].tree.path(cands[i].r.id);
        let mut out = Vec::with_capacity(groups.len());
        for g in groups {
            check()?;
            let ids: Vec<Option<(u32, u64)>> = g
                .par_iter()
                .map(|&i| crate::winutil::file_id(&paths(i)))
                .collect();
            let mut seen = std::collections::HashSet::new();
            let kept: Vec<usize> = g
                .iter()
                .zip(ids)
                .filter(|(_, id)| id.is_none_or(|id| seen.insert(id)))
                .map(|(&i, _)| i)
                .collect();
            if kept.len() > 1 {
                out.push(kept);
            }
        }
        groups = out;
    }

    // ---- content
    let unreadable = AtomicU64::new(0);
    if let Some(kind) = criteria.content {
        let threads = if opts.threads == 0 { 4 } else { opts.threads };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .map_err(|_| DupError::Cancelled)?;
        let path_of = |i: usize| -> PathBuf {
            let c = &cands[i];
            sources[c.r.src as usize].tree.path(c.r.id)
        };

        // stage 2: first+last 64 KB (whole file when it is that small)
        let total: u64 = groups.iter().map(|g| g.len() as u64).sum();
        meter.set(DupStage::PartialHash, total);
        groups = refine(
            groups,
            |i| hash_file(&path_of(i), cands[i].size, kind, true).ok(),
            &pool,
            cancel,
            meter,
            &unreadable,
        )?;

        // stage 3: whole file, only where the partial hash did not already cover everything
        let (big, small): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|g| cands[g[0]].size > 2 * CHUNK);
        let total: u64 = big.iter().map(|g| g.len() as u64).sum();
        meter.set(DupStage::FullHash, total);
        let mut refined = refine(
            big,
            |i| hash_file(&path_of(i), cands[i].size, kind, false).ok(),
            &pool,
            cancel,
            meter,
            &unreadable,
        )?;
        refined.extend(small);
        groups = refined;

        // stage 4: CRC32 is not collision-proof -> compare bytes
        if kind == HashKind::Crc32 {
            let total: u64 = groups.iter().map(|g| g.len() as u64).sum();
            meter.set(DupStage::Verify, total);
            let checked: Vec<Result<Vec<Vec<usize>>, DupError>> = pool.install(|| {
                groups
                    .par_iter()
                    .map(|g| {
                        if cancel.load(Ordering::Relaxed) {
                            return Err(DupError::Cancelled);
                        }
                        let r = verify_group(g, &path_of, &unreadable);
                        meter.done.fetch_add(g.len() as u64, Ordering::Relaxed);
                        Ok(r)
                    })
                    .collect()
            });
            let mut out = Vec::new();
            for r in checked {
                out.extend(r?);
            }
            groups = out;
        }
    }
    check()?;

    // ---- build result
    let mut result = DupResult {
        unreadable: unreadable.load(Ordering::Relaxed),
        similar_truncated,
        ..Default::default()
    };
    for g in groups {
        if g.len() < 2 {
            continue;
        }
        let mut files: Vec<(PathBuf, DupFile)> = g
            .iter()
            .map(|&i| {
                let c = &cands[i];
                (
                    sources[c.r.src as usize].tree.path(c.r.id),
                    DupFile {
                        r: c.r,
                        size: c.size,
                        allocated: c.allocated,
                        modified: c.modified,
                    },
                )
            })
            .collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let mut group = DupGroup {
            files: files.into_iter().map(|(_, f)| f).collect(),
            keeper: 0,
        };
        group.choose_keeper(&KeepRule::Oldest, sources);
        result.groups.push(group);
    }
    result.recount();
    result.elapsed = started.elapsed();
    meter.set(DupStage::Done, 0);
    Ok(result)
}

fn fold(s: &str, case_sensitive: bool) -> String {
    if case_sensitive {
        s.to_string()
    } else {
        s.to_lowercase()
    }
}

/// Re-group every group by a key computed in parallel; keys that fail (`None`) drop the file.
fn refine<K: std::hash::Hash + Eq + Send>(
    groups: Vec<Vec<usize>>,
    key: impl Fn(usize) -> Option<K> + Sync,
    pool: &rayon::ThreadPool,
    cancel: &AtomicBool,
    meter: &DupMeter,
    unreadable: &AtomicU64,
) -> Result<Vec<Vec<usize>>, DupError> {
    let flat: Vec<(usize, usize)> = groups
        .iter()
        .enumerate()
        .flat_map(|(gi, g)| g.iter().map(move |&m| (gi, m)))
        .collect();
    let keys: Vec<Option<K>> = pool.install(|| {
        flat.par_iter()
            .map(|&(_, m)| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let k = key(m);
                if k.is_none() {
                    unreadable.fetch_add(1, Ordering::Relaxed);
                }
                meter.done.fetch_add(1, Ordering::Relaxed);
                k
            })
            .collect()
    });
    if cancel.load(Ordering::Relaxed) {
        return Err(DupError::Cancelled);
    }
    let mut map: HashMap<(usize, K), Vec<usize>> = HashMap::new();
    for ((gi, m), k) in flat.into_iter().zip(keys) {
        if let Some(k) = k {
            map.entry((gi, k)).or_default().push(m);
        }
    }
    Ok(map.into_values().filter(|g| g.len() > 1).collect())
}

/// Hash of the whole file, or (partial) of its first and last `CHUNK` bytes.
/// A file small enough that the two chunks cover it is always hashed completely.
fn hash_file(
    path: &std::path::Path,
    size: u64,
    kind: HashKind,
    partial: bool,
) -> std::io::Result<Hash> {
    let mut f = File::open(path)?;
    let mut h = Hasher::new(kind);
    let mut buf = vec![0u8; READ_BUF];
    if partial && size > 2 * CHUNK {
        let n = CHUNK as usize;
        f.read_exact(&mut buf[..n])?;
        h.update(&buf[..n]);
        f.seek(SeekFrom::Start(size - CHUNK))?;
        f.read_exact(&mut buf[..n])?;
        h.update(&buf[..n]);
    } else {
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
    }
    Ok(h.finish())
}

enum Hasher {
    Crc(crc32fast::Hasher),
    B3(Box<blake3::Hasher>),
}

impl Hasher {
    fn new(k: HashKind) -> Hasher {
        match k {
            HashKind::Crc32 => Hasher::Crc(crc32fast::Hasher::new()),
            HashKind::Blake3 => Hasher::B3(Box::new(blake3::Hasher::new())),
        }
    }
    fn update(&mut self, b: &[u8]) {
        match self {
            Hasher::Crc(h) => h.update(b),
            Hasher::B3(h) => {
                h.update(b);
            }
        }
    }
    fn finish(self) -> Hash {
        let mut out = [0u8; 32];
        match self {
            Hasher::Crc(h) => out[..4].copy_from_slice(&h.finalize().to_le_bytes()),
            Hasher::B3(h) => out = *h.finalize().as_bytes(),
        }
        out
    }
}

/// Split a group into sets of byte-identical files (unreadable files drop out).
pub(crate) fn verify_group(
    group: &[usize],
    path_of: &(impl Fn(usize) -> PathBuf + Sync),
    unreadable: &AtomicU64,
) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut remaining: Vec<usize> = group.to_vec();
    while remaining.len() > 1 {
        let reference = remaining[0];
        // a reference that cannot be opened must not sink the whole group
        if File::open(path_of(reference)).is_err() {
            unreadable.fetch_add(1, Ordering::Relaxed);
            remaining.remove(0);
            continue;
        }
        let mut same = vec![reference];
        let mut other = Vec::new();
        for &m in &remaining[1..] {
            match files_equal(&path_of(reference), &path_of(m)) {
                Ok(true) => same.push(m),
                Ok(false) => other.push(m),
                Err(_) => {
                    unreadable.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        if same.len() > 1 {
            out.push(same);
        }
        remaining = other;
    }
    out
}

/// Byte-for-byte comparison.
pub fn files_equal(a: &std::path::Path, b: &std::path::Path) -> std::io::Result<bool> {
    let (mut fa, mut fb) = (File::open(a)?, File::open(b)?);
    if fa.metadata()?.len() != fb.metadata()?.len() {
        return Ok(false);
    }
    let mut ba = vec![0u8; 256 * 1024];
    let mut bb = vec![0u8; 256 * 1024];
    loop {
        let na = read_full(&mut fa, &mut ba)?;
        let nb = read_full(&mut fb, &mut bb)?;
        if na != nb || ba[..na] != bb[..nb] {
            return Ok(false);
        }
        if na == 0 {
            return Ok(true);
        }
    }
}

fn read_full(f: &mut File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        let r = f.read(&mut buf[n..])?;
        if r == 0 {
            break;
        }
        n += r;
    }
    Ok(n)
}

// ---------------------------------------------------------------- similar names

/// Name without extension, lower-cased (unless case-sensitive), with copy suffixes removed:
/// `photo (1)`, `photo - Copy`, `photo - Copy (2)`, `photo copy`, `Copy of photo`, `สำเนา`.
pub fn clean_stem(name: &str, case_sensitive: bool) -> String {
    let ext = ext_of(name);
    let stem = &name[..name.len() - if ext.is_empty() { 0 } else { ext.len() + 1 }];
    let mut s = fold(stem, case_sensitive).trim().to_string();
    loop {
        let before = s.len();
        // trailing " (123)"
        if s.ends_with(')') {
            if let Some(open) = s.rfind(" (") {
                let inner = &s[open + 2..s.len() - 1];
                if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit()) {
                    s.truncate(open);
                }
            }
        }
        for suffix in [" - copy", " copy", "_copy", " - สำเนา", " สำเนา"] {
            let low = s.to_lowercase();
            // only cut when lower-casing kept the byte length (always true for ASCII/Thai)
            if low.len() == s.len() && low.ends_with(suffix) {
                s.truncate(s.len() - suffix.len());
            }
        }
        for prefix in ["copy of ", "สำเนาของ "] {
            let low = s.to_lowercase();
            if low.len() == s.len() && low.starts_with(prefix) {
                s = s[prefix.len()..].to_string();
            }
        }
        s = s.trim().to_string();
        if s.len() == before {
            break;
        }
    }
    s
}

/// Cluster `members` whose cleaned stems are within `k` edits (connected components).
/// Returns the clusters with at least two members and whether the bucket was too big.
fn cluster_similar(
    members: &[usize],
    stem: impl Fn(usize) -> String,
    k: u32,
    cap: usize,
) -> (Vec<Vec<usize>>, bool) {
    let stems: Vec<Vec<char>> = members.iter().map(|&m| stem(m).chars().collect()).collect();
    let n = members.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], x: usize) -> usize {
        let mut r = x;
        while p[r] != r {
            r = p[r];
        }
        let mut c = x;
        while p[c] != r {
            let next = p[c];
            p[c] = r;
            c = next;
        }
        r
    }
    let truncated = n > cap;
    if truncated || k == 0 {
        // equal after cleanup
        let mut by: HashMap<&[char], usize> = HashMap::new();
        for (i, s) in stems.iter().enumerate() {
            match by.get(s.as_slice()) {
                Some(&j) => {
                    let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                    parent[a] = b;
                }
                None => {
                    by.insert(s.as_slice(), i);
                }
            }
        }
    } else {
        // sort by length so we can stop comparing once the length gap exceeds k
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| stems[i].len());
        for (oi, &i) in order.iter().enumerate() {
            for &j in &order[oi + 1..] {
                if stems[j].len() - stems[i].len() > k as usize {
                    break;
                }
                if find(&mut parent, i) != find(&mut parent, j) && within(&stems[i], &stems[j], k) {
                    let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                    parent[a] = b;
                }
            }
        }
    }
    let mut comps: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &m) in members.iter().enumerate() {
        let r = find(&mut parent, i);
        comps.entry(r).or_default().push(m);
    }
    (
        comps.into_values().filter(|c| c.len() > 1).collect(),
        truncated,
    )
}

/// Levenshtein distance <= k (aborts early once every cell of a row exceeds k).
pub fn within(a: &[char], b: &[char], k: u32) -> bool {
    let k = k as usize;
    if a.len().abs_diff(b.len()) > k {
        return false;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        let mut row_min = cur[0];
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
            row_min = row_min.min(cur[j + 1]);
        }
        if row_min > k {
            return false;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()] <= k
}

// ---------------------------------------------------------------- background handle

#[derive(Debug)]
pub enum DupEvent {
    Progress(DupProgress),
    Done(Box<DupResult>),
    Cancelled,
    Failed(DupError),
}

pub struct DupHandle {
    pub events: Receiver<DupEvent>,
    cancel: Arc<AtomicBool>,
}

impl DupHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for DupHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Run the search on a background thread; progress every 100 ms.
pub fn start_find(
    sources: Vec<DupSource>,
    filter: Filter,
    criteria: DupCriteria,
    opts: DupOptions,
) -> DupHandle {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let meter = Arc::new(DupMeter::default());
    let finished = Arc::new(AtomicBool::new(false));
    {
        let (tx, meter, finished, cancel) =
            (tx.clone(), meter.clone(), finished.clone(), cancel.clone());
        std::thread::spawn(move || {
            while !finished.load(Ordering::Relaxed) {
                if tx.send(DupEvent::Progress(meter.snapshot())).is_err() {
                    cancel.store(true, Ordering::Relaxed);
                    break;
                }
                for _ in 0..10 {
                    if finished.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        });
    }
    let c2 = cancel.clone();
    std::thread::spawn(move || {
        let r = find_duplicates(&sources, &filter, &criteria, &opts, &c2, &meter);
        finished.store(true, Ordering::Relaxed);
        let _ = tx.send(match r {
            Ok(res) => DupEvent::Done(Box::new(res)),
            Err(DupError::Cancelled) => DupEvent::Cancelled,
            Err(e) => DupEvent::Failed(e),
        });
    });
    DupHandle { events: rx, cancel }
}

#[cfg(test)]
mod tests;
