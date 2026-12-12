//! Electrical layer: a DC circuit solver.
//!
//! Every electric terminal is a node. Wires are modelled as very small resistors (1 mΩ),
//! so the current through every wire and its direction are known too. Node voltages are
//! solved from Kirchhoff's current law (nodal analysis, G·V = I) with Gaussian elimination.
//! Diodes, LEDs and transistors use a piecewise-linear model, iterated until it is
//! consistent.

use std::collections::HashMap;

use crate::avr::Drive;
use crate::model::{Circuit, Kind};

const G_WIRE: f64 = 1000.0; // 1 mΩ
const G_CLOSED: f64 = 100.0; // closed switch 10 mΩ
const GMIN: f64 = 1e-9;
const BATTERY_R: f64 = 0.5;
const BULB_R: f64 = 48.0;
const COIL_R: f64 = 150.0;
const LED_R: f64 = 15.0;
/// Internal resistance of an Arduino output pin, and the internal pull-up.
const PIN_R: f64 = 25.0;
const PULLUP_R: f64 = 35_000.0;
/// The Arduino pin terminals start at index 4 in ARD_TERMS.
pub const ARD_PIN0: usize = 4;
const BUZZER_R: f64 = 150.0;
pub const MOTOR_R: f64 = 20.0;
const SERVO_R: f64 = 100.0;
/// NPN: current gain, base resistance, C-E voltage in saturation.
const BETA: f64 = 100.0;
const BASE_R: f64 = 50.0;
const VCE_SAT: f64 = 0.2;
/// The "saturated" bit in the transistor's state bits.
const SAT_BIT: u32 = 1 << 8;

/// Readings of an electric part.
#[derive(Clone, Copy, Debug, Default)]
pub struct EReading {
    /// Voltage across the terminals (V): first minus second. Supply for a servo, C-E for a transistor.
    pub v: f32,
    /// Current through the part (A): from the first terminal to the second. Battery: the current it supplies. Transistor: collector current.
    pub i: f32,
    /// Current through the relay contacts. Transistor: base current.
    pub i2: f32,
    /// 0..1 brightness (bulb, LED) or loudness (buzzer).
    pub bright: f32,
    pub burnt: bool,
    /// Is the relay energised? Is the transistor conducting?
    pub on: bool,
    /// Is the switch / contact closed?
    pub closed: bool,
    pub short: bool,
    /// Arduino: more than 40 mA is drawn from a pin.
    pub overload: bool,
    /// Brightness of the RGB LED channels.
    pub rgb: [f32; 3],
    /// 7-segment: lit segments (bit 0 = a ... bit 7 = dp).
    pub segs: u8,
    /// Extra value: wiper (W) voltage for a potentiometer, resistance for an LDR, speed for a motor (-1..1).
    pub aux: f32,
    /// State that changes over time: servo angle, motor rotation angle (degrees), buzzer frequency (Hz),
    /// bit mask of the keys held on a keypad.
    pub state: f32,
    /// For screens, the voltage of every terminal (relative to the first).
    pub tv: [f32; 16],
}

#[derive(Clone, Debug)]
pub struct EPart {
    pub kind: Kind,
    pub terms: Vec<usize>,
    /// Part index in the root circuit (the switch state is read from here).
    pub src: Option<usize>,
    pub const_on: bool,
    pub param: f32,
    /// LED colour, potentiometer position / light level (0-100).
    pub color: u32,
    /// Logic input of the electronic switch (net).
    pub ctrl: Option<usize>,
    /// Logic gate of the voltage sensor.
    pub probe_gate: Option<usize>,
    pub key: String,
    pub comp: Option<u32>,
    pub on: bool,
    pub burnt: bool,
    /// Conduction bits of the diodes (and the transistor's saturation bit).
    pub cond: u32,
    pub pending: bool,
    pub r: EReading,
    /// Servo angle, motor rotation angle, buzzer frequency.
    pub state: f32,
    /// Arduino: behaviour of the 20 pins (the simulation updates it every tick).
    pub drive: Vec<Drive>,
    /// Arduino: pin voltages relative to GND and the current flowing out of each pin.
    pub pin_v: Vec<f32>,
    pub pin_i: Vec<f32>,
    /// Arduino: last pulse width (µs, for servos) and signal frequency (Hz, for tone).
    pub pin_pulse: Vec<f32>,
    pub pin_freq: Vec<f32>,
    /// Arduino: Intel HEX contents of the loaded program.
    pub data: String,
    /// Arduino: saved EEPROM contents (hex).
    pub eeprom: String,
}

