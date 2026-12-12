//! T-Q1 fixture generator. std only (no dev-dependencies needed).
//! Everything is created under the OS temp dir and removed on Drop.
//! Usage in a test file: `mod common; use common::*;`
#![allow(dead_code)]

pub mod synth;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

const REPARSE: u32 = 0x400;

/// Temp directory removed (including junctions / deny-ACLs) on Drop.
pub struct TempRoot {
    pub path: PathBuf,
}

impl TempRoot {
    pub fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("golfdisk-fx-{}-{}-{}", tag, std::process::id(), n));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp root");
        TempRoot { path }
    }

    pub fn join(&self, p: impl AsRef<Path>) -> PathBuf {
        self.path.join(p)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        // Safety: only ever clean a directory this generator made.
        let s = self.path.to_string_lossy().to_lowercase();
        if !s.contains("golfdisk-fx-") {
            return;
        }
        // Undo deny ACLs, then remove junctions on their own (rmdir does not follow them).
        let _ = Command::new("icacls")
            .arg(&self.path)
            .args(["/T", "/C", "/Q", "/reset"])
            .output();
        remove_junctions(&self.path);
        let _ = fs::remove_dir_all(verbatim(&self.path));
    }
}

fn remove_junctions(dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(md) = fs::symlink_metadata(&p) else {
            continue;
        };
        if md.file_attributes() & REPARSE != 0 {
            let _ = fs::remove_dir(&p);
        } else if md.is_dir() {
            remove_junctions(&p);
        }
    }
}

/// `\\?\C:\...` form so paths longer than 260 chars work.
pub fn verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if s.starts_with(r"\\?\") {
        p.to_path_buf()
    } else {
        // `\\?\` disables separator normalisation, so convert `/` ourselves.
        PathBuf::from(format!(r"\\?\{}", s.replace('/', r"\")))
    }
}

/// Deterministic bytes (xorshift): reproducible and distinct per seed.
pub fn bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut v = Vec::with_capacity(len);
    for _ in 0..len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.push((x & 0xFF) as u8);
    }
    v
}

pub fn write_file(path: &Path, data: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(verbatim(parent)).expect("mkdir parent");
    }
    let mut f = File::create(verbatim(path)).expect("create file");
    f.write_all(data).expect("write file");
}

pub fn set_hidden(path: &Path) {
    let out = Command::new("attrib")
        .arg("+H")
        .arg(path)
        .output()
        .expect("attrib");
    assert!(out.status.success(), "attrib +H failed");
}

/// Directory junction `link` -> `target` (no admin needed).
pub fn make_junction(link: &Path, target: &Path) -> bool {
    Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link.to_string_lossy().replace('/', "\\"))
        .arg(target.to_string_lossy().replace('/', "\\"))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Deny list-folder for Everyone on `dir`. Returns false if icacls failed.
