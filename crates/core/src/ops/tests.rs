use super::*;
use crate::scan::{scan_blocking, ScanOptions};
use std::process::Command;
use std::sync::Arc;

fn write(p: &Path, data: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

fn items(paths: &[&Path]) -> Vec<OpItem> {
    paths
        .iter()
        .map(|p| OpItem::from(p.to_path_buf()))
        .collect()
}

fn run(req: &OpRequest, log: &mut OpLog) -> OpReport {
    run_op(req, log, &AtomicBool::new(false), &mut |_, _| {}).unwrap()
}

fn new_log(dir: &Path) -> OpLog {
    OpLog::open(&dir.join("logs").join("op.csv")).unwrap()
}

/// Unique name so Recycle Bin lookups cannot match anything of the user's.
fn unique(prefix: &str) -> String {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("{prefix}_{}_{n}", std::process::id())
}

fn purge_from_bin(originals: &[PathBuf]) {
    if let Ok(list) = trash::os_limited::list() {
        let mine: Vec<_> = list
            .into_iter()
            .filter(|i| originals.contains(&i.original_path()))
            .collect();
        let _ = trash::os_limited::purge_all(mine);
    }
}

fn in_bin(p: &Path) -> bool {
    trash::os_limited::list()
        .map(|l| l.iter().any(|i| i.original_path() == p))
        .unwrap_or(false)
}

#[test]
fn recycle_goes_to_the_recycle_bin() {
    let dir = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let file = work
        .path()
        .join(format!("{}.txt", unique("golfdisk_recycle")));
    let folder = work.path().join(unique("golfdisk_recycle_dir"));
    write(&file, b"hello");
    write(&folder.join("inner/a.bin"), &[1; 3000]);
    let mut log = new_log(dir.path());
    let rep = run(&OpRequest::recycle(items(&[&file, &folder])), &mut log);
    assert_eq!(rep.ok_count(), 2, "{:?}", rep.outcomes);
    assert!(!file.exists() && !folder.exists());
    assert!(in_bin(&file), "file not found in the Recycle Bin");
    assert!(in_bin(&folder), "folder not found in the Recycle Bin");
    assert_eq!(rep.bytes_ok(), 5 + 3000);
    purge_from_bin(&[file, folder]);
}

#[test]
fn permanent_delete_needs_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("keep.txt");
    write(&f, b"x");
    let mut log = new_log(dir.path());
    let rep = run(&OpRequest::permanent_delete(items(&[&f]), false), &mut log);
    assert_eq!(rep.failed_count(), 1);
    assert!(f.exists(), "unconfirmed permanent delete must not delete");
    let rep = run(&OpRequest::permanent_delete(items(&[&f]), true), &mut log);
    assert_eq!(rep.ok_count(), 1);
    assert!(!f.exists());
}

#[test]
fn permanent_delete_removes_readonly_and_never_follows_junctions() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let outside = r.join("outside");
    write(&outside.join("precious.txt"), b"do not delete");
    let victim = r.join("victim");
    write(&victim.join("ro.txt"), b"read only");
    write(&victim.join("sub/deep.txt"), b"deep");
    let mut perm = fs::metadata(victim.join("ro.txt")).unwrap().permissions();
    perm.set_readonly(true);
    fs::set_permissions(victim.join("ro.txt"), perm).unwrap();
    let out = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(victim.join("link_to_outside"))
        .arg(&outside)
        .output()
        .unwrap();
    assert!(out.status.success());

    let mut log = new_log(r);
    let rep = run(
        &OpRequest::permanent_delete(items(&[&victim]), true),
        &mut log,
    );
    assert_eq!(rep.ok_count(), 1, "{:?}", rep.outcomes);
    assert!(!victim.exists());
    assert!(
        outside.join("precious.txt").exists(),
        "junction target content was deleted!"
    );
}

#[test]
fn locked_file_does_not_stop_the_batch() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let (a, b, c) = (r.join("a.txt"), r.join("b_locked.txt"), r.join("c.txt"));
    for p in [&a, &b, &c] {
        write(p, b"data");
    }
    let _lock = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&b)
        .unwrap();
    let mut log = new_log(r);
    let rep = run(
        &OpRequest::permanent_delete(items(&[&a, &b, &c]), true),
        &mut log,
    );
    assert_eq!(rep.outcomes.len(), 3);
    assert_eq!(rep.ok_count(), 2);
    assert_eq!(rep.failed_count(), 1);
    assert!(!a.exists() && !c.exists() && b.exists());
    assert!(matches!(&rep.outcomes[1].status, OpStatus::Failed(m) if m.contains("in use")));
}

