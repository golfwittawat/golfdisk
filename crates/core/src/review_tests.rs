//! Reproductions for the five findings of the code review (see Tasks.md / lead message).

use crate::dupes::*;
use crate::filter::{aggregate, search, Filter};
use crate::scan::{scan_blocking, ScanOptions, ScanTree};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;
use std::time::Duration;

fn write(p: &Path, data: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

fn scan(root: &Path, opts: ScanOptions) -> ScanTree {
    scan_blocking(root, &opts, &Arc::new(AtomicBool::new(false)))
        .unwrap()
        .unwrap()
}

fn junction(link: &Path, target: &Path) {
    let o = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(o.status.success(), "mklink failed");
}

fn rm_junction(link: &Path) {
    let _ = Command::new("cmd").args(["/c", "rmdir"]).arg(link).status();
}

fn run_dups(trees: &[Arc<ScanTree>], c: &DupCriteria) -> DupResult {
    let srcs: Vec<DupSource> = trees
        .iter()
        .map(|t| DupSource {
            tree: t.clone(),
            scope: 0,
        })
        .collect();
    find_duplicates(
        &srcs,
        &Filter::default(),
        c,
        &DupOptions::default(),
        &AtomicBool::new(false),
        &DupMeter::default(),
    )
    .unwrap()
}

// ---------------------------------------------------------------- 1

#[test]
fn finding1_removed_folder_leaves_no_ghost_files() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("gone/a.txt"), b"1111");
    write(&r.join("gone/deep/b.txt"), b"22222");
    write(&r.join("stay/c.txt"), b"333");
    let mut t = scan(r, ScanOptions::default());
    let gone = t.find(&r.join("gone")).unwrap();
    assert!(t.subtract(gone));

    let hits = search(&t, 0, &Filter::default());
    let names: Vec<String> = hits.iter().map(|&i| t.node(i).name.to_string()).collect();
    assert_eq!(names, ["c.txt"], "files of the removed folder are ghosts");
    let agg = aggregate(&t, &Filter::default());
    assert_eq!(agg[0].files, 1);
    assert_eq!(agg[0].size, 3);
    // the scoped search (slow path) agrees
    let f = Filter {
        include_hidden: false,
        ..Default::default()
    };
    assert_eq!(search(&t, 0, &f).len(), 1);
    // stats and duplicates read through search, so they are clean too
    let s = crate::stats::analyze(&t, 0, &Filter::default(), 5);
    assert_eq!(s.files, 1);
}

#[test]
fn finding1_ghost_copy_cannot_become_the_keeper() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("deleted/same.bin"), &[7; 500]);
    write(&r.join("real/same.bin"), &[7; 500]);
    let mut t = scan(r, ScanOptions::default());
    let d = t.find(&r.join("deleted")).unwrap();
    t.subtract(d);
    let res = run_dups(&[Arc::new(t)], &DupCriteria::default());
    assert!(
        res.groups.is_empty(),
        "a deleted copy still counts as a duplicate"
    );
}

// ---------------------------------------------------------------- 2

#[test]
fn finding2_same_file_through_a_junction_is_not_a_duplicate() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("real/only_copy.bin"), &[9; 4000]);
    junction(&r.join("link"), &r.join("real"));
    let t = scan(
        r,
        ScanOptions {
            follow_junctions: true,
            ..Default::default()
        },
    );
    assert_eq!(t.root().files, 2, "the file is seen through both paths");
    for kind in [HashKind::Blake3, HashKind::Crc32] {
        let res = run_dups(
            &[Arc::new(t.clone())],
            &DupCriteria {
                content: Some(kind),
                ..Default::default()
            },
        );
        assert!(
            res.groups.is_empty(),
            "{kind:?}: one physical file reported as duplicate of itself"
        );
    }
    // size-only criteria must not group them either
    let res = run_dups(
        &[Arc::new(t)],
        &DupCriteria {
            content: None,
            ..Default::default()
        },
    );
    assert!(res.groups.is_empty());
    rm_junction(&r.join("link"));
}