#[derive(Clone, Debug)]
pub struct EWire {
    pub a: usize,
    pub b: usize,
    pub wire: Option<u32>,
    pub i: f32,
}

#[derive(Default)]
pub struct Elec {
    pub parts: Vec<EPart>,
    pub wires: Vec<EWire>,
    sig: Vec<u32>,
    pub dirty: bool,
    node: HashMap<usize, usize>,
    pub by_comp: HashMap<u32, usize>,
    pub by_wire: HashMap<u32, usize>,
    pub short: bool,
    /// Which Arduino pin a servo SIG / buzzer + terminal is wired straight to: part -> (Arduino part, pin).
    pub sig_src: HashMap<usize, (usize, usize)>,
    /// Which Arduino pin each terminal of servos, buzzers and screens is wired straight to.
    pub bus: HashMap<usize, Vec<Option<(usize, usize)>>>,
    /// Nodes of the breadboard strips (part in the root circuit -> 64 strips).
    pub bb: HashMap<u32, Vec<usize>>,
    /// Node voltages (relative to ground: Arduino GND or the first battery's - terminal).
    pub node_v: Vec<f32>,
    /// Keys held on keypads (bit mask by part index).
    keys: Vec<u16>,
}

/// The LCD's internal resistances: the V0 contrast divider (VDD - V0) and the data-line pull-ups.
pub const LCD_BIAS_R: f64 = 10_000.0;
pub const LCD_PULLUP_R: f64 = 33_000.0;

pub fn led_vf(color: u32) -> f64 {
    match color % 4 {
        0 => 1.8, // red
        1 => 2.1, // green
        2 => 3.0, // blue
        _ => 2.0, // yellow
    }
}

/// Diodes in a part: (anode terminal index, cathode terminal index, threshold voltage, conductance).
fn diodes(p: &EPart) -> Vec<(usize, usize, f64, f64)> {
    let g = 1.0 / LED_R;
    match p.kind {
        Kind::Led if !p.burnt => vec![(0, 1, led_vf(p.color), g)],
        Kind::Diode => vec![(0, 1, 0.7, 2.0)],
        Kind::RgbLed => vec![(0, 3, 1.9, g), (1, 3, 2.9, g), (2, 3, 3.0, g)],
        Kind::SevenSegE => (0..8).map(|i| (i, 8, 1.8, g)).collect(),
        Kind::NpnE => vec![(1, 2, 0.7, 1.0 / BASE_R)],
        // LCD backlight: A -> K, with ~100 Ω built in
        Kind::LcdPar => vec![(14, 15, 2.9, 1.0 / 100.0)],
        _ => vec![],
    }
}

/// LDR resistance: light 0 -> 1 MΩ, 100 -> 1 kΩ (logarithmic).
pub fn ldr_r(light: u32) -> f64 {
    10f64.powf(6.0 - 3.0 * light.min(100) as f64 / 100.0)
}

fn stamp_g(a: &mut [f64], n: usize, i: usize, j: usize, g: f64) {
    a[i * n + i] += g;
    a[j * n + j] += g;
    a[i * n + j] -= g;
    a[j * n + i] -= g;
}

/// current from a to k = (Va - Vk - v0) * g
fn stamp_vr(a: &mut [f64], b: &mut [f64], n: usize, ai: usize, ki: usize, v0: f64, g: f64) {
    stamp_g(a, n, ai, ki, g);
    b[ai] += g * v0;
    b[ki] -= g * v0;
}

fn gauss(a: &mut [f64], b: &mut [f64], n: usize) -> bool {
    for c in 0..n {
        let mut p = c;
        for r in c + 1..n {
            if a[r * n + c].abs() > a[p * n + c].abs() {
                p = r;
            }
        }
        if a[p * n + c].abs() < 1e-18 {
            return false;
        }
        if p != c {
            for k in 0..n {
                a.swap(c * n + k, p * n + k);
            }
            b.swap(c, p);
        }
        let d = a[c * n + c];
        for r in c + 1..n {
            let f = a[r * n + c] / d;
            if f == 0.0 {
                continue;
            }
            for k in c..n {
                a[r * n + k] -= f * a[c * n + k];
            }
            b[r] -= f * b[c];
        }
    }
    for c in (0..n).rev() {
        let mut s = b[c];
        for k in c + 1..n {
            s -= a[c * n + k] * b[k];
        }
        b[c] = s / a[c * n + c];
    }
    true
}

