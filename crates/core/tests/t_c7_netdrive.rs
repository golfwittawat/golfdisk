//! T-Q2 for T-C7 (network drives).
//! SAFETY: this machine has real mapped drives (and remembered ones that look "unavailable").
//! * every step that touches the network is in ONE test (no parallel mapping, no racing snapshots);
//! * the letter used comes from `free_letters()` AND is re-checked against `net use` and HKCU\Network;
//! * only that letter is ever mapped/disconnected;
//! * `net use` pairs (letter -> remote) and HKCU\Network keys are recorded before and after and must be identical.
#![cfg(windows)]

use golfdisk_core::i18n::Lang;
use golfdisk_core::netdrive::{
    disconnect, free_letters, list_net_drives, map_drive, NetError, NetStatus,
};
use std::collections::BTreeMap;
use std::process::Command;

const SHARE: &str = r"\\127.0.0.1\C$";
const SECRET: &str = "SuperSecret-qa-pw-91827";

fn net_use() -> BTreeMap<char, String> {
    let out = Command::new("net").arg("use").output().expect("net use");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut map = BTreeMap::new();
    for line in text.lines() {
        // "OK           S:        \server\Share With Spaces  Microsoft Windows Network"
        let Some(at) = line.find(r"\\") else { continue };
        let before = line[..at].trim_end();
        let Some(letter_tok) = before.split_whitespace().last() else {
            continue;
        };
        let b = letter_tok.as_bytes();
        if b.len() == 2 && b[1] == b':' && b[0].is_ascii_uppercase() {
            let remote = line[at..].split("  ").next().unwrap().trim().to_string();
            map.insert(b[0] as char, remote);
        }
    }
    map
}

/// Names of the sub-keys of HKCU\Network (one per remembered drive letter).
fn remembered_keys() -> Vec<String> {
    let out = Command::new("reg")
        .args(["query", r"HKCU\Network"])
        .output()
        .expect("reg query");
    let mut v: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().rsplit('\\').next().map(str::to_string))
        .filter(|n| n.len() == 1)
        .collect();
    v.sort();
    v
}

/// Snapshot without the loopback test share: other test processes (core's own netdrive tests) map
/// `\127.0.0.1\C$` on free letters at the same time, and real mappings never point there.
fn state() -> (BTreeMap<char, String>, Vec<String>) {
    let all = net_use();
    let test_letters: Vec<String> = all
        .iter()
        .filter(|(_, r)| r.eq_ignore_ascii_case(SHARE))
        .map(|(l, _)| l.to_string())
        .collect();
    let pairs = all
        .into_iter()
        .filter(|(_, r)| !r.eq_ignore_ascii_case(SHARE))
        .collect();
    let keys = remembered_keys()
        .into_iter()
        .filter(|k| !test_letters.contains(k))
        .collect();
    (pairs, keys)
}

/// Disconnect our own mapping; Windows answers 2401/2404 while something (indexer, antivirus) still
/// has a handle on the drive, so retry briefly and only then force.
fn disconnect_own(l: char) -> Result<(), NetError> {
    for _ in 0..8 {
        match disconnect(l, false) {
            Err(e) if e.code == 2401 || e.code == 2404 => {
                std::thread::sleep(std::time::Duration::from_millis(500))
            }
            other => return other,
        }
    }
    disconnect(l, true)
}

/// Removes the letter this test mapped even when an assertion fails half way.
struct Cleanup(char);
impl Drop for Cleanup {
    fn drop(&mut self) {
        if net_use()
            .get(&self.0)
            .is_some_and(|r| r.eq_ignore_ascii_case(SHARE))
        {
            let _ = disconnect(self.0, true);
        }
    }
}

fn code_of<T: std::fmt::Debug>(r: Result<T, NetError>) -> u32 {
    r.expect_err("expected an error").code
}

