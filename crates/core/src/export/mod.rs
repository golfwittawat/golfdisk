//! Export (T-C8): one table model, six outputs (CSV, HTML, text, XML, Excel, clipboard).
//!
//! Machine formats (CSV, XML, Excel, clipboard) get real numbers: sizes in bytes, times as
//! date-times. Human formats (HTML, text) get the same text the user sees on screen (units, local time).

mod formats;
mod tables;

pub use tables::*;

use crate::i18n::Lang;
use crate::units::UnitMode;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Int(i64),
    /// Plain decimal number, written with 2 decimals for people.
    Float(f64),
    /// Percent value 0..100.
    Percent(f64),
    Bytes(u64),
    /// Unix seconds (0 = unknown, written empty).
    Time(i64),
}

impl Cell {
    pub fn text(s: impl Into<String>) -> Cell {
        Cell::Text(s.into())
    }
    pub fn is_numeric(&self) -> bool {
        matches!(
            self,
            Cell::Int(_) | Cell::Float(_) | Cell::Percent(_) | Cell::Bytes(_)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColKind {
    Text,
    Int,
    Float,
    Percent,
    Bytes,
    Time,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub header: String,
    pub kind: ColKind,
}

impl Column {
    pub fn new(header: impl Into<String>, kind: ColKind) -> Column {
        Column {
            header: header.into(),
            kind,
        }
    }

    pub fn right_aligned(&self) -> bool {
        matches!(
            self.kind,
            ColKind::Int | ColKind::Float | ColKind::Percent | ColKind::Bytes
        )
    }

    /// Header for machine formats: byte columns say so.
    pub(crate) fn raw_header(&self) -> String {
        if self.kind == ColKind::Bytes {
            format!("{} (byte)", self.header)
        } else {
            self.header.clone()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub title: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
}

impl Table {
    pub fn new(title: impl Into<String>, columns: Vec<Column>) -> Table {
        Table {
            title: title.into(),
            columns,
            rows: Vec::new(),
        }
    }

    /// Rows shorter than the header are padded, longer ones trimmed.
    pub fn push(&mut self, mut row: Vec<Cell>) {
        row.resize(self.columns.len(), Cell::Empty);
        self.rows.push(row);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Csv,
    Html,
    Txt,
    Xml,
    Xlsx,
}

impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Format::Csv => "csv",
            Format::Html => "html",
            Format::Txt => "txt",
            Format::Xml => "xml",
            Format::Xlsx => "xlsx",
        }
    }

    /// `csv`, `html`, `txt`, `xml`, `xlsx` (any case).
    pub fn from_code(s: &str) -> Option<Format> {
        match s
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "csv" => Some(Format::Csv),
            "html" | "htm" => Some(Format::Html),
            "txt" | "text" => Some(Format::Txt),
            "xml" => Some(Format::Xml),
            "xlsx" | "excel" => Some(Format::Xlsx),
            _ => None,
        }
    }

    pub fn from_path(p: &Path) -> Option<Format> {
        Format::from_code(p.extension()?.to_str()?)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExportOptions {
    pub lang: Lang,
    /// Unit used by the human formats (HTML, text).
    pub unit: UnitMode,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            lang: Lang::Th,
            unit: UnitMode::Auto,
        }
    }
}

#[derive(Debug)]
pub enum ExportError {
    Io(std::io::Error),
    Format(String),
    Clipboard(String),
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::Io(e) => write!(f, "{e}"),
            ExportError::Format(e) => write!(f, "{e}"),
            ExportError::Clipboard(e) => write!(f, "clipboard: {e}"),
        }
    }
}

impl std::error::Error for ExportError {}

impl From<std::io::Error> for ExportError {
    fn from(e: std::io::Error) -> Self {
        ExportError::Io(e)
    }
}

/// The whole file as bytes.
pub fn render(t: &Table, fmt: Format, o: &ExportOptions) -> Result<Vec<u8>, ExportError> {
    match fmt {
        Format::Csv => formats::csv(t),
        Format::Html => Ok(formats::html(t, o).into_bytes()),
        Format::Txt => Ok(formats::txt(t, o).into_bytes()),
        Format::Xml => formats::xml(t),
        Format::Xlsx => formats::xlsx(t),
    }
}

/// Write to `path`. Parent folders are created; the file appears whole or not at all.
pub fn write_file(
    t: &Table,
    fmt: Format,
    path: &Path,
    o: &ExportOptions,
) -> Result<(), ExportError> {
    let bytes = render(t, fmt, o)?;
    if let Some(d) = path.parent() {
        if !d.as_os_str().is_empty() {
            std::fs::create_dir_all(d)?;
        }
    }
    let tmp = path.with_extension(format!("{}.part", fmt.ext()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Tab-separated text (pastes into Excel cell by cell).
pub fn to_tsv(t: &Table) -> String {
    formats::tsv(t)
}

/// Put the table on the clipboard as TSV.
pub fn to_clipboard(t: &Table) -> Result<(), ExportError> {
    let mut cb = arboard::Clipboard::new().map_err(|e| ExportError::Clipboard(e.to_string()))?;
    cb.set_text(to_tsv(t))
        .map_err(|e| ExportError::Clipboard(e.to_string()))
}

#[cfg(test)]
mod tests;