fn uf_find(p: &mut [usize], mut x: usize) -> usize {
    while p[x] != x {
        p[x] = p[p[x]];
        x = p[x];
    }
    x
}

impl Elec {
    /// Builds the node and lookup tables after compiling.
    pub fn finalize(&mut self) {
        self.node.clear();
        self.by_comp.clear();
        self.by_wire.clear();
        self.sig_src.clear();
        self.bus.clear();
        for p in &self.parts {
            for &t in &p.terms {
                let n = self.node.len();
                self.node.entry(t).or_insert(n);
            }
        }
        for w in &self.wires {
            for t in [w.a, w.b] {
                let n = self.node.len();
                self.node.entry(t).or_insert(n);
            }
        }
        for (i, p) in self.parts.iter().enumerate() {
            if let Some(c) = p.comp {
                self.by_comp.insert(c, i);
            }
        }
        for (i, w) in self.wires.iter().enumerate() {
            if let Some(id) = w.wire {
                self.by_wire.insert(id, i);
            }
        }
        // groups of nodes joined directly by wires
        let mut uf: Vec<usize> = (0..self.node.len()).collect();
        for w in &self.wires {
            let (a, b) = (uf_find(&mut uf, self.node[&w.a]), uf_find(&mut uf, self.node[&w.b]));
            uf[a] = b;
        }
        let mut pin_group: HashMap<usize, (usize, usize)> = HashMap::new();
        for (k, p) in self.parts.iter().enumerate() {
            if p.kind == Kind::Arduino {
                for pin in 0..20 {
                    if let Some(&t) = p.terms.get(ARD_PIN0 + pin) {
                        let g = uf_find(&mut uf, self.node[&t]);
                        pin_group.insert(g, (k, pin));
                    }
                }
            }
        }
        for (k, p) in self.parts.iter().enumerate() {
            if matches!(p.kind, Kind::Servo | Kind::Buzzer | Kind::LcdPar | Kind::LcdI2c | Kind::Oled | Kind::Keypad) {
                let b: Vec<Option<(usize, usize)>> = p
                    .terms
                    .iter()
                    .map(|t| {
                        let g = uf_find(&mut uf, self.node[t]);
                        pin_group.get(&g).copied()
                    })
                    .collect();
                if matches!(p.kind, Kind::Servo | Kind::Buzzer) {
                    if let Some(Some(src)) = b.first() {
                        self.sig_src.insert(k, *src);
                    } else if p.kind == Kind::Buzzer {
                        // pin -> series resistor -> buzzer +: the sound still comes from that pin
                        if let Some(&t) = p.terms.first() {
                            let g = uf_find(&mut uf, self.node[&t]);
                            let via = self.parts.iter().filter(|r| r.kind == Kind::Resistor && r.terms.len() == 2).find_map(|r| {
                                let (ga, gb) = (uf_find(&mut uf, self.node[&r.terms[0]]), uf_find(&mut uf, self.node[&r.terms[1]]));
                                if ga == g { pin_group.get(&gb).copied() } else if gb == g { pin_group.get(&ga).copied() } else { None }
                            });
                            if let Some(src) = via {
                                self.sig_src.insert(k, src);
                            }
                        }
                    }
                }
                self.bus.insert(k, b);
            }
        }
        self.dirty = true;
    }

    fn closed(p: &EPart, root: &Circuit, nets: &[bool]) -> bool {
        match p.kind {
            Kind::ESwitch | Kind::EButton => p
                .src
                .map(|i| root.components.get(i).map(|c| c.on).unwrap_or(false))
                .unwrap_or(p.const_on),
            Kind::Relay => p.on,
            Kind::ESwitchLogic => p.ctrl.and_then(|n| nets.get(n).copied()).unwrap_or(false),
            _ => false,
        }
    }

    /// Arduino pin running PWM (partly on): duty cycle.
    fn pwm_duty(d: &Drive) -> Option<f32> {
        match *d {
            Drive::Out(v) if v > 0.05 && v < 4.95 => Some(v / 5.0),
            _ => None,
        }
    }

    /// The pin's instantaneous output voltage at a given PWM phase.
    fn out_v(d: &Drive, v: f32, phase: Option<f32>) -> f64 {
        match (Self::pwm_duty(d), phase) {
            (Some(duty), Some(ph)) => {
                if ph < duty {
                    5.0
                } else {
                    0.0
                }
            }
            _ => v as f64,
        }
    }

