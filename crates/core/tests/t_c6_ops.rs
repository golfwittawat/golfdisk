//! T-Q2 for T-C6 (file operations). EVERYTHING happens inside temp dirs this test creates.
//! Items that must be refused are exercised with harmless stand-ins (env var pointing at a temp dir)
//! so a bug in the guard can never touch a real system folder.
#![cfg(windows)]

mod common;
use common::*;
use golfdisk_core::ops::{run_op, Collision, OpError, OpItem, OpKind, OpLog, OpRequest, OpStatus};
use golfdisk_core::scan::{scan_blocking, ScanOptions};
use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn item(p: &Path) -> OpItem {
    OpItem {
        path: p.to_path_buf(),
        size: None,
    }
}

fn run(req: &OpRequest, log_path: &Path) -> golfdisk_core::ops::OpReport {
    let mut log = OpLog::open(log_path).expect("open log");
    run_op(req, &mut log, &AtomicBool::new(false), &mut |_, _| {}).expect("run_op")
}

fn read_log(p: &Path) -> Vec<Vec<String>> {
    let raw = fs::read(p).unwrap();
    assert_eq!(
        &raw[..3],
        &[0xEF, 0xBB, 0xBF],
        "log must start with a UTF-8 BOM"
    );
    let mut r = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(&raw[3..]);
    r.records()
        .map(|rec| rec.unwrap().iter().map(String::from).collect())
        .collect()
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    fs::read(a).unwrap() == fs::read(b).unwrap()
}

#[test]
fn permanent_delete_needs_confirmation_and_logs_every_item() {
    let root = TempRoot::new("ops-del");
    let f1 = root.join("a.txt");
    let f2 = root.join("ไทย, a;b.txt"); // comma + quote + Thai in the name -> CSV escaping
    write_file(&f1, &bytes(1, 100));
    write_file(&f2, &bytes(2, 200));
    let log = root.join("logs/op.csv");

    // not confirmed: nothing is deleted, every item is Failed and logged
    let rep = run(
        &OpRequest::permanent_delete(vec![item(&f1), item(&f2)], false),
        &log,
    );
    assert_eq!(rep.failed_count(), 2);
    assert!(
        f1.exists() && f2.exists(),
        "unconfirmed permanent delete must not delete"
    );

    // confirmed
    let rep = run(
        &OpRequest::permanent_delete(vec![item(&f1), item(&f2)], true),
        &log,
    );
    assert_eq!((rep.ok_count(), rep.failed_count()), (2, 0));
    assert!(!f1.exists() && !f2.exists());
    assert_eq!(rep.bytes_ok(), 300);

    // log: header + 4 rows, columns intact, exact path round-trips through CSV
    let rows = read_log(&log);
    assert_eq!(rows.len(), 1 + 4);
    assert!(rows.iter().all(|r| r.len() == 7), "7 columns per row");
    let last = &rows[4];
    assert_eq!(last[1], "DELETE");
    assert_eq!(last[2], f2.to_string_lossy());
    assert_eq!(last[4], "200");
    assert_eq!(last[5], "OK");
    assert_eq!(rows[1][5], "FAILED");
    // time column looks like YYYY-MM-DD HH:MM:SS
    let t = &rows[1][0];
    assert_eq!(t.len(), 19, "{t}");
    assert!(t.as_bytes()[4] == b'-' && t.as_bytes()[10] == b' ' && t.as_bytes()[13] == b':');
}

#[test]
fn log_appends_across_runs_with_a_single_header() {
    let root = TempRoot::new("ops-logappend");
    let log = root.join("op.csv");
    for i in 0..3 {
        let f = root.join(format!("f{i}.txt"));
        write_file(&f, b"x");
        run(&OpRequest::permanent_delete(vec![item(&f)], true), &log);
    }
    let rows = read_log(&log);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows.iter().filter(|r| r[1] == "DELETE").count(), 3);
    // opening an existing log must not write a second BOM
    let raw = fs::read(&log).unwrap();
    let boms = raw.windows(3).filter(|w| *w == [0xEF, 0xBB, 0xBF]).count();
    assert_eq!(boms, 1);
}