#[test]
fn finding2_hard_links_are_one_file_but_real_copies_still_group() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    write(&r.join("a/orig.bin"), &[5; 1000]);
    fs::hard_link(r.join("a/orig.bin"), r.join("a/hardlink.bin")).unwrap();
    write(&r.join("b/copy.bin"), &[5; 1000]);
    let t = Arc::new(scan(r, ScanOptions::default()));
    let res = run_dups(std::slice::from_ref(&t), &DupCriteria::default());
    assert_eq!(res.groups.len(), 1);
    // orig + hardlink collapse into one entry, so the group is {one of them, copy}
    assert_eq!(res.groups[0].files.len(), 2);
}

// ---------------------------------------------------------------- 3

#[test]
fn finding3_followed_junction_loop_terminates() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    write(&root.join("a/f.bin"), &[1; 100]);
    junction(&root.join("a").join("loop"), &root);
    junction(&root.join("a").join("up2"), root.parent().unwrap_or(&root));
    let (tx, rx) = std::sync::mpsc::channel();
    let r2 = root.clone();
    std::thread::spawn(move || {
        let _ = tx.send(scan(
            &r2,
            ScanOptions {
                follow_junctions: true,
                ..Default::default()
            },
        ));
    });
    let t = rx
        .recv_timeout(Duration::from_secs(20))
        .expect("scan with a looping junction never ended");
    // f.bin once for the real path; loops add no more than a bounded number of extra visits
    assert!(t.root().size >= 100);
    assert!(t.stats.files < 1_000_000);
    rm_junction(&root.join("a").join("loop"));
    rm_junction(&root.join("a").join("up2"));
}

// ---------------------------------------------------------------- 4

#[test]
fn finding4_protected_paths_survive_alternate_spellings() {
    use crate::ops::refuse;
    let win = std::env::var("SystemRoot").unwrap();
    for p in [
        format!(r"\\?\{win}"),
        format!(r"{win}\System32\.."),
        format!(r"{win}\Temp\.."),
        win.to_uppercase(),
        win.replace('\\', "/"),
    ] {
        assert!(refuse(Path::new(&p)).is_some(), "{p} got through");
    }
    // 8.3 short name of Program Files
    let pf = std::env::var("ProgramFiles").unwrap();
    let short = short_path(&pf);
    assert!(
        refuse(Path::new(&short)).is_some(),
        "short name {short} of {pf} got through"
    );
    // a folder that contains a protected one is protected too (deleting C:\Users takes the profile)
    let profile = std::env::var("USERPROFILE").unwrap();
    let users = Path::new(&profile).parent().unwrap();
    assert!(refuse(users).is_some(), "{users:?} contains the profile");
    // ordinary paths are still fine
    assert!(refuse(Path::new(&format!(r"{profile}\Desktop\x.txt"))).is_none());
}

fn short_path(p: &str) -> String {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetShortPathNameW;
    let w: Vec<u16> = p.encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 512];
    // SAFETY: NUL-terminated input, output buffer sized for the call.
    let n = unsafe { GetShortPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf)) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

#[test]
fn finding4_subst_drive_does_not_hide_a_system_folder() {
    let _lock = crate::drive_letter_lock();
    use crate::ops::refuse;
    // free_letters() also skips saved (even unavailable) network mappings
    let letter = crate::netdrive::free_letters()[0];
    let drive = format!("{letter}:");
    let profile = std::env::var("USERPROFILE").unwrap();
    let parent = Path::new(&profile).parent().unwrap().to_path_buf();
    let name = Path::new(&profile).file_name().unwrap().to_owned();
    let ok = Command::new("subst")
        .arg(&drive)
        .arg(&parent)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        return; // subst not available
    }
    let via_subst = Path::new(&format!("{drive}\\")).join(name);
    let verdict = refuse(&via_subst);
    let _ = Command::new("subst").arg(&drive).arg("/d").status();
    assert!(verdict.is_some(), "{via_subst:?} (= profile) got through");
}

// ---------------------------------------------------------------- 5

#[test]
fn finding5_unreadable_first_file_does_not_drop_the_group() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let paths = [r.join("a_locked.bin"), r.join("b.bin"), r.join("c.bin")];
    for p in &paths {
        write(p, &[4; 3000]);
    }
    let _lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&paths[0])
        .unwrap();
    let unreadable = AtomicU64::new(0);
    let parts = crate::dupes::verify_group(&[0, 1, 2], &|i| paths[i].clone(), &unreadable);
    assert_eq!(
        parts,
        vec![vec![1, 2]],
        "b and c are identical and readable"
    );
    assert_eq!(unreadable.load(std::sync::atomic::Ordering::Relaxed), 1);
}