    fn pot_r(p: &EPart) -> (f64, f64) {
        let r = (p.param as f64).max(1.0);
        let pos = p.color.min(100) as f64 / 100.0;
        // position 100: W is close to 1, 0: close to 2
        ((r * (1.0 - pos)).max(0.5), (r * pos).max(0.5))
    }

    /// Solves the circuit at one instant (until diode and transistor states are consistent).
    /// `phase`: PWM phase 0..1.
    fn solve_v(&self, closed: &[bool], cond: &mut [u32], phase: Option<f32>) -> Vec<f64> {
        let n = self.node.len();
        let nd = |t: usize| -> usize { self.node[&t] };
        let mut v = vec![0.0f64; n];
        for _ in 0..40 {
            let mut a = vec![0.0f64; n * n];
            let mut b = vec![0.0f64; n];
            for i in 0..n {
                a[i * n + i] += GMIN;
            }
            for (k, p) in self.parts.iter().enumerate() {
                let t: Vec<usize> = p.terms.iter().map(|&x| nd(x)).collect();
                for (di, &(ai, ki, vf, g)) in diodes(p).iter().enumerate() {
                    if cond[k] & (1 << di) != 0 {
                        stamp_vr(&mut a, &mut b, n, t[ai], t[ki], vf, g);
                    }
                }
                match p.kind {
                    Kind::Battery => stamp_vr(&mut a, &mut b, n, t[1], t[0], -(p.param as f64), 1.0 / BATTERY_R),
                    Kind::ESwitch | Kind::EButton | Kind::ESwitchLogic => {
                        if closed[k] {
                            stamp_g(&mut a, n, t[0], t[1], G_CLOSED);
                        }
                    }
                    Kind::Keypad => {
                        // held key: joins the row line and the column line through a ~100 Ω membrane contact
                        let keys = self.keys.get(k).copied().unwrap_or(0);
                        for i in 0..16 {
                            if keys & (1 << i) != 0 {
                                stamp_g(&mut a, n, t[i / 4], t[4 + i % 4], 1.0 / 100.0);
                            }
                        }
                    }
                    Kind::Bulb => stamp_g(&mut a, n, t[0], t[1], 1.0 / BULB_R),
                    Kind::Resistor => stamp_g(&mut a, n, t[0], t[1], 1.0 / (p.param as f64).max(1e-3)),
                    Kind::Pot => {
                        let (r1, r2) = Self::pot_r(p);
                        stamp_g(&mut a, n, t[0], t[1], 1.0 / r1);
                        stamp_g(&mut a, n, t[1], t[2], 1.0 / r2);
                    }
                    Kind::Ldr => stamp_g(&mut a, n, t[0], t[1], 1.0 / ldr_r(p.color)),
                    Kind::Buzzer => stamp_g(&mut a, n, t[0], t[1], 1.0 / BUZZER_R),
                    Kind::Motor => stamp_g(&mut a, n, t[0], t[1], 1.0 / MOTOR_R),
                    Kind::Servo => {
                        stamp_g(&mut a, n, t[1], t[2], 1.0 / SERVO_R);
                        stamp_g(&mut a, n, t[0], t[2], 1e-5);
                    }
                    Kind::NpnE => {
                        // if the B-E diode conducts: Ic = β·Ib in the active region, C-E ≈ 0.2 V in saturation
                        if cond[k] & 1 != 0 {
                            let (c, bb, e) = (t[0], t[1], t[2]);
                            if cond[k] & SAT_BIT != 0 {
                                stamp_vr(&mut a, &mut b, n, c, e, VCE_SAT, 10.0);
                            } else {
                                let kk = BETA / BASE_R;
                                a[c * n + bb] += kk;
                                a[c * n + e] -= kk;
                                b[c] += kk * 0.7;
                                a[e * n + bb] -= kk;
                                a[e * n + e] += kk;
                                b[e] -= kk * 0.7;
                            }
                        }
                        stamp_g(&mut a, n, t[0], t[2], 1e-8);
                    }
                    Kind::LcdPar => {
                        stamp_g(&mut a, n, t[1], t[0], 1.0 / 5000.0);
                        // V0: contrast divider tied to VDD (if left floating V0 = VDD and nothing shows)
                        stamp_g(&mut a, n, t[2], t[1], 1.0 / LCD_BIAS_R);
                        // RS, RW, D0-D7: the chip's internal pull-ups (a floating terminal reads 1)
                        for &x in [t[3], t[4]].iter().chain(&t[6..14]) {
                            stamp_g(&mut a, n, x, t[1], 1.0 / LCD_PULLUP_R);
                        }
                        // E: no pull-up, very high impedance
                        stamp_g(&mut a, n, t[5], t[0], 1e-7);
                    }
                    Kind::LcdI2c | Kind::Oled => {
                        // supply load and the on-board SDA/SCL pull-up resistors
                        let (load, pull) = if p.kind == Kind::LcdI2c { (250.0, 4700.0) } else { (500.0, 10_000.0) };
                        stamp_g(&mut a, n, t[1], t[0], 1.0 / load);
                        stamp_g(&mut a, n, t[2], t[1], 1.0 / pull);
                        stamp_g(&mut a, n, t[3], t[1], 1.0 / pull);
                    }
                    Kind::Relay => {
                        stamp_g(&mut a, n, t[0], t[1], 1.0 / COIL_R);
                        if p.on {
                            stamp_g(&mut a, n, t[2], t[3], G_CLOSED);
                        }
                    }
                    Kind::Voltmeter => stamp_g(&mut a, n, t[0], t[1], 1e-7),
                    Kind::Ammeter => stamp_g(&mut a, n, t[0], t[1], G_WIRE),
                    Kind::Probe => stamp_g(&mut a, n, t[0], t[1], 1e-6),
                    Kind::Arduino => {
                        let gnd = t[0];
                        // USB ground: the board's GND is tied to the reference point
                        a[gnd * n + gnd] += 1e-4;
                        stamp_g(&mut a, n, t[0], t[1], G_WIRE);
                        stamp_vr(&mut a, &mut b, n, t[2], gnd, 5.0, 1.0 / 0.05);
                        stamp_vr(&mut a, &mut b, n, t[3], gnd, 3.3, 1.0 / 0.5);
                        for (pi, d) in p.drive.iter().enumerate() {
                            let pt = t[ARD_PIN0 + pi];
                            match *d {
                                Drive::Out(v) => {
                                    stamp_vr(&mut a, &mut b, n, pt, gnd, Self::out_v(d, v, phase), 1.0 / PIN_R)
                                }
                                Drive::Pullup => stamp_vr(&mut a, &mut b, n, pt, gnd, 5.0, 1.0 / PULLUP_R),
                                // input: ~10 MΩ
                                Drive::HiZ => stamp_g(&mut a, n, pt, gnd, 1e-7),
                            }
                        }
                    }
                    _ => {}
                }
            }
            for w in &self.wires {
                stamp_g(&mut a, n, nd(w.a), nd(w.b), G_WIRE);
            }
            if !gauss(&mut a, &mut b, n) {
                break;
            }
            v = b;
            // do the diode / transistor assumptions hold?
            let mut flip = false;
            for (k, p) in self.parts.iter().enumerate() {
                for (di, &(ai, ki, vf, g)) in diodes(p).iter().enumerate() {
                    let vd = v[nd(p.terms[ai])] - v[nd(p.terms[ki])];
                    let bit = 1u32 << di;
                    if cond[k] & bit != 0 {
                        if (vd - vf) * g < -1e-9 {
                            cond[k] &= !bit;
                            flip = true;
                        }
                    } else if vd > vf + 1e-6 {
                        cond[k] |= bit;
                        flip = true;
                    }
                }
                if p.kind == Kind::NpnE {
                    let (vc, vb, ve) = (v[nd(p.terms[0])], v[nd(p.terms[1])], v[nd(p.terms[2])]);
                    if cond[k] & 1 == 0 {
                        cond[k] &= !SAT_BIT;
                    } else if cond[k] & SAT_BIT == 0 {
                        if vc - ve < VCE_SAT - 1e-6 {
                            cond[k] |= SAT_BIT;
                            flip = true;
                        }
                    } else {
                        let ib = ((vb - ve - 0.7) / BASE_R).max(0.0);
                        let ic = (vc - ve - VCE_SAT) * 10.0;
                        if ic > BETA * ib + 1e-9 {
                            cond[k] &= !SAT_BIT;
                            flip = true;
                        }
                    }
                }
            }
            if !flip {
                break;
            }
        }
        v
    }

