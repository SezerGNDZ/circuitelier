//! Simulation engine.
//!
//! The circuit (custom components included) is flattened into a "netlist". Pins joined by
//! wires share the same net. A net's value is the OR of the outputs driving it
//! (like redstone). Every element works with a 1-tick delay, so circuits with feedback
//! (latches, flip-flops, oscillators) just work.
//! Clocked elements (flip-flop, register, counter, RAM...) act on the rising edge of CLK.

use std::collections::HashMap;

use crate::avr::{Drive, F_CPU, Mcu};
use crate::elec::{EPart, EReading, EWire, Elec};
use crate::screen::Screen;
use crate::model::{Circuit, Kind, Project, layout, parse_rom};

#[derive(Clone, Copy, Debug)]
enum Src {
    None,
    /// Part index in the root circuit (reads the switch/button/input state).
    Root(usize),
    Const(u32),
}

#[derive(Clone, Debug)]
struct Gate {
    kind: Kind,
    ins: Vec<usize>,
    outs: Vec<usize>,
    val: Vec<bool>,
    counter: u32,
    period: u32,
    src: Src,
    key: String,
    /// Internal state: register value, RAM/ROM contents, random seed, delay history...
    mem: Vec<u64>,
    prev_clk: bool,
}

#[derive(Clone)]
struct Saved {
    val: Vec<bool>,
    counter: u32,
    mem: Vec<u64>,
    prev_clk: bool,
}

#[derive(Default)]
pub struct Sim {
    pub compiled_version: Option<u64>,
    gates: Vec<Gate>,
    nets: Vec<bool>,
    root_pins: HashMap<(u32, String), usize>,
    pub ticks: u64,
    pub error: Option<String>,
    pub gate_count: usize,
    pub elec: Elec,
    /// Arduino CPUs (by part key) and a digest of the loaded program.
    pub mcus: HashMap<String, (u64, Mcu)>,
    /// Clock cycles run per tick (0 = assume 20 ticks/s).
    pub mcu_cycles: u64,
    /// Screen states (by part key).
    pub screens: HashMap<String, Screen>,
    /// Real waveform of buzzers wired straight to an Arduino pin, 44.1 kHz samples (0..1).
    pub audio: Vec<f32>,
    audio_frac: f64,
    /// Buzzers whose sound comes from the waveform (part ids in the root circuit).
    pub audio_direct: Vec<u32>,
    /// The Z80 computer built from the wiring, if the circuit has a Z80.
    pub console: Option<crate::retro::console::Console>,
    console_saved: HashMap<String, crate::retro::console::Saved>,
    /// Gates of the Z80 and the video chip (their output pins are set by the console).
    console_gates: (Option<usize>, Option<usize>),
    /// Fast path for pure logic circuits: the gates driving each net (gate, output),
    /// the logic sources, and the gates whose outputs changed. Empty: not built yet.
    drivers: Vec<Vec<(u32, u16)>>,
    sources: Vec<usize>,
    dirty: Vec<usize>,
}

pub const AUDIO_RATE: f64 = 44_100.0;

/// Sound samples from a pin's level during a step: each sample is the fraction of that interval the pin was HIGH.
/// If the pin stayed HIGH for the whole step, it produces 2300 Hz like an active buzzer.
fn render_pin(out: &mut [f32], t0: u64, dur: u64, start: bool, edges: &[(u64, bool)]) {
    let n = out.len();
    if n == 0 || dur == 0 {
        return;
    }
    if edges.is_empty() {
        if start {
            for (i, s) in out.iter_mut().enumerate() {
                let ph = (i as f64 * 2300.0 / AUDIO_RATE).fract();
                *s += if ph < 0.5 { 0.8 } else { 0.0 };
            }
        }
        return;
    }
    let mut level = start;
    let mut e = 0;
    let per = dur as f64 / n as f64;
    for (i, s) in out.iter_mut().enumerate() {
        let a = t0 as f64 + i as f64 * per;
        let b = a + per;
        let mut t = a;
        let mut hi = 0.0;
        while e < edges.len() && (edges[e].0 as f64) < b {
            let et = (edges[e].0 as f64).max(a);
            if level {
                hi += et - t;
            }
            t = et;
            level = edges[e].1;
            e += 1;
        }
        if level {
            hi += b - t;
        }
        *s += (hi / per) as f32;
    }
}

/// The Arduino a screen is connected to, and its pins.
struct ScreenBind {
    key: String,
    kind: Kind,
    /// index of the Arduino's electric part
    ard: usize,
    /// Arduino pin number for each terminal (if wired straight to the same Arduino)
    pins: Vec<Option<usize>>,
    addr: u8,
    powered: bool,
    /// Fixed level of the terminals not connected to the Arduino (bit = terminal).
    static_hi: u32,
}

/// Parallel LCD: RS and D0-D7 are read on the falling edge of E.
fn feed_lcd(scr: &mut Screen, b: &ScreenBind, log: &[(u64, u32)]) {
    let Screen::Lcd { chip, e_prev, .. } = scr else { return };
    // terminal on an Arduino pin: the pin's level; otherwise the fixed voltage in the circuit
    // (floating RS/RW/D terminals read 1 thanks to the chip's pull-ups)
    let bit = |bits: u32, t: usize| match b.pins.get(t).copied().flatten() {
        Some(p) => bits >> p & 1 != 0,
        None => b.static_hi & (1 << t) != 0,
    };
    for &(t, bits) in log {
        let e = bit(bits, 5);
        // if RW = 1 the chip is in read mode: writes are ignored
        if *e_prev && !e && !bit(bits, 4) {
            let d = (0..8).fold(0u8, |acc, i| acc | ((bit(bits, 6 + i) as u8) << i));
            chip.strobe(bit(bits, 3), d, Some(t));
        }
        *e_prev = e;
    }
}

