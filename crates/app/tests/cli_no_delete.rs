//! The command line must never be able to delete, move or copy anything.
//! `--delete-dups` / `--yes` exist only behind a test-only feature; a default build must reject them (exit 2).

use std::path::PathBuf;
use std::process::Command;

const FORBIDDEN: &[&[&str]] = &[
    &["--delete-dups"],
    &["--yes"],
    &["--delete"],
    &["--delete", "C:\\nonexistent"],
    &["--remove"],
    &["--move"],
    &["--copy"],
    &["--recycle"],
    &["--scan", ".", "--delete-dups", "--yes"],
];

fn assert_all_rejected(exe: &std::path::Path) {
    for args in FORBIDDEN {
        let out = Command::new(exe)
            .args(*args)
            .output()
            .expect("run GolfDisk");
        assert_eq!(
            out.status.code(),
            Some(2),
            "{:?} must be rejected with exit 2, got {:?}\nstdout: {}\nstderr: {}",
            args,
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// Binary built by this test run (default features, whatever profile the test uses).
#[test]
fn default_build_rejects_every_delete_flag() {
    assert_all_rejected(&PathBuf::from(env!("CARGO_BIN_EXE_GolfDisk")));
}

/// Real shipping configuration: `cargo build --release` with no feature flags, in its own target dir.
/// Slow on first run (full release compile): `cargo test -p golfdisk --test cli_no_delete -- --ignored`
#[test]
#[ignore]
fn release_build_without_features_rejects_delete_dups() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let target = std::env::var_os("QA_RELEASE_TARGET")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("golfdisk-qa-release-target"));
    let st = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["build", "--release", "-p", "golfdisk", "--bin", "GolfDisk"])
        .arg("--manifest-path")
        .arg(manifest.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", &target)
        .status()
        .expect("cargo build --release");
    assert!(st.success(), "release build failed");
    let exe = target.join("release").join("GolfDisk.exe");
    assert!(exe.exists(), "missing {}", exe.display());
    assert_all_rejected(&exe);
    // the read-only paths still work in the same binary
    let ok = Command::new(&exe).arg("--version").output().unwrap();
    assert_eq!(ok.status.code(), Some(0));
}
