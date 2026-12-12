use super::*;
use crate::scan::{scan_blocking, ScanOptions, ScanStats};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn file(name: &str, size: u64, modified: i64, flags: u8, parent: NodeId) -> Node {
    Node {
        name: name.into(),
        parent,
        first_child: 0,
        child_count: 0,
        files: 0,
        dirs: 0,
        size,
        allocated: size.div_ceil(4096) * 4096,
        modified,
        accessed: 0,
        created: 0,
        flags,
    }
}

fn dir(name: &str, parent: NodeId, flags: u8) -> Node {
    let mut n = file(name, 0, 0, flags | F_DIR, parent);
    n.allocated = 0;
    n
}

/// root(0): a(1) [a1.jpg a2.PNG big.mkv .hid.txt], b(2) [b1.txt report-2026.pdf เอกสาร.docx], top.jpg
/// ids are in "parents before children" order like real scans.
fn sample() -> ScanTree {
    let mut nodes = vec![
        dir("root", NO_NODE, 0),
        dir("a", 0, 0),
        dir("b", 0, 0),
        file("top.jpg", 10, 100, 0, 0),
    ];
    let a_first = nodes.len() as u32;
    nodes.push(file("a1.jpg", 1_000, 200, 0, 1));
    nodes.push(file("a2.PNG", 2_000, 300, 0, 1));
    nodes.push(file("big.mkv", 5_000_000, 400, 0, 1));
    nodes.push(file(".hid.txt", 50, 500, F_HIDDEN, 1));
    let b_first = nodes.len() as u32;
    nodes.push(file("b1.txt", 5, 600, 0, 2));
    nodes.push(file("report-2026.pdf", 700, 700, 0, 2));
    nodes.push(file("เอกสาร.docx", 80, 800, 0, 2));
    nodes[0].first_child = 1;
    nodes[0].child_count = 3;
    nodes[1].first_child = a_first;
    nodes[1].child_count = 4;
    nodes[2].first_child = b_first;
    nodes[2].child_count = 3;
    let size: u64 = nodes.iter().map(|n| n.size).sum();
    nodes[0].size = size;
    ScanTree {
        root_path: PathBuf::from("X:\\"),
        nodes,
        stats: ScanStats::default(),
    }
}

fn names(t: &ScanTree, ids: &[NodeId]) -> Vec<String> {
    let mut v: Vec<String> = ids.iter().map(|&i| t.node(i).name.to_string()).collect();
    v.sort();
    v
}

fn run(f: &Filter) -> Vec<String> {
    let t = sample();
    names(&t, &search(&t, 0, f))
}

#[test]
fn empty_filter_returns_every_file() {
    let f = Filter::default();
    assert!(f.is_empty());
    assert_eq!(run(&f).len(), 8);
}

#[test]
fn wildcards_are_case_insensitive_and_multi() {
    let f = Filter {
        wildcards: "*.JPG;*.png".into(),
        ..Default::default()
    };
    assert_eq!(run(&f), ["a1.jpg", "a2.PNG", "top.jpg"]);
    let f = Filter {
        wildcards: "*.jpg, *.mkv".into(),
        ..Default::default()
    };
    assert_eq!(run(&f), ["a1.jpg", "big.mkv", "top.jpg"]);
}

#[test]
fn wildcard_star_question_and_exact() {
    let g = |w: &str| {
        run(&Filter {
            wildcards: w.into(),
            ..Default::default()
        })
    };
    assert_eq!(g("report*"), ["report-2026.pdf"]);
    assert_eq!(g("*2026*"), ["report-2026.pdf"]);
    assert_eq!(g("a?.jpg"), ["a1.jpg"]);
    assert_eq!(g("a?.jpg;b?.txt"), ["a1.jpg", "b1.txt"]);
    assert_eq!(g("??.jpg"), ["a1.jpg"]);
    assert_eq!(g("?.jpg"), Vec::<String>::new());
    assert_eq!(g("a1.jpg"), ["a1.jpg"]);
    assert_eq!(g("A1.JPG"), ["a1.jpg"]);
    assert_eq!(g("เอกสาร.*"), ["เอกสาร.docx"]);
    assert_eq!(g("*"), g(""));
    assert_eq!(g(" ; ;"), g(""));
    assert_eq!(g("*.txt"), [".hid.txt", "b1.txt"]);
}

#[test]
fn presets_and_other() {
    let f = Filter {
        presets: vec![Category::Image],
        ..Default::default()
    };
    assert_eq!(run(&f), ["a1.jpg", "a2.PNG", "top.jpg"]);
    let f = Filter {
        presets: vec![Category::Image, Category::Video],
        ..Default::default()
    };
    assert_eq!(run(&f).len(), 4);
    let f = Filter {
        presets: vec![Category::Document],
        ..Default::default()
    };
    assert_eq!(
        run(&f),
        [".hid.txt", "b1.txt", "report-2026.pdf", "เอกสาร.docx"]
    );
    // every file belongs to exactly one of the 8 categories
    let mut total = 0;
    for c in Category::ALL {
        total += run(&Filter {
            presets: vec![c],
            ..Default::default()
        })
        .len();
    }
    assert_eq!(total, 8);
}

