//! T-Q2 for T-C5 (duplicates). Real files in a temp dir, scanned, then searched.
//! The oracle groups files from the facts this test created (content id, name, mtime), never from core's output.
//! Key property: NO false positives - files that differ by even one byte never share a group.
#![cfg(windows)]

mod common;
use common::synth::Rng;
use common::*;
use golfdisk_core::dupes::{
    find_duplicates, DupCriteria, DupError, DupMeter, DupOptions, DupResult, DupSource, HashKind,
    KeepRule,
};
use golfdisk_core::filter::Filter;
use golfdisk_core::scan::{scan_blocking, ScanOptions};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const T1: i64 = 1_600_000_000;

fn set_mtime(path: &Path, secs: i64) {
    let f = OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open for mtime");
    f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs as u64))
        .expect("set_modified");
}

/// 13 distinct contents. Contents 4-7 and 8-12 are crafted so a head/tail-only hash would be fooled.
fn content(id: usize) -> Vec<u8> {
    let flip = |mut v: Vec<u8>, at: usize| {
        v[at] ^= 0xFF;
        v
    };
    match id {
        0 => vec![],
        1 => vec![1],
        2 => vec![2],
        3 => bytes(30, 5),
        4 => bytes(40, 70_000),
        5 => flip(bytes(40, 70_000), 0),
        6 => flip(bytes(40, 70_000), 69_999),
        7 => flip(bytes(40, 70_000), 35_000),
        8 => bytes(50, 300_000),
        9 => flip(bytes(50, 300_000), 150_000), // differs only in the middle, outside head+tail 64 KB
        10 => flip(bytes(50, 300_000), 0),
        11 => flip(bytes(50, 300_000), 299_999),
        12 => bytes(60, 300_000),
        _ => unreachable!(),
    }
}
const N_CONTENT: usize = 13;

#[derive(Clone, Debug)]
struct Spec {
    rel: String,
    content: usize,
    mtime: i64,
}

fn name_of(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap()
}

fn build_random(root: &TempRoot, count: usize, seed: u64) -> Vec<Spec> {
    let mut r = Rng(seed | 1);
    let names = ["a.bin", "A.BIN", "b.bin", "copy.dat", "รายงาน.txt"];
    let mtimes = [T1, T1 + 1, T1 + 100_000];
    let mut seen = BTreeSet::new();
    let mut specs = vec![];
    while specs.len() < count {
        let d = r.below(40);
        let n = names[r.below(names.len() as u64) as usize];
        let rel = format!("d{d}/{n}");
        if !seen.insert(rel.to_lowercase()) {
            continue;
        }
        let s = Spec {
            rel,
            content: r.below(N_CONTENT as u64) as usize,
            mtime: mtimes[r.below(3) as usize],
        };
        let p = root.join(&s.rel);
        write_file(&p, &content(s.content));
        set_mtime(&p, s.mtime);
        specs.push(s);
    }
    specs
}

