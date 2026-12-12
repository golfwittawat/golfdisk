//! File operations (T-C6). THE ONLY place in GolfDisk that changes files.
//!
//! * delete goes to the Recycle Bin by default; permanent delete needs `permanent_confirmed`;
//! * every item gets a row in the operation log (CSV, UTF-8 with BOM) BEFORE it is reported;
//! * one failing item (locked file, no permission...) never stops the rest of the batch;
//! * drive roots and core system folders are refused.

use crate::scan::ScanTree;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const ATTR_READONLY: u32 = 0x1;
const ATTR_DIR: u32 = 0x10;
const ATTR_REPARSE: u32 = 0x400;

/// Directory by attribute. `Metadata::is_dir` is false for junctions/symlinked folders.
fn is_dir_attr(m: &fs::Metadata) -> bool {
    m.file_attributes() & ATTR_DIR != 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpKind {
    /// Move to the Recycle Bin (recoverable). The default way to delete.
    Recycle,
    /// Delete for good. Needs `OpRequest::permanent_confirmed`.
    PermanentDelete,
    Move,
    Copy,
}

impl OpKind {
    /// Code written to the log.
    pub fn code(self) -> &'static str {
        match self {
            OpKind::Recycle => "RECYCLE",
            OpKind::PermanentDelete => "DELETE",
            OpKind::Move => "MOVE",
            OpKind::Copy => "COPY",
        }
    }
}

/// What to do when the destination name already exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collision {
    Skip,
    /// `name (2).ext`
    Rename,
    /// Replace files (folders are merged).
    Overwrite,
}

#[derive(Clone, Debug)]
pub struct OpItem {
    pub path: PathBuf,
    /// Known size in bytes (from the scan) so the log needs no extra walk.
    pub size: Option<u64>,
}

impl From<PathBuf> for OpItem {
    fn from(path: PathBuf) -> Self {
        OpItem { path, size: None }
    }
}

#[derive(Clone, Debug)]
pub struct OpRequest {
    pub kind: OpKind,
    pub items: Vec<OpItem>,
    /// Target folder for `Move` / `Copy`.
    pub dest_dir: Option<PathBuf>,
    pub collision: Collision,
    /// The user confirmed a permanent delete in the red dialog.
    pub permanent_confirmed: bool,
}

impl OpRequest {
    pub fn recycle(items: Vec<OpItem>) -> Self {
        Self {
            kind: OpKind::Recycle,
            items,
            dest_dir: None,
            collision: Collision::Skip,
            permanent_confirmed: false,
        }
    }

    /// `confirmed` must come from the user's click in the confirmation popup.
    pub fn permanent_delete(items: Vec<OpItem>, confirmed: bool) -> Self {
        Self {
            kind: OpKind::PermanentDelete,
            items,
            dest_dir: None,
            collision: Collision::Skip,
            permanent_confirmed: confirmed,
        }
    }

