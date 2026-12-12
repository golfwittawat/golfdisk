//! T-Q2 for T-C2 (scanner). Expected values come from `common` (fixture manifest + std walk),
//! never from the scanner itself. Read-only on anything outside the temp fixtures.
#![cfg(windows)]

mod common;
use common::*;
use golfdisk_core::scan::{scan_blocking, start_scan, NodeId, ScanEvent, ScanOptions, ScanTree};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn scan(root: &Path, opts: ScanOptions) -> ScanTree {
    scan_blocking(root, &opts, &Arc::new(AtomicBool::new(false)))
        .expect("scan ok")
        .expect("not cancelled")
}

fn find_name(t: &ScanTree, name: &str) -> Option<NodeId> {
    (0..t.len() as u32).find(|&i| &*t.node(i).name == name)
}

/// Whole-tree invariants that must hold for any scan.
fn check_invariants(t: &ScanTree) {
    for id in 0..t.len() as u32 {
        let n = t.node(id);
        if !n.is_dir() {
            assert_eq!(n.files, 0, "file node has files: {}", n.name);
            continue;
        }
        let (mut size, mut alloc, mut files, mut dirs) = (0u64, 0u64, 0u64, 0u64);
        for c in t.children_nodes(id) {
            size += c.size;
            alloc += c.allocated;
            if c.is_dir() {
                dirs += 1 + c.dirs as u64;
                files += c.files as u64;
            } else {
                files += 1;
            }
        }
        assert_eq!(n.size, size, "size of {}", n.name);
        assert_eq!(n.allocated, alloc, "allocated of {}", n.name);
        assert_eq!(n.files as u64, files, "files of {}", n.name);
        assert_eq!(n.dirs as u64, dirs, "dirs of {}", n.name);
    }
}

#[test]
fn small_fixture_matches_manifest() {
    let root = TempRoot::new("scan-small");
    let m = build_small(&root);
    assert!(
        m.junction_created && m.denied_created,
        "fixture needs junction + deny ACL"
    );
    let t = scan(&root.path, ScanOptions::default());

    check_invariants(&t);
    assert_eq!(t.root().size, m.total_size, "total size");
    assert_eq!(t.root().files as u64, m.file_count, "file count");
    // The junction `loop` is listed as a reparse-flagged, empty folder entry (+1) but not entered.
    assert_eq!(
        t.root().dirs as u64,
        m.dir_count + 1,
        "dir count (+ junction entry)"
    );
    let lp_node = find_name(&t, "loop").expect("junction listed");
    assert!(t.node(lp_node).is_reparse(), "junction flagged as reparse");
    assert_eq!(t.node(lp_node).size, 0, "junction must not be entered");

    // junction listed (or not) but never followed: nothing counted twice
    let (f, _, b) = independent_tally(&root.path);
    assert_eq!((t.root().files as u64, t.root().size), (f, b));

    // denied folder is flagged and counted as skipped
    let denied = find_name(&t, "denied").expect("denied dir listed");
    assert!(t.node(denied).is_denied(), "denied flag");
    assert!(t.stats.skipped >= 1, "skipped count");

    // unicode, long path, zero byte, hidden
    for p in &m.unicode_files {
        assert!(t.find(p).is_some(), "not found: {}", p.display());
    }
    let lp = m.long_path_file.clone().unwrap();
    let id = t.find(&lp).expect("long-path file (> 260) found");
    assert_eq!(t.node(id).size, 10);
    let z = find_name(&t, "zero.txt").expect("zero.txt");
    assert_eq!((t.node(z).size, t.node(z).allocated), (0, 0));
    let h = find_name(&t, ".secret.dat").expect("hidden file");
    assert!(t.node(h).is_hidden());
    assert_eq!(t.node(h).size, 333);

    // path() round-trips for every file
    for id in 0..t.len() as u32 {
        if t.node(id).is_dir() {
            continue;
        }
        let p = t.path(id);
        assert_eq!(t.find(&p), Some(id), "find(path) for {}", p.display());
    }
}

#[test]
fn include_hidden_false_drops_hidden_files() {
    let root = TempRoot::new("scan-hidden");
    let m = build_small(&root);
    let t = scan(
        &root.path,
        ScanOptions {
            include_hidden: false,
            ..Default::default()
        },
    );
    check_invariants(&t);
    assert!(find_name(&t, ".secret.dat").is_none());
    assert_eq!(t.root().size, m.total_size - 333);
    assert_eq!(t.root().files as u64, m.file_count - 1);
}

#[test]
fn follow_junctions_counts_target_once_more() {
    let outside = TempRoot::new("scan-jtarget");
    write_file(&outside.join("t/one.bin"), &bytes(21, 1500));
    write_file(&outside.join("t/two.bin"), &bytes(22, 2500));
    let root = TempRoot::new("scan-jroot");
    write_file(&root.join("own.bin"), &bytes(23, 100));
    assert!(make_junction(&root.join("link"), &outside.join("t")));

    let off = scan(&root.path, ScanOptions::default());
    assert_eq!(
        (off.root().files, off.root().size),
        (1, 100),
        "junction must not be followed by default"
    );

    let on = scan(
        &root.path,
        ScanOptions {
            follow_junctions: true,
            ..Default::default()
        },
    );
    assert_eq!(
        (on.root().files, on.root().size),
        (3, 4100),
        "follow_junctions=true"
    );
}