struct Uf {
    p: Vec<usize>,
}

impl Uf {
    fn add(&mut self) -> usize {
        self.p.push(self.p.len());
        self.p.len() - 1
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.p[x] != x {
            self.p[x] = self.p[self.p[x]];
            x = self.p[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.p[a] = b;
        }
    }
}

/// (part, pin) -> (union-find id, is it an electric terminal)
type PinMap = HashMap<(u32, String), (usize, bool)>;

fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h | 1
}

fn initial_mem(kind: Kind, data: &str, key: &str) -> Vec<u64> {
    match kind {
        Kind::Ram => vec![0; 16],
        Kind::Rom => {
            let mut m: Vec<u64> = parse_rom(data).into_iter().map(|b| b as u64).collect();
            m.resize(16, 0);
            m
        }
        Kind::Random => vec![hash_str(key)],
        Kind::SrLatch | Kind::DFlip | Kind::JkFlip | Kind::TFlip | Kind::Reg4 | Kind::Reg8
        | Kind::Counter4 | Kind::Shift4 | Kind::Delay => vec![0],
        _ => vec![],
    }
}

fn flatten(
    p: &Project,
    circ: &Circuit,
    is_root: bool,
    path: &str,
    uf: &mut Uf,
    gates: &mut Vec<Gate>,
    elec: &mut Elec,
    stack: &mut Vec<String>,
) -> Result<PinMap, String> {
    let mut pins: PinMap = HashMap::new();
    // breadboard: each strip is one node; world position of a hole -> strip node
    let mut holes: HashMap<(i32, i32), usize> = HashMap::new();
    for c in circ.components.iter().filter(|c| c.kind == Kind::Breadboard) {
        let strips: Vec<usize> = (0..64).map(|_| uf.add()).collect();
        if is_root {
            elec.bb.insert(c.id, strips.clone());
        }
        for h in crate::model::bb_holes() {
            let n = strips[h.strip];
            pins.insert((c.id, h.name.clone()), (n, true));
            holes.entry((c.x + h.dx, c.y + h.dy)).or_insert(n);
        }
    }
    for (idx, c) in circ.components.iter().enumerate() {
        if c.kind == Kind::Breadboard {
            continue;
        }
        let lay = layout(p, c);
        let mut ins = Vec::new();
        let mut outs = Vec::new();
        let mut terms: Vec<(String, usize)> = Vec::new();
        for pi in &lay.pins {
            let n = uf.add();
            pins.entry((c.id, pi.name.clone())).or_insert((n, pi.elec));
            if pi.elec {
                terms.push((pi.name.clone(), n));
                // if a leg sits in a breadboard hole: connection without a wire
                let (hx, hy) = (c.x as f32 + pi.dx, c.y as f32 + pi.dy);
                if hx.fract() == 0.0 && hy.fract() == 0.0 {
                    if let Some(&s) = holes.get(&(hx as i32, hy as i32)) {
                        elec.wires.push(EWire { a: n, b: s, wire: None, i: 0.0 });
                    }
                }
            } else if pi.output {
                outs.push(n)
            } else {
                ins.push(n)
            }
        }
        if c.kind.is_electric() {
            // order the terminals as the kind defines them
            let t: Vec<usize> = c
                .kind
                .terminals()
                .iter()
                .filter_map(|name| terms.iter().find(|(n, _)| n == name).map(|x| x.1))
                .collect();
            let key = format!("{path}/{}", c.id);
            let probe_gate = if c.kind == Kind::Probe {
                gates.push(Gate {
                    kind: Kind::Probe,
                    ins: vec![],
                    outs: outs.clone(),
                    val: vec![false; outs.len()],
                    counter: 0,
                    period: 1,
                    src: Src::None,
                    key: format!("{key}#probe"),
                    mem: vec![],
                    prev_clk: false,
                });
                Some(gates.len() - 1)
            } else {
                None
            };
            elec.parts.push(EPart {
                kind: c.kind,
                terms: t,
                src: if is_root { Some(idx) } else { None },
                const_on: c.on,
                param: c.param(),
                color: c.value,
                ctrl: ins.first().copied(),
                probe_gate,
                comp: if is_root { Some(c.id) } else { None },
                key,
                on: false,
                burnt: false,
                cond: 0,
                state: 0.0,
                pin_pulse: vec![],
                pin_freq: vec![],
                pending: false,
                r: EReading::default(),
                drive: if c.kind == Kind::Arduino { vec![Drive::HiZ; 20] } else { vec![] },
                pin_v: vec![],
                pin_i: vec![],
                data: if c.kind == Kind::Arduino { c.data.clone() } else { String::new() },
                eeprom: if c.kind == Kind::Arduino { c.eeprom.clone() } else { String::new() },
            });
            continue;
        }
        let key = format!("{path}/{}", c.id);
        let mut push = |src: Src| {
            gates.push(Gate {
                kind: c.kind,
                val: vec![false; outs.len()],
                ins: ins.clone(),
                outs: outs.clone(),
                counter: 0,
                period: c.period.max(1),
                src,
                mem: initial_mem(c.kind, &c.data, &key),
                key: key.clone(),
                prev_clk: false,
            })
        };
        match c.kind {
            Kind::Lamp | Kind::PinOut | Kind::Hex | Kind::NumDisp | Kind::SevenSeg => {}
            Kind::PinIn => {
                if is_root {
                    push(Src::Root(idx))
                }
            }
            Kind::Switch | Kind::Button => {
                if is_root { push(Src::Root(idx)) } else { push(Src::Const(c.on as u32)) }
            }
            Kind::HexIn => {
                if is_root { push(Src::Root(idx)) } else { push(Src::Const(c.value)) }
            }
            Kind::Custom => {
                let Some(def) = p.def(&c.def) else {
                    return Err(tf!("Component definition '{name}' not found", name = &c.def));
                };
                if stack.contains(&c.def) || stack.len() > 64 {
                    return Err(tf!("'{name}' is used inside itself (loop)", name = &c.def));
                }
                stack.push(c.def.clone());
                let inner = flatten(p, &def.circuit, false, &key, uf, gates, elec, stack)?;
                stack.pop();
                let (iins, iouts) = def.circuit.interface();
                for (pid, name) in iins {
                    if let (Some(&(o, _)), Some(&(i, _))) =
                        (pins.get(&(c.id, name)), inner.get(&(pid, "Q".to_string())))
                    {
                        uf.union(o, i);
                    }
                }
                for (pid, name) in iouts {
                    if let (Some(&(o, _)), Some(&(i, _))) =
                        (pins.get(&(c.id, name)), inner.get(&(pid, "A".to_string())))
                    {
                        uf.union(o, i);
                    }
                }
            }
            _ => push(Src::None),
        }
    }
    for w in &circ.wires {
        if let (Some(&(a, ea)), Some(&(b, eb))) =
            (pins.get(&(w.a.comp, w.a.pin.clone())), pins.get(&(w.b.comp, w.b.pin.clone())))
        {
            match (ea, eb) {
                (false, false) => uf.union(a, b),
                (true, true) => elec.wires.push(EWire { a, b, wire: if is_root { Some(w.id) } else { None }, i: 0.0 }),
                _ => {} // an electric terminal and a logic pin can't be connected
            }
        }
    }
    Ok(pins)
}