    /// Solves the circuit. Returns the voltage sensors' new logic values (gate, value).
    /// With PWM the period is split into 8 phases; the readings are the average over the phases.
    pub fn solve(&mut self, root: &Circuit, nets: &[bool]) -> Vec<(usize, bool)> {
        if self.parts.is_empty() {
            return Vec::new();
        }
        let closed: Vec<bool> = self.parts.iter().map(|p| Self::closed(p, root, nets)).collect();
        self.keys = self
            .parts
            .iter()
            .map(|p| match (p.kind, p.src) {
                (Kind::Keypad, Some(i)) => root.components.get(i).map(|c| c.value as u16).unwrap_or(0),
                _ => 0,
            })
            .collect();
        let sig: Vec<u32> = self
            .parts
            .iter()
            .zip(&closed)
            .zip(&self.keys)
            .map(|((p, &c), &keys)| {
                let mut h = (c as u32) | ((p.burnt as u32) << 1) ^ p.param.to_bits().rotate_left(2) ^ (p.color << 5) ^ ((keys as u32) << 9);
                for (i, d) in p.drive.iter().enumerate() {
                    let x = match d {
                        Drive::HiZ => 1,
                        Drive::Pullup => 2,
                        Drive::Out(v) => v.to_bits() | 3,
                    };
                    h ^= x.rotate_left(i as u32 * 7 + 3).wrapping_mul(0x9E37_79B9);
                }
                h
            })
            .collect();
        if !self.dirty && sig == self.sig {
            return Vec::new();
        }
        self.sig = sig;
        self.dirty = false;

        let has_pwm = self.parts.iter().any(|p| p.drive.iter().any(|d| Self::pwm_duty(d).is_some()));
        let phases: Vec<Option<f32>> =
            if has_pwm { (0..8).map(|k| Some((k as f32 + 0.5) / 8.0)).collect() } else { vec![None] };
        let np = phases.len() as f32;
        let mut cond: Vec<u32> = self.parts.iter().map(|p| p.cond).collect();
        let mut sum: Vec<EReading> = vec![EReading::default(); self.parts.len()];
        let mut pin_v: Vec<Vec<f32>> = self.parts.iter().map(|p| vec![0.0; p.drive.len()]).collect();
        let mut pin_i = pin_v.clone();
        let mut wire_i = vec![0.0f32; self.wires.len()];
        let mut burn_now = vec![false; self.parts.len()];
        let mut short = false;
        let gnd = self
            .parts
            .iter()
            .find(|p| p.kind == Kind::Arduino)
            .map(|p| p.terms[0])
            .or_else(|| self.parts.iter().find(|p| p.kind == Kind::Battery).map(|p| p.terms[1]))
            .and_then(|t| self.node.get(&t).copied());
        let mut node_v = vec![0.0f32; self.node.len()];

        for ph in phases {
            let v = self.solve_v(&closed, &mut cond, ph);
            let v0 = gnd.map(|g| v[g]).unwrap_or(0.0);
            for (k, x) in v.iter().enumerate() {
                node_v[k] += (x - v0) as f32 / np;
            }
            let vt = |t: usize| v[self.node[&t]];
            for (k, p) in self.parts.iter().enumerate() {
                let v0 = vt(p.terms[0]);
                let v1 = vt(p.terms[1]);
                let vd = v0 - v1;
                let s = &mut sum[k];
                let f = |x: f64| x as f32 / np;
                s.v += f(vd);
                // diode currents
                let dcur: Vec<f64> = diodes(p)
                    .iter()
                    .enumerate()
                    .map(|(di, &(ai, ki, vf, g))| {
                        if cond[k] & (1 << di) != 0 {
                            ((vt(p.terms[ai]) - vt(p.terms[ki]) - vf) * g).max(0.0)
                        } else {
                            0.0
                        }
                    })
                    .collect();
                match p.kind {
                    Kind::Battery => {
                        let i = (v1 - v0 + p.param as f64) / BATTERY_R;
                        s.i += f(i);
                        if i > 4.0 {
                            s.short = true;
                        }
                    }
                    Kind::ESwitch | Kind::EButton | Kind::ESwitchLogic => {
                        if closed[k] {
                            s.i += f(vd * G_CLOSED);
                        }
                    }
                    Kind::Keypad => s.state = self.keys.get(k).copied().unwrap_or(0) as f32,
                    Kind::Bulb => {
                        s.i += f(vd / BULB_R);
                        s.bright += f(((vd * vd / BULB_R) / 1.2).clamp(0.0, 1.0));
                    }
                    Kind::Resistor => s.i += f(vd / (p.param as f64).max(1e-3)),
                    Kind::Pot => {
                        let (r1, _) = Self::pot_r(p);
                        let vw = vt(p.terms[1]);
                        s.v += f(v1 - vt(p.terms[2])); // reading: between 1 and 2
                        s.i += f((v0 - vw) / r1);
                        s.aux += f(vw - vt(p.terms[2]));
                    }
                    Kind::Ldr => {
                        let r = ldr_r(p.color);
                        s.i += f(vd / r);
                        s.aux = r as f32;
                    }
                    Kind::Buzzer => {
                        let i = vd / BUZZER_R;
                        s.i += f(i);
                        s.bright += f((i / 0.025).clamp(0.0, 1.0));
                    }
                    Kind::Motor => {
                        let i = vd / MOTOR_R;
                        s.i += f(i);
                        s.aux += f((i / 0.2).clamp(-1.0, 1.0));
                    }
                    Kind::Servo => {
                        let vs = vt(p.terms[1]) - vt(p.terms[2]);
                        s.v += f(vs - vd);
                        s.i += f(vs / SERVO_R);
                    }
                    Kind::NpnE => {
                        let (vc, vb, ve) = (v0, v1, vt(p.terms[2]));
                        s.v += f(vc - ve - vd);
                        let ib = dcur[0];
                        let ic = if cond[k] & 1 == 0 {
                            0.0
                        } else if cond[k] & SAT_BIT != 0 {
                            (vc - ve - VCE_SAT) * 10.0
                        } else {
                            BETA * (vb - ve - 0.7) / BASE_R
                        };
                        s.i += f(ic);
                        s.i2 += f(ib);
                        if ic > 1e-4 {
                            s.on = true;
                        }
                    }
                    Kind::Led | Kind::Diode => {
                        let i = dcur.first().copied().unwrap_or(0.0);
                        s.i += f(i);
                        if p.kind == Kind::Led {
                            s.bright += f(if i > 0.0005 { (i / 0.02).clamp(0.15, 1.0) } else { 0.0 });
                            if i > 0.06 && !p.burnt {
                                burn_now[k] = true;
                            }
                        }
                    }
                    Kind::RgbLed => {
                        for (ch, &i) in dcur.iter().enumerate() {
                            s.rgb[ch] += f(if i > 0.0003 { (i / 0.015).clamp(0.1, 1.0) } else { 0.0 });
                            s.i += f(i);
                        }
                    }
                    Kind::SevenSegE => {
                        for (sg, &i) in dcur.iter().enumerate() {
                            if i > 0.0005 {
                                s.segs |= 1 << sg;
                            }
                            s.i += f(i);
                        }
                    }
                    Kind::LcdPar | Kind::LcdI2c | Kind::Oled => {
                        // reading: supply voltage (VCC - GND)
                        s.v -= 2.0 * f(vd);
                        let load = match p.kind {
                            Kind::LcdPar => 5000.0,
                            Kind::LcdI2c => 250.0,
                            _ => 500.0,
                        };
                        s.i += f(-vd / load);
                        if p.kind == Kind::LcdPar {
                            for (j, &tt) in p.terms.iter().enumerate().take(16) {
                                s.tv[j] += f(vt(tt) - vt(p.terms[0]));
                            }
                            let ib = dcur[0];
                            s.i2 += f(ib);
                            s.bright += f((ib / 0.015).clamp(0.0, 1.0).powf(0.7));
                        }
                    }
                    Kind::Relay => {
                        s.i += f(vd / COIL_R);
                        if p.on {
                            s.i2 += f((vt(p.terms[2]) - vt(p.terms[3])) * G_CLOSED);
                        }
                    }
                    Kind::Voltmeter => s.i += f(vd * 1e-7),
                    Kind::Ammeter => s.i += f(vd * G_WIRE),
                    Kind::Arduino => {
                        let g0 = vt(p.terms[0]);
                        let v5 = vt(p.terms[2]) - g0;
                        s.v += f(v5 - vd); // reading: the 5V pin
                        let mut tot = (5.0 - v5) / 0.05;
                        if tot > 0.5 {
                            s.short = true;
                        }
                        for (pi, d) in p.drive.iter().enumerate() {
                            let vp = vt(p.terms[ARD_PIN0 + pi]) - g0;
                            let ip = match *d {
                                Drive::Out(v) => (Self::out_v(d, v, ph) - vp) / PIN_R,
                                Drive::Pullup => (5.0 - vp) / PULLUP_R,
                                Drive::HiZ => 0.0,
                            };
                            pin_v[k][pi] += f(vp);
                            pin_i[k][pi] += f(ip);
                            if ip.abs() > 0.04 {
                                s.overload = true;
                            }
                            tot += ip.max(0.0);
                        }
                        s.i += f(tot);
                    }
                    _ => {}
                }
            }
            for (wi, w) in self.wires.iter().enumerate() {
                wire_i[wi] += ((vt(w.a) - vt(w.b)) * G_WIRE) as f32 / np;
            }
        }

        let mut probes = Vec::new();
        let mut burn = false;
        for (k, p) in self.parts.iter_mut().enumerate() {
            p.cond = cond[k];
            let mut r = sum[k];
            r.closed = closed[k];
            r.on = r.on || p.on;
            if burn_now[k] {
                p.burnt = true;
                burn = true;
            }
            r.burnt = p.burnt;
            match p.kind {
                Kind::Relay => {
                    r.closed = p.on;
                    p.pending = r.i.abs() > 0.02;
                }
                Kind::Arduino => {
                    r.on = true;
                    p.pin_v = std::mem::take(&mut pin_v[k]);
                    p.pin_i = std::mem::take(&mut pin_i[k]);
                }
                Kind::Probe => {
                    if let Some(g) = p.probe_gate {
                        probes.push((g, r.v > 2.5));
                    }
                }
                _ => {}
            }
            short |= r.short;
            p.r = r;
        }
        for (w, i) in self.wires.iter_mut().zip(wire_i) {
            w.i = i;
        }
        self.short = short;
        self.node_v = node_v;
        if burn {
            self.dirty = true;
        }
        probes
    }