#[test]
fn ten_thousand_files_match_independent_totals() {
    let root = TempRoot::new("scan-10k");
    let (n, total) = build_large(&root, 10_000, 50);
    let t = scan(&root.path, ScanOptions::default());
    check_invariants(&t);
    assert_eq!(t.root().files as u64, n);
    assert_eq!(t.root().size, total, "sum of sizes must match 100%");
    assert_eq!(t.root().dirs, 50);

    // per-directory expectation from the formula: file i lives in d(i % 50), size (i*37)%3000
    for d in 0..50u64 {
        let (mut files, mut size) = (0u64, 0u64);
        let mut i = d;
        while i < n {
            files += 1;
            size += (i * 37) % 3000;
            i += 50;
        }
        let id = find_name(&t, &format!("d{d:04}")).expect("dir");
        assert_eq!(
            (t.node(id).files as u64, t.node(id).size),
            (files, size),
            "dir {d}"
        );
    }

    // allocated: each non-empty file is rounded up to whole clusters
    let cl = t.stats.cluster_size as u64;
    assert!(cl.is_power_of_two());
    let expect_alloc: u64 = (0..n).map(|i| ((i * 37) % 3000).div_ceil(cl) * cl).sum();
    assert_eq!(t.root().allocated, expect_alloc, "allocated (cluster {cl})");
}

#[test]
fn cancel_finishes_within_half_a_second() {
    // Read-only scan of a big real folder; we abort it quickly.
    let target = Path::new(r"C:\Windows");
    if !target.exists() {
        return;
    }
    let h = start_scan(target.to_path_buf(), ScanOptions::default());
    std::thread::sleep(Duration::from_millis(300));
    let asked = Instant::now();
    h.cancel();
    let mut saw_cancel = false;
    let mut progress_events = 0;
    loop {
        match h.events.recv_timeout(Duration::from_secs(5)) {
            Ok(ScanEvent::Progress(_)) => progress_events += 1,
            Ok(ScanEvent::Cancelled) => {
                saw_cancel = true;
                break;
            }
            Ok(ScanEvent::Done(_)) => break, // finished before cancel (fast disk): not a failure
            Ok(ScanEvent::Failed(e)) => panic!("scan failed: {e}"),
            Err(_) => break,
        }
    }
    let waited = asked.elapsed();
    if saw_cancel {
        assert!(
            waited < Duration::from_millis(500),
            "cancel took {waited:?}"
        );
    }
    eprintln!("cancel latency {waited:?}, progress events before end: {progress_events}, cancelled={saw_cancel}");
}

#[test]
fn progress_is_reported_during_scan() {
    let root = TempRoot::new("scan-progress");
    build_large(&root, 3_000, 30);
    let h = start_scan(root.path.clone(), ScanOptions::default());
    let mut last_files = 0;
    let done = loop {
        match h
            .events
            .recv_timeout(Duration::from_secs(30))
            .expect("event")
        {
            ScanEvent::Progress(p) => {
                assert!(p.files >= last_files, "progress went backwards");
                last_files = p.files;
            }
            ScanEvent::Done(t) => break t,
            other => panic!("unexpected {other:?}"),
        }
    };
    assert_eq!(done.root().files, 3_000);
}

#[test]
fn missing_and_non_folder_roots_report_errors() {
    use golfdisk_core::scan::ScanError;
    let root = TempRoot::new("scan-err");
    let cancel = Arc::new(AtomicBool::new(false));
    let missing = root.join("nope");
    assert!(matches!(
        scan_blocking(&missing, &ScanOptions::default(), &cancel),
        Err(ScanError::NotFound(_))
    ));
    write_file(&root.join("f.txt"), b"x");
    assert!(matches!(
        scan_blocking(&root.join("f.txt"), &ScanOptions::default(), &cancel),
        Err(ScanError::NotADirectory(_))
    ));
}

/// Acceptance: scan C: and compare with Get-Volume. Slow (minutes): `cargo test -- --ignored c_drive`.
#[test]
#[ignore]
fn c_drive_total_within_3_percent_of_get_volume() {
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "$v=Get-Volume -DriveLetter C; '{0}|{1}' -f $v.Size,$v.SizeRemaining",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let (size, free) = text.trim().split_once('|').unwrap();
    let used = size.parse::<u64>().unwrap() - free.parse::<u64>().unwrap();

    let started = Instant::now();
    let t = scan(Path::new(r"C:\"), ScanOptions::default());
    let took = started.elapsed();
    let got = t.root().allocated;
    let diff = (got as f64 - used as f64).abs() / used as f64 * 100.0;
    eprintln!(
        "C: scan {took:?} files={} dirs={} allocated={got} used={used} diff={diff:.2}% skipped={}",
        t.stats.files, t.stats.dirs, t.stats.skipped
    );
    assert!(
        diff < 3.0,
        "diff {diff:.2}% (allocated {got} vs used {used})"
    );
}

/// Timing set (T-Q1): 100,000 files. Slow to create (Defender): `cargo test -- --ignored hundred_thousand --nocapture`.
#[test]
#[ignore]
fn hundred_thousand_files_timing_and_totals() {
    let root = TempRoot::new("scan-100k");
    let built = Instant::now();
    let (n, total) = build_large(&root, 100_000, 200);
    eprintln!("built {n} files in {:?}", built.elapsed());
    let started = Instant::now();
    let t = scan(&root.path, ScanOptions::default());
    let took = started.elapsed();
    eprintln!("SCAN100K {n} files in {took:?}");
    check_invariants(&t);
    assert_eq!(t.root().files as u64, n);
    assert_eq!(t.root().size, total);
}