/// Turns a bit slice into a number (first element = lowest bit).
fn num(b: &[bool]) -> u64 {
    b.iter().enumerate().fold(0, |acc, (i, &v)| acc | ((v as u64) << i))
}

fn bits(v: u64, n: usize) -> Vec<bool> {
    (0..n).map(|i| (v >> i) & 1 == 1).collect()
}

fn source_value(src: Src, root: &Circuit) -> u32 {
    match src {
        Src::Root(i) => root
            .components
            .get(i)
            .map(|c| if c.kind == Kind::HexIn { c.value } else { c.on as u32 })
            .unwrap_or(0),
        Src::Const(v) => v,
        Src::None => 0,
    }
}

fn source_bits(kind: Kind, v: u32, n: usize) -> Vec<bool> {
    if kind == Kind::HexIn { bits(v as u64, n) } else { vec![v != 0; n] }
}

/// Computes an element's new outputs.
fn eval(g: &mut Gate, x: &[bool], root: &Circuit) -> Vec<bool> {
    let v = |i: usize| x.get(i).copied().unwrap_or(false);
    // rising edge for clocked elements
    let mut rising = |clk_idx: usize| {
        let c = v(clk_idx);
        let r = c && !g.prev_clk;
        g.prev_clk = c;
        r
    };
    let q_nq = |q: bool| vec![q, !q];
    match g.kind {
        Kind::Power => vec![true],
        Kind::Switch | Kind::Button | Kind::PinIn | Kind::HexIn => {
            source_bits(g.kind, source_value(g.src, root), g.outs.len())
        }
        Kind::Clock => {
            g.counter += 1;
            let cur = g.val.first().copied().unwrap_or(false);
            if g.counter >= g.period {
                g.counter = 0;
                vec![!cur]
            } else {
                vec![cur]
            }
        }
        Kind::Npn => vec![v(0) && v(1)],
        Kind::Pnp => vec![v(0) && !v(1)],
        Kind::Buf => vec![v(0)],
        Kind::Not => vec![!v(0)],
        Kind::And => vec![v(0) && v(1)],
        Kind::Or => vec![v(0) || v(1)],
        Kind::Nand => vec![!(v(0) && v(1))],
        Kind::Nor => vec![!(v(0) || v(1))],
        Kind::Xor => vec![v(0) != v(1)],
        Kind::Xnor => vec![v(0) == v(1)],
        Kind::And3 => vec![v(0) && v(1) && v(2)],
        Kind::Or3 => vec![v(0) || v(1) || v(2)],
        Kind::Delay => {
            let d = g.period.clamp(1, 64);
            let h = (g.mem[0] << 1) | v(0) as u64;
            g.mem[0] = if d >= 64 { h } else { h & ((1u64 << d) - 1) };
            vec![(g.mem[0] >> (d - 1)) & 1 == 1]
        }
        Kind::SrLatch => {
            if v(0) && !v(1) {
                g.mem[0] = 1;
            } else if v(1) && !v(0) {
                g.mem[0] = 0;
            }
            q_nq(g.mem[0] == 1)
        }
        Kind::DFlip => {
            if rising(1) {
                g.mem[0] = v(0) as u64;
            }
            q_nq(g.mem[0] == 1)
        }
        Kind::JkFlip => {
            if rising(2) {
                g.mem[0] = match (v(0), v(1)) {
                    (true, false) => 1,
                    (false, true) => 0,
                    (true, true) => g.mem[0] ^ 1,
                    _ => g.mem[0],
                };
            }
            q_nq(g.mem[0] == 1)
        }
        Kind::TFlip => {
            if rising(1) && v(0) {
                g.mem[0] ^= 1;
            }
            q_nq(g.mem[0] == 1)
        }
        Kind::Reg4 => {
            if rising(5) && v(4) {
                g.mem[0] = num(&x[0..4]);
            }
            bits(g.mem[0], 4)
        }
        Kind::Reg8 => {
            if rising(9) && v(8) {
                g.mem[0] = num(&x[0..8]);
            }
            bits(g.mem[0], 8)
        }
        Kind::Counter4 => {
            let edge = rising(0);
            if v(2) {
                g.mem[0] = 0;
            } else if edge && v(1) {
                g.mem[0] = (g.mem[0] + 1) & 15;
            }
            let mut o = bits(g.mem[0], 4);
            o.push(g.mem[0] == 15 && v(1));
            o
        }
        Kind::Shift4 => {
            if rising(1) {
                g.mem[0] = ((g.mem[0] << 1) | v(0) as u64) & 15;
            }
            bits(g.mem[0], 4)
        }
        Kind::Ram => {
            let a = num(&x[0..4]) as usize;
            if rising(9) && v(8) {
                g.mem[a] = num(&x[4..8]);
            }
            bits(g.mem[a], 4)
        }
        Kind::Rom => bits(g.mem[num(&x[0..4]) as usize], 8),
        Kind::HalfAdd => vec![v(0) != v(1), v(0) && v(1)],
        Kind::FullAdd => {
            let s = v(0) as u8 + v(1) as u8 + v(2) as u8;
            vec![s & 1 == 1, s >= 2]
        }
        Kind::Adder4 => {
            let s = num(&x[0..4]) + num(&x[4..8]) + v(8) as u64;
            let mut o = bits(s, 4);
            o.push(s > 15);
            o
        }
        Kind::Cmp4 => {
            let (a, b) = (num(&x[0..4]), num(&x[4..8]));
            vec![a == b, a > b, a < b]
        }
        Kind::Alu4 => {
            let (a, b) = (num(&x[0..4]), num(&x[4..8]));
            let (r, c) = match (v(9), v(8)) {
                (false, false) => {
                    let s = a + b;
                    (s & 15, s > 15)
                }
                (false, true) => {
                    let s = a + (!b & 15) + 1;
                    (s & 15, s > 15)
                }
                (true, false) => (a & b, false),
                (true, true) => (a | b, false),
            };
            let mut o = bits(r, 4);
            o.push(c);
            o.push(r == 0);
            o
        }
        Kind::Mux2 => vec![if v(2) { v(1) } else { v(0) }],
        Kind::Mux4 => vec![v(num(&x[4..6]) as usize)],
        Kind::Demux4 => {
            let s = num(&x[1..3]) as usize;
            (0..4).map(|i| i == s && v(0)).collect()
        }
        Kind::Dec2 => {
            let s = num(&x[0..2]) as usize;
            (0..4).map(|i| i == s && v(2)).collect()
        }
        Kind::Dec3 => {
            let s = num(&x[0..3]) as usize;
            (0..8).map(|i| i == s && v(3)).collect()
        }
        Kind::Enc4 => match (0..4).rev().find(|&i| v(i)) {
            Some(i) => vec![i & 1 == 1, i & 2 == 2, true],
            None => vec![false, false, false],
        },
        Kind::Random => {
            if rising(0) {
                let mut s = g.mem[0];
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                g.mem[0] = s;
                vec![s & 1 == 1]
            } else {
                g.val.clone()
            }
        }
        Kind::Osc => {
            // runs while powered: VCC high, GND not
            vec![v(0) && !v(1) && !g.val.first().copied().unwrap_or(false)]
        }
        Kind::Gamepad => {
            // active low: a held button pulls its line to ground
            let b = crate::retro::gamepad::buttons();
            (0..g.outs.len()).map(|i| b >> i & 1 == 0).collect()
        }
        k if crate::retro::chips::is_glue(k) => {
            let mut o = Vec::new();
            crate::retro::chips::glue_eval(k, x, &mut o);
            o.resize(g.outs.len(), false);
            o
        }
        _ => g.val.clone(),
    }
}

