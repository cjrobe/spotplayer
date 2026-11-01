//! SpotPlayer's icons, drawn as vectors at any size. Each one is a straight port of the shape in
//! `mockup/make_mockups.py` (same coordinates, centered on 0,0, in points at scale 1), so the
//! running app draws what the locked mockups show.

use egui::epaint::{CubicBezierShape, PathStroke, QuadraticBezierShape};
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Prev,
    Next,
    Shuffle,
    Repeat,
    Heart,
    HeartOutline,
    Queue,
    /// The dock's Lyrics tab on its rail (37): lines of words and a note.
    Lyrics,
    Search,
    Menu,
    Volume,
    ChevronDown,
    /// Show less, under a list Show all opened.
    ChevronUp,
    ChevronRight,
    Back,
    Forward,
    Rows,
    List,
    Grid,
    Note,
    Disc,
    Person,
    Playlist,
    Folder,
    Mic,
    Plus,
    /// The check on a release that's already in your library.
    Check,
    Clock,
    More,
    /// The yellow speaker on the playing row.
    Speaker,
    Minimize,
    Maximize,
    Close,
    /// Settings' categories: Device, Appearance, About.
    Monitor,
    Contrast,
    Info,
    /// The check in a settings checkbox and beside a dropdown's chosen option.
    Tick,
    /// Notices (35): a triangle with its mark, in the text color.
    Warning,
}

