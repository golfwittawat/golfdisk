//! Text formatting shared by pages.

use golfdisk_core::i18n::Lang;
use golfdisk_core::timefmt::local_time;

/// `dd/mm/yyyy` in the computer's local time (Thai: Buddhist year). 0 or unknown gives a dash.
pub fn date(unix: i64, lang: Lang) -> String {
    match local_time(unix) {
        Some(t) if unix > 0 => {
            let y = if lang == Lang::Th {
                t.year as u32 + 543
            } else {
                t.year as u32
            };
            format!("{:02}/{:02}/{y}", t.day, t.month)
        }
        _ => "—".into(),
    }
}
