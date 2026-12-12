//! Statistics over a scan (T-C4): by extension, by category, by size range, biggest files.
//! One pass over the files that pass an optional [`Filter`] under a scope folder.

use crate::category::{ext_of, Category};
use crate::filter::{search, Filter};
use crate::scan::{NodeId, ScanTree};
use crate::units::{format_size, UnitMode};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Row of the file-type table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeRow {
    /// Lower-case, no dot. `""` = files without an extension.
    pub ext: String,
    pub category: Category,
    pub count: u64,
    pub size: u64,
    pub allocated: u64,
}

impl TypeRow {
    pub fn avg_size(&self) -> u64 {
        self.size.checked_div(self.count).unwrap_or(0)
    }
    pub fn wasted(&self) -> u64 {
        self.allocated.saturating_sub(self.size)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryRow {
    pub category: Category,
    pub count: u64,
    pub size: u64,
    pub allocated: u64,
}

impl CategoryRow {
    pub fn wasted(&self) -> u64 {
        self.allocated.saturating_sub(self.size)
    }
}

/// One of 14 size ranges: `0 B`, then 1-10 / 10-100 / 100-1024 for B, KB, MB, GB, and `>= 1 TB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SizeBucket(pub u8);

/// Lower bounds (inclusive) of buckets 0..14; bucket i is `[LOWER[i], LOWER[i+1])`.
const KB: u64 = 1024;
const LOWER: [u64; 14] = [
    0,
    1,
    10,
    100,
    KB,
    10 * KB,
    100 * KB,
    KB * KB,
    10 * KB * KB,
    100 * KB * KB,
    KB * KB * KB,
    10 * KB * KB * KB,
    100 * KB * KB * KB,
    KB * KB * KB * KB,
];

impl SizeBucket {
    pub const COUNT: usize = 14;

    pub fn all() -> impl Iterator<Item = SizeBucket> {
        (0..Self::COUNT as u8).map(SizeBucket)
    }

    pub fn of(size: u64) -> SizeBucket {
        // 14 entries: binary search is overkill, partition_point is exact.
        let i = LOWER.partition_point(|&l| l <= size);
        SizeBucket((i - 1) as u8)
    }

    /// `(min, max)` as inclusive byte bounds, ready for `Filter::{min_size, max_size}`.
    /// The last bucket has no upper bound.
    pub fn bounds(self) -> (u64, Option<u64>) {
        let i = self.0 as usize;
        let min = LOWER[i];
        let max = LOWER.get(i + 1).map(|&n| n - 1);
        (min, max)
    }

    /// "0 B", "1-10 B", "100 B-1 KB", "10-100 KB", ">= 1 TB" (en dash and the real symbol).
    pub fn label(self) -> String {
        let i = self.0 as usize;
        if i == 0 {
            return "0 B".into();
        }
        let lo = LOWER[i];
        match LOWER.get(i + 1) {
            None => format!("≥ {}", short(lo)),
            Some(&hi) => {
                // same unit on both sides -> "1–10 KB", otherwise "100 B–1 KB"
                let (lo_n, lo_u) = split(lo);
                let (hi_n, hi_u) = split(hi);
                if lo_u == hi_u {
                    format!("{lo_n}–{hi_n} {lo_u}")
                } else {
                    format!("{lo_n} {lo_u}–{hi_n} {hi_u}")
                }
            }
        }
    }
}

fn split(bytes: u64) -> (String, &'static str) {
    let s = format_size(bytes, UnitMode::Auto);
    let (n, u) = s.split_once(' ').unwrap_or((&s, ""));
    let n = n.trim_end_matches(".00").to_string();
    let u = match u {
        "B" => "B",
        "KB" => "KB",
        "MB" => "MB",
        "GB" => "GB",
        _ => "TB",
    };
    (n, u)
}

fn short(bytes: u64) -> String {
    let (n, u) = split(bytes);
    format!("{n} {u}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SizeRow {
    pub bucket: SizeBucket,
    pub count: u64,
    pub size: u64,
    pub allocated: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub files: u64,
    pub size: u64,
    pub allocated: u64,
    /// By extension, biggest `size` first.
    pub types: Vec<TypeRow>,
    /// All 8 categories (including empty ones), in `Category::ALL` order.
    pub categories: Vec<CategoryRow>,
    /// All 14 ranges in ascending order (including empty ones).
    pub sizes: Vec<SizeRow>,
    /// Biggest files, largest first (at most `top_n`).
    pub top_files: Vec<NodeId>,
}

impl Stats {
    pub fn wasted(&self) -> u64 {
        self.allocated.saturating_sub(self.size)
    }
}

/// Analyze the files under `scope` that pass `filter`.
pub fn analyze(tree: &ScanTree, scope: NodeId, filter: &Filter, top_n: usize) -> Stats {
    let ids = search(tree, scope, filter);

    let mut by_ext: HashMap<String, (u64, u64, u64)> = HashMap::new();
    let mut cats = [(0u64, 0u64, 0u64); 8];
    let mut buckets = [(0u64, 0u64, 0u64); SizeBucket::COUNT];
    let (mut files, mut size, mut allocated) = (0u64, 0u64, 0u64);
    let mut heap: BinaryHeap<Reverse<(u64, Reverse<NodeId>)>> = BinaryHeap::new();
    let mut key = String::new();

    for &id in &ids {
        let n = tree.node(id);
        files += 1;
        size += n.size;
        allocated += n.allocated;

        let ext = ext_of(&n.name);
        key.clear();
        if ext.is_ascii() {
            key.extend(ext.chars().map(|c| c.to_ascii_lowercase()));
        } else {
            key.push_str(&ext.to_lowercase());
        }
        match by_ext.get_mut(key.as_str()) {
            Some(e) => {
                e.0 += 1;
                e.1 += n.size;
                e.2 += n.allocated;
            }
            None => {
                by_ext.insert(key.clone(), (1, n.size, n.allocated));
            }
        }

        let ci = Category::of_ext(&key) as usize;
        cats[ci].0 += 1;
        cats[ci].1 += n.size;
        cats[ci].2 += n.allocated;

        let b = SizeBucket::of(n.size).0 as usize;
        buckets[b].0 += 1;
        buckets[b].1 += n.size;
        buckets[b].2 += n.allocated;

        if top_n > 0 {
            // min-heap on (size, smaller id wins ties)
            heap.push(Reverse((n.size, Reverse(id))));
            if heap.len() > top_n {
                heap.pop();
            }
        }
    }

    let mut types: Vec<TypeRow> = by_ext
        .into_iter()
        .map(|(ext, (count, size, allocated))| TypeRow {
            category: Category::of_ext(&ext),
            ext,
            count,
            size,
            allocated,
        })
        .collect();
    types.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.ext.cmp(&b.ext)));

    let categories = Category::ALL
        .iter()
        .map(|&c| {
            let v = cats[c as usize];
            CategoryRow {
                category: c,
                count: v.0,
                size: v.1,
                allocated: v.2,
            }
        })
        .collect();

    let sizes = SizeBucket::all()
        .map(|b| {
            let v = buckets[b.0 as usize];
            SizeRow {
                bucket: b,
                count: v.0,
                size: v.1,
                allocated: v.2,
            }
        })
        .collect();

    let mut top: Vec<(u64, NodeId)> = heap
        .into_iter()
        .map(|Reverse((s, Reverse(id)))| (s, id))
        .collect();
    top.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

    Stats {
        files,
        size,
        allocated,
        types,
        categories,
        sizes,
        top_files: top.into_iter().map(|(_, id)| id).collect(),
    }
}

#[cfg(test)]
mod tests;
