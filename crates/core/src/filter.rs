//! File filter (T-C3). Runs on an existing `ScanTree`; never touches the disk.
//!
//! Meaning of the fields:
//! * "what kind of file" = `wildcards` OR `presets` OR `exts` (empty everywhere = any file);
//! * everything else (`hidden`, size, dates, `name_contains`) is ANDed on top.
//! * Only files are matched; folders appear through [`aggregate`] / the scope of [`search`].

use crate::category::{ext_of, Category};
use crate::scan::{Node, F_DIR, F_HIDDEN};
use crate::scan::{NodeId, ScanTree, F_REMOVED, NO_NODE};

#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    /// `*.jpg;*.png` (separators `;` or `,`). `*` and `?` supported, case-insensitive.
    pub wildcards: String,
    pub presets: Vec<Category>,
    /// Explicit extensions without dot, e.g. from a click in the file-type page.
    pub exts: Vec<String>,
    /// Look inside sub-folders of the scope (otherwise only the scope's direct files).
    pub include_subfolders: bool,
    pub include_hidden: bool,
    /// Inclusive bounds on content size (bytes).
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    /// Unix seconds. `modified_after` keeps files modified at or after; `modified_before` strictly before.
    pub modified_after: Option<i64>,
    pub modified_before: Option<i64>,
    /// Case-insensitive text that must appear in the file name.
    pub name_contains: String,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            wildcards: String::new(),
            presets: Vec::new(),
            exts: Vec::new(),
            include_subfolders: true,
            include_hidden: true,
            min_size: None,
            max_size: None,
            modified_after: None,
            modified_before: None,
            name_contains: String::new(),
        }
    }
}

impl Filter {
    /// True when every file passes (nothing set; `include_subfolders` does not count).
    pub fn is_empty(&self) -> bool {
        self.wildcards.trim().is_empty()
            && self.presets.is_empty()
            && self.exts.is_empty()
            && self.include_hidden
            && self.min_size.is_none()
            && self.max_size.is_none()
            && self.modified_after.is_none()
            && self.modified_before.is_none()
            && self.name_contains.is_empty()
    }

    pub fn compile(&self) -> Compiled {
        let mut patterns = Vec::new();
        for raw in self.wildcards.split([';', ',']) {
            let p = raw.trim().to_lowercase();
            if p.is_empty() {
                continue;
            }
            patterns.push(Pattern::new(&p));
        }
        let mut exts: Vec<String> = self
            .exts
            .iter()
            .map(|e| e.trim().trim_start_matches('.').to_lowercase())
            .collect();
        exts.sort();
        exts.dedup();
        let needle = self.name_contains.to_lowercase();
        Compiled {
            has_kind: !patterns.is_empty() || !self.presets.is_empty() || !exts.is_empty(),
            patterns,
            presets: self.presets.clone(),
            exts,
            include_hidden: self.include_hidden,
            min_size: self.min_size,
            max_size: self.max_size,
            after: self.modified_after,
            before: self.modified_before,
            needle_ascii: needle.is_ascii(),
            needle,
        }
    }
}

enum Pattern {
    /// `*.ext`: compared against the extension (the common case, no allocation).
    Ext(String),
    /// No wildcard characters: whole-name equality.
    Exact(String),
    Glob(Vec<char>),
}

impl Pattern {
    fn new(p: &str) -> Pattern {
        if let Some(e) = p.strip_prefix("*.") {
            if !e.is_empty() && !e.contains(['*', '?', '.']) {
                return Pattern::Ext(e.to_string());
            }
        }
        if !p.contains(['*', '?']) {
            return Pattern::Exact(p.to_string());
        }
        Pattern::Glob(p.chars().collect())
    }

    fn matches(&self, name: &str) -> bool {
        match self {
            Pattern::Ext(e) => {
                ext_of(name).eq_ignore_ascii_case(e) || {
                    // non-ASCII extension: fall back to full lowercase compare
                    !name.is_ascii() && ext_of(name).to_lowercase() == *e
                }
            }
            Pattern::Exact(s) => name.eq_ignore_ascii_case(s) || name.to_lowercase() == *s,
            Pattern::Glob(p) => glob(p, &name.to_lowercase()),
        }
    }
}