impl Sim {
    pub fn compile(&mut self, p: &Project, root: &Circuit, version: u64) {
        self.drivers.clear();
        let mut old: HashMap<String, Saved> = HashMap::new();
        for g in self.gates.drain(..) {
            old.insert(g.key, Saved { val: g.val, counter: g.counter, mem: g.mem, prev_clk: g.prev_clk });
        }
        let mut old_e: HashMap<String, (bool, bool, u32, f32)> = HashMap::new();
        for e in self.elec.parts.drain(..) {
            old_e.insert(e.key, (e.on, e.burnt, e.cond, e.state));
        }
        self.elec.wires.clear();
        let mut uf = Uf { p: Vec::new() };
        let mut gates = Vec::new();
        let mut stack = Vec::new();
        self.compiled_version = Some(version);
        let mut elec = std::mem::take(&mut self.elec);
        elec.bb.clear();
        let res = flatten(p, root, true, "", &mut uf, &mut gates, &mut elec, &mut stack);
        match res {
            Ok(pins) => {
                self.error = None;
                let mut compact: HashMap<usize, usize> = HashMap::new();
                let mut id = |uf: &mut Uf, x: usize| {
                    let r = uf.find(x);
                    let n = compact.len();
                    *compact.entry(r).or_insert(n)
                };
                for g in &mut gates {
                    for n in g.ins.iter_mut().chain(g.outs.iter_mut()) {
                        *n = id(&mut uf, *n);
                    }
                    if let Some(s) = old.remove(&g.key) {
                        if s.val.len() == g.val.len() {
                            g.val = s.val;
                            g.counter = s.counter;
                            g.prev_clk = s.prev_clk;
                            // the ROM is always read from its current contents
                            if g.kind != Kind::Rom && s.mem.len() == g.mem.len() {
                                g.mem = s.mem;
                            }
                        }
                    }
                }
                for e in &mut elec.parts {
                    for t in e.terms.iter_mut() {
                        *t = id(&mut uf, *t);
                    }
                    e.ctrl = e.ctrl.map(|c| id(&mut uf, c));
                    if let Some(&(on, burnt, cond, state)) = old_e.get(&e.key) {
                        e.state = state;
                        e.on = on;
                        e.burnt = burnt;
                        e.cond = cond;
                        e.pending = on;
                    }
                }
                for w in &mut elec.wires {
                    w.a = id(&mut uf, w.a);
                    w.b = id(&mut uf, w.b);
                }
                for strips in elec.bb.values_mut() {
                    for n in strips.iter_mut() {
                        *n = id(&mut uf, *n);
                    }
                }
                self.root_pins = pins.into_iter().map(|(k, (v, _))| (k, id(&mut uf, v))).collect();
                // Arduinos: if the program hasn't changed the running CPU is kept
                let mut old_m = std::mem::take(&mut self.mcus);
                for e in &elec.parts {
                    if e.kind != Kind::Arduino || e.data.trim().is_empty() {
                        continue;
                    }
                    let h = hash_str(&e.data);
                    match old_m.remove(&e.key) {
                        Some((oh, m)) if oh == h => {
                            self.mcus.insert(e.key.clone(), (h, m));
                        }
                        old => {
                            if let Ok(mut m) = Mcu::new(&e.data) {
                                // uploading a new program doesn't erase the EEPROM (same on a real board)
                                match old {
                                    Some((_, o)) => {
                                        m.eeprom = o.eeprom;
                                        m.ee_writes = o.ee_writes;
                                        m.ee_wear = o.ee_wear;
                                        m.ee_dirty = o.ee_dirty;
                                    }
                                    None => m.set_eeprom_hex(&e.eeprom),
                                }
                                self.mcus.insert(e.key.clone(), (h, m));
                            }
                        }
                    }
                }
                elec.finalize();
                // screens: state is kept, new ones start blank
                let mut old_s = std::mem::take(&mut self.screens);
                for e in &elec.parts {
                    let fresh = match e.kind {
                        Kind::LcdPar | Kind::LcdI2c => Screen::lcd(),
                        Kind::Oled => Screen::Oled(Default::default()),
                        _ => continue,
                    };
                    let keep = old_s.remove(&e.key).filter(|s| matches!((s, &fresh), (Screen::Lcd { .. }, Screen::Lcd { .. }) | (Screen::Oled(_), Screen::Oled(_))));
                    self.screens.insert(e.key.clone(), keep.unwrap_or(fresh));
                }
                self.elec = elec;
                self.nets = vec![false; compact.len()];
                self.gate_count = gates.len();
                self.gates = gates;
                self.refresh(root);
                self.build_console(root);
            }
            Err(e) => {
                if let Some(c) = self.console.take() {
                    c.save(&mut self.console_saved);
                }
                self.console_gates = (None, None);
                self.error = Some(e);
                self.elec = Elec::default();
                self.gates.clear();
                self.root_pins.clear();
                self.nets.clear();
                self.gate_count = 0;
            }
        }
    }