#[test]
fn one_failure_never_stops_the_batch() {
    let root = TempRoot::new("ops-batch");
    let ok1 = root.join("ok1.txt");
    let locked = root.join("locked.txt");
    let ok2 = root.join("ok2.txt");
    let missing = root.join("missing.txt");
    for f in [&ok1, &locked, &ok2] {
        write_file(f, b"data");
    }
    // exclusive handle -> sharing violation on delete
    let _hold = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&locked)
        .unwrap();
    let log = root.join("op.csv");
    let rep = run(
        &OpRequest::permanent_delete(
            vec![item(&ok1), item(&locked), item(&missing), item(&ok2)],
            true,
        ),
        &log,
    );
    assert_eq!(rep.outcomes.len(), 4, "every item reported");
    assert_eq!((rep.ok_count(), rep.failed_count()), (2, 2));
    assert!(
        !ok1.exists() && !ok2.exists(),
        "items after the failure were still processed"
    );
    assert!(locked.exists());
    assert!(
        matches!(&rep.outcomes[2].status, OpStatus::Failed(m) if m.contains("not found")),
        "{:?}",
        rep.outcomes[2].status
    );
    assert!(!rep.stopped_early);
    assert_eq!(read_log(&log).len(), 1 + 4, "failed items are logged too");
}

#[test]
fn cancel_before_start_touches_nothing() {
    let root = TempRoot::new("ops-cancel");
    let f = root.join("a.txt");
    write_file(&f, b"x");
    let mut log = OpLog::open(&root.join("op.csv")).unwrap();
    let rep = run_op(
        &OpRequest::permanent_delete(vec![item(&f)], true),
        &mut log,
        &AtomicBool::new(true),
        &mut |_, _| {},
    )
    .unwrap();
    assert!(rep.stopped_early && rep.outcomes.is_empty());
    assert!(f.exists());
}

#[test]
fn progress_counts_up_to_total() {
    let root = TempRoot::new("ops-progress");
    let files: Vec<PathBuf> = (0..5).map(|i| root.join(format!("f{i}"))).collect();
    for f in &files {
        write_file(f, b"x");
    }
    let mut log = OpLog::open(&root.join("op.csv")).unwrap();
    let mut seen = vec![];
    run_op(
        &OpRequest::permanent_delete(files.iter().map(|p| item(p)).collect(), true),
        &mut log,
        &AtomicBool::new(false),
        &mut |d, t| seen.push((d, t)),
    )
    .unwrap();
    assert_eq!(seen, vec![(1, 5), (2, 5), (3, 5), (4, 5), (5, 5)]);
}

#[test]
fn protected_paths_are_refused() {
    let root = TempRoot::new("ops-protect");
    let log = root.join("op.csv");

    // relative path
    let rep = run(
        &OpRequest::permanent_delete(vec![item(Path::new("relative\\x.txt"))], true),
        &log,
    );
    assert_eq!(rep.failed_count(), 1);

    // drive roots (Recycle only: nothing could be removed even if the guard failed)
    let rep = run(
        &OpRequest::recycle(vec![item(Path::new("C:\\")), item(Path::new("C:"))]),
        &log,
    );
    assert_eq!(rep.failed_count(), 2, "{:?}", rep.outcomes);
    assert!(Path::new("C:\\Windows").exists());

    // "system folder" guard, exercised on a stand-in: point ProgramData at a temp folder
    let guarded = root.join("pretend-system");
    write_file(&guarded.join("keep.txt"), b"keep");
    let old = std::env::var_os("ProgramData");
    std::env::set_var("ProgramData", &guarded);
    let rep = run(
        &OpRequest::permanent_delete(vec![item(&guarded)], true),
        &log,
    );
    match old {
        Some(v) => std::env::set_var("ProgramData", v),
        None => std::env::remove_var("ProgramData"),
    }
    assert_eq!(rep.failed_count(), 1);
    assert!(
        guarded.join("keep.txt").exists(),
        "protected folder must be untouched"
    );
    assert!(matches!(&rep.outcomes[0].status, OpStatus::Failed(m) if m.contains("protected")));
}

