//! T-Q3: design tokens in `theme.rs` must equal the mockup block `html[data-skin="flat"]`.
//! The mockup is the source of truth: change a color there and these tests go red.

use golfdisk_app::theme::{Palette, CHART, DARK, LIGHT, RADIUS_CARD, RADIUS_CTRL};
use std::collections::HashMap;
use std::path::PathBuf;

fn mockup_path() -> PathBuf {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // The public GolfDisk repo keeps a copy; the team workspace keeps the original mockup.
    let local = app.join("../../docs/design/golfdisk-mockup.html");
    if local.exists() {
        return local;
    }
    app.join("../../../fortune-mockup/golfdisk/golfdisk-mockup.html")
}

fn mockup() -> String {
    std::fs::read_to_string(mockup_path()).expect("mockup html must exist")
}

/// Body of the CSS rule whose selector is exactly `selector`.
fn block(html: &str, selector: &str) -> String {
    let needle = format!("{} {{", selector);
    let start = html
        .find(&needle)
        .unwrap_or_else(|| panic!("selector not found: {selector}"))
        + needle.len();
    let end = html[start..].find('}').expect("closing brace") + start;
    html[start..end].to_string()
}

/// `--name:value;` pairs of one block.
fn vars(body: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for decl in body.split(';') {
        if let Some((k, v)) = decl.split_once(':') {
            let k = k.trim();
            if let Some(name) = k.strip_prefix("--") {
                // the value may legitimately contain ':' only in url()/font names; first colon splits
                m.insert(name.to_string(), v.trim().to_string());
            }
        }
    }
    m
}

/// Parse `rgb(r g b)` or `rgb(r g b / .10)` -> ([r,g,b], alpha 0..=255)
fn rgb(v: &str) -> ([u8; 3], Option<u8>) {
    let inner = v
        .trim()
        .strip_prefix("rgb(")
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or_else(|| panic!("not rgb(): {v}"));
    let (c, a) = match inner.split_once('/') {
        Some((c, a)) => (c, Some(a.trim().parse::<f32>().expect("alpha"))),
        None => (inner, None),
    };
    let n: Vec<u8> = c
        .split_whitespace()
        .map(|x| x.parse().expect("channel"))
        .collect();
    assert_eq!(n.len(), 3, "rgb needs 3 channels: {v}");
    ([n[0], n[1], n[2]], a.map(|a| (a * 255.0).round() as u8))
}