#[test]
fn kind_conditions_are_a_union() {
    let f = Filter {
        wildcards: "report*".into(),
        presets: vec![Category::Video],
        exts: vec![".TXT".into()],
        ..Default::default()
    };
    assert_eq!(
        run(&f),
        [".hid.txt", "b1.txt", "big.mkv", "report-2026.pdf"]
    );
}

#[test]
fn subfolders_and_scope() {
    let t = sample();
    let f = Filter {
        include_subfolders: false,
        ..Default::default()
    };
    assert_eq!(names(&t, &search(&t, 0, &f)), ["top.jpg"]);
    let f = Filter::default();
    assert_eq!(search(&t, 1, &f).len(), 4);
    assert_eq!(search(&t, 2, &f).len(), 3);
    // scope = a single file
    assert_eq!(search(&t, 3, &f), vec![3]);
    // scope = a folder, not recursive
    let f = Filter {
        include_subfolders: false,
        ..Default::default()
    };
    assert_eq!(search(&t, 2, &f).len(), 3);
}

#[test]
fn hidden_files() {
    let f = Filter {
        include_hidden: false,
        ..Default::default()
    };
    assert_eq!(run(&f).len(), 7);
    assert!(!run(&f).contains(&".hid.txt".to_string()));
    assert!(!f.is_empty());
}

#[test]
fn hidden_folder_is_pruned() {
    let mut t = sample();
    t.nodes[2].flags |= F_HIDDEN; // folder b
    let f = Filter {
        include_hidden: false,
        ..Default::default()
    };
    let r = names(&t, &search(&t, 0, &f));
    assert!(!r.contains(&"b1.txt".to_string()));
    assert_eq!(r.len(), 4); // top.jpg a1 a2 big
    let agg = aggregate(&t, &f);
    assert_eq!(agg[0].files, 4);
    assert_eq!(agg[2], Agg::default());
}

#[test]
fn size_bounds_are_inclusive() {
    let f = Filter {
        min_size: Some(1_000),
        max_size: Some(2_000),
        ..Default::default()
    };
    assert_eq!(run(&f), ["a1.jpg", "a2.PNG"]);
    let f = Filter {
        min_size: Some(5_000_000),
        ..Default::default()
    };
    assert_eq!(run(&f), ["big.mkv"]);
    let f = Filter {
        max_size: Some(5),
        ..Default::default()
    };
    assert_eq!(run(&f), ["b1.txt"]);
    let f = Filter {
        min_size: Some(10),
        max_size: Some(5),
        ..Default::default()
    };
    assert!(run(&f).is_empty());
}

#[test]
fn date_bounds() {
    let f = Filter {
        modified_after: Some(700),
        ..Default::default()
    };
    assert_eq!(run(&f), ["report-2026.pdf", "เอกสาร.docx"]);
    let f = Filter {
        modified_before: Some(200),
        ..Default::default()
    };
    assert_eq!(run(&f), ["top.jpg"]);
    let f = Filter {
        modified_after: Some(200),
        modified_before: Some(400),
        ..Default::default()
    };
    assert_eq!(run(&f), ["a1.jpg", "a2.PNG"]);
}

#[test]
fn name_contains_ascii_thai_and_case() {
    let g = |s: &str| {
        run(&Filter {
            name_contains: s.into(),
            ..Default::default()
        })
    };
    assert_eq!(g("REPORT"), ["report-2026.pdf"]);
    assert_eq!(g("2026"), ["report-2026.pdf"]);
    assert_eq!(g("สาร"), ["เอกสาร.docx"]);
    assert_eq!(g("zzz"), Vec::<String>::new());
    assert_eq!(g("a"), ["a1.jpg", "a2.PNG"]);
}

#[test]
fn combined_conditions() {
    let f = Filter {
        presets: vec![Category::Image, Category::Document],
        min_size: Some(100),
        modified_after: Some(250),
        include_hidden: false,
        name_contains: "2".into(),
        ..Default::default()
    };
    assert_eq!(run(&f), ["a2.PNG", "report-2026.pdf"]);
}