#[test]
fn move_with_each_collision_policy() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let dest = r.join("dest");
    write(&dest.join("f.txt"), b"old");
    let mut log = new_log(r);

    // Skip
    let s1 = r.join("s1/f.txt");
    write(&s1, b"new1");
    let rep = run(
        &OpRequest::transfer(OpKind::Move, items(&[&s1]), dest.clone(), Collision::Skip),
        &mut log,
    );
    assert_eq!(rep.skipped_count(), 1);
    assert!(s1.exists());
    assert_eq!(fs::read(dest.join("f.txt")).unwrap(), b"old");

    // Rename
    let rep = run(
        &OpRequest::transfer(OpKind::Move, items(&[&s1]), dest.clone(), Collision::Rename),
        &mut log,
    );
    assert_eq!(rep.ok_count(), 1);
    assert!(!s1.exists());
    assert_eq!(fs::read(dest.join("f (2).txt")).unwrap(), b"new1");
    assert_eq!(
        rep.outcomes[0].dest.as_deref(),
        Some(dest.join("f (2).txt").as_path())
    );

    // Overwrite
    let s2 = r.join("s2/f.txt");
    write(&s2, b"new2");
    let rep = run(
        &OpRequest::transfer(
            OpKind::Move,
            items(&[&s2]),
            dest.clone(),
            Collision::Overwrite,
        ),
        &mut log,
    );
    assert_eq!(rep.ok_count(), 1);
    assert_eq!(fs::read(dest.join("f.txt")).unwrap(), b"new2");
}

#[test]
fn copy_folder_and_merge() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("src/proj/a.txt"), b"A");
    write(&r.join("src/proj/sub/b.txt"), b"B");
    let dest = r.join("dest");
    let mut log = new_log(r);
    let rep = run(
        &OpRequest::transfer(
            OpKind::Copy,
            items(&[&r.join("src/proj")]),
            dest.clone(),
            Collision::Skip,
        ),
        &mut log,
    );
    assert_eq!(rep.ok_count(), 1);
    assert_eq!(fs::read(dest.join("proj/sub/b.txt")).unwrap(), b"B");
    assert!(
        r.join("src/proj/a.txt").exists(),
        "copy must keep the original"
    );

    // second copy with Overwrite merges into the existing folder
    write(&r.join("src/proj/c.txt"), b"C");
    write(&r.join("src/proj/a.txt"), b"A2");
    let rep = run(
        &OpRequest::transfer(
            OpKind::Copy,
            items(&[&r.join("src/proj")]),
            dest.clone(),
            Collision::Overwrite,
        ),
        &mut log,
    );
    assert_eq!(rep.ok_count(), 1);
    assert_eq!(fs::read(dest.join("proj/a.txt")).unwrap(), b"A2");
    assert_eq!(fs::read(dest.join("proj/c.txt")).unwrap(), b"C");

    // Rename: whole folder gets a new name
    let rep = run(
        &OpRequest::transfer(
            OpKind::Copy,
            items(&[&r.join("src/proj")]),
            dest.clone(),
            Collision::Rename,
        ),
        &mut log,
    );
    assert_eq!(rep.ok_count(), 1);
    assert!(dest.join("proj (2)/sub/b.txt").exists());
}

#[test]
fn copy_next_to_itself_needs_rename_and_folder_into_itself_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let f = r.join("one.txt");
    write(&f, b"1");
    let mut log = new_log(r);
    let rep = run(
        &OpRequest::transfer(
            OpKind::Copy,
            items(&[&f]),
            r.to_path_buf(),
            Collision::Overwrite,
        ),
        &mut log,
    );
    assert_eq!(rep.skipped_count(), 1);
    assert_eq!(fs::read(&f).unwrap(), b"1");
    let rep = run(
        &OpRequest::transfer(
            OpKind::Copy,
            items(&[&f]),
            r.to_path_buf(),
            Collision::Rename,
        ),
        &mut log,
    );
    assert_eq!(rep.ok_count(), 1);
    assert!(r.join("one (2).txt").exists());

    let folder = r.join("folder");
    write(&folder.join("x.txt"), b"x");
    let rep = run(
        &OpRequest::transfer(
            OpKind::Move,
            items(&[&folder]),
            folder.join("inner"),
            Collision::Rename,
        ),
        &mut log,
    );
    assert_eq!(rep.failed_count(), 1);
    assert!(folder.join("x.txt").exists());
}