fn tokens(html: &str) -> (HashMap<String, String>, HashMap<String, String>) {
    let light = vars(&block(html, r#"html[data-skin="flat"]"#));
    let mut dark = light.clone(); // dark inherits whatever it does not override
    dark.extend(vars(&block(
        html,
        r#"html[data-skin="flat"][data-theme="dark"]"#,
    )));
    (light, dark)
}

fn check(name: &str, p: &Palette, t: &HashMap<String, String>) {
    let get = |k: &str| {
        rgb(t
            .get(k)
            .unwrap_or_else(|| panic!("{name}: token --{k} missing")))
    };
    assert_eq!(p.page, get("page").0, "{name} page");
    assert_eq!(p.panel, get("panel").0, "{name} panel");
    assert_eq!(p.line, get("line").0, "{name} line");
    assert_eq!(p.ink, get("ink").0, "{name} ink");
    assert_eq!(p.dim, get("dim").0, "{name} dim");
    assert_eq!(p.mute, get("mute").0, "{name} mute");
    assert_eq!(p.accent, get("accent").0, "{name} accent");
    assert_eq!(p.ok, get("good").0, "{name} ok(--good)");
    assert_eq!(p.warn, get("warn").0, "{name} warn");
    assert_eq!(p.bad, get("bad").0, "{name} bad");
    // translucent tints: same base color + alpha
    for (key, base) in [
        ("accent-sk", p.accent),
        ("good-sk", p.ok),
        ("warn-sk", p.warn),
        ("bad-sk", p.bad),
    ] {
        let (c, a) = get(key);
        assert_eq!(c, base, "{name} --{key} base color");
        assert_eq!(a, Some(p.tint_alpha), "{name} --{key} alpha");
    }
}

#[test]
fn light_palette_matches_mockup() {
    let (l, _) = tokens(&mockup());
    check("light", &LIGHT, &l);
}

#[test]
fn dark_palette_matches_mockup() {
    let (_, d) = tokens(&mockup());
    check("dark", &DARK, &d);
}

#[test]
fn radius_and_chart_colors_match_mockup() {
    let html = mockup();
    let (l, _) = tokens(&html);
    let px = |k: &str| l[k].trim_end_matches("px").parse::<u8>().expect("px");
    assert_eq!(RADIUS_CARD, px("radius"));
    assert_eq!(RADIUS_CTRL, px("radius-s"));

    let line = html
        .lines()
        .find(|l| l.trim_start().starts_with("const PAL ="))
        .expect("PAL line");
    let hexes: Vec<[u8; 3]> = line
        .split('\'')
        .skip(1)
        .step_by(2)
        .map(|h| {
            let h = h.trim_start_matches('#');
            [0, 2, 4].map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
        })
        .collect();
    assert_eq!(hexes.len(), CHART.len());
    assert_eq!(hexes, CHART.to_vec(), "chart palette");
}

/// Proves the test can go red: mutate one mockup color in memory and expect a failure.
#[test]
fn changing_a_mockup_color_is_detected() {
    let html = mockup().replace("--accent:rgb(3 105 161);", "--accent:rgb(4 105 161);");
    assert_ne!(html, mockup(), "mutation must change the text");
    let (l, _) = tokens(&html);
    let r = std::panic::catch_unwind(|| check("light", &LIGHT, &l));
    assert!(r.is_err(), "design test did not notice a changed accent");
}

#[test]
fn text_colors_follow_ceo_black_white_rule() {
    // CEO rule 17 Sep 2569: primary text pure black (light) / pure white (dark).
    assert_eq!(LIGHT.ink, [0, 0, 0]);
    assert_eq!(DARK.ink, [255, 255, 255]);
}

// ---------- Q10 (CEO, 2026-12-11): primary-button text in dark mode ----------
// The mockup uses `.btn.primary { color:#fff }` in both themes. CEO decision Q10 (Tasks.md)
// replaces ONLY the dark-theme value with a dark color because white on the light sky-blue
// accent fails contrast. This is the single, explicit exception to "everything equals the mockup".

/// WCAG 2.x relative luminance.
fn luminance(c: [u8; 3]) -> f64 {
    let f = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn rgb_of(c: golfdisk_app::egui::Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

#[test]
fn light_primary_text_is_white_like_the_mockup() {
    let html = mockup();
    assert!(
        html.contains(".btn.primary { color:#fff;"),
        "mockup no longer says white primary text: update this test and theme.rs together"
    );
    assert_eq!(rgb_of(LIGHT.on_accent()), [255, 255, 255]);
}

#[test]
fn dark_primary_text_is_the_q10_exception_and_readable() {
    let on = rgb_of(DARK.on_accent());
    assert_ne!(
        on,
        [255, 255, 255],
        "Q10: dark-mode primary text must not be white"
    );
    let ratio = contrast(on, DARK.accent);
    assert!(
        ratio >= 4.5,
        "Q10 primary text {on:?} on accent {:?}: contrast {ratio:.2} < 4.5",
        DARK.accent
    );
}

#[test]
fn light_primary_text_contrast_is_readable_too() {
    let ratio = contrast(rgb_of(LIGHT.on_accent()), LIGHT.accent);
    assert!(ratio >= 4.5, "light primary text contrast {ratio:.2} < 4.5");
}

#[test]
fn contrast_helper_is_correct() {
    // known WCAG values: black/white = 21, same color = 1
    assert!((contrast([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 1e-9);
    assert!((contrast([10, 20, 30], [10, 20, 30]) - 1.0).abs() < 1e-9);
    // white on the dark-theme accent is the reason for Q10: far below 4.5
    assert!(contrast([255, 255, 255], DARK.accent) < 3.0);
}

/// `on_solid` text sits on solid accent and on solid bad (stop button): both must stay readable.
#[test]
fn on_solid_text_is_readable_on_accent_and_bad_in_both_themes() {
    for (name, p) in [("light", &LIGHT), ("dark", &DARK)] {
        assert_eq!(
            p.on_solid,
            rgb_of(p.on_accent()),
            "{name}: on_accent() must return on_solid"
        );
        for (bg_name, bg) in [("accent", p.accent), ("bad", p.bad)] {
            let r = contrast(p.on_solid, bg);
            assert!(
                r >= 4.5,
                "{name}: on_solid on {bg_name}: contrast {r:.2} < 4.5"
            );
        }
    }
    // Q10 value is the dark page color, so it cannot drift from the mockup's dark --page
    assert_eq!(DARK.on_solid, DARK.page);
}
