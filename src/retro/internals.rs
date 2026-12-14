//! What is inside the 74HC chips: their logic gates, as in the datasheet's logic diagram.
//!
//! The same gate network is used to simulate the chip and to draw its inside when you zoom
//! in on it, so the gates you see light up are the gates that compute the outputs.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::chips::dip_io;
use crate::model::Kind;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GOp {
    Not,
    And,
    Nand,
    Or,
    Nor,
    /// Tri-state buffer: inputs (data, enable). Disabled it lets go of the line (0 on the net).
    Buf3,
}

/// Where a gate input comes from.
#[derive(Clone, Copy, Debug)]
pub enum Src {
    /// Input pin (index into the chip's inputs, as `dip_io` lists them).
    Pin(usize),
    /// Output of an earlier gate.
    Gate(usize),
}

pub struct IGate {
    pub op: GOp,
    pub ins: Vec<Src>,
    /// Centre in the chip body, grid units from the top-left corner.
    pub x: f32,
    pub y: f32,
    /// 1: inputs on the left, output on the right; -1: mirrored.
    pub face: f32,
    /// Drawing size in grid units.
    pub size: f32,
}

pub struct Internal {
    pub gates: Vec<IGate>,
    /// Output pin (index into the chip's outputs) -> the gate driving it.
    pub outs: Vec<(usize, usize)>,
    /// Index of the VCC input.
    pub vcc: usize,
}

impl Internal {
    /// Value of every gate output (no power: all 0).
    pub fn eval(&self, x: &[bool], nodes: &mut Vec<bool>) {
        nodes.clear();
        let v = |i: usize| x.get(i).copied().unwrap_or(false);
        let powered = v(self.vcc);
        for g in &self.gates {
            let get = |s: &Src, nodes: &Vec<bool>| match s {
                Src::Pin(i) => v(*i),
                Src::Gate(i) => nodes[*i],
            };
            let out = powered
                && match g.op {
                    GOp::Not => !get(&g.ins[0], nodes),
                    GOp::And => g.ins.iter().all(|s| get(s, nodes)),
                    GOp::Nand => !g.ins.iter().all(|s| get(s, nodes)),
                    GOp::Or => g.ins.iter().any(|s| get(s, nodes)),
                    GOp::Nor => !g.ins.iter().any(|s| get(s, nodes)),
                    GOp::Buf3 => get(&g.ins[1], nodes) && get(&g.ins[0], nodes),
                };
            nodes.push(out);
        }
    }
}

/// The gate network inside a 74HC chip (None for other parts).
pub fn internal(kind: Kind) -> Option<&'static Internal> {
    static CACHE: OnceLock<HashMap<Kind, Internal>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let mut m = HashMap::new();
            for k in [Kind::Hc00, Kind::Hc08, Kind::Hc32, Kind::Hc11, Kind::Hc04, Kind::Hc138, Kind::Hc541] {
                m.insert(k, build(k));
            }
            m
        })
        .get(&kind)
}

fn build(kind: Kind) -> Internal {
    let (ins, outs) = dip_io(kind);
    let pin = |n: &str| Src::Pin(ins.iter().position(|x| *x == n).unwrap_or_else(|| panic!("{kind:?} has no input {n}")));
    let out = |n: &str| outs.iter().position(|x| *x == n).unwrap();
    let mut gates: Vec<IGate> = Vec::new();
    let mut o: Vec<(usize, usize)> = Vec::new();
    let add = |gates: &mut Vec<IGate>, op: GOp, ins: Vec<Src>, x: f32, y: f32, face: f32, size: f32| -> usize {
        gates.push(IGate { op, ins, x, y, face, size });
        gates.len() - 1
    };
    match kind {
        Kind::Hc00 | Kind::Hc08 | Kind::Hc32 => {
            let op = match kind {
                Kind::Hc00 => GOp::Nand,
                Kind::Hc08 => GOp::And,
                _ => GOp::Or,
            };
            // gates 1, 2 by the left pins, 3, 4 by the right pins
            for (g, x, y, f) in [(1, 1.7, 1.5, 1.0), (2, 1.7, 4.5, 1.0), (3, 3.3, 5.5, -1.0), (4, 3.3, 2.5, -1.0)] {
                let i = add(&mut gates, op, vec![pin(&format!("{g}A")), pin(&format!("{g}B"))], x, y, f, 1.1);
                o.push((out(&format!("{g}Y")), i));
            }
        }
        Kind::Hc11 => {
            for (g, x, y, f) in [(1, 2.6, 1.7, 1.0), (2, 1.6, 4.0, 1.0), (3, 3.4, 5.6, -1.0)] {
                let i = add(&mut gates, GOp::And, ["A", "B", "C"].iter().map(|s| pin(&format!("{g}{s}"))).collect(), x, y, f, 1.1);
                o.push((out(&format!("{g}Y")), i));
            }
        }
        Kind::Hc04 => {
            for (g, x, y, f) in [(1, 1.6, 1.5, 1.0), (2, 1.6, 3.5, 1.0), (3, 1.6, 5.5, 1.0), (6, 3.4, 2.5, -1.0), (5, 3.4, 4.5, -1.0), (4, 3.4, 6.5, -1.0)] {
                let i = add(&mut gates, GOp::Not, vec![pin(&format!("{g}A"))], x, y, f, 0.8);
                o.push((out(&format!("{g}Y")), i));
            }
        }
        Kind::Hc138 => {
            // the address inputs and their inverted copies, the enable gate, then one 4-input
            // NAND per output: Yn is low when enabled and C B A = n
            let na = add(&mut gates, GOp::Not, vec![pin("A")], 1.1, 1.0, 1.0, 0.6);
            let nb = add(&mut gates, GOp::Not, vec![pin("B")], 1.1, 2.0, 1.0, 0.6);
            let nc = add(&mut gates, GOp::Not, vec![pin("C")], 1.1, 3.0, 1.0, 0.6);
            let ng1 = add(&mut gates, GOp::Not, vec![pin("G1")], 1.1, 6.0, 1.0, 0.6);
            let en = add(&mut gates, GOp::Nor, vec![pin("G2A"), pin("G2B"), Src::Gate(ng1)], 1.9, 5.0, 1.0, 0.8);
            for n in 0..8 {
                let bit = |b: usize, pos: &str, neg: usize| if n >> b & 1 == 1 { pin(pos) } else { Src::Gate(neg) };
                let y = 1.45 + n as f32 * 0.93;
                let i = add(&mut gates, GOp::Nand, vec![Src::Gate(en), bit(0, "A", na), bit(1, "B", nb), bit(2, "C", nc)], 3.65, y, 1.0, 0.8);
                o.push((out(&format!("Y{n}")), i));
            }
        }
        Kind::Hc541 => {
            // both /OE low: the enable line goes high and the eight buffers drive the outputs
            let en = add(&mut gates, GOp::Nor, vec![pin("OE1"), pin("OE2")], 1.9, 1.3, 1.0, 0.9);
            for n in 1..=8 {
                let i = add(&mut gates, GOp::Buf3, vec![pin(&format!("A{n}")), Src::Gate(en)], 3.7, n as f32 + 1.55, 1.0, 0.8);
                o.push((out(&format!("Y{n}")), i));
            }
        }
        _ => unreachable!(),
    }
    let vcc = ins.iter().position(|x| *x == "VCC").unwrap();
    Internal { gates, outs: o, vcc }
}
