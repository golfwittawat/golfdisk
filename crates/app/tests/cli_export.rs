//! T-Q4: the command line and the files it exports. The exe is run for real against a temp
//! fixture; every output file is read back by an independent python reader and compared with the
//! fixture manifest (facts recorded while the files were created).
#![cfg(windows)]

#[path = "../../core/tests/common/mod.rs"]
mod common;
use common::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_GolfDisk"))
}

/// Run the exe; a window opening would hang, so give it 90 seconds and kill it.
fn run(args: &[&str]) -> Output {
    let mut child = Command::new(exe())
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .spawn()
        .expect("spawn GolfDisk");
    let start = Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        if start.elapsed() > Duration::from_secs(90) {
            let _ = child.kill();
            panic!("GolfDisk {args:?} did not finish in 90 s (window opened?)");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn readback(mode: &str, file: &Path) -> (BTreeMap<String, String>, Vec<Vec<String>>) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/py/readback.py");
    let out = Command::new("python")
        .arg(script)
        .arg(mode)
        .arg(file)
        .output()
        .expect("python");
    assert!(
        out.status.success(),
        "readback {mode} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let (mut meta, mut rows) = (BTreeMap::new(), vec![]);
    for line in text.lines() {
        if let Some(m) = line.strip_prefix('@') {
            let (k, v) = m.split_once('\t').unwrap_or((m, ""));
            meta.insert(k.to_string(), v.to_string());
        } else {
            rows.push(
                line.split('\t')
                    .map(|c| c[2.min(c.len())..].to_string())
                    .collect(),
            );
        }
    }
    (meta, rows)
}

struct Fx {
    root: TempRoot,
    out: TempRoot,
    m: Manifest,
}

fn fixture() -> Fx {
    let root = TempRoot::new("cli-src");
    let m = build_small(&root);
    Fx {
        root,
        out: TempRoot::new("cli-out"),
        m,
    }
}

/// Export `page` as `fmt` and return the output path.
fn export(fx: &Fx, page: &str, fmt: &str, extra: &[&str]) -> PathBuf {
    let out = fx.out.join(format!(
        "{page}-{}.{fmt}",
        extra.join("_").replace(['-', ' '], "")
    ));
    let root = s(&fx.root.path);
    let outs = s(&out);
    let mut args = vec![
        "--scan",
        root.as_str(),
        "--page",
        page,
        "--export",
        fmt,
        "--out",
        outs.as_str(),
        "--lang",
        "en",
    ];
    args.extend_from_slice(extra);
    let r = run(&args);
    assert_eq!(
        r.status.code(),
        Some(0),
        "{args:?}\nstderr: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    assert!(out.exists(), "no output file for {args:?}");
    out
}

fn col(header: &[String], name: &str) -> usize {
    header
        .iter()
        .position(|h| h == name)
        .unwrap_or_else(|| panic!("no column {name:?} in {header:?}"))
}

#[test]
fn version_help_and_no_delete_switch() {
    let v = run(&["--version"]);
    assert_eq!(v.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&v.stdout).contains("GolfDisk 0.1.0"),
        "{}",
        String::from_utf8_lossy(&v.stdout)
    );
    let h = run(&["--help"]);
    assert_eq!(h.status.code(), Some(0));
    let text = String::from_utf8_lossy(&h.stdout).to_lowercase();
    for opt in [
        "--scan", "--page", "--export", "--out", "--top", "--lang", "--theme",
    ] {
        assert!(text.contains(opt), "--help lacks {opt}");
    }
    for bad in ["delete", "--yes", "remove", "--move", "--copy", "recycle"] {
        assert!(!text.contains(bad), "--help mentions {bad}");
    }
}

#[test]
fn exit_codes() {
    let fx = fixture();
    let ok = s(&fx.out.join("ok.csv"));
    let root = s(&fx.root.path);
    assert_eq!(
        run(&["--scan", &root, "--export", "csv", "--out", &ok])
            .status
            .code(),
        Some(0)
    );
    // 2: bad arguments
    for args in [
        vec!["--page", "bogus"],
        vec!["--export", "bogus"],
        vec!["--lang", "fr"],
        vec!["--theme", "blue"],
        vec!["--top", "abc"],
        vec!["--unknown-switch"],
        vec!["--scan", &root, "--export", "csv"], // no --out
    ] {
        let r = run(&args);
        assert_eq!(
            r.status.code(),
            Some(2),
            "{args:?}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
    }
    // 3: path not found
    let r = run(&[
        "--scan",
        r"C:\golfdisk-qa-does-not-exist",
        "--export",
        "csv",
        "--out",
        &ok,
    ]);
    assert_eq!(
        r.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    // a file is not a folder
    let f = s(&fx.m.unicode_files[0]);
    let r = run(&["--scan", &f, "--export", "csv", "--out", &ok]);
    assert_ne!(r.status.code(), Some(0), "scanning a file must not succeed");
}

#[test]
fn every_page_in_every_format_is_written_and_readable() {
    let fx = fixture();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for page in [
        "folders", "search", "types", "sizes", "dups", "drives", "network",
    ] {
        let mut csv_rows = 0;
        for (fmt, mode) in [
            ("csv", "csv"),
            ("xlsx", "xlsx"),
            ("xml", "xml"),
            ("html", "html"),
            ("txt", "txt"),
        ] {
            let p = export(&fx, page, fmt, &[]);
            let (_, rows) = readback(mode, &p);
            let data = if mode == "xml" {
                rows.len()
            } else {
                rows.len().saturating_sub(1)
            };
            if mode == "csv" {
                csv_rows = data;
                assert!(!rows.is_empty(), "{page}: no header");
            } else if page == "drives" || page == "network" {
                // live machine state (a share may reconnect between two runs): only the shape is stable
                assert!(!rows.is_empty(), "{page}: {fmt} has no header/rows");
            } else {
                assert_eq!(
                    data, csv_rows,
                    "{page}: {fmt} has {data} rows, csv has {csv_rows}"
                );
            }
        }
        counts.insert(page, csv_rows);
    }
    // page-specific row counts that follow from the fixture
    assert_eq!(counts["search"] as u64, fx.m.file_count);
    assert_eq!(counts["types"], fx.m.by_ext.len());
    assert_eq!(counts["sizes"], 14);
    assert_eq!(counts["dups"], 3, "one group of three identical files");
}

#[test]
fn search_page_lists_every_file_with_exact_sizes() {
    let fx = fixture();
    let (_, rows) = readback("csv", &export(&fx, "search", "csv", &[]));
    let (h, data) = rows.split_first().unwrap();
    let size = col(h, "Size (byte)");
    let total: u64 = data.iter().map(|r| r[size].parse::<u64>().unwrap()).sum();
    assert_eq!(total, fx.m.total_size);
    assert_eq!(data.len() as u64, fx.m.file_count);
    // Thai / emoji / hidden / long-path names survive the trip
    let names: Vec<&str> = data.iter().map(|r| r[col(h, "Name")].as_str()).collect();
    for want in [
        "รายงาน.txt",
        "photo.jpg",
        ".secret.dat",
        "deep.txt",
        "zero.txt",
    ] {
        assert!(names.contains(&want), "missing {want}");
    }
    // biggest first
    let sizes: Vec<u64> = data.iter().map(|r| r[size].parse().unwrap()).collect();
    assert!(
        sizes.windows(2).all(|w| w[0] >= w[1]),
        "not sorted by size desc: {sizes:?}"
    );
}

#[test]
fn top_n_keeps_the_biggest_rows() {
    let fx = fixture();
    let (_, rows) = readback("csv", &export(&fx, "search", "csv", &["--top", "3"]));
    let (h, data) = rows.split_first().unwrap();
    let size = col(h, "Size (byte)");
    let sizes: Vec<u64> = data.iter().map(|r| r[size].parse().unwrap()).collect();
    assert_eq!(sizes, vec![5000, 5000, 4096]);
    let (_, rows) = readback("csv", &export(&fx, "search", "csv", &["--top", "1"]));
    assert_eq!(rows.len(), 2);
    let (_, rows) = readback("csv", &export(&fx, "types", "csv", &["--top", "2"]));
    assert_eq!(rows.len(), 3, "types limited to 2 rows + header");
}

#[test]
fn types_page_matches_manifest_tally() {
    let fx = fixture();
    let (_, rows) = readback("csv", &export(&fx, "types", "csv", &[]));
    let (h, data) = rows.split_first().unwrap();
    let (ext, count, size) = (col(h, "Extension"), col(h, "Count"), col(h, "Size (byte)"));
    let got: BTreeMap<String, (u64, u64)> = data
        .iter()
        .map(|r| {
            (
                r[ext].clone(),
                (r[count].parse().unwrap(), r[size].parse().unwrap()),
            )
        })
        .collect();
    assert_eq!(got, fx.m.by_ext);
}

#[test]
fn sizes_page_has_14_buckets_summing_to_the_fixture() {
    let fx = fixture();
    let (_, rows) = readback("csv", &export(&fx, "sizes", "csv", &[]));
    let (h, data) = rows.split_first().unwrap();
    assert_eq!(data.len(), 14);
    let (c, z) = (col(h, "Count"), col(h, "Size (byte)"));
    assert_eq!(
        data.iter()
            .map(|r| r[c].parse::<u64>().unwrap())
            .sum::<u64>(),
        fx.m.file_count
    );
    assert_eq!(
        data.iter()
            .map(|r| r[z].parse::<u64>().unwrap())
            .sum::<u64>(),
        fx.m.total_size
    );
    assert_eq!(
        data[0][c].parse::<u64>().unwrap(),
        fx.m.zero_byte_files,
        "0 B bucket"
    );
    assert_eq!(data[0][0], "0 B");
    assert_eq!(data[13][0], "≥ 1 TB");
}

#[test]
fn folders_page_adds_up_to_the_root() {
    let fx = fixture();
    let (_, rows) = readback("csv", &export(&fx, "folders", "csv", &[]));
    let (h, data) = rows.split_first().unwrap();
    let (name, size) = (col(h, "Name"), col(h, "Size (byte)"));
    let total: u64 = data.iter().map(|r| r[size].parse::<u64>().unwrap()).sum();
    assert_eq!(
        total, fx.m.total_size,
        "top-level rows must add up to the whole tree"
    );
    let names: Vec<&str> = data.iter().map(|r| r[name].as_str()).collect();
    for dir in [
        "ไทย-โฟลเดอร์",
        "emoji-😀",
        "dup",
        "empty",
        "hidden",
        "long",
        "denied",
    ] {
        assert!(names.contains(&dir), "folder {dir} missing from {names:?}");
    }
    // the junction is listed but never counted
    if let Some(r) = data.iter().find(|r| r[name] == "loop") {
        assert_eq!(r[size], "0");
    }
}

#[test]
fn dups_page_reports_the_known_group_and_no_false_positive() {
    let fx = fixture();
    let (_, rows) = readback("csv", &export(&fx, "dups", "csv", &[]));
    let (h, data) = rows.split_first().unwrap();
    let (grp, keep, name) = (col(h, "Group"), col(h, "Keep"), col(h, "Name"));
    let mut names: Vec<&str> = data.iter().map(|r| r[name].as_str()).collect();
    names.sort();
    assert_eq!(
        names,
        vec!["a.bin", "b.bin", "c.bin"],
        "near1/near2 differ by one byte and must not appear"
    );
    assert!(data.iter().all(|r| r[grp] == "1"));
    assert_eq!(
        data.iter().filter(|r| !r[keep].is_empty()).count(),
        1,
        "exactly one keeper"
    );
}

#[test]
fn language_and_theme_switches() {
    let fx = fixture();
    let root = s(&fx.root.path);
    let mut headers = vec![];
    for lang in ["th", "en"] {
        let out = fx.out.join(format!("lang-{lang}.csv"));
        let r = run(&[
            "--scan",
            &root,
            "--page",
            "types",
            "--export",
            "csv",
            "--out",
            &s(&out),
            "--lang",
            lang,
            "--theme",
            "dark",
        ]);
        assert_eq!(r.status.code(), Some(0));
        headers.push(readback("csv", &out).1[0].clone());
    }
    assert_ne!(headers[0], headers[1], "th and en headers must differ");
    assert!(
        headers[0]
            .iter()
            .any(|h| h.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c))),
        "Thai headers expected: {:?}",
        headers[0]
    );
    assert!(
        !headers[1]
            .iter()
            .any(|h| h.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c))),
        "English headers contain Thai: {:?}",
        headers[1]
    );
}

