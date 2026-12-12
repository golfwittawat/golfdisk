//! Size formatting (base 1024, two decimals).

use serde::{Deserialize, Serialize};

/// Display unit chosen by the user.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitMode {
    #[default]
    Auto,
    B,
    Kb,
    Mb,
    Gb,
    Tb,
}

const NAMES: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];

impl UnitMode {
    pub const ALL: [UnitMode; 6] = [
        UnitMode::Auto,
        UnitMode::B,
        UnitMode::Kb,
        UnitMode::Mb,
        UnitMode::Gb,
        UnitMode::Tb,
    ];

    /// Exponent of 1024, or `None` for Auto.
    fn exp(self) -> Option<usize> {
        match self {
            UnitMode::Auto => None,
            UnitMode::B => Some(0),
            UnitMode::Kb => Some(1),
            UnitMode::Mb => Some(2),
            UnitMode::Gb => Some(3),
            UnitMode::Tb => Some(4),
        }
    }

    /// Label for buttons ("Auto" is translated by the caller via i18n).
    pub fn label(self) -> &'static str {
        match self {
            UnitMode::Auto => "Auto",
            m => NAMES[m.exp().unwrap_or(0)],
        }
    }
}

/// Split into (number text, unit text), e.g. `(" 1.50", "GB")`-free: `("1.50", "GB")`.
/// UI uses this to right-align the number and fix the unit column.
pub fn format_size_parts(bytes: u64, mode: UnitMode) -> (String, &'static str) {
    let exp = match mode.exp() {
        Some(e) => e,
        None => {
            let mut e = 0;
            let mut v = bytes;
            while v >= 1024 && e < NAMES.len() - 1 {
                v /= 1024;
                e += 1;
            }
            // 1,048,575 B is 1023.999 KB: two decimals would print "1024.00 KB", so go up.
            if e > 0 && e < NAMES.len() - 1 && bytes as f64 / 1024f64.powi(e as i32) >= 1023.995 {
                e += 1;
            }
            e
        }
    };
    if exp == 0 {
        return (group_digits(bytes), NAMES[0]);
    }
    let v = bytes as f64 / 1024f64.powi(exp as i32);
    (format!("{v:.2}"), NAMES[exp])
}

/// `"1.50 GB"`, `"512 B"`, `"1,234 B"` (B mode groups thousands).
pub fn format_size(bytes: u64, mode: UnitMode) -> String {
    let (n, u) = format_size_parts(bytes, mode);
    format!("{n} {u}")
}

/// Thousands-separated integer: 1234567 -> "1,234,567".
pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Percentage with one decimal, `part/total`; 0 when `total == 0`.
pub fn percent(part: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        part as f64 * 100.0 / total as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_picks_unit() {
        assert_eq!(format_size(0, UnitMode::Auto), "0 B");
        assert_eq!(format_size(1023, UnitMode::Auto), "1,023 B");
        assert_eq!(format_size(1024, UnitMode::Auto), "1.00 KB");
        assert_eq!(format_size(1536, UnitMode::Auto), "1.50 KB");
        assert_eq!(format_size(1024 * 1024, UnitMode::Auto), "1.00 MB");
        assert_eq!(format_size(5 * 1024u64.pow(3), UnitMode::Auto), "5.00 GB");
        assert_eq!(format_size(1024u64.pow(4), UnitMode::Auto), "1.00 TB");
        assert_eq!(format_size(1024u64.pow(5), UnitMode::Auto), "1.00 PB");
    }

    #[test]
    fn fixed_units() {
        assert_eq!(format_size(2048, UnitMode::B), "2,048 B");
        assert_eq!(format_size(1536, UnitMode::Kb), "1.50 KB");
        assert_eq!(format_size(100, UnitMode::Mb), "0.00 MB");
        assert_eq!(format_size(3 * 1024u64.pow(3), UnitMode::Mb), "3072.00 MB");
        assert!(format_size(u64::MAX, UnitMode::Tb).ends_with(" TB"));
    }

    #[test]
    fn digits_and_percent() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(1000), "1,000");
        assert_eq!(group_digits(1234567), "1,234,567");
        assert_eq!(percent(1, 0), 0.0);
        assert_eq!(percent(1, 4), 25.0);
    }

    #[test]
    fn serde_names() {
        #[derive(Serialize, Deserialize)]
        struct W {
            u: UnitMode,
        }
        let s = toml::to_string(&W { u: UnitMode::Gb }).unwrap();
        assert_eq!(s.trim(), "u = \"gb\"");
    }
}