#[test]
fn net_use_and_registry_are_identical_before_and_after() {
    let before = state();

    // ---- letter choice ----
    let letters = free_letters();
    assert!(!letters.is_empty(), "no free drive letter on this machine");
    assert!(letters.iter().all(|c| ('D'..='Z').contains(c)));
    let mut sorted = letters.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(letters, sorted, "free_letters is Z down to D");
    for c in &letters {
        assert!(
            !before.0.contains_key(c),
            "{c}: listed as free but present in `net use`"
        );
        assert!(
            !before.1.contains(&c.to_string()),
            "{c}: listed as free but remembered in HKCU\\Network"
        );
    }
    let l = *letters.last().unwrap(); // lowest free letter: core's own tests start from Z
    let _cleanup = Cleanup(l);

    // ---- list matches `net use` (letters + remote names) ----
    let listed: BTreeMap<char, String> = list_net_drives()
        .into_iter()
        .map(|d| (d.letter, d.remote.to_lowercase()))
        .collect();
    let expect: BTreeMap<char, String> = before
        .0
        .iter()
        .map(|(k, v)| (*k, v.to_lowercase()))
        .collect();
    assert_eq!(listed, expect, "list_net_drives vs `net use`");

    // ---- map without remembering ----
    map_drive(l, SHARE, None, None, false)
        .unwrap_or_else(|e| panic!("map {l}: -> {SHARE} failed: {} (code {})", e, e.code));
    let d = list_net_drives()
        .into_iter()
        .find(|d| d.letter == l)
        .expect("mapped drive listed");
    assert!(d.remote.eq_ignore_ascii_case(SHARE), "{}", d.remote);
    assert_eq!(d.status, NetStatus::Ok);
    assert!(!d.remembered, "temporary mapping must not be remembered");
    assert!(
        !remembered_keys().contains(&l.to_string()),
        "nothing written to HKCU\\Network"
    );
    assert!(net_use().contains_key(&l));
    assert!(
        std::fs::read_dir(format!("{l}:\\")).is_ok(),
        "mapped drive is readable"
    );
    assert_eq!(
        golfdisk_core::drives::drive_info(l).kind,
        golfdisk_core::drives::DriveKind::Network
    );

    // ---- mapping the same letter again is refused ----
    let again = map_drive(l, SHARE, None, None, false);
    let code = code_of(again);
    assert_eq!(code, 85, "letter already in use");
    assert_ne!(
        NetError { code }.message(Lang::En),
        format!("Error (code {code})")
    );

    // ---- disconnect ----
    disconnect_own(l).expect("disconnect own mapping");
    assert!(!net_use().contains_key(&l), "gone from `net use`");
    assert!(!list_net_drives().iter().any(|d| d.letter == l));
    // second disconnect: not connected
    assert_eq!(code_of(disconnect(l, false)), 2250);

    // ---- error paths leave nothing behind ----
    let c = code_of(map_drive(
        l,
        r"\\127.0.0.1\qa_no_such_share_7731",
        None,
        None,
        false,
    ));
    assert!(
        [53, 67, 1203, 1222].contains(&c),
        "unexpected code {c} for a missing share"
    );
    let c = code_of(map_drive(l, r"\\256.256.256.256\x", None, None, false));
    assert!(
        [53, 67, 1203, 1214, 1222, 1231].contains(&c),
        "unexpected code {c} for a bad host"
    );
    // wrong credentials: error, and the secret must not leak into any message
    let r = map_drive(l, SHARE, Some("qa_no_such_user_8821"), Some(SECRET), false);
    if let Err(e) = &r {
        for lang in [Lang::Th, Lang::En] {
            assert!(!e.message(lang).contains(SECRET));
        }
        assert!(!format!("{e} {e:?}").contains(SECRET));
    } else {
        // some setups map 127.0.0.1 with any user (guest): clean up our own mapping
        disconnect(l, true).unwrap();
    }
    assert!(
        !net_use().contains_key(&l),
        "failed mapping left nothing in `net use`"
    );

    // ---- remembered mapping writes the registry and disconnect forgets it ----
    map_drive(l, SHARE, None, None, true).expect("map remembered");
    assert!(
        remembered_keys().contains(&l.to_string()),
        "remember=true must create HKCU\\Network\\{l}"
    );
    let d = list_net_drives()
        .into_iter()
        .find(|d| d.letter == l)
        .unwrap();
    assert!(d.remembered || net_use().contains_key(&l));
    disconnect_own(l).expect("disconnect remembered");
    assert!(
        !remembered_keys().contains(&l.to_string()),
        "disconnect must also forget the saved mapping"
    );

    // ---- nothing else changed ----
    let after = state();
    assert_eq!(after.0, before.0, "`net use` letter->remote pairs changed");
    assert_eq!(after.1, before.1, "HKCU\\Network keys changed");
}

#[test]
fn error_messages_exist_in_both_languages_and_fall_back_to_the_code() {
    for code in [
        5, 53, 55, 64, 67, 85, 86, 1202, 1203, 1219, 1222, 1231, 1244, 1311, 1326, 1331, 1909,
        2250, 2401, 2404,
    ] {
        let e = NetError { code };
        let (th, en) = (e.message(Lang::Th), e.message(Lang::En));
        assert!(!th.is_empty() && !en.is_empty());
        assert!(
            th.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c)),
            "{code}: Thai text missing: {th}"
        );
        assert!(
            !en.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c)),
            "{code}: Thai in English text: {en}"
        );
        assert!(
            !th.starts_with("ผิดพลาด (รหัส") && !en.starts_with("Error (code"),
            "{code} fell through to the generic text"
        );
    }
    let unknown = NetError { code: 999_999 };
    assert!(unknown.message(Lang::En).contains("999999"));
    assert!(unknown.message(Lang::Th).contains("999999"));
    assert_eq!(format!("{unknown}"), unknown.message(Lang::En));
}