    pub fn transfer(kind: OpKind, items: Vec<OpItem>, dest: PathBuf, collision: Collision) -> Self {
        debug_assert!(matches!(kind, OpKind::Move | OpKind::Copy));
        Self {
            kind,
            items,
            dest_dir: Some(dest),
            collision,
            permanent_confirmed: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpStatus {
    Ok,
    Skipped(String),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct OpOutcome {
    pub kind: OpKind,
    pub src: PathBuf,
    pub dest: Option<PathBuf>,
    pub size: u64,
    pub status: OpStatus,
}

#[derive(Clone, Debug, Default)]
pub struct OpReport {
    pub outcomes: Vec<OpOutcome>,
    /// Stopped before the end (cancel, or the log could not be written).
    pub stopped_early: bool,
}

impl OpReport {
    pub fn ok_count(&self) -> usize {
        self.count(|s| matches!(s, OpStatus::Ok))
    }
    pub fn failed_count(&self) -> usize {
        self.count(|s| matches!(s, OpStatus::Failed(_)))
    }
    pub fn skipped_count(&self) -> usize {
        self.count(|s| matches!(s, OpStatus::Skipped(_)))
    }
    /// Bytes of the items that succeeded.
    pub fn bytes_ok(&self) -> u64 {
        self.outcomes
            .iter()
            .filter(|o| o.status == OpStatus::Ok)
            .map(|o| o.size)
            .sum()
    }
    fn count(&self, f: impl Fn(&OpStatus) -> bool) -> usize {
        self.outcomes.iter().filter(|o| f(&o.status)).count()
    }

    /// Take deleted / moved items out of the tree's numbers so the screen updates without a rescan.
    /// Copies do not change the tree. Returns how many nodes were removed.
    pub fn apply_to_tree(&self, tree: &mut ScanTree) -> usize {
        let mut n = 0;
        for o in &self.outcomes {
            let removes = matches!(
                o.kind,
                OpKind::Recycle | OpKind::PermanentDelete | OpKind::Move
            );
            if o.status == OpStatus::Ok && removes {
                if let Some(id) = tree.find(&o.src) {
                    if tree.subtract(id) {
                        n += 1;
                    }
                }
            }
        }
        n
    }
}

#[derive(Debug)]
pub enum OpError {
    /// The operation log could not be opened, so nothing was touched.
    LogUnavailable(String),
    MissingDestination,
}

impl std::fmt::Display for OpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpError::LogUnavailable(e) => write!(f, "cannot open operation log: {e}"),
            OpError::MissingDestination => f.write_str("destination folder is required"),
        }
    }
}

impl std::error::Error for OpError {}

// ------------------------------------------------------------------ operation log

/// CSV log of every file operation, appended and flushed per item.
pub struct OpLog {
    path: PathBuf,
    file: File,
}

const LOG_HEADER: [&str; 7] = [
    "เวลา",
    "การกระทำ",
    "ต้นทาง",
    "ปลายทาง",
    "ขนาด (byte)",
    "ผล",
    "รายละเอียด",
];

impl OpLog {
    /// `%APPDATA%\GolfDisk\logs\oplog-YYYYMMDD.csv` (one file per day, appended).
    pub fn open_default() -> io::Result<OpLog> {
        let dir = crate::settings::logs_dir();
        fs::create_dir_all(&dir)?;
        let now = local_now();
        Self::open(&dir.join(format!("oplog-{:04}{:02}{:02}.csv", now.0, now.1, now.2)))
    }

