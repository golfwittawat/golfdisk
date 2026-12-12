//! Sarabun (SIL OFL 1.1) embedded in the exe: Regular 400, SemiBold 600, Bold 700.

use eframe::egui;
use egui::{FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

pub const SEMIBOLD: &str = "sarabun-semibold";
pub const BOLD: &str = "sarabun-bold";

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let faces: [(&str, &[u8]); 3] = [
        (
            "sarabun",
            include_bytes!("../assets/fonts/Sarabun-Regular.ttf"),
        ),
        (
            SEMIBOLD,
            include_bytes!("../assets/fonts/Sarabun-SemiBold.ttf"),
        ),
        (BOLD, include_bytes!("../assets/fonts/Sarabun-Bold.ttf")),
    ];
    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    // Sarabun first so Thai and Latin both use it; egui's built-in fonts stay as fallback for symbols.
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(fam)
            .or_default()
            .insert(0, "sarabun".to_owned());
    }
    fonts.families.insert(
        FontFamily::Name(SEMIBOLD.into()),
        vec![SEMIBOLD.to_owned(), "sarabun".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name(BOLD.into()),
        vec![BOLD.to_owned(), "sarabun".to_owned()],
    );
    ctx.set_fonts(fonts);
}

pub fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name(BOLD.into()))
}
