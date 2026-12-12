use super::*;
use std::fs;
use std::process::Command;

fn mk_file(p: &Path, size: usize) {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(p, vec![0x5Au8; size]).unwrap();
}

fn scan(root: &Path, opts: ScanOptions) -> ScanTree {
    scan_blocking(root, &opts, &Arc::new(AtomicBool::new(false)))
        .expect("scan ok")
        .expect("not cancelled")
}

fn find(t: &ScanTree, name: &str) -> NodeId {
    (0..t.len() as u32)
        .find(|&i| &*t.node(i).name == name)
        .unwrap_or_else(|| panic!("no node {name}"))
}

#[test]
fn sizes_counts_and_allocated_are_exact() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    mk_file(&r.join("a.txt"), 1);
    mk_file(&r.join("b.bin"), 4096);
    mk_file(&r.join("c.bin"), 4097);
    mk_file(&r.join("empty.txt"), 0);
    mk_file(&r.join("sub").join("d.dat"), 10_000);
    mk_file(&r.join("sub").join("deep").join("e.dat"), 100);
    fs::create_dir_all(r.join("emptydir")).unwrap();

    let t = scan(r, ScanOptions::default());
    let cl = t.stats.cluster_size as u64;
    assert!(cl.is_power_of_two());
    let up = |s: u64| if s == 0 { 0 } else { s.div_ceil(cl) * cl };

    let root = t.root();
    assert_eq!(root.size, 1 + 4096 + 4097 + 10_000 + 100);
    assert_eq!(
        root.allocated,
        up(1) + up(4096) + up(4097) + up(10_000) + up(100)
    );
    assert_eq!(root.files, 6);
    // sub, deep, emptydir (+ root counted in stats)
    assert_eq!(root.dirs, 3);
    assert_eq!(t.stats.files, 6);
    assert_eq!(t.stats.dirs, 4);
    assert_eq!(t.len(), 1 + 6 + 3);

    let sub = find(&t, "sub");
    assert_eq!(t.node(sub).size, 10_100);
    assert_eq!(t.node(sub).files, 2);
    assert_eq!(t.node(sub).dirs, 1);
    assert!(t.node(sub).is_dir());
    let e = find(&t, "e.dat");
    assert_eq!(t.node(e).allocated, up(100));
    assert_eq!(t.node(e).wasted(), up(100) - 100);
    assert_eq!(t.path(e), r.join("sub").join("deep").join("e.dat"));
    assert_eq!(t.ancestors(e).len(), 4);
    assert_eq!(t.find(&r.join("sub").join("deep")), Some(find(&t, "deep")));
    assert_eq!(t.find(&r.join("nope")), None);

    // direct files row
    let (c, s, _) = t.direct_files(0);
    assert_eq!((c, s), (4, 1 + 4096 + 4097));
    assert_eq!(t.node(find(&t, "empty.txt")).allocated, 0);
}

#[test]
fn children_are_contiguous_and_sorted_by_size() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    mk_file(&r.join("small"), 10);
    mk_file(&r.join("big"), 9000);
    mk_file(&r.join("mid").join("x"), 500);
    mk_file(&r.join("mid").join("y"), 600);
    let t = scan(r, ScanOptions::default());
    let names: Vec<&str> = t.children_nodes(0).iter().map(|n| &*n.name).collect();
    assert_eq!(names, ["big", "mid", "small"]);
    let mid = find(&t, "mid");
    let kids: Vec<&str> = t.children_nodes(mid).iter().map(|n| &*n.name).collect();
    assert_eq!(kids, ["y", "x"]);
    for id in 0..t.len() as u32 {
        for c in t.children(id) {
            assert_eq!(t.node(c).parent, id);
        }
    }
    // folder size == sum of children
    for id in 0..t.len() as u32 {
        if t.node(id).is_dir() {
            let s: u64 = t.children_nodes(id).iter().map(|n| n.size).sum();
            assert_eq!(t.node(id).size, s);
        }
    }
}

#[test]
fn thai_and_emoji_names() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    mk_file(&r.join("โฟลเดอร์ไทย").join("รายงาน ปี 2569.txt"), 123);
    mk_file(&r.join("😀 emoji").join("📁 file.txt"), 77);
    let t = scan(r, ScanOptions::default());
    assert_eq!(t.root().size, 200);
    let f = find(&t, "รายงาน ปี 2569.txt");
    assert_eq!(t.path(f), r.join("โฟลเดอร์ไทย").join("รายงาน ปี 2569.txt"));
    assert!(t.path(find(&t, "📁 file.txt")).exists());
    assert_eq!(t.node(f).extension(), "txt");
}

