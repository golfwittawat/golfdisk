mod common;
use common::*;

#[test]
fn small_fixture_matches_manifest() {
    let root = TempRoot::new("small");
    let m = build_small(&root);
    assert!(m.junction_created, "mklink /J failed");
    assert!(m.denied_created, "icacls deny failed");
    let (f, d, b) = independent_tally(&root.path);
    assert_eq!(f, m.file_count, "files");
    assert_eq!(b, m.total_size, "bytes");
    assert_eq!(d, m.dir_count, "dirs");
    assert_eq!(m.dup_groups[0].len(), 3);
}

#[test]
fn large_fixture_counts() {
    let root = TempRoot::new("large");
    let (n, total) = build_large(&root, 2_000, 20);
    let (f, _d, b) = independent_tally(&root.path);
    assert_eq!((f, b), (n, total));
}