#[test]
fn deleting_a_folder_never_follows_a_junction_out() {
    let outside = TempRoot::new("ops-jout");
    write_file(&outside.join("precious/keep.bin"), &bytes(9, 4000));
    let root = TempRoot::new("ops-jin");
    write_file(&root.join("victim/own.txt"), b"mine");
    assert!(make_junction(
        &root.join("victim/link"),
        &outside.join("precious")
    ));
    let rep = run(
        &OpRequest::permanent_delete(vec![item(&root.join("victim"))], true),
        &root.join("op.csv"),
    );
    assert_eq!(rep.ok_count(), 1, "{:?}", rep.outcomes);
    assert!(!root.join("victim").exists());
    assert!(
        outside.join("precious/keep.bin").exists(),
        "junction target must survive"
    );
    assert_eq!(
        fs::read(outside.join("precious/keep.bin")).unwrap(),
        bytes(9, 4000)
    );
}

#[test]
fn read_only_files_and_nested_folders_are_deleted() {
    let root = TempRoot::new("ops-ro");
    let f = root.join("tree/a/b/ro.txt");
    write_file(&f, b"x");
    write_file(&root.join("tree/a/c.txt"), b"y");
    let mut perm = fs::metadata(&f).unwrap().permissions();
    perm.set_readonly(true);
    fs::set_permissions(&f, perm).unwrap();
    let rep = run(
        &OpRequest::permanent_delete(vec![item(&root.join("tree"))], true),
        &root.join("op.csv"),
    );
    assert_eq!(rep.ok_count(), 1, "{:?}", rep.outcomes);
    assert!(!root.join("tree").exists());
}

#[test]
fn long_path_and_unicode_files_can_be_copied_and_deleted() {
    let root = TempRoot::new("ops-long");
    let m = build_small(&root);
    let lp = m.long_path_file.clone().unwrap();
    let dest = TempRoot::new("ops-long-dest");
    let rep = run(
        &OpRequest::transfer(
            OpKind::Copy,
            vec![
                item(&lp),
                item(&m.unicode_files[0]),
                item(&m.unicode_files[1]),
            ],
            dest.path.clone(),
            Collision::Skip,
        ),
        &dest.join("op.csv"),
    );
    assert_eq!(
        (rep.ok_count(), rep.failed_count()),
        (3, 0),
        "{:?}",
        rep.outcomes
    );
    assert!(same_bytes(&lp, &dest.join("deep.txt")));
    assert!(same_bytes(&m.unicode_files[0], &dest.join("รายงาน.txt")));
    let rep = run(
        &OpRequest::permanent_delete(vec![item(&lp)], true),
        &dest.join("op.csv"),
    );
    assert_eq!(rep.ok_count(), 1, "{:?}", rep.outcomes);
    assert!(!verbatim(&lp).exists());
}

#[test]
fn copy_collision_policies() {
    let root = TempRoot::new("ops-copy");
    let src = root.join("src/f.txt");
    write_file(&src, b"NEW");
    let dest = root.join("dest");
    write_file(&dest.join("f.txt"), b"OLD");
    let log = root.join("op.csv");

    // Skip keeps the old file
    let rep = run(
        &OpRequest::transfer(
            OpKind::Copy,
            vec![item(&src)],
            dest.clone(),
            Collision::Skip,
        ),
        &log,
    );
    assert_eq!(rep.skipped_count(), 1);
    assert_eq!(fs::read(dest.join("f.txt")).unwrap(), b"OLD");

    // Rename -> "f (2).txt", then "f (3).txt"
    for n in [2, 3] {
        let rep = run(
            &OpRequest::transfer(
                OpKind::Copy,
                vec![item(&src)],
                dest.clone(),
                Collision::Rename,
            ),
            &log,
        );
        assert_eq!(rep.ok_count(), 1);
        assert_eq!(fs::read(dest.join(format!("f ({n}).txt"))).unwrap(), b"NEW");
    }
    assert_eq!(fs::read(dest.join("f.txt")).unwrap(), b"OLD");

    // Overwrite replaces, including a read-only destination
    let mut p = fs::metadata(dest.join("f.txt")).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(dest.join("f.txt"), p).unwrap();
    let rep = run(
        &OpRequest::transfer(
            OpKind::Copy,
            vec![item(&src)],
            dest.clone(),
            Collision::Overwrite,
        ),
        &log,
    );
    assert_eq!(rep.ok_count(), 1, "{:?}", rep.outcomes);
    assert_eq!(fs::read(dest.join("f.txt")).unwrap(), b"NEW");
    assert!(src.exists(), "copy never removes the source");
}

