use super::*;
use crate::scan::{scan_blocking, ScanOptions};
use std::fs;
use std::path::Path;
use std::time::SystemTime;

fn write(p: &Path, data: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

fn pattern(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u32).wrapping_mul(31).wrapping_add(seed as u32) as u8)
        .collect()
}

fn source(root: &Path) -> DupSource {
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

fn run_with(srcs: &[DupSource], filter: &Filter, c: &DupCriteria) -> Result<DupResult, DupError> {
    find_duplicates(
        srcs,
        filter,
        c,
        &DupOptions::default(),
        &AtomicBool::new(false),
        &DupMeter::default(),
    )
}

fn run(srcs: &[DupSource], c: &DupCriteria) -> DupResult {
    run_with(srcs, &Filter::default(), c).unwrap()
}

/// Each group as a sorted list of file names.
fn groups(r: &DupResult, srcs: &[DupSource]) -> Vec<Vec<String>> {
    let mut v: Vec<Vec<String>> = r
        .groups
        .iter()
        .map(|g| {
            let mut n: Vec<String> = g
                .files
                .iter()
                .map(|f| srcs[f.r.src as usize].tree.node(f.r.id).name.to_string())
                .collect();
            n.sort();
            n
        })
        .collect();
    v.sort();
    v
}

fn set_mtime(p: &Path, secs: u64) {
    let f = fs::OpenOptions::new().write(true).open(p).unwrap();
    f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

#[test]
fn content_groups_for_both_hashes_with_no_false_positive() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let a = pattern(5000, 1);
    let mut a_off = a.clone();
    *a_off.last_mut().unwrap() ^= 1; // differs by one byte at the very end
    write(&r.join("x/a.bin"), &a);
    write(&r.join("y/copy_of_a.bin"), &a);
    write(&r.join("z/a_off_by_one.bin"), &a_off);
    write(&r.join("z/other.bin"), &pattern(5001, 1));
    // > 128 KB: identical head and tail, differs by one byte in the middle
    let big = pattern(300_000, 7);
    let mut big_mid = big.clone();
    big_mid[150_000] ^= 0xFF;
    write(&r.join("big/one.dat"), &big);
    write(&r.join("big/two.dat"), &big);
    write(&r.join("big/mid_diff.dat"), &big_mid);
    // > 128 KB: differs in the last byte (inside the partial window)
    let mut big_tail = big.clone();
    *big_tail.last_mut().unwrap() ^= 1;
    write(&r.join("big/tail_diff.dat"), &big_tail);

    let srcs = [source(r)];
    for kind in [HashKind::Blake3, HashKind::Crc32] {
        let c = DupCriteria {
            content: Some(kind),
            ..Default::default()
        };
        let res = run(&srcs, &c);
        assert_eq!(
            groups(&res, &srcs),
            vec![
                vec!["a.bin".to_string(), "copy_of_a.bin".to_string()],
                vec!["one.dat".to_string(), "two.dat".to_string()],
            ],
            "{kind:?}"
        );
        assert_eq!(res.files_in_groups, 4);
        assert_eq!(res.unreadable, 0);
        for g in &res.groups {
            assert!(g.keeper < g.files.len());
            assert_eq!(g.deletable().count(), g.files.len() - 1);
        }
        // reclaimable = allocated of the two non-keepers
        let cl = srcs[0].tree.stats.cluster_size as u64;
        let want = 5000u64.div_ceil(cl) * cl + 300_000u64.div_ceil(cl) * cl;
        assert_eq!(res.reclaimable, want);
        assert_eq!(res.reclaimable_size, 5000 + 300_000);
    }
}

#[test]
fn empty_files() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("e1"), b"");
    write(&r.join("sub/e2"), b"");
    let srcs = [source(r)];
    let skip = run(&srcs, &DupCriteria::default());
    assert!(skip.groups.is_empty());
    let keep = run(
        &srcs,
        &DupCriteria {
            skip_empty: false,
            ..Default::default()
        },
    );
    assert_eq!(keep.groups.len(), 1);
}

