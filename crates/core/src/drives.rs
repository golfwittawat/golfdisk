//! Drive list (T-C1): letters, kind, label, file system, serial, cluster size, capacity.

use crate::winutil::{from_wide, suppress_critical_error_dialogs, wide};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDiskFreeSpaceW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Cdrom,
    Ram,
    Unknown,
}

impl DriveKind {
    fn from_win(t: u32) -> DriveKind {
        match t {
            2 => DriveKind::Removable,
            3 => DriveKind::Fixed,
            4 => DriveKind::Network,
            5 => DriveKind::Cdrom,
            6 => DriveKind::Ram,
            _ => DriveKind::Unknown,
        }
    }

    /// i18n key for the kind name.
    pub fn i18n_key(self) -> &'static str {
        match self {
            DriveKind::Fixed => "drive.type.fixed",
            DriveKind::Removable => "drive.type.removable",
            DriveKind::Network => "drive.type.network",
            DriveKind::Cdrom => "drive.type.cdrom",
            DriveKind::Ram => "drive.type.ram",
            DriveKind::Unknown => "drive.type.unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    pub letter: char,
    /// `C:\`
    pub root: String,
    pub kind: DriveKind,
    /// false when no media / unreachable: only `letter`, `root`, `kind` are meaningful.
    pub ready: bool,
    pub label: String,
    pub fs: String,
    pub serial: u32,
    /// Allocation unit in bytes (0 if unknown).
    pub cluster_size: u32,
    pub total: u64,
    /// Total free bytes on the volume (not quota-limited).
    pub free: u64,
}

impl Drive {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }

    /// Used share in percent, 0 when unknown.
    pub fn used_pct(&self) -> f64 {
        crate::units::percent(self.used(), self.total)
    }

    /// `XXXX-XXXX`
    pub fn serial_text(&self) -> String {
        format_serial(self.serial)
    }
}

pub fn format_serial(s: u32) -> String {
    format!("{:04X}-{:04X}", s >> 16, s & 0xFFFF)
}

/// How long `list_drives` waits for slow (network) drives before reporting them as not ready.
pub const LIST_TIMEOUT: Duration = Duration::from_secs(4);

/// Every drive letter present on the machine, in letter order.
/// Never fails or hangs: drives that are not ready, or that do not answer within
/// `LIST_TIMEOUT` (dead network shares), come back with `ready == false`.
pub fn list_drives() -> Vec<Drive> {
    list_drives_timeout(LIST_TIMEOUT)
}

pub fn list_drives_timeout(timeout: Duration) -> Vec<Drive> {
    suppress_critical_error_dialogs();
    // SAFETY: no arguments.
    let mask = unsafe { GetLogicalDrives() };
    let letters: Vec<char> = (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| (b'A' + i) as char)
        .collect();

    // One thread per drive: a dead share blocks only its own thread.
    let (tx, rx) = mpsc::channel();
    for &l in &letters {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(drive_info(l));
        });
    }
    drop(tx);

    let deadline = Instant::now() + timeout;
    let mut got: Vec<Drive> = Vec::with_capacity(letters.len());
    while got.len() < letters.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(d) => got.push(d),
            Err(_) => break,
        }
    }
    for &l in &letters {
        if !got.iter().any(|d| d.letter == l) {
            got.push(placeholder(l));
        }
    }
    got.sort_by_key(|d| d.letter);
    got
}

/// Not-ready entry that only knows the kind (GetDriveTypeW never touches the network).
fn placeholder(letter: char) -> Drive {
    let root = format!("{letter}:\\");
    let w = wide(&root);
    // SAFETY: NUL-terminated buffer outlives the call.
    let kind = DriveKind::from_win(unsafe { GetDriveTypeW(PCWSTR(w.as_ptr())) });
    Drive {
        letter,
        root,
        kind,
        ready: false,
        label: String::new(),
        fs: String::new(),
        serial: 0,
        cluster_size: 0,
        total: 0,
        free: 0,
    }
}

