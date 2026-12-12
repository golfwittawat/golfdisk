use super::*;
use crate::filter::Filter;
use crate::scan::{scan_blocking, ScanOptions};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn sample() -> Table {
    let mut t = Table::new(
        "รายงานไฟล์",
        vec![
            Column::new("ชื่อ", ColKind::Text),
            Column::new("ขนาด", ColKind::Bytes),
            Column::new("จำนวน", ColKind::Int),
            Column::new("%", ColKind::Percent),
            Column::new("แก้ไข", ColKind::Time),
        ],
    );
    t.push(vec![
        Cell::text("รายงาน ปี 2569.docx"),
        Cell::Bytes(1_536),
        Cell::Int(1234567),
        Cell::Percent(12.345),
        Cell::Time(1_700_000_000),
    ]);
    t.push(vec![
        Cell::text("a,b \"quoted\"\nnew line.txt"),
        Cell::Bytes(0),
        Cell::Int(-5),
        Cell::Percent(100.0),
        Cell::Time(0),
    ]);
    t.push(vec![
        Cell::text("=HYPERLINK(\"http://evil\")"),
        Cell::Bytes(5 * 1024 * 1024 * 1024),
        Cell::Int(0),
        Cell::Percent(0.0),
        Cell::Empty,
    ]);
    t.push(vec![Cell::text("<script>alert(1)</script> & co")]);
    t
}

fn opts() -> ExportOptions {
    ExportOptions {
        lang: Lang::Th,
        unit: UnitMode::Auto,
    }
}

#[test]
fn csv_has_bom_raw_numbers_and_safe_text() {
    let bytes = render(&sample(), Format::Csv, &opts()).unwrap();
    assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
    let mut rd = csv::ReaderBuilder::new().from_reader(&bytes[3..]);
    let head: Vec<String> = rd.headers().unwrap().iter().map(String::from).collect();
    assert_eq!(head, ["ชื่อ", "ขนาด (byte)", "จำนวน", "%", "แก้ไข"]);
    let rows: Vec<csv::StringRecord> = rd.records().map(|r| r.unwrap()).collect();
    assert_eq!(rows.len(), 4);
    assert_eq!(&rows[0][0], "รายงาน ปี 2569.docx");
    assert_eq!(&rows[0][1], "1536");
    assert_eq!(&rows[0][2], "1234567");
    assert_eq!(&rows[0][3], "12.35");
    assert_eq!(rows[0][4].len(), 19);
    assert_eq!(&rows[1][0], "a,b \"quoted\"\nnew line.txt");
    assert_eq!(&rows[1][2], "-5");
    assert_eq!(&rows[1][4], "");
    // text that would run as a formula is defused
    assert!(rows[2][0].starts_with("'="));
    assert_eq!(&rows[2][1], "5368709120");
    // short row padded
    assert_eq!(rows[3].len(), 5);
}

