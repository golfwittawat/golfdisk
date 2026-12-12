//! T-Q2 / T-Q4 for T-C8 (export). Every file is written by GolfDisk and then read back by an
//! independent reader (`tests/py/readback.py`: python csv / ElementTree / html.parser / openpyxl).
//! Expected values are built here from the Table with this file's own formatting code.
#![cfg(windows)]

mod common;
use common::*;
use golfdisk_core::export::{
    render, to_tsv, write_file, Cell, ColKind, Column, ExportOptions, Format, Table,
};
use golfdisk_core::i18n::Lang;
use golfdisk_core::units::UnitMode;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

const TS1: i64 = 1_796_947_200; // 2026-12-11 00:00:00 UTC
const TS2: i64 = 1_000_000_000; // 2001-09-09 01:46:40 UTC
const NASTY: &str = "a,b \"q\" ;x\nline2\ttab";

fn table() -> Table {
    let mut t = Table::new(
        "ขนาดโฟลเดอร์ <test> & \"1\"",
        vec![
            Column::new("ชื่อ", ColKind::Text),
            Column::new("n", ColKind::Int),
            Column::new("f", ColKind::Float),
            Column::new("pct", ColKind::Percent),
            Column::new("size", ColKind::Bytes),
            Column::new("when", ColKind::Time),
        ],
    );
    t.push(vec![
        Cell::text("plain.txt"),
        Cell::Int(1_234_567),
        Cell::Float(12.3456),
        Cell::Percent(45.678),
        Cell::Bytes(1 << 40),
        Cell::Time(TS1),
    ]);
    t.push(vec![
        Cell::text("ไทย 😀 รายงาน.pdf"),
        Cell::Int(-42),
        Cell::Float(-0.5),
        Cell::Percent(100.0),
        Cell::Bytes(0),
        Cell::Time(0),
    ]);
    t.push(vec![
        Cell::text(NASTY),
        Cell::Int(0),
        Cell::Float(0.0),
        Cell::Percent(0.0),
        Cell::Bytes(1),
        Cell::Time(TS2),
    ]);
    t.push(vec![
        Cell::text("<script>alert(1)</script> & co"),
        Cell::Int(999),
        Cell::Float(1000.0),
        Cell::Percent(0.05),
        Cell::Bytes(1023),
        Cell::Time(TS2),
    ]);
    t.push(vec![
        Cell::text("=SUM(A1:A9)"),
        Cell::Empty,
        Cell::Empty,
        Cell::Empty,
        Cell::Empty,
        Cell::Empty,
    ]);
    t.push(vec![Cell::text("+1"), Cell::Empty]); // short row is padded
    t.push(vec![
        Cell::text("-2"),
        Cell::Int(1000),
        Cell::Float(1234.5),
        Cell::Percent(12.34),
        Cell::Bytes(1024 * 1024 * 3 / 2),
        Cell::Time(TS1),
    ]);
    t.push(vec![Cell::text("@cmd"), Cell::Empty]);
    t.push(vec![Cell::Empty; 6]);
    t
}

/// python readback -> (meta, rows of unescaped tokens)
fn readback(mode: &str, file: &Path) -> (HashMap<String, String>, Vec<Vec<String>>) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/py/readback.py");
    let out = Command::new("python")
        .arg(&script)
        .arg(mode)
        .arg(file)
        .output()
        .expect("python");
    assert!(
        out.status.success(),
        "readback failed for {mode}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let (mut meta, mut rows) = (HashMap::new(), vec![]);
    for line in text.lines() {
        if let Some(m) = line.strip_prefix('@') {
            let (k, v) = m.split_once('\t').unwrap_or((m, ""));
            meta.insert(k.to_string(), unesc(v));
        } else {
            rows.push(line.split('\t').map(unesc).collect());
        }
    }
    (meta, rows)
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn local_times(ts: &[i64]) -> HashMap<i64, String> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/py/readback.py");
    let mut cmd = Command::new("python");
    cmd.arg(script).arg("times");
    for t in ts {
        cmd.arg(t.to_string());
    }
    let out = cmd.output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    ts.iter()
        .copied()
        .zip(text.lines().map(String::from))
        .collect()
}

fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Expected machine text of a cell (CSV / XML).
fn raw_expect(c: &Cell, times: &HashMap<i64, String>) -> String {
    match c {
        Cell::Empty => String::new(),
        Cell::Text(s) => s.clone(),
        Cell::Int(n) => n.to_string(),
        Cell::Float(f) => f.to_string(),
        Cell::Percent(p) => format!("{p:.2}"),
        Cell::Bytes(b) => b.to_string(),
        Cell::Time(t) => times[t].clone(),
    }
}

/// Expected on-screen text (HTML / text) with unit Auto.
fn human_expect(c: &Cell, times: &HashMap<i64, String>) -> String {
    let t = |ts: &i64| {
        let full = &times[ts];
        if full.is_empty() {
            String::new()
        } else {
            full.clone()
        }
    };
    match c {
        Cell::Empty => String::new(),
        Cell::Text(s) => s.clone(),
        Cell::Int(n) if *n < 0 => format!("-{}", grouped(n.unsigned_abs())),
        Cell::Int(n) => grouped(*n as u64),
        Cell::Float(f) => format!("{f:.2}"),
        Cell::Percent(p) => format!("{p:.1}%"),
        Cell::Bytes(b) => auto_size(*b),
        Cell::Time(ts) => t(ts),
    }
}

fn auto_size(b: u64) -> String {
    if b < 1024 {
        return format!("{} B", grouped(b));
    }
    let units = ["KB", "MB", "GB", "TB", "PB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() {
        v /= 1024.0;
        i += 1;
    }
    format!("{:.2} {}", v, units[i - 1])
}

fn all_times() -> HashMap<i64, String> {
    local_times(&[0, TS1, TS2])
}

fn headers_raw(t: &Table) -> Vec<String> {
    t.columns
        .iter()
        .map(|c| {
            if c.kind == ColKind::Bytes {
                format!("{} (byte)", c.header)
            } else {
                c.header.clone()
            }
        })
        .collect()
}

fn export(fmt: Format, dir: &TempRoot, name: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    write_file(&table(), fmt, &p, &ExportOptions::default()).expect("write_file");
    p
}

#[test]
fn csv_roundtrips_with_bom_crlf_and_numbers() {
    let dir = TempRoot::new("exp-csv");
    let t = table();
    let p = export(Format::Csv, &dir, "out.csv");
    let (meta, rows) = readback("csv", &p);
    assert_eq!(meta["BOM"], "True", "BOM so Excel reads Thai");
    assert_eq!(meta["CRLF"], "True");
    let times = all_times();
    assert_eq!(rows.len(), 1 + t.rows.len());
    let head: Vec<String> = rows[0]
        .iter()
        .map(|c| c.strip_prefix("s:").unwrap().to_string())
        .collect();
    assert_eq!(head, headers_raw(&t));
    for (ri, row) in t.rows.iter().enumerate() {
        for (ci, cell) in row.iter().enumerate() {
            let got = rows[ri + 1][ci].strip_prefix("s:").unwrap();
            let want = raw_expect(cell, &times);
            match cell {
                // text that a spreadsheet would run as a formula gets a leading apostrophe
                Cell::Text(s) if s.starts_with(['=', '+', '-', '@']) => {
                    assert_eq!(got, format!("'{s}"), "r{ri}c{ci}")
                }
                Cell::Percent(p) => assert!(
                    (got.parse::<f64>().unwrap() - p).abs() < 0.0051,
                    "r{ri}c{ci}: {got}"
                ),
                Cell::Float(f) => assert_eq!(got.parse::<f64>().unwrap(), *f, "r{ri}c{ci}"),
                _ => assert_eq!(got, want, "r{ri}c{ci}"),
            }
        }
    }
    // no cell may start like a formula
    for r in &rows[1..] {
        for c in r {
            let v = c.strip_prefix("s:").unwrap();
            if !v.is_empty() && v.parse::<f64>().is_err() {
                assert!(
                    !v.starts_with(['=', '+', '@', '-']),
                    "formula-like cell: {v}"
                );
            }
        }
    }
}

