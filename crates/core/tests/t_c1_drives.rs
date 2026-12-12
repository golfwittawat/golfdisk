//! T-Q2 for T-C1: compare with Windows' own view (Win32_LogicalDisk via PowerShell) on this machine.
#![cfg(windows)]

use golfdisk_core::drives::{
    drive_info, format_serial, list_drives, list_drives_timeout, DriveKind,
};
use std::process::Command;
use std::time::{Duration, Instant};

/// One line per fixed local disk: `C|Size|FreeSpace|FileSystem|SerialHex|VolumeName`
fn win_logical_disks() -> Vec<Vec<String>> {
    let script = "Get-CimInstance Win32_LogicalDisk | ForEach-Object { \
        '{0}|{1}|{2}|{3}|{4}|{5}|{6}' -f $_.DeviceID.Substring(0,1), $_.DriveType, $_.Size, $_.FreeSpace, $_.FileSystem, $_.VolumeSerialNumber, $_.VolumeName }";
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .expect("powershell");
    assert!(out.status.success(), "powershell failed");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.trim().split('|').map(String::from).collect())
        .collect()
}

#[test]
fn drive_list_matches_windows() {
    // Another process may map or unmap a network drive while we compare: accept a list that equals
    // what Windows reported just before or just after, and retry a few times.
    let letters = |rows: &[Vec<String>]| {
        let mut v: Vec<char> = rows.iter().map(|r| r[0].chars().next().unwrap()).collect();
        v.sort();
        v
    };
    let mut last = String::new();
    for _ in 0..5 {
        let before = letters(&win_logical_disks());
        let ours = list_drives();
        let after = letters(&win_logical_disks());
        let mut a: Vec<char> = ours.iter().map(|d| d.letter).collect();
        assert!(ours.iter().all(|d| d.root == format!("{}:\\", d.letter)));
        let sorted_already = {
            let mut s = a.clone();
            s.sort();
            s == a
        };
        assert!(sorted_already, "list_drives not in letter order");
        a.sort();
        if a == before || a == after {
            return;
        }
        last = format!("ours {a:?} vs windows before {before:?} / after {after:?}");
    }
    panic!("drive letters differ: {last}");
}

#[test]
fn ready_fixed_drives_match_win32_logical_disk() {
    let mut checked = 0;
    for r in win_logical_disks() {
        let letter = r[0].chars().next().unwrap();
        let (kind, size, free) = (&r[1], &r[2], &r[3]);
        if kind != "3" || size.is_empty() {
            continue; // fixed, ready disks only
        }
        let d = drive_info(letter);
        assert!(d.ready, "{letter}: should be ready");
        assert_eq!(d.kind, DriveKind::Fixed, "{letter} kind");
        let size: u64 = size.parse().unwrap();
        let free: u64 = free.parse().unwrap();
        assert_eq!(d.total, size, "{letter} capacity must match to the byte");
        let tol = (size / 100).max(64 * 1024 * 1024); // 1% of volume or 64 MB: free space moves while we run
        assert!(
            d.free.abs_diff(free) <= tol,
            "{letter} free {} vs {}",
            d.free,
            free
        );
        assert!(d.free <= d.total);
        assert_eq!(d.used(), d.total - d.free);
        assert_eq!(d.fs, r[4], "{letter} fs");
        let serial = u32::from_str_radix(&r[5], 16).expect("serial hex");
        assert_eq!(d.serial, serial, "{letter} serial");
        assert_eq!(
            format_serial(serial),
            format!("{}-{}", &r[5][..4], &r[5][4..]),
            "{letter} serial text"
        );
        assert_eq!(
            d.label,
            r.get(6).cloned().unwrap_or_default(),
            "{letter} label"
        );
        assert!(
            d.cluster_size >= 512 && d.cluster_size.is_power_of_two(),
            "{letter} cluster {}",
            d.cluster_size
        );
        assert!((0.0..=100.0).contains(&d.used_pct()));
        checked += 1;
    }
    assert!(checked >= 1, "no fixed drive to compare");
}

#[test]
fn cluster_size_matches_fsutil_when_allowed() {
    // fsutil needs admin; skip quietly if denied. Uses `fsutil fsinfo ntfsinfo`.
    let out = Command::new("fsutil")
        .args(["fsinfo", "ntfsinfo", "C:"])
        .output()
        .expect("fsutil");
    let text = String::from_utf8_lossy(&out.stdout);
    let Some(line) = text.lines().find(|l| l.contains("Bytes Per Cluster")) else {
        eprintln!("SKIP: fsutil not permitted (needs admin)");
        return;
    };
    let n: u32 = line
        .split(':')
        .next_back()
        .unwrap()
        .split('(')
        .next()
        .unwrap()
        .trim()
        .trim_start_matches("0x")
        .parse()
        .or_else(|_| {
            u32::from_str_radix(
                line.split(':')
                    .next_back()
                    .unwrap()
                    .trim()
                    .trim_start_matches("0x"),
                16,
            )
        })
        .unwrap();
    assert_eq!(drive_info('C').cluster_size, n);
}

#[test]
fn nonexistent_letters_do_not_fail() {
    let present: Vec<char> = list_drives().iter().map(|d| d.letter).collect();
    let mut tried = 0;
    for l in ('A'..='Z').rev() {
        if present.contains(&l) {
            continue;
        }
        let d = drive_info(l);
        assert!(!d.ready, "{l}");
        assert_eq!(d.kind, DriveKind::Unknown, "{l}");
        assert_eq!(d.total, 0);
        tried += 1;
        if tried == 3 {
            break;
        }
    }
    // lowercase input is accepted
    assert_eq!(drive_info('c').letter, 'C');
}

#[test]
fn listing_is_bounded_in_time() {
    let t = Instant::now();
    let _ = list_drives_timeout(Duration::from_millis(500));
    assert!(
        t.elapsed() < Duration::from_secs(8),
        "list took {:?}",
        t.elapsed()
    );
}

#[test]
fn serial_format_is_two_hex_groups() {
    assert_eq!(format_serial(0), "0000-0000");
    assert_eq!(format_serial(0xDEADBEEF), "DEAD-BEEF");
    assert_eq!(format_serial(0x0001_00FF), "0001-00FF");
}