#[test]
fn name_date_and_size_criteria() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("a/Report.txt"), b"11111");
    write(&r.join("b/report.TXT"), b"22222"); // same name ignoring case, same size, other content
    write(&r.join("c/report.txt"), b"333");
    write(&r.join("d/other.txt"), b"44444");
    set_mtime(&r.join("a/Report.txt"), 1_700_000_000);
    set_mtime(&r.join("d/other.txt"), 1_700_000_000);
    set_mtime(&r.join("b/report.TXT"), 1_600_000_000);
    set_mtime(&r.join("c/report.txt"), 1_500_000_000);
    let srcs = [source(r)];

    let by_name = |case| DupCriteria {
        content: None,
        same_size: false,
        same_name: true,
        case_sensitive: case,
        ..Default::default()
    };
    let g = groups(&run(&srcs, &by_name(false)), &srcs);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].len(), 3);
    // case-sensitive: "report.txt" vs "Report.txt" vs "report.TXT" are all different
    assert!(run(&srcs, &by_name(true)).groups.is_empty());

    // name + size
    let c = DupCriteria {
        same_name: true,
        content: None,
        ..Default::default()
    };
    let g = groups(&run(&srcs, &c), &srcs);
    assert_eq!(
        g,
        vec![vec!["Report.txt".to_string(), "report.TXT".to_string()]]
    );

    // date only
    let c = DupCriteria {
        content: None,
        same_size: false,
        same_date: true,
        ..Default::default()
    };
    let g = groups(&run(&srcs, &c), &srcs);
    assert_eq!(
        g,
        vec![vec!["Report.txt".to_string(), "other.txt".to_string()]]
    );

    // size only
    let c = DupCriteria {
        content: None,
        ..Default::default()
    };
    let g = groups(&run(&srcs, &c), &srcs);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].len(), 3); // the three 5-byte files

    // content on top of same size separates the 5-byte files
    assert!(run(&srcs, &DupCriteria::default()).groups.is_empty());
}

#[test]
fn similar_names() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    for (p, c) in [
        ("1/photo.jpg", 1u8),
        ("2/photo (1).jpg", 2),
        ("3/photo - Copy.jpg", 3),
        ("4/Copy of photo.jpg", 4),
        ("5/photos.jpg", 5),
        ("6/photo.png", 6),
        ("7/totally different.jpg", 7),
        ("8/foto.jpg", 8),
    ] {
        write(&r.join(p), &[c; 10]);
    }
    let srcs = [source(r)];
    let sim = |k: u32| DupCriteria {
        content: None,
        same_size: false,
        similar_name: Some(k),
        ..Default::default()
    };
    // k=0: only equal after dropping "(1)" / "- Copy" / "Copy of"
    let g = groups(&run(&srcs, &sim(0)), &srcs);
    assert_eq!(
        g,
        vec![vec![
            "Copy of photo.jpg".to_string(),
            "photo (1).jpg".to_string(),
            "photo - Copy.jpg".to_string(),
            "photo.jpg".to_string(),
        ]]
    );
    // k=1: "photos" joins; "foto" is 2 edits away; ".png" never joins (other extension)
    let g = groups(&run(&srcs, &sim(1)), &srcs);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].len(), 5);
    assert!(g[0].contains(&"photos.jpg".to_string()));
    assert!(!g[0].contains(&"foto.jpg".to_string()));
    assert!(!g[0].contains(&"photo.png".to_string()));
    let g = groups(&run(&srcs, &sim(2)), &srcs);
    assert_eq!(g[0].len(), 6);
    assert!(g[0].contains(&"foto.jpg".to_string()));
    assert!(!g[0].contains(&"totally different.jpg".to_string()));
}