#[test]
fn xml_is_wellformed_and_complete() {
    let dir = TempRoot::new("exp-xml");
    let t = table();
    let p = export(Format::Xml, &dir, "out.xml");
    let (meta, rows) = readback("xml", &p);
    assert_eq!(meta["ROOT"], "table");
    assert_eq!(meta["TITLE"], t.title);
    assert_eq!(meta["FIELDS"], headers_raw(&t).join("|"));
    let times = all_times();
    assert_eq!(rows.len(), t.rows.len());
    for (ri, row) in t.rows.iter().enumerate() {
        for (ci, cell) in row.iter().enumerate() {
            let got = rows[ri][ci].strip_prefix("s:").unwrap();
            let want = raw_expect(cell, &times);
            if let Cell::Text(s) = cell {
                if s.contains(['\n', '\t']) {
                    // XML normalises nothing inside element text; newline/tab must survive
                    assert_eq!(got, want, "r{ri}c{ci}");
                    continue;
                }
            }
            match cell {
                Cell::Percent(p) => assert!((got.parse::<f64>().unwrap() - p).abs() < 0.0051),
                Cell::Float(f) => assert_eq!(got.parse::<f64>().unwrap(), *f),
                _ => assert_eq!(got, want, "r{ri}c{ci}"),
            }
        }
    }
}

#[test]
fn xml_survives_control_characters_in_names() {
    let dir = TempRoot::new("exp-xml-ctl");
    let mut t = Table::new("t", vec![Column::new("name", ColKind::Text)]);
    t.push(vec![Cell::text("bad\u{1}name\u{8}.txt")]);
    let p = dir.join("c.xml");
    write_file(&t, Format::Xml, &p, &ExportOptions::default()).unwrap();
    let (_, rows) = readback("xml", &p); // python's parser rejects invalid XML
    assert_eq!(rows[0][0], "s:badname.txt");
}

#[test]
fn html_is_self_contained_escaped_and_matches_screen_text() {
    let dir = TempRoot::new("exp-html");
    let t = table();
    let p = export(Format::Html, &dir, "out.html");
    let (meta, rows) = readback("html", &p);
    assert_eq!(meta["DOCTYPE"], "True");
    assert_eq!(meta["CHARSET"], "True");
    assert_eq!(
        meta["EXTERNAL"], "False",
        "no network resources, scripts or links"
    );
    assert_eq!(meta["TITLE"], t.title);
    let times = all_times();
    assert_eq!(rows.len(), 1 + t.rows.len());
    let head: Vec<String> = rows[0]
        .iter()
        .map(|c| c.strip_prefix("h:").unwrap().to_string())
        .collect();
    assert_eq!(
        head,
        t.columns
            .iter()
            .map(|c| c.header.clone())
            .collect::<Vec<_>>()
    );
    for (ri, row) in t.rows.iter().enumerate() {
        for (ci, cell) in row.iter().enumerate() {
            assert_eq!(
                rows[ri + 1][ci].strip_prefix("s:").unwrap(),
                human_expect(cell, &times),
                "r{ri}c{ci}"
            );
        }
    }
    // raw file must contain the escaped form of the script text
    let raw = std::fs::read_to_string(&p).unwrap();
    assert!(raw.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!raw.contains("<script"));
}

#[test]
fn html_and_text_honour_the_unit_option() {
    let mut t = Table::new("u", vec![Column::new("size", ColKind::Bytes)]);
    t.push(vec![Cell::Bytes(1_073_741_824)]);
    for (unit, want) in [
        (UnitMode::Auto, "1.00 GB"),
        (UnitMode::Mb, "1024.00 MB"),
        (UnitMode::B, "1,073,741,824 B"),
        (UnitMode::Gb, "1.00 GB"),
    ] {
        let o = ExportOptions {
            lang: Lang::En,
            unit,
        };
        for fmt in [Format::Html, Format::Txt] {
            let s = String::from_utf8(render(&t, fmt, &o).unwrap()).unwrap();
            assert!(s.contains(want), "{fmt:?} {unit:?}: expected {want}");
        }
        // machine formats are unit-independent
        let csv = String::from_utf8(render(&t, Format::Csv, &o).unwrap()).unwrap();
        assert!(csv.contains("1073741824"));
    }
}

