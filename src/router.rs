//! Automatic wire router.
//!
//! Wires are routed with A* on a half-unit grid:
//! - they don't pass through part bodies,
//! - they don't share a track with a wire of another signal (net) (they may only cross at right angles),
//! - branches of the same net share a common trunk; a junction dot goes where they split,
//! - needless turns are avoided.
//! The result is only for drawing; it doesn't change the circuit's electrical meaning.

use std::cmp::Reverse;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{Hash, Hasher};

use eframe::egui::{Pos2, Vec2};

use crate::engine::Core;
use crate::model::{PinRef, pin_dir};

const S: f32 = 0.5;
const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

#[derive(Default)]
pub struct Routed {
    pub paths: HashMap<u32, Vec<Pos2>>,
    /// (position, id of a wire in that net: for the colour)
    pub junctions: Vec<(Pos2, u32)>,
}

/// A digest of the circuit, to tell whether the layout changed.
pub fn signature(core: &Core) -> u64 {
    let mut h = DefaultHasher::new();
    core.version.hash(&mut h);
    core.active.hash(&mut h);
    for c in &core.circuit().components {
        (c.id, c.x, c.y, c.rot, c.kind as u32).hash(&mut h);
    }
    for w in &core.circuit().wires {
        (w.id, w.a.comp, &w.a.pin, w.b.comp, &w.b.pin).hash(&mut h);
    }
    h.finish()
}

fn pin_geo(core: &Core, r: &PinRef) -> Option<(Pos2, Vec2)> {
    let c = core.circuit().comp(r.comp)?;
    let lay = core.layout_of(c);
    let p = lay.pin(&r.pin)?;
    let (dx, dy) = pin_dir(&lay, p);
    Some((Pos2::new(c.x as f32 + p.dx, c.y as f32 + p.dy), Vec2::new(dx, dy)))
}

struct Grid {
    x0: f32,
    y0: f32,
    nx: i32,
    ny: i32,
    blocked: Vec<bool>,
    /// edge owners: horizontal edge (k -> k+1), vertical edge (k -> k+nx); -1 free
    h_occ: Vec<i64>,
    v_occ: Vec<i64>,
    /// directions each net uses at a node (bits: 1 right, 2 left, 4 down, 8 up)
    node_dirs: Vec<Vec<(u32, u8)>>,
}

impl Grid {
    fn idx(&self, i: i32, j: i32) -> usize {
        (j * self.nx + i) as usize
    }
    fn ij(&self, k: usize) -> (i32, i32) {
        (k as i32 % self.nx, k as i32 / self.nx)
    }
    fn pos(&self, k: usize) -> Pos2 {
        let (i, j) = self.ij(k);
        Pos2::new(self.x0 + i as f32 * S, self.y0 + j as f32 * S)
    }
    fn node_of(&self, p: Pos2) -> usize {
        let i = (((p.x - self.x0) / S).round() as i32).clamp(0, self.nx - 1);
        let j = (((p.y - self.y0) / S).round() as i32).clamp(0, self.ny - 1);
        self.idx(i, j)
    }
    /// owner of the edge between a and its neighbour b
    fn edge(&self, a: usize, b: usize) -> i64 {
        let (lo, hi) = (a.min(b), a.max(b));
        if hi - lo == 1 { self.h_occ[lo] } else { self.v_occ[lo] }
    }
    fn add_dir(&mut self, k: usize, net: u32, bit: u8) {
        match self.node_dirs[k].iter_mut().find(|x| x.0 == net) {
            Some(x) => x.1 |= bit,
            None => self.node_dirs[k].push((net, bit)),
        }
    }
    fn set_edge(&mut self, a: usize, b: usize, net: u32) {
        let (lo, hi) = (a.min(b), a.max(b));
        if hi - lo == 1 {
            self.h_occ[lo] = net as i64;
        } else {
            self.v_occ[lo] = net as i64;
        }
    }
}

struct Uf(HashMap<(u32, String), (u32, String)>);
impl Uf {
    fn find(&mut self, k: &(u32, String)) -> (u32, String) {
        let mut cur = k.clone();
        loop {
            match self.0.get(&cur) {
                Some(p) if *p != cur => cur = p.clone(),
                _ => return cur,
            }
        }
    }
    fn union(&mut self, a: (u32, String), b: (u32, String)) {
        let ra = self.find(&a);
        let rb = self.find(&b);
        self.0.entry(ra.clone()).or_insert(ra.clone());
        self.0.insert(rb, ra);
    }
}

