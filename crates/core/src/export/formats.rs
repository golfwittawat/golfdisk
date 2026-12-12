//! The six renderers. `Cell` -> text rules live here so every format agrees.

use super::{Cell, ExportError, ExportOptions, Table};
use crate::timefmt::{format_time_full, local_time};
use crate::units::{format_size, group_digits};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};

/// Value as machine-readable text (CSV, XML, TSV).
fn raw(c: &Cell) -> String {
    match c {
        Cell::Empty => String::new(),
        Cell::Text(s) => s.clone(),
        Cell::Int(n) => n.to_string(),
        Cell::Float(f) => format!("{f}"),
        Cell::Percent(p) => format!("{p:.2}"),
        Cell::Bytes(b) => b.to_string(),
        Cell::Time(t) => format_time_full(*t),
    }
}

/// Value as people read it on screen (HTML, text).
fn human(c: &Cell, o: &ExportOptions) -> String {
    match c {
        Cell::Empty => String::new(),
        Cell::Text(s) => s.clone(),
        Cell::Int(n) => {
            if *n < 0 {
                format!("-{}", group_digits(n.unsigned_abs()))
            } else {
                group_digits(*n as u64)
            }
        }
        Cell::Float(f) => format!("{f:.2}"),
        Cell::Percent(p) => format!("{p:.1}%"),
        Cell::Bytes(b) => format_size(*b, o.unit),
        Cell::Time(t) => format_time_full(*t),
    }
}

/// A spreadsheet would run a text cell that starts with one of these as a formula.
fn defuse(s: &str) -> String {
    match s.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{s}"),
        _ => s.to_string(),
    }
}

fn raw_cell_text(c: &Cell) -> String {
    match c {
        Cell::Text(s) => defuse(s),
        other => raw(other),
    }
}

pub fn csv(t: &Table) -> Result<Vec<u8>, ExportError> {
    let mut w = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(vec![0xEF, 0xBB, 0xBF]); // BOM: Excel reads UTF-8 / Thai correctly
    w.write_record(t.columns.iter().map(|c| c.raw_header()))
        .map_err(|e| ExportError::Format(e.to_string()))?;
    for r in &t.rows {
        w.write_record(r.iter().map(raw_cell_text))
            .map_err(|e| ExportError::Format(e.to_string()))?;
    }
    w.into_inner()
        .map_err(|e| ExportError::Format(e.to_string()))
}

