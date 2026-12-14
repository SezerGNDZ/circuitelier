//! A computer built around a Z80, from the wiring alone.
//!
//! When the circuit is compiled, the glue logic (74HC chips and logic gates) between the
//! Z80 and the other chips is evaluated for every address the CPU can put out, for memory
//! and I/O, reads and writes. The result is a memory / I/O map: which chip answers which
//! address, which of its address and data pins sit on which CPU line. The CPU then runs at
//! full speed against that map. Wiring mistakes behave like on a real board: a swapped
//! data line scrambles the bytes, a wrong decoder output moves a chip to another address,
//! a floating chip select makes two chips fight over the bus.

use std::collections::HashMap;

use super::chips::{self, data_bit};
use super::psg::Psg;
use super::vdp::{self, Vdp};
use super::z80::{Bus, Z80};
use crate::i18n::t;
use crate::model::{Circuit, Component, Kind};

/// A combinational gate of the logic layer (74HC chip or logic gate): input and output nets.
pub struct GlueGate {
    pub kind: Kind,
    pub ins: Vec<usize>,
    pub outs: Vec<usize>,
}

/// What the simulator knows about the nets after compiling.
pub struct Netlist<'a> {
    pub root: &'a Circuit,
    pub pins: &'a HashMap<(u32, String), usize>,
    pub glue: Vec<GlueGate>,
    pub n_nets: usize,
    /// The net has a driver (some output is wired to it).
    pub driven: Vec<bool>,
    /// The net is driven by a power (+5V) part.
    pub power: Vec<bool>,
    /// Current net values.
    pub values: &'a [bool],
}

/// Chip state kept when the circuit is recompiled (by part key).
pub enum Saved {
    Cpu(Box<Z80>),
    Ram(Vec<u8>),
    Vdp(Box<Vdp>),
    Psg(Psg),
}

/// A finding about the console wiring, shown by the design check.
pub struct Note {
    pub comp: u32,
    pub error: bool,
    pub msg: String,
    pub fix: String,
}

enum DevKind {
    Rom(Vec<u8>),
    Ram(Vec<u8>),
    Vdp(Box<Vdp>),
    Psg(Psg),
    /// 74HC541 buffer: its A1-A8 inputs (nets) appear on the bus when enabled.
    Buf([Option<usize>; 8]),
}

struct Dev {
    comp: u32,
    key: String,
    name: String,
    kind: DevKind,
    /// Chip data bit -> CPU data bit.
    dmap: [Option<u8>; 8],
    /// CPU address -> chip address (memories only).
    amap: Vec<u16>,
}

#[derive(Clone, Default, PartialEq, Eq, Hash)]
struct Action {
    /// (device, MODE pin) that drive the data bus.
    reads: Vec<(u8, bool)>,
    /// (device, MODE pin) that take the byte on the bus.
    writes: Vec<(u8, bool)>,
}

struct SysBus {
    devs: Vec<Dev>,
    actions: Vec<Action>,
    /// Memory read / write, I/O read / write: CPU address -> action.
    tables: [Vec<u16>; 4],
    nets: Vec<bool>,
    last_addr: u16,
    /// The last bus cycles, newest at `log_i - 1` (for the microscope).
    log: [Cycle; LOG_N],
    log_i: usize,
}

const LOG_N: usize = 16;

/// One bus cycle the CPU made.
#[derive(Clone, Copy, Default)]
pub struct Cycle {
    /// 0 memory read, 1 memory write, 2 I/O read, 3 I/O write.
    pub kind: u8,
    pub addr: u16,
    pub val: u8,
    /// The chip that answered (index into the devices), 255: none.
    pub dev: u8,
}

/// Speed of the CPU, shared by every console (survives recompiles).
pub mod speed {
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
    /// Instructions per second as f64 bits; 0: full speed. Paused: f64 -1.
    static IPS: AtomicU64 = AtomicU64::new(0);
    static STEPS: AtomicU32 = AtomicU32::new(0);
    pub fn get() -> f64 {
        f64::from_bits(IPS.load(Relaxed))
    }
    /// 0: full speed, > 0: instructions per second, < 0: paused.
    pub fn set(ips: f64) {
        IPS.store(ips.to_bits(), Relaxed);
    }
    /// Runs one more instruction while paused.
    pub fn step() {
        STEPS.fetch_add(1, Relaxed);
    }
    pub(super) fn take_steps() -> u32 {
        STEPS.swap(0, Relaxed)
    }
}

const MEM_R: usize = 0;
const MEM_W: usize = 1;
const IO_R: usize = 2;
const IO_W: usize = 3;

fn to_chip(dmap: &[Option<u8>; 8], v: u8) -> u8 {
    let mut c = 0;
    for (i, j) in dmap.iter().enumerate() {
        if let Some(j) = j {
            c |= ((v >> j) & 1) << i;
        }
    }
    c
}

impl SysBus {
    fn dev_read(dev: &mut Dev, addr: u16, mode: bool, nets: &[bool]) -> u8 {
        match &mut dev.kind {
            DevKind::Rom(d) => d.get(dev.amap[addr as usize] as usize).copied().unwrap_or(0xFF),
            DevKind::Ram(m) => {
                let n = m.len();
                m[dev.amap[addr as usize] as usize % n]
            }
            DevKind::Vdp(v) => v.read(mode),
            DevKind::Psg(_) => 0xFF,
            DevKind::Buf(a) => a.iter().enumerate().fold(0u8, |acc, (i, n)| {
                acc | ((n.and_then(|n| nets.get(n).copied()).unwrap_or(false) as u8) << i)
            }),
        }
    }