/// Info for one letter. Works for letters that do not exist too (kind Unknown, not ready).
pub fn drive_info(letter: char) -> Drive {
    suppress_critical_error_dialogs();
    let letter = letter.to_ascii_uppercase();
    let w = wide(format!("{letter}:\\"));
    let p = PCWSTR(w.as_ptr());

    let mut d = placeholder(letter);
    let mut label = [0u16; 261];
    let mut fs = [0u16; 261];
    let mut serial = 0u32;
    // SAFETY: buffers and out-pointers are valid for the duration of the call.
    let vol = unsafe {
        GetVolumeInformationW(
            p,
            Some(&mut label),
            Some(&mut serial),
            None,
            None,
            Some(&mut fs),
        )
    };
    if vol.is_err() {
        return d;
    }
    d.label = from_wide(&label);
    d.fs = from_wide(&fs);
    d.serial = serial;

    let (mut total, mut free) = (0u64, 0u64);
    // SAFETY: out-pointers valid for the call.
    let sp = unsafe { GetDiskFreeSpaceExW(p, None, Some(&mut total), Some(&mut free)) };
    if sp.is_err() {
        return d;
    }
    d.total = total;
    d.free = free;
    d.ready = true;

    let (mut spc, mut bps) = (0u32, 0u32);
    // SAFETY: out-pointers valid for the call.
    let ok = unsafe { GetDiskFreeSpaceW(p, Some(&mut spc), Some(&mut bps), None, None) };
    if ok.is_ok() {
        d.cluster_size = spc.saturating_mul(bps);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_format() {
        assert_eq!(format_serial(0x1A2B3C4D), "1A2B-3C4D");
        assert_eq!(format_serial(0), "0000-0000");
        assert_eq!(format_serial(0x0000FFFF), "0000-FFFF");
    }

    #[test]
    fn kind_mapping() {
        assert_eq!(DriveKind::from_win(3), DriveKind::Fixed);
        assert_eq!(DriveKind::from_win(4), DriveKind::Network);
        assert_eq!(DriveKind::from_win(0), DriveKind::Unknown);
        assert_eq!(DriveKind::from_win(1), DriveKind::Unknown);
    }

    #[test]
    fn system_drive_is_listed_and_sane() {
        let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let letter = sys.chars().next().unwrap().to_ascii_uppercase();
        let drives = list_drives();
        let c = drives
            .iter()
            .find(|d| d.letter == letter)
            .expect("system drive");
        assert!(c.ready);
        assert_eq!(c.kind, DriveKind::Fixed);
        assert_eq!(c.fs, "NTFS");
        assert!(c.total > 1 << 30);
        assert!(c.free <= c.total);
        assert!(c.cluster_size.is_power_of_two());
        assert!(c.used_pct() > 0.0 && c.used_pct() <= 100.0);
        // sorted by letter, no duplicates
        assert!(drives.windows(2).all(|w| w[0].letter < w[1].letter));
    }

    /// Acceptance criterion T-C1: capacity equal to the byte, free within 1% of Get-Volume.
    #[test]
    fn matches_get_volume() {
        let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let letter = sys.chars().next().unwrap().to_ascii_uppercase();
        let ps = format!(
            "$v = Get-Volume -DriveLetter {letter}; \"$($v.Size) $($v.SizeRemaining) $($v.FileSystemLabel)\""
        );
        let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .output()
        else {
            return; // no PowerShell: nothing to compare against
        };
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let mut it = text.split_whitespace();
        let (Some(size), Some(rem)) = (it.next(), it.next()) else {
            return;
        };
        let (size, rem): (u64, u64) = (size.parse().unwrap(), rem.parse().unwrap());
        let d = drive_info(letter);
        assert_eq!(d.total, size, "capacity must match to the byte");
        let diff = d.free.abs_diff(rem) as f64 / size as f64;
        assert!(diff < 0.01, "free differs by {:.3}%", diff * 100.0);
    }

    #[test]
    fn dead_shares_do_not_block_listing() {
        let t = Instant::now();
        let drives = list_drives_timeout(Duration::from_millis(1500));
        assert!(t.elapsed() < Duration::from_secs(3), "listing blocked");
        assert!(!drives.is_empty());
    }

    #[test]
    fn missing_letter_does_not_fail() {
        let drives = list_drives();
        let free = (b'A'..=b'Z')
            .map(|b| b as char)
            .rev()
            .find(|l| !drives.iter().any(|d| d.letter == *l));
        if let Some(l) = free {
            let d = drive_info(l);
            assert!(!d.ready);
            assert_eq!(d.total, 0);
        }
    }

    #[test]
    fn not_ready_drives_do_not_break_listing() {
        // CD/DVD or empty card readers return ready == false but still appear.
        for d in list_drives() {
            if !d.ready {
                assert_eq!(d.total, 0);
            }
        }
    }
}
