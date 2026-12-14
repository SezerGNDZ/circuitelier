//! Part icons: vector lines drawn in code.
//!
//! Every icon is defined in a 0..1 unit square and centred as a square inside the given
//! rectangle. Drawn in one colour as outlines; the caller picks the colour
//! (category colour in the palette, the part's state on the canvas).

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use crate::model::Kind;

/// A pen that draws from local coordinates onto the screen. `s`: radius scale.
pub struct Pen<'a> {
    pub p: &'a Painter,
    map: Box<dyn Fn(f32, f32) -> Pos2 + 'a>,
    pub s: f32,
    pub st: Stroke,
}

impl<'a> Pen<'a> {
    pub fn new(p: &'a Painter, map: impl Fn(f32, f32) -> Pos2 + 'a, s: f32, st: Stroke) -> Self {
        Self { p, map: Box::new(map), s, st }
    }
    pub fn with(&self, st: Stroke) -> Pen<'_> {
        Pen { p: self.p, map: Box::new(|x, y| (self.map)(x, y)), s: self.s, st }
    }
    pub fn pt(&self, x: f32, y: f32) -> Pos2 {
        (self.map)(x, y)
    }
    pub fn fill_poly(&self, pts: &[(f32, f32)], col: Color32) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::convex_polygon(v, col, Stroke::NONE));
    }
    pub fn text(&self, x: f32, y: f32, t: &str, size: f32, col: Color32) {
        self.p.text(self.pt(x, y), Align2::CENTER_CENTER, t, FontId::proportional((size * self.s).max(6.0)), col);
    }
    /// Dashed line.
    pub fn dashed(&self, a: (f32, f32), b: (f32, f32), n: usize) {
        for i in 0..n {
            let t0 = i as f32 / n as f32;
            let t1 = (i as f32 + 0.5) / n as f32;
            self.line(&[(a.0 + (b.0 - a.0) * t0, a.1 + (b.1 - a.1) * t0), (a.0 + (b.0 - a.0) * t1, a.1 + (b.1 - a.1) * t1)]);
        }
    }
    pub fn zigzag(&self, x0: f32, x1: f32, y: f32, amp: f32, n: usize) {
        let mut v = vec![(x0, y)];
        for i in 0..n {
            let x = x0 + (x1 - x0) * (i as f32 + 0.5) / n as f32;
            v.push((x, if i % 2 == 0 { y - amp } else { y + amp }));
        }
        v.push((x1, y));
        self.line(&v);
    }
    pub fn line(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::line(v, self.st));
    }
    pub fn poly(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::closed_line(v, self.st));
    }
    pub fn path(&self, v: Vec<(f32, f32)>, closed: bool) {
        let v: Vec<Pos2> = v.into_iter().map(|(x, y)| self.pt(x, y)).collect();
        self.p.add(if closed { Shape::closed_line(v, self.st) } else { Shape::line(v, self.st) });
    }
    pub fn circle(&self, x: f32, y: f32, r: f32) {
        self.p.circle_stroke(self.pt(x, y), r * self.s, self.st);
    }
    pub fn dot(&self, x: f32, y: f32, r: f32) {
        self.p.circle_filled(self.pt(x, y), r * self.s, self.st.color);
    }
    pub fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.poly(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
    }
}

pub fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32, n: usize) -> Vec<(f32, f32)> {
    (0..=n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn quad(p0: (f32, f32), c: (f32, f32), p1: (f32, f32), n: usize) -> Vec<(f32, f32)> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            (u * u * p0.0 + 2.0 * u * t * c.0 + t * t * p1.0, u * u * p0.1 + 2.0 * u * t * c.1 + t * t * p1.1)
        })
        .collect()
}

/// AND body (D shape). `tip`: rightmost point.
fn and_shape(pen: &Pen, tip: f32) {
    let r = 0.3;
    let cx = tip - r;
    let mut v = vec![(0.18, 0.2), (cx, 0.2)];
    v.extend(arc(cx, 0.5, r, -90.0, 90.0, 16));
    v.push((0.18, 0.8));
    pen.path(v, true);
}

/// OR body (shield shape). `back`: x offset of the back curve.
fn or_shape(pen: &Pen, tip: f32) {
    let mut v = quad((0.16, 0.2), (0.55, 0.2), (tip, 0.5), 12);
    v.extend(quad((tip, 0.5), (0.55, 0.8), (0.16, 0.8), 12).into_iter().skip(1));
    v.extend(quad((0.16, 0.8), (0.32, 0.5), (0.16, 0.2), 10).into_iter().skip(1));
    pen.path(v, true);
}

