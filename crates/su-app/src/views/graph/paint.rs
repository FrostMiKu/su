use std::{collections::HashMap, rc::Rc};

use mirui::prelude::*;
use mirui::render::command::DrawCommand;
use mirui::render::font::FontManager;
use mirui::ui::{ComputedRect, dirty::Dirty, view::PaintCtx};
use su_core::model::RichSpan;

use crate::models::{GraphStatus, Route};
use crate::theme::tokens;
use crate::views::rich_text::{
    draw_layout,
    layout::{RichLayout, layout_rich_spans},
};

use super::{
    GraphCanvas, input,
    physics::Vec2,
    scene::{Filter, Scene},
};

#[derive(Default)]
pub(super) struct Labels {
    layouts: HashMap<usize, RichLayout>,
}

#[system(order = PreRender, expect = GraphCanvas)]
pub fn sync_graph(
    views: query!(Entity, GraphCanvas),
    rects: query!(ComputedRect),
    commands: commands!(),
) {
    for (node, view) in views {
        if view.nav.top() != Some(Route::Graph) {
            continue;
        }
        let Some(rect) = rects
            .get(node)
            .map(|r| r.0)
            .filter(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO)
        else {
            continue;
        };
        let size = Vec2::new(rect.w.to_f32(), rect.h.to_f32());
        let mut scene = view.scene.borrow_mut();
        let data = match view.state.graph() {
            GraphStatus::Idle | GraphStatus::Loading => continue,
            GraphStatus::Ready(data) => data,
            GraphStatus::Failed => {
                const ERROR: &str = "载入失败，请重新打开关系图谱";
                if view.message.with_untracked(|s| s != ERROR) {
                    *scene = Scene::default();
                    view.labels.borrow_mut().layouts.clear();
                    view.summary.set(String::new());
                    view.hint.set(String::new());
                    view.message.set(ERROR.into());
                    commands.insert(node, Dirty);
                }
                continue;
            }
        };
        let mut filter = Filter {
            journals: view.state.graph_journals(),
            isolated: view.state.graph_isolated(),
            focus: view.state.graph_focus(),
            revision: view.state.graph_query().revision(),
        };
        let changed = !Rc::ptr_eq(&data, &scene.graph) && data != scene.graph;
        if changed || filter != scene.filter || scene.zoom == 0. {
            if let Some(id) = filter.focus
                && !data
                    .pages
                    .iter()
                    .any(|p| p.id == id && (filter.journals || !p.is_journal))
            {
                filter.focus = None;
                view.state.set_graph_focus(None);
            }
            let query = view
                .state
                .graph_query()
                .read(|s| s.trim().to_string().to_lowercase());
            scene.size = size;
            scene.rebuild(data, filter, &query, view.state.graph_forces());
            view.labels.borrow_mut().layouts.clear();
            view.summary.set(format!(
                "{} 个页面  ·  {} 条关联",
                scene.nodes.len(),
                scene.sim.edges.len()
            ));
            view.message.set(if scene.graph.pages.is_empty() {
                "创建页面并用 [[页面名]] 建立关联".into()
            } else if scene.nodes.is_empty() {
                "没有符合条件的页面".into()
            } else {
                String::new()
            });
            commands.remove::<mirui::ui::InteractionFeedback>(node);
        } else {
            scene.graph = data;
        }
        scene.sim.configure(view.state.graph_forces());
        if scene.step(size) {
            let hint = if let Some(i) = scene.hover {
                format!(
                    "{}  ·  {} 个相邻页面",
                    scene.page(i).name,
                    scene.sim.neighbors[i].len()
                )
            } else if scene.nodes.is_empty() {
                String::new()
            } else if size.x < 540. {
                "点击打开  ·  右键聚焦".to_string()
            } else {
                "点击打开  ·  右键聚焦  ·  拖动平移  ·  滚轮缩放".to_string()
            };
            if view.hint.with_untracked(|old| *old != hint) {
                view.hint.set(hint);
            }
            commands.insert(node, Dirty);
        }
    }
}

