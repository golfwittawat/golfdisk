//! GolfDisk's own line icons, drawn with plain shapes (no icon font, nothing copied from elsewhere).
//! Each icon fits a 16 x 16 box centered on `c`; stroke 1.5.

use eframe::egui;
use egui::{pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Drive,
    Folder,
    Search,
    Types,
    Sizes,
    Dups,
    Network,
    About,
    Gear,
    Theme,
    Export,
    Refresh,
    Trash,
    Copy,
    Move,
    File,
    Close,
}

pub fn paint(p: &Painter, c: Pos2, color: Color32, icon: Icon) {
    let s = Stroke::new(1.5, color);
    let at = |x: f32, y: f32| pos2(c.x + x, c.y + y);
    let line = |a: Pos2, b: Pos2| p.line_segment([a, b], s);
    let boxr = |x0: f32, y0: f32, x1: f32, y1: f32, r: u8| {
        p.rect_stroke(
            Rect::from_min_max(at(x0, y0), at(x1, y1)),
            CornerRadius::same(r),
            s,
            StrokeKind::Middle,
        );
    };
    match icon {
        Icon::Drive => {
            boxr(-7.0, -2.0, 7.0, 5.0, 2);
            line(at(-5.0, -2.0), at(-3.0, -6.0));
            line(at(5.0, -2.0), at(3.0, -6.0));
            line(at(-3.0, -6.0), at(3.0, -6.0));
            p.circle_filled(at(4.0, 1.5), 1.0, color);
        }
        Icon::Folder => {
            p.add(Shape::closed_line(
                vec![
                    at(-7.0, -5.0),
                    at(-2.0, -5.0),
                    at(0.0, -3.0),
                    at(7.0, -3.0),
                    at(7.0, 6.0),
                    at(-7.0, 6.0),
                ],
                s,
            ));
        }
        Icon::Search => {
            p.circle_stroke(at(-1.5, -1.5), 5.0, s);
            line(at(2.0, 2.0), at(7.0, 7.0));
        }
        Icon::Types => {
            boxr(-7.0, -7.0, -1.0, -1.0, 1);
            boxr(1.0, -7.0, 7.0, -1.0, 1);
            boxr(-7.0, 1.0, -1.0, 7.0, 1);
            boxr(1.0, 1.0, 7.0, 7.0, 1);
        }
        Icon::Sizes => {
            line(at(-5.0, 7.0), at(-5.0, 1.0));
            line(at(0.0, 7.0), at(0.0, -3.0));
            line(at(5.0, 7.0), at(5.0, -7.0));
        }
        Icon::Dups => {
            boxr(-7.0, -3.0, 2.0, 7.0, 2);
            boxr(-2.0, -7.0, 7.0, 3.0, 2);
        }
        Icon::Network => {
            line(at(-7.0, -3.0), at(5.0, -3.0));
            line(at(2.0, -6.0), at(5.5, -3.0));
            line(at(2.0, 0.0), at(5.5, -3.0));
            line(at(7.0, 3.0), at(-5.0, 3.0));
            line(at(-2.0, 0.0), at(-5.5, 3.0));
            line(at(-2.0, 6.0), at(-5.5, 3.0));
        }
        Icon::About => {
            p.circle_stroke(c, 7.0, s);
            p.circle_filled(at(0.0, -3.0), 1.0, color);
            line(at(0.0, -0.5), at(0.0, 4.0));
        }
        Icon::Gear => {
            p.circle_stroke(c, 3.0, s);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * 5.5, c + d * 7.5], s);
            }
            p.circle_stroke(c, 5.5, Stroke::new(1.0, color));
        }
        Icon::Theme => {
            p.circle_stroke(c, 7.0, s);
            // Filled right half.
            let n = 24;
            let mut pts = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / n as f32);
                pts.push(c + vec2(a.cos(), a.sin()) * 7.0);
            }
            p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Export => {
            line(at(0.0, 3.0), at(0.0, -7.0));
            line(at(-4.0, -3.0), at(0.0, -7.0));
            line(at(4.0, -3.0), at(0.0, -7.0));
            line(at(-7.0, 7.0), at(7.0, 7.0));
            line(at(-7.0, 4.0), at(-7.0, 7.0));
            line(at(7.0, 4.0), at(7.0, 7.0));
        }
        Icon::Refresh => {
            let n = 20;
            let pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = -0.3 + std::f32::consts::TAU * 0.8 * (i as f32 / n as f32);
                    c + vec2(a.cos(), a.sin()) * 6.0
                })
                .collect();
            p.add(Shape::line(pts, s));
            line(at(6.0, -6.0), at(6.0, -1.5));
            line(at(6.0, -1.5), at(1.5, -1.5));
        }
        Icon::Trash => {
            line(at(-7.0, -4.0), at(7.0, -4.0));
            line(at(-2.0, -4.0), at(-2.0, -7.0));
            line(at(2.0, -4.0), at(2.0, -7.0));
            line(at(-2.0, -7.0), at(2.0, -7.0));
            boxr(-5.0, -4.0, 5.0, 7.0, 1);
            line(at(-1.5, -1.0), at(-1.5, 4.0));
            line(at(1.5, -1.0), at(1.5, 4.0));
        }
        Icon::Copy => {
            boxr(-7.0, -3.0, 2.0, 7.0, 1);
            boxr(-2.0, -7.0, 7.0, 3.0, 1);
        }
        Icon::File => {
            p.add(Shape::closed_line(
                vec![
                    at(-5.0, -7.0),
                    at(2.0, -7.0),
                    at(5.0, -4.0),
                    at(5.0, 7.0),
                    at(-5.0, 7.0),
                ],
                s,
            ));
            line(at(2.0, -7.0), at(2.0, -4.0));
            line(at(2.0, -4.0), at(5.0, -4.0));
        }
        Icon::Close => {
            line(at(-5.0, -5.0), at(5.0, 5.0));
            line(at(5.0, -5.0), at(-5.0, 5.0));
        }
        Icon::Move => {
            line(at(-7.0, 0.0), at(7.0, 0.0));
            line(at(3.0, -4.0), at(7.0, 0.0));
            line(at(3.0, 4.0), at(7.0, 0.0));
        }
    }
}