#[test]
fn text_columns_line_up_even_with_thai_and_emoji() {
    let dir = TempRoot::new("exp-txt");
    let t = table();
    let p = export(Format::Txt, &dir, "out.txt");
    let (meta, rows) = readback("txt", &p);
    assert_eq!(meta["TITLE"], t.title);
    assert!(meta["UNDERLINE"].chars().all(|c| c == '='));
    assert!(meta.get("ROWWIDTH_OK").map(|v| v == "True").unwrap_or(true));
    let times = all_times();
    assert_eq!(rows.len(), 1 + t.rows.len());
    let head: Vec<String> = rows[0]
        .iter()
        .map(|c| c.strip_prefix("h:").unwrap().to_string())
        .collect();
    assert_eq!(
        head,
        t.columns
            .iter()
            .map(|c| c.header.clone())
            .collect::<Vec<_>>()
    );
    for (ri, row) in t.rows.iter().enumerate() {
        for (ci, cell) in row.iter().enumerate() {
            let want = human_expect(cell, &times).replace(['\r', '\n', '\t'], " ");
            assert_eq!(
                rows[ri + 1][ci].strip_prefix("s:").unwrap(),
                want.trim(),
                "r{ri}c{ci}"
            );
        }
    }
}

#[test]
fn xlsx_has_real_numbers_dates_frozen_header_and_filter() {
    let dir = TempRoot::new("exp-xlsx");
    let t = table();
    let p = export(Format::Xlsx, &dir, "out.xlsx");
    let (meta, rows) = readback("xlsx", &p);
    assert_eq!(meta["FREEZE"], "A2", "header row frozen");
    assert_eq!(meta["FILTER"], format!("A1:F{}", t.rows.len() + 1));
    assert_eq!(meta["BOLDHEAD"], "True");
    assert_eq!(meta["SHEET"], t.title, "sheet name keeps the title");
    let times = all_times();
    let head: Vec<String> = rows[0]
        .iter()
        .map(|c| c.strip_prefix("s:").unwrap().to_string())
        .collect();
    assert_eq!(head, headers_raw(&t));
    // a trailing all-empty row has no cells in the sheet at all (spreadsheets drop it)
    let stored = t.rows.len()
        - t.rows
            .iter()
            .rev()
            .take_while(|r| r.iter().all(|c| *c == Cell::Empty))
            .count();
    assert_eq!(rows.len(), 1 + stored);
    for (ri, row) in t.rows.iter().enumerate().take(stored) {
        for (ci, cell) in row.iter().enumerate() {
            let got = &rows[ri + 1][ci];
            match cell {
                Cell::Empty => assert_eq!(got, "e:", "r{ri}c{ci}"),
                Cell::Text(s) => assert_eq!(
                    got,
                    &format!("s:{s}"),
                    "r{ri}c{ci} must stay TEXT, never a formula"
                ),
                Cell::Int(n) => assert_eq!(got.parse_num(), *n as f64, "r{ri}c{ci} real number"),
                Cell::Float(f) => assert_eq!(got.parse_num(), *f, "r{ri}c{ci}"),
                Cell::Percent(p) => assert_eq!(got.parse_num(), *p, "r{ri}c{ci}"),
                Cell::Bytes(b) => assert_eq!(
                    got.parse_num(),
                    *b as f64,
                    "r{ri}c{ci} real number (size sortable)"
                ),
                Cell::Time(ts) if *ts == 0 => assert_eq!(got, "e:"),
                Cell::Time(ts) => {
                    assert_eq!(got, &format!("d:{}", times[ts]), "r{ri}c{ci} real date")
                }
            }
        }
    }
    // number formats of the first data row: int/bytes with thousands separators, time as date
    let fmts: Vec<&str> = meta["NUMFMT"].split('|').collect();
    assert_eq!(fmts[1], "#,##0");
    assert_eq!(fmts[4], "#,##0");
    assert!(fmts[5].contains("yyyy"));
}

trait ParseNum {
    fn parse_num(&self) -> f64;
}
impl ParseNum for String {
    fn parse_num(&self) -> f64 {
        self.strip_prefix("n:")
            .unwrap_or_else(|| panic!("not a number cell: {self}"))
            .parse()
            .unwrap()
    }
}