#[test]
fn copy_and_move_whole_folders() {
    let root = TempRoot::new("ops-folders");
    for (rel, seed, len) in [
        ("proj/a.bin", 1, 5000),
        ("proj/sub/b.bin", 2, 70_000),
        ("proj/sub/deep/c.txt", 3, 10),
        ("proj/empty/.keep", 4, 0),
    ] {
        write_file(&root.join(rel), &bytes(seed, len));
    }
    fs::create_dir_all(root.join("proj/emptydir")).unwrap();
    let before = independent_tally(&root.join("proj"));
    let dest = root.join("dest");
    let log = root.join("op.csv");

    let rep = run(
        &OpRequest::transfer(
            OpKind::Copy,
            vec![item(&root.join("proj"))],
            dest.clone(),
            Collision::Skip,
        ),
        &log,
    );
    assert_eq!(rep.ok_count(), 1, "{:?}", rep.outcomes);
    assert_eq!(
        independent_tally(&dest.join("proj")),
        before,
        "copy is complete"
    );
    assert!(same_bytes(
        &root.join("proj/sub/b.bin"),
        &dest.join("proj/sub/b.bin")
    ));
    assert!(
        dest.join("proj/emptydir").is_dir(),
        "empty folders are copied too"
    );

    let rep = run(
        &OpRequest::transfer(
            OpKind::Move,
            vec![item(&root.join("proj"))],
            root.join("moved"),
            Collision::Skip,
        ),
        &log,
    );
    assert_eq!(rep.ok_count(), 1, "{:?}", rep.outcomes);
    assert!(!root.join("proj").exists(), "source gone after move");
    assert_eq!(
        independent_tally(&root.join("moved/proj")),
        before,
        "move is complete"
    );
    assert_eq!(
        rep.outcomes[0].dest.as_deref(),
        Some(root.join("moved/proj").as_path())
    );
}

#[test]
fn move_onto_existing_folder_merges_with_overwrite() {
    let root = TempRoot::new("ops-merge");
    write_file(&root.join("src/d/new.txt"), b"new");
    write_file(&root.join("src/d/both.txt"), b"FROM-SRC");
    write_file(&root.join("dest/d/old.txt"), b"old");
    write_file(&root.join("dest/d/both.txt"), b"FROM-DEST");
    let rep = run(
        &OpRequest::transfer(
            OpKind::Move,
            vec![item(&root.join("src/d"))],
            root.join("dest"),
            Collision::Overwrite,
        ),
        &root.join("op.csv"),
    );
    assert_eq!(rep.ok_count(), 1, "{:?}", rep.outcomes);
    assert_eq!(fs::read(root.join("dest/d/new.txt")).unwrap(), b"new");
    assert_eq!(fs::read(root.join("dest/d/old.txt")).unwrap(), b"old");
    assert_eq!(fs::read(root.join("dest/d/both.txt")).unwrap(), b"FROM-SRC");
    assert!(!root.join("src/d").exists());
}

/// Forward-slash destination ("D:/a/f/child"): the self-nesting check must still catch it (was a stack overflow).
#[test]
fn folder_into_itself_with_forward_slashes_is_rejected() {
    let root = TempRoot::new("ops-bad-slash");
    write_file(&root.join("f/inner.txt"), b"x");
    let dest = PathBuf::from(format!(
        "{}/f/child",
        root.path.to_string_lossy().replace('\\', "/")
    ));
    let rep = run(
        &OpRequest::transfer(
            OpKind::Move,
            vec![item(&root.join("f"))],
            dest,
            Collision::Rename,
        ),
        &root.join("op.csv"),
    );
    assert_eq!(rep.failed_count(), 1);
    assert!(root.join("f/inner.txt").exists());
}

#[test]
fn bad_moves_are_rejected_without_data_loss() {
    let root = TempRoot::new("ops-bad");
    write_file(&root.join("f/inner.txt"), b"x");
    write_file(&root.join("a.txt"), b"x");
    let log = root.join("op.csv");

    // a folder into itself / into its own child
    let rep = run(
        &OpRequest::transfer(
            OpKind::Move,
            vec![item(&root.join("f"))],
            root.path.join("f").join("child"),
            Collision::Rename,
        ),
        &log,
    );
    assert_eq!(rep.failed_count(), 1);
    assert!(root.join("f/inner.txt").exists());

    // same folder: skipped, file stays
    let rep = run(
        &OpRequest::transfer(
            OpKind::Move,
            vec![item(&root.join("a.txt"))],
            root.path.clone(),
            Collision::Overwrite,
        ),
        &log,
    );
    assert_eq!(rep.skipped_count(), 1);
    assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"x");

    // missing destination folder argument
    let mut log2 = OpLog::open(&root.join("op2.csv")).unwrap();
    let req = OpRequest {
        kind: OpKind::Copy,
        items: vec![item(&root.join("a.txt"))],
        dest_dir: None,
        collision: Collision::Skip,
        permanent_confirmed: false,
    };
    assert!(matches!(
        run_op(&req, &mut log2, &AtomicBool::new(false), &mut |_, _| {}),
        Err(OpError::MissingDestination)
    ));
}

