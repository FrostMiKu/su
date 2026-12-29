use std::sync::OnceLock;

use mirui::prelude::*;
use mirui::render::command::{DrawCommand, LineCap, LineJoin};
use mirui::render::paint::Paint;
use mirui::types::Transform;

/// Authentic Lucide (24x24 viewBox, round cap/join) stroke icon set for Su.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lucide {
    Search,
    PanelLeft,
    Calendar,
    Files,
    FileText,
    Undo2,
    ArrowLeft,
    ArrowUp,
    ArrowDown,
    Plus,
    Trash2,
    X,
    Check,
    Star,
    GripVertical,
    Home,
    Download,
    Moon,
}

impl Lucide {
    /// Return a lazily-built, zero-allocation static `Path` in Lucide's 24x24 coordinate space.
    pub fn path(self) -> &'static Path {
        match self {
            Self::Search => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    add_circle(&mut p, 11.0, 11.0, 7.5);
                    line(&mut p, 21.0, 21.0, 16.65, 16.65);
                    p
                })
            }
            Self::PanelLeft => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    add_rounded_rect(&mut p, 3.0, 3.0, 18.0, 18.0, 2.0);
                    line(&mut p, 9.0, 3.0, 9.0, 21.0);
                    p
                })
            }
            Self::Calendar => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    line(&mut p, 8.0, 2.0, 8.0, 6.0);
                    line(&mut p, 16.0, 2.0, 16.0, 6.0);
                    add_rounded_rect(&mut p, 3.0, 4.0, 18.0, 18.0, 2.0);
                    line(&mut p, 3.0, 10.0, 21.0, 10.0);
                    p
                })
            }
            Self::Files => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    add_rounded_rect(&mut p, 8.0, 2.0, 13.0, 16.0, 2.0);
                    polyline(&mut p, &[(4.0, 6.0), (4.0, 20.0), (16.0, 20.0)]);
                    line(&mut p, 12.0, 7.0, 17.0, 7.0);
                    line(&mut p, 12.0, 11.0, 17.0, 11.0);
                    p
                })
            }
            Self::FileText => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(
                        &mut p,
                        &[
                            (14.0, 2.0),
                            (6.0, 2.0),
                            (5.0, 3.0),
                            (5.0, 21.0),
                            (6.0, 22.0),
                            (18.0, 22.0),
                            (19.0, 21.0),
                            (19.0, 7.0),
                            (14.0, 2.0),
                        ],
                    );
                    polyline(&mut p, &[(14.0, 2.0), (14.0, 7.0), (19.0, 7.0)]);
                    line(&mut p, 9.0, 13.0, 15.0, 13.0);
                    line(&mut p, 9.0, 17.0, 15.0, 17.0);
                    p
                })
            }
            Self::Undo2 => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(&mut p, &[(9.0, 14.0), (4.0, 9.0), (9.0, 4.0)]);
                    p.move_to(pt(4.0, 9.0))
                        .line_to(pt(14.5, 9.0))
                        .cubic_to(pt(18.5, 9.0), pt(20.0, 11.5), pt(20.0, 14.5))
                        .cubic_to(pt(20.0, 17.5), pt(18.0, 20.0), pt(14.5, 20.0))
                        .line_to(pt(11.0, 20.0));
                    p
                })
            }
            Self::ArrowLeft => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(&mut p, &[(12.0, 19.0), (5.0, 12.0), (12.0, 5.0)]);
                    line(&mut p, 19.0, 12.0, 5.0, 12.0);
                    p
                })
            }
            Self::ArrowUp => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(&mut p, &[(5.0, 12.0), (12.0, 5.0), (19.0, 12.0)]);
                    line(&mut p, 12.0, 19.0, 12.0, 5.0);
                    p
                })
            }
            Self::ArrowDown => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    line(&mut p, 12.0, 5.0, 12.0, 19.0);
                    polyline(&mut p, &[(19.0, 12.0), (12.0, 19.0), (5.0, 12.0)]);
                    p
                })
            }
            Self::Plus => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    line(&mut p, 5.0, 12.0, 19.0, 12.0);
                    line(&mut p, 12.0, 5.0, 12.0, 19.0);
                    p
                })
            }
            Self::Trash2 => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    line(&mut p, 3.0, 6.0, 21.0, 6.0);
                    polyline(&mut p, &[(8.0, 6.0), (8.0, 3.5), (16.0, 3.5), (16.0, 6.0)]);
                    polyline(&mut p, &[(19.0, 6.0), (18.0, 20.0), (6.0, 20.0), (5.0, 6.0)]);
                    line(&mut p, 10.0, 11.0, 10.0, 16.0);
                    line(&mut p, 14.0, 11.0, 14.0, 16.0);
                    p
                })
            }
            Self::X => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    line(&mut p, 18.0, 6.0, 6.0, 18.0);
                    line(&mut p, 6.0, 6.0, 18.0, 18.0);
                    p
                })
            }
            Self::Check => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(&mut p, &[(20.0, 6.0), (9.0, 17.0), (4.0, 12.0)]);
                    p
                })
            }
            Self::Star => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(
                        &mut p,
                        &[
                            (12.0, 2.5),
                            (15.0, 8.6),
                            (21.5, 9.5),
                            (16.8, 14.1),
                            (17.9, 20.6),
                            (12.0, 17.5),
                            (6.1, 20.6),
                            (7.2, 14.1),
                            (2.5, 9.5),
                            (9.0, 8.6),
                            (12.0, 2.5),
                        ],
                    );
                    p
                })
            }
            Self::GripVertical => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    for &y in &[5.0, 12.0, 19.0] {
                        for &x in &[9.0, 15.0] {
                            add_circle(&mut p, x, y, 0.9);
                        }
                    }
                    p
                })
            }
            Self::Home => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(
                        &mut p,
                        &[
                            (3.0, 10.0),
                            (12.0, 3.0),
                            (21.0, 10.0),
                            (21.0, 20.0),
                            (3.0, 20.0),
                            (3.0, 10.0),
                        ],
                    );
                    polyline(&mut p, &[(9.0, 20.0), (9.0, 13.0), (15.0, 13.0), (15.0, 20.0)]);
                    p
                })
            }
            Self::Download => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(&mut p, &[(21.0, 15.0), (21.0, 20.0), (3.0, 20.0), (3.0, 15.0)]);
                    polyline(&mut p, &[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]);
                    line(&mut p, 12.0, 15.0, 12.0, 3.0);
                    p
                })
            }
            Self::Moon => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    p.move_to(pt(19.5, 13.5))
                        .cubic_to(pt(18.5, 18.0), pt(14.5, 21.0), pt(10.0, 20.5))
                        .cubic_to(pt(5.5, 20.0), pt(2.5, 16.0), pt(3.0, 11.5))
                        .cubic_to(pt(3.5, 7.0), pt(7.0, 3.5), pt(11.5, 3.5))
                        .cubic_to(pt(9.2, 6.8), pt(9.5, 11.2), pt(12.2, 13.8))
                        .cubic_to(pt(14.4, 15.9), pt(17.2, 15.5), pt(19.5, 13.5))
                        .close();
                    p
                })
            }
        }
    }
}

