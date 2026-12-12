//! T-Q2 for T-C9: units, i18n, settings. Expectations come from independent integer math,
//! not from calling the code under test twice.

use golfdisk_core::i18n::{self, Lang};
use golfdisk_core::settings::{Settings, Theme};
use golfdisk_core::units::{format_size, group_digits, percent, UnitMode};

/// Independent: hundredths of a unit using integer rounding (half up), as "X.YY".
fn indep(bytes: u64, exp: u32) -> String {
    let div = 1024u128.pow(exp);
    let h = (bytes as u128 * 100 + div / 2) / div;
    format!("{}.{:02}", h / 100, h % 100)
}

#[test]
fn fixed_units_match_integer_math() {
    // values chosen so no exact .5-hundredth ties exist
    let samples = [
        0u64,
        1,
        7,
        1023,
        1025,
        123_457,
        5_000_001,
        3_333_333_333,
        987_654_321_987,
    ];
    for b in samples {
        for (mode, exp, name) in [
            (UnitMode::Kb, 1, "KB"),
            (UnitMode::Mb, 2, "MB"),
            (UnitMode::Gb, 3, "GB"),
            (UnitMode::Tb, 4, "TB"),
        ] {
            assert_eq!(
                format_size(b, mode),
                format!("{} {}", indep(b, exp), name),
                "{b} {name}"
            );
        }
    }
}

#[test]
fn bytes_mode_is_exact_with_thousand_separators() {
    assert_eq!(format_size(0, UnitMode::B), "0 B");
    assert_eq!(format_size(999, UnitMode::B), "999 B");
    assert_eq!(format_size(1000, UnitMode::B), "1,000 B");
    assert_eq!(format_size(1_234_567_890, UnitMode::B), "1,234,567,890 B");
    assert_eq!(
        format_size(u64::MAX, UnitMode::B),
        "18,446,744,073,709,551,615 B"
    );
}

#[test]
fn auto_picks_unit_at_exact_boundaries() {
    assert_eq!(format_size(0, UnitMode::Auto), "0 B");
    assert_eq!(format_size(1023, UnitMode::Auto), "1,023 B");
    assert_eq!(format_size(1024, UnitMode::Auto), "1.00 KB");
    assert_eq!(format_size(1024 * 1024, UnitMode::Auto), "1.00 MB");
    assert_eq!(format_size(1024u64.pow(3), UnitMode::Auto), "1.00 GB");
    assert_eq!(format_size(1024u64.pow(4), UnitMode::Auto), "1.00 TB");
    assert_eq!(format_size(1024u64.pow(5), UnitMode::Auto), "1.00 PB");
    assert_eq!(format_size(1536, UnitMode::Auto), "1.50 KB");
}

/// A value just under the next unit must never print as "1024.00 <smaller unit>".
#[test]
fn auto_never_prints_1024_of_a_unit() {
    for exp in 1..=4u32 {
        let b = 1024u64.pow(exp + 1) - 1;
        let s = format_size(b, UnitMode::Auto);
        assert!(!s.starts_with("1024.00"), "{b} printed as {s}");
    }
}

#[test]
fn group_digits_and_percent() {
    for (n, s) in [
        (0u64, "0"),
        (12, "12"),
        (123, "123"),
        (1234, "1,234"),
        (123456, "123,456"),
        (1234567, "1,234,567"),
    ] {
        assert_eq!(group_digits(n), s);
    }
    assert_eq!(percent(1, 0), 0.0);
    assert_eq!(percent(0, 10), 0.0);
    assert!((percent(1, 3) - 33.3333333).abs() < 1e-4);
    assert_eq!(percent(50, 200), 25.0);
}

fn placeholders(s: &str) -> Vec<String> {
    let mut v: Vec<String> = s
        .split('{')
        .skip(1)
        .filter_map(|r| r.split_once('}').map(|(a, _)| a.to_string()))
        .collect();
    v.sort();
    v
}

fn has_thai(s: &str) -> bool {
    s.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c))
}