#[test]
fn tsv_for_the_clipboard_pastes_cell_by_cell() {
    let t = table();
    let tsv = to_tsv(&t);
    let lines: Vec<&str> = tsv.split("\r\n").collect();
    assert_eq!(*lines.last().unwrap(), "");
    assert_eq!(lines.len(), 1 + t.rows.len() + 1);
    // every line has exactly 5 tabs: the nasty cell (tab, newline) must not break the grid
    for l in &lines[..lines.len() - 1] {
        assert_eq!(l.matches('\t').count(), t.columns.len() - 1, "{l:?}");
    }
    assert_eq!(lines[0], headers_raw(&t).join("\t"));
    assert!(lines[3].starts_with("a,b \"q\" ;x line2 tab\t"));
}

#[test]
fn write_file_is_atomic_creates_folders_and_reports_errors() {
    let dir = TempRoot::new("exp-write");
    let t = table();
    // parent folders are created, no half-written ".part" file is left
    let p = dir.join("a/b/c/out.csv");
    write_file(&t, Format::Csv, &p, &ExportOptions::default()).unwrap();
    assert!(p.exists());
    let leftovers: Vec<_> = std::fs::read_dir(p.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(leftovers.len(), 1, "{leftovers:?}");
    // overwriting replaces the old content completely
    let mut small = Table::new("s", vec![Column::new("x", ColKind::Text)]);
    small.push(vec![Cell::text("only")]);
    write_file(&small, Format::Csv, &p, &ExportOptions::default()).unwrap();
    let (_, rows) = readback("csv", &p);
    assert_eq!(rows.len(), 2);
    // a file sits where a folder is needed -> Err, not a panic
    write_file(
        &small,
        Format::Txt,
        &dir.join("blocker"),
        &ExportOptions::default(),
    )
    .unwrap();
    assert!(write_file(
        &small,
        Format::Txt,
        &dir.join("blocker/x.txt"),
        &ExportOptions::default()
    )
    .is_err());
    // path with Thai name and long path
    let thai = dir.join("รายงาน ขนาด 😀.xlsx");
    write_file(&t, Format::Xlsx, &thai, &ExportOptions::default()).unwrap();
    assert!(thai.exists());
}

#[test]
fn format_codes_and_extensions() {
    for (code, f) in [
        ("csv", Format::Csv),
        ("CSV", Format::Csv),
        (".html", Format::Html),
        ("htm", Format::Html),
        ("txt", Format::Txt),
        ("text", Format::Txt),
        ("xml", Format::Xml),
        ("xlsx", Format::Xlsx),
        ("Excel", Format::Xlsx),
    ] {
        assert_eq!(Format::from_code(code), Some(f), "{code}");
    }
    assert_eq!(Format::from_code("pdf"), None);
    assert_eq!(Format::from_code(""), None);
    assert_eq!(
        Format::from_path(Path::new("C:\\x\\y.XLSX")),
        Some(Format::Xlsx)
    );
    assert_eq!(Format::from_path(Path::new("noext")), None);
    for f in [
        Format::Csv,
        Format::Html,
        Format::Txt,
        Format::Xml,
        Format::Xlsx,
    ] {
        assert_eq!(Format::from_code(f.ext()), Some(f));
    }
}

#[test]
fn empty_table_still_produces_valid_files() {
    let dir = TempRoot::new("exp-empty");
    let t = Table::new(
        "empty",
        vec![
            Column::new("a", ColKind::Text),
            Column::new("b", ColKind::Bytes),
        ],
    );
    for (fmt, name, mode) in [
        (Format::Csv, "e.csv", "csv"),
        (Format::Xml, "e.xml", "xml"),
        (Format::Html, "e.html", "html"),
        (Format::Txt, "e.txt", "txt"),
        (Format::Xlsx, "e.xlsx", "xlsx"),
    ] {
        let p = dir.join(name);
        write_file(&t, fmt, &p, &ExportOptions::default()).unwrap();
        let (_, rows) = readback(mode, &p);
        let data_rows = match mode {
            "xml" => rows.len(),
            _ => rows.len().saturating_sub(1),
        };
        assert_eq!(data_rows, 0, "{mode}");
    }
}