#[test]
fn levenshtein_and_cleanup() {
    let c = |s: &str| s.chars().collect::<Vec<_>>();
    assert!(within(&c("kitten"), &c("sitting"), 3));
    assert!(!within(&c("kitten"), &c("sitting"), 2));
    assert!(within(&c(""), &c("ab"), 2));
    assert!(!within(&c(""), &c("abc"), 2));
    assert!(within(&c("รายงาน"), &c("รายงาน1"), 1));
    assert_eq!(clean_stem("Photo (12).JPG", false), "photo");
    assert_eq!(clean_stem("Photo - Copy (2).jpg", false), "photo");
    assert_eq!(clean_stem("Copy of Photo.jpg", false), "photo");
    assert_eq!(clean_stem("Photo (a).jpg", false), "photo (a)");
    assert_eq!(clean_stem("Photo (1).jpg", true), "Photo");
    assert_eq!(clean_stem("รายงาน - สำเนา.docx", false), "รายงาน");
    assert_eq!(clean_stem("noext", false), "noext");
}

#[test]
fn keep_rules() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("old/f.bin"), &[9; 100]);
    write(&r.join("mid/deeper/folder/f.bin"), &[9; 100]);
    write(&r.join("new/f.bin"), &[9; 100]);
    set_mtime(&r.join("old/f.bin"), 1_000_000_000);
    set_mtime(&r.join("mid/deeper/folder/f.bin"), 1_500_000_000);
    set_mtime(&r.join("new/f.bin"), 1_900_000_000);
    let srcs = [source(r)];
    let mut res = run(&srcs, &DupCriteria::default());
    assert_eq!(res.groups.len(), 1);
    let keeper_path = |res: &DupResult| {
        let g = &res.groups[0];
        let f = &g.files[g.keeper];
        srcs[0].tree.path(f.r.id).to_string_lossy().to_string()
    };
    // default = oldest
    assert!(keeper_path(&res).contains("old"));
    res.apply_keep_rule(&KeepRule::Newest, &srcs);
    assert!(keeper_path(&res).contains("new"));
    res.apply_keep_rule(&KeepRule::Oldest, &srcs);
    assert!(keeper_path(&res).contains("old"));
    res.apply_keep_rule(&KeepRule::ShortestPath, &srcs);
    let k = keeper_path(&res);
    assert!(k.contains("old") || k.contains("new"));
    assert!(!k.contains("deeper"));
    // the keeper is never in the deletable set, and numbers follow it
    for rule in [KeepRule::Newest, KeepRule::Oldest, KeepRule::ShortestPath] {
        res.apply_keep_rule(&rule, &srcs);
        let g = &res.groups[0];
        assert_eq!(g.deletable().count(), 2);
        assert!(g.deletable().all(|f| *f != g.files[g.keeper]));
        assert_eq!(res.files_in_groups, 3);
    }
}

#[test]
fn cross_source_and_drive_order() {
    let d1 = tempfile::tempdir().unwrap();
    let d2 = tempfile::tempdir().unwrap();
    write(&d1.path().join("one/f.bin"), &[5; 300]);
    write(&d2.path().join("two/f.bin"), &[5; 300]);
    let srcs = [source(d1.path()), source(d2.path())];
    let mut res = run(&srcs, &DupCriteria::default());
    assert_eq!(res.groups.len(), 1);
    let srcs_of = |res: &DupResult| res.groups[0].files[res.groups[0].keeper].r.src;
    // both temp dirs are on the same drive letter: rank ties fall through to other tie-breakers
    res.apply_keep_rule(&KeepRule::DriveOrder(vec!['Z', 'C']), &srcs);
    assert!(srcs_of(&res) < 2);
    assert_eq!(res.groups[0].files.len(), 2);
}

#[test]
fn filter_and_scope_limit_candidates() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("a/x.jpg"), &[1; 50]);
    write(&r.join("b/x.jpg"), &[1; 50]);
    write(&r.join("a/y.txt"), &[2; 50]);
    write(&r.join("b/y.txt"), &[2; 50]);
    let srcs = [source(r)];
    let f = Filter {
        wildcards: "*.txt".into(),
        ..Default::default()
    };
    let res = run_with(&srcs, &f, &DupCriteria::default()).unwrap();
    assert_eq!(
        groups(&res, &srcs),
        vec![vec!["y.txt".to_string(), "y.txt".to_string()]]
    );
    // scope = one folder: nothing to pair with
    let a = srcs[0].tree.find(&r.join("a")).unwrap();
    let narrow = [DupSource {
        tree: srcs[0].tree.clone(),
        scope: a,
    }];
    assert!(run(&narrow, &DupCriteria::default()).groups.is_empty());
}