#[test]
fn export_creates_missing_folders_and_never_touches_the_scanned_tree() {
    let fx = fixture();
    let snapshot = |root: &Path| independent_tally(root);
    let before = snapshot(&fx.root.path);
    let out = fx.out.join("deep/er/er/out.xlsx");
    let r = run(&[
        "--scan",
        &s(&fx.root.path),
        "--page",
        "search",
        "--export",
        "xlsx",
        "--out",
        &s(&out),
    ]);
    assert_eq!(r.status.code(), Some(0));
    assert!(out.exists());
    assert_eq!(snapshot(&fx.root.path), before, "scanned folder changed");
    // output into the scanned folder itself is allowed but must not change the source files
    let inside = fx.root.join("export-inside.csv");
    let r = run(&[
        "--scan",
        &s(&fx.root.path),
        "--export",
        "csv",
        "--out",
        &s(&inside),
    ]);
    assert_eq!(r.status.code(), Some(0));
    assert!(inside.exists());
}

#[test]
fn unwritable_output_gives_an_error_not_success() {
    let fx = fixture();
    // a *file* where the output folder should be
    write_file(&fx.out.join("blocker"), b"x");
    let bad = s(&fx.out.join("blocker/out.csv"));
    let r = run(&[
        "--scan",
        &s(&fx.root.path),
        "--export",
        "csv",
        "--out",
        &bad,
    ]);
    assert_ne!(r.status.code(), Some(0), "writing under a file must fail");
    assert!(
        !String::from_utf8_lossy(&r.stderr).is_empty(),
        "an error message is expected"
    );
}