/// Paints `icon` centered at `c`, `s` times its mockup size, in `color`.
pub fn paint(p: &Painter, icon: Icon, c: Pos2, s: f32, color: Color32) {
    let at = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    let line = |pts: &[(f32, f32)], w: f32| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), Stroke::new(w * s, color)));
    };
    let fill = |pts: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(pts.iter().map(|&(x, y)| at(x, y)).collect(), color, Stroke::NONE));
    };
    let rect = |x: f32, y: f32, w: f32, h: f32| {
        p.rect_filled(Rect::from_min_size(at(x, y), vec2(w * s, h * s)), 0.0, color);
    };
    let ring = |x: f32, y: f32, r: f32, w: f32| {
        p.circle_stroke(at(x, y), r * s, Stroke::new(w * s, color));
    };
    let dot = |x: f32, y: f32, r: f32| {
        p.circle_filled(at(x, y), r * s, color);
    };
    match icon {
        Icon::Play => fill(&[(-6.0, -8.0), (7.0, 0.0), (-6.0, 8.0)]),
        Icon::Pause => {
            rect(-6.0, -8.0, 4.0, 16.0);
            rect(2.0, -8.0, 4.0, 16.0);
        }
        Icon::Stop => rect(-6.5, -6.5, 13.0, 13.0),
        Icon::Prev => {
            rect(-7.0, -7.0, 3.0, 14.0);
            fill(&[(7.0, -7.0), (7.0, 7.0), (-4.0, 0.0)]);
        }
        Icon::Next => {
            fill(&[(-7.0, -7.0), (4.0, 0.0), (-7.0, 7.0)]);
            rect(4.0, -7.0, 3.0, 14.0);
        }
        Icon::Shuffle => {
            line(&[(-10.0, -6.0), (-6.0, -6.0), (3.0, 6.0), (8.0, 6.0)], 1.8);
            line(&[(-10.0, 6.0), (-6.0, 6.0), (3.0, -6.0), (8.0, -6.0)], 1.8);
            fill(&[(8.0, -9.0), (12.0, -6.0), (8.0, -3.0)]);
            fill(&[(8.0, 3.0), (12.0, 6.0), (8.0, 9.0)]);
        }
        Icon::Repeat => {
            line(&[(-9.0, 3.0), (-9.0, -4.0), (6.0, -4.0)], 1.8);
            line(&[(9.0, -3.0), (9.0, 4.0), (-6.0, 4.0)], 1.8);
            fill(&[(5.0, -7.5), (9.0, -4.0), (5.0, -0.5)]);
            fill(&[(-5.0, 7.5), (-5.0, 0.5), (-9.0, 4.0)]);
        }
        Icon::Heart => {
            // Two lobes and a point: the mockup's curve, filled (egui fills convex shapes only).
            dot(-3.25, -2.55, 3.55);
            dot(3.25, -2.55, 3.55);
            fill(&[(-6.65, -1.5), (6.65, -1.5), (0.0, 6.5)]);
        }
        Icon::HeartOutline => {
            let pts = heart_outline(at, s);
            p.add(Shape::closed_line(pts, Stroke::new(1.5 * s, color)));
        }
        Icon::Queue => {
            line(&[(-9.0, -6.0), (9.0, -6.0)], 1.8);
            line(&[(-9.0, 0.0), (2.0, 0.0)], 1.8);
            line(&[(-9.0, 6.0), (2.0, 6.0)], 1.8);
            fill(&[(4.0, 2.0), (10.0, 6.0), (4.0, 10.0)]);
        }
        Icon::Lyrics => {
            line(&[(-9.0, -6.0), (3.0, -6.0)], 1.8);
            line(&[(-9.0, 0.0), (0.0, 0.0)], 1.8);
            line(&[(-9.0, 6.0), (-2.0, 6.0)], 1.8);
            line(&[(7.5, 6.5), (7.5, -5.5), (10.5, -3.5)], 1.6);
            dot(5.3, 6.6, 2.4);
        }
        Icon::Search => {
            ring(-2.0, -2.0, 6.0, 1.8);
            line(&[(2.5, 2.5), (7.5, 7.5)], 2.2);
        }
        Icon::Menu => {
            for y in [-6.0, 0.0, 6.0] {
                line(&[(-9.0, y), (9.0, y)], 1.8);
            }
        }
        Icon::Volume => {
            fill(&[(-8.0, -3.0), (-4.0, -3.0), (1.0, -8.0), (1.0, 8.0), (-4.0, 3.0), (-8.0, 3.0)]);
            line(&[(4.0, -3.0), (4.0, 3.0)], 1.6);
            line(&[(7.5, -5.5), (7.5, 5.5)], 1.6);
        }
        Icon::ChevronDown => line(&[(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)], 1.4),
        Icon::ChevronUp => line(&[(-4.0, 2.0), (0.0, -2.0), (4.0, 2.0)], 1.4),
        Icon::ChevronRight => line(&[(-2.0, -4.0), (2.0, 0.0), (-2.0, 4.0)], 1.4),
        Icon::Back => line(&[(3.0, -7.0), (-4.0, 0.0), (3.0, 7.0)], 1.8),
        Icon::Forward => line(&[(-3.0, -7.0), (4.0, 0.0), (-3.0, 7.0)], 1.8),
        Icon::Rows => {
            rect(-8.0, -8.0, 6.0, 6.0);
            rect(-8.0, 2.0, 6.0, 6.0);
            for (y, x1) in [(-6.5, 8.0), (-3.0, 6.0), (3.5, 8.0), (7.0, 6.0)] {
                line(&[(0.0, y), (x1, y)], 1.5);
            }
        }
        Icon::List => {
            for y in [-6.0, -2.0, 2.0, 6.0] {
                line(&[(-8.0, y), (8.0, y)], 1.4);
            }
        }
        Icon::Grid => {
            for (x, y) in [(-8.0, -8.0), (1.0, -8.0), (-8.0, 1.0), (1.0, 1.0)] {
                rect(x, y, 7.0, 7.0);
            }
        }
        Icon::Note => {
            dot(-3.0, 5.0, 3.2);
            line(&[(0.0, 5.0), (0.0, -8.0), (7.0, -5.5)], 1.8);
        }
        Icon::Disc => {
            ring(0.0, 0.0, 8.0, 1.8);
            dot(0.0, 0.0, 2.0);
        }
        Icon::Person => {
            ring(0.0, -3.5, 4.0, 1.8);
            // Shoulders: the mockup's arc from (-7.5, 8) over (0, 1) to (7.5, 8).
            let pts = cubic(at(-7.5, 8.0), at(-7.5, 3.0), at(-4.0, 1.0), at(0.0, 1.0))
                .into_iter()
                .chain(cubic(at(0.0, 1.0), at(4.0, 1.0), at(7.5, 3.0), at(7.5, 8.0)))
                .collect();
            p.add(Shape::line(pts, Stroke::new(1.8 * s, color)));
        }
        Icon::Playlist => {
            line(&[(-8.0, -6.0), (4.0, -6.0)], 1.6);
            line(&[(-8.0, -1.0), (4.0, -1.0)], 1.6);
            line(&[(-8.0, 4.0), (-1.0, 4.0)], 1.6);
            dot(5.0, 6.0, 2.6);
            line(&[(7.6, 6.0), (7.6, -4.0), (10.6, -3.0)], 1.5);
        }
        Icon::Folder => {
            let pts = [(-8.0, -6.0), (-2.0, -6.0), (0.0, -4.0), (8.0, -4.0), (8.0, 6.0), (-8.0, 6.0)];
            p.add(Shape::closed_line(pts.iter().map(|&(x, y)| at(x, y)).collect(), Stroke::new(1.6 * s, color)));
        }
        Icon::Mic => {
            p.rect_stroke(
                Rect::from_min_size(at(-3.5, -9.0), vec2(7.0 * s, 11.0 * s)),
                3.5 * s,
                Stroke::new(1.7 * s, color),
                egui::StrokeKind::Middle,
            );
            let arc: Vec<Pos2> = (0..=12).map(|i| {
                let a = std::f32::consts::PI * i as f32 / 12.0;
                at(-6.5 * a.cos(), -1.0 + 6.5 * a.sin())
            }).collect();
            p.add(Shape::line(arc, Stroke::new(1.6 * s, color)));
            line(&[(0.0, 5.5), (0.0, 9.0)], 1.6);
            line(&[(-4.0, 9.0), (4.0, 9.0)], 1.6);
        }
        Icon::Plus => {
            line(&[(-6.0, 0.0), (6.0, 0.0)], 1.6);
            line(&[(0.0, -6.0), (0.0, 6.0)], 1.6);
        }
        Icon::Check => line(&[(-5.0, 0.0), (-1.5, 3.5), (5.0, -3.5)], 1.8),
        Icon::Clock => {
            ring(0.0, 0.0, 7.0, 1.5);
            line(&[(0.0, -4.0), (0.0, 0.0), (3.0, 2.0)], 1.5);
        }
        Icon::More => {
            for x in [-6.0, 0.0, 6.0] {
                dot(x, 0.0, 1.6);
            }
        }
        Icon::Speaker => {
            fill(&[(-6.0, -2.5), (-3.0, -2.5), (1.0, -6.5), (1.0, 6.5), (-3.0, 2.5), (-6.0, 2.5)]);
            for (a, b, e) in [((3.5, -2.5), (5.5, 0.0), (3.5, 2.5)), ((6.0, -5.0), (10.0, 0.0), (6.0, 5.0))] {
                p.add(QuadraticBezierShape::from_points_stroke(
                    [at(a.0, a.1), at(b.0, b.1), at(e.0, e.1)],
                    false,
                    Color32::TRANSPARENT,
                    PathStroke::new(1.4 * s, color),
                ));
            }
        }
        Icon::Minimize => line(&[(-7.0, 0.0), (7.0, 0.0)], 1.6),
        Icon::Maximize => {
            p.rect_stroke(Rect::from_center_size(c, vec2(13.0 * s, 12.0 * s)), 0.0, Stroke::new(1.4 * s, color), egui::StrokeKind::Inside);
            rect(-6.5, -6.0, 13.0, 2.5);
        }
        Icon::Close => {
            line(&[(-6.0, -6.0), (6.0, 6.0)], 1.6);
            line(&[(6.0, -6.0), (-6.0, 6.0)], 1.6);
        }
        Icon::Monitor => {
            p.rect_stroke(Rect::from_min_size(at(-8.0, -7.0), vec2(16.0 * s, 11.0 * s)), s, Stroke::new(1.6 * s, color), egui::StrokeKind::Middle);
            line(&[(0.0, 4.0), (0.0, 7.5)], 1.6);
            line(&[(-4.0, 8.0), (4.0, 8.0)], 1.6);
        }
        Icon::Contrast => {
            ring(0.0, 0.0, 7.5, 1.6);
            // The right half filled: the mockup's arc from the top to the bottom.
            let half: Vec<Pos2> = (0..=16).map(|i| {
                let a = std::f32::consts::PI * (i as f32 / 16.0 - 0.5);
                at(7.5 * a.cos(), 7.5 * a.sin())
            }).collect();
            p.add(Shape::convex_polygon(half, color, Stroke::NONE));
        }
        Icon::Info => {
            ring(0.0, 0.0, 7.5, 1.6);
            dot(0.0, -3.6, 1.1);
            line(&[(0.0, -0.8), (0.0, 4.6)], 1.7);
        }
        Icon::Tick => line(&[(-4.5, 0.2), (-1.5, 3.2), (4.5, -3.2)], 1.8),
        Icon::Warning => {
            let pts = [(0.0, -8.0), (8.5, 7.0), (-8.5, 7.0)];
            p.add(Shape::closed_line(pts.iter().map(|&(x, y)| at(x, y)).collect(), Stroke::new(1.6 * s, color)));
            line(&[(0.0, -2.5), (0.0, 2.0)], 1.7);
            dot(0.0, 4.6, 1.0);
        }
    }
}

/// Points along a cubic Bézier, for strokes egui can't take as a curve shape directly.
fn cubic(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> Vec<Pos2> {
    CubicBezierShape::from_points_stroke([a, b, c, d], false, Color32::TRANSPARENT, Stroke::NONE).flatten(Some(0.1))
}

/// The mockup's heart outline: four cubic curves from the bottom point round both lobes.
fn heart_outline(at: impl Fn(f32, f32) -> Pos2, _s: f32) -> Vec<Pos2> {
    let segs = [
        [(0.0, 6.5), (-9.0, 0.5), (-9.0, -6.0), (-4.6, -6.0)],
        [(-4.6, -6.0), (-2.2, -6.0), (0.0, -4.2), (0.0, -2.4)],
        [(0.0, -2.4), (0.0, -4.2), (2.2, -6.0), (4.6, -6.0)],
        [(4.6, -6.0), (9.0, -6.0), (9.0, 0.5), (0.0, 6.5)],
    ];
    let mut out = Vec::new();
    for seg in segs {
        let pts: Vec<Pos2> = seg.iter().map(|&(x, y)| at(x, y)).collect();
        out.extend(cubic(pts[0], pts[1], pts[2], pts[3]));
    }
    out
}