    fn dev_write(dev: &mut Dev, addr: u16, mode: bool, v: u8) {
        let c = to_chip(&dev.dmap, v);
        match &mut dev.kind {
            DevKind::Ram(m) => {
                let n = m.len();
                m[dev.amap[addr as usize] as usize % n] = c;
            }
            DevKind::Vdp(vd) => vd.write(mode, c),
            DevKind::Psg(p) => p.write(c),
            _ => {}
        }
    }

    fn record(&mut self, t: usize, addr: u16, val: u8) {
        let dev = {
            let act = &self.actions[self.tables[t][addr as usize] as usize];
            if t == MEM_R || t == IO_R { act.reads.first() } else { act.writes.first() }.map(|d| d.0).unwrap_or(255)
        };
        self.log[self.log_i % LOG_N] = Cycle { kind: t as u8, addr, val, dev };
        self.log_i = self.log_i.wrapping_add(1);
    }

    /// What a memory read would return, without side effects (ROM and RAM only).
    fn peek(&self, addr: u16) -> u8 {
        let act = &self.actions[self.tables[MEM_R][addr as usize] as usize];
        let mut val = 0xFFu8;
        for &(d, _) in &act.reads {
            let dev = &self.devs[d as usize];
            let c = match &dev.kind {
                DevKind::Rom(m) => m.get(dev.amap[addr as usize] as usize).copied().unwrap_or(0xFF),
                DevKind::Ram(m) => m[dev.amap[addr as usize] as usize % m.len()],
                _ => 0xFF,
            };
            for (i, j) in dev.dmap.iter().enumerate() {
                if let Some(j) = j {
                    if (c >> i) & 1 == 0 {
                        val &= !(1 << j);
                    }
                }
            }
        }
        val
    }

    fn cycle_read(&mut self, t: usize, addr: u16) -> u8 {
        let v = self.cycle_read_inner(t, addr);
        self.record(t, addr, v);
        v
    }

    fn cycle_read_inner(&mut self, t: usize, addr: u16) -> u8 {
        self.last_addr = addr;
        let ai = self.tables[t][addr as usize] as usize;
        let act = &self.actions[ai];
        let mut val = 0u8;
        let mut mask = 0u8;
        for &(d, mode) in &act.reads {
            let dev = &mut self.devs[d as usize];
            let c = Self::dev_read(dev, addr, mode, &self.nets);
            for (i, j) in dev.dmap.iter().enumerate() {
                if let Some(j) = j {
                    let b = (c >> i) & 1;
                    let m = 1u8 << j;
                    if mask & m != 0 {
                        // two chips drive the same line: the low level wins
                        if b == 0 {
                            val &= !m;
                        }
                    } else {
                        val |= b << j;
                        mask |= m;
                    }
                }
            }
        }
        // lines nobody drives float high
        let res = val | !mask;
        // a chip whose write strobe is active during a read takes the byte too
        for &(d, mode) in &act.writes {
            Self::dev_write(&mut self.devs[d as usize], addr, mode, res);
        }
        res
    }

    fn cycle_write(&mut self, t: usize, addr: u16, v: u8) {
        self.record(t, addr, v);
        self.last_addr = addr;
        let ai = self.tables[t][addr as usize] as usize;
        let act = &self.actions[ai];
        for &(d, mode) in &act.writes {
            Self::dev_write(&mut self.devs[d as usize], addr, mode, v);
        }
    }
}

impl Bus for SysBus {
    fn read(&mut self, a: u16) -> u8 {
        self.cycle_read(MEM_R, a)
    }
    fn write(&mut self, a: u16, v: u8) {
        self.cycle_write(MEM_W, a, v)
    }
    fn input(&mut self, p: u16) -> u8 {
        self.cycle_read(IO_R, p)
    }
    fn output(&mut self, p: u16, v: u8) {
        self.cycle_write(IO_W, p, v)
    }
}

pub struct Console {
    pub z80_id: u32,
    key: String,
    pub cpu: Z80,
    bus: SysBus,
    /// Clock frequencies (Hz); 0 = no clock.
    pub cpu_hz: f64,
    pub vdp_hz: f64,
    pub psg_hz: f64,
    vdp_dev: Option<usize>,
    psg_dev: Option<usize>,
    pub vdp_id: Option<u32>,
    int_connected: bool,
    /// (net, does anything drive it)
    nmi: Option<(usize, bool)>,
    reset: Option<(usize, bool)>,
    wait: Option<(usize, bool)>,
    busrq: Option<(usize, bool)>,
    vdp_reset: Option<(usize, bool)>,
    last_nmi: bool,
    /// TVs showing the video chip's picture.
    pub tvs: Vec<u32>,
    /// A speaker is wired to the sound chip.
    pub speaker: bool,
    t_acc: f64,
    line_pos: f64,
    cpu_debt: f64,
    audio_frac: f64,
    /// Memory and I/O map in words (for the AI and the inspector).
    pub map: Vec<String>,
    pub notes: Vec<Note>,
    /// Part ids of the chips that work (powered, clocked).
    pub alive: Vec<u32>,
    /// Addresses of the last instructions run, newest at `hist_i - 1`.
    hist: [u16; HIST_N],
    hist_i: usize,
    step_acc: f64,
}