#[test]
fn html_is_self_contained_escaped_and_aligned() {
    let h = String::from_utf8(render(&sample(), Format::Html, &opts()).unwrap()).unwrap();
    assert!(h.starts_with("<!DOCTYPE html>"));
    assert!(h.contains("<meta charset=\"utf-8\">"));
    assert!(!h.contains("<script"), "text must be escaped");
    assert!(h.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; co"));
    // nothing is loaded from outside
    for bad in ["src=", "href=", "@import", "url(", "<link"] {
        assert!(!h.contains(bad), "{bad}");
    }
    assert!(h.contains("1.50 KB"));
    assert!(h.contains("5.00 GB"));
    assert!(h.contains("1,234,567"));
    assert!(h.contains("12.3%"));
    assert!(h.contains("<th class=\"n\">ขนาด</th>"));
    assert!(h.contains("<th>ชื่อ</th>"));
    assert!(h.contains("รายงาน ปี 2569.docx"));
    // unit option reaches the human formats
    let kb = ExportOptions {
        unit: UnitMode::Kb,
        ..opts()
    };
    let h = String::from_utf8(render(&sample(), Format::Html, &kb).unwrap()).unwrap();
    assert!(h.contains("1.50 KB") && h.contains("5242880.00 KB"));
}

#[test]
fn txt_columns_line_up_even_with_thai() {
    let mut t = Table::new(
        "ทดสอบ",
        vec![
            Column::new("ชื่อ", ColKind::Text),
            Column::new("ขนาด", ColKind::Bytes),
        ],
    );
    t.push(vec![Cell::text("ไฟล์ที่หนึ่ง.txt"), Cell::Bytes(1024)]);
    t.push(vec![Cell::text("b.txt"), Cell::Bytes(5 * 1024 * 1024)]);
    t.push(vec![Cell::text("กขค"), Cell::Bytes(7)]);
    let s = String::from_utf8(render(&t, Format::Txt, &opts()).unwrap()).unwrap();
    let lines: Vec<&str> = s.lines().collect();
    assert_eq!(lines[0], "ทดสอบ");
    assert!(lines[1].chars().all(|c| c == '='));
    // header + rule + 3 rows after the title block
    assert_eq!(lines.len(), 2 + 1 + 1 + 3);
    // the size column is right aligned: every row ends in the same display column
    let end = |l: &str| formats::display_width(l.trim_end());
    let w = end(lines[4]);
    for l in &lines[4..] {
        assert_eq!(end(l), w, "misaligned: {l:?}");
    }
    assert!(lines[4].ends_with("1.00 KB"));
    assert!(lines[5].ends_with("5.00 MB"));
    assert!(lines[6].ends_with("7 B"));
}

#[test]
fn display_width_rules() {
    assert_eq!(formats::display_width("abc"), 3);
    assert_eq!(formats::display_width("ก"), 1);
    assert_eq!(formats::display_width("ที่"), 1); // consonant + tone + vowel marks
    assert_eq!(formats::display_width("น้ำ"), 2);
    assert_eq!(formats::display_width("日本"), 4);
    assert_eq!(formats::display_width(""), 0);
}

#[test]
fn xml_parses_back_with_every_value() {
    let mut t = sample();
    t.push(vec![Cell::text("bad\u{1}char\u{8}.txt")]);
    let bytes = render(&t, Format::Xml, &opts()).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    use quick_xml::events::Event;
    let mut rd = quick_xml::Reader::from_str(&text);
    let (mut rows, mut fields) = (0, 0);
    let mut values: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut cur = String::new();
    loop {
        match rd.read_event().unwrap() {
            Event::Start(e) if e.name().as_ref() == b"row" => rows += 1,
            Event::Start(e) if e.name().as_ref() == b"field" => {
                fields += 1;
                cur.clear();
                for a in e.attributes().flatten() {
                    if a.key.as_ref() == b"name" {
                        names.push(a.unescape_value().unwrap().into_owned());
                    }
                }
            }
            Event::Text(tx) => cur.push_str(&tx.decode().unwrap()),
            Event::GeneralRef(r) => match r.decode().unwrap().as_ref() {
                "lt" => cur.push('<'),
                "gt" => cur.push('>'),
                "amp" => cur.push('&'),
                "quot" => cur.push('"'),
                "apos" => cur.push('\''),
                other => panic!("unexpected entity {other}"),
            },
            Event::End(e) if e.name().as_ref() == b"field" => values.push(cur.clone()),
            Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(rows, 5);
    assert_eq!(fields, 25);
    assert!(names.contains(&"ขนาด (byte)".to_string()));
    assert!(values.contains(&"รายงาน ปี 2569.docx".to_string()));
    assert!(values.contains(&"1536".to_string()));
    assert!(values.contains(&"<script>alert(1)</script> & co".to_string()));
    assert!(values.contains(&"badchar.txt".to_string()));
}

#[test]
fn tsv_is_one_line_per_row() {
    let s = to_tsv(&sample());
    let lines: Vec<&str> = s.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0].split('\t').count(), 5);
    assert!(lines[2].contains("a,b \"quoted\" new line.txt"));
    assert!(lines[3].starts_with("'="));
    assert!(lines[1].split('\t').nth(1) == Some("1536"));
}

#[test]
fn clipboard_roundtrip() {
    let Ok(mut cb) = arboard::Clipboard::new() else {
        return; // no clipboard in this session
    };
    let before = cb.get_text().ok();
    let t = sample();
    to_clipboard(&t).unwrap();
    let got = cb.get_text().unwrap();
    // put the user's text back
    if let Some(b) = before {
        let _ = cb.set_text(b);
    }
    assert_eq!(got, to_tsv(&t));
}

#[test]
fn format_names() {
    assert_eq!(Format::from_code("CSV"), Some(Format::Csv));
    assert_eq!(Format::from_code(".xlsx"), Some(Format::Xlsx));
    assert_eq!(Format::from_code("htm"), Some(Format::Html));
    assert_eq!(Format::from_code("pdf"), None);
    assert_eq!(
        Format::from_path(Path::new("C:\\x\\report.XML")),
        Some(Format::Xml)
    );
    assert_eq!(Format::from_path(Path::new("noext")), None);
}

#[test]
fn write_file_creates_folders_and_leaves_no_part_file() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("deep").join("out.csv");
    write_file(&sample(), Format::Csv, &p, &opts()).unwrap();
    assert!(p.exists());
    let left: Vec<_> = std::fs::read_dir(p.parent().unwrap())
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn xlsx_is_a_real_workbook_with_numeric_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("out.xlsx");
    write_file(&sample(), Format::Xlsx, &p, &opts()).unwrap();
    // an xlsx is a zip
    let b = std::fs::read(&p).unwrap();
    assert_eq!(&b[..2], b"PK");

    let script = r#"
import sys, openpyxl, datetime
wb = openpyxl.load_workbook(sys.argv[1])
ws = wb.active
print("title=" + ws.title)
print("freeze=" + str(ws.freeze_panes))
print("filter=" + str(ws.auto_filter.ref))
print("h=" + "|".join(str(c.value) for c in ws[1]))
print("a2=" + str(ws["A2"].value))
print("b2=" + repr(ws["B2"].value) + " " + type(ws["B2"].value).__name__)
print("c2=" + repr(ws["C2"].value))
print("d2=" + repr(ws["D2"].value))
print("e2=" + type(ws["E2"].value).__name__)
print("e3=" + repr(ws["E3"].value))
print("a4=" + str(ws["A4"].value))
print("b4=" + repr(ws["B4"].value))
print("rows=" + str(ws.max_row))
"#;
    let out = match Command::new("python")
        .args(["-X", "utf8", "-c", script])
        .arg(&p)
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
        Ok(o) => panic!("openpyxl failed: {}", String::from_utf8_lossy(&o.stderr)),
        Err(_) => return, // no python on this machine
    };
    assert!(out.contains("title=รายงานไฟล์"), "{out}");
    assert!(out.contains("freeze=A2"), "{out}");
    assert!(out.contains("filter=A1:E5"), "{out}");
    assert!(out.contains("h=ชื่อ|ขนาด (byte)|จำนวน|%|แก้ไข"), "{out}");
    assert!(out.contains("a2=รายงาน ปี 2569.docx"), "{out}");
    assert!(
        out.contains("b2=1536.0 float") || out.contains("b2=1536 int"),
        "{out}"
    );
    assert!(out.contains("c2=1234567"), "{out}");
    assert!(out.contains("d2=12.345"), "{out}");
    assert!(out.contains("e2=datetime"), "{out}");
    assert!(out.contains("e3=None"), "{out}");
    // the formula-looking text stays a plain string in Excel
    assert!(out.contains("a4==HYPERLINK"), "{out}");
    assert!(out.contains("b4=5368709120"), "{out}");
    assert!(out.contains("rows=5"), "{out}");
}