    pub fn open(path: &Path) -> io::Result<OpLog> {
        if let Some(d) = path.parent() {
            fs::create_dir_all(d)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        if file.metadata()?.len() == 0 {
            file.write_all(&[0xEF, 0xBB, 0xBF])?; // BOM: Excel reads Thai correctly
            write_row(&mut file, &LOG_HEADER)?;
        }
        Ok(OpLog {
            path: path.to_path_buf(),
            file,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn append(&mut self, o: &OpOutcome) -> io::Result<()> {
        let now = local_now();
        let time = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            now.0, now.1, now.2, now.3, now.4, now.5
        );
        let (result, detail) = match &o.status {
            OpStatus::Ok => ("OK", String::new()),
            OpStatus::Skipped(r) => ("SKIPPED", r.clone()),
            OpStatus::Failed(r) => ("FAILED", r.clone()),
        };
        write_row(
            &mut self.file,
            &[
                &time,
                o.kind.code(),
                &o.src.to_string_lossy(),
                &o.dest
                    .as_ref()
                    .map(|d| d.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                &o.size.to_string(),
                result,
                &detail,
            ],
        )?;
        self.file.flush()
    }
}

fn write_row(f: &mut File, cols: &[&str]) -> io::Result<()> {
    let mut w = csv::WriterBuilder::new()
        .has_headers(false)
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    w.write_record(cols).map_err(io::Error::other)?;
    let bytes = w.into_inner().map_err(io::Error::other)?;
    f.write_all(&bytes)
}

/// (year, month, day, hour, minute, second) in local time.
fn local_now() -> (u16, u16, u16, u16, u16, u16) {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: no arguments, returns a plain struct.
    let t = unsafe { GetLocalTime() };
    (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

// ------------------------------------------------------------------ running

/// Run a batch. `progress(done, total)` is called after each item.
/// Returns `Err` only when nothing was touched (no log / no destination).
pub fn run_op(
    req: &OpRequest,
    log: &mut OpLog,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<OpReport, OpError> {
    if matches!(req.kind, OpKind::Move | OpKind::Copy) && req.dest_dir.is_none() {
        return Err(OpError::MissingDestination);
    }
    let mut report = OpReport::default();
    let total = req.items.len();
    for (i, item) in req.items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.stopped_early = true;
            break;
        }
        // never walk a protected path just to log its size
        let size = match item.size {
            Some(s) => s,
            None if refuse(&item.path).is_some() => 0,
            None => size_of_path(&item.path),
        };
        let (status, dest) = do_item(req, &item.path);
        let outcome = OpOutcome {
            kind: req.kind,
            src: item.path.clone(),
            dest,
            size,
            status,
        };
        // log first: no log row, no success report
        if let Err(e) = log.append(&outcome) {
            let mut o = outcome;
            if o.status == OpStatus::Ok {
                o.status = OpStatus::Failed(format!("done, but the log could not be written: {e}"));
            }
            report.outcomes.push(o);
            report.stopped_early = true;
            break;
        }
        report.outcomes.push(outcome);
        progress(i + 1, total);
    }
    Ok(report)
}

fn do_item(req: &OpRequest, src: &Path) -> (OpStatus, Option<PathBuf>) {
    if let Some(why) = refuse(src) {
        return (OpStatus::Failed(why.into()), None);
    }
    match fs::symlink_metadata(src) {
        Ok(_) => {}
        Err(e) => return (OpStatus::Failed(describe(&e)), None),
    }
    match req.kind {
        OpKind::Recycle => (
            match trash::delete(src) {
                Ok(()) => OpStatus::Ok,
                Err(e) => OpStatus::Failed(e.to_string()),
            },
            None,
        ),
        OpKind::PermanentDelete => {
            if !req.permanent_confirmed {
                return (
                    OpStatus::Failed("permanent delete was not confirmed".into()),
                    None,
                );
            }
            match delete_tree(src) {
                Ok(()) => (OpStatus::Ok, None),
                Err(msg) => (OpStatus::Failed(msg), None),
            }
        }
        OpKind::Copy | OpKind::Move => {
            let dest_dir = req.dest_dir.as_deref().expect("checked in run_op");
            transfer(req.kind, src, dest_dir, req.collision)
        }
    }
}

/// Reason a path must never be touched, if any.
pub(crate) fn refuse(p: &Path) -> Option<&'static str> {
    if !p.is_absolute() {
        return Some("path is not absolute");
    }
    if p.parent().is_none() {
        return Some("drive root is protected");
    }
    // compare real locations: `\\?\` prefixes, `..`, `/`, 8.3 short names, subst drives and
    // links all resolve to one canonical spelling first
    let me = loose_canonical(p);
    if me.len() <= 2 {
        return Some("drive root is protected");
    }
    for var in [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "USERPROFILE",
    ] {
        if let Some(v) = std::env::var_os(var) {
            let prot = loose_canonical(Path::new(&v));
            // the folder itself, or any folder that contains it (deleting C:\Users takes the profile)
            if prot == me || prot.starts_with(&format!("{me}\\")) {
                return Some("system folder is protected");
            }
        }
    }
    None
}

fn describe(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::NotFound => "not found".into(),
        io::ErrorKind::PermissionDenied => "access denied".into(),
        _ => match e.raw_os_error() {
            Some(32) | Some(33) => "file is in use".into(),
            _ => e.to_string(),
        },
    }
}

fn size_of_path(p: &Path) -> u64 {
    match fs::symlink_metadata(p) {
        Ok(m) if is_dir_attr(&m) && m.file_attributes() & ATTR_REPARSE == 0 => {
            let mut total = 0;
            if let Ok(rd) = fs::read_dir(p) {
                for e in rd.flatten() {
                    total += size_of_path(&e.path());
                }
            }
            total
        }
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// Delete everything it can; one failure does not stop the rest. Junctions/links are removed,
/// never followed.
fn delete_tree(p: &Path) -> Result<(), String> {
    let mut failures: Vec<String> = Vec::new();
    delete_rec(p, &mut failures);
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} item(s) could not be deleted, first: {}",
            failures.len(),
            failures[0]
        ))
    }
}

fn delete_rec(p: &Path, failures: &mut Vec<String>) {
    let meta = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) => {
            failures.push(format!("{}: {}", p.display(), describe(&e)));
            return;
        }
    };
    let is_link = meta.file_attributes() & ATTR_REPARSE != 0;
    if is_dir_attr(&meta) {
        if !is_link {
            match fs::read_dir(p) {
                Ok(rd) => {
                    for e in rd.flatten() {
                        delete_rec(&e.path(), failures);
                    }
                }
                Err(e) => {
                    failures.push(format!("{}: {}", p.display(), describe(&e)));
                    return;
                }
            }
        }
        if let Err(e) = remove_with_retry(p, true) {
            failures.push(format!("{}: {}", p.display(), describe(&e)));
        }
    } else if let Err(e) = remove_with_retry(p, false) {
        failures.push(format!("{}: {}", p.display(), describe(&e)));
    }
}