const HIST_N: usize = 8;

fn base64_rom(data: &str) -> Vec<u8> {
    data.strip_prefix("b64:").map(super::b64_decode).unwrap_or_default()
}

fn chip_name(c: &Component) -> String {
    if c.label.is_empty() { format!("{} #{}", c.kind.info().sym, c.id) } else { c.label.clone() }
}

/// Combinational logic of the plain logic gates.
fn simple_eval(kind: Kind, x: &[bool], out: &mut Vec<bool>) {
    let v = |i: usize| x.get(i).copied().unwrap_or(false);
    out.clear();
    match kind {
        Kind::Buf => out.push(v(0)),
        Kind::Not => out.push(!v(0)),
        Kind::And => out.push(v(0) && v(1)),
        Kind::Or => out.push(v(0) || v(1)),
        Kind::Nand => out.push(!(v(0) && v(1))),
        Kind::Nor => out.push(!(v(0) || v(1))),
        Kind::Xor => out.push(v(0) != v(1)),
        Kind::Xnor => out.push(v(0) == v(1)),
        Kind::And3 => out.push(v(0) && v(1) && v(2)),
        Kind::Or3 => out.push(v(0) || v(1) || v(2)),
        Kind::Dec2 => {
            let s = v(0) as usize | (v(1) as usize) << 1;
            out.extend((0..4).map(|i| i == s && v(2)));
        }
        Kind::Dec3 => {
            let s = v(0) as usize | (v(1) as usize) << 1 | (v(2) as usize) << 2;
            out.extend((0..8).map(|i| i == s && v(3)));
        }
        _ => {}
    }
}

/// Kinds that can be part of the address decoding.
pub fn is_comb(kind: Kind) -> bool {
    (chips::is_glue(kind) && kind != Kind::Hc541)
        || matches!(
            kind,
            Kind::Buf | Kind::Not | Kind::And | Kind::Or | Kind::Nand | Kind::Nor | Kind::Xor | Kind::Xnor | Kind::And3
                | Kind::Or3 | Kind::Dec2 | Kind::Dec3
        )
}

struct Evaluator<'a> {
    glue: &'a [GlueGate],
    base: Vec<bool>,
    vals: Vec<bool>,
    next: Vec<bool>,
    x: Vec<bool>,
    o: Vec<bool>,
}

impl Evaluator<'_> {
    /// Net values with the given nets forced (the CPU's outputs), after the glue settles.
    fn run(&mut self, forced: &[(usize, bool)]) {
        self.vals.copy_from_slice(&self.base);
        for &(n, v) in forced {
            self.vals[n] = v;
        }
        for _ in 0..48 {
            self.next.copy_from_slice(&self.base);
            for &(n, v) in forced {
                if v {
                    self.next[n] = true;
                }
            }
            for g in self.glue {
                self.x.clear();
                self.x.extend(g.ins.iter().map(|&n| self.vals[n]));
                if chips::is_glue(g.kind) {
                    chips::glue_eval(g.kind, &self.x, &mut self.o);
                } else {
                    simple_eval(g.kind, &self.x, &mut self.o);
                }
                for (&n, &v) in g.outs.iter().zip(&self.o) {
                    if v {
                        self.next[n] = true;
                    }
                }
            }
            if self.next == self.vals {
                return;
            }
            std::mem::swap(&mut self.vals, &mut self.next);
        }
    }
}