pub fn tsv(t: &Table) -> String {
    fn clean(s: String) -> String {
        s.replace(['\t', '\r', '\n'], " ")
    }
    let mut out = String::new();
    let head: Vec<String> = t.columns.iter().map(|c| clean(c.raw_header())).collect();
    out.push_str(&head.join("\t"));
    out.push_str("\r\n");
    for r in &t.rows {
        let cells: Vec<String> = r.iter().map(|c| clean(raw_cell_text(c))).collect();
        out.push_str(&cells.join("\t"));
        out.push_str("\r\n");
    }
    out
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn html(t: &Table, o: &ExportOptions) -> String {
    let mut s = String::new();
    s.push_str("<!DOCTYPE html>\n<html lang=\"");
    s.push_str(o.lang.code());
    s.push_str("\">\n<head>\n<meta charset=\"utf-8\">\n<title>");
    s.push_str(&esc(&t.title));
    s.push_str(
        "</title>\n<style>\n\
         body{font-family:Sarabun,Tahoma,\"Segoe UI\",sans-serif;margin:24px;color:#000;background:#fff}\n\
         h1{font-size:20px;margin:0 0 4px}\n\
         .meta{color:#475569;font-size:12px;margin-bottom:14px}\n\
         table{border-collapse:collapse;font-size:13px}\n\
         th,td{border:1px solid #e2e8f0;padding:5px 10px;text-align:left;white-space:nowrap}\n\
         th{background:#f8fafc;color:#475569;font-weight:600}\n\
         td.n,th.n{text-align:right;font-variant-numeric:tabular-nums}\n\
         tr:nth-child(even) td{background:#fafcfe}\n\
         </style>\n</head>\n<body>\n<h1>",
    );
    s.push_str(&esc(&t.title));
    s.push_str("</h1>\n<div class=\"meta\">GolfDisk ");
    s.push_str(crate::VERSION);
    s.push_str(" · ");
    s.push_str(&t.rows.len().to_string());
    s.push_str(" rows</div>\n<table>\n<thead><tr>");
    for c in &t.columns {
        s.push_str(if c.right_aligned() {
            "<th class=\"n\">"
        } else {
            "<th>"
        });
        s.push_str(&esc(&c.header));
        s.push_str("</th>");
    }
    s.push_str("</tr></thead>\n<tbody>\n");
    for r in &t.rows {
        s.push_str("<tr>");
        for (i, c) in r.iter().enumerate() {
            let right = t.columns.get(i).is_some_and(|c| c.right_aligned());
            s.push_str(if right { "<td class=\"n\">" } else { "<td>" });
            s.push_str(&esc(&human(c, o)));
            s.push_str("</td>");
        }
        s.push_str("</tr>\n");
    }
    s.push_str("</tbody>\n</table>\n</body>\n</html>\n");
    s
}

/// Terminal width of a string: Thai combining marks take no space, emoji/CJK take two.
pub fn display_width(s: &str) -> usize {
    s.chars()
        .map(|c| match c as u32 {
            0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E => 0,
            0x0300..=0x036F | 0x200B..=0x200D | 0xFE00..=0xFE0F => 0,
            0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF => 2,
            0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF => 2,
            _ => 1,
        })
        .sum()
}

fn pad(s: &str, width: usize, right: bool) -> String {
    let w = display_width(s);
    let fill = " ".repeat(width.saturating_sub(w));
    if right {
        format!("{fill}{s}")
    } else {
        format!("{s}{fill}")
    }
}

pub fn txt(t: &Table, o: &ExportOptions) -> String {
    let cells: Vec<Vec<String>> = t
        .rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| human(c, o).replace(['\r', '\n', '\t'], " "))
                .collect()
        })
        .collect();
    let mut widths: Vec<usize> = t.columns.iter().map(|c| display_width(&c.header)).collect();
    for r in &cells {
        for (i, c) in r.iter().enumerate() {
            if let Some(w) = widths.get_mut(i) {
                *w = (*w).max(display_width(c));
            }
        }
    }
    let line = |cols: Vec<String>| -> String {
        let mut l = cols.join("  ");
        while l.ends_with(' ') {
            l.pop();
        }
        l.push('\n');
        l
    };
    let mut out = String::new();
    out.push_str(&t.title);
    out.push('\n');
    out.push_str(&"=".repeat(display_width(&t.title).max(1)));
    out.push('\n');
    out.push_str(&line(
        t.columns
            .iter()
            .enumerate()
            .map(|(i, c)| pad(&c.header, widths[i], c.right_aligned()))
            .collect(),
    ));
    out.push_str(&line(widths.iter().map(|w| "-".repeat(*w)).collect()));
    for r in &cells {
        out.push_str(&line(
            r.iter()
                .enumerate()
                .map(|(i, c)| pad(c, widths[i], t.columns[i].right_aligned()))
                .collect(),
        ));
    }
    out
}

/// XML 1.0 forbids most control characters.
fn xml_safe(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            matches!(c, '\t' | '\n' | '\r')
                || (c as u32) >= 0x20 && c != '\u{FFFE}' && c != '\u{FFFF}'
        })
        .collect()
}

pub fn xml(t: &Table) -> Result<Vec<u8>, ExportError> {
    use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
    use quick_xml::Writer;
    let err = |e: std::io::Error| ExportError::Format(e.to_string());
    let mut w = Writer::new_with_indent(Vec::new(), b' ', 2);
    w.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))
        .map_err(err)?;
    let mut root = BytesStart::new("table");
    root.push_attribute(("title", xml_safe(&t.title).as_str()));
    root.push_attribute(("generator", format!("GolfDisk {}", crate::VERSION).as_str()));
    w.write_event(Event::Start(root)).map_err(err)?;
    for r in &t.rows {
        w.write_event(Event::Start(BytesStart::new("row")))
            .map_err(err)?;
        for (i, c) in r.iter().enumerate() {
            let col = &t.columns[i];
            let mut f = BytesStart::new("field");
            f.push_attribute(("name", xml_safe(&col.raw_header()).as_str()));
            w.write_event(Event::Start(f)).map_err(err)?;
            w.write_event(Event::Text(BytesText::new(&xml_safe(&raw(c)))))
                .map_err(err)?;
            w.write_event(Event::End(BytesEnd::new("field")))
                .map_err(err)?;
        }
        w.write_event(Event::End(BytesEnd::new("row")))
            .map_err(err)?;
    }
    w.write_event(Event::End(BytesEnd::new("table")))
        .map_err(err)?;
    let mut out = w.into_inner();
    out.push(b'\n');
    Ok(out)
}