    /// Resets all state (memories, clocks).
    pub fn reset(&mut self, root: &Circuit) {
        for g in &mut self.gates {
            g.val.iter_mut().for_each(|v| *v = false);
            g.counter = 0;
            g.prev_clk = false;
            if g.kind != Kind::Rom && g.kind != Kind::Random {
                g.mem.iter_mut().for_each(|m| *m = 0);
            }
        }
        self.elec.reset();
        for (_, m) in self.mcus.values_mut() {
            m.reset();
        }
        for s in self.screens.values_mut() {
            *s = match s {
                Screen::Lcd { .. } => Screen::lcd(),
                Screen::Oled(_) => Screen::Oled(Default::default()),
            };
        }
        for p in &mut self.elec.parts {
            p.drive.iter_mut().for_each(|d| *d = Drive::HiZ);
        }
        if let Some(c) = &mut self.console {
            c.reset();
        }
        self.ticks = 0;
        self.refresh(root);
        self.set_console_pins();
        self.recompute_nets();
    }

    /// Reads the sources and recomputes the net values (time doesn't advance).
    pub fn refresh(&mut self, root: &Circuit) {
        for g in &mut self.gates {
            if g.kind.is_logic_source() {
                g.val = source_bits(g.kind, source_value(g.src, root), g.outs.len());
            } else if g.kind == Kind::Power {
                g.val.iter_mut().for_each(|x| *x = true);
            }
        }
        self.recompute_nets();
        let probes = self.elec.solve(root, &self.nets);
        if !probes.is_empty() {
            for (gi, v) in probes {
                if let Some(g) = self.gates.get_mut(gi) {
                    g.val = vec![v];
                }
            }
            self.recompute_nets();
        }
    }

    fn build_drivers(&mut self) {
        self.drivers = vec![Vec::new(); self.nets.len()];
        self.sources.clear();
        for (gi, g) in self.gates.iter().enumerate() {
            for (k, &o) in g.outs.iter().enumerate() {
                self.drivers[o].push((gi as u32, k as u16));
            }
            if g.kind.is_logic_source() || g.kind == Kind::Power {
                self.sources.push(gi);
            }
        }
        // the nets must match the gates before going incremental
        self.recompute_nets();
    }

    /// Updates the nets driven by the gates in `dirty`.
    fn apply_dirty(&mut self) {
        for &gi in &self.dirty {
            let g = &self.gates[gi];
            for (k, &o) in g.outs.iter().enumerate() {
                self.nets[o] = if g.val.get(k).copied().unwrap_or(false) {
                    true
                } else {
                    self.drivers[o].iter().any(|&(d, j)| self.gates[d as usize].val.get(j as usize).copied().unwrap_or(false))
                };
            }
        }
    }

    fn recompute_nets(&mut self) {
        self.nets.iter_mut().for_each(|n| *n = false);
        for g in &self.gates {
            for (o, &v) in g.outs.iter().zip(&g.val) {
                if v {
                    self.nets[*o] = true;
                }
            }
        }
    }