#[test]
fn paths_longer_than_260_are_scanned() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = dir.path().to_path_buf();
    while p.to_string_lossy().len() < 320 {
        p.push("long_folder_name_0123456789");
    }
    mk_file(&p.join("deep.bin"), 5000);
    assert!(p.to_string_lossy().len() > 260);
    let t = scan(dir.path(), ScanOptions::default());
    assert_eq!(t.root().size, 5000);
    assert_eq!(t.stats.skipped, 0);
    assert_eq!(t.node(find(&t, "deep.bin")).size, 5000);
    // tempdir cleanup of a long path needs the verbatim prefix
    let _ = fs::remove_dir_all(walk::verbatim(dir.path()));
}

#[test]
fn hidden_option() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    mk_file(&r.join("visible.txt"), 10);
    mk_file(&r.join("secret.txt"), 20);
    let st = Command::new("attrib")
        .arg("+h")
        .arg(r.join("secret.txt"))
        .status()
        .unwrap();
    assert!(st.success());
    let all = scan(r, ScanOptions::default());
    assert_eq!(all.root().size, 30);
    assert!(all.node(find(&all, "secret.txt")).is_hidden());
    let vis = scan(
        r,
        ScanOptions {
            include_hidden: false,
            ..Default::default()
        },
    );
    assert_eq!(vis.root().size, 10);
}

#[test]
fn junction_is_not_followed_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    mk_file(&r.join("real").join("data.bin"), 1000);
    let st = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(r.join("link"))
        .arg(r.join("real"))
        .output()
        .unwrap();
    assert!(st.status.success(), "mklink failed");

    let t = scan(r, ScanOptions::default());
    assert_eq!(
        t.root().size,
        1000,
        "junction target must not be counted twice"
    );
    let link = find(&t, "link");
    assert!(t.node(link).is_reparse());
    assert_eq!(t.node(link).size, 0);

    let followed = scan(
        r,
        ScanOptions {
            follow_junctions: true,
            ..Default::default()
        },
    );
    assert_eq!(followed.root().size, 2000);
    // remove the junction itself, not its target
    let _ = Command::new("cmd")
        .args(["/c", "rmdir"])
        .arg(r.join("link"))
        .status();
}

#[test]
fn junction_loop_terminates_when_not_following() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    mk_file(&r.join("a").join("f.bin"), 10);
    let st = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(r.join("a").join("loop"))
        .arg(r)
        .output()
        .unwrap();
    assert!(st.status.success());
    let t = scan(r, ScanOptions::default());
    assert_eq!(t.root().size, 10);
    let _ = Command::new("cmd")
        .args(["/c", "rmdir"])
        .arg(r.join("a").join("loop"))
        .status();
}

#[test]
fn compressed_file_uses_real_allocation() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("zeros.bin");
    fs::write(&f, vec![0u8; 4 << 20]).unwrap();
    let out = Command::new("compact").arg("/c").arg(&f).output().unwrap();
    if !out.status.success() {
        return; // volume without NTFS compression: nothing to verify
    }
    let t = scan(dir.path(), ScanOptions::default());
    let n = t.node(find(&t, "zeros.bin"));
    assert_eq!(n.size, 4 << 20);
    assert!(
        n.allocated < n.size / 2,
        "allocated {} not reduced",
        n.allocated
    );
    assert!(n.flags & F_COMPRESSED != 0);
}

#[test]
fn unreadable_folder_is_counted_not_fatal() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    mk_file(&r.join("ok").join("a.bin"), 100);
    mk_file(&r.join("locked").join("b.bin"), 200);
    let locked = r.join("locked");
    let deny = Command::new("icacls")
        .arg(&locked)
        .args(["/deny", "*S-1-1-0:(RD)"])
        .output()
        .unwrap();
    let t = scan(r, ScanOptions::default());
    // always restore before asserting so the temp dir can be removed
    let _ = Command::new("icacls")
        .arg(&locked)
        .args(["/remove:d", "*S-1-1-0"])
        .output();
    if deny.status.success() {
        assert_eq!(t.stats.skipped, 1);
        assert!(t.node(find(&t, "locked")).is_denied());
        assert_eq!(t.root().size, 100);
    }
}