pub fn route_all(core: &Core) -> Routed {
    let circ = core.circuit();
    let mut out = Routed::default();
    if circ.wires.is_empty() {
        return out;
    }
    // bounds and obstacles
    let rects: Vec<(f32, f32, f32, f32)> = circ
        .components
        .iter()
        .map(|c| {
            let l = core.layout_of(c);
            (c.x as f32, c.y as f32, c.x as f32 + l.w, c.y as f32 + l.h)
        })
        .collect();
    let (mut minx, mut miny, mut maxx, mut maxy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for r in &rects {
        minx = minx.min(r.0);
        miny = miny.min(r.1);
        maxx = maxx.max(r.2);
        maxy = maxy.max(r.3);
    }
    let m = 4.0;
    let (x0, y0) = ((minx - m).floor(), (miny - m).floor());
    let nx = (((maxx + m).ceil() - x0) / S) as i32 + 1;
    let ny = (((maxy + m).ceil() - y0) / S) as i32 + 1;
    if (nx as i64) * (ny as i64) > 2_000_000 {
        return out; // too big: leave it to simple routing
    }
    let n = (nx * ny) as usize;
    let mut g = Grid {
        x0,
        y0,
        nx,
        ny,
        blocked: vec![false; n],
        h_occ: vec![-1; n],
        v_occ: vec![-1; n],
        node_dirs: vec![Vec::new(); n],
    };
    // a breadboard isn't an obstacle: wires pass over it (like jumper wires)
    for (r, c) in rects.iter().zip(&circ.components) {
        if c.kind == crate::model::Kind::Breadboard {
            continue;
        }
        let i0 = ((r.0 - x0) / S).ceil() as i32;
        let i1 = ((r.2 - x0) / S).floor() as i32;
        let j0 = ((r.1 - y0) / S).ceil() as i32;
        let j1 = ((r.3 - y0) / S).floor() as i32;
        for j in j0..=j1 {
            for i in i0..=i1 {
                if i >= 0 && j >= 0 && i < nx && j < ny {
                    let k = g.idx(i, j);
                    g.blocked[k] = true;
                }
            }
        }
    }

    // nets
    let mut uf = Uf(HashMap::new());
    for w in &circ.wires {
        uf.union((w.a.comp, w.a.pin.clone()), (w.b.comp, w.b.pin.clone()));
    }
    let mut net_ids: HashMap<(u32, String), u32> = HashMap::new();
    let mut wires: Vec<(u32, u32, Pos2, Vec2, Pos2, Vec2)> = Vec::new();
    for w in &circ.wires {
        let root = uf.find(&(w.a.comp, w.a.pin.clone()));
        let nid = net_ids.len() as u32;
        let net = *net_ids.entry(root).or_insert(nid);
        if let (Some((a, da)), Some((b, db))) = (pin_geo(core, &w.a), pin_geo(core, &w.b)) {
            wires.push((w.id, net, a, da, b, db));
        }
    }
    // short wires first: let them lay out neatly and the long ones go around them
    wires.sort_by(|x, y| {
        let lx = (x.2 - x.4).abs().dot(Vec2::splat(1.0));
        let ly = (y.2 - y.4).abs().dot(Vec2::splat(1.0));
        lx.partial_cmp(&ly).unwrap()
    });

    let mut net_wire: HashMap<u32, u32> = HashMap::new();
    // reserve the pin ends for their own nets up front: no other wire may pass there
    for &(_, net, a, da, b, db) in &wires {
        let sa = g.node_of(a + da * S);
        let sb = g.node_of(b + db * S);
        g.add_dir(sa, net, dir_from_vec(-da));
        g.add_dir(sb, net, dir_from_vec(-db));
    }

    for (wid, net, a, da, b, db) in wires {
        net_wire.entry(net).or_insert(wid);
        let sa = g.node_of(a + da * S);
        let sb = g.node_of(b + db * S);
        let path = astar(&g, sa, sb, net);
        let Some(path) = path else { continue };
        // occupy
        for s in path.windows(2) {
            g.set_edge(s[0], s[1], net);
            let d0 = dir_bit(&g, s[0], s[1]);
            let d1 = dir_bit(&g, s[1], s[0]);
            g.add_dir(s[0], net, d0);
            g.add_dir(s[1], net, d1);
        }

        // reduce to corner points
        let mut pts = vec![a];
        let ga = g.pos(sa);
        // if the pin isn't on the grid, add a right-angle waypoint
        if da.x != 0.0 {
            pts.push(Pos2::new(ga.x, a.y));
        } else {
            pts.push(Pos2::new(a.x, ga.y));
        }
        for &k in &path {
            pts.push(g.pos(k));
        }
        let gb = g.pos(sb);
        if db.x != 0.0 {
            pts.push(Pos2::new(gb.x, b.y));
        } else {
            pts.push(Pos2::new(b.x, gb.y));
        }
        pts.push(b);
        out.paths.insert(wid, simplify(pts));
    }
    for k in 0..g.node_dirs.len() {
        for &(net, bits) in &g.node_dirs[k] {
            if bits.count_ones() >= 3 {
                if let Some(&w) = net_wire.get(&net) {
                    out.junctions.push((g.pos(k), w));
                }
            }
        }
    }
    out
}

fn dir_bit(g: &Grid, from: usize, to: usize) -> u8 {
    let (i0, j0) = g.ij(from);
    let (i1, j1) = g.ij(to);
    match (i1 - i0, j1 - j0) {
        (1, _) => 1,
        (-1, _) => 2,
        (_, 1) => 4,
        _ => 8,
    }
}

fn dir_from_vec(v: Vec2) -> u8 {
    if v.x > 0.5 {
        1
    } else if v.x < -0.5 {
        2
    } else if v.y > 0.5 {
        4
    } else {
        8
    }
}

fn simplify(pts: Vec<Pos2>) -> Vec<Pos2> {
    let mut v: Vec<Pos2> = Vec::with_capacity(pts.len());
    for p in pts {
        if v.last().map(|q: &Pos2| q.distance(p) < 1e-4).unwrap_or(false) {
            continue;
        }
        if v.len() >= 2 {
            let a = v[v.len() - 2];
            let b = v[v.len() - 1];
            let collinear = ((a.x - b.x).abs() < 1e-4 && (b.x - p.x).abs() < 1e-4)
                || ((a.y - b.y).abs() < 1e-4 && (b.y - p.y).abs() < 1e-4);
            if collinear {
                v.pop();
            }
        }
        v.push(p);
    }
    v
}

/// State: node*5 + last direction (4 = start).
fn astar(g: &Grid, start: usize, goal: usize, net: u32) -> Option<Vec<usize>> {
    if start == goal {
        return Some(vec![start]);
    }
    let n = g.blocked.len();
    let mut cost = vec![u32::MAX; n * 5];
    let mut parent = vec![u32::MAX; n * 5];
    let mut heap = BinaryHeap::new();
    let (gi, gj) = g.ij(goal);
    let h = |k: usize| -> u32 {
        let (i, j) = g.ij(k);
        (((i - gi).abs() + (j - gj).abs()) * 10) as u32
    };
    let s0 = start * 5 + 4;
    cost[s0] = 0;
    heap.push(Reverse((h(start), s0)));
    let mut expansions = 0;
    while let Some(Reverse((_, s))) = heap.pop() {
        let k = s / 5;
        let ld = s % 5;
        if k == goal {
            let mut path = vec![k];
            let mut cur = s;
            while parent[cur] != u32::MAX {
                cur = parent[cur] as usize;
                path.push(cur / 5);
            }
            path.reverse();
            path.dedup();
            return Some(path);
        }
        expansions += 1;
        if expansions > 400_000 {
            return None;
        }
        let c = cost[s];
        let (i, j) = g.ij(k);
        // turning at a node used by another net looks like a connection: forbidden
        let crowded = g.node_dirs[k].iter().any(|x| x.0 != net);
        for (d, (di, dj)) in DIRS.iter().enumerate() {
            let (ni, nj) = (i + di, j + dj);
            if ni < 0 || nj < 0 || ni >= g.nx || nj >= g.ny {
                continue;
            }
            let nk = g.idx(ni, nj);
            if g.blocked[nk] && nk != goal && nk != start {
                continue;
            }
            // no U-turns
            if ld < 4 && (ld ^ 1) == d {
                continue;
            }
            if crowded && ld < 4 && ld != d {
                continue;
            }
            let owner = g.edge(k, nk);
            let mut step: u32 = if owner == net as i64 {
                2 // sharing the same net's track is cheap: branches split off a common trunk
            } else if owner >= 0 {
                600 // overlapping another signal: almost forbidden
            } else {
                10
            };
            if ld < 4 && ld != d {
                step += 25; // turn penalty
            }
            // entering another net's node: only a straight, right-angle crossing is allowed
            let horiz = d < 2;
            for &(o, bits) in &g.node_dirs[nk] {
                if o == net {
                    continue;
                }
                let straight_perp = if horiz { bits == 4 | 8 } else { bits == 1 | 2 };
                step += if straight_perp { 14 } else { 500 };
            }
            let ns = nk * 5 + d;
            let nc = c + step;
            if nc < cost[ns] {
                cost[ns] = nc;
                parent[ns] = s as u32;
                heap.push(Reverse((nc + h(nk), ns)));
            }
        }
    }
    None
}