#[test]
fn sheet_names_are_valid() {
    assert!(formats::xlsx(&Table::new("a/b:c*?[x]", vec![])).is_ok());
    let long = "ข".repeat(80);
    assert!(formats::xlsx(&Table::new(long, vec![])).is_ok());
    assert!(formats::xlsx(&Table::new("", vec![])).is_ok());
}

fn mk(p: &Path, n: usize) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, vec![3u8; n]).unwrap();
}

#[test]
fn page_tables_match_core_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    mk(&r.join("a/x.jpg"), 4000);
    mk(&r.join("a/y.txt"), 100);
    mk(&r.join("b/z.jpg"), 9000);
    mk(&r.join("top.bin"), 50);
    let tree = scan_blocking(
        r,
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();

    let ft = folders_table(&tree, 0, 1, Lang::En);
    assert_eq!(ft.title, "Folder sizes");
    assert_eq!(ft.columns[1].kind, ColKind::Bytes);
    // b (9000), a (4100), then "(files in this folder)" (50)
    assert_eq!(ft.rows.len(), 3);
    assert_eq!(ft.rows[0][0], Cell::text("b"));
    assert_eq!(ft.rows[0][1], Cell::Bytes(9000));
    assert_eq!(ft.rows[1][1], Cell::Bytes(4100));
    assert_eq!(ft.rows[2][0], Cell::text("(files in this folder)"));
    assert_eq!(ft.rows[2][1], Cell::Bytes(50));
    let Cell::Percent(p) = ft.rows[0][5] else {
        panic!()
    };
    assert!((p - 9000.0 * 100.0 / 13150.0).abs() < 1e-9);
    // depth 2 adds the contents of each folder, indented
    let deep = folders_table(&tree, 0, 2, Lang::En);
    assert!(deep.rows.len() > ft.rows.len());
    assert!(matches!(&deep.rows[1][0], Cell::Text(s) if s.starts_with("  ")));

    let ids = crate::filter::search(&tree, 0, &Filter::default());
    let files = files_table(&tree, &ids, Lang::Th);
    assert_eq!(files.rows.len(), 4);
    let total: u64 = files
        .rows
        .iter()
        .map(|r| match r[2] {
            Cell::Bytes(b) => b,
            _ => 0,
        })
        .sum();
    assert_eq!(total, 13150);

    let st = crate::stats::analyze(&tree, 0, &Filter::default(), 3);
    let tt = types_table(&st.types, Lang::En);
    assert_eq!(tt.rows.len(), st.types.len());
    assert_eq!(tt.rows[0][0], Cell::text("jpg"));
    assert_eq!(tt.rows[0][1], Cell::text("Images"));
    assert_eq!(tt.rows[0][2], Cell::Int(2));
    let noext = types_table(
        &[crate::stats::TypeRow {
            ext: String::new(),
            category: crate::category::Category::Other,
            count: 1,
            size: 1,
            allocated: 4096,
        }],
        Lang::Th,
    );
    assert_eq!(noext.rows[0][0], Cell::text("(ไม่มีนามสกุล)"));
    assert_eq!(categories_table(&st.categories, Lang::En).rows.len(), 8);
    let sz = sizes_table(&st.sizes, Lang::En);
    assert_eq!(sz.rows.len(), 14);
    assert_eq!(sz.rows[0][0], Cell::text("0 B"));

    // every table renders in every format
    for t in [&ft, &files, &tt, &sz] {
        for f in [
            Format::Csv,
            Format::Html,
            Format::Txt,
            Format::Xml,
            Format::Xlsx,
        ] {
            let b = render(t, f, &opts()).unwrap();
            assert!(!b.is_empty());
        }
    }
}

