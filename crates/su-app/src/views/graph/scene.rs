use std::{collections::HashMap, rc::Rc};
use su_core::model::{GraphPage, PageGraph};

use super::physics::{Body, Edge, Simulation, Vec2};
use crate::models::GraphForces;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Filter {
    pub journals: bool,
    pub isolated: bool,
    pub focus: Option<i64>,
    pub revision: u64,
}

pub(super) struct Node {
    page: usize,
    pub matched: bool,
}

#[derive(Default)]
pub(super) struct Scene {
    pub graph: Rc<PageGraph>,
    pub filter: Filter,
    pub nodes: Vec<Node>,
    pub label_hits: Vec<(usize, Vec2, Vec2)>,
    pub sim: Simulation,
    pub origin: Vec2,
    pub size: Vec2,
    pub zoom: f32,
    center: Vec2,
    fit: bool,
    pub hover: Option<usize>,
    drag: Option<Drag>,
    pub dirty: bool,
}

#[derive(Clone, Copy)]
enum Drag {
    Node(usize, Vec2),
    Pan(Vec2),
}

const LARGE_GRAPH: usize = 500;

impl Scene {
    pub fn page(&self, i: usize) -> &GraphPage {
        &self.graph.pages[self.nodes[i].page]
    }

    /// Match page titles, then include exactly one hop of context in either direction.
    pub fn rebuild(
        &mut self,
        graph: Rc<PageGraph>,
        filter: Filter,
        query: &str,
        forces: GraphForces,
    ) {
        let by_id: HashMap<_, _> = graph
            .pages
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id, i))
            .collect();
        let local = filter.focus.is_some() || !query.is_empty();
        let allowed = |i: usize| filter.journals || !graph.pages[i].is_journal;
        let matched: Vec<_> = graph
            .pages
            .iter()
            .map(|p| {
                filter.focus.map_or_else(
                    || !query.is_empty() && p.name.to_lowercase().contains(query),
                    |id| p.id == id,
                )
            })
            .collect();
        let mut visible = vec![false; graph.pages.len()];
        let mut linked = vec![false; graph.pages.len()];
        let mut referring_pages = vec![0; graph.pages.len()];
        for l in &graph.links {
            let (a, b) = (by_id[&l.a], by_id[&l.b]);
            // Each pair occurs once. Count sources across the whole graph before filtering.
            referring_pages[a] += usize::from(l.b_to_a > 0);
            referring_pages[b] += usize::from(l.a_to_b > 0);
            if allowed(a) && allowed(b) {
                linked[a] = true;
                linked[b] = true;
                if matched[a] || matched[b] {
                    visible[a] = true;
                    visible[b] = true;
                }
            }
        }
        let mut nodes = Vec::new();
        let mut indices = vec![None; graph.pages.len()];
        for page in 0..graph.pages.len() {
            if allowed(page)
                && (filter.isolated || linked[page])
                && (!local || visible[page] || matched[page])
            {
                indices[page] = Some(nodes.len());
                nodes.push(Node {
                    page,
                    matched: matched[page],
                });
            }
        }
        let mut edges = Vec::new();
        for l in &graph.links {
            if let (Some(a), Some(b)) = (indices[by_id[&l.a]], indices[by_id[&l.b]]) {
                edges.push(Edge {
                    a,
                    b,
                    weight: 1. + (l.references() as f32).log2().min(5.) * 0.25,
                });
            }
        }
        let bodies = nodes
            .iter()
            .map(|node| Body::from_referring_pages(referring_pages[node.page]))
            .collect();
        let mut sim = Simulation::new(bodies, edges, forces, |i| nodes[i].matched);
        // Relax the initial spiral before the first frame. Large graphs warm up incrementally.
        for _ in 0..if nodes.len() > LARGE_GRAPH { 1 } else { 22 } {
            sim.tick(None);
        }
        sim.orient(self.size);
        *self = Self {
            graph,
            nodes,
            filter,
            sim,
            size: self.size,
            origin: self.origin,
            fit: true,
            dirty: true,
            ..Self::default()
        };
        self.fit_view();
    }

    pub fn step(&mut self, size: Vec2) -> bool {
        let resized = self.size != size;
        self.size = size;
        let running = self.sim.running();
        if running {
            let pinned = self.dragged();
            let steps = if self.nodes.len() > LARGE_GRAPH { 1 } else { 3 };
            for _ in 0..steps {
                self.sim.tick(pinned);
            }
        }
        if self.fit && (resized || running) {
            self.fit_view();
        }
        std::mem::take(&mut self.dirty) || resized || running
    }

    pub fn fit_view(&mut self) {
        let (min, max) = self.sim.bounds();
        self.fit = true;
        self.dirty = true;
        self.center = (min + max) * 0.5;
        let span = max - min;
        self.zoom = ((self.size.x - 110.) / span.x.max(1.))
            .min((self.size.y - 90.) / span.y.max(1.))
            .clamp(0.001, 1.65);
    }

    pub fn screen(&self, index: usize) -> Vec2 {
        (self.sim.positions[index] - self.center) * self.zoom + self.size * 0.5
    }

    fn world(&self, point: Vec2) -> Vec2 {
        self.center + (point - self.size * 0.5) * (1. / self.zoom.max(0.001))
    }

    pub fn zoom_at(&mut self, point: Vec2, scale: f32) {
        if self.drag.is_some() || self.nodes.is_empty() {
            return;
        }
        let before = self.world(point);
        self.zoom = (self.zoom * scale).clamp(0.001, 6.);
        self.center = self.center + (before - self.world(point));
        self.fit = false;
        self.dirty = true;
        self.set_hover(self.hit(point));
    }

    pub fn radius(&self, i: usize) -> f32 {
        (self.sim.bodies[i].radius * self.zoom.sqrt()).clamp(2.4, 26.)
    }

    pub fn hit(&self, p: Vec2) -> Option<usize> {
        (0..self.nodes.len())
            .filter_map(|i| {
                let d = (self.screen(i) - p).length_sq();
                (d <= self.radius(i).max(10.).powi(2)).then_some((i, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
            .or_else(|| {
                self.label_hits.iter().find_map(|&(i, min, max)| {
                    (p.x >= min.x && p.x <= max.x && p.y >= min.y && p.y <= max.y).then_some(i)
                })
            })
    }

    pub fn set_hover(&mut self, index: Option<usize>) {
        let next = self.dragged().or(index);
        if self.hover != next {
            self.hover = next;
            self.dirty = true;
        }
    }

    pub fn dragged(&self) -> Option<usize> {
        match self.drag {
            Some(Drag::Node(i, _)) => Some(i),
            _ => None,
        }
    }

    pub fn begin_drag(&mut self, point: Vec2) {
        if self.nodes.is_empty() {
            return;
        }
        self.fit = false;
        self.drag = Some(match self.hit(point) {
            Some(i) => Drag::Node(i, self.sim.positions[i] - self.world(point)),
            None => Drag::Pan(self.world(point)),
        });
        self.set_hover(None);
    }

    pub fn drag_to(&mut self, point: Vec2) {
        let pos = self.world(point);
        match self.drag {
            Some(Drag::Node(i, offset)) => self.sim.move_node(i, pos + offset),
            Some(Drag::Pan(anchor)) => self.center = self.center + (anchor - pos),
            None => return,
        }
        self.dirty = true;
    }

    pub fn end_drag(&mut self) {
        if self.dragged().is_some() {
            self.sim.wake();
        }
        self.drag = None;
        self.set_hover(None);
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use su_core::storage::SuStorage;

    #[test]
    fn radius_tracks_distinct_referring_pages_across_filters() {
        let mut db = SuStorage::open_in_memory().unwrap();
        db.create_block("目录", "[[单次]] [[重复]] #重复 [[主题]] [[目录]]")
            .unwrap();
        db.create_block("目录", "[[重复]]").unwrap();
        db.create_block("2026-12-31", "[[主题]]").unwrap();
        let graph = Rc::new(db.load_graph().unwrap());
        let mut scene = Scene::default();
        let mut filter = Filter {
            journals: true,
            isolated: true,
            ..Filter::default()
        };
        let radius = |scene: &Scene, name: &str| {
            let i = (0..scene.nodes.len())
                .find(|&i| scene.page(i).name == name)
                .unwrap();
            scene.radius(i)
        };
        scene.rebuild(graph.clone(), filter, "", GraphForces::default());
        scene.zoom = 1.;
        let topic = radius(&scene, "主题");
        assert!(radius(&scene, "目录") < radius(&scene, "单次"));
        assert_eq!(radius(&scene, "单次"), radius(&scene, "重复"));
        assert!(topic > radius(&scene, "重复"));

        filter.journals = false;
        scene.rebuild(graph, filter, "目录", GraphForces::default());
        scene.zoom = 1.;
        assert_eq!(radius(&scene, "主题"), topic);
    }
}