    /// Advances one tick. Returns true if an output other than clock/random changed.
    pub fn tick(&mut self, root: &Circuit) -> bool {
        // pure logic (no Arduino, Z80 or electric parts): only the nets of gates that
        // changed are updated
        let fast = self.mcus.is_empty() && self.console.is_none() && self.elec.parts.is_empty();
        if fast {
            if self.drivers.len() != self.nets.len() {
                self.build_drivers();
            }
            self.dirty.clear();
            for &gi in &self.sources {
                let g = &mut self.gates[gi];
                let nv = if g.kind == Kind::Power { vec![true; g.outs.len()] } else { source_bits(g.kind, source_value(g.src, root), g.outs.len()) };
                if nv != g.val {
                    g.val = nv;
                    self.dirty.push(gi);
                }
            }
            self.apply_dirty();
        } else {
            self.refresh(root);
        }
        self.dirty.clear();
        let nets = &self.nets;
        let mut changed = false;
        let mut x: Vec<bool> = Vec::new();
        // Every gate reads the nets as they were before this tick and they are only
        // recomputed afterwards, so new values can be written straight away.
        for (gi, g) in self.gates.iter_mut().enumerate() {
            // plain gates: no allocation
            let n = |k: usize| g.ins.get(k).is_some_and(|&j| nets[j]);
            let fast = match g.kind {
                Kind::Buf => Some(n(0)),
                Kind::Not => Some(!n(0)),
                Kind::And => Some(n(0) && n(1)),
                Kind::Or => Some(n(0) || n(1)),
                Kind::Nand => Some(!(n(0) && n(1))),
                Kind::Nor => Some(!(n(0) || n(1))),
                Kind::Xor => Some(n(0) != n(1)),
                Kind::Xnor => Some(n(0) == n(1)),
                Kind::And3 => Some(n(0) && n(1) && n(2)),
                Kind::Or3 => Some(n(0) || n(1) || n(2)),
                _ => None,
            };
            if let (Some(b), Some(v)) = (fast, g.val.first_mut()) {
                if *v != b {
                    *v = b;
                    changed = true;
                    self.dirty.push(gi);
                }
                continue;
            }
            x.clear();
            x.extend(g.ins.iter().map(|&n| nets[n]));
            let nv = eval(g, &x, root);
            if !matches!(g.kind, Kind::Clock | Kind::Random | Kind::Osc) && nv != g.val {
                changed = true;
            }
            // if a signal is still travelling inside a delay, it hasn't settled
            if g.kind == Kind::Delay {
                let d = g.period.clamp(1, 64);
                let full = if d >= 64 { u64::MAX } else { (1u64 << d) - 1 };
                if g.mem[0] != 0 && g.mem[0] != full {
                    changed = true;
                }
            }
            if nv != g.val {
                self.dirty.push(gi);
            }
            g.val = nv;
        }
        if fast {
            self.apply_dirty();
            self.ticks += 1;
            return changed;
        }
        if self.run_mcus(root) {
            changed = true;
        }
        if self.console.is_some() {
            self.recompute_nets();
            let dt = if self.mcu_cycles == 0 { 0.05 } else { self.mcu_cycles as f64 / F_CPU as f64 };
            let mut pcm = Vec::new();
            if let Some(c) = &mut self.console {
                c.run(dt, &self.nets, &mut pcm, true);
            }
            if !pcm.is_empty() {
                self.audio.extend_from_slice(&pcm);
                let cap = (AUDIO_RATE * 0.5) as usize;
                if self.audio.len() > cap {
                    let d = self.audio.len() - cap;
                    self.audio.drain(..d);
                }
            }
            self.set_console_pins();
        }
        let dt = if self.mcu_cycles == 0 { 0.05 } else { self.mcu_cycles as f32 / F_CPU as f32 };
        if self.elec.step_relays(dt) {
            changed = true;
        }
        self.ticks += 1;
        self.refresh(root);
        changed
    }

    /// Builds the Z80 computer from the wiring (after the netlist is compiled).
    fn build_console(&mut self, root: &Circuit) {
        use crate::retro::console::{self, GlueGate, Netlist};
        if let Some(c) = self.console.take() {
            c.save(&mut self.console_saved);
        }
        self.console_gates = (None, None);
        if !root.components.iter().any(|c| c.kind == Kind::Z80) {
            self.console_saved.clear();
            return;
        }
        let n = self.nets.len();
        let mut driven = vec![false; n];
        let mut power = vec![false; n];
        let mut glue = Vec::new();
        for g in &self.gates {
            for &o in &g.outs {
                driven[o] = true;
                if g.kind == Kind::Power {
                    power[o] = true;
                }
            }
            if console::is_comb(g.kind) {
                glue.push(GlueGate { kind: g.kind, ins: g.ins.clone(), outs: g.outs.clone() });
            }
        }
        let nl = Netlist { root, pins: &self.root_pins, glue, n_nets: n, driven, power, values: &self.nets };
        self.console = console::build(&nl, &mut self.console_saved);
        self.console_saved.clear();
        if let Some(c) = &self.console {
            let key = |id: Option<u32>| id.and_then(|id| self.gates.iter().position(|g| g.key == format!("/{id}")));
            self.console_gates = (key(Some(c.z80_id)), key(c.vdp_id));
        }
        self.set_console_pins();
        self.recompute_nets();
    }

    /// Shows the Z80 and video chip pin levels on their output nets.
    fn set_console_pins(&mut self) {
        let Some(c) = &self.console else { return };
        if let Some(g) = self.console_gates.0.and_then(|i| self.gates.get_mut(i)) {
            let v = c.z80_outputs();
            if v.len() == g.outs.len() {
                g.val = v;
            }
        }
        if let Some(g) = self.console_gates.1.and_then(|i| self.gates.get_mut(i)) {
            let v = c.vdp_outputs();
            if v.len() == g.outs.len() {
                g.val = v;
            }
        }
    }

    /// Runs until the circuit settles (or max ticks). (ticks run, did it settle)
    pub fn settle(&mut self, root: &Circuit, max: u64) -> (u64, bool) {
        for i in 0..max {
            if !self.tick(root) {
                return (i + 1, true);
            }
        }
        (max, false)
    }

