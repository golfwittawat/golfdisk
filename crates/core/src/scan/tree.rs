//! The scan result: an arena of nodes. Children of a folder are one contiguous id range,
//! already sorted by `size` descending (then name), so no per-node child vectors are needed.

use std::ops::Range;
use std::path::PathBuf;
use std::time::Duration;

pub type NodeId = u32;

/// "No node" marker (the root's parent).
pub const NO_NODE: NodeId = u32::MAX;

pub const F_DIR: u8 = 1;
pub const F_HIDDEN: u8 = 2;
pub const F_SYSTEM: u8 = 4;
/// Junction / symlink / mount point (folders with this flag are never entered unless asked).
pub const F_REPARSE: u8 = 8;
/// Folder whose contents could not be read (access denied etc.).
pub const F_DENIED: u8 = 16;
/// Size on disk came from `GetCompressedFileSizeW` (compressed / sparse / cloud file).
pub const F_COMPRESSED: u8 = 32;

#[derive(Clone, Debug)]
pub struct Node {
    pub name: Box<str>,
    pub parent: NodeId,
    /// First child id (folders only; children are `first_child .. first_child + child_count`).
    pub first_child: NodeId,
    pub child_count: u32,
    /// Files in this folder's whole subtree (0 for files).
    pub files: u32,
    /// Folders in this folder's whole subtree, not counting itself (0 for files).
    pub dirs: u32,
    /// Bytes of content (folders: whole subtree).
    pub size: u64,
    /// Bytes the disk really reserves (folders: whole subtree).
    pub allocated: u64,
    /// Unix seconds (UTC). 0 when unknown.
    pub modified: i64,
    pub accessed: i64,
    pub created: i64,
    pub flags: u8,
}

impl Node {
    pub fn is_dir(&self) -> bool {
        self.flags & F_DIR != 0
    }
    pub fn is_hidden(&self) -> bool {
        self.flags & F_HIDDEN != 0
    }
    pub fn is_system(&self) -> bool {
        self.flags & F_SYSTEM != 0
    }
    pub fn is_reparse(&self) -> bool {
        self.flags & F_REPARSE != 0
    }
    pub fn is_denied(&self) -> bool {
        self.flags & F_DENIED != 0
    }
    /// `allocated - size` when positive (T-C2 "wasted").
    pub fn wasted(&self) -> u64 {
        self.allocated.saturating_sub(self.size)
    }
    /// Lower-case extension without the dot ("" for none and for folders).
    pub fn extension(&self) -> String {
        if self.is_dir() {
            return String::new();
        }
        match self.name.rfind('.') {
            Some(i) if i > 0 && i + 1 < self.name.len() => self.name[i + 1..].to_lowercase(),
            _ => String::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScanStats {
    pub files: u64,
    pub dirs: u64,
    /// Folders/files that could not be read (shown in the status bar).
    pub skipped: u64,
    pub elapsed: Duration,
    /// Cluster size of the scanned volume used for `allocated` (bytes).
    pub cluster_size: u32,
}

#[derive(Clone, Debug)]
pub struct ScanTree {
    pub root_path: PathBuf,
    pub nodes: Vec<Node>,
    pub stats: ScanStats,
}

impl ScanTree {
    pub const ROOT: NodeId = 0;

    pub fn root(&self) -> &Node {
        &self.nodes[0]
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id as usize]
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Ids of the children of `id`, biggest `size` first. Empty for files.
    pub fn children(&self, id: NodeId) -> Range<NodeId> {
        let n = self.node(id);
        if n.is_dir() {
            n.first_child..n.first_child + n.child_count
        } else {
            0..0
        }
    }

    /// Same as `children` but as a node slice.
    pub fn children_nodes(&self, id: NodeId) -> &[Node] {
        let r = self.children(id);
        &self.nodes[r.start as usize..r.end as usize]
    }

    /// Full path of a node.
    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut parts = Vec::new();
        let mut cur = id;
        while cur != 0 && cur != NO_NODE {
            let n = self.node(cur);
            parts.push(&*n.name);
            cur = n.parent;
        }
        let mut p = self.root_path.clone();
        for part in parts.iter().rev() {
            p.push(part);
        }
        p
    }

    /// Root first, `id` last (for breadcrumbs).
    pub fn ancestors(&self, id: NodeId) -> Vec<NodeId> {
        let mut v = Vec::new();
        let mut cur = id;
        while cur != NO_NODE {
            v.push(cur);
            cur = self.node(cur).parent;
        }
        v.reverse();
        v
    }

    /// Direct files of a folder: (count, size, allocated). This is the "(files in this folder)" row.
    pub fn direct_files(&self, id: NodeId) -> (u64, u64, u64) {
        let (mut c, mut s, mut a) = (0u64, 0u64, 0u64);
        for n in self.children_nodes(id) {
            if !n.is_dir() {
                c += 1;
                s += n.size;
                a += n.allocated;
            }
        }
        (c, s, a)
    }

    /// Find a node by full path (case-insensitive). Used after file operations and by the CLI.
    pub fn find(&self, path: &std::path::Path) -> Option<NodeId> {
        let rel = path.strip_prefix(&self.root_path).ok().or_else(|| {
            // case-insensitive prefix
            let a = path.to_string_lossy().to_lowercase();
            let b = self.root_path.to_string_lossy().to_lowercase();
            if a == b {
                Some(std::path::Path::new(""))
            } else {
                None
            }
        })?;
        let mut cur: NodeId = 0;
        'outer: for comp in rel.components() {
            let name = comp.as_os_str().to_string_lossy().to_lowercase();
            for c in self.children(cur) {
                if self.node(c).name.to_lowercase() == name {
                    cur = c;
                    continue 'outer;
                }
            }
            return None;
        }
        Some(cur)
    }

    /// Take a deleted/moved node out of the numbers of all its ancestors, without rescanning.
    /// The node stays in the arena but is flagged `F_REMOVED` with zeroed totals; use
    /// `live_children` to skip removed entries. Returns false for the root.
    pub fn subtract(&mut self, id: NodeId) -> bool {
        if id == 0 {
            return false;
        }
        let (sz, al, files, dirs, is_dir) = {
            let n = self.node(id);
            (n.size, n.allocated, n.files, n.dirs, n.is_dir())
        };
        let mut cur = self.node(id).parent;
        while cur != NO_NODE {
            let a = &mut self.nodes[cur as usize];
            a.size = a.size.saturating_sub(sz);
            a.allocated = a.allocated.saturating_sub(al);
            a.files = a.files.saturating_sub(files + u32::from(!is_dir));
            a.dirs = a.dirs.saturating_sub(dirs + u32::from(is_dir));
            cur = a.parent;
        }
        // mark the whole subtree: searches and statistics walk every node, not only the folder
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            let range = self.children(cur);
            stack.extend(range);
            self.nodes[cur as usize].flags |= F_REMOVED;
        }
        let n = &mut self.nodes[id as usize];
        n.size = 0;
        n.allocated = 0;
        n.files = 0;
        n.dirs = 0;
        true
    }
}

/// Node removed from the tree by `subtract` (hidden from `live_children`).
pub const F_REMOVED: u8 = 64;

impl ScanTree {
    /// Children that were not removed by `subtract`.
    pub fn live_children(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.children(id)
            .filter(move |&c| self.node(c).flags & F_REMOVED == 0)
    }
}