#[test]
fn two_thousand_files_match_independent_total() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let mut expect_size = 0u64;
    let mut expect_alloc = 0u64;
    let cl = 4096u64;
    let mut seed = 12345u64;
    for d in 0..20 {
        for f in 0..100 {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let size = ((seed >> 33) % 20_000) as usize;
            mk_file(
                &r.join(format!("d{d:03}")).join(format!("f{f:03}.dat")),
                size,
            );
            expect_size += size as u64;
            expect_alloc += (size as u64).div_ceil(cl) * cl;
        }
    }
    let t = scan(r, ScanOptions::default());
    assert_eq!(t.stats.files, 2_000);
    assert_eq!(t.stats.dirs, 21);
    assert_eq!(t.root().size, expect_size);
    assert_eq!(t.root().allocated, expect_alloc);
    // a single-threaded scan gives the same answer
    let t1 = scan(
        r,
        ScanOptions {
            threads: 1,
            ..Default::default()
        },
    );
    assert_eq!(t1.root().size, expect_size);
    assert_eq!(t1.len(), t.len());
}

#[test]
fn cancel_stops_quickly_and_events_flow() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    for d in 0..300 {
        for f in 0..20 {
            mk_file(&r.join(format!("d{d}")).join(format!("f{f}")), 10);
        }
    }
    // normal run emits progress then Done
    let h = start_scan(r.to_path_buf(), ScanOptions::default());
    let mut progress = 0;
    let mut done = false;
    for ev in h.events.iter() {
        match ev {
            ScanEvent::Progress(_) => progress += 1,
            ScanEvent::Done(t) => {
                assert_eq!(t.stats.files, 6000);
                done = true;
                break;
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    assert!(done && progress >= 1);

    // cancelled run
    let h = start_scan(r.to_path_buf(), ScanOptions::default());
    h.cancel();
    let t0 = Instant::now();
    loop {
        match h.events.recv_timeout(Duration::from_secs(5)).unwrap() {
            ScanEvent::Progress(_) => {}
            ScanEvent::Cancelled | ScanEvent::Done(_) => break,
            ScanEvent::Failed(e) => panic!("{e}"),
        }
    }
    assert!(
        t0.elapsed() < Duration::from_secs(3), // loose: unit tests run under load; real latency is in scan_bench (10-22 ms)
        "cancel took {:?}",
        t0.elapsed()
    );
}

#[test]
fn errors_for_bad_roots() {
    let dir = tempfile::tempdir().unwrap();
    let no = dir.path().join("missing");
    let r = scan_blocking(
        &no,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    );
    assert!(matches!(r, Err(ScanError::NotFound(_))));
    let f = dir.path().join("file.txt");
    mk_file(&f, 5);
    let r = scan_blocking(
        &f,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    );
    assert!(matches!(r, Err(ScanError::NotADirectory(_))));
}

#[test]
fn normalize_root_forms() {
    assert_eq!(normalize_root(Path::new("D:")), PathBuf::from("D:\\"));
    assert_eq!(normalize_root(Path::new("D:\\")), PathBuf::from("D:\\"));
    assert_eq!(
        normalize_root(Path::new("D:/Photo-IT/")),
        PathBuf::from("D:\\Photo-IT")
    );
    assert_eq!(
        normalize_root(Path::new("D:\\a\\b\\")),
        PathBuf::from("D:\\a\\b")
    );
}

#[test]
fn subtract_updates_ancestors() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    mk_file(&r.join("a").join("x.bin"), 1000);
    mk_file(&r.join("a").join("y.bin"), 500);
    mk_file(&r.join("b.bin"), 100);
    let mut t = scan(r, ScanOptions::default());
    let before = t.root().allocated;
    let x = find(&t, "x.bin");
    let xa = t.node(x).allocated;
    assert!(t.subtract(x));
    assert_eq!(t.root().size, 600);
    assert_eq!(t.root().allocated, before - xa);
    assert_eq!(t.root().files, 2);
    let a = find(&t, "a");
    assert_eq!(t.node(a).size, 500);
    assert_eq!(t.live_children(a).count(), 1);
    assert!(!t.subtract(0));
}