#[test]
fn unusable_log_means_nothing_is_touched() {
    let root = TempRoot::new("ops-nolog");
    write_file(&root.join("blocker"), b"x");
    // a file where the log's folder should be
    assert!(OpLog::open(&root.join("blocker/op.csv")).is_err());
}

#[test]
fn apply_to_tree_updates_numbers_without_rescan() {
    let logs = TempRoot::new("ops-tree-log");
    let root = TempRoot::new("ops-tree");
    write_file(&root.join("keep/a.bin"), &bytes(1, 1000));
    write_file(&root.join("gone/b.bin"), &bytes(2, 2000));
    write_file(&root.join("gone/c.bin"), &bytes(3, 500));
    let mut t = scan_blocking(
        &root.path,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    assert_eq!((t.root().files, t.root().size), (3, 3500));

    // copy changes nothing in the tree
    let rep = run(
        &OpRequest::transfer(
            OpKind::Copy,
            vec![item(&root.join("keep/a.bin"))],
            root.join("elsewhere"),
            Collision::Skip,
        ),
        &logs.join("op.csv"),
    );
    assert_eq!(rep.apply_to_tree(&mut t), 0);
    assert_eq!(t.root().size, 3500);

    // delete a folder: counts and sizes drop up the whole chain
    let rep = run(
        &OpRequest::permanent_delete(vec![item(&root.join("gone"))], true),
        &logs.join("op.csv"),
    );
    assert_eq!(rep.apply_to_tree(&mut t), 1);
    assert_eq!((t.root().files, t.root().size), (1, 1000));
    // the tree now equals a fresh scan
    let fresh = scan_blocking(
        &root.path,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    // the copy made above added a file, so compare the part that must still match
    assert_eq!(fresh.root().files, 2);
    assert_eq!(fresh.root().size, 2000);
    assert_eq!((t.root().files, t.root().size), (1, 1000));
    let kept = t
        .find(&root.join("keep/a.bin"))
        .expect("kept file still in tree");
    assert_eq!(t.node(kept).size, 1000);
}

/// Recycle Bin: the file must really be in the bin afterwards (checked on disk via $I/$R pairs), then cleaned up.
#[test]
fn recycle_puts_the_file_into_the_recycle_bin() {
    let root = TempRoot::new("ops-recycle");
    let marker = format!("qa-recycle-marker-{}", std::process::id());
    let f = root.join(format!("{marker}.txt"));
    write_file(&f, &bytes(7, 321));
    let rep = run(&OpRequest::recycle(vec![item(&f)]), &root.join("op.csv"));
    assert_eq!(rep.ok_count(), 1, "{:?}", rep.outcomes);
    assert!(!f.exists(), "file left its folder");
    let rows = read_log(&root.join("op.csv"));
    assert_eq!(rows[1][1], "RECYCLE");

    let drive = f.to_string_lossy().chars().next().unwrap();
    let script = format!(
        r#"$sid=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$d="{drive}:\`$Recycle.Bin\$sid"
$found=0
Get-ChildItem -LiteralPath $d -Force -Filter '$I*' -ErrorAction SilentlyContinue | ForEach-Object {{
  $t=[Text.Encoding]::Unicode.GetString([IO.File]::ReadAllBytes($_.FullName))
  if ($t -like '*{marker}*') {{
    $r=Join-Path $d ('$R'+$_.Name.Substring(2))
    if (Test-Path -LiteralPath $r) {{ $found++ ; Remove-Item -LiteralPath $r -Force -Recurse }}
    Remove-Item -LiteralPath $_.FullName -Force
  }}
}}
"FOUND=$found""#
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("FOUND=1"),
        "file not found in Recycle Bin: {text} / {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