/// Clear the Windows read-only attribute (Windows only: no Unix permission semantics here).
#[allow(clippy::permissions_set_readonly_false)]
fn clear_readonly(p: &Path, m: &fs::Metadata) {
    let mut perm = m.permissions();
    perm.set_readonly(false);
    let _ = fs::set_permissions(p, perm);
}

fn remove_with_retry(p: &Path, dir: bool) -> io::Result<()> {
    let attempt = || {
        if dir {
            fs::remove_dir(p)
        } else {
            fs::remove_file(p)
        }
    };
    match attempt() {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            // read-only attribute is the usual cause
            if let Ok(m) = fs::symlink_metadata(p) {
                if m.file_attributes() & ATTR_READONLY != 0 {
                    clear_readonly(p, &m);
                    return attempt();
                }
            }
            Err(e)
        }
        other => other,
    }
}

enum Target {
    Use(PathBuf),
    Skip,
}

fn pick_target(dst: PathBuf, policy: Collision) -> Target {
    if fs::symlink_metadata(&dst).is_err() {
        return Target::Use(dst);
    }
    match policy {
        Collision::Skip => Target::Skip,
        Collision::Overwrite => Target::Use(dst),
        Collision::Rename => {
            let parent = dst.parent().map(Path::to_path_buf).unwrap_or_default();
            let name = dst.file_name().map(|n| n.to_string_lossy().into_owned());
            let name = name.unwrap_or_default();
            let (stem, ext) = match name.rfind('.') {
                Some(i) if i > 0 => (&name[..i], &name[i..]),
                _ => (name.as_str(), ""),
            };
            for n in 2.. {
                let cand = parent.join(format!("{stem} ({n}){ext}"));
                if fs::symlink_metadata(&cand).is_err() {
                    return Target::Use(cand);
                }
            }
            unreachable!()
        }
    }
}

/// Lower-case, `\`-separated, no `\?\` prefix; `..` and links resolved through the nearest
/// existing ancestor, so `D:/a/f/child` and `D:` compare the way Windows sees them.
fn loose_canonical(p: &Path) -> String {
    let mut existing = p.to_path_buf();
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let base = loop {
        if let Ok(c) = fs::canonicalize(&existing) {
            break c;
        }
        match (
            existing.file_name().map(|n| n.to_os_string()),
            existing.parent(),
        ) {
            (Some(n), Some(par)) => {
                rest.push(n);
                existing = par.to_path_buf();
            }
            _ => break existing,
        }
    };
    let mut full = base;
    for r in rest.iter().rev() {
        if r != ".." && r != "." {
            full.push(r);
        }
    }
    let s = full.to_string_lossy().replace('/', "\\").to_lowercase();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    // verbatim UNC and plain UNC spellings of one share must compare equal
    let s = match s.strip_prefix(r"unc\") {
        Some(rest) => format!(r"\\{rest}"),
        None => s.to_string(),
    };
    s.trim_end_matches('\\').to_string()
}

fn is_inside(child: &Path, parent: &Path) -> bool {
    let c = loose_canonical(child);
    let p = loose_canonical(parent);
    c == p || c.starts_with(&format!("{p}\\"))
}