    /// Voltages at both ends of an electric wire (relative to ground).
    pub fn wire_v(&self, wire: u32) -> Option<(f32, f32)> {
        let w = &self.wires[*self.by_wire.get(&wire)?];
        let v = |t: usize| self.node.get(&t).and_then(|n| self.node_v.get(*n)).copied();
        Some((v(w.a)?, v(w.b)?))
    }

    /// Voltage of a breadboard strip (None if the strip isn't used).
    pub fn strip_v(&self, comp: u32, strip: usize) -> Option<f32> {
        let n = *self.bb.get(&comp)?.get(strip)?;
        self.node_v.get(*self.node.get(&n)?).copied()
    }

    /// At the end of a tick, updates relays and parts that change over time (servo, motor, buzzer).
    /// `dt`: tick length (seconds). True if a relay changed.
    pub fn step_relays(&mut self, dt: f32) -> bool {
        let mut changed = false;
        for k in 0..self.parts.len() {
            let p = &self.parts[k];
            match p.kind {
                Kind::Relay if p.pending != p.on => {
                    self.parts[k].on = self.parts[k].pending;
                    changed = true;
                }
                Kind::Motor => {
                    let sp = p.r.aux;
                    self.parts[k].state = (p.state + sp * 1080.0 * dt).rem_euclid(360.0);
                }
                Kind::Servo => {
                    let powered = p.r.v > 4.0;
                    let pulse = self
                        .sig_src
                        .get(&k)
                        .and_then(|&(ap, pin)| self.parts[ap].pin_pulse.get(pin).copied())
                        .unwrap_or(0.0);
                    if powered && (400.0..=2700.0).contains(&pulse) {
                        let target = ((pulse - 544.0) / (2400.0 - 544.0) * 180.0).clamp(0.0, 180.0);
                        let step = 600.0 * dt; // 60° in ~0.1 s
                        let cur = p.state;
                        self.parts[k].state = cur + (target - cur).clamp(-step, step);
                    }
                }
                Kind::Buzzer => {
                    let freq = self
                        .sig_src
                        .get(&k)
                        .and_then(|&(ap, pin)| self.parts[ap].pin_freq.get(pin).copied())
                        .unwrap_or(0.0);
                    // if the pin toggled during this step (tone) it sounds at that frequency; it counts even if it
                    // went quiet by the end of the step, so short beeps are heard. Steady current gives 2300 Hz (like an active buzzer).
                    self.parts[k].state = if freq > 20.0 && freq < 20_000.0 {
                        freq
                    } else if p.r.bright > 0.05 {
                        2300.0
                    } else {
                        0.0
                    };
                }
                _ => {}
            }
        }
        if changed {
            self.dirty = true;
        }
        changed
    }

    pub fn reset(&mut self) {
        for p in &mut self.parts {
            p.on = false;
            p.burnt = false;
            p.cond = 0;
            p.pending = false;
            p.state = 0.0;
        }
        self.dirty = true;
    }
}