fn xor_back(pen: &Pen) {
    pen.path(quad((0.07, 0.8), (0.23, 0.5), (0.07, 0.2), 10), false);
}

fn bubble(pen: &Pen, x: f32) {
    pen.circle(x + 0.06, 0.5, 0.06);
}

/// Empty 7-segment digit.
fn seg7(pen: &Pen, x0: f32, y0: f32, x1: f32, y1: f32) {
    let m = (y0 + y1) / 2.0;
    let g = (x1 - x0) * 0.12;
    pen.line(&[(x0 + g, y0), (x1 - g, y0)]);
    pen.line(&[(x0 + g, m), (x1 - g, m)]);
    pen.line(&[(x0 + g, y1), (x1 - g, y1)]);
    pen.line(&[(x0, y0 + g), (x0, m - g)]);
    pen.line(&[(x1, y0 + g), (x1, m - g)]);
    pen.line(&[(x0, m + g), (x0, y1 - g)]);
    pen.line(&[(x1, m + g), (x1, y1 - g)]);
}

fn ff_box(pen: &Pen) {
    pen.rect(0.24, 0.15, 0.76, 0.85);
    pen.line(&[(0.24, 0.62), (0.34, 0.69), (0.24, 0.76)]);
}

fn chip(pen: &Pen) {
    pen.rect(0.26, 0.14, 0.74, 0.86);
    for k in 0..4 {
        let y = 0.25 + k as f32 * 0.165;
        pen.line(&[(0.16, y), (0.26, y)]);
        pen.line(&[(0.74, y), (0.84, y)]);
    }
    for i in 0..3 {
        for j in 0..3 {
            pen.dot(0.38 + i as f32 * 0.12, 0.32 + j as f32 * 0.12, 0.025);
        }
    }
}

fn transistor(pen: &Pen, npn: bool) {
    pen.circle(0.5, 0.5, 0.33);
    pen.line(&[(0.42, 0.3), (0.42, 0.7)]);
    pen.line(&[(0.2, 0.5), (0.42, 0.5)]);
    pen.line(&[(0.42, 0.4), (0.64, 0.24)]);
    pen.line(&[(0.42, 0.6), (0.64, 0.76)]);
    if npn {
        pen.poly(&[(0.64, 0.76), (0.52, 0.74), (0.59, 0.65)]);
    } else {
        pen.poly(&[(0.43, 0.61), (0.55, 0.62), (0.49, 0.71)]);
    }
}

/// Draws a part's icon as a square centred in `rect`.
pub fn draw(painter: &Painter, kind: Kind, rect: Rect, color: Color32, width: f32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(s / 2.0);
    let pen = Pen::new(painter, move |x, y| o + Vec2::new(x * s, y * s), s, Stroke::new(width, color));
    draw_with(&pen, kind);
}