/// Native MirUI vector stroke icon component rendering Lucide 24x24 paths via `DrawCommand::StrokePath`.
#[mirui::component]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LucideIcon {
    pub icon: Lucide,
    pub color: ThemedColor,
    pub stroke_width: Fixed,
}

impl LucideIcon {
    pub fn new(icon: Lucide, color: impl Into<ThemedColor>) -> Self {
        Self {
            icon,
            color: color.into(),
            // Stroke width in Lucide's 24x24 viewBox units (scaled proportionally to widget size).
            stroke_width: Fixed::from_f32(1.85),
        }
    }

    pub fn with_stroke(mut self, viewbox_width: f32) -> Self {
        self.stroke_width = Fixed::from_f32(viewbox_width);
        self
    }
}

#[mirui::view(component = LucideIcon, name = "LucideIcon", priority = 70)]
pub fn lucide_icon_render(
    comp: component!(),
    theme: res!(Theme),
    paint: paint!(),
) {
    let rect = paint.padding_rect();
    if rect.w <= Fixed::ZERO || rect.h <= Fixed::ZERO {
        return;
    }
    let edge = rect.w.min(rect.h);
    let scale = edge / Fixed::from_int(24);
    let x = rect.x + (rect.w - edge) / Fixed::from_int(2);
    let y = rect.y + (rect.h - edge) / Fixed::from_int(2);
    let local = Transform::translate(x, y).compose(&Transform::scale(scale, scale));
    let transform = paint.transform().compose(&local);
    let color = comp.color.resolve_in(&theme, paint.state());
    let stroke_paint = Paint::Color(color);
    let logical_stroke = (comp.stroke_width * scale).max(Fixed::from_f32(1.05));

    paint.draw(&DrawCommand::StrokePath {
        path: comp.icon.path(),
        transform,
        paint: &stroke_paint,
        width: logical_stroke,
        opa: 255,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: Fixed::from_int(4),
        dash: &[],
    });
}

#[inline]
fn pt(x: f32, y: f32) -> Point {
    Point::new(Fixed::from_f32(x), Fixed::from_f32(y))
}

fn line(p: &mut Path, x1: f32, y1: f32, x2: f32, y2: f32) {
    p.move_to(pt(x1, y1)).line_to(pt(x2, y2));
}

fn polyline(p: &mut Path, pts: &[(f32, f32)]) {
    if let Some(&(x0, y0)) = pts.first() {
        p.move_to(pt(x0, y0));
        for &(x, y) in &pts[1..] {
            p.line_to(pt(x, y));
        }
    }
}

fn add_circle(p: &mut Path, cx: f32, cy: f32, r: f32) {
    let k = r * 0.552_284_8;
    p.move_to(pt(cx + r, cy))
        .cubic_to(pt(cx + r, cy + k), pt(cx + k, cy + r), pt(cx, cy + r))
        .cubic_to(pt(cx - k, cy + r), pt(cx - r, cy + k), pt(cx - r, cy))
        .cubic_to(pt(cx - r, cy - k), pt(cx - k, cy - r), pt(cx, cy - r))
        .cubic_to(pt(cx + k, cy - r), pt(cx + r, cy - k), pt(cx + r, cy))
        .close();
}

fn add_rounded_rect(p: &mut Path, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let r = r.min(w * 0.5).min(h * 0.5);
    let k = r * 0.552_284_8;
    p.move_to(pt(x + r, y))
        .line_to(pt(x + w - r, y))
        .cubic_to(pt(x + w - r + k, y), pt(x + w, y + r - k), pt(x + w, y + r))
        .line_to(pt(x + w, y + h - r))
        .cubic_to(
            pt(x + w, y + h - r + k),
            pt(x + w - r + k, y + h),
            pt(x + w - r, y + h),
        )
        .line_to(pt(x + r, y + h))
        .cubic_to(pt(x + r - k, y + h), pt(x, y + h - r + k), pt(x, y + h - r))
        .line_to(pt(x, y + r))
        .cubic_to(pt(x, y + r - k), pt(x + r - k, y), pt(x + r, y))
        .close();
}