/// `*` = any run of characters, `?` = exactly one. Both sides already lower-case.
fn glob(p: &[char], name: &str) -> bool {
    let n: Vec<char> = name.chars().collect();
    let (mut pi, mut ni) = (0usize, 0usize);
    let (mut star, mut mark) = (usize::MAX, 0usize);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = pi;
            mark = ni;
            pi += 1;
        } else if star != usize::MAX {
            pi = star + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// A filter ready to be applied to many nodes.
pub struct Compiled {
    has_kind: bool,
    patterns: Vec<Pattern>,
    presets: Vec<Category>,
    exts: Vec<String>,
    include_hidden: bool,
    min_size: Option<u64>,
    max_size: Option<u64>,
    after: Option<i64>,
    before: Option<i64>,
    needle: String,
    needle_ascii: bool,
}

impl Compiled {
    /// Does this FILE node pass? (Folders always return false.)
    pub fn matches(&self, n: &Node) -> bool {
        if n.flags & F_DIR != 0 || n.flags & F_REMOVED != 0 {
            return false;
        }
        if !self.include_hidden && n.flags & F_HIDDEN != 0 {
            return false;
        }
        if let Some(m) = self.min_size {
            if n.size < m {
                return false;
            }
        }
        if let Some(m) = self.max_size {
            if n.size > m {
                return false;
            }
        }
        if let Some(a) = self.after {
            if n.modified < a {
                return false;
            }
        }
        if let Some(b) = self.before {
            if n.modified >= b {
                return false;
            }
        }
        if !self.needle.is_empty() && !contains_ci(&n.name, &self.needle, self.needle_ascii) {
            return false;
        }
        if self.has_kind {
            let ext = ext_of(&n.name);
            let ok = self.patterns.iter().any(|p| p.matches(&n.name))
                || (!self.presets.is_empty() && self.presets.contains(&Category::of_ext(ext)))
                || (!self.exts.is_empty() && self.ext_listed(ext));
            if !ok {
                return false;
            }
        }
        true
    }

    fn ext_listed(&self, ext: &str) -> bool {
        if ext.is_ascii() {
            self.exts
                .iter()
                .any(|e| e.as_str().eq_ignore_ascii_case(ext))
        } else {
            let l = ext.to_lowercase();
            self.exts.contains(&l)
        }
    }
}

fn contains_ci(hay: &str, needle_lower: &str, needle_ascii: bool) -> bool {
    if needle_ascii && hay.is_ascii() {
        let h = hay.as_bytes();
        let n = needle_lower.as_bytes();
        if n.len() > h.len() {
            return false;
        }
        return h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n));
    }
    hay.to_lowercase().contains(needle_lower)
}

/// Totals of the files that pass the filter, per node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Agg {
    pub files: u64,
    pub size: u64,
    pub allocated: u64,
}

/// Files under `scope` that pass `filter`, as node ids in tree order.
/// With `include_subfolders == false` only the scope's own files are looked at.
/// Hidden folders are not entered when `include_hidden == false`.
pub fn search(tree: &ScanTree, scope: NodeId, filter: &Filter) -> Vec<NodeId> {
    let c = filter.compile();
    let mut out = Vec::new();
    if tree.node(scope).flags & F_DIR == 0 {
        if c.matches(tree.node(scope)) {
            out.push(scope);
        }
        return out;
    }
    // Fast path: whole tree, subfolders, nothing hidden to prune -> straight linear pass.
    if scope == ScanTree::ROOT && filter.include_subfolders && filter.include_hidden {
        for (i, n) in tree.nodes.iter().enumerate() {
            if c.matches(n) {
                out.push(i as NodeId);
            }
        }
        return out;
    }
    let mut stack = vec![scope];
    while let Some(d) = stack.pop() {
        for id in tree.children(d) {
            let n = tree.node(id);
            if n.flags & F_REMOVED != 0 {
                continue;
            }
            if n.flags & F_DIR != 0 {
                if filter.include_subfolders && (filter.include_hidden || n.flags & F_HIDDEN == 0) {
                    stack.push(id);
                }
            } else if c.matches(n) {
                out.push(id);
            }
        }
    }
    out.sort_unstable();
    out
}

/// For every node: totals of matching files in its subtree. Index = `NodeId`.
/// A folder with nothing matching has `Agg::default()`.
/// O(n): children always have larger ids than their parent, so one reverse pass suffices.
pub fn aggregate(tree: &ScanTree, filter: &Filter) -> Vec<Agg> {
    let c = filter.compile();
    let prune_hidden = !filter.include_hidden;
    let mut agg = vec![Agg::default(); tree.len()];
    for i in (0..tree.len()).rev() {
        let n = &tree.nodes[i];
        if n.flags & F_DIR == 0 {
            if c.matches(n) {
                agg[i] = Agg {
                    files: 1,
                    size: n.size,
                    allocated: n.allocated,
                };
            }
        } else if prune_hidden && n.flags & F_HIDDEN != 0 && n.parent != NO_NODE {
            agg[i] = Agg::default();
            continue; // hidden folder contributes nothing
        }
        if n.parent != NO_NODE {
            let a = agg[i];
            let p = &mut agg[n.parent as usize];
            p.files += a.files;
            p.size += a.size;
            p.allocated += a.allocated;
        }
    }
    agg
}

/// `YYYY-MM-DD` (or `YYYY/MM/DD`, also Buddhist year 25xx/26xx) -> unix seconds at 00:00 UTC.
pub fn parse_date(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.trim().split(['-', '/']).collect();
    if parts.len() != 3 {
        return None;
    }
    let mut y: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    let d: i64 = parts[2].parse().ok()?;
    if y >= 2400 {
        y -= 543;
    }
    if !(1..=12).contains(&m) || !(1601..=9999).contains(&y) {
        return None;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let dim = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=dim).contains(&d) {
        return None;
    }
    // days from civil (Howard Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400)
}

#[cfg(test)]
mod tests;