#[test]
fn every_key_has_both_languages() {
    let keys: Vec<&str> = i18n::keys().collect();
    assert!(keys.len() >= 30, "suspiciously few keys: {}", keys.len());
    let mut thai_missing = vec![];
    for k in &keys {
        let th = i18n::tr(Lang::Th, k);
        let en = i18n::tr(Lang::En, k);
        assert!(!th.is_empty(), "{k}: empty th");
        assert!(!en.is_empty(), "{k}: empty en");
        assert_ne!(th, *k, "{k}: th missing");
        assert_ne!(en, *k, "{k}: en missing");
        assert!(!has_thai(en), "{k}: Thai text in English column: {en}");
        assert_eq!(
            placeholders(th),
            placeholders(en),
            "{k}: placeholder mismatch"
        );
        if !has_thai(th) {
            thai_missing.push(*k);
        }
    }
    // Some Thai entries are legitimately Latin (e.g. "OK", "Auto"); this guards a mass copy-paste.
    assert!(
        thai_missing.len() * 4 < keys.len(),
        "too many untranslated th rows: {thai_missing:?}"
    );
}

#[test]
fn keys_are_unique() {
    let mut keys: Vec<&str> = i18n::keys().collect();
    let n = keys.len();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), n);
}

#[test]
fn unknown_key_returns_itself_and_fmt_substitutes() {
    assert_eq!(i18n::tr(Lang::Th, "no.such.key"), "no.such.key");
    assert_eq!(i18n::fmt("{0} of {1} ({0})", &["a", "b"]), "a of b (a)");
    assert_eq!(i18n::fmt("no placeholders", &["x"]), "no placeholders");
    assert_eq!(Lang::from_code("TH"), Some(Lang::Th));
    assert_eq!(Lang::from_code("fr"), None);
    assert_eq!(Lang::Th.toggled().toggled(), Lang::Th);
}

#[test]
fn settings_roundtrip_and_no_temp_left() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a").join("settings.toml");
    let mut s = Settings {
        lang: Lang::En,
        theme: Theme::Dark,
        unit: UnitMode::Gb,
        last_path: r"D:\ไทย 😀".into(),
        ..Default::default()
    };
    s.scan.follow_junctions = true;
    s.delete.confirm = false;
    s.window.width = 999.0;
    s.save_to(&p).unwrap();
    assert_eq!(Settings::load_from(&p), s);
    let leftovers: Vec<_> = std::fs::read_dir(p.parent().unwrap())
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(leftovers.len(), 1, "temp file left behind: {leftovers:?}");
}

#[test]
fn damaged_settings_never_fail() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.toml");
    let d = Settings::default();

    assert_eq!(
        Settings::load_from(&dir.path().join("missing.toml")),
        d,
        "missing"
    );
    for (name, body) in [
        ("empty", ""),
        ("garbage", "\u{0}\u{1}not toml {{{"),
        ("wrong type", "lang = 5\ntheme = [1]"),
        ("bad enum", "lang = \"klingon\""),
    ] {
        std::fs::write(&p, body).unwrap();
        assert_eq!(Settings::load_from(&p), d, "{name}");
    }
    // binary junk
    std::fs::write(&p, [0xFFu8, 0xFE, 0x00, 0x80]).unwrap();
    assert_eq!(Settings::load_from(&p), d, "binary");

    // partial file keeps what is valid and defaults the rest; unknown keys ignored
    std::fs::write(&p, "theme = \"dark\"\nfuture_key = 1\n").unwrap();
    let s = Settings::load_from(&p);
    assert_eq!(s.theme, Theme::Dark);
    assert_eq!(s.lang, d.lang);
    assert_eq!(s.window, d.window);
}

#[test]
fn save_to_unwritable_path_returns_error_not_panic() {
    let dir = tempfile::tempdir().unwrap();
    // a *file* where a directory is needed
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, "x").unwrap();
    assert!(Settings::default()
        .save_to(&blocker.join("settings.toml"))
        .is_err());
}
