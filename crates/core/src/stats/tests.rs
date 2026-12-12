use super::*;
use crate::scan::{scan_blocking, ScanOptions};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[test]
fn bucket_boundaries_and_labels() {
    let cases: [(u64, u8); 22] = [
        (0, 0),
        (1, 1),
        (9, 1),
        (10, 2),
        (99, 2),
        (100, 3),
        (1023, 3),
        (1024, 4),
        (10_239, 4),
        (10_240, 5),
        (102_399, 5),
        (102_400, 6),
        (1_048_575, 6),
        (1_048_576, 7),
        (10 * 1024 * 1024, 8),
        (100 * 1024 * 1024, 9),
        (1024u64.pow(3), 10),
        (10 * 1024u64.pow(3), 11),
        (100 * 1024u64.pow(3), 12),
        (1024u64.pow(4) - 1, 12),
        (1024u64.pow(4), 13),
        (u64::MAX, 13),
    ];
    for (size, b) in cases {
        assert_eq!(SizeBucket::of(size).0, b, "size {size}");
        let (lo, hi) = SizeBucket(b).bounds();
        assert!(size >= lo && hi.is_none_or(|h| size <= h), "bounds of {b}");
    }
    let labels: Vec<String> = SizeBucket::all().map(|b| b.label()).collect();
    assert_eq!(
        labels,
        [
            "0 B",
            "1–10 B",
            "10–100 B",
            "100 B–1 KB",
            "1–10 KB",
            "10–100 KB",
            "100 KB–1 MB",
            "1–10 MB",
            "10–100 MB",
            "100 MB–1 GB",
            "1–10 GB",
            "10–100 GB",
            "100 GB–1 TB",
            "≥ 1 TB",
        ]
    );
    // buckets tile the whole range with no gap or overlap
    for b in 0..13u8 {
        let (_, hi) = SizeBucket(b).bounds();
        let (lo2, _) = SizeBucket(b + 1).bounds();
        assert_eq!(hi.unwrap() + 1, lo2);
    }
}

fn mk(p: &std::path::Path, n: usize) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, vec![7u8; n]).unwrap();
}

#[test]
fn numbers_match_an_independent_calculation() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let files: [(&str, usize); 12] = [
        ("a/one.JPG", 100),
        ("a/two.jpg", 5000),
        ("a/three.png", 0),
        ("b/movie.mkv", 3_000_000),
        ("b/song.mp3", 123_456),
        ("b/readme", 12),
        ("b/.config", 33),
        ("b/deep/x.TXT", 7),
        ("b/deep/y.txt", 8192),
        ("c/app.exe", 2_000_000),
        ("c/data.xyz", 1),
        ("c/รายงาน.docx", 4097),
    ];
    for (p, n) in files {
        mk(&r.join(p), n);
    }
    let t = scan_blocking(
        r,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    let cl = t.stats.cluster_size as u64;
    let alloc = |n: usize| (n as u64).div_ceil(cl) * cl;

    // independent oracle straight from the list above
    let mut ext: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    for (p, n) in files {
        let name = p.rsplit('/').next().unwrap();
        let e = match name.rfind('.') {
            Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_lowercase(),
            _ => String::new(),
        };
        let v = ext.entry(e).or_default();
        v.0 += 1;
        v.1 += n as u64;
        v.2 += alloc(n);
    }

    let s = analyze(&t, 0, &Filter::default(), 3);
    assert_eq!(s.files, 12);
    assert_eq!(s.size, files.iter().map(|f| f.1 as u64).sum::<u64>());
    assert_eq!(s.allocated, files.iter().map(|f| alloc(f.1)).sum::<u64>());

    assert_eq!(s.types.len(), ext.len());
    for row in &s.types {
        let want = ext[&row.ext];
        assert_eq!(
            (row.count, row.size, row.allocated),
            want,
            "ext {:?}",
            row.ext
        );
    }
    assert!(s.types.windows(2).all(|w| w[0].size >= w[1].size));
    let jpg = s.types.iter().find(|r| r.ext == "jpg").unwrap();
    assert_eq!(jpg.count, 2);
    assert_eq!(jpg.avg_size(), 2550);
    assert_eq!(jpg.wasted(), alloc(100) + alloc(5000) - 5100);
    assert_eq!(s.types.iter().find(|r| r.ext == "txt").unwrap().count, 2);
    assert_eq!(s.types.iter().find(|r| r.ext.is_empty()).unwrap().count, 2); // readme + .config

    // categories partition the files
    assert_eq!(s.categories.len(), 8);
    assert_eq!(s.categories.iter().map(|c| c.count).sum::<u64>(), 12);
    assert_eq!(s.categories.iter().map(|c| c.size).sum::<u64>(), s.size);
    let cat = |c: Category| s.categories.iter().find(|r| r.category == c).unwrap();
    assert_eq!(cat(Category::Image).count, 3);
    assert_eq!(cat(Category::Video).size, 3_000_000);
    assert_eq!(cat(Category::Audio).count, 1);
    assert_eq!(cat(Category::Document).count, 3); // 2 txt + docx
    assert_eq!(cat(Category::Program).count, 1);
    assert_eq!(cat(Category::Other).count, 3); // readme .config data.xyz

    // size ranges
    assert_eq!(s.sizes.len(), 14);
    assert_eq!(s.sizes.iter().map(|b| b.count).sum::<u64>(), 12);
    let bk = |size: u64| &s.sizes[SizeBucket::of(size).0 as usize];
    assert_eq!(s.sizes[0].count, 1); // the 0 B file
    assert_eq!(s.sizes[0].allocated, 0);
    assert_eq!(bk(3_000_000).count, 2); // 1-10 MB: mkv + exe
    assert_eq!(bk(5000).count, 3); // 1-10 KB: 5000, 4097, 8192

    // top files
    let names: Vec<&str> = s.top_files.iter().map(|&i| &*t.node(i).name).collect();
    assert_eq!(names, ["movie.mkv", "app.exe", "song.mp3"]);
}