pub fn deny_access(dir: &Path) -> bool {
    Command::new("icacls")
        .arg(dir)
        .args(["/deny", "*S-1-1-0:(RD)"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Ground truth recorded while building, computed independently of core.
#[derive(Debug, Default, Clone)]
pub struct Manifest {
    pub root: PathBuf,
    /// Files a default scan should count (junction target and denied dir contents excluded).
    pub file_count: u64,
    /// Directories under root a default scan should list (junction excluded, denied dir included).
    pub dir_count: u64,
    pub total_size: u64,
    pub zero_byte_files: u64,
    pub hidden_files: u64,
    pub denied_dirs: u64,
    pub junction_created: bool,
    pub denied_created: bool,
    /// Groups of identical-content files, each with len >= 2.
    pub dup_groups: Vec<Vec<PathBuf>>,
    /// Same-size pairs differing by exactly 1 byte: must NOT be content duplicates.
    pub near_dup_pairs: Vec<(PathBuf, PathBuf)>,
    pub long_path_file: Option<PathBuf>,
    pub unicode_files: Vec<PathBuf>,
    /// lowercase extension -> (count, total size), tallied independently of core.
    pub by_ext: BTreeMap<String, (u64, u64)>,
}

impl Manifest {
    fn add(&mut self, path: &Path, size: u64) {
        self.file_count += 1;
        self.total_size += size;
        if size == 0 {
            self.zero_byte_files += 1;
        }
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let e = self.by_ext.entry(ext).or_insert((0, 0));
        e.0 += 1;
        e.1 += size;
    }
}

/// Small tree with every tricky case; sizes chosen so expectations are hand-checkable.
///   ไทย-โฟลเดอร์/รายงาน.txt (1000 B) · emoji-😀/photo.jpg (2048 B)
///   dup/a.bin b.bin sub/c.bin (4096 B, identical) · dup/near1.bin near2.bin (5000 B, last byte differs)
///   empty/zero.txt (0 B) · hidden/.secret.dat (333 B, hidden attr)
///   long/<6 x 50-char dirs>/deep.txt (10 B, path > 260)
///   loop (junction -> root, cycle) · denied (no read access; holds x.txt 50 B)
pub fn build_small(root: &TempRoot) -> Manifest {
    let r = &root.path;
    let mut m = Manifest {
        root: r.clone(),
        ..Default::default()
    };

    let t = r.join("ไทย-โฟลเดอร์").join("รายงาน.txt");
    write_file(&t, &bytes(1, 1000));
    m.add(&t, 1000);
    m.unicode_files.push(t);

    let e = r.join("emoji-😀").join("photo.jpg");
    write_file(&e, &bytes(2, 2048));
    m.add(&e, 2048);
    m.unicode_files.push(e);

    let dup_data = bytes(7, 4096);
    let mut group = vec![];
    for rel in ["dup/a.bin", "dup/b.bin", "dup/sub/c.bin"] {
        let p = r.join(rel);
        write_file(&p, &dup_data);
        m.add(&p, 4096);
        group.push(p);
    }
    m.dup_groups.push(group);

    let n1 = bytes(9, 5000);
    let mut n2 = n1.clone();
    *n2.last_mut().unwrap() ^= 0xFF;
    let p1 = r.join("dup/near1.bin");
    let p2 = r.join("dup/near2.bin");
    write_file(&p1, &n1);
    write_file(&p2, &n2);
    m.add(&p1, 5000);
    m.add(&p2, 5000);
    m.near_dup_pairs.push((p1, p2));

    let z = r.join("empty/zero.txt");
    write_file(&z, &[]);
    m.add(&z, 0);

    let h = r.join("hidden/.secret.dat");
    write_file(&h, &bytes(3, 333));
    set_hidden(&h);
    m.add(&h, 333);
    m.hidden_files += 1;

    let mut deep = r.join("long");
    for i in 0..6 {
        deep = deep.join(format!("{:0>50}", format!("seg{}", i)));
    }
    let lp = deep.join("deep.txt");
    write_file(&lp, &bytes(4, 10));
    assert!(lp.to_string_lossy().len() > 260);
    m.add(&lp, 10);
    m.long_path_file = Some(lp);

    // thai, emoji, dup, dup/sub, empty, hidden, long + 6 deep = 13
    m.dir_count = 13;

    // Junction cycle (loop -> root): scanners must not follow it, and it is not counted.
    m.junction_created = make_junction(&r.join("loop"), r);

    // Denied dir created last so earlier steps are unaffected.
    let dd = r.join("denied");
    write_file(&dd.join("x.txt"), &bytes(5, 50));
    m.denied_created = deny_access(&dd);
    if m.denied_created {
        m.denied_dirs = 1;
    } else {
        m.add(&dd.join("x.txt"), 50);
    }
    m.dir_count += 1;
    m
}

/// `count` files over `dirs` folders; sizes from a formula independent of any scanner.
/// Returns (file_count, total_size). 10,000 for correctness, 100,000 for timing.
pub fn build_large(root: &TempRoot, count: u64, dirs: u64) -> (u64, u64) {
    let mut total = 0u64;
    let buf = bytes(11, 4096);
    for d in 0..dirs {
        fs::create_dir_all(root.path.join(format!("d{:04}", d))).unwrap();
    }
    for i in 0..count {
        let size = (i * 37) % 3000;
        let p = root
            .path
            .join(format!("d{:04}", i % dirs))
            .join(format!("f{:06}.dat", i));
        let mut f = File::create(&p).unwrap();
        f.write_all(&buf[..size as usize]).unwrap();
        total += size;
    }
    (count, total)
}

/// Independent recursive tally (plain std walk, skips reparse points): (files, dirs, bytes).
pub fn independent_tally(dir: &Path) -> (u64, u64, u64) {
    let (mut files, mut dirs, mut total) = (0, 0, 0);
    if let Ok(rd) = fs::read_dir(verbatim(dir)) {
        for e in rd.flatten() {
            let Ok(md) = fs::symlink_metadata(e.path()) else {
                continue;
            };
            if md.file_attributes() & REPARSE != 0 {
                continue;
            }
            if md.is_dir() {
                dirs += 1;
                let (f, d, b) = independent_tally(&e.path());
                files += f;
                dirs += d;
                total += b;
            } else {
                files += 1;
                total += md.len();
            }
        }
    }
    (files, dirs, total)
}
