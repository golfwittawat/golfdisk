//! Command line (T-U8). Read and export only: there is no delete/move/copy switch.
//!
//! Exit codes: 0 ok, 2 bad arguments, 3 path not found.

use crate::app::Page;
use clap::{Parser, ValueEnum};
use golfdisk_core::i18n::Lang;
use golfdisk_core::settings::Theme;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum PageArg {
    Drives,
    Folders,
    Search,
    Types,
    Sizes,
    Dups,
    Network,
    About,
}

impl PageArg {
    pub fn page(self) -> Page {
        match self {
            PageArg::Drives => Page::Drives,
            PageArg::Folders => Page::Folders,
            PageArg::Search => Page::Search,
            PageArg::Types => Page::Types,
            PageArg::Sizes => Page::Sizes,
            PageArg::Dups => Page::Dups,
            PageArg::Network => Page::Network,
            PageArg::About => Page::About,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ExportArg {
    Csv,
    Html,
    Txt,
    Xml,
    Xlsx,
    Clip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum LangArg {
    Th,
    En,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ThemeArg {
    Light,
    Dark,
}

/// GolfDisk: disk space viewer. With no switches the window opens.
#[derive(Parser, Debug)]
#[command(name = "GolfDisk", version, about, long_about = None)]
pub struct Cli {
    /// Folder or drive to scan (e.g. D:\ or D:\Photo-IT)
    #[arg(long, value_name = "PATH")]
    pub scan: Option<String>,
    /// Page to show or export (default: drives for the window, folders for --export)
    #[arg(long, value_enum)]
    pub page: Option<PageArg>,
    /// Write the page as a file (no window opens)
    #[arg(long, value_enum)]
    pub export: Option<ExportArg>,
    /// Output file for --export (not needed for clip)
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
    /// Keep only the biggest N rows
    #[arg(long, value_name = "N")]
    pub top: Option<usize>,
    /// Language of headers and text
    #[arg(long, value_enum)]
    pub lang: Option<LangArg>,
    /// Color theme of the window
    #[arg(long, value_enum)]
    pub theme: Option<ThemeArg>,
    /// Save a picture of the window and quit (visual checks)
    #[arg(long, value_name = "PNG", hide = true)]
    pub shot: Option<PathBuf>,
    /// Run the duplicate search after the scan (visual checks)
    #[arg(long, hide = true)]
    pub find_dups: bool,
    /// Open the delete pop-up for ticked duplicates (test builds only)
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub delete_dups: bool,
    /// Confirm pop-ups by itself (test builds only)
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub yes: bool,
    /// Test builds: act on all files of the search page: delete | move | copy
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_op: Option<String>,
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_dest: Option<String>,
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_folder: Option<String>,
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_verify_out: Option<PathBuf>,
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_permanent: bool,
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_export_fmt: Option<usize>,
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_export_out: Option<PathBuf>,
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_net_map: Option<String>,
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_net_disconnect: Option<char>,
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_bench: Option<String>,
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true)]
    pub th_bench_out: Option<PathBuf>,
    /// Start with this wildcard filter, e.g. *.rs (visual checks)
    #[arg(long, value_name = "PATTERN", hide = true)]
    pub wild: Option<String>,
    /// Start with this minimum size in MB (visual checks)
    #[arg(long, value_name = "MB", hide = true)]
    pub min_mb: Option<String>,
    /// Open a pop-up at start (visual checks)
    #[arg(long, value_name = "NAME", hide = true)]
    pub popup: Option<String>,
}

impl Cli {
    pub fn lang(&self) -> Option<Lang> {
        self.lang.map(|l| match l {
            LangArg::Th => Lang::Th,
            LangArg::En => Lang::En,
        })
    }

    pub fn theme(&self) -> Option<Theme> {
        self.theme.map(|t| match t {
            ThemeArg::Light => Theme::Light,
            ThemeArg::Dark => Theme::Dark,
        })
    }

    /// True when any switch is present (a console is useful for messages).
    pub fn has_args() -> bool {
        std::env::args_os().nth(1).is_some()
    }
}

/// The exe is a Windows-subsystem program (no console window, and no standard handles when
/// started from a shell). When a parent console exists, join it and point stdout/stderr at it,
/// so `--help`, `--version` and errors print. Output that is already redirected (a pipe or
/// file) is left alone. Double-click has no parent console, so nothing opens.
pub fn attach_parent_console() {
    use windows::core::w;
    use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Console::{
        AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
        STD_OUTPUT_HANDLE,
    };
    // SAFETY: plain Win32 calls; every failure just leaves the handles as they were.
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS).is_err() {
            return;
        }
        for which in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let cur = GetStdHandle(which).unwrap_or(HANDLE(std::ptr::null_mut()));
            if !cur.is_invalid() && !cur.0.is_null() {
                continue; // redirected: keep it
            }
            if let Ok(h) = CreateFileW(
                w!("CONOUT$"),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            ) {
                let _ = SetStdHandle(which, h);
            }
        }
    }
}

/// Headless export (`--export`).
pub fn run_headless(cli: &Cli) -> i32 {
    crate::headless::run(cli)
}