#[test]
fn protected_paths_are_refused() {
    assert!(refuse(Path::new("C:\\")).is_some());
    assert!(refuse(Path::new("D:")).is_some());
    assert!(refuse(Path::new("relative\\path")).is_some());
    let win = std::env::var("SystemRoot").unwrap();
    assert!(refuse(Path::new(&win)).is_some());
    assert!(refuse(Path::new(&format!("{win}\\"))).is_some());
    assert!(refuse(Path::new(&std::env::var("USERPROFILE").unwrap())).is_some());
    // contents of those places are not blocked by this rule
    assert!(refuse(Path::new(&format!("{win}\\Temp\\x.txt"))).is_none());
    assert!(refuse(Path::new("D:\\Photo-IT\\a.jpg")).is_none());

    // through run_op as well (Recycle cannot hurt even if the rule were missing)
    let dir = tempfile::tempdir().unwrap();
    let mut log = new_log(dir.path());
    let rep = run(&OpRequest::recycle(items(&[Path::new("C:\\")])), &mut log);
    assert_eq!(rep.failed_count(), 1);
}

#[test]
fn log_is_csv_with_bom_one_row_per_item_and_appends() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let thai = r.join("รายงาน ประจำปี, ฉบับร่าง (ไทย).txt");
    let plain = r.join("plain.txt");
    write(&thai, b"12345");
    write(&plain, b"123");
    let logfile = r.join("logs").join("op.csv");
    let mut log = OpLog::open(&logfile).unwrap();
    let rep = run(
        &OpRequest::permanent_delete(items(&[&thai, &plain, &r.join("missing.txt")]), true),
        &mut log,
    );
    assert_eq!((rep.ok_count(), rep.failed_count()), (2, 1));
    drop(log);

    // a second run appends, with no second header
    let mut log = OpLog::open(&logfile).unwrap();
    write(&r.join("again.txt"), b"z");
    run(
        &OpRequest::permanent_delete(items(&[&r.join("again.txt")]), true),
        &mut log,
    );
    drop(log);

    let bytes = fs::read(&logfile).unwrap();
    assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
    let mut rd = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_reader(&bytes[3..]);
    let headers: Vec<String> = rd.headers().unwrap().iter().map(String::from).collect();
    assert_eq!(headers.len(), 7);
    assert_eq!(headers[1], "การกระทำ");
    let rows: Vec<csv::StringRecord> = rd.records().map(|x| x.unwrap()).collect();
    assert_eq!(rows.len(), 4);
    assert_eq!(&rows[0][1], "DELETE");
    assert_eq!(Path::new(&rows[0][2]), thai.as_path());
    assert_eq!(&rows[0][4], "5");
    assert_eq!(&rows[0][5], "OK");
    assert_eq!(&rows[1][5], "OK");
    assert_eq!(&rows[2][5], "FAILED");
    assert_eq!(&rows[2][6], "not found");
    assert_eq!(&rows[3][5], "OK");
    // timestamp looks like 2026-12-11 10:20:30
    assert_eq!(rows[0][0].len(), 19);
}

#[test]
fn log_open_failure_means_nothing_is_touched() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("iamafile");
    write(&blocker, b"x");
    assert!(OpLog::open(&blocker.join("sub").join("op.csv")).is_err());
}

#[test]
fn cancel_and_missing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("f.txt");
    write(&f, b"1");
    let mut log = new_log(dir.path());
    let rep = run_op(
        &OpRequest::permanent_delete(items(&[&f]), true),
        &mut log,
        &AtomicBool::new(true),
        &mut |_, _| {},
    )
    .unwrap();
    assert!(rep.stopped_early && rep.outcomes.is_empty());
    assert!(f.exists());

    let mut req = OpRequest::recycle(items(&[&f]));
    req.kind = OpKind::Copy;
    let err = run_op(&req, &mut log, &AtomicBool::new(false), &mut |_, _| {}).unwrap_err();
    assert!(matches!(err, OpError::MissingDestination));
}