/// Draws the icon with the given pen (in the 0..1 unit square).
pub fn draw_with(pen: &Pen, kind: Kind) {
    match kind {
        Kind::Battery => {
            pen.line(&[(0.08, 0.5), (0.42, 0.5)]);
            pen.line(&[(0.42, 0.22), (0.42, 0.78)]);
            pen.with(Stroke::new(pen.st.width * 2.2, pen.st.color)).line(&[(0.58, 0.36), (0.58, 0.64)]);
            pen.line(&[(0.58, 0.5), (0.92, 0.5)]);
            pen.line(&[(0.22, 0.27), (0.32, 0.27)]);
            pen.line(&[(0.27, 0.22), (0.27, 0.32)]);
        }
        Kind::ESwitch => {
            pen.line(&[(0.08, 0.62), (0.28, 0.62)]);
            pen.circle(0.3, 0.62, 0.025);
            pen.line(&[(0.3, 0.62), (0.68, 0.34)]);
            pen.circle(0.7, 0.62, 0.025);
            pen.line(&[(0.72, 0.62), (0.92, 0.62)]);
        }
        Kind::EButton => {
            pen.line(&[(0.08, 0.66), (0.28, 0.66)]);
            pen.circle(0.3, 0.66, 0.025);
            pen.circle(0.7, 0.66, 0.025);
            pen.line(&[(0.72, 0.66), (0.92, 0.66)]);
            pen.line(&[(0.24, 0.47), (0.76, 0.47)]);
            pen.line(&[(0.5, 0.47), (0.5, 0.22)]);
            pen.line(&[(0.4, 0.22), (0.6, 0.22)]);
        }
        Kind::Bulb => {
            pen.line(&[(0.06, 0.5), (0.24, 0.5)]);
            pen.line(&[(0.76, 0.5), (0.94, 0.5)]);
            pen.circle(0.5, 0.5, 0.26);
            let d = 0.184;
            pen.line(&[(0.5 - d, 0.5 - d), (0.5 + d, 0.5 + d)]);
            pen.line(&[(0.5 - d, 0.5 + d), (0.5 + d, 0.5 - d)]);
        }
        Kind::Resistor => {
            pen.line(&[(0.06, 0.5), (0.2, 0.5)]);
            pen.zigzag(0.2, 0.8, 0.5, 0.14, 6);
            pen.line(&[(0.8, 0.5), (0.94, 0.5)]);
        }
        Kind::Diode | Kind::Led => {
            pen.line(&[(0.06, 0.55), (0.38, 0.55)]);
            pen.poly(&[(0.38, 0.35), (0.38, 0.75), (0.62, 0.55)]);
            pen.line(&[(0.62, 0.35), (0.62, 0.75)]);
            pen.line(&[(0.62, 0.55), (0.94, 0.55)]);
            if kind == Kind::Led {
                for (x, y) in [(0.52, 0.3), (0.64, 0.36)] {
                    pen.line(&[(x, y), (x + 0.14, y - 0.14)]);
                    pen.poly(&[(x + 0.16, y - 0.16), (x + 0.07, y - 0.13), (x + 0.13, y - 0.07)]);
                }
            }
        }
        Kind::Breadboard => {
            pen.rect(0.06, 0.15, 0.94, 0.85);
            pen.line(&[(0.12, 0.25), (0.88, 0.25)]);
            pen.line(&[(0.12, 0.75), (0.88, 0.75)]);
            for i in 0..6 {
                let x = 0.2 + i as f32 * 0.12;
                for y in [0.38f32, 0.46, 0.56, 0.64] {
                    pen.dot(x, y, 0.025);
                }
            }
        }
        Kind::Pot => {
            pen.line(&[(0.05, 0.45), (0.2, 0.45)]);
            pen.zigzag(0.2, 0.8, 0.45, 0.13, 6);
            pen.line(&[(0.8, 0.45), (0.95, 0.45)]);
            pen.line(&[(0.5, 0.92), (0.5, 0.66)]);
            pen.poly(&[(0.5, 0.62), (0.43, 0.74), (0.57, 0.74)]);
        }
        Kind::Ldr => {
            pen.line(&[(0.05, 0.6), (0.25, 0.6)]);
            pen.rect(0.25, 0.5, 0.75, 0.7);
            pen.line(&[(0.75, 0.6), (0.95, 0.6)]);
            for x in [0.3, 0.5] {
                pen.line(&[(x, 0.12), (x + 0.14, 0.38)]);
                pen.poly(&[(x + 0.16, 0.42), (x + 0.07, 0.34), (x + 0.17, 0.3)]);
            }
        }
        Kind::RgbLed => {
            for (i, y) in [0.28f32, 0.5, 0.72].iter().enumerate() {
                let _ = i;
                pen.line(&[(0.05, *y), (0.35, *y)]);
                pen.poly(&[(0.35, y - 0.08), (0.35, y + 0.08), (0.5, *y)]);
                pen.line(&[(0.5, y - 0.08), (0.5, y + 0.08)]);
                pen.line(&[(0.5, *y), (0.7, *y)]);
            }
            pen.line(&[(0.7, 0.28), (0.7, 0.72)]);
            pen.line(&[(0.7, 0.5), (0.95, 0.5)]);
        }
        Kind::SevenSegE => {
            pen.rect(0.22, 0.08, 0.78, 0.92);
            pen.line(&[(0.35, 0.2), (0.65, 0.2)]);
            pen.line(&[(0.35, 0.5), (0.65, 0.5)]);
            pen.line(&[(0.35, 0.8), (0.65, 0.8)]);
            pen.line(&[(0.33, 0.23), (0.33, 0.47)]);
            pen.line(&[(0.67, 0.23), (0.67, 0.47)]);
            pen.line(&[(0.33, 0.53), (0.33, 0.77)]);
            pen.line(&[(0.67, 0.53), (0.67, 0.77)]);
        }
        Kind::Buzzer => {
            pen.line(&[(0.05, 0.5), (0.3, 0.5)]);
            pen.path(arc(0.5, 0.55, 0.22, 180.0, 360.0, 12), false);
            pen.line(&[(0.28, 0.55), (0.72, 0.55)]);
            pen.line(&[(0.7, 0.5), (0.95, 0.5)]);
            pen.path(arc(0.5, 0.45, 0.36, 235.0, 305.0, 8), false);
        }
        Kind::Motor => {
            pen.line(&[(0.05, 0.5), (0.28, 0.5)]);
            pen.circle(0.5, 0.5, 0.22);
            pen.line(&[(0.72, 0.5), (0.95, 0.5)]);
            pen.text(0.5, 0.5, "M", 0.26, pen.st.color);
        }
        Kind::Servo => {
            pen.rect(0.2, 0.35, 0.8, 0.8);
            pen.circle(0.62, 0.5, 0.08);
            pen.line(&[(0.62, 0.5), (0.4, 0.15)]);
            pen.line(&[(0.05, 0.5), (0.2, 0.5)]);
            pen.line(&[(0.05, 0.65), (0.2, 0.65)]);
        }
        Kind::NpnE => {
            pen.circle(0.55, 0.5, 0.3);
            pen.line(&[(0.1, 0.5), (0.42, 0.5)]);
            pen.line(&[(0.42, 0.32), (0.42, 0.68)]);
            pen.line(&[(0.42, 0.42), (0.66, 0.26), (0.66, 0.05)]);
            pen.line(&[(0.42, 0.58), (0.66, 0.74), (0.66, 0.95)]);
            pen.poly(&[(0.66, 0.74), (0.56, 0.74), (0.62, 0.66)]);
        }
        Kind::Keypad => {
            pen.rect(0.18, 0.06, 0.82, 0.74);
            for r in 0..4 {
                for c in 0..4 {
                    let (x, y) = (0.25 + c as f32 * 0.145, 0.12 + r as f32 * 0.15);
                    pen.rect(x, y, x + 0.1, y + 0.1);
                }
            }
            pen.line(&[(0.4, 0.74), (0.4, 0.94)]);
            pen.line(&[(0.6, 0.74), (0.6, 0.94)]);
        }
        Kind::LcdPar | Kind::LcdI2c => {
            pen.rect(0.06, 0.2, 0.94, 0.8);
            pen.rect(0.16, 0.34, 0.84, 0.66);
            for i in 0..6 {
                let x = 0.22 + i as f32 * 0.1;
                pen.rect(x, 0.4, x + 0.06, 0.48);
                pen.rect(x, 0.52, x + 0.06, 0.6);
            }
        }
        Kind::Oled => {
            pen.rect(0.12, 0.12, 0.88, 0.88);
            pen.rect(0.2, 0.3, 0.8, 0.78);
            pen.path((0..=12).map(|i| {
                let x = 0.26 + i as f32 * 0.04;
                (x, 0.56 - 0.12 * ((i as f32) * 0.9).sin())
            }).collect(), false);
            for i in 0..4 {
                pen.dot(0.38 + i as f32 * 0.08, 0.2, 0.02);
            }
        }
        Kind::Arduino => {
            // board, top header, chip and USB
            pen.rect(0.08, 0.22, 0.92, 0.8);
            pen.rect(0.0, 0.32, 0.16, 0.48);
            for i in 0..8 {
                let x = 0.3 + i as f32 * 0.08;
                pen.line(&[(x, 0.28), (x, 0.32)]);
            }
            pen.rect(0.42, 0.5, 0.78, 0.66);
            for i in 0..4 {
                let x = 0.46 + i as f32 * 0.09;
                pen.line(&[(x, 0.47), (x, 0.5)]);
                pen.line(&[(x, 0.66), (x, 0.69)]);
            }
        }
        Kind::Relay => {
            pen.rect(0.12, 0.3, 0.36, 0.7);
            pen.line(&[(0.12, 0.7), (0.36, 0.3)]);
            pen.line(&[(0.72, 0.16), (0.72, 0.3)]);
            pen.line(&[(0.72, 0.3), (0.58, 0.66)]);
            pen.line(&[(0.72, 0.72), (0.72, 0.86)]);
            pen.circle(0.72, 0.72, 0.02);
            pen.dashed((0.36, 0.5), (0.64, 0.5), 4);
        }
        Kind::Voltmeter | Kind::Ammeter => {
            pen.line(&[(0.06, 0.5), (0.2, 0.5)]);
            pen.line(&[(0.8, 0.5), (0.94, 0.5)]);
            pen.circle(0.5, 0.5, 0.3);
            if kind == Kind::Voltmeter {
                pen.line(&[(0.4, 0.38), (0.5, 0.62), (0.6, 0.38)]);
            } else {
                pen.line(&[(0.4, 0.62), (0.5, 0.38), (0.6, 0.62)]);
                pen.line(&[(0.44, 0.54), (0.56, 0.54)]);
            }
        }
        Kind::Probe => {
            pen.circle(0.3, 0.5, 0.18);
            pen.line(&[(0.23, 0.43), (0.3, 0.58), (0.37, 0.43)]);
            pen.line(&[(0.48, 0.5), (0.6, 0.5)]);
            pen.poly(&[(0.62, 0.5), (0.56, 0.46), (0.56, 0.54)]);
            pen.line(&[(0.64, 0.62), (0.74, 0.62), (0.74, 0.38), (0.9, 0.38)]);
        }
        Kind::ESwitchLogic => {
            pen.line(&[(0.08, 0.68), (0.28, 0.68)]);
            pen.line(&[(0.3, 0.68), (0.68, 0.46)]);
            pen.circle(0.7, 0.68, 0.025);
            pen.line(&[(0.72, 0.68), (0.92, 0.68)]);
            pen.dashed((0.5, 0.14), (0.5, 0.54), 4);
            pen.poly(&[(0.42, 0.14), (0.58, 0.14), (0.5, 0.26)]);
        }
        Kind::Power => {
            pen.rect(0.22, 0.28, 0.78, 0.72);
            pen.line(&[(0.78, 0.42), (0.85, 0.42), (0.85, 0.58), (0.78, 0.58)]);
            pen.line(&[(0.38, 0.5), (0.58, 0.5)]);
            pen.line(&[(0.48, 0.4), (0.48, 0.6)]);
        }
        Kind::Switch => {
            let mut v = arc(0.36, 0.5, 0.16, 90.0, 270.0, 10);
            v.extend(arc(0.64, 0.5, 0.16, -90.0, 90.0, 10));
            pen.path(v, true);
            pen.circle(0.36, 0.5, 0.09);
        }
        Kind::Button => {
            pen.circle(0.5, 0.5, 0.32);
            pen.circle(0.5, 0.5, 0.2);
        }
        Kind::Lamp => {
            let mut v = arc(0.5, 0.42, 0.24, 140.0, 400.0, 20);
            v.push((0.6, 0.72));
            v.push((0.4, 0.72));
            pen.path(v, true);
            pen.line(&[(0.42, 0.79), (0.58, 0.79)]);
            pen.line(&[(0.45, 0.86), (0.55, 0.86)]);
        }
        Kind::Clock => {
            pen.line(&[(0.12, 0.66), (0.3, 0.66), (0.3, 0.34), (0.5, 0.34), (0.5, 0.66), (0.7, 0.66), (0.7, 0.34), (0.88, 0.34)]);
        }
        Kind::Npn => transistor(pen, true),
        Kind::Pnp => transistor(pen, false),
        Kind::Buf | Kind::Not => {
            let tip = if kind == Kind::Not { 0.72 } else { 0.8 };
            pen.poly(&[(0.22, 0.2), (tip, 0.5), (0.22, 0.8)]);
            if kind == Kind::Not {
                bubble(pen, tip);
            }
        }
        Kind::And | Kind::Nand | Kind::And3 => {
            let tip = if kind == Kind::Nand { 0.74 } else { 0.82 };
            and_shape(pen, tip);
            if kind == Kind::Nand {
                bubble(pen, tip);
            }
            if kind == Kind::And3 {
                for y in [0.32, 0.5, 0.68] {
                    pen.line(&[(0.06, y), (0.18, y)]);
                }
            }
        }
        Kind::Or | Kind::Nor | Kind::Xor | Kind::Xnor | Kind::Or3 => {
            let neg = matches!(kind, Kind::Nor | Kind::Xnor);
            let tip = if neg { 0.76 } else { 0.86 };
            or_shape(pen, tip);
            if neg {
                bubble(pen, tip);
            }
            if matches!(kind, Kind::Xor | Kind::Xnor) {
                xor_back(pen);
            }
            if kind == Kind::Or3 {
                for y in [0.32, 0.5, 0.68] {
                    pen.line(&[(0.04, y), (0.22, y)]);
                }
            }
        }
        Kind::Delay => {
            pen.poly(&[(0.3, 0.18), (0.7, 0.18), (0.3, 0.82), (0.7, 0.82)]);
            pen.line(&[(0.25, 0.18), (0.75, 0.18)]);
            pen.line(&[(0.25, 0.82), (0.75, 0.82)]);
        }
        Kind::SrLatch => {
            pen.rect(0.22, 0.14, 0.62, 0.38);
            pen.rect(0.38, 0.62, 0.78, 0.86);
            pen.line(&[(0.62, 0.26), (0.82, 0.26), (0.82, 0.5), (0.18, 0.5), (0.18, 0.74), (0.38, 0.74)]);
        }
        Kind::DFlip => {
            ff_box(pen);
            pen.line(&[(0.12, 0.32), (0.4, 0.32)]);
            pen.poly(&[(0.4, 0.32), (0.33, 0.27), (0.33, 0.37)]);
        }
        Kind::JkFlip => {
            ff_box(pen);
            pen.line(&[(0.12, 0.28), (0.36, 0.28)]);
            pen.line(&[(0.12, 0.44), (0.36, 0.44)]);
        }
        Kind::TFlip => {
            ff_box(pen);
            pen.path(arc(0.52, 0.42, 0.13, -60.0, 230.0, 16), false);
            pen.poly(&[(0.585, 0.31), (0.66, 0.26), (0.66, 0.36)]);
        }
        Kind::Reg4 => {
            for i in 0..4 {
                let x = 0.12 + i as f32 * 0.19;
                pen.rect(x, 0.4, x + 0.15, 0.6);
            }
        }
        Kind::Reg8 => {
            for r in 0..2 {
                for i in 0..4 {
                    let x = 0.12 + i as f32 * 0.19;
                    let y = 0.28 + r as f32 * 0.25;
                    pen.rect(x, y, x + 0.15, y + 0.19);
                }
            }
        }
        Kind::Counter4 => {
            for k in 0..3 {
                let y = 0.2 + k as f32 * 0.21;
                pen.rect(0.2, y, 0.48, y + 0.17);
            }
            pen.line(&[(0.68, 0.78), (0.68, 0.24)]);
            pen.line(&[(0.56, 0.36), (0.68, 0.24), (0.8, 0.36)]);
        }
        Kind::Shift4 => {
            for i in 0..4 {
                let x = 0.12 + i as f32 * 0.19;
                pen.rect(x, 0.28, x + 0.15, 0.48);
            }
            pen.line(&[(0.2, 0.68), (0.78, 0.68)]);
            pen.line(&[(0.68, 0.6), (0.78, 0.68), (0.68, 0.76)]);
        }
        Kind::Ram => {
            chip(pen);
            pen.line(&[(0.38, 0.76), (0.62, 0.76)]);
        }
        Kind::Rom => {
            chip(pen);
            pen.rect(0.42, 0.7, 0.58, 0.8);
            pen.path(arc(0.5, 0.7, 0.055, 180.0, 360.0, 8), false);
        }
        Kind::HalfAdd | Kind::FullAdd => {
            pen.circle(0.5, 0.5, 0.3);
            pen.line(&[(0.36, 0.5), (0.64, 0.5)]);
            pen.line(&[(0.5, 0.36), (0.5, 0.64)]);
            if kind == Kind::FullAdd {
                pen.path(arc(0.78, 0.22, 0.1, 90.0, 300.0, 10), false);
            }
        }
        Kind::Adder4 => {
            pen.rect(0.18, 0.22, 0.82, 0.78);
            pen.line(&[(0.36, 0.5), (0.64, 0.5)]);
            pen.line(&[(0.5, 0.36), (0.5, 0.64)]);
        }
        Kind::Cmp4 => {
            pen.line(&[(0.14, 0.42), (0.42, 0.42)]);
            pen.line(&[(0.14, 0.58), (0.42, 0.58)]);
            pen.line(&[(0.56, 0.34), (0.84, 0.5), (0.56, 0.66)]);
        }
        Kind::Alu4 => {
            pen.poly(&[(0.2, 0.12), (0.8, 0.34), (0.8, 0.66), (0.2, 0.88), (0.2, 0.6), (0.32, 0.5), (0.2, 0.4)]);
        }
        Kind::Mux2 => pen.poly(&[(0.3, 0.14), (0.7, 0.3), (0.7, 0.7), (0.3, 0.86)]),
        Kind::Mux4 => {
            pen.poly(&[(0.3, 0.08), (0.7, 0.28), (0.7, 0.72), (0.3, 0.92)]);
            for y in [0.27, 0.42, 0.58, 0.73] {
                pen.line(&[(0.14, y), (0.3, y)]);
            }
        }
        Kind::Demux4 => {
            pen.poly(&[(0.3, 0.28), (0.7, 0.08), (0.7, 0.92), (0.3, 0.72)]);
            for y in [0.27, 0.42, 0.58, 0.73] {
                pen.line(&[(0.7, y), (0.86, y)]);
            }
        }
        Kind::Dec2 | Kind::Dec3 => {
            pen.rect(0.2, 0.12, 0.62, 0.88);
            let n = if kind == Kind::Dec2 { 4 } else { 8 };
            for k in 0..n {
                let y = 0.12 + (k as f32 + 1.0) * 0.76 / (n as f32 + 1.0);
                pen.line(&[(0.62, y), (0.82, y)]);
                if k == 1 {
                    pen.dot(0.84, y, 0.035);
                }
            }
        }
        Kind::Enc4 => {
            pen.poly(&[(0.16, 0.18), (0.84, 0.18), (0.58, 0.54), (0.58, 0.84), (0.42, 0.84), (0.42, 0.54)]);
        }
        Kind::HexIn => {
            seg7(pen, 0.26, 0.24, 0.56, 0.8);
            pen.line(&[(0.66, 0.46), (0.75, 0.34), (0.84, 0.46)]);
        }
        Kind::Random => {
            pen.rect(0.2, 0.2, 0.8, 0.8);
            for (x, y) in [(0.35, 0.35), (0.65, 0.35), (0.5, 0.5), (0.35, 0.65), (0.65, 0.65)] {
                pen.dot(x, y, 0.05);
            }
        }
        Kind::PinIn => pen.poly(&[(0.14, 0.3), (0.62, 0.3), (0.86, 0.5), (0.62, 0.7), (0.14, 0.7)]),
        Kind::PinOut => pen.poly(&[(0.86, 0.3), (0.38, 0.3), (0.14, 0.5), (0.38, 0.7), (0.86, 0.7)]),
        Kind::Hex | Kind::SevenSeg => seg7(pen, 0.32, 0.18, 0.68, 0.82),
        Kind::NumDisp => {
            for i in 0..3 {
                let x = 0.1 + i as f32 * 0.29;
                seg7(pen, x, 0.3, x + 0.2, 0.7);
            }
        }
        Kind::Z80 | Kind::Eprom | Kind::Sram | Kind::Vdp | Kind::Vram | Kind::Psg | Kind::Hc00 | Kind::Hc04 | Kind::Hc08
        | Kind::Hc11 | Kind::Hc32 | Kind::Hc138 | Kind::Hc541 => {
            // DIP package with a notch
            pen.rect(0.28, 0.1, 0.72, 0.9);
            pen.path(arc(0.5, 0.1, 0.07, 0.0, 180.0, 8), false);
            for k in 0..5 {
                let y = 0.2 + k as f32 * 0.15;
                pen.line(&[(0.14, y), (0.28, y)]);
                pen.line(&[(0.72, y), (0.86, y)]);
            }
        }
        Kind::Osc => {
            pen.rect(0.18, 0.28, 0.82, 0.72);
            pen.line(&[(0.3, 0.6), (0.3, 0.4), (0.42, 0.4), (0.42, 0.6), (0.54, 0.6), (0.54, 0.4), (0.66, 0.4), (0.66, 0.6), (0.72, 0.6)]);
        }
        Kind::Ground => {
            pen.line(&[(0.5, 0.15), (0.5, 0.5)]);
            pen.line(&[(0.22, 0.5), (0.78, 0.5)]);
            pen.line(&[(0.32, 0.64), (0.68, 0.64)]);
            pen.line(&[(0.42, 0.78), (0.58, 0.78)]);
        }
        Kind::Gamepad => {
            let mut v = vec![(0.2, 0.32), (0.8, 0.32)];
            v.extend(arc(0.78, 0.52, 0.2, -90.0, 90.0, 10));
            v.extend([(0.64, 0.68), (0.36, 0.68)]);
            v.extend(arc(0.22, 0.52, 0.2, 90.0, 270.0, 10));
            pen.path(v, true);
            pen.line(&[(0.22, 0.5), (0.38, 0.5)]);
            pen.line(&[(0.3, 0.42), (0.3, 0.58)]);
            pen.dot(0.66, 0.46, 0.035);
            pen.dot(0.74, 0.55, 0.035);
        }
        Kind::Tv => {
            pen.rect(0.12, 0.2, 0.88, 0.74);
            pen.rect(0.2, 0.27, 0.8, 0.67);
            pen.line(&[(0.36, 0.86), (0.64, 0.86)]);
            pen.line(&[(0.5, 0.74), (0.5, 0.86)]);
        }
        Kind::Speaker => {
            pen.poly(&[(0.16, 0.38), (0.34, 0.38), (0.56, 0.18), (0.56, 0.82), (0.34, 0.62), (0.16, 0.62)]);
            pen.path(arc(0.56, 0.5, 0.16, -45.0, 45.0, 8), false);
            pen.path(arc(0.56, 0.5, 0.28, -45.0, 45.0, 8), false);
        }
        Kind::Custom => {
            let mut v = vec![(0.22, 0.3), (0.42, 0.3)];
            v.extend(arc(0.5, 0.3, 0.08, 180.0, 360.0, 10));
            v.extend([(0.58, 0.3), (0.74, 0.3), (0.74, 0.44)]);
            v.extend(arc(0.74, 0.52, 0.08, -90.0, 90.0, 10));
            v.extend([(0.74, 0.6), (0.74, 0.78), (0.22, 0.78)]);
            pen.path(v, true);
        }
    }
}