    /// Runs the Arduinos for one tick. True if pin behaviour changed.
    /// Works in 1 ms slices; when a pin changes the circuit is re-solved right away, so the
    /// board reads the result of its own outputs (e.g. a pull-up) in the next millisecond.
    fn run_mcus(&mut self, root: &Circuit) -> bool {
        if self.mcus.is_empty() {
            return false;
        }
        let total = if self.mcu_cycles == 0 { F_CPU / 20 } else { self.mcu_cycles };
        let chunk = F_CPU / 1000;
        let mut left = total;
        let mut changed = false;
        let binds = self.screen_binds(root);
        // sound: watch the pins of buzzers wired straight to an Arduino pin
        let mut buzz: Vec<(usize, usize, u32, bool, u64)> = Vec::new(); // (Arduino part, pin, part id, start level, start cycle)
        self.audio_direct.clear();
        for (k, p) in self.elec.parts.iter().enumerate() {
            if p.kind != Kind::Buzzer {
                continue;
            }
            if let Some(&(ap, pin)) = self.elec.sig_src.get(&k) {
                let comp = p.key.trim_start_matches('/').parse::<u32>().unwrap_or(u32::MAX);
                if let Some((_, m)) = self.mcus.get(&self.elec.parts[ap].key) {
                    let high = matches!(m.drives().get(pin), Some(Drive::Out(v)) if *v > 2.5) && m.out_bits() >> pin & 1 != 0;
                    buzz.push((ap, pin, comp, high, m.cycles));
                }
                self.audio_direct.push(comp);
            }
        }
        for p in self.elec.parts.iter() {
            if let Some((_, m)) = self.mcus.get_mut(&p.key) {
                m.watch = 0;
                m.edges.clear();
            }
        }
        for &(ap, pin, ..) in &buzz {
            if let Some((_, m)) = self.mcus.get_mut(&self.elec.parts[ap].key) {
                m.watch |= 1 << pin;
            }
        }
        while left > 0 {
            let n = left.min(chunk);
            left -= n;
            let mut any = false;
            let mut feeds: Vec<(usize, Vec<(u64, u32)>, Vec<crate::avr::I2c>)> = Vec::new();
            for (ap, p) in self.elec.parts.iter_mut().enumerate() {
                if p.kind != Kind::Arduino {
                    continue;
                }
                let Some((_, m)) = self.mcus.get_mut(&p.key) else { continue };
                let mut lv = [false; 20];
                let mut vv = [0.0f32; 20];
                for i in 0..20 {
                    let v = p.pin_v.get(i).copied().unwrap_or(0.0);
                    vv[i] = v;
                    // Schmitt trigger: below 1.5 V is 0, above 3 V is 1, in between keeps the previous value
                    lv[i] = if v > 3.0 { true } else if v < 1.5 { false } else { m.pin_in[i] };
                }
                m.set_inputs(lv, vv, &p.drive);
                m.run(n);
                if !m.pin_log.is_empty() || !m.i2c_log.is_empty() {
                    feeds.push((ap, std::mem::take(&mut m.pin_log), std::mem::take(&mut m.i2c_log)));
                }
                let mut d = m.drives().to_vec();
                // fast software-generated signal (tone, software PWM): average duty cycle
                for (i, (tog, duty)) in m.take_activity().into_iter().enumerate() {
                    if tog >= 2 && matches!(d[i], Drive::Out(v) if v == 0.0 || v == 5.0) {
                        d[i] = Drive::Out(5.0 * duty);
                    }
                }
                if d != p.drive {
                    p.drive = d;
                    any = true;
                }
            }
            for (ap, log, i2c) in feeds {
                for b in binds.iter().filter(|b| b.ard == ap && b.powered) {
                    let Some(scr) = self.screens.get_mut(&b.key) else { continue };
                    match b.kind {
                        Kind::LcdPar => feed_lcd(scr, b, &log),
                        Kind::LcdI2c => i2c.iter().for_each(|&ev| scr.pcf_i2c(ev, b.addr)),
                        _ => {
                            if let Screen::Oled(o) = scr {
                                i2c.iter().for_each(|&ev| o.i2c(ev, b.addr));
                            }
                        }
                    }
                    changed = true;
                }
            }
            if any {
                changed = true;
                self.elec.dirty = true;
                self.elec.solve(root, &self.nets);
            }
        }
        // this step's sound
        let want = total as f64 * AUDIO_RATE / F_CPU as f64 + self.audio_frac;
        let ns = want.floor() as usize;
        self.audio_frac = want - ns as f64;
        let mut pcm = vec![0.0f32; ns];
        for &(ap, pin, _, start, t0) in &buzz {
            if let Some((_, m)) = self.mcus.get(&self.elec.parts[ap].key) {
                let ev: Vec<(u64, bool)> = m.edges.iter().filter(|e| e.1 as usize == pin).map(|e| (e.0, e.2)).collect();
                render_pin(&mut pcm, t0, total, start, &ev);
            }
        }
        if !buzz.is_empty() {
            self.audio.extend_from_slice(&pcm);
            let cap = (AUDIO_RATE * 2.0) as usize;
            if self.audio.len() > cap {
                let d = self.audio.len() - cap;
                self.audio.drain(..d);
            }
        }
        for p in self.elec.parts.iter_mut() {
            if let Some((_, m)) = self.mcus.get_mut(&p.key) {
                let (f, pl) = m.take_signals();
                p.pin_freq = f;
                p.pin_pulse = pl;
            }
        }
        changed
    }