fn sheet_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| if "[]:*?/\\".contains(c) { ' ' } else { c })
        .collect();
    let mut s: String = cleaned.trim().chars().take(31).collect();
    if s.is_empty() || s.starts_with('\'') || s.ends_with('\'') {
        s = "GolfDisk".into();
    }
    s
}

pub fn xlsx(t: &Table) -> Result<Vec<u8>, ExportError> {
    let err = |e: rust_xlsxwriter::XlsxError| ExportError::Format(e.to_string());
    let mut wb = Workbook::new();
    let head = Format::new().set_bold().set_background_color(0xF8FAFC);
    let int_fmt = Format::new().set_num_format("#,##0");
    let float_fmt = Format::new().set_num_format("#,##0.00");
    let pct_fmt = Format::new().set_num_format("0.0");
    let time_fmt = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");

    let ws = wb.add_worksheet();
    ws.set_name(sheet_name(&t.title)).map_err(err)?;
    let mut widths: Vec<usize> = Vec::new();
    for (c, col) in t.columns.iter().enumerate() {
        let h = col.raw_header();
        ws.write_string_with_format(0, c as u16, &h, &head)
            .map_err(err)?;
        widths.push(display_width(&h) + 2);
    }
    for (ri, r) in t.rows.iter().enumerate() {
        let row = (ri + 1) as u32;
        for (ci, cell) in r.iter().enumerate() {
            let col = ci as u16;
            let shown = match cell {
                Cell::Empty => 0,
                Cell::Text(s) => display_width(s),
                Cell::Time(_) => 19,
                other => raw(other).len() + 2,
            };
            widths[ci] = widths[ci].max(shown.min(60));
            match cell {
                Cell::Empty => {}
                Cell::Text(s) => {
                    ws.write_string(row, col, s.chars().take(32_000).collect::<String>())
                        .map_err(err)?;
                }
                Cell::Int(n) => {
                    ws.write_number_with_format(row, col, *n as f64, &int_fmt)
                        .map_err(err)?;
                }
                Cell::Bytes(b) => {
                    ws.write_number_with_format(row, col, *b as f64, &int_fmt)
                        .map_err(err)?;
                }
                Cell::Float(f) => {
                    ws.write_number_with_format(row, col, *f, &float_fmt)
                        .map_err(err)?;
                }
                Cell::Percent(p) => {
                    ws.write_number_with_format(row, col, *p, &pct_fmt)
                        .map_err(err)?;
                }
                Cell::Time(t) => {
                    if let Some(lt) = local_time(*t) {
                        let dt = ExcelDateTime::from_ymd(lt.year, lt.month as u8, lt.day as u8)
                            .and_then(|d| d.and_hms(lt.hour, lt.minute as u8, lt.second as u8))
                            .map_err(err)?;
                        ws.write_datetime_with_format(row, col, &dt, &time_fmt)
                            .map_err(err)?;
                    }
                }
            }
        }
    }
    for (c, w) in widths.iter().enumerate() {
        ws.set_column_width(c as u16, *w as f64 + 1.0)
            .map_err(err)?;
    }
    ws.set_freeze_panes(1, 0).map_err(err)?;
    if !t.columns.is_empty() {
        let last_row = t.rows.len() as u32;
        ws.autofilter(0, 0, last_row, (t.columns.len() - 1) as u16)
            .map_err(err)?;
    }
    wb.save_to_buffer().map_err(err)
}