#[test]
fn scope_and_filter_apply() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    mk(&r.join("p/a.jpg"), 100);
    mk(&r.join("p/b.txt"), 200);
    mk(&r.join("q/c.jpg"), 400);
    let t = scan_blocking(
        r,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    let p = t.find(&r.join("p")).unwrap();
    let s = analyze(&t, p, &Filter::default(), 10);
    assert_eq!((s.files, s.size), (2, 300));
    let f = Filter {
        presets: vec![Category::Image],
        ..Default::default()
    };
    let s = analyze(&t, 0, &f, 10);
    assert_eq!((s.files, s.size), (2, 500));
    assert_eq!(s.top_files.len(), 2);
    let none = Filter {
        wildcards: "*.nothing".into(),
        ..Default::default()
    };
    let s = analyze(&t, 0, &none, 5);
    assert_eq!(s.files, 0);
    assert!(s.types.is_empty() && s.top_files.is_empty());
    assert_eq!(s.categories.len(), 8);
    assert_eq!(s.sizes.len(), 14);
}

#[test]
fn bucket_filter_roundtrip() {
    // clicking a bar -> Filter bounds -> exactly the files of that bar
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    for (i, n) in [0usize, 5, 50, 500, 5000, 50_000, 500_000]
        .iter()
        .enumerate()
    {
        mk(&r.join(format!("f{i}.bin")), *n);
    }
    let t = scan_blocking(
        r,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    let s = analyze(&t, 0, &Filter::default(), 0);
    for row in &s.sizes {
        let (min, max) = row.bucket.bounds();
        let f = Filter {
            min_size: Some(min),
            max_size: max,
            ..Default::default()
        };
        assert_eq!(
            search(&t, 0, &f).len() as u64,
            row.count,
            "{}",
            row.bucket.label()
        );
    }
}

#[test]
fn top_n_larger_than_files_and_zero() {
    let dir = tempfile::tempdir().unwrap();
    mk(&dir.path().join("x.bin"), 10);
    let t = scan_blocking(
        dir.path(),
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    assert_eq!(analyze(&t, 0, &Filter::default(), 100).top_files.len(), 1);
    assert!(analyze(&t, 0, &Filter::default(), 0).top_files.is_empty());
}