#[test]
fn progress_is_reported_per_item() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for i in 0..4 {
        let p = dir.path().join(format!("f{i}"));
        write(&p, b"x");
        paths.push(p);
    }
    let mut log = new_log(dir.path());
    let mut seen = Vec::new();
    let req = OpRequest::permanent_delete(paths.into_iter().map(OpItem::from).collect(), true);
    run_op(&req, &mut log, &AtomicBool::new(false), &mut |d, t| {
        seen.push((d, t))
    })
    .unwrap();
    assert_eq!(seen, [(1, 4), (2, 4), (3, 4), (4, 4)]);
}

#[test]
fn tree_is_updated_without_rescan() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("a/x.bin"), &[0; 1000]);
    write(&r.join("a/y.bin"), &[0; 500]);
    write(&r.join("z.bin"), &[0; 100]);
    let mut tree = scan_blocking(
        r,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    assert_eq!(tree.root().size, 1600);
    let logdir = tempfile::tempdir().unwrap();
    let mut log = new_log(logdir.path());
    let rep = run(
        &OpRequest::permanent_delete(items(&[&r.join("a/x.bin"), &r.join("z.bin")]), true),
        &mut log,
    );
    assert_eq!(rep.apply_to_tree(&mut tree), 2);
    assert_eq!(tree.root().size, 500);
    assert_eq!(tree.root().files, 1);
    let a = tree.find(&r.join("a")).unwrap();
    assert_eq!(tree.node(a).size, 500);
    // what the tree says now equals a fresh scan
    let fresh = scan_blocking(
        r,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    assert_eq!(fresh.root().size, tree.root().size);
    assert_eq!(fresh.root().allocated, tree.root().allocated);
    assert_eq!(fresh.root().files, tree.root().files);
}

#[test]
#[ignore = "creates and removes a temp folder at the root of a second local drive: run by hand"]
fn move_across_volumes_copies_then_removes() {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir
        .path()
        .to_string_lossy()
        .chars()
        .next()
        .unwrap()
        .to_ascii_uppercase();
    let other = ['D', 'E', 'F', 'G', 'H']
        .into_iter()
        .filter(|&c| c != sys)
        .map(|c| PathBuf::from(format!("{c}:\\")))
        .find(|p| {
            crate::drives::drive_info(p.to_string_lossy().chars().next().unwrap()).kind
                == crate::drives::DriveKind::Fixed
        });
    let Some(root) = other else { return };
    let Ok(target) = tempfile::Builder::new()
        .prefix("golfdisk_xvol_")
        .tempdir_in(&root)
    else {
        return;
    };
    let src = dir.path().join("moveme");
    write(&src.join("a.txt"), b"AAA");
    write(&src.join("s/b.txt"), b"BBB");
    let mut log = new_log(dir.path());
    let rep = run(
        &OpRequest::transfer(
            OpKind::Move,
            items(&[&src]),
            target.path().to_path_buf(),
            Collision::Skip,
        ),
        &mut log,
    );
    assert_eq!(rep.ok_count(), 1, "{:?}", rep.outcomes);
    assert!(!src.exists());
    assert_eq!(
        fs::read(target.path().join("moveme/s/b.txt")).unwrap(),
        b"BBB"
    );
}

#[test]
fn inside_check_handles_slashes_case_and_unc() {
    assert!(is_inside(Path::new("D:/A/F/child"), Path::new(r"D:\a\f")));
    assert!(is_inside(Path::new(r"D:\a\f"), Path::new("D:/a/f/")));
    assert!(!is_inside(Path::new(r"D:\a\fx"), Path::new(r"D:\a\f")));
    assert!(is_inside(
        Path::new(r"\\srv.invalid\share\a\sub"),
        Path::new(r"\\SRV.invalid\Share\a")
    ));
    assert!(is_inside(
        Path::new(r"\\?\UNC\srv.invalid\share\a\sub"),
        Path::new(r"\\srv.invalid\share\a")
    ));
    assert!(!is_inside(
        Path::new(r"\\srv.invalid\share\b"),
        Path::new(r"\\srv.invalid\share\a")
    ));
}