#[test]
fn drive_dup_and_network_tables() {
    let drives = crate::drives::list_drives();
    let t = drives_table(&drives, Lang::En);
    assert_eq!(t.rows.len(), drives.len());
    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let row = t
        .rows
        .iter()
        .find(|r| r[0] == Cell::text(sys.to_uppercase()))
        .expect("system drive row");
    assert!(matches!(row[4], Cell::Bytes(b) if b > 1 << 30));
    assert!(matches!(row[7], Cell::Percent(p) if p > 0.0 && p <= 100.0));

    let n = network_table(&crate::netdrive::list_net_drives(), Lang::Th);
    assert_eq!(n.columns.len(), 4);

    let dir = tempfile::tempdir().unwrap();
    mk(&dir.path().join("a/f.bin"), 300);
    mk(&dir.path().join("b/f.bin"), 300);
    let tree = scan_blocking(
        dir.path(),
        &ScanOptions::default(),
        &Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .unwrap();
    let srcs = [crate::dupes::DupSource {
        tree: Arc::new(tree),
        scope: 0,
    }];
    let res = crate::dupes::find_duplicates(
        &srcs,
        &Filter::default(),
        &crate::dupes::DupCriteria::default(),
        &crate::dupes::DupOptions::default(),
        &AtomicBool::new(false),
        &crate::dupes::DupMeter::default(),
    )
    .unwrap();
    let dt = dups_table(&res, &srcs, Lang::En);
    assert_eq!(dt.rows.len(), 2);
    let kept = dt.rows.iter().filter(|r| r[1] == Cell::text("✓")).count();
    assert_eq!(kept, 1);
}
