use std::sync::OnceLock;

use mirui::prelude::*;
use mirui::render::command::{DrawCommand, LineCap, LineJoin};
use mirui::render::paint::Paint;
use mirui::types::Transform;

/// Authentic Lucide (24x24 viewBox, round cap/join) stroke icon set for Su.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lucide {
    Brackets,
    Bold,
    Italic,
    Strikethrough,
    SquareCheck,
    Heading1,
    Heading2,
    Heading3,
    List,
    ListOrdered,
    Quote,
    Code,
    Table,
    Link,
    Hash,
    Clock,
    CalendarPlus,
    Search,
    PanelLeft,
    Calendar,
    Files,
    Share2,
    FileText,
    Undo2,
    ArrowLeft,
    ArrowUp,
    ArrowDown,
    Plus,
    Minus,
    Trash2,
    X,
    Check,
    Copy,
    Star,
    GripVertical,
    ChevronLeft,
    ChevronsLeft,
    ChevronsRight,
    Ellipsis,
    ListFilter,
    SlidersHorizontal,
    StarFilled,
    Download,
    Moon,
    Sun,
    Settings,
    Folder,
    Keyboard,
    RotateCcw,
    ChevronDown,
    ChevronRight,
}

impl Lucide {
    /// Return a lazily-built, zero-allocation static `Path` in Lucide's 24x24 coordinate space.
    pub fn path(self) -> &'static Path {
        match self {
            Self::Brackets => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    for x in [3., 8.] {
                        polyline(&mut p, &[(x + 2., 4.), (x, 4.), (x, 20.), (x + 2., 20.)]);
                        polyline(&mut p, &[(22. - x, 4.), (24. - x, 4.), (24. - x, 20.), (22. - x, 20.)]);
                    }
                    p
                })
            }
            Self::Bold => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    p.move_to(pt(6., 4.))
                        .line_to(pt(13., 4.))
                        .cubic_to(pt(18.5, 4.), pt(18.5, 12.), pt(13., 12.))
                        .line_to(pt(6., 12.))
                        .line_to(pt(14., 12.))
                        .cubic_to(pt(20., 12.), pt(20., 20.), pt(14., 20.))
                        .line_to(pt(6., 20.))
                        .line_to(pt(6., 4.));
                    p
                })
            }
            Self::Italic => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    line(&mut p, 19., 4., 10., 4.);
                    line(&mut p, 14., 20., 5., 20.);
                    line(&mut p, 15., 4., 9., 20.);
                    p
                })
            }
            Self::Strikethrough => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    p.move_to(pt(17., 5.))
                        .cubic_to(pt(14., 2.), pt(6., 2.), pt(6., 7.))
                        .cubic_to(pt(6., 9.), pt(8., 10.5), pt(12., 12.))
                        .cubic_to(pt(16., 13.5), pt(18., 15.), pt(18., 17.))
                        .cubic_to(pt(18., 22.), pt(9., 22.), pt(6., 19.));
                    line(&mut p, 3., 12., 21., 12.);
                    p
                })
            }
            Self::SquareCheck => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    add_rounded_rect(&mut p, 3., 3., 18., 18., 3.);
                    polyline(&mut p, &[(8., 12.), (11., 15.), (16., 9.)]);
                    p
                })
            }
            Self::Heading1 | Self::Heading2 | Self::Heading3 => {
                static PATHS: [OnceLock<Path>; 3] = [const { OnceLock::new() }; 3];
                let level = match self {
                    Self::Heading1 => 1,
                    Self::Heading2 => 2,
                    _ => 3,
                };
                PATHS[level - 1].get_or_init(|| {
                    let mut p = Path::new();
                    line(&mut p, 3., 5., 3., 19.);
                    line(&mut p, 12., 5., 12., 19.);
                    line(&mut p, 3., 12., 12., 12.);
                    match level {
                        1 => polyline(&mut p, &[(17., 13.), (20., 11.), (20., 19.)]),
                        2 => {
                            p.move_to(pt(16., 13.))
                                .cubic_to(pt(16., 10.), pt(22., 10.), pt(21., 14.))
                                .line_to(pt(16., 19.))
                                .line_to(pt(22., 19.));
                        }
                        _ => {
                            p.move_to(pt(16., 11.))
                                .line_to(pt(21., 11.))
                                .line_to(pt(18., 14.))
                                .cubic_to(pt(24., 14.), pt(21., 22.), pt(16., 18.));
                        }
                    }
                    p
                })
            }
            Self::List | Self::ListOrdered => {
                static PATHS: [OnceLock<Path>; 2] = [const { OnceLock::new() }; 2];
                let ordered = self == Self::ListOrdered;
                PATHS[usize::from(ordered)].get_or_init(|| {
                    let mut p = Path::new();
                    for y in [6., 12., 18.] {
                        line(&mut p, 9., y, 21., y);
                        if !ordered {
                            line(&mut p, 3., y, 4., y);
                        }
                    }
                    if ordered {
                        polyline(&mut p, &[(2., 5.), (4., 4.), (4., 9.)]);
                        p.move_to(pt(2., 15.))
                            .cubic_to(pt(2., 13.), pt(6., 13.), pt(5., 16.))
                            .line_to(pt(2., 20.))
                            .line_to(pt(6., 20.));
                    }
                    p
                })
            }
            Self::Quote => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    for x in [3., 14.] {
                        p.move_to(pt(x, 5.))
                            .line_to(pt(x + 7., 5.))
                            .line_to(pt(x + 7., 12.))
                            .cubic_to(pt(x + 7., 16.), pt(x + 5., 19.), pt(x + 1., 19.))
                            .line_to(pt(x + 1., 16.))
                            .line_to(pt(x + 4., 12.))
                            .line_to(pt(x, 12.))
                            .close();
                    }
                    p
                })
            }
            Self::Code => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(&mut p, &[(7., 7.), (2., 12.), (7., 17.)]);
                    line(&mut p, 14., 4., 10., 20.);
                    polyline(&mut p, &[(17., 7.), (22., 12.), (17., 17.)]);
                    p
                })
            }
            Self::Table => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    add_rounded_rect(&mut p, 3., 3., 18., 18., 2.);
                    line(&mut p, 3., 9., 21., 9.);
                    line(&mut p, 3., 15., 21., 15.);
                    line(&mut p, 12., 9., 12., 21.);
                    p
                })
            }
            Self::Link => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    p.move_to(pt(10., 13.))
                        .cubic_to(pt(12., 16.), pt(15., 15.), pt(17., 13.))
                        .line_to(pt(20., 10.))
                        .cubic_to(pt(25., 5.), pt(18., -1.), pt(13., 4.))
                        .line_to(pt(11., 6.));
                    p.move_to(pt(14., 11.))
                        .cubic_to(pt(12., 8.), pt(9., 9.), pt(7., 11.))
                        .line_to(pt(4., 14.))
                        .cubic_to(pt(-1., 19.), pt(6., 25.), pt(11., 20.))
                        .line_to(pt(13., 18.));
                    p
                })
            }
            Self::Hash => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    for i in [8., 16.] {
                        line(&mut p, 4., i, 20., i);
                        line(&mut p, i + 2., 3., i - 2., 21.);
                    }
                    p
                })
            }
            Self::Clock => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    add_circle(&mut p, 12., 12., 9.5);
                    polyline(&mut p, &[(12., 6.), (12., 12.), (16., 14.)]);
                    p
                })
            }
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
            Self::Calendar | Self::CalendarPlus => {
                static PATHS: [OnceLock<Path>; 2] = [const { OnceLock::new() }; 2];
                let plus = self == Self::CalendarPlus;
                PATHS[usize::from(plus)].get_or_init(|| {
                    let mut p = Path::new();
                    line(&mut p, 8.0, 2.0, 8.0, 6.0);
                    line(&mut p, 16.0, 2.0, 16.0, 6.0);
                    add_rounded_rect(&mut p, 3.0, 4.0, 18.0, 18.0, 2.0);
                    line(&mut p, 3.0, 10.0, 21.0, 10.0);
                    if plus {
                        line(&mut p, 12., 13., 12., 18.);
                        line(&mut p, 9.5, 15.5, 14.5, 15.5);
                    }
                    p
                })
            }
            Self::Share2 => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    for (x, y) in [(18., 5.), (6., 12.), (18., 19.)] {
                        add_circle(&mut p, x, y, 3.);
                    }
                    line(&mut p, 8.6, 10.5, 15.4, 6.5);
                    line(&mut p, 8.6, 13.5, 15.4, 17.5);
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
            Self::Minus => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    line(&mut p, 5., 12., 19., 12.);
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
                    polyline(
                        &mut p,
                        &[(19.0, 6.0), (18.0, 20.0), (6.0, 20.0), (5.0, 6.0)],
                    );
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
            Self::Copy => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    add_rounded_rect(&mut p, 8.0, 8.0, 14.0, 14.0, 2.0);
                    p.move_to(pt(4.0, 16.0))
                        .cubic_to(pt(2.9, 16.0), pt(2.0, 15.1), pt(2.0, 14.0))
                        .line_to(pt(2.0, 4.0))
                        .cubic_to(pt(2.0, 2.9), pt(2.9, 2.0), pt(4.0, 2.0))
                        .line_to(pt(14.0, 2.0))
                        .cubic_to(pt(15.1, 2.0), pt(16.0, 2.9), pt(16.0, 4.0));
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
            Self::ChevronsLeft | Self::ChevronsRight => {
                static PATHS: [OnceLock<Path>; 2] = [const { OnceLock::new() }; 2];
                let right = self == Self::ChevronsRight;
                PATHS[usize::from(right)].get_or_init(|| {
                    let mut path = Path::new();
                    let direction = if right { 1. } else { -1. };
                    for x in [8., 16.] {
                        let tail = x - direction * 3.;
                        polyline(
                            &mut path,
                            &[(tail, 6.), (x + direction * 3., 12.), (tail, 18.)],
                        );
                    }
                    path
                })
            }
            Self::ChevronLeft => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(&mut p, &[(15., 5.), (8., 12.), (15., 19.)]);
                    p
                })
            }
            Self::Ellipsis => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    for x in [5., 12., 19.] {
                        add_circle(&mut p, x, 12., 1.);
                    }
                    p
                })
            }
            Self::ListFilter => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    for (x, y) in [(3., 6.), (6., 12.), (10., 18.)] {
                        line(&mut p, x, y, 24. - x, y);
                    }
                    p
                })
            }
            Self::SlidersHorizontal => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    for (x, y) in [(15., 5.), (8., 12.), (15., 19.)] {
                        line(&mut p, 2., y, x - 2., y);
                        add_circle(&mut p, x, y, 2.);
                        line(&mut p, x + 2., y, 22., y);
                    }
                    p
                })
            }
            Self::StarFilled => Self::Star.path(),
            Self::Download => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(
                        &mut p,
                        &[(21.0, 15.0), (21.0, 20.0), (3.0, 20.0), (3.0, 15.0)],
                    );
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
            Self::Sun => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    add_circle(&mut p, 12.0, 12.0, 4.0);
                    line(&mut p, 12.0, 2.0, 12.0, 4.0);
                    line(&mut p, 12.0, 20.0, 12.0, 22.0);
                    line(&mut p, 4.93, 4.93, 6.34, 6.34);
                    line(&mut p, 17.66, 17.66, 19.07, 19.07);
                    line(&mut p, 2.0, 12.0, 4.0, 12.0);
                    line(&mut p, 20.0, 12.0, 22.0, 12.0);
                    line(&mut p, 6.34, 17.66, 4.93, 19.07);
                    line(&mut p, 19.07, 4.93, 17.66, 6.34);
                    p
                })
            }
            Self::Settings => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    add_circle(&mut p, 12.0, 12.0, 3.0);
                    add_circle(&mut p, 12.0, 12.0, 7.2);
                    line(&mut p, 12.0, 2.2, 12.0, 4.6);
                    line(&mut p, 12.0, 19.4, 12.0, 21.8);
                    line(&mut p, 2.2, 12.0, 4.6, 12.0);
                    line(&mut p, 19.4, 12.0, 21.8, 12.0);
                    line(&mut p, 5.1, 5.1, 6.8, 6.8);
                    line(&mut p, 17.2, 17.2, 18.9, 18.9);
                    line(&mut p, 18.9, 5.1, 17.2, 6.8);
                    line(&mut p, 6.8, 17.2, 5.1, 18.9);
                    p
                })
            }
            Self::Folder => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(
                        &mut p,
                        &[
                            (3.0, 6.0),
                            (4.0, 5.0),
                            (9.5, 5.0),
                            (11.5, 7.5),
                            (20.0, 7.5),
                            (21.0, 8.5),
                            (21.0, 18.5),
                            (20.0, 19.5),
                            (4.0, 19.5),
                            (3.0, 18.5),
                            (3.0, 6.0),
                        ],
                    );
                    p
                })
            }
            Self::Keyboard => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    add_rounded_rect(&mut p, 2.0, 5.0, 20.0, 14.0, 2.5);
                    line(&mut p, 6.0, 9.5, 7.5, 9.5);
                    line(&mut p, 10.5, 9.5, 12.0, 9.5);
                    line(&mut p, 15.0, 9.5, 16.5, 9.5);
                    line(&mut p, 7.5, 14.5, 16.5, 14.5);
                    p
                })
            }
            Self::RotateCcw => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(&mut p, &[(3.0, 5.0), (3.0, 10.0), (8.0, 10.0)]);
                    p.move_to(pt(3.5, 10.0))
                        .cubic_to(pt(4.8, 5.8), pt(8.6, 3.0), pt(13.0, 3.5))
                        .cubic_to(pt(17.8, 4.0), pt(21.2, 8.2), pt(20.8, 13.0))
                        .cubic_to(pt(20.4, 17.8), pt(16.2, 21.2), pt(11.4, 20.8))
                        .cubic_to(pt(8.2, 20.5), pt(5.5, 18.6), pt(4.2, 15.8));
                    p
                })
            }
            Self::ChevronDown => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(&mut p, &[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]);
                    p
                })
            }
            Self::ChevronRight => {
                static P: OnceLock<Path> = OnceLock::new();
                P.get_or_init(|| {
                    let mut p = Path::new();
                    polyline(&mut p, &[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)]);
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
    #[property]
    pub icon: Lucide,
    #[property]
    pub color: ThemedColor,
    #[property]
    pub stroke_width: Fixed,
}

impl Default for LucideIcon {
    fn default() -> Self {
        Self::new(Lucide::FileText, ColorToken::OnSurface)
    }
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

#[mirui::view(
    component = LucideIcon,
    name = "LucideIcon",
    priority = 70,
    invalidation = Visual
)]
pub fn lucide_icon_render(comp: component!(), theme: res!(Theme), paint: paint!()) {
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

    if comp.icon == Lucide::StarFilled {
        paint.draw(&DrawCommand::FillPath {
            path: comp.icon.path(),
            transform,
            paint: &stroke_paint,
            opa: 255,
            fill_rule: mirui::render::raster::FillRule::NonZero,
        });
    }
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