    /// Finds which Arduino each screen is connected to; tells the Arduinos about pin logging and
    /// I2C addresses. Resets a screen whose power is cut.
    fn screen_binds(&mut self, root: &Circuit) -> Vec<ScreenBind> {
        // keypads: row and column pins joined by a held key (if on the same Arduino)
        let mut links: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        for (k, p) in self.elec.parts.iter().enumerate() {
            if p.kind != Kind::Keypad {
                continue;
            }
            let keys = p.src.and_then(|i| root.components.get(i)).map(|c| c.value as u16).unwrap_or(0);
            let Some(bus) = self.elec.bus.get(&k) else { continue };
            for i in 0..16 {
                if keys & (1 << i) == 0 {
                    continue;
                }
                if let (Some(Some((a1, r))), Some(Some((a2, c)))) = (bus.get(i / 4), bus.get(4 + i % 4)) {
                    if a1 == a2 {
                        links.entry(*a1).or_default().push((*r, *c));
                    }
                }
            }
        }
        let mut out = Vec::new();
        for (k, p) in self.elec.parts.iter().enumerate() {
            let need = match p.kind {
                Kind::LcdPar | Kind::LcdI2c => 4.0,
                Kind::Oled => 2.8,
                _ => continue,
            };
            let powered = p.r.v > need;
            if !powered {
                if let Some(s) = self.screens.get_mut(&p.key) {
                    let busy = match s {
                        Screen::Lcd { chip, .. } => chip.writes > 0,
                        Screen::Oled(o) => o.rev > 0,
                    };
                    if busy {
                        *s = if p.kind == Kind::Oled { Screen::Oled(Default::default()) } else { Screen::lcd() };
                    }
                }
            }
            let Some(bus) = self.elec.bus.get(&k) else { continue };
            // which Arduino: the E terminal for a parallel LCD, SDA for I2C
            let lead = match p.kind {
                Kind::LcdPar => 5,
                Kind::LcdI2c => 2,
                _ => 3,
            };
            let Some(Some((ard, _))) = bus.get(lead).copied() else { continue };
            let pins: Vec<Option<usize>> = bus.iter().map(|b| b.filter(|x| x.0 == ard).map(|x| x.1)).collect();
            if p.kind != Kind::LcdPar {
                // I2C: SDA = A4 (18), SCL = A5 (19)
                let (sda, scl) = if p.kind == Kind::LcdI2c { (pins[2], pins[3]) } else { (pins[3], pins[2]) };
                if sda != Some(18) || scl != Some(19) {
                    continue;
                }
            }
            let static_hi = (0..16).filter(|&i| p.r.tv[i] > 2.5).fold(0u32, |a, i| a | (1 << i));
            if powered && p.kind == Kind::LcdPar {
                // power just arrived: the chip ignores commands for the first 15 ms
                let now = self.mcus.get(&self.elec.parts[ard].key).map(|m| m.1.cycles).unwrap_or(0);
                if let Some(Screen::Lcd { chip, .. }) = self.screens.get_mut(&p.key) {
                    chip.born.get_or_insert(now);
                }
            }
            out.push(ScreenBind { key: p.key.clone(), kind: p.kind, ard, pins, addr: p.param as u8, powered, static_hi });
        }
        for (ap, p) in self.elec.parts.iter().enumerate() {
            if p.kind != Kind::Arduino {
                continue;
            }
            if let Some((_, m)) = self.mcus.get_mut(&p.key) {
                m.links = links.remove(&ap).unwrap_or_default();
                m.log_pins = out.iter().any(|b| b.ard == ap && b.kind == Kind::LcdPar && b.powered);
                m.i2c_devs = out.iter().filter(|b| b.ard == ap && b.kind != Kind::LcdPar && b.powered).map(|b| b.addr).collect();
            }
        }
        out
    }

    /// State of a screen in the root circuit.
    pub fn screen(&self, comp: u32) -> Option<&Screen> {
        self.screens.get(&format!("/{comp}"))
    }

    /// CPU of an Arduino in the root circuit.
    pub fn mcu(&self, comp: u32) -> Option<&Mcu> {
        self.mcus.get(&format!("/{comp}")).map(|x| &x.1)
    }

    pub fn mcu_mut(&mut self, comp: u32) -> Option<&mut Mcu> {
        self.mcus.get_mut(&format!("/{comp}")).map(|x| &mut x.1)
    }

    /// Pin voltages and currents of an Arduino in the root circuit.
    pub fn ard_pins(&self, comp: u32) -> Option<(&[f32], &[f32], &[Drive])> {
        self.elec.by_comp.get(&comp).map(|&i| {
            let p = &self.elec.parts[i];
            (p.pin_v.as_slice(), p.pin_i.as_slice(), p.drive.as_slice())
        })
    }

    pub fn pin_value(&self, comp: u32, pin: &str) -> Option<bool> {
        self.root_pins.get(&(comp, pin.to_string())).and_then(|&n| self.nets.get(n).copied())
    }

    /// Readings of an electric part in the root circuit.
    pub fn reading(&self, comp: u32) -> Option<EReading> {
        self.elec.by_comp.get(&comp).map(|&i| {
            let p = &self.elec.parts[i];
            let mut r = p.r;
            if p.kind != Kind::Keypad {
                // servo, motor, buzzer: state updated at the end of the tick (for a keypad the mask is in the reading)
                r.state = p.state;
            }
            r
        })
    }

    /// Current through an electric wire in the root circuit (from a to b, amps).
    pub fn wire_current(&self, wire: u32) -> Option<f32> {
        self.elec.by_wire.get(&wire).map(|&i| self.elec.wires[i].i)
    }

    /// End voltages of an electric wire in the root circuit.
    pub fn wire_v(&self, wire: u32) -> Option<(f32, f32)> {
        self.elec.wire_v(wire)
    }

    /// Internal memory of a part in the root circuit (RAM contents, register value...).
    pub fn memory(&self, comp: u32) -> Option<&[u64]> {
        let key = format!("/{comp}");
        self.gates.iter().find(|g| g.key == key).map(|g| g.mem.as_slice())
    }
}
