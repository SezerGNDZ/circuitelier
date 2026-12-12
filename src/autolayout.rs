//! Automatic layout: lines parts up with the Arduino pins they are connected to.
//!
//! Parts on the digital pins (top row) go above the board, parts on the analog / power pins (bottom
//! row) go below it. Parts wired straight to a pin sit in the row closest to the board, parts connected
//! to those (e.g. the LED behind a resistor) in an outer row. That keeps wires short and uncrossed.
//! Without an Arduino, parts are laid out on a grid in connection order.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::engine::Core;
use crate::model::{layout, Kind};

const POWER: &[&str] = &["GND", "GND2", "5V", "3V3"];
const GAP: i32 = 2;

#[derive(Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    fn hits(&self, o: &Rect, m: i32) -> bool {
        self.x < o.x + o.w + m && o.x < self.x + self.w + m && self.y < o.y + o.h + m && o.y < self.y + self.h + m
    }
}

/// `only`: place only these parts (the others stay put). None: rearrange everything except the Arduino
/// and breadboard (and parts plugged into the breadboard). Returns the number of parts placed.
pub fn arrange(core: &mut Core, only: Option<&[u32]>) -> usize {
    let mut circuit = core.circuit().clone();
    let mut pre: HashMap<u32, (i32, i32)> = HashMap::new();
    // if a new Arduino is to be placed too, do it first: below everything else
    if let Some(ids) = only {
        let has_fixed = circuit.components.iter().any(|c| c.kind == Kind::Arduino && !ids.contains(&c.id));
        if !has_fixed {
            if let Some(aid) = ids.iter().copied().find(|id| circuit.comp(*id).is_some_and(|c| c.kind == Kind::Arduino)) {
                let others: Vec<&crate::model::Component> = circuit.components.iter().filter(|c| !ids.contains(&c.id)).collect();
                let x = others.iter().map(|c| c.x).min().unwrap_or(0);
                let y = others.iter().map(|c| c.y + 12).max().unwrap_or(0).max(20);
                if let Some(c) = circuit.comp_mut(aid) {
                    c.x = x;
                    c.y = y;
                }
                pre.insert(aid, (x, y));
            }
        }
    }
    let only_v: Option<Vec<u32>> = only.map(|ids| ids.iter().copied().filter(|id| !pre.contains_key(id)).collect());
    let only = only_v.as_deref();
    let project = &core.project;
    let size = |id: u32| -> Option<(i32, i32)> {
        let c = circuit.comp(id)?;
        let l = layout(project, c);
        Some((l.w.ceil() as i32, l.h.ceil() as i32))
    };
    let rect_of = |id: u32| -> Option<Rect> {
        let c = circuit.comp(id)?;
        let (w, h) = size(id)?;
        Some(Rect { x: c.x, y: c.y, w, h })
    };
    let boards: Vec<Rect> = circuit.components.iter().filter(|c| c.kind == Kind::Breadboard).filter_map(|c| rect_of(c.id)).collect();
    let on_board = |id: u32| -> bool { rect_of(id).is_some_and(|r| boards.iter().any(|b| b.hits(&r, -1))) };

    let movable_all: Vec<u32> = match only {
        Some(ids) => ids.to_vec(),
        None => circuit
            .components
            .iter()
            .filter(|c| !matches!(c.kind, Kind::Arduino | Kind::Breadboard) && !on_board(c.id))
            .map(|c| c.id)
            .collect(),
    };
    let movable = movable_all;
    if movable.is_empty() && pre.is_empty() {
        return 0;
    }
    let moving: HashSet<u32> = movable.iter().copied().collect();
    let mut fixed: Vec<Rect> = circuit.components.iter().filter(|c| !moving.contains(&c.id)).filter_map(|c| rect_of(c.id)).collect();

    // adjacency: part -> [(neighbour part, own pin, neighbour's pin)]
    let mut adj: HashMap<u32, Vec<(u32, String, String)>> = HashMap::new();
    for w in &circuit.wires {
        adj.entry(w.a.comp).or_default().push((w.b.comp, w.a.pin.clone(), w.b.pin.clone()));
        adj.entry(w.b.comp).or_default().push((w.a.comp, w.b.pin.clone(), w.a.pin.clone()));
    }

    let mut placed: HashMap<u32, (i32, i32)> = pre.clone();
    let ard = circuit.components.iter().find(|c| c.kind == Kind::Arduino && !moving.contains(&c.id));

    if let Some(ard) = ard {
        let al = layout(project, ard);
        let (ax, ay, aw, ah) = (ard.x, ard.y, al.w.ceil() as i32, al.h.ceil() as i32);
        // each part's depth, side (true = top) and target x
        let mut depth: HashMap<u32, usize> = HashMap::new();
        let mut side: HashMap<u32, bool> = HashMap::new();
        let mut parent: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut anchor: HashMap<u32, f32> = HashMap::new();
        let mut q = VecDeque::new();
        for &id in &movable {
            let mut xs = Vec::new();
            let mut top = 0i32;
            for (nb, _mine, theirs) in adj.get(&id).into_iter().flatten() {
                if *nb != ard.id || POWER.contains(&theirs.as_str()) {
                    continue;
                }
                if let Some(p) = al.pin(theirs) {
                    xs.push(ax as f32 + p.dx);
                    top += if p.dy < al.h / 2.0 { 1 } else { -1 };
                }
            }
            if !xs.is_empty() {
                depth.insert(id, 1);
                side.insert(id, top >= 0);
                anchor.insert(id, xs.iter().sum::<f32>() / xs.len() as f32);
                q.push_back(id);
            }
        }
        while let Some(id) = q.pop_front() {
            let d = depth[&id];
            for (nb, _, _) in adj.get(&id).into_iter().flatten() {
                if !moving.contains(nb) || depth.contains_key(nb) {
                    if depth.get(nb) == Some(&(d + 1)) {
                        parent.entry(*nb).or_default().push(id);
                    }
                    continue;
                }
                depth.insert(*nb, d + 1);
                side.insert(*nb, side[&id]);
                parent.entry(*nb).or_default().push(id);
                q.push_back(*nb);
            }
        }
        let max_d = depth.values().copied().max().unwrap_or(0);
        for top in [true, false] {
            // outwards from the board's edge
            let mut edge = if top { ay - GAP - 1 } else { ay + ah + GAP + 1 };
            for d in 1..=max_d {
                let mut row: Vec<u32> = movable.iter().copied().filter(|id| depth.get(id) == Some(&d) && side.get(id) == Some(&top)).collect();
                if row.is_empty() {
                    continue;
                }
                let target = |id: u32, placed: &HashMap<u32, (i32, i32)>| -> f32 {
                    if let Some(a) = anchor.get(&id) {
                        return *a;
                    }
                    let ps: Vec<f32> = parent
                        .get(&id)
                        .into_iter()
                        .flatten()
                        .filter_map(|p| placed.get(p).map(|(x, _)| *x as f32 + size(*p).map(|s| s.0 as f32 / 2.0).unwrap_or(0.0)))
                        .collect();
                    if ps.is_empty() { (ax + aw / 2) as f32 } else { ps.iter().sum::<f32>() / ps.len() as f32 }
                };
                let mut tx: Vec<(u32, f32)> = row.drain(..).map(|id| (id, target(id, &placed))).collect();
                tx.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
                let row_h = tx.iter().filter_map(|(id, _)| size(*id).map(|s| s.1)).max().unwrap_or(2);
                let mut right = i32::MIN / 2;
                for (id, t) in tx {
                    let (w, h) = size(id).unwrap_or((3, 3));
                    let y = if top { edge - h } else { edge };
                    let mut x = ((t - w as f32 / 2.0).round() as i32).max(right + GAP);
                    let mut r = Rect { x, y, w, h };
                    let mut guard = 0;
                    while let Some(o) = fixed.iter().find(|o| o.hits(&r, 1)) {
                        x = o.x + o.w + GAP;
                        r.x = x;
                        guard += 1;
                        if guard > 200 {
                            break;
                        }
                    }
                    placed.insert(id, (x, y));
                    fixed.push(r);
                    right = x + w;
                }
                edge = if top { edge - row_h - GAP - 1 } else { edge + row_h + GAP + 1 };
            }
        }
        // parts not connected to the board by a signal pin (power only or nothing): a column right of the board
        let rest: Vec<u32> = movable.iter().copied().filter(|id| !placed.contains_key(id)).collect();
        place_grid(&rest, ax + aw + GAP * 2, ay, &size, &mut fixed, &mut placed);
    } else {
        // no Arduino: a grid in connection order (BFS)
        let mut order = Vec::new();
        let mut seen = HashSet::new();
        for &start in &movable {
            if !seen.insert(start) {
                continue;
            }
            let mut q = VecDeque::from([start]);
            while let Some(id) = q.pop_front() {
                order.push(id);
                for (nb, _, _) in adj.get(&id).into_iter().flatten() {
                    if moving.contains(nb) && seen.insert(*nb) {
                        q.push_back(*nb);
                    }
                }
            }
        }
        let x0 = fixed.iter().map(|r| r.x + r.w).max().map(|x| x + GAP * 2).unwrap_or(0);
        let y0 = fixed.iter().map(|r| r.y).min().unwrap_or(0);
        place_grid(&order, x0, y0, &size, &mut fixed, &mut placed);
    }

    let n = placed.len();
    for (id, (x, y)) in placed {
        core.move_component(id, x, y);
    }
    core.touch();
    core.fit_req = true;
    n
}

/// Lays parts out row by row (row width ~40 units).
fn place_grid(ids: &[u32], x0: i32, y0: i32, size: &dyn Fn(u32) -> Option<(i32, i32)>, fixed: &mut Vec<Rect>, placed: &mut HashMap<u32, (i32, i32)>) {
    let (mut x, mut y, mut row_h) = (x0, y0, 0);
    for &id in ids {
        let (w, h) = size(id).unwrap_or((3, 3));
        if x > x0 && x + w > x0 + 40 {
            x = x0;
            y += row_h + GAP + 1;
            row_h = 0;
        }
        let mut r = Rect { x, y, w, h };
        let mut guard = 0;
        while let Some(o) = fixed.iter().find(|o| o.hits(&r, 1)) {
            r.y = o.y + o.h + GAP;
            guard += 1;
            if guard > 200 {
                break;
            }
        }
        placed.insert(id, (r.x, r.y));
        fixed.push(r);
        x = r.x + w + GAP;
        row_h = row_h.max(h + (r.y - y));
    }
}