#[test]
fn healthcheck_commands_from_the_readme_work() {
    // DoD healthcheck: `--version` and `--page drives --export txt`
    let dir = TempRoot::new("cli-health");
    assert_eq!(run(&["--version"]).status.code(), Some(0));
    let out = dir.join("drives.txt");
    let r = run(&["--page", "drives", "--export", "txt", "--out", &s(&out)]);
    assert_eq!(
        r.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(
        text.contains("C:"),
        "C: drive missing from the drives export"
    );
}

/// Run the exe in a real console (not a pipe) and return what is on the screen.
fn console_text(args: &[&str]) -> String {
    let dir = TempRoot::new("cli-console");
    let out = dir.join("screen.txt");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/py/console_check.py");
    let status = Command::new("python")
        .arg(&script)
        .arg(exe())
        .arg(&out)
        .args(args)
        .status()
        .expect("python");
    assert!(status.success());
    std::fs::read_to_string(&out).expect("screen text")
}

#[test]
fn messages_appear_in_a_real_console_without_any_pipe() {
    let v = console_text(&["--version"]);
    assert!(v.contains("GolfDisk 0.1.0"), "--version on screen:\n{v}");
    let e = console_text(&["--page", "bogus"]);
    assert!(e.contains("invalid value 'bogus'"), "error on screen:\n{e}");
    let h = console_text(&["--help"]).to_lowercase();
    assert!(
        h.contains("--export") && !h.contains("delete"),
        "help on screen:\n{h}"
    );
}