#[test]
fn aggregate_matches_search() {
    let t = sample();
    for f in [
        Filter::default(),
        Filter {
            presets: vec![Category::Image],
            ..Default::default()
        },
        Filter {
            min_size: Some(100),
            include_hidden: false,
            ..Default::default()
        },
        Filter {
            wildcards: "*.zzz".into(),
            ..Default::default()
        },
    ] {
        let ids = search(&t, 0, &f);
        let agg = aggregate(&t, &f);
        assert_eq!(agg[0].files, ids.len() as u64, "{f:?}");
        assert_eq!(
            agg[0].size,
            ids.iter().map(|&i| t.node(i).size).sum::<u64>()
        );
        assert_eq!(
            agg[0].allocated,
            ids.iter().map(|&i| t.node(i).allocated).sum::<u64>()
        );
        // per-folder numbers agree with a scoped search
        for d in [1u32, 2] {
            let s = search(&t, d, &f);
            assert_eq!(agg[d as usize].files, s.len() as u64);
            assert_eq!(
                agg[d as usize].size,
                s.iter().map(|&i| t.node(i).size).sum::<u64>()
            );
        }
    }
}

#[test]
fn removed_nodes_are_skipped() {
    let mut t = sample();
    let big = (0..t.len() as u32)
        .find(|&i| &*t.node(i).name == "big.mkv")
        .unwrap();
    t.subtract(big);
    let r = names(&t, &search(&t, 0, &Filter::default()));
    assert!(!r.contains(&"big.mkv".to_string()));
    assert_eq!(aggregate(&t, &Filter::default())[0].files, 7);
}

#[test]
fn works_on_a_real_scan() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    for (p, n) in [
        ("p/one.JPG", 100usize),
        ("p/two.png", 200),
        ("q/three.txt", 300),
        ("q/deeper/four.jpg", 400),
    ] {
        let full = r.join(p);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, vec![1u8; n]).unwrap();
    }
    let t = scan_blocking(
        r,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    let f = Filter {
        wildcards: "*.jpg".into(),
        ..Default::default()
    };
    let ids = search(&t, 0, &f);
    assert_eq!(ids.len(), 2);
    let agg = aggregate(&t, &f);
    assert_eq!(agg[0].size, 500);
    let q = t.find(&r.join("q")).unwrap();
    assert_eq!(agg[q as usize].size, 400);
    let sizes = Filter {
        presets: vec![Category::Image],
        min_size: Some(150),
        ..Default::default()
    };
    assert_eq!(search(&t, 0, &sizes).len(), 2); // two.png + four.jpg
}

#[test]
fn parse_date_values() {
    assert_eq!(parse_date("1970-01-01"), Some(0));
    assert_eq!(parse_date("1970-01-02"), Some(86_400));
    assert_eq!(parse_date("2000-03-01"), Some(951_868_800));
    assert_eq!(parse_date("2026/12/11"), Some(1_796_947_200));
    assert_eq!(parse_date("2569-12-11"), parse_date("2026-12-11"));
    assert_eq!(parse_date("1969-12-31"), Some(-86_400));
    assert_eq!(parse_date("2026-13-01"), None);
    assert_eq!(parse_date("hello"), None);
    assert_eq!(parse_date("2026-12"), None);
}

#[test]
fn one_million_nodes_filter_fast() {
    // 1,000 folders x 1,000 files
    let mut nodes = vec![dir("root", NO_NODE, 0)];
    for d in 0..1000u32 {
        let mut n = dir(&format!("d{d}"), 0, 0);
        n.first_child = 1001 + d * 1000;
        n.child_count = 1000;
        nodes.push(n);
    }
    nodes[0].first_child = 1;
    nodes[0].child_count = 1000;
    let exts = [
        "jpg", "txt", "mkv", "dll", "png", "pdf", "cpp", "zip", "mp3", "dat",
    ];
    for d in 0..1000u32 {
        for f in 0..1000u32 {
            let ext = exts[(f % 10) as usize];
            nodes.push(file(
                &format!("file_{d}_{f}.{ext}"),
                (f as u64) * 997,
                (d * f) as i64,
                0,
                1 + d,
            ));
        }
    }
    let t = ScanTree {
        root_path: PathBuf::from("X:\\"),
        nodes,
        stats: ScanStats::default(),
    };
    assert_eq!(t.len(), 1_001_001);
    let f = Filter {
        wildcards: "*.jpg;*.png".into(),
        presets: vec![Category::Video],
        min_size: Some(1000),
        name_contains: "file_".into(),
        ..Default::default()
    };
    let t0 = Instant::now();
    let ids = search(&t, 0, &f);
    let el = t0.elapsed();
    let limit = if cfg!(debug_assertions) { 8000 } else { 300 };
    eprintln!("1M-node filter: {el:?} -> {} hits", ids.len());
    assert!(el < Duration::from_millis(limit), "took {el:?}");
    // jpg(f%10==0) png(4) mkv(2): 3 of 10 files, minus those under 1000 B (f=0 only for jpg)
    assert_eq!(ids.len(), 1000 * (300 - 1));
    let t0 = Instant::now();
    let agg = aggregate(&t, &f);
    eprintln!("1M-node aggregate: {:?}", t0.elapsed());
    assert_eq!(agg[0].files as usize, ids.len());
}
