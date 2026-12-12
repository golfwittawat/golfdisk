//! Synthetic ScanTree generator shared by filter / stats tests (no disk access).
#![allow(dead_code)]

use golfdisk_core::scan::{Node, NodeId, ScanStats, ScanTree, F_DIR, F_HIDDEN, NO_NODE};
use std::path::PathBuf;

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

pub const NAMES: &[&str] = &[
    "photo",
    "IMG_0001",
    "report",
    "รายงาน",
    "setup",
    "data",
    "backup",
    "Archive",
    "main",
    "notes",
    "สรุป-😀",
];
pub const EXTS: &[&str] = &[
    "jpg", "JPG", "png", "mp4", "mp3", "pdf", "txt", "zip", "exe", "rs", "py", "dat", "bin",
    "tar.gz", "Docx", "",
];

/// Build tree level by level so every folder's children are contiguous and ids grow downward.
pub fn make_tree(total_nodes: usize, seed: u64) -> ScanTree {
    let mut rng = Rng(seed | 1);
    let mut nodes: Vec<Node> = Vec::with_capacity(total_nodes + 64);
    let mk = |name: String, parent: NodeId, flags: u8, size: u64, modified: i64| Node {
        name: name.into_boxed_str(),
        parent,
        first_child: 0,
        child_count: 0,
        files: 0,
        dirs: 0,
        size,
        allocated: size.div_ceil(4096) * 4096,
        modified,
        accessed: 0,
        created: 0,
        flags,
    };
    nodes.push(mk("root".into(), NO_NODE, F_DIR, 0, 0));
    let mut queue = std::collections::VecDeque::from([0u32]);
    while let Some(d) = queue.pop_front() {
        if nodes.len() >= total_nodes {
            break;
        }
        let kids = 1 + rng.below(40) as usize;
        let first = nodes.len() as u32;
        let mut count = 0;
        for k in 0..kids {
            if nodes.len() >= total_nodes {
                break;
            }
            let id = nodes.len() as u32;
            if rng.below(100) < 12 || (d == 0 && k < 6) {
                let mut flags = F_DIR;
                if rng.below(100) < 8 {
                    flags |= F_HIDDEN;
                }
                nodes.push(mk(format!("dir{id}"), d, flags, 0, 0));
                queue.push_back(id);
            } else {
                let name = format!(
                    "{}{}{}{}",
                    NAMES[rng.below(NAMES.len() as u64) as usize],
                    k,
                    if rng.below(4) == 0 { "" } else { "." },
                    EXTS[rng.below(EXTS.len() as u64) as usize]
                );
                let name = name.trim_end_matches('.').to_string();
                let size = match rng.below(6) {
                    0 => 0,
                    1 => 1023 + rng.below(3), // boundary values 1023..1025
                    2 => rng.below(1 << 30),
                    _ => rng.below(100_000),
                };
                let flags = if rng.below(100) < 10 { F_HIDDEN } else { 0 };
                let modified = 946_684_800 + rng.below(30 * 365 * 86_400) as i64;
                nodes.push(mk(name, d, flags, size, modified));
            }
            count += 1;
        }
        let n = &mut nodes[d as usize];
        n.first_child = first;
        n.child_count = count;
    }
    // folders that were never expanded stay empty (child_count 0)
    ScanTree {
        root_path: PathBuf::from("X:\\"),
        nodes,
        stats: ScanStats::default(),
    }
}

/// Root folder with the given files directly inside it: (name, size, allocated).
pub fn flat_tree(files: &[(&str, u64, u64)]) -> ScanTree {
    let node = |name: &str, parent, flags, size, allocated, first_child, child_count| Node {
        name: name.into(),
        parent,
        first_child,
        child_count,
        files: 0,
        dirs: 0,
        size,
        allocated,
        modified: 0,
        accessed: 0,
        created: 0,
        flags,
    };
    let mut nodes = vec![node("r", NO_NODE, F_DIR, 0, 0, 1, files.len() as u32)];
    for (n, s, a) in files {
        nodes.push(node(n, 0, 0, *s, *a, 0, 0));
    }
    ScanTree {
        root_path: PathBuf::from("X:\\"),
        nodes,
        stats: ScanStats::default(),
    }
}