#[mirui::view(
    component = GraphCanvas,
    name = "GraphCanvas",
    priority = 80,
    invalidation = Visual,
    input = (
        input::tap::callback(),
        input::drag_start::callback(),
        input::drag_move::callback(),
        input::drag_end::callback(),
        input::drag_cancel::callback(),
        input::pinch::callback()
    ),
    systems = [sync_graph::system()]
)]
pub fn graph_render(
    view: component!(),
    fonts: res!(FontManager),
    theme: res!(Theme),
    paint: paint!(),
) {
    let mut scene = view.scene.borrow_mut();
    let rect = paint.rect();
    let origin = paint.transform().apply_point(Point::new(rect.x, rect.y));
    scene.origin = Vec2::new(origin.x.to_f32(), origin.y.to_f32());
    if scene.sim.running() {
        paint.request_frame();
    }
    draw_scene(
        paint,
        &theme,
        &fonts,
        &mut scene,
        &mut view.labels.borrow_mut(),
    );
}

fn draw_scene(
    paint: &mut PaintCtx<'_>,
    theme: &Theme,
    fonts: &FontManager,
    scene: &mut Scene,
    labels: &mut Labels,
) {
    let rect = paint.rect();
    let positions: Vec<_> = (0..scene.nodes.len())
        .map(|i| {
            let pos = scene.screen(i);
            Point::new(
                rect.x + Fixed::from_f32(pos.x),
                rect.y + Fixed::from_f32(pos.y),
            )
        })
        .collect();
    let mut lit = vec![false; positions.len()];
    if let Some(i) = scene.hover {
        lit[i] = true;
        for &j in &scene.sim.neighbors[i] {
            lit[j] = true;
        }
    }
    let dim = scene.hover.is_some();
    let accent = theme.resolve(ColorToken::Primary);
    let paper = theme.resolve(tokens::CANVAS);
    let line = theme.resolve(ColorToken::OnSurfaceVariant);
    for edge in &scene.sim.edges {
        let p1 = positions[edge.a];
        let p2 = positions[edge.b];
        if p1.x.max(p2.x) < rect.x
            || p1.x.min(p2.x) > rect.x + rect.w
            || p1.y.max(p2.y) < rect.y
            || p1.y.min(p2.y) > rect.y + rect.h
        {
            continue;
        }
        let active = scene.hover == Some(edge.a) || scene.hover == Some(edge.b);
        let weight = (edge.weight - 1.) * 0.85;
        paint.draw(&DrawCommand::Line {
            p1,
            p2,
            transform: paint.transform(),
            width: Fixed::from_f32(if active { 1.6 } else { 0.85 } + weight),
            color: if active { accent } else { line },
            opa: if active {
                195
            } else if dim {
                22
            } else {
                88
            },
        });
    }

    let mut occupancy = Occupancy::default();
    let mut candidates = Vec::new();
    for &i in &scene.sim.order {
        let p = positions[i];
        let radius = Fixed::from_f32(scene.radius(i));
        let area = Rect::new(p.x - radius, p.y - radius, radius * 2, radius * 2);
        if area.intersect(&rect).is_none() {
            continue;
        }
        let page = scene.page(i);
        let matched = scene.nodes[i].matched;
        let active = scene.hover == Some(i);
        let color = if matched || active {
            theme.resolve(ColorToken::Tertiary)
        } else if page.is_journal {
            theme.resolve(ColorToken::Secondary)
        } else {
            accent
        };
        let opa = if !dim || lit[i] { 255 } else { 64 };
        if active || matched {
            rounded(paint, area.inflate(Fixed::from_int(6)), color, 36);
        }
        rounded(paint, area.inflate(Fixed::from_f32(1.5)), paper, 255);
        rounded(paint, area, color, opa);
        if !page.is_explicit && !active && !matched {
            rounded(paint, area.inflate(-radius / 2), paper, 255);
        }
        occupancy.add(area);
        if !dim || lit[i] {
            candidates.push(i);
        }
    }
    if let Some(i) = scene.hover
        && let Some(at) = candidates.iter().position(|&j| j == i)
    {
        candidates.swap(0, at);
    }
    scene.label_hits.clear();
    let default_face = fonts
        .resolve(FontToken::Default.cache_key())
        .provider()
        .face_id();
    let fallback_face = fonts
        .resolve(crate::fonts::FONT_BODY_CJK.cache_key())
        .provider()
        .face_id();
    if labels.layouts.values().next().is_some_and(|layout| {
        layout.default_face_id != default_face || layout.fallback_face_id != fallback_face
    }) {
        labels.layouts.clear();
    }
    let mut remaining = ((scene.size.x * scene.size.y) / 3100.).max(12.) as usize;
    for i in candidates.into_iter().take(remaining * 6) {
        if remaining == 0 {
            break;
        }
        let active = scene.hover == Some(i);
        let node = &scene.nodes[i];
        let p = positions[i];
        let important = active || node.matched || lit[i];
        if !important && scene.zoom < 0.24 && scene.sim.neighbors[i].len() < 2 {
            continue;
        }
        let layout = labels.layouts.entry(i).or_insert_with(|| {
            let name = &scene.page(i).name;
            let title = if let Some((at, _)) = name.char_indices().nth(22) {
                format!("{}…", &name[..at])
            } else {
                name.to_owned()
            };
            layout_rich_spans(
                fonts,
                &[RichSpan::Text {
                    text: title,
                    style: Default::default(),
                }],
                12,
                false,
                false,
                false,
                Fixed::from_int(1024),
            )
        });
        let width = layout.caret_slots.last().map_or(Fixed::ZERO, |s| s.x_end);
        let pad = Fixed::from_int(4);
        let gap = Fixed::from_f32(scene.radius(i)) + pad;
        let x = (p.x - width / 2)
            .max(rect.x + pad)
            .min((rect.x + rect.w - width - pad).max(rect.x + pad));
        let h = layout.height;
        let below = Rect::new(x, p.y + gap, width, h);
        let above = Rect::new(x, p.y - gap - h, width, h);
        let area = [below, above].into_iter().find(|r| {
            r.y >= rect.y
                && r.y + h <= rect.y + rect.h
                && !occupancy.intersects(r.inflate(Fixed::from_int(2)))
        });
        let Some(area) = area.or_else(|| {
            active.then_some(if below.y + h <= rect.y + rect.h {
                below
            } else {
                above
            })
        }) else {
            continue;
        };
        let min = Vec2::new((area.x - rect.x).to_f32(), (area.y - rect.y).to_f32());
        let max = min + Vec2::new(width.to_f32(), h.to_f32());
        scene.label_hits.push((i, min, max));
        occupancy.add(area.inflate(Fixed::from_int(1)));
        remaining -= 1;
        for run in &mut layout.runs {
            run.color = if important || scene.sim.neighbors[i].len() >= 3 {
                ColorToken::OnSurface
            } else {
                ColorToken::OnSurfaceVariant
            }
            .into();
        }
        let bg = Rect::new(area.x - pad, area.y, area.w + pad * 2, area.h);
        rounded(paint, bg, paper, 255);
        draw_layout(paint, theme, layout, area);
    }
}

fn rounded(paint: &mut PaintCtx<'_>, area: Rect, color: Color, opa: u8) {
    paint.draw(&DrawCommand::Fill {
        area,
        color,
        opa,
        radius: area.h.min(area.w) / 2,
        transform: paint.transform(),
        quad: paint.quad(),
    });
}

/// Index label and node bounds in screen space so decluttering stays local.
#[derive(Default)]
struct Occupancy(HashMap<(i32, i32), Vec<Rect>>);

impl Occupancy {
    fn cells(rect: Rect) -> impl Iterator<Item = (i32, i32)> {
        let x = rect.x.to_int() / 64..=(rect.x + rect.w).to_int() / 64;
        let y = rect.y.to_int() / 32..=(rect.y + rect.h).to_int() / 32;
        x.flat_map(move |i| y.clone().map(move |j| (i, j)))
    }

    fn intersects(&self, area: Rect) -> bool {
        Self::cells(area).any(|key| {
            self.0
                .get(&key)
                .is_some_and(|v| v.iter().any(|r| r.intersect(&area).is_some()))
        })
    }

    fn add(&mut self, area: Rect) {
        for key in Self::cells(area) {
            self.0.entry(key).or_default().push(area);
        }
    }
}