fn transfer(
    kind: OpKind,
    src: &Path,
    dest_dir: &Path,
    policy: Collision,
) -> (OpStatus, Option<PathBuf>) {
    let Some(name) = src.file_name() else {
        return (OpStatus::Failed("no file name".into()), None);
    };
    let is_dir = fs::symlink_metadata(src)
        .map(|m| is_dir_attr(&m))
        .unwrap_or(false);
    if is_dir && is_inside(dest_dir, src) {
        return (
            OpStatus::Failed("cannot put a folder inside itself".into()),
            None,
        );
    }
    if let Err(e) = fs::create_dir_all(dest_dir) {
        return (
            OpStatus::Failed(format!("destination: {}", describe(&e))),
            None,
        );
    }
    let dst = dest_dir.join(name);
    if is_same(src, &dst) {
        match policy {
            // copy next to itself only makes sense with a new name
            Collision::Rename if kind == OpKind::Copy => {}
            _ => {
                return (
                    OpStatus::Skipped("source and destination are the same".into()),
                    Some(dst),
                )
            }
        }
    }
    let target = match pick_target(dst.clone(), policy) {
        Target::Skip => return (OpStatus::Skipped("already exists".into()), Some(dst)),
        Target::Use(t) => t,
    };

    match kind {
        OpKind::Copy => {
            let mut fails = Vec::new();
            copy_rec(src, &target, policy, &mut fails);
            (status_from(fails, "copy"), Some(target))
        }
        OpKind::Move => {
            let target_exists = fs::symlink_metadata(&target).is_ok();
            // fast path: same volume, nothing in the way
            if !(target_exists && is_dir) && fs::rename(src, &target).is_ok() {
                return (OpStatus::Ok, Some(target));
            }
            // otherwise copy, and only delete the source when every byte arrived
            let mut fails = Vec::new();
            copy_rec(src, &target, policy, &mut fails);
            if !fails.is_empty() {
                return (status_from(fails, "move"), Some(target));
            }
            match delete_tree(src) {
                Ok(()) => (OpStatus::Ok, Some(target)),
                Err(m) => (
                    OpStatus::Failed(format!(
                        "copied, but the original could not be removed: {m}"
                    )),
                    Some(target),
                ),
            }
        }
        _ => unreachable!(),
    }
}

fn is_same(a: &Path, b: &Path) -> bool {
    loose_canonical(a) == loose_canonical(b)
}

fn status_from(fails: Vec<String>, what: &str) -> OpStatus {
    if fails.is_empty() {
        OpStatus::Ok
    } else {
        OpStatus::Failed(format!(
            "{what}: {} problem(s), first: {}",
            fails.len(),
            fails[0]
        ))
    }
}

fn copy_rec(src: &Path, dst: &Path, policy: Collision, fails: &mut Vec<String>) {
    let meta = match fs::symlink_metadata(src) {
        Ok(m) => m,
        Err(e) => {
            fails.push(format!("{}: {}", src.display(), describe(&e)));
            return;
        }
    };
    if meta.file_attributes() & ATTR_REPARSE != 0 && is_dir_attr(&meta) {
        fails.push(format!(
            "{}: junction/link folder not copied",
            src.display()
        ));
        return;
    }
    if is_dir_attr(&meta) {
        if let Err(e) = fs::create_dir_all(dst) {
            fails.push(format!("{}: {}", dst.display(), describe(&e)));
            return;
        }
        match fs::read_dir(src) {
            Ok(rd) => {
                for e in rd.flatten() {
                    let child_dst = dst.join(e.file_name());
                    // inside a merged folder the policy applies to every child
                    let child_dst = if fs::symlink_metadata(&child_dst).is_ok() {
                        match pick_target(child_dst, policy) {
                            Target::Skip => continue,
                            Target::Use(t) => t,
                        }
                    } else {
                        child_dst
                    };
                    copy_rec(&e.path(), &child_dst, policy, fails);
                }
            }
            Err(e) => fails.push(format!("{}: {}", src.display(), describe(&e))),
        }
    } else {
        if policy == Collision::Overwrite {
            if let Ok(m) = fs::symlink_metadata(dst) {
                if m.file_attributes() & ATTR_READONLY != 0 {
                    clear_readonly(dst, &m);
                }
            }
        }
        if let Err(e) = fs::copy(src, dst) {
            fails.push(format!("{}: {}", src.display(), describe(&e)));
        }
    }
}

#[cfg(test)]
mod tests;