/// Builds the console around the first Z80 of the circuit (None if there is no Z80).
pub fn build(n: &Netlist, saved: &mut HashMap<String, Saved>) -> Option<Console> {
    let root = n.root;
    let z = root.components.iter().find(|c| c.kind == Kind::Z80)?;
    let net = |c: &Component, p: &str| n.pins.get(&(c.id, p.to_string())).copied();
    let mut notes: Vec<Note> = Vec::new();
    let note = |notes: &mut Vec<Note>, comp: u32, error: bool, msg: String, fix: String| {
        notes.push(Note { comp, error, msg, fix })
    };
    // ground: nets that a ground symbol is wired to
    let gnd_nets: Vec<usize> =
        root.components.iter().filter(|c| c.kind == Kind::Ground).filter_map(|c| net(c, "GND")).collect();
    let powered = |c: &Component| net(c, "VCC").map(|v| n.power[v]).unwrap_or(false);
    let grounded = |c: &Component| net(c, "GND").map(|g| gnd_nets.contains(&g)).unwrap_or(false);
    let mut alive: Vec<u32> = Vec::new();
    let check_power = |c: &Component, notes: &mut Vec<Note>| -> bool {
        let p = powered(c);
        let g = grounded(c);
        if !p {
            note(notes, c.id, true, tf!("{name}: VCC isn't connected to +5V, the chip is dead.", name = chip_name(c)), t("Wire VCC to a +5V power part.").into());
        }
        if !g {
            note(notes, c.id, true, tf!("{name}: GND isn't connected to ground, the chip is dead.", name = chip_name(c)), t("Wire GND to a ground symbol.").into());
        }
        p && g
    };

    // clocks: crystal oscillators, and the video chip's CPUCLK (XTAL/3) and GROMCLK (XTAL/24)
    let mut osc: HashMap<usize, f64> = HashMap::new();
    for c in root.components.iter().filter(|c| c.kind == Kind::Osc) {
        if !check_power(c, &mut notes) {
            continue;
        }
        if let Some(o) = net(c, "OUT") {
            osc.insert(o, c.param() as f64 * 1e6);
        }
        alive.push(c.id);
    }
    let vdp_c = root.components.iter().find(|c| c.kind == Kind::Vdp);
    let mut vdp_hz = 0.0;
    if let Some(v) = vdp_c {
        if check_power(v, &mut notes) {
            match net(v, "XTAL1").and_then(|x| osc.get(&x).copied()) {
                Some(f) => {
                    vdp_hz = f;
                    alive.push(v.id);
                }
                None => note(&mut notes, v.id, true, tf!("{name}: XTAL1 has no clock, there is no picture.", name = chip_name(v)), t("Wire a 10.738635 MHz oscillator's OUT to XTAL1.").into()),
            }
        }
    }
    let clock_of = |nt: Option<usize>| -> f64 {
        let Some(nt) = nt else { return 0.0 };
        if let Some(f) = osc.get(&nt) {
            return *f;
        }
        if let Some(v) = vdp_c {
            if vdp_hz > 0.0 {
                if net(v, "CPUCLK") == Some(nt) {
                    return vdp_hz / 3.0;
                }
                if net(v, "GROMCLK") == Some(nt) {
                    return vdp_hz / 24.0;
                }
            }
        }
        0.0
    };

    // the CPU
    let addr: Vec<Option<usize>> = (0..16).map(|i| net(z, &format!("A{i}"))).collect();
    let data: Vec<Option<usize>> = (0..8).map(|i| net(z, &format!("D{i}"))).collect();
    let mut cpu_hz = 0.0;
    if check_power(z, &mut notes) {
        cpu_hz = clock_of(net(z, "CLK"));
        if cpu_hz == 0.0 {
            note(&mut notes, z.id, true, tf!("{name}: CLK has no clock signal, the CPU doesn't run.", name = chip_name(z)), t("Wire a 3.579545 MHz oscillator (or the video chip's CPUCLK) to CLK.").into());
        } else {
            alive.push(z.id);
        }
    }
    let z_out: Vec<usize> = chips::dip(Kind::Z80)
        .unwrap()
        .iter()
        .filter(|p| p.1 == chips::Dir::Out)
        .filter_map(|p| net(z, p.0))
        .collect();

    // the chips on the bus
    let mut devs: Vec<Dev> = Vec::new();
    let mut ctrl: Vec<Vec<(String, Option<usize>)>> = Vec::new();
    let addr_map = |c: &Component, bits: usize| -> Vec<u16> {
        // chip address pin i -> CPU address bit, or a fixed level
        let src: Vec<(usize, Option<usize>, bool)> = (0..bits)
            .map(|i| {
                let nt = net(c, &format!("A{i}"));
                let cpu = nt.and_then(|nt| addr.iter().position(|a| *a == Some(nt)));
                let one = nt.map(|nt| n.power[nt]).unwrap_or(false);
                (i, cpu, one)
            })
            .collect();
        (0..0x10000u32)
            .map(|a| {
                src.iter().fold(0u16, |acc, &(i, cpu, one)| {
                    let b = match cpu {
                        Some(j) => (a >> j) & 1 == 1,
                        None => one,
                    };
                    acc | ((b as u16) << i)
                })
            })
            .collect()
    };
    let mut vdp_dev = None;
    let mut psg_dev = None;
    let mut psg_hz = 0.0;
    for c in &root.components {
        let (kind, ctl): (DevKind, &[&str]) = match c.kind {
            Kind::Eprom => (DevKind::Rom(base64_rom(&c.data)), &["CE", "OE"]),
            Kind::Sram => {
                let mem = match saved.remove(&format!("/{}", c.id)) {
                    Some(Saved::Ram(m)) if m.len() == 0x8000 => m,
                    _ => vec![0; 0x8000],
                };
                (DevKind::Ram(mem), &["CE", "OE", "WE"])
            }
            Kind::Vdp => {
                let v = match saved.remove(&format!("/{}", c.id)) {
                    Some(Saved::Vdp(v)) => v,
                    _ => Box::default(),
                };
                (DevKind::Vdp(v), &["CSR", "CSW", "MODE"])
            }
            Kind::Psg => {
                let p = match saved.remove(&format!("/{}", c.id)) {
                    Some(Saved::Psg(p)) => p,
                    _ => Psg::default(),
                };
                (DevKind::Psg(p), &["CE", "WE"])
            }
            Kind::Hc541 => {
                let mut a = [None; 8];
                for (i, s) in a.iter_mut().enumerate() {
                    *s = net(c, &format!("A{}", i + 1));
                }
                (DevKind::Buf(a), &["OE1", "OE2"])
            }
            _ => continue,
        };
        // which CPU data line each data pin is on
        let mut dmap = [None; 8];
        if let Some(pins) = chips::dip(c.kind) {
            for (p, _) in pins {
                if let (Some(bit), Some(nt)) = (data_bit(c.kind, p), net(c, p)) {
                    dmap[bit as usize] = data.iter().position(|d| *d == Some(nt)).map(|j| j as u8);
                }
            }
        }
        let on_bus = dmap.iter().any(|d| d.is_some());
        let is_chip = c.kind != Kind::Hc541;
        // the video chip was checked above (power + clock)
        let ok = match c.kind {
            Kind::Vdp => vdp_hz > 0.0 || (powered(c) && grounded(c)),
            Kind::Hc541 => powered(c),
            _ => check_power(c, &mut notes),
        };
        if c.kind == Kind::Psg && ok {
            psg_hz = clock_of(net(c, "CLOCK"));
            if psg_hz == 0.0 {
                note(&mut notes, c.id, true, tf!("{name}: CLOCK has no clock signal, it stays silent.", name = chip_name(c)), t("Wire a 3.579545 MHz clock to CLOCK.").into());
            }
        }
        if !ok {
            continue;
        }
        if is_chip && c.kind != Kind::Vdp {
            alive.push(c.id);
        }
        if !on_bus && c.kind != Kind::Hc541 {
            note(&mut notes, c.id, false, tf!("{name}: none of its data pins is on the CPU's data bus.", name = chip_name(c)), t("Wire its data pins to D0-D7 of the Z80.").into());
        }
        let n_on = dmap.iter().filter(|d| d.is_some()).count();
        if on_bus && n_on < 8 {
            note(&mut notes, c.id, false, tf!("{name}: only {n} of its 8 data pins are on the CPU's data bus: the bytes come out scrambled.", name = chip_name(c), n = n_on), t("Wire every data pin to a D0-D7 line of the Z80.").into());
        }
        if c.kind == Kind::Hc541 && !on_bus {
            continue;
        }
        let amap = match c.kind {
            Kind::Eprom => addr_map(c, 16),
            Kind::Sram => addr_map(c, 15),
            _ => Vec::new(),
        };
        if c.kind == Kind::Eprom && c.data.is_empty() {
            note(&mut notes, c.id, false, tf!("{name}: the EPROM is empty.", name = chip_name(c)), t("Load a ROM file into it (its inspector, or the load_rom tool).").into());
        }
        if c.kind == Kind::Vdp {
            vdp_dev = Some(devs.len());
        }
        if c.kind == Kind::Psg {
            psg_dev = Some(devs.len());
        }
        ctrl.push(ctl.iter().map(|s| (s.to_string(), net(c, s))).collect());
        devs.push(Dev { comp: c.id, key: format!("/{}", c.id), name: chip_name(c), kind, dmap, amap });
    }

    // ----- the glue logic: which chip answers which address -----
    let glue: Vec<&GlueGate> = n.glue.iter().filter(|g| is_comb(g.kind)).collect();
    let glue_owned: Vec<GlueGate> = glue.iter().map(|g| GlueGate { kind: g.kind, ins: g.ins.clone(), outs: g.outs.clone() }).collect();
    let mut glue_out = vec![false; n.n_nets];
    for g in &glue_owned {
        for &o in &g.outs {
            glue_out[o] = true;
        }
    }
    // fixed levels: +5V, and the current value of nets driven by something else (switches...)
    let base: Vec<bool> = (0..n.n_nets)
        .map(|i| n.power[i] || (n.driven[i] && !glue_out[i] && !z_out.contains(&i) && n.values.get(i).copied().unwrap_or(false)))
        .collect();
    // which CPU address lines reach a chip-select input
    let mut drivers: HashMap<usize, Vec<usize>> = HashMap::new();
    for (gi, g) in glue_owned.iter().enumerate() {
        for &o in &g.outs {
            drivers.entry(o).or_default().push(gi);
        }
    }
    let mut seen = vec![false; n.n_nets];
    let mut stack: Vec<usize> = ctrl.iter().flatten().filter_map(|x| x.1).collect();
    while let Some(x) = stack.pop() {
        if std::mem::replace(&mut seen[x], true) {
            continue;
        }
        if let Some(gs) = drivers.get(&x) {
            for &gi in gs {
                stack.extend(glue_owned[gi].ins.iter().copied());
            }
        }
    }
    let var_bits: Vec<usize> = (0..16).filter(|&i| addr[i].map(|a| seen[a]).unwrap_or(false)).collect();
    let k = var_bits.len();
    let zn = |p: &str| net(z, p);
    let (mreq, iorq, rd, wr, m1) = (zn("MREQ"), zn("IORQ"), zn("RD"), zn("WR"), zn("M1"));
    let mut ev = Evaluator { glue: &glue_owned, base: base.clone(), vals: base.clone(), next: base.clone(), x: Vec::new(), o: Vec::new() };
    let mut actions: Vec<Action> = vec![Action::default()];
    let mut act_idx: HashMap<Action, u16> = HashMap::new();
    act_idx.insert(Action::default(), 0);
    let mut tables: [Vec<u16>; 4] = Default::default();
    for t in 0..4 {
        let mem = t == MEM_R || t == MEM_W;
        let read = t == MEM_R || t == IO_R;
        let mut combo_act: Vec<u16> = Vec::with_capacity(1 << k);
        for combo in 0..(1u32 << k) {
            let mut forced: Vec<(usize, bool)> = Vec::new();
            // the CPU's outputs: control lines are active low
            for (nt, v) in [(mreq, !mem), (iorq, mem), (rd, !read), (wr, read), (m1, true)] {
                if let Some(nt) = nt {
                    forced.push((nt, v));
                }
            }
            for (bi, &b) in var_bits.iter().enumerate() {
                if let Some(nt) = addr[b] {
                    forced.push((nt, combo >> bi & 1 == 1));
                }
            }
            // address lines that don't matter for decoding sit low
            for (b, a) in addr.iter().enumerate() {
                if let Some(nt) = a {
                    if !var_bits.contains(&b) {
                        forced.push((*nt, false));
                    }
                }
            }
            ev.run(&forced);
            let lv = |x: &Option<usize>| x.map(|nt| ev.vals[nt]).unwrap_or(false);
            let mut act = Action::default();
            for (d, (dev, c)) in devs.iter().zip(&ctrl).enumerate() {
                let g = |name: &str| c.iter().find(|x| x.0 == name).map(|x| lv(&x.1)).unwrap_or(false);
                let (r, w, mode) = match dev.kind {
                    DevKind::Rom(_) => (!g("CE") && !g("OE"), false, false),
                    DevKind::Ram(_) => (!g("CE") && !g("OE") && g("WE"), !g("CE") && !g("WE"), false),
                    DevKind::Vdp(_) => (!g("CSR"), !g("CSW"), g("MODE")),
                    DevKind::Psg(_) => (false, !g("CE") && !g("WE"), false),
                    DevKind::Buf(_) => (!g("OE1") && !g("OE2"), false, false),
                };
                if r && read {
                    act.reads.push((d as u8, mode));
                }
                if w {
                    act.writes.push((d as u8, mode));
                }
            }
            let next = actions.len() as u16;
            let id = *act_idx.entry(act.clone()).or_insert_with(|| {
                actions.push(act);
                next
            });
            combo_act.push(id);
        }
        tables[t] = (0..0x10000u32)
            .map(|a| {
                let combo = var_bits.iter().enumerate().fold(0usize, |acc, (bi, &b)| acc | (((a >> b) & 1) as usize) << bi);
                combo_act[combo]
            })
            .collect();
    }

    // ----- the map in words -----
    let mut map = Vec::new();
    let names = |a: &Action, read: bool| -> String {
        let v = if read { &a.reads } else { &a.writes };
        v.iter().map(|(d, _)| devs[*d as usize].name.clone()).collect::<Vec<_>>().join(" + ")
    };
    for (t, label, span) in [(MEM_R, "read", 0x10000u32), (MEM_W, "write", 0x10000), (IO_R, "in", 0x100), (IO_W, "out", 0x100)] {
        let read = t == MEM_R || t == IO_R;
        let name_at = |a: u32| names(&actions[tables[t][a as usize] as usize], read);
        // runs of equal names; then runs of single addresses that repeat every 2nd, 4th... address
        let mut runs: Vec<(u32, u32, String)> = Vec::new();
        let mut start = 0u32;
        while start < span {
            let s = name_at(start);
            let mut end = start;
            while end + 1 < span && name_at(end + 1) == s {
                end += 1;
            }
            runs.push((start, end, s));
            start = end + 1;
        }
        let hex = |a: u32| if span == 0x100 { format!("{a:02X}") } else { format!("{a:04X}") };
        let pre = if span == 0x100 { format!("I/O {label}") } else { label.to_string() };
        let mut i = 0;
        while i < runs.len() {
            let (a, b, s) = runs[i].clone();
            if s.is_empty() {
                i += 1;
                continue;
            }
            // same name every `step` addresses, one address each time
            let mut j = i;
            if a == b && i + 2 < runs.len() {
                let step = runs[i + 2].0 - a;
                while j + 2 < runs.len() && runs[j + 2].2 == s && runs[j + 2].0 == runs[j + 2].1 && runs[j + 2].0 - runs[j].0 == step && runs[j].0 == runs[j].1 {
                    j += 2;
                }
                if j > i {
                    map.push(format!("{pre} {}-{} (every {step}): {s}", hex(a), hex(runs[j].0)));
                    i = j + 1;
                    continue;
                }
            }
            map.push(format!("{pre} {}-{}: {s}", hex(a), hex(b)));
            i += 1;
        }
    }
    if devs.iter().any(|d| matches!(d.kind, DevKind::Rom(_))) && tables[MEM_R][0] == 0 {
        note(&mut notes, z.id, true, t("Nothing answers at address 0000: after reset the CPU reads 0xFF (RST 38h) forever.").into(), t("Decode the address lines so the EPROM is selected at 0000 (/CE low with /MREQ).").into());
    }

    // ----- other wiring -----
    let lvl = |p: Option<usize>| p.map(|x| (x, n.driven[x]));
    let int_connected = match (vdp_c, zn("INT")) {
        (Some(v), Some(i)) => net(v, "INT") == Some(i),
        _ => false,
    };
    if vdp_c.is_some() && !int_connected {
        note(&mut notes, z.id, false, t("The video chip's INT isn't wired to the Z80's INT: games that wait for the frame interrupt will hang.").into(), t("Wire INT of the TMS9918A to INT of the Z80.").into());
    }
    let mut tvs = Vec::new();
    if let Some(v) = vdp_c {
        let cv = net(v, "COMVID");
        for tv in root.components.iter().filter(|c| c.kind == Kind::Tv) {
            if cv.is_some() && net(tv, "VIDEO") == cv {
                tvs.push(tv.id);
            }
        }
        // video RAM: every line to the same-named video chip pin
        let vram = root.components.iter().find(|c| c.kind == Kind::Vram);
        let ok = vram.map(|r| {
            let lines = (0..8).flat_map(|i| [format!("AD{i}"), format!("RD{i}")]).chain(["RAS", "CAS", "RW"].iter().map(|s| s.to_string()));
            let wired = lines.into_iter().all(|p| net(r, &p).is_some() && net(r, &p) == net(v, &p));
            wired && powered(r) && grounded(r)
        });
        match (vram, ok) {
            (None, _) => note(&mut notes, v.id, true, t("The TMS9918A has no video RAM: the picture is noise.").into(), t("Add a 16 KB VRAM chip and wire AD0-AD7, RD0-RD7, RAS, CAS and R/W to the same pins of the TMS9918A.").into()),
            (Some(r), Some(false)) => note(&mut notes, r.id, true, t("The video RAM isn't wired pin for pin to the TMS9918A (or has no power): the picture is noise.").into(), t("Wire AD0-AD7, RD0-RD7, RAS, CAS and R/W to the same-named pins of the TMS9918A, VCC to +5V, GND to ground.").into()),
            _ => {}
        }
        if let Some(d) = vdp_dev {
            if let DevKind::Vdp(vd) = &mut devs[d].kind {
                vd.vram_ok = ok == Some(true);
            }
        }
    }
    let mut speaker = false;
    if let Some(p) = root.components.iter().find(|c| c.kind == Kind::Psg) {
        let au = net(p, "AUDIO");
        speaker = root.components.iter().any(|s| s.kind == Kind::Speaker && au.is_some() && net(s, "IN") == au);
    }
    let key = format!("/{}", z.id);
    let cpu = match saved.remove(&key) {
        Some(Saved::Cpu(c)) => *c,
        _ => Z80::new(),
    };
    Some(Console {
        z80_id: z.id,
        key,
        cpu,
        bus: SysBus { devs, actions, tables, nets: Vec::new(), last_addr: 0, log: [Cycle::default(); LOG_N], log_i: 0 },
        cpu_hz,
        vdp_hz,
        psg_hz,
        vdp_dev,
        psg_dev,
        vdp_id: vdp_c.map(|v| v.id),
        int_connected,
        nmi: lvl(zn("NMI")),
        reset: lvl(zn("RESET")),
        wait: lvl(zn("WAIT")),
        busrq: lvl(zn("BUSRQ")),
        vdp_reset: vdp_c.and_then(|v| lvl(net(v, "RESET"))),
        last_nmi: true,
        tvs,
        speaker,
        t_acc: 0.0,
        line_pos: 0.0,
        cpu_debt: 0.0,
        audio_frac: 0.0,
        map,
        notes,
        alive,
        hist: [0; HIST_N],
        hist_i: 0,
        step_acc: 0.0,
    })
}

