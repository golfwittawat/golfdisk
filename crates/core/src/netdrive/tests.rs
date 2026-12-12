use super::*;
use crate::drives::drive_info;
use std::process::Command;

/// A letter safe to map and unmap in a test: free per `free_letters()` AND no saved connection
/// in the registry AND not in `net use`. Tests may only disconnect a letter they mapped themselves.
/// `nth` keeps tests that run in parallel on different letters.
fn test_letter(nth: usize) -> char {
    let mut skip = nth;
    for l in free_letters() {
        let key = format!("HKCU\\Network\\{l}");
        let saved = Command::new("reg")
            .args(["query", &key])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(true);
        let listed = list_net_drives().iter().any(|d| d.letter == l);
        if !saved && !listed {
            if skip == 0 {
                return l;
            }
            skip -= 1;
        }
    }
    panic!("no safe drive letter for the test");
}

#[test]
fn every_known_error_has_both_languages() {
    for code in [
        5, 53, 55, 64, 67, 85, 86, 1202, 1203, 1219, 1222, 1231, 1244, 1311, 1326, 1331, 1909,
        2250, 2401, 2404,
    ] {
        let e = NetError { code };
        let (th, en) = (e.message(Lang::Th), e.message(Lang::En));
        assert!(!th.is_empty() && !en.is_empty());
        assert_ne!(th, en);
        assert!(
            !th.contains("(รหัส "),
            "code {code} fell through to the generic text"
        );
        assert!(!en.starts_with("Error (code"));
    }
    let unknown = NetError { code: 123456 };
    assert!(unknown.message(Lang::En).contains("123456"));
    assert!(unknown.message(Lang::Th).contains("123456"));
    assert_eq!(unknown.to_string(), unknown.message(Lang::En));
}

/// A letter with a saved (even unavailable) mapping must never be offered as free.
#[test]
fn saved_mappings_are_not_free() {
    let _lock = crate::drive_letter_lock();
    let free = free_letters();
    for d in list_net_drives() {
        assert!(
            !free.contains(&d.letter),
            "{} is mapped but listed free",
            d.letter
        );
    }
}

#[test]
fn free_letters_are_really_free() {
    let _lock = crate::drive_letter_lock();
    let free = free_letters();
    assert!(!free.is_empty());
    let used: Vec<char> = crate::drives::list_drives_timeout(Duration::from_secs(3))
        .iter()
        .map(|d| d.letter)
        .collect();
    assert!(free.iter().all(|c| !used.contains(c)));
    assert!(free.windows(2).all(|w| w[0] > w[1]));
}

#[test]
fn bad_share_gives_error_67_and_cleans_nothing_up() {
    let _lock = crate::drive_letter_lock();
    let letter = test_letter(0);
    let r = map_drive(
        letter,
        r"\\127.0.0.1\golfdisk_no_such_share",
        None,
        None,
        false,
    );
    let err = r.expect_err("must fail");
    assert!(
        [67, 53, 1203, 1222].contains(&err.code),
        "unexpected code {}",
        err.code
    );
    assert!(list_net_drives().iter().all(|d| d.letter != letter));
    assert!(!err.message(Lang::Th).is_empty());
}

#[test]
fn letter_in_use_is_refused() {
    let _lock = crate::drive_letter_lock();
    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let letter = sys.chars().next().unwrap();
    let err = map_drive(letter, r"\\127.0.0.1\C$", None, None, false).expect_err("C: is local");
    assert_eq!(err.code, 85, "{err:?}");
}

#[test]
fn disconnect_of_unmapped_letter_is_error_2250() {
    let _lock = crate::drive_letter_lock();
    let letter = test_letter(1);
    assert!(list_net_drives().iter().all(|d| d.letter != letter));
    let err = disconnect(letter, false).expect_err("not connected");
    assert_eq!(err.code, 2250);
}

/// Acceptance criterion: map and disconnect the local admin share for real.
#[test]
fn map_and_disconnect_loopback_share() {
    let _lock = crate::drive_letter_lock();
    let letter = test_letter(2);
    // mappings that exist before the test (parallel tests own the loopback ones)
    let before: Vec<(char, String)> = list_net_drives()
        .into_iter()
        .filter(|d| !d.remote.contains("127.0.0.1"))
        .map(|d| (d.letter, d.remote))
        .collect();
    if let Err(e) = map_drive(letter, r"\\127.0.0.1\C$", None, None, false) {
        // The signed-in user may not be an administrator: that is a result, not a bug.
        eprintln!(
            "loopback admin share not available here: {e} (code {})",
            e.code
        );
        assert!([5, 1326, 1219, 53, 67, 1203].contains(&e.code));
        return;
    }
    let listed = list_net_drives();
    let me = listed
        .iter()
        .find(|d| d.letter == letter)
        .expect("mapped drive is listed");
    assert!(
        me.remote.eq_ignore_ascii_case(r"\\127.0.0.1\C$"),
        "{}",
        me.remote
    );
    assert_eq!(me.status, NetStatus::Ok);
    assert!(!me.remembered);
    let info = drive_info(letter);
    assert!(info.ready && info.kind == DriveKind::Network);
    assert!(info.total > 1 << 30);
    assert!(std::path::Path::new(&format!("{letter}:\\Windows")).exists());

    disconnect(letter, true).expect("disconnect");
    let after = list_net_drives();
    assert!(after.iter().all(|d| d.letter != letter));
    assert!(!drive_info(letter).ready);
    // every earlier mapping is still there with the same remote path
    for (l, remote) in &before {
        assert!(
            after.iter().any(|d| d.letter == *l && d.remote == *remote),
            "mapping {l}: {remote} was lost"
        );
    }
}