/// Category colour used in the palette.
pub fn accent(kind: Kind) -> Color32 {
    use crate::model::Cat;
    match kind {
        Kind::Power => Color32::from_rgb(255, 90, 70),
        Kind::Lamp => Color32::from_rgb(255, 214, 90),
        Kind::Switch | Kind::Button | Kind::HexIn | Kind::PinIn => Color32::from_rgb(90, 220, 130),
        Kind::PinOut => Color32::from_rgb(190, 140, 255),
        Kind::Hex | Kind::NumDisp | Kind::SevenSeg => Color32::from_rgb(255, 96, 70),
        Kind::Battery => Color32::from_rgb(255, 110, 90),
        Kind::Arduino => Color32::from_rgb(70, 200, 210),
        Kind::Breadboard => Color32::from_rgb(235, 228, 205),
        Kind::LcdPar | Kind::LcdI2c => Color32::from_rgb(150, 210, 60),
        Kind::Oled => Color32::from_rgb(110, 200, 255),
        Kind::Keypad => Color32::from_rgb(120, 160, 255),
        Kind::Pot | Kind::Ldr | Kind::NpnE => Color32::from_rgb(240, 180, 100),
        Kind::RgbLed => Color32::from_rgb(200, 140, 255),
        Kind::SevenSegE => Color32::from_rgb(255, 96, 70),
        Kind::Buzzer | Kind::Motor | Kind::Servo => Color32::from_rgb(120, 220, 200),
        Kind::Bulb | Kind::Led => Color32::from_rgb(255, 214, 90),
        Kind::ESwitch | Kind::EButton => Color32::from_rgb(90, 220, 130),
        Kind::Voltmeter | Kind::Ammeter | Kind::Probe => Color32::from_rgb(110, 205, 255),
        Kind::Resistor | Kind::Diode | Kind::Relay | Kind::ESwitchLogic => Color32::from_rgb(240, 180, 100),
        k => match k.info().cat {
            Cat::Transistor => Color32::from_rgb(230, 180, 110),
            Cat::Gate => Color32::from_rgb(220, 224, 236),
            Cat::Memory => Color32::from_rgb(130, 200, 255),
            Cat::Arith => Color32::from_rgb(255, 150, 150),
            Cat::Route => Color32::from_rgb(120, 230, 210),
            Cat::Custom => Color32::from_rgb(170, 170, 255),
            Cat::Retro => Color32::from_rgb(255, 170, 90),
            _ => Color32::from_rgb(200, 205, 220),
        },
    }
}