fn scan_src(root: &Path) -> DupSource {
    let t = scan_blocking(
        root,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    DupSource {
        tree: Arc::new(t),
        scope: 0,
    }
}

fn run(sources: &[DupSource], c: &DupCriteria) -> Result<DupResult, DupError> {
    find_duplicates(
        sources,
        &Filter::default(),
        c,
        &DupOptions::default(),
        &AtomicBool::new(false),
        &DupMeter::default(),
    )
}

fn path_of(sources: &[DupSource], f: &golfdisk_core::dupes::DupFile) -> String {
    sources[f.r.src as usize]
        .tree
        .path(f.r.id)
        .to_string_lossy()
        .to_lowercase()
        .replace('/', "\\")
}

fn result_sets(sources: &[DupSource], r: &DupResult) -> BTreeSet<BTreeSet<String>> {
    r.groups
        .iter()
        .map(|g| g.files.iter().map(|f| path_of(sources, f)).collect())
        .collect()
}

/// Oracle: equivalence classes over the facts, honoring the same criteria semantics.
fn oracle(root: &Path, specs: &[Spec], c: &DupCriteria) -> BTreeSet<BTreeSet<String>> {
    type Key = (Option<usize>, Option<usize>, Option<String>, Option<i64>);
    let mut groups: BTreeMap<Key, BTreeSet<String>> = BTreeMap::new();
    for s in specs {
        let size = content(s.content).len();
        if c.skip_empty && size == 0 {
            continue;
        }
        let name = name_of(&s.rel);
        let key: Key = (
            c.content.map(|_| s.content),
            (c.same_size && c.content.is_none()).then_some(size),
            c.same_name.then(|| {
                if c.case_sensitive {
                    name.to_string()
                } else {
                    name.to_lowercase()
                }
            }),
            c.same_date.then_some(s.mtime),
        );
        let p = root
            .join(&s.rel)
            .to_string_lossy()
            .to_lowercase()
            .replace('/', "\\");
        groups.entry(key).or_default().insert(p);
    }
    groups.into_values().filter(|g| g.len() >= 2).collect()
}

fn all_criteria() -> Vec<DupCriteria> {
    let mut v = vec![];
    for content in [None, Some(HashKind::Crc32), Some(HashKind::Blake3)] {
        for same_size in [false, true] {
            for same_name in [false, true] {
                for same_date in [false, true] {
                    for skip_empty in [false, true] {
                        for case_sensitive in [false, true] {
                            let c = DupCriteria {
                                content,
                                same_size,
                                same_name,
                                same_date,
                                similar_name: None,
                                skip_empty,
                                case_sensitive,
                            };
                            if content.is_some() || same_size || same_name || same_date {
                                v.push(c);
                            }
                        }
                    }
                }
            }
        }
    }
    v
}

#[test]
fn random_files_match_oracle_for_every_criteria_combination() {
    let root = TempRoot::new("dup-rand");
    let specs = build_random(&root, 110, 2024);
    let src = [scan_src(&root.path)];
    let combos = all_criteria();
    assert!(combos.len() > 80);
    let mut non_empty = 0;
    for c in &combos {
        let got = run(&src, c).expect("search ok");
        let want = oracle(&root.path, &specs, c);
        assert_eq!(result_sets(&src, &got), want, "criteria {c:?}");
        if !want.is_empty() {
            non_empty += 1;
        }
        // invariants of every result
        assert_eq!(
            got.files_in_groups as usize,
            got.groups.iter().map(|g| g.files.len()).sum::<usize>()
        );
        for g in &got.groups {
            assert!(g.files.len() >= 2);
            assert!(g.keeper < g.files.len());
            assert_eq!(
                g.deletable().count(),
                g.files.len() - 1,
                "exactly one keeper per group"
            );
            let paths: Vec<String> = g.files.iter().map(|f| path_of(&src, f)).collect();
            let mut sorted = paths.clone();
            sorted.sort_by(|a, b| a.split('\\').cmp(b.split('\\'))); // folder by folder, like Path ordering
            assert_eq!(paths, sorted, "files in a group are sorted by path");
        }
        let sum: u64 = got.groups.iter().map(|g| g.reclaimable()).sum();
        assert_eq!(got.reclaimable, sum);
        for w in got.groups.windows(2) {
            assert!(
                w[0].reclaimable() >= w[1].reclaimable(),
                "groups sorted by reclaimable desc"
            );
        }
    }
    assert!(non_empty > 40, "scenario too weak: {non_empty}");
}

#[test]
fn no_false_positive_for_one_byte_differences() {
    // Pairs that differ in exactly one byte, in each region (head, middle, tail), both hash kinds.
    let root = TempRoot::new("dup-onebyte");
    let layout = [
        ("small_a", 1usize),
        ("small_b", 2),
        ("mid70_a", 4),
        ("mid70_b", 7),
        ("head_a", 8),
        ("head_b", 10),
        ("tail_a", 8),
        ("tail_b", 11),
        ("middle_a", 8),
        ("middle_b", 9),
    ];
    for (n, c) in layout {
        write_file(&root.join(format!("{n}.bin")), &content(c));
    }
    // plus true twins, so a correct run still finds exactly these groups
    write_file(&root.join("twin1.bin"), &content(12));
    write_file(&root.join("twin2.bin"), &content(12));
    let src = [scan_src(&root.path)];
    for kind in [HashKind::Crc32, HashKind::Blake3] {
        let c = DupCriteria {
            content: Some(kind),
            ..Default::default()
        };
        let r = run(&src, &c).unwrap();
        let sets = result_sets(&src, &r);
        let names: BTreeSet<BTreeSet<String>> = sets
            .iter()
            .map(|g| {
                g.iter()
                    .map(|p| p.rsplit('\\').next().unwrap().to_string())
                    .collect()
            })
            .collect();
        // content 8 appears as head_a / tail_a / middle_a: one real group. Everything else is unique except twins.
        let want: BTreeSet<BTreeSet<String>> = [
            ["head_a.bin", "middle_a.bin", "tail_a.bin"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            ["twin1.bin", "twin2.bin"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        ]
        .into_iter()
        .collect();
        assert_eq!(names, want, "{kind:?}");
    }
}

#[test]
fn keep_rules_pick_the_right_file() {
    let root = TempRoot::new("dup-keep");
    let data = content(8);
    let rels = [
        ("deep/er/er/old.bin", T1),
        ("mid/new.bin", T1 + 5_000),
        ("a.bin", T1 + 2_000),
    ];
    for (rel, m) in rels {
        let p = root.join(rel);
        write_file(&p, &data);
        set_mtime(&p, m);
    }
    let src = [scan_src(&root.path)];
    let mut r = run(&src, &DupCriteria::default()).unwrap();
    assert_eq!(r.groups.len(), 1);

    let keeper = |r: &DupResult| path_of(&src, &r.groups[0].files[r.groups[0].keeper]);
    r.apply_keep_rule(&KeepRule::Newest, &src);
    assert!(
        keeper(&r).ends_with("mid\\new.bin"),
        "newest: {}",
        keeper(&r)
    );
    r.apply_keep_rule(&KeepRule::Oldest, &src);
    assert!(keeper(&r).ends_with("old.bin"), "oldest: {}", keeper(&r));
    r.apply_keep_rule(&KeepRule::ShortestPath, &src);
    assert!(keeper(&r).ends_with("\\a.bin"), "shortest: {}", keeper(&r));
    let letter = src[0]
        .tree
        .root_path
        .to_string_lossy()
        .chars()
        .next()
        .unwrap();
    r.apply_keep_rule(&KeepRule::DriveOrder(vec!['Z', letter]), &src);
    assert_eq!(r.groups[0].deletable().count(), 2);

    // totals recount after a rule change
    let g = &r.groups[0];
    let expect: u64 = g
        .files
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != g.keeper)
        .map(|(_, f)| f.allocated)
        .sum();
    assert_eq!(r.reclaimable, expect);
    assert_eq!(r.reclaimable_size, 2 * data.len() as u64);
}

#[test]
fn cross_source_groups_span_both_trees() {
    let a = TempRoot::new("dup-srcA");
    let b = TempRoot::new("dup-srcB");
    write_file(&a.join("x/one.bin"), &content(8));
    write_file(&b.join("y/two.bin"), &content(8));
    write_file(&b.join("y/other.bin"), &content(9));
    let src = [scan_src(&a.path), scan_src(&b.path)];
    let r = run(&src, &DupCriteria::default()).unwrap();
    assert_eq!(r.groups.len(), 1);
    let srcs: BTreeSet<u16> = r.groups[0].files.iter().map(|f| f.r.src).collect();
    assert_eq!(srcs, BTreeSet::from([0, 1]));
}

#[test]
fn similar_names() {
    let root = TempRoot::new("dup-similar");
    for n in [
        "photo.jpg",
        "photo (1).jpg",
        "photo - Copy.jpg",
        "Copy of photo.jpg",
        "photo2.jpg",
        "photoxyz.jpg",
        "photo.png",
        "other.jpg",
    ] {
        write_file(&root.join(n), &bytes(7, 3));
    }
    let src = [scan_src(&root.path)];
    let names = |r: &DupResult| -> Vec<BTreeSet<String>> {
        let mut v: Vec<BTreeSet<String>> = result_sets(&src, r)
            .into_iter()
            .map(|g| {
                g.into_iter()
                    .map(|p| p.rsplit('\\').next().unwrap().to_string())
                    .collect()
            })
            .collect();
        v.sort();
        v
    };
    let set = |xs: &[&str]| -> BTreeSet<String> { xs.iter().map(|s| s.to_lowercase()).collect() };
    let base = DupCriteria {
        content: None,
        same_size: false,
        similar_name: Some(0),
        skip_empty: false,
        ..Default::default()
    };

    // distance 0 = equal after dropping "(1)", "- Copy", "Copy of"
    let r0 = run(&src, &base).unwrap();
    assert_eq!(
        names(&r0),
        vec![set(&[
            "photo.jpg",
            "photo (1).jpg",
            "photo - copy.jpg",
            "copy of photo.jpg"
        ])]
    );

    // distance 1 pulls in photo2
    let r1 = run(
        &src,
        &DupCriteria {
            similar_name: Some(1),
            ..base.clone()
        },
    )
    .unwrap();
    assert_eq!(
        names(&r1),
        vec![set(&[
            "photo.jpg",
            "photo (1).jpg",
            "photo - copy.jpg",
            "copy of photo.jpg",
            "photo2.jpg"
        ])]
    );

    // distance 3 also pulls in photoxyz; other.jpg and photo.png (other extension) never join
    let r3 = run(
        &src,
        &DupCriteria {
            similar_name: Some(3),
            ..base
        },
    )
    .unwrap();
    let g = names(&r3);
    assert_eq!(g.len(), 1);
    assert!(g[0].contains("photoxyz.jpg"));
    assert!(!g[0].contains("photo.png") && !g[0].contains("other.jpg"));
}

#[test]
fn similar_name_case_sensitivity() {
    let root = TempRoot::new("dup-simcase");
    write_file(&root.join("d1/Report.txt"), b"x");
    write_file(&root.join("d2/report.txt"), b"y");
    let src = [scan_src(&root.path)];
    let mk = |cs| DupCriteria {
        content: None,
        same_size: false,
        similar_name: Some(0),
        skip_empty: false,
        case_sensitive: cs,
        ..Default::default()
    };
    assert_eq!(run(&src, &mk(false)).unwrap().groups.len(), 1);
    assert_eq!(run(&src, &mk(true)).unwrap().groups.len(), 0);
}

#[test]
fn no_criteria_cancel_and_empty_inputs() {
    let root = TempRoot::new("dup-misc");
    write_file(&root.join("a.bin"), &content(8));
    write_file(&root.join("b.bin"), &content(8));
    let src = [scan_src(&root.path)];

    let none = DupCriteria {
        content: None,
        same_size: false,
        same_name: false,
        same_date: false,
        similar_name: None,
        ..Default::default()
    };
    assert_eq!(run(&src, &none).unwrap_err(), DupError::NoCriteria);

    let cancelled = find_duplicates(
        &src,
        &Filter::default(),
        &DupCriteria::default(),
        &DupOptions::default(),
        &AtomicBool::new(true),
        &DupMeter::default(),
    );
    assert_eq!(cancelled.unwrap_err(), DupError::Cancelled);

    assert!(run(&[], &DupCriteria::default()).unwrap().groups.is_empty());

    // the filter narrows the candidates
    let f = Filter {
        wildcards: "*.nomatch".into(),
        ..Default::default()
    };
    let r = find_duplicates(
        &src,
        &f,
        &DupCriteria::default(),
        &DupOptions::default(),
        &AtomicBool::new(false),
        &DupMeter::default(),
    )
    .unwrap();
    assert!(r.groups.is_empty());
}

#[test]
fn locked_file_is_reported_and_does_not_break_the_rest() {
    let root = TempRoot::new("dup-locked");
    for n in ["a.bin", "b.bin", "locked.bin"] {
        write_file(&root.join(n), &content(8));
    }
    let src = [scan_src(&root.path)];
    // exclusive handle: other opens fail with a sharing violation
    let _hold = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(root.join("locked.bin"))
        .expect("lock");
    let r = run(&src, &DupCriteria::default()).unwrap();
    let sets = result_sets(&src, &r);
    assert_eq!(sets.len(), 1, "group of the two readable files");
    assert_eq!(sets.iter().next().unwrap().len(), 2);
    assert!(r.unreadable >= 1, "locked file counted as unreadable");
}

#[test]
fn empty_files_respect_skip_empty() {
    let root = TempRoot::new("dup-empty");
    write_file(&root.join("e1.txt"), b"");
    write_file(&root.join("e2.txt"), b"");
    let src = [scan_src(&root.path)];
    let skip = DupCriteria {
        skip_empty: true,
        ..Default::default()
    };
    assert!(run(&src, &skip).unwrap().groups.is_empty());
    let keep = DupCriteria {
        skip_empty: false,
        ..Default::default()
    };
    let r = run(&src, &keep).unwrap();
    assert_eq!(r.groups.len(), 1);
    assert_eq!(r.reclaimable_size, 0);
}

#[test]
fn search_never_modifies_files() {
    let root = TempRoot::new("dup-readonly");
    let specs = build_random(&root, 30, 5);
    let snapshot = |root: &Path| -> BTreeMap<PathBuf, (u64, SystemTime)> {
        specs
            .iter()
            .map(|s| {
                let p = root.join(&s.rel);
                let md = std::fs::metadata(&p).unwrap();
                (p, (md.len(), md.modified().unwrap()))
            })
            .collect()
    };
    let before = snapshot(&root.path);
    let src = [scan_src(&root.path)];
    let _ = run(&src, &DupCriteria::default()).unwrap();
    assert_eq!(before, snapshot(&root.path));
}