impl Console {
    /// Puts the chip states aside before the circuit is recompiled.
    pub fn save(self, saved: &mut HashMap<String, Saved>) {
        saved.insert(self.key, Saved::Cpu(Box::new(self.cpu)));
        for d in self.bus.devs {
            match d.kind {
                DevKind::Ram(m) => {
                    saved.insert(d.key, Saved::Ram(m));
                }
                DevKind::Vdp(v) => {
                    saved.insert(d.key, Saved::Vdp(v));
                }
                DevKind::Psg(p) => {
                    saved.insert(d.key, Saved::Psg(p));
                }
                _ => {}
            }
        }
    }

    /// Power-on reset of every chip.
    pub fn reset(&mut self) {
        self.cpu = Z80::new();
        for d in &mut self.bus.devs {
            match &mut d.kind {
                DevKind::Ram(m) => m.iter_mut().for_each(|b| *b = 0),
                DevKind::Vdp(v) => {
                    let ok = v.vram_ok;
                    **v = Vdp::default();
                    v.vram_ok = ok;
                }
                DevKind::Psg(p) => *p = Psg::default(),
                _ => {}
            }
        }
    }

    pub fn vdp(&self) -> Option<&Vdp> {
        match &self.bus.devs.get(self.vdp_dev?)?.kind {
            DevKind::Vdp(v) => Some(v),
            _ => None,
        }
    }

