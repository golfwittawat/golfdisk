//! GolfDisk core: disk scanning, filtering, stats, duplicates, file ops, export.
//! No UI code lives here. Windows only (see docs/adr/0001).

pub mod category;
#[cfg(windows)]
pub mod drives;
pub mod dupes;
#[cfg(windows)]
pub mod export;
pub mod filter;
pub mod i18n;
mod i18n_strings;
#[cfg(windows)]
pub mod netdrive;
#[cfg(windows)]
pub mod ops;
#[cfg(windows)]
pub mod scan;
pub mod settings;
pub mod stats;
#[cfg(windows)]
pub mod timefmt;
pub mod units;
#[cfg(windows)]
pub(crate) mod winutil;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod review_tests;

/// Tests that read or change drive letters (net use, subst) take this lock, so a parallel test
/// never sees a letter another test mapped for a moment.
#[cfg(test)]
pub(crate) fn drive_letter_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
