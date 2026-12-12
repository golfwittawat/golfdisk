//! T-Q2 for T-C4 (stats). Oracle = plain tallies over the tree's file nodes plus the fixture manifest.

mod common;
use common::synth::{flat_tree, make_tree};
use common::*;
use golfdisk_core::category::Category;
use golfdisk_core::filter::Filter;
use golfdisk_core::scan::{scan_blocking, NodeId, ScanOptions, ScanTree, F_DIR};
use golfdisk_core::stats::{analyze, SizeBucket, Stats};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn ext_lc(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

fn category_of(ext: &str) -> Category {
    Category::PRESETS
        .iter()
        .copied()
        .find(|c| c.exts().contains(&ext))
        .unwrap_or(Category::Other)
}

/// Independent bucket index: 0 B, then per unit 1-10, 10-100, 100-1024 (B, KB, MB, GB), then >= 1 TB.
fn bucket_of(size: u64) -> usize {
    if size == 0 {
        return 0;
    }
    let mut idx = 1;
    let mut unit = 1u64;
    for _ in 0..4 {
        for hi in [unit * 10, unit * 100, unit * 1024] {
            if size < hi {
                return idx;
            }
            idx += 1;
        }
        unit *= 1024;
    }
    13
}

fn files_under(t: &ScanTree, scope: NodeId) -> Vec<NodeId> {
    let mut out = vec![];
    let mut stack = vec![scope];
    while let Some(d) = stack.pop() {
        for c in t.children(d) {
            if t.node(c).flags & F_DIR != 0 {
                stack.push(c);
            } else {
                out.push(c);
            }
        }
    }
    out
}

type Tally = (u64, u64, u64);

/// Compare every table of `s` with tallies over `ids`.
fn verify(t: &ScanTree, ids: &[NodeId], s: &Stats, top_n: usize) {
    let (mut size, mut alloc) = (0u64, 0u64);
    let mut by_ext: BTreeMap<String, Tally> = BTreeMap::new();
    let mut by_cat = [(0u64, 0u64, 0u64); 8];
    let mut by_bucket = [(0u64, 0u64, 0u64); 14];
    for &id in ids {
        let n = t.node(id);
        size += n.size;
        alloc += n.allocated;
        let e = ext_lc(&n.name);
        let c = category_of(&e) as usize;
        let x = by_ext.entry(e).or_default();
        x.0 += 1;
        x.1 += n.size;
        x.2 += n.allocated;
        by_cat[c].0 += 1;
        by_cat[c].1 += n.size;
        by_cat[c].2 += n.allocated;
        let b = bucket_of(n.size);
        by_bucket[b].0 += 1;
        by_bucket[b].1 += n.size;
        by_bucket[b].2 += n.allocated;
    }
    assert_eq!(
        (s.files, s.size, s.allocated),
        (ids.len() as u64, size, alloc),
        "totals"
    );
    assert_eq!(s.wasted(), alloc.saturating_sub(size));

    let got: BTreeMap<String, Tally> = s
        .types
        .iter()
        .map(|r| (r.ext.clone(), (r.count, r.size, r.allocated)))
        .collect();
    assert_eq!(got, by_ext, "types");
    assert_eq!(s.types.len(), by_ext.len(), "duplicate type rows");
    for w in s.types.windows(2) {
        assert!(w[0].size >= w[1].size, "types not sorted by size desc");
    }
    for r in &s.types {
        assert_eq!(r.category, category_of(&r.ext), "category of {}", r.ext);
        assert_eq!(r.avg_size(), r.size / r.count);
        assert_eq!(r.wasted(), r.allocated.saturating_sub(r.size));
    }

    assert_eq!(s.categories.len(), 8);
    for (i, c) in Category::ALL.iter().enumerate() {
        let r = &s.categories[i];
        assert_eq!(r.category, *c);
        assert_eq!((r.count, r.size, r.allocated), by_cat[*c as usize], "{c:?}");
    }

    assert_eq!(s.sizes.len(), 14);
    for (i, r) in s.sizes.iter().enumerate() {
        assert_eq!(r.bucket, SizeBucket(i as u8));
        assert_eq!((r.count, r.size, r.allocated), by_bucket[i], "bucket {i}");
    }

    let mut sizes: Vec<u64> = ids.iter().map(|&i| t.node(i).size).collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    let want_n = top_n.min(ids.len());
    assert_eq!(s.top_files.len(), want_n, "top_n length");
    let got_sizes: Vec<u64> = s.top_files.iter().map(|&i| t.node(i).size).collect();
    assert_eq!(got_sizes, sizes[..want_n].to_vec(), "top sizes");
    let mut uniq = s.top_files.clone();
    uniq.sort();
    uniq.dedup();
    assert_eq!(uniq.len(), want_n, "top has duplicates");
    assert!(s.top_files.iter().all(|i| ids.contains(i)));
}

#[test]
fn bucket_boundaries_are_exact() {
    assert_eq!(SizeBucket::COUNT, 14);
    let k = 1024u64;
    let edges: [u64; 13] = [
        1,
        10,
        100,
        k,
        10 * k,
        100 * k,
        k * k,
        10 * k * k,
        100 * k * k,
        k * k * k,
        10 * k * k * k,
        100 * k * k * k,
        k * k * k * k,
    ];
    for (i, e) in edges.iter().enumerate() {
        assert_eq!(SizeBucket::of(*e), SizeBucket(i as u8 + 1), "edge {e}");
        assert_eq!(SizeBucket::of(e - 1), SizeBucket(i as u8), "edge {e} - 1");
        assert_eq!(bucket_of(*e), i + 1, "oracle edge {e}");
    }
    assert_eq!(SizeBucket::of(0), SizeBucket(0));
    assert_eq!(SizeBucket::of(u64::MAX), SizeBucket(13));
    // bounds() tiles the whole range without gaps or overlap
    let mut next_min = 0u64;
    for b in SizeBucket::all() {
        let (lo, hi) = b.bounds();
        assert_eq!(lo, next_min, "gap before bucket {}", b.0);
        assert_eq!(SizeBucket::of(lo), b);
        match hi {
            Some(h) => {
                assert_eq!(SizeBucket::of(h), b);
                assert_eq!(SizeBucket::of(h + 1), SizeBucket(b.0 + 1));
                next_min = h + 1;
            }
            None => assert_eq!(b.0, 13, "only the last bucket is open-ended"),
        }
    }
}

#[test]
fn bucket_labels() {
    let l: Vec<String> = SizeBucket::all().map(|b| b.label()).collect();
    assert_eq!(l[0], "0 B");
    assert_eq!(l[1], "1–10 B");
    assert_eq!(l[2], "10–100 B");
    assert_eq!(l[3], "100 B–1 KB");
    assert_eq!(l[4], "1–10 KB");
    assert_eq!(l[6], "100 KB–1 MB");
    assert_eq!(l[9], "100 MB–1 GB");
    assert_eq!(l[12], "100 GB–1 TB");
    assert_eq!(l[13], "≥ 1 TB");
    let mut u = l.clone();
    u.sort();
    u.dedup();
    assert_eq!(u.len(), 14, "labels must be unique");
}

#[test]
fn extension_edge_cases_merge_and_split_correctly() {
    let t = flat_tree(&[
        ("a.JPG", 100, 4096),
        ("b.jpg", 200, 4096),
        ("c.ไทย", 5, 4096),
        ("d.ไทย", 6, 4096),
        ("noext", 7, 4096),
        (".gitignore", 8, 4096),
        ("end.", 9, 4096),
        ("x.tar.gz", 1000, 4096),
        ("y.gz", 1, 4096),
        ("Z.Docx", 0, 0),
    ]);
    let s = analyze(&t, 0, &Filter::default(), 3);
    let row = |e: &str| {
        s.types
            .iter()
            .find(|r| r.ext == e)
            .map(|r| (r.count, r.size, r.allocated))
    };
    assert_eq!(row("jpg"), Some((2, 300, 8192)), "case folded");
    assert_eq!(row("ไทย"), Some((2, 11, 8192)), "Thai extension");
    assert_eq!(row("gz"), Some((2, 1001, 8192)), "last extension only");
    assert_eq!(row("docx"), Some((1, 0, 0)));
    assert_eq!(
        row(""),
        Some((3, 24, 12288)),
        "no extension: noext, dotfile, trailing dot"
    );
    assert_eq!(s.files, 10);
    let doc = s
        .categories
        .iter()
        .find(|c| c.category == Category::Document)
        .unwrap();
    assert_eq!(doc.count, 1);
    let img = s
        .categories
        .iter()
        .find(|c| c.category == Category::Image)
        .unwrap();
    assert_eq!((img.count, img.size), (2, 300));
    verify(&t, &(1..=10).collect::<Vec<_>>(), &s, 3);
}

#[test]
fn empty_tree_gives_all_zero_tables() {
    let t = flat_tree(&[]);
    let s = analyze(&t, 0, &Filter::default(), 5);
    assert_eq!((s.files, s.size, s.allocated, s.wasted()), (0, 0, 0, 0));
    assert!(s.types.is_empty() && s.top_files.is_empty());
    assert_eq!(s.categories.len(), 8);
    assert_eq!(s.sizes.len(), 14);
    assert!(s.sizes.iter().all(|r| r.count == 0));
}

#[test]
fn random_tree_whole_scope_and_subscopes() {
    let t = make_tree(40_000, 31337);
    let all = files_under(&t, 0);
    assert!(all.len() > 20_000);
    for top_n in [0usize, 1, 10, 50] {
        let s = analyze(&t, 0, &Filter::default(), top_n);
        verify(&t, &all, &s, top_n);
    }
    // top_n larger than the file count returns every file, ties in id order
    let tiny = flat_tree(&[("a.txt", 3, 4096), ("b.txt", 9, 4096), ("c.txt", 9, 4096)]);
    let s = analyze(&tiny, 0, &Filter::default(), 100);
    let sizes: Vec<u64> = s.top_files.iter().map(|&i| tiny.node(i).size).collect();
    assert_eq!(sizes, vec![9, 9, 3]);

    let dirs: Vec<NodeId> = (1..t.len() as u32)
        .filter(|&i| t.node(i).flags & F_DIR != 0 && t.node(i).child_count > 0)
        .take(25)
        .collect();
    assert!(dirs.len() >= 10);
    for d in dirs {
        let ids = files_under(&t, d);
        let s = analyze(&t, d, &Filter::default(), 5);
        verify(&t, &ids, &s, 5);
    }
}

#[test]
fn filter_is_applied_before_counting() {
    let t = make_tree(20_000, 8);
    let f = Filter {
        min_size: Some(1024),
        max_size: Some(100_000),
        ..Default::default()
    };
    let ids: Vec<NodeId> = files_under(&t, 0)
        .into_iter()
        .filter(|&i| (1024..=100_000).contains(&t.node(i).size))
        .collect();
    let s = analyze(&t, 0, &f, 7);
    verify(&t, &ids, &s, 7);
    // clicking a size bucket = filter with its bounds -> same count as the bucket row
    let full = analyze(&t, 0, &Filter::default(), 0);
    for b in SizeBucket::all() {
        let (lo, hi) = b.bounds();
        let f = Filter {
            min_size: Some(lo),
            max_size: hi,
            ..Default::default()
        };
        let s = analyze(&t, 0, &f, 0);
        assert_eq!(
            s.files, full.sizes[b.0 as usize].count,
            "bucket {} via bounds filter",
            b.0
        );
    }
}

#[test]
fn real_scan_stats_match_fixture_manifest() {
    let root = TempRoot::new("stats");
    let m = build_small(&root);
    let t = scan_blocking(
        &root.path,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    let s = analyze(&t, 0, &Filter::default(), 3);
    assert_eq!(s.files, m.file_count);
    assert_eq!(s.size, m.total_size);
    let got: BTreeMap<String, (u64, u64)> = s
        .types
        .iter()
        .map(|r| (r.ext.clone(), (r.count, r.size)))
        .collect();
    assert_eq!(got, m.by_ext, "per-extension tally vs fixture manifest");
    assert_eq!(s.sizes[0].count, m.zero_byte_files);
    let top: Vec<u64> = s.top_files.iter().map(|&i| t.node(i).size).collect();
    assert_eq!(top, vec![5000, 5000, 4096]);
    assert!(s.allocated >= s.size);
}