#[test]
fn no_criteria_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("a"), b"x");
    let srcs = [source(dir.path())];
    let none = DupCriteria {
        content: None,
        same_size: false,
        ..Default::default()
    };
    assert_eq!(
        run_with(&srcs, &Filter::default(), &none).unwrap_err(),
        DupError::NoCriteria
    );
}

#[test]
fn locked_file_is_counted_and_skipped() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("a.bin"), &[3; 200]);
    write(&r.join("b.bin"), &[3; 200]);
    write(&r.join("locked.bin"), &[3; 200]);
    let srcs = [source(r)];
    // exclusive handle: other opens fail with a sharing violation
    let _lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(r.join("locked.bin"))
        .unwrap();
    let res = run(&srcs, &DupCriteria::default());
    assert_eq!(
        groups(&res, &srcs),
        vec![vec!["a.bin".to_string(), "b.bin".to_string()]]
    );
    assert_eq!(res.unreadable, 1);
}

#[test]
fn cancel_returns_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..50 {
        write(&dir.path().join(format!("f{i}.bin")), &pattern(100_000, 1));
    }
    let srcs = [source(dir.path())];
    let cancel = AtomicBool::new(true);
    let r = find_duplicates(
        &srcs,
        &Filter::default(),
        &DupCriteria::default(),
        &DupOptions::default(),
        &cancel,
        &DupMeter::default(),
    );
    assert_eq!(r.unwrap_err(), DupError::Cancelled);
}

#[test]
fn background_handle_reports_progress_and_result() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("a.bin"), &pattern(70_000, 1));
    write(&dir.path().join("b.bin"), &pattern(70_000, 1));
    let h = start_find(
        vec![source(dir.path())],
        Filter::default(),
        DupCriteria::default(),
        DupOptions::default(),
    );
    let mut got_progress = false;
    loop {
        match h.events.recv_timeout(Duration::from_secs(10)).unwrap() {
            DupEvent::Progress(_) => got_progress = true,
            DupEvent::Done(r) => {
                assert_eq!(r.groups.len(), 1);
                break;
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(got_progress);
}

#[test]
fn byte_compare_splits_groups() {
    // The CRC32 verification step: files that "look" equal but differ must be separated.
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("a"), &pattern(1000, 1));
    write(&r.join("b"), &pattern(1000, 1));
    let mut c = pattern(1000, 1);
    c[500] ^= 1;
    write(&r.join("c"), &c);
    write(&r.join("d"), &c);
    write(&r.join("e"), &pattern(1000, 9));
    let paths: Vec<PathBuf> = ["a", "b", "c", "d", "e"]
        .iter()
        .map(|n| r.join(n))
        .collect();
    let unreadable = AtomicU64::new(0);
    let mut parts = verify_group(&[0, 1, 2, 3, 4], &|i| paths[i].clone(), &unreadable);
    parts.iter_mut().for_each(|p| p.sort());
    parts.sort();
    assert_eq!(parts, vec![vec![0, 1], vec![2, 3]]);
    assert!(files_equal(&paths[0], &paths[1]).unwrap());
    assert!(!files_equal(&paths[0], &paths[2]).unwrap());
}

#[test]
fn many_files_thousand_groups() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    // 60 groups of 3 identical files + 60 loners of the same sizes
    for g in 0..60usize {
        let data = pattern(1000 + g, g as u8);
        for k in 0..3 {
            write(&r.join(format!("g{g}/copy{k}.bin")), &data);
        }
        write(
            &r.join(format!("solo/s{g}.bin")),
            &pattern(1000 + g, (g as u8) ^ 0x55),
        );
    }
    let srcs = [source(r)];
    let res = run(&srcs, &DupCriteria::default());
    assert_eq!(res.groups.len(), 60);
    assert!(res.groups.iter().all(|g| g.files.len() == 3));
    assert_eq!(res.files_in_groups, 180);
}
