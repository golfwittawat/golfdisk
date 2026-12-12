//! T-Q2 for T-C3 (filter). A synthetic tree is generated together with a flat list of facts
//! (name, size, mtime, hidden, parent). The oracle below works only from those facts and has its own
//! wildcard matcher, so it shares no code with `golfdisk_core::filter`.

mod common;
use common::synth::{make_tree, Rng, EXTS};
use golfdisk_core::category::Category;
use golfdisk_core::filter::{aggregate, parse_date, search, Agg, Filter};
use golfdisk_core::scan::{Node, NodeId, ScanStats, ScanTree, F_DIR, F_HIDDEN, NO_NODE};
use std::path::PathBuf;
use std::time::Instant;

// ---------- independent oracle ----------

/// Wildcard matcher by dynamic programming over chars (case-insensitive).
fn wild(pat: &str, name: &str) -> bool {
    let p: Vec<char> = pat.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    let mut dp = vec![vec![false; n.len() + 1]; p.len() + 1];
    dp[0][0] = true;
    for i in 1..=p.len() {
        if p[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
        for j in 1..=n.len() {
            dp[i][j] = match p[i - 1] {
                '*' => dp[i - 1][j] || dp[i][j - 1],
                '?' => dp[i - 1][j - 1],
                c => dp[i - 1][j - 1] && c == n[j - 1],
            };
        }
    }
    dp[p.len()][n.len()]
}

fn ext(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

fn is_file(t: &ScanTree, id: usize) -> bool {
    t.nodes[id].flags & F_DIR == 0
}

fn file_passes(f: &Filter, n: &Node) -> bool {
    if !f.include_hidden && n.flags & F_HIDDEN != 0 {
        return false;
    }
    if f.min_size.is_some_and(|m| n.size < m) || f.max_size.is_some_and(|m| n.size > m) {
        return false;
    }
    if f.modified_after.is_some_and(|a| n.modified < a)
        || f.modified_before.is_some_and(|b| n.modified >= b)
    {
        return false;
    }
    if !f.name_contains.is_empty()
        && !n
            .name
            .to_lowercase()
            .contains(&f.name_contains.to_lowercase())
    {
        return false;
    }
    let pats: Vec<&str> = f
        .wildcards
        .split([';', ','])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if pats.is_empty() && f.presets.is_empty() && f.exts.is_empty() {
        return true;
    }
    let e = ext(&n.name);
    pats.iter().any(|p| wild(p, &n.name))
        || f.presets.iter().any(|c| c.exts().contains(&e.as_str()))
        || f.exts
            .iter()
            .any(|x| x.trim_start_matches('.').to_lowercase() == e)
}

/// Expected `search` result.
fn oracle_search(t: &ScanTree, scope: NodeId, f: &Filter) -> Vec<NodeId> {
    let mut out = vec![];
    for id in 0..t.len() {
        if !is_file(t, id) || !file_passes(f, &t.nodes[id]) {
            continue;
        }
        // walk up to scope, checking subfolder + hidden-folder rules
        let mut cur = t.nodes[id].parent;
        let mut ok = false;
        let mut depth_ok = true;
        loop {
            if cur == scope {
                ok = true;
                break;
            }
            if cur == NO_NODE {
                break;
            }
            // `cur` is a folder strictly below scope on the path
            if !f.include_subfolders
                || (!f.include_hidden && t.nodes[cur as usize].flags & F_HIDDEN != 0)
            {
                depth_ok = false;
            }
            cur = t.nodes[cur as usize].parent;
        }
        if ok && depth_ok {
            out.push(id as NodeId);
        }
    }
    out
}

/// Expected `aggregate` entry for one node (see module comment of the design in filter.rs docs).
fn oracle_agg(t: &ScanTree, x: usize, f: &Filter, pass: &[bool]) -> Agg {
    let n = &t.nodes[x];
    let mut a = Agg::default();
    if n.flags & F_DIR == 0 {
        if pass[x] {
            a = Agg {
                files: 1,
                size: n.size,
                allocated: n.allocated,
            };
        }
        return a;
    }
    if !f.include_hidden && n.flags & F_HIDDEN != 0 && n.parent != NO_NODE {
        return a;
    }
    // sum over files below x with no hidden folder strictly below x on the path
    let mut stack = vec![x as u32];
    while let Some(d) = stack.pop() {
        for c in t.children(d) {
            let cn = &t.nodes[c as usize];
            if cn.flags & F_DIR != 0 {
                if f.include_hidden || cn.flags & F_HIDDEN == 0 {
                    stack.push(c);
                }
            } else if pass[c as usize] {
                a.files += 1;
                a.size += cn.size;
                a.allocated += cn.allocated;
            }
        }
    }
    a
}

fn random_filter(r: &mut Rng) -> Filter {
    let mut f = Filter::default();
    let pool = [
        "*.jpg",
        "*.PNG;*.mp3",
        "photo*",
        "*report*",
        "?mg_000?*",
        "*.tar.gz",
        "*",
        "*.*",
        "setup?.exe",
        "รายงาน*",
        "*😀*",
        "data1*,*.dat",
    ];
    if r.below(3) == 0 {
        f.wildcards = pool[r.below(pool.len() as u64) as usize].to_string();
    }
    if r.below(4) == 0 {
        f.presets = vec![Category::PRESETS[r.below(7) as usize]];
        if r.below(2) == 0 {
            f.presets.push(Category::PRESETS[r.below(7) as usize]);
        }
    }
    if r.below(4) == 0 {
        f.exts = vec![EXTS[r.below(EXTS.len() as u64) as usize].to_string()];
        if f.exts[0].is_empty() {
            f.exts.clear();
        }
    }
    f.include_subfolders = r.below(4) != 0;
    f.include_hidden = r.below(3) != 0;
    if r.below(3) == 0 {
        f.min_size = Some([0, 1, 1023, 1024, 50_000][r.below(5) as usize]);
    }
    if r.below(3) == 0 {
        f.max_size = Some([0, 1024, 1025, 70_000, 1 << 29][r.below(5) as usize]);
    }
    if r.below(3) == 0 {
        f.modified_after = Some(946_684_800 + r.below(30 * 365 * 86_400) as i64);
    }
    if r.below(3) == 0 {
        f.modified_before = Some(946_684_800 + r.below(30 * 365 * 86_400) as i64);
    }
    if r.below(4) == 0 {
        f.name_contains = ["IMG", "ort", "สรุป", "k1", "😀"][r.below(5) as usize].to_string();
    }
    f
}

#[test]
fn search_and_aggregate_match_oracle_on_random_filters() {
    let t = make_tree(30_000, 0xC0FFEE);
    let files = (0..t.len()).filter(|&i| is_file(&t, i)).count();
    assert!(files > 15_000, "tree too small: {files} files");
    let dirs: Vec<NodeId> = (0..t.len() as u32)
        .filter(|&i| !is_file(&t, i as usize) && t.nodes[i as usize].child_count > 0)
        .collect();
    assert!(dirs.len() > 50);

    let mut r = Rng(12345);
    let mut non_trivial = 0;
    for iter in 0..400 {
        let f = random_filter(&mut r);
        let scope = if iter % 3 == 0 {
            ScanTree::ROOT
        } else {
            dirs[r.below(dirs.len() as u64) as usize]
        };

        let mut got = search(&t, scope, &f);
        got.sort_unstable();
        let want = oracle_search(&t, scope, &f);
        assert_eq!(
            got, want,
            "search mismatch, iter {iter}, scope {scope}, filter {f:?}"
        );
        if !want.is_empty() {
            non_trivial += 1;
        }

        let pass: Vec<bool> = t
            .nodes
            .iter()
            .map(|n| n.flags & F_DIR == 0 && file_passes(&f, n))
            .collect();
        let agg = aggregate(&t, &f);
        assert_eq!(agg.len(), t.len());
        // every node on early iterations, a sample later (oracle is O(n) per node)
        let ids: Vec<usize> = if iter < 15 {
            (0..t.len()).collect()
        } else {
            (0..300)
                .map(|_| r.below(t.len() as u64) as usize)
                .chain([0])
                .collect()
        };
        for x in ids {
            assert_eq!(
                agg[x],
                oracle_agg(&t, x, &f, &pass),
                "aggregate node {x} iter {iter} filter {f:?}"
            );
        }
    }
    assert!(
        non_trivial > 150,
        "random filters rarely matched: {non_trivial}"
    );
}

#[test]
fn each_condition_alone() {
    let t = make_tree(20_000, 77);
    let total_files = (0..t.len()).filter(|&i| is_file(&t, i)).count();
    let all = |f: &Filter| search(&t, ScanTree::ROOT, f).len();

    assert_eq!(
        all(&Filter::default()),
        total_files,
        "empty filter returns every file"
    );
    assert!(Filter::default().is_empty());

    // case-insensitive wildcard, several patterns, both separators
    let a = Filter {
        wildcards: "*.jpg;*.png".into(),
        ..Default::default()
    };
    let b = Filter {
        wildcards: "*.JPG,*.PNG".into(),
        ..Default::default()
    };
    assert_eq!(search(&t, 0, &a), search(&t, 0, &b));
    assert!(all(&a) > 0);
    for id in search(&t, 0, &a) {
        let e = ext(&t.nodes[id as usize].name);
        assert!(e == "jpg" || e == "png", "{}", t.nodes[id as usize].name);
    }

    // `?` matches exactly one character
    let q = Filter {
        wildcards: "photo?.dat".into(),
        ..Default::default()
    };
    for id in search(&t, 0, &q) {
        assert!(wild("photo?.dat", &t.nodes[id as usize].name));
    }

    // size bounds are inclusive
    let exact = Filter {
        min_size: Some(1024),
        max_size: Some(1024),
        ..Default::default()
    };
    assert!(search(&t, 0, &exact)
        .iter()
        .all(|&i| t.nodes[i as usize].size == 1024));
    assert_eq!(
        all(&exact),
        (0..t.len())
            .filter(|&i| is_file(&t, i) && t.nodes[i].size == 1024)
            .count()
    );
    let zero = Filter {
        max_size: Some(0),
        ..Default::default()
    };
    assert_eq!(
        all(&zero),
        (0..t.len())
            .filter(|&i| is_file(&t, i) && t.nodes[i].size == 0)
            .count()
    );

    // date bounds: after inclusive, before exclusive
    let pivot = t
        .nodes
        .iter()
        .find(|n| n.flags & F_DIR == 0 && n.modified > 0)
        .unwrap()
        .modified;
    let after = Filter {
        modified_after: Some(pivot),
        ..Default::default()
    };
    assert!(
        search(&t, 0, &after)
            .iter()
            .any(|&i| t.nodes[i as usize].modified == pivot),
        "after is inclusive"
    );
    let before = Filter {
        modified_before: Some(pivot),
        ..Default::default()
    };
    assert!(
        search(&t, 0, &before)
            .iter()
            .all(|&i| t.nodes[i as usize].modified < pivot),
        "before is exclusive"
    );

    // presets: every one of the seven returns only its own extensions
    for c in Category::PRESETS {
        let f = Filter {
            presets: vec![c],
            ..Default::default()
        };
        for id in search(&t, 0, &f) {
            assert!(
                c.exts().contains(&ext(&t.nodes[id as usize].name).as_str()),
                "{c:?}: {}",
                t.nodes[id as usize].name
            );
        }
    }

    // name contains: case-insensitive, Thai and emoji
    for needle in ["IMG", "img", "รายงาน", "สรุป", "😀"] {
        let f = Filter {
            name_contains: needle.into(),
            ..Default::default()
        };
        let n = all(&f);
        assert!(n > 0, "{needle} matched nothing");
        assert_eq!(
            n,
            (0..t.len())
                .filter(|&i| is_file(&t, i)
                    && t.nodes[i]
                        .name
                        .to_lowercase()
                        .contains(&needle.to_lowercase()))
                .count()
        );
    }

    // hidden off removes hidden files and everything inside hidden folders
    let nohid = Filter {
        include_hidden: false,
        ..Default::default()
    };
    assert!(all(&nohid) < total_files);
    assert!(search(&t, 0, &nohid)
        .iter()
        .all(|&i| t.nodes[i as usize].flags & F_HIDDEN == 0));

    // include_subfolders=false: only direct files of the scope
    let direct = Filter {
        include_subfolders: false,
        ..Default::default()
    };
    let root_files = t.children(0).filter(|&c| is_file(&t, c as usize)).count();
    assert_eq!(all(&direct), root_files);
}

#[test]
fn combined_conditions_are_anded_and_kinds_are_ored() {
    let t = make_tree(20_000, 99);
    // kind: wildcard OR preset OR ext;  everything else AND
    let f = Filter {
        wildcards: "*.rs".into(),
        presets: vec![Category::Image],
        exts: vec!["dat".into()],
        min_size: Some(1000),
        include_hidden: false,
        ..Default::default()
    };
    let got = search(&t, 0, &f);
    assert!(!got.is_empty());
    for id in &got {
        let n = &t.nodes[*id as usize];
        let e = ext(&n.name);
        assert!(
            e == "rs" || e == "dat" || Category::Image.exts().contains(&e.as_str()),
            "{}",
            n.name
        );
        assert!(n.size >= 1000 && n.flags & F_HIDDEN == 0);
    }
    let mut want = oracle_search(&t, 0, &f);
    let mut g = got;
    want.sort();
    g.sort();
    assert_eq!(g, want);
}

#[test]
fn filtering_does_not_touch_the_tree() {
    let t = make_tree(5_000, 5);
    let before: Vec<(u64, u64, u32)> = t
        .nodes
        .iter()
        .map(|n| (n.size, n.allocated, n.files))
        .collect();
    let _ = aggregate(
        &t,
        &Filter {
            wildcards: "*.jpg".into(),
            ..Default::default()
        },
    );
    let _ = search(
        &t,
        0,
        &Filter {
            min_size: Some(5),
            ..Default::default()
        },
    );
    let after: Vec<(u64, u64, u32)> = t
        .nodes
        .iter()
        .map(|n| (n.size, n.allocated, n.files))
        .collect();
    assert_eq!(before, after);
}

#[test]
fn wildcard_edge_cases() {
    let mk = |names: &[&str]| {
        let mut nodes = vec![Node {
            name: "r".into(),
            parent: NO_NODE,
            first_child: 1,
            child_count: names.len() as u32,
            files: 0,
            dirs: 0,
            size: 0,
            allocated: 0,
            modified: 0,
            accessed: 0,
            created: 0,
            flags: F_DIR,
        }];
        for n in names {
            nodes.push(Node {
                name: (*n).into(),
                parent: 0,
                first_child: 0,
                child_count: 0,
                files: 0,
                dirs: 0,
                size: 1,
                allocated: 4096,
                modified: 0,
                accessed: 0,
                created: 0,
                flags: 0,
            });
        }
        ScanTree {
            root_path: PathBuf::from("X:\\"),
            nodes,
            stats: ScanStats::default(),
        }
    };
    let names = [
        "a.JPG",
        "b.jpeg",
        "c.tar.gz",
        "noext",
        "x.tar.gz.bak",
        "photo1.png",
        "photo12.png",
        ".gitignore",
        "UPPER.TXT",
        "a.b.jpg",
        "กข.jpg",
    ];
    let t = mk(&names);
    let run = |w: &str| -> Vec<&str> {
        let f = Filter {
            wildcards: w.into(),
            ..Default::default()
        };
        let mut v: Vec<&str> = search(&t, 0, &f)
            .into_iter()
            .map(|i| &*t.nodes[i as usize].name)
            .collect();
        v.sort();
        v
    };
    for w in [
        "*.jpg",
        "*.tar.gz",
        "photo?.png",
        "*",
        "*.*",
        "noext",
        "NOEXT",
        "*.txt;*.png",
        " *.jpg ; ",
        "",
        "?",
        "*.jp*",
        "กข*",
        "*.กข",
    ] {
        let mut want: Vec<&str> =
            if w.trim().is_empty() || w.split([';', ',']).all(|p| p.trim().is_empty()) {
                names.to_vec()
            } else {
                names
                    .iter()
                    .copied()
                    .filter(|n| {
                        w.split([';', ','])
                            .map(str::trim)
                            .filter(|p| !p.is_empty())
                            .any(|p| wild(p, n))
                    })
                    .collect()
            };
        want.sort();
        assert_eq!(run(w), want, "pattern {w:?}");
    }
}

#[test]
fn parse_date_known_values() {
    for (s, v) in [
        ("1970-01-01", 0i64),
        ("2000-03-01", 951_868_800),
        ("1999-12-31", 946_598_400),
        ("2024-02-29", 1_709_164_800),
        ("2026-12-11", 1_796_947_200),
        ("2026/12/11", 1_796_947_200),
        ("2569-12-11", 1_796_947_200), // Buddhist year
        ("  2026-12-11 ", 1_796_947_200),
    ] {
        assert_eq!(parse_date(s), Some(v), "{s}");
    }
    for bad in [
        "",
        "abc",
        "2026-13-01",
        "2026-00-10",
        "2026-01-32",
        "2026-01",
        "2026-01-01-01",
        "x-y-z",
    ] {
        assert_eq!(parse_date(bad), None, "{bad:?} must be rejected");
    }
}

/// Dates that do not exist on the calendar should be rejected, not silently rolled over.
#[test]
fn parse_date_rejects_impossible_calendar_days() {
    for bad in ["2026-02-30", "2026-02-29", "2026-04-31", "2025-06-31"] {
        assert_eq!(parse_date(bad), None, "{bad} is not a real date");
    }
}

#[test]
fn one_million_nodes_filter_under_300_ms() {
    let t = make_tree(1_000_000, 4242);
    assert!(t.len() >= 1_000_000);
    let f = Filter {
        wildcards: "*.jpg;*.png;photo*".into(),
        presets: vec![Category::Video],
        min_size: Some(1000),
        include_hidden: false,
        name_contains: "o".into(),
        ..Default::default()
    };
    // correctness on the big tree (aggregate root vs search totals computed independently)
    let t0 = Instant::now();
    let hits = search(&t, 0, &f);
    let t_search = t0.elapsed();
    let t1 = Instant::now();
    let agg = aggregate(&t, &f);
    let t_agg = t1.elapsed();
    eprintln!(
        "1M nodes: search {t_search:?} ({} hits), aggregate {t_agg:?}, release={}",
        hits.len(),
        !cfg!(debug_assertions)
    );

    let pass_total = (0..t.len())
        .filter(|&i| is_file(&t, i) && file_passes(&f, &t.nodes[i]))
        .count();
    // search at root with hidden=false prunes hidden folders: compare against oracle on that rule
    let want = oracle_search(&t, 0, &f);
    assert_eq!(hits.len(), want.len());
    assert!(pass_total >= hits.len());
    assert_eq!(agg[0].files as usize, want.len());
    assert_eq!(
        agg[0].size,
        want.iter().map(|&i| t.nodes[i as usize].size).sum::<u64>()
    );

    // the 300 ms budget is for an optimised build (the shipped exe); debug is only reported
    if !cfg!(debug_assertions) {
        assert!(t_search.as_millis() < 300, "search took {t_search:?}");
        assert!(t_agg.as_millis() < 300, "aggregate took {t_agg:?}");
    }
}