    fn vdp_mut(&mut self) -> Option<&mut Vdp> {
        match &mut self.bus.devs.get_mut(self.vdp_dev?)?.kind {
            DevKind::Vdp(v) => Some(v),
            _ => None,
        }
    }

    pub fn psg(&self) -> Option<&Psg> {
        match &self.bus.devs.get(self.psg_dev?)?.kind {
            DevKind::Psg(p) => Some(p),
            _ => None,
        }
    }

    /// Bytes of the EPROM / SRAM / video RAM of a part (for inspection).
    pub fn memory(&self, comp: u32) -> Option<&[u8]> {
        self.bus.devs.iter().find(|d| d.comp == comp).and_then(|d| match &d.kind {
            DevKind::Rom(m) | DevKind::Ram(m) => Some(m.as_slice()),
            DevKind::Vdp(v) => Some(v.vram.as_slice()),
            _ => None,
        })
    }

    /// Runs the computer for `dt` seconds. Sound goes to `audio` (44.1 kHz) if `want_audio`.
    pub fn run(&mut self, dt: f64, nets: &[bool], audio: &mut Vec<f32>, want_audio: bool) {
        self.bus.nets.clear();
        self.bus.nets.extend_from_slice(nets);
        // an input nothing drives floats high (pull-up)
        let level = |o: Option<(usize, bool)>| match o {
            Some((x, true)) => nets.get(x).copied().unwrap_or(true),
            _ => true,
        };
        let in_reset = !level(self.reset);
        if in_reset {
            self.cpu.reset();
        }
        if !level(self.vdp_reset) {
            if let Some(v) = self.vdp_mut() {
                v.reset();
            }
        }
        let nmi = level(self.nmi);
        if self.last_nmi && !nmi {
            self.cpu.nmi_pending = true;
        }
        self.last_nmi = nmi;
        let cpu_on = self.cpu_hz > 0.0 && !in_reset && level(self.wait) && level(self.busrq);
        let vdp_on = self.vdp_hz > 0.0 && self.vdp_dev.is_some();
        let psg_on = self.psg_hz > 0.0 && self.psg_dev.is_some() && self.speaker && want_audio;
        let line_t = if vdp_on { vdp::XTAL_PER_LINE / self.vdp_hz } else { 1.0 / 15_734.0 };
        let ips = speed::get();
        if ips != 0.0 {
            // slow motion / single steps: one instruction at a time, the video chip keeps pace
            let n = if ips > 0.0 {
                self.step_acc = (self.step_acc + dt * ips).min(50.0);
                let n = self.step_acc.floor();
                self.step_acc -= n;
                n as u32
            } else {
                self.step_acc = 0.0;
                speed::take_steps().min(50)
            };
            for _ in 0..n {
                let mut secs = 1e-6;
                if cpu_on {
                    self.cpu.int_line = self.int_connected && self.vdp_int();
                    self.hist[self.hist_i % HIST_N] = self.cpu.pc;
                    self.hist_i = self.hist_i.wrapping_add(1);
                    secs = self.cpu.step(&mut self.bus) as f64 / self.cpu_hz;
                }
                self.line_pos += secs;
                while self.line_pos >= line_t {
                    self.line_pos -= line_t;
                    if vdp_on {
                        if let Some(v) = self.vdp_mut() {
                            v.run_line();
                        }
                    }
                }
            }
            self.t_acc = 0.0;
            self.cpu_debt = 0.0;
            return;
        }
        self.t_acc = (self.t_acc + dt).min(2.0);
        while self.t_acc > 1e-12 {
            let slice = (line_t - self.line_pos).min(self.t_acc).max(0.0);
            if cpu_on {
                self.cpu_debt += slice * self.cpu_hz;
                while self.cpu_debt > 0.0 {
                    self.cpu.int_line = self.int_connected && self.vdp_int();
                    self.hist[self.hist_i % HIST_N] = self.cpu.pc;
                    self.hist_i = self.hist_i.wrapping_add(1);
                    let c = self.cpu.step(&mut self.bus);
                    self.cpu_debt -= c as f64;
                }
            }
            self.line_pos += slice;
            self.t_acc -= slice;
            if self.line_pos >= line_t - 1e-12 {
                self.line_pos = 0.0;
                if vdp_on {
                    if let Some(v) = self.vdp_mut() {
                        v.run_line();
                    }
                }
                if psg_on {
                    let want = line_t * crate::sim::AUDIO_RATE + self.audio_frac;
                    let ns = want.floor() as usize;
                    self.audio_frac = want - ns as f64;
                    let hz = self.psg_hz;
                    if let Some(DevKind::Psg(p)) = self.psg_dev.and_then(|d| self.bus.devs.get_mut(d)).map(|d| &mut d.kind) {
                        p.render(hz, crate::sim::AUDIO_RATE, ns, audio);
                    }
                }
            }
        }
    }

