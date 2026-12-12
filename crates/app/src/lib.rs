//! GolfDisk app library: UI modules (so tests can read `theme` tokens). The binary is `main.rs`.

pub use eframe::egui;

pub mod app;
pub mod cli;
pub mod exportui;
pub mod fmt;
pub mod fonts;
pub mod headless;
#[allow(dead_code)] // icons are consumed as pages land (T-U2..)
pub mod icons;
pub mod opsui;
pub mod pages;
pub mod popups;
pub mod scanstate;
#[cfg(feature = "test-hooks")]
pub mod testhooks;
pub mod theme;
#[allow(dead_code)]
pub mod widgets;

pub fn save_png(path: &std::path::Path, img: &egui::ColorImage) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(file, img.width() as u32, img.height() as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(std::io::Error::other)?;
    w.write_image_data(img.as_raw())
        .map_err(std::io::Error::other)
}
