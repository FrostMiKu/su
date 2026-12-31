use std::ops::{Add, Mul, Sub};

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub(super) struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn length_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }
}

impl Add for Vec2 {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Body {
    pub radius: f32,
    inverse_mass: f32,
}

impl Body {
    pub fn from_referring_pages(count: usize) -> Self {
        // Square-root growth with a soft limit keeps even large hubs responsive.
        let root = (count as f32).sqrt();
        let growth = root / (1. + root / 24.);
        Self {
            radius: 4.2 + 2. * growth,
            inverse_mass: (1. + 0.35 * growth).recip(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub a: usize,
    pub b: usize,
    pub weight: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Forces {
    pub center: i32,
    pub repulsion: i32,
    pub distance: i32,
    pub strength: i32,
}

impl Default for Forces {
    fn default() -> Self {
        Self {
            center: 4,
            repulsion: 46,
            distance: 78,
            strength: 32,
        }
    }
}

#[derive(Default)]
pub(super) struct Simulation {
    pub bodies: Vec<Body>,
    pub positions: Vec<Vec2>,
    pub edges: Vec<Edge>,
    pub neighbors: Vec<Vec<usize>>,
    pub order: Vec<usize>,
    velocity: Vec<Vec2>,
    force: Vec<Vec2>,
    tree: Vec<Cell>,
    heat: f32,
    forces: Forces,
}

impl Simulation {
    /// Start on a golden-angle spiral, with the most connected pages near the center.
    pub fn new(
        bodies: Vec<Body>,
        edges: Vec<Edge>,
        forces: Forces,
        priority: impl Fn(usize) -> bool,
    ) -> Self {
        let count = bodies.len();
        let mut neighbors = vec![vec![]; count];
        for &Edge { a, b, .. } in &edges {
            neighbors[a].push(b);
            neighbors[b].push(a);
        }
        let mut order: Vec<_> = (0..count).collect();
        order.sort_by_key(|&i| (!priority(i), std::cmp::Reverse(neighbors[i].len())));
        let mut positions = vec![Vec2::default(); order.len()];
        for (rank, &i) in order.iter().enumerate() {
            let (s, c) = (rank as f32 * 2.399_963_1).sin_cos();
            positions[i] = Vec2::new(c, s) * (56. * (rank as f32).sqrt());
        }
        // Seed leaves near their sole neighbor, so a group can spread outward
        // without its leaves first crossing the whole graph.
        for (i, links) in neighbors.iter().enumerate() {
            if let &[parent] = links.as_slice()
                && neighbors[parent].len() > 1
            {
                let v = positions[i];
                let direction = if v.length_sq() == 0. {
                    Vec2::new(1., 0.)
                } else {
                    v * (1. / v.length_sq().sqrt())
                };
                positions[i] = positions[parent] + direction * 65.;
            }
        }
        Self {
            bodies,
            neighbors,
            velocity: vec![Vec2::default(); order.len()],
            force: vec![Vec2::default(); order.len()],
            heat: if order.len() > 1 { 1. } else { 0. },
            positions,
            order,
            edges,
            tree: Vec::new(),
            forces,
        }
    }

    /// Align the long dimension once, while the graph is still warming up.
    pub fn orient(&mut self, viewport: Vec2) {
        if self.positions.len() < 3 {
            return;
        }
        let (lo, hi) = self.bounds();
        let span = hi - lo;
        if (span.x - span.y) * (viewport.x - viewport.y) < 0. {
            for v in self.positions.iter_mut().chain(&mut self.velocity) {
                std::mem::swap(&mut v.x, &mut v.y);
            }
        }
    }

    pub fn bounds(&self) -> (Vec2, Vec2) {
        if self.positions.is_empty() {
            return (Vec2::default(), Vec2::default());
        }
        let mut min = Vec2::new(f32::MAX, f32::MAX);
        let mut max = Vec2::new(f32::MIN, f32::MIN);
        for &p in &self.positions {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        (min, max)
    }

    pub fn configure(&mut self, forces: Forces) {
        if self.forces != forces {
            self.forces = forces;
            self.wake();
        }
    }

    pub fn wake(&mut self) {
        if self.positions.len() > 1 {
            self.heat = self.heat.max(0.7);
        }
    }

    pub fn running(&self) -> bool {
        self.heat > 0.015
    }

    pub fn move_node(&mut self, i: usize, pos: Vec2) {
        self.positions[i] = pos;
        self.velocity[i] = Vec2::default();
        self.wake();
    }

    pub fn tick(&mut self, pinned: Option<usize>) {
        if !self.running() {
            return;
        }
        let points = &self.positions;
        let mut extent = 1.0_f32;
        for (&p, f) in points.iter().zip(&mut self.force) {
            *f = Vec2::default();
            extent = extent.max(p.x.abs()).max(p.y.abs());
        }
        if points.len() <= 192 {
            for (i, &a) in points.iter().enumerate() {
                for (j, &b) in points[..i].iter().enumerate() {
                    let f = repel(a - b, 1.);
                    self.force[i] = self.force[i] + f;
                    self.force[j] = self.force[j] - f;
                }
            }
        } else {
            // Barnes-Hut approximation for distant groups of pages.
            self.tree.clear();
            self.tree.push(Cell::default());
            for &p in points {
                Cell::insert(&mut self.tree, p, extent);
            }
            for (&p, f) in points.iter().zip(&mut self.force) {
                *f = *f + self.tree[0].repulsion(&self.tree, p, extent);
            }
        }
        let config = self.forces;
        for (i, (force, &p)) in self.force.iter_mut().zip(points).enumerate() {
            let spread = 1. + self.neighbors[i].len().min(10) as f32 * 0.18;
            *force =
                *force * (config.repulsion as f32 * spread) - p * (config.center as f32 * 0.001);
        }
        for &Edge { a, b, weight } in &self.edges {
            let delta = points[b] - points[a];
            let length = delta.length_sq().sqrt().max(1.);
            let spring = delta
                * ((1. - config.distance as f32 / length)
                    * (config.strength as f32 * 0.001)
                    * weight);
            self.force[a] = self.force[a] + spring;
            self.force[b] = self.force[b] - spring;
        }
        for (i, p) in self.positions.iter_mut().enumerate() {
            if Some(i) == pinned {
                continue;
            }
            let acceleration = self.force[i] * self.bodies[i].inverse_mass;
            let v = (self.velocity[i] + acceleration) * 0.72;
            // Limit individual displacements, including hubs with many springs.
            self.velocity[i] = v * (14. / v.length_sq().sqrt().max(14.));
            *p = *p + self.velocity[i] * self.heat;
        }
        self.heat *= 0.98;
    }
}

fn repel(delta: Vec2, count: f32) -> Vec2 {
    delta * (count / delta.length_sq().max(64.))
}

#[derive(Default, Clone, Copy)]
struct Cell {
    count: f32,
    center: Vec2,
    children: Option<usize>,
}

impl Cell {
    // Children occupy four consecutive slots. Very close points share one leaf
    // so an exact overlap during dragging cannot cause unbounded subdivision.
    fn insert(tree: &mut Vec<Self>, p: Vec2, mut half: f32) {
        let mut i = 0;
        let mut mid = Vec2::default();
        loop {
            let old = tree[i];
            let count = old.count + 1.;
            tree[i].center = old.center + (p - old.center) * (1. / count);
            tree[i].count = count;
            if old.count == 0. || half < 0.5 {
                return;
            }
            let base = old.children.unwrap_or_else(|| {
                let start = tree.len();
                tree.resize(start + 4, Self::default());
                tree[start + quadrant(mid, old.center)] = old;
                tree[i].children = Some(start);
                start
            });
            let q = quadrant(mid, p);
            half *= 0.5;
            mid.x += if q & 1 == 0 { -half } else { half };
            mid.y += if q & 2 == 0 { -half } else { half };
            i = base + q;
        }
    }

    fn repulsion(&self, tree: &[Self], p: Vec2, half: f32) -> Vec2 {
        let delta = p - self.center;
        if let Some(base) = self.children
            && half * half * 9. > delta.length_sq()
        {
            let mut force = Vec2::default();
            for child in &tree[base..base + 4] {
                if child.count > 0. {
                    force = force + child.repulsion(tree, p, half * 0.5);
                }
            }
            return force;
        }
        repel(delta, self.count)
    }
}

fn quadrant(mid: Vec2, p: Vec2) -> usize {
    (p.x >= mid.x) as usize + 2 * (p.y >= mid.y) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greater_mass_reduces_acceleration_without_changing_the_neighbors_motion() {
        let step = |count| {
            let mut sim = Simulation::new(
                vec![
                    Body::from_referring_pages(count),
                    Body::from_referring_pages(0),
                ],
                vec![Edge {
                    a: 0,
                    b: 1,
                    weight: 1.,
                }],
                Forces::default(),
                |_| false,
            );
            let left = Vec2::new(-100., 0.);
            let right = Vec2::new(100., 0.);
            sim.move_node(0, left);
            sim.move_node(1, right);
            sim.tick(None);
            (sim.positions[0].x - left.x, right.x - sim.positions[1].x)
        };
        let light = step(0);
        let medium = step(4);
        let heavy = step(100);
        assert!(light.0 > medium.0 && medium.0 > heavy.0 && heavy.0 > 0.);
        assert_eq!(light.1, medium.1);
        assert_eq!(light.1, heavy.1);
    }

    #[test]
    fn springs_pull_connected_pages_together_and_drag_restarts_motion() {
        let mut sim = Simulation::new(
            vec![Body::from_referring_pages(0); 3],
            vec![Edge {
                a: 0,
                b: 1,
                weight: 1.,
            }],
            Forces::default(),
            |_| false,
        );
        sim.move_node(0, Vec2::new(400., 10.));
        for _ in 0..220 {
            sim.tick(Some(0));
        }
        assert!(!sim.running());
        let [a, b, c] = sim.positions[..] else {
            unreachable!()
        };
        assert_eq!(a, Vec2::new(400., 10.));
        assert!((a - b).length_sq() < (a - c).length_sq());
        sim.move_node(0, c);
        assert!(sim.running());
        sim.tick(None);
        assert_ne!(sim.positions[0], c);
    }

    #[test]
    fn large_graph_settles_even_when_nodes_overlap() {
        let mut sim = Simulation::new(
            vec![Body::from_referring_pages(0); 1000],
            vec![],
            Forces::default(),
            |_| false,
        );
        sim.move_node(23, sim.positions[22]);
        for _ in 0..220 {
            sim.tick(None);
        }
        assert!(!sim.running());
        assert!(sim.positions.iter().all(|p| p.length_sq().is_finite()));
    }
}