    /// Memory byte as the CPU would read it (ROM / RAM; no side effects).
    pub fn peek(&self, addr: u16) -> u8 {
        self.bus.peek(addr)
    }

    /// The last bus cycles, oldest first.
    pub fn bus_log(&self) -> Vec<Cycle> {
        let n = self.bus.log_i.min(LOG_N);
        (0..n).map(|k| self.bus.log[(self.bus.log_i - n + k) % LOG_N]).collect()
    }

    /// Name of a device in a bus cycle.
    pub fn dev_name(&self, d: u8) -> &str {
        self.bus.devs.get(d as usize).map(|d| d.name.as_str()).unwrap_or("-")
    }

    /// Addresses of the last instructions run, oldest first.
    pub fn history(&self) -> Vec<u16> {
        let n = self.hist_i.min(HIST_N);
        (0..n).map(|k| self.hist[(self.hist_i - n + k) % HIST_N]).collect()
    }

    fn vdp_int(&self) -> bool {
        self.vdp().map(|v| v.int_active()).unwrap_or(false)
    }

    /// Levels of the Z80's output pins (in pin order) for the logic view: the last bus
    /// address, control lines idle (high).
    pub fn z80_outputs(&self) -> Vec<bool> {
        let (_, outs) = chips::dip_io(Kind::Z80);
        outs.iter()
            .map(|p| match p.strip_prefix('A').and_then(|x| x.parse::<u32>().ok()) {
                Some(b) => self.bus.last_addr >> b & 1 == 1,
                None => !(*p == "HALT" && self.cpu.halted),
            })
            .collect()
    }

    /// Levels of the video chip's output pins (INT is active low).
    pub fn vdp_outputs(&self) -> Vec<bool> {
        let int = self.vdp_int();
        let (_, outs) = chips::dip_io(Kind::Vdp);
        outs.iter().map(|p| if *p == "INT" { !int } else { matches!(*p, "RAS" | "CAS" | "RW") }).collect()
    }
}
