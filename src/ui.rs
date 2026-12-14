//! Visual editor (egui).

use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, Align2, Color32, FontId, Key, PointerButton, Pos2, Rect, RichText, Sense, Shape, Stroke,
    Vec2,
};

use crate::engine::Core;
use crate::i18n::t;
use crate::icons;
use crate::router::{self, Routed};
use crate::model::*;

mod gallery;
mod theme;
mod toolbar;
mod palette;
mod code;
mod canvas_tools;
mod connect;
mod retro_ui;
use theme::{bg, cur_col, ewire_idle, grid, sel, sym_col};

const WIRE_ON: Color32 = Color32::from_rgb(255, 72, 48);
const WIRE_OFF: Color32 = Color32::from_rgb(92, 40, 40);
const PIN_OFF: Color32 = Color32::from_rgb(120, 70, 70);
const BORDER: Color32 = Color32::from_rgb(110, 116, 132);
const TEXT: Color32 = Color32::from_rgb(232, 232, 238);

#[derive(Clone, PartialEq)]
enum Tool {
    Select,
    Place(Kind, String),
    /// Place a block from the library (block name).
    Block(String),
}

enum Drag {
    None,
    Move { origin: Pos2, orig: Vec<(u32, i32, i32)>, moved: bool },
    Wire { from: PinRef, from_pos: Pos2, from_dir: Vec2 },
    Box { origin: Pos2 },
    Pan,
}

#[derive(Clone, Copy, PartialEq)]
enum Pending {
    Save,
    SaveAs,
    Open,
}

struct View {
    origin: Pos2,
    zoom: f32,
}

impl View {
    fn s(&self, g: Pos2) -> Pos2 {
        self.origin + g.to_vec2() * self.zoom
    }
    fn g(&self, s: Pos2) -> Pos2 {
        ((s - self.origin) / self.zoom).to_pos2()
    }
}

pub struct App {
    core: Arc<Mutex<Core>>,
    offset: Vec2,
    zoom: f32,
    tool: Tool,
    drag: Drag,
    selected: Vec<u32>,
    selected_wire: Option<u32>,
    pressed_button: Option<u32>,
    new_def: Option<(String, String)>,
    status: String,
    pending: Option<Pending>,
    show_help: bool,
    /// Result of the circuit check (Some while the window is open).
    check: Option<Vec<crate::check::Issue>>,
    check_rerun: bool,
    place_rot: u8,
    routed: Routed,
    route_sig: u64,
    asm_msg: Option<(bool, String)>,
    /// Arduino program being compiled in the background: (component, code, is asm, result channel)
    ard_job: Option<(u32, String, bool, std::sync::mpsc::Receiver<Result<crate::arduino::Built, String>>)>,
    ard_msg: Option<(bool, String)>,
    serial_in: String,
    knob_acc: f32,
    /// Keypad key held down with the mouse: (component, key).
    mouse_key: Option<(u32, usize)>,
    /// Keys that arrive from the keyboard as characters, like '*' and '#': (character, release time).
    char_hold: Vec<(char, f64)>,
    /// A keyboard key is being assigned to a button.
    capture_key: Option<u32>,
    /// Keyboard/mouse state in the previous frame (written to the circuit only on change, so presses made via MCP are not overwritten).
    prev_input: std::collections::HashMap<u32, u32>,
    pub audio: crate::audio::Audio,
    /// Whether the project gallery is open (open at startup).
    gallery: bool,
    gal: gallery::GalState,
    pal: palette::PalState,
    cv: canvas_tools::CanvasState,
    connect: connect::ConnectState,
    /// Text to put on the system clipboard this frame.
    clip_text: Option<String>,
    canvas_rect: Rect,
    /// Theme to apply on the first frame (None = already applied)
    theme_light: Option<bool>,
    /// Full-screen play on a TV.
    play: retro_ui::PlayState,
}

/// The keypad key under a point (grid coordinates relative to the component).
pub fn keypad_key_at(lx: f32, ly: f32) -> Option<usize> {
    let (c, r) = (((lx - KP_X0) / KP_PX).floor(), ((ly - KP_Y0) / KP_PY).floor());
    if !(0.0..4.0).contains(&c) || !(0.0..4.0).contains(&r) {
        return None;
    }
    let (in_x, in_y) = (lx - KP_X0 - c * KP_PX, ly - KP_Y0 - r * KP_PY);
    (in_x < KP_KW && in_y < KP_KH).then_some(r as usize * 4 + c as usize)
}
const KP_X0: f32 = 0.42;
const KP_Y0: f32 = 0.55;
const KP_PX: f32 = 1.56;
const KP_PY: f32 = 1.98;
const KP_KW: f32 = 1.3;
const KP_KH: f32 = 1.62;

/// The PC keyboard key that matches a keypad key.
fn keypad_pc_key(ch: char) -> Option<Key> {
    Some(match ch {
        '0' => Key::Num0,
        '1' => Key::Num1,
        '2' => Key::Num2,
        '3' => Key::Num3,
        '4' => Key::Num4,
        '5' => Key::Num5,
        '6' => Key::Num6,
        '7' => Key::Num7,
        '8' => Key::Num8,
        '9' => Key::Num9,
        'A' => Key::A,
        'B' => Key::B,
        'C' => Key::C,
        'D' => Key::D,
        _ => return None,
    })
}

/// Short display form of a keyboard key.
pub fn key_label(name: &str) -> String {
    match name {
        "ArrowUp" => "↑".into(),
        "ArrowDown" => "↓".into(),
        "ArrowLeft" => "←".into(),
        "ArrowRight" => "→".into(),
        "Space" => t("Space").into(),
        "Enter" => "Enter".into(),
        n => n.to_string(),
    }
}

impl App {
    pub fn new(core: Arc<Mutex<Core>>) -> Self {
        let light = theme::load_light();
        let core_version = core.lock().unwrap().version;
        Self {
            core,
            offset: Vec2::new(40.0, 40.0),
            zoom: 26.0,
            tool: Tool::Select,
            drag: Drag::None,
            selected: Vec::new(),
            selected_wire: None,
            pressed_button: None,
            mouse_key: None,
            char_hold: Vec::new(),
            capture_key: None,
            prev_input: Default::default(),
            audio: crate::audio::Audio::start(),
            gallery: true,
            pal: palette::PalState::load(),
            cv: canvas_tools::CanvasState::load(),
            connect: Default::default(),
            clip_text: None,
            canvas_rect: Rect::NOTHING,
            theme_light: Some(light),
            play: Default::default(),
            gal: gallery::GalState::with_version(core_version),
            new_def: None,
            status: t("Welcome! Pick a part on the left, then click on the canvas to place it. Drag from pin to pin to draw a wire.").into(),
            pending: None,
            show_help: false,
            check: None,
            check_rerun: false,
            place_rot: 0,
            routed: Routed::default(),
            route_sig: 0,
            asm_msg: None,
            ard_job: None,
            ard_msg: None,
            serial_in: String::new(),
            knob_acc: 0.0,
        }
    }
}

// ---------------- helpers ----------------

/// Position of a pin and the direction it faces.
fn pin_geo(core: &Core, r: &PinRef) -> Option<(Pos2, Vec2)> {
    let c = core.circuit().comp(r.comp)?;
    let lay = core.layout_of(c);
    let p = lay.pin(&r.pin)?;
    let (dx, dy) = pin_dir(&lay, p);
    Some((Pos2::new(c.x as f32 + p.dx, c.y as f32 + p.dy), Vec2::new(dx, dy)))
}

fn wire_pts(core: &Core, w: &Wire) -> Option<Vec<Pos2>> {
    let (a, da) = pin_geo(core, &w.a)?;
    let (b, db) = pin_geo(core, &w.b)?;
    Some(route(a, da, b, db))
}

fn pin_at(core: &Core, g: Pos2, radius: f32) -> Option<(PinRef, Pos2)> {
    let mut best = None;
    let mut bd = radius;
    for c in &core.circuit().components {
        let lay = core.layout_of(c);
        for p in &lay.pins {
            let pp = Pos2::new(c.x as f32 + p.dx, c.y as f32 + p.dy);
            let d = pp.distance(g);
            if d < bd {
                bd = d;
                best = Some((PinRef::new(c.id, p.name.clone()), pp));
            }
        }
    }
    best
}

fn comp_rect(core: &Core, c: &Component) -> Rect {
    let lay = core.layout_of(c);
    Rect::from_min_size(Pos2::new(c.x as f32, c.y as f32), Vec2::new(lay.w, lay.h))
}

fn comp_at(core: &Core, g: Pos2) -> Option<u32> {
    let comps = &core.circuit().components;
    comps
        .iter()
        .rev()
        .find(|c| c.kind != Kind::Breadboard && comp_rect(core, c).contains(g))
        .or_else(|| comps.iter().rev().find(|c| comp_rect(core, c).contains(g)))
        .map(|c| c.id)
}

/// Positions of the legs and wire ends that sit in breadboard holes.
fn plugged_positions(core: &Core) -> std::collections::HashSet<(i32, i32)> {
    let circ = core.circuit();
    let mut set = std::collections::HashSet::new();
    for c in circ.components.iter().filter(|c| c.kind != Kind::Breadboard) {
        for p in core.layout_of(c).pins.iter().filter(|p| p.elec) {
            let (x, y) = (c.x as f32 + p.dx, c.y as f32 + p.dy);
            if x.fract() == 0.0 && y.fract() == 0.0 {
                set.insert((x as i32, y as i32));
            }
        }
    }
    for w in &circ.wires {
        for e in [&w.a, &w.b] {
            if let Some(c) = circ.comp(e.comp).filter(|c| c.kind == Kind::Breadboard) {
                if let Some(h) = crate::model::bb_holes().iter().find(|h| h.name == e.pin) {
                    set.insert((c.x + h.dx, c.y + h.dy));
                }
            }
        }
    }
    set
}

/// Breadboard: cream body, + / − rails, column numbers, holes.
/// A strip with something plugged in is highlighted green; the strip under the mouse is highlighted yellow.
fn draw_breadboard(
    painter: &egui::Painter,
    c: &Component,
    view: &View,
    selected: bool,
    ghost: bool,
    used: &std::collections::HashSet<(i32, i32)>,
    hover_hole: Option<&str>,
) {
    use crate::model::{bb_holes, BB_H, BB_W};
    let z = view.zoom;
    let a: u8 = if ghost { 110 } else { 255 };
    let (cx, cy) = (c.x as f32, c.y as f32);
    let p = |x: f32, y: f32| view.s(Pos2::new(cx + x, cy + y));
    let body = Rect::from_min_max(p(0.2, 0.15), p(BB_W - 0.2, BB_H - 0.15));
    painter.rect_filled(body.translate(Vec2::splat(z * 0.12)), z * 0.4, Color32::from_rgba_unmultiplied(0, 0, 0, a / 3));
    painter.rect_filled(body, z * 0.4, alpha(Color32::from_rgb(234, 230, 218), a));
    painter.rect_stroke(
        body,
        z * 0.4,
        Stroke::new(if selected { 2.5 } else { 1.0 }, alpha(if selected { sel() } else { Color32::from_rgb(160, 154, 138) }, a)),
    );
    // middle channel and rail dividers
    painter.rect_filled(Rect::from_min_max(p(0.7, 8.78), p(BB_W - 0.7, 9.22)), z * 0.1, alpha(Color32::from_rgb(200, 195, 180), a));
    for y in [3.0f32, 15.0] {
        painter.line_segment([p(0.6, y), p(BB_W - 0.6, y)], Stroke::new(1.0, alpha(Color32::from_rgb(215, 210, 196), a)));
    }
    let red = Color32::from_rgb(214, 60, 52);
    let blue = Color32::from_rgb(52, 100, 210);
    let rl = Stroke::new((z * 0.07).max(1.0), alpha(red, a));
    let bl = Stroke::new((z * 0.07).max(1.0), alpha(blue, a));
    for (y, s) in [(0.45f32, rl), (2.55, bl), (15.45, rl), (17.55, bl)] {
        painter.line_segment([p(0.9, y), p(BB_W - 0.9, y)], s);
    }
    let small = FontId::proportional((z * 0.36).max(6.0));
    let grey = alpha(Color32::from_rgb(130, 124, 110), a);
    for (y, t, col) in [(1.0f32, "+", red), (2.0, "−", blue), (16.0, "+", red), (17.0, "−", blue)] {
        for x in [0.45f32, BB_W - 0.45] {
            painter.text(p(x, y), Align2::CENTER_CENTER, t, FontId::proportional((z * 0.55).max(7.0)), alpha(col, a));
        }
    }
    if z > 9.0 {
        for (i, r) in "abcdefghij".chars().enumerate() {
            let y = if i < 5 { 4.0 + i as f32 } else { 5.0 + i as f32 };
            for x in [0.45f32, BB_W - 0.45] {
                painter.text(p(x, y), Align2::CENTER_CENTER, r.to_string(), small.clone(), grey);
            }
        }
        for col in 1..=crate::model::BB_COLS {
            if col == 1 || col % 5 == 0 {
                for y in [3.0f32, 15.0] {
                    painter.text(p(col as f32, y), Align2::CENTER_CENTER, col.to_string(), small.clone(), grey);
                }
            }
        }
    }
    // used strips and the strip under the mouse
    let hover_strip = hover_hole.and_then(|n| bb_holes().iter().find(|h| h.name == n)).map(|h| h.strip);
    let mut used_strips = [false; 64];
    for h in bb_holes() {
        if used.contains(&(c.x + h.dx, c.y + h.dy)) {
            used_strips[h.strip] = true;
        }
    }
    let strip_rect = |s: usize| -> Rect {
        match s {
            0..=3 => {
                let y = [1.0f32, 2.0, 16.0, 17.0][s];
                Rect::from_min_max(p(0.6, y - 0.3), p(crate::model::BB_COLS as f32 + 0.4, y + 0.3))
            }
            _ => {
                let (col, y0) = if s < 34 { ((s - 3) as f32, 4.0) } else { ((s - 33) as f32, 10.0) };
                Rect::from_min_max(p(col - 0.3, y0 - 0.35), p(col + 0.3, y0 + 4.35))
            }
        }
    };
    if !ghost {
        for (s, &u) in used_strips.iter().enumerate() {
            if u {
                painter.rect_filled(strip_rect(s), z * 0.15, Color32::from_rgba_unmultiplied(70, 190, 110, 70));
            }
        }
        if let Some(s) = hover_strip {
            painter.rect_filled(strip_rect(s), z * 0.15, Color32::from_rgba_unmultiplied(255, 200, 40, 120));
        }
    }
    let hs = (z * 0.34).max(2.0);
    for h in bb_holes() {
        let pp = p(h.dx as f32, h.dy as f32);
        let plugged = used.contains(&(c.x + h.dx, c.y + h.dy));
        let col = if plugged { Color32::from_rgb(40, 40, 36) } else { Color32::from_rgb(92, 88, 78) };
        painter.rect_filled(Rect::from_center_size(pp, Vec2::splat(hs)), z * 0.05, alpha(col, a));
    }
    if !c.label.is_empty() {
        painter.text(p(BB_W / 2.0, -0.2), Align2::CENTER_BOTTOM, &c.label, FontId::proportional((z * 0.45).max(7.0)), alpha(TEXT, a));
    }
}

/// Right-angled wire path based on the directions the pins face.
fn route(a: Pos2, da: Vec2, b: Pos2, db: Vec2) -> Vec<Pos2> {
    let st = 0.6;
    let a1 = a + da * st;
    let b1 = b + db * st;
    let mut pts = vec![a, a1];
    let ah = da.x != 0.0;
    let bh = db.x != 0.0;
    if ah && bh {
        if da.x == db.x {
            // both face the same way: draw a U around the outside
            let x = if da.x > 0.0 { a1.x.max(b1.x) } else { a1.x.min(b1.x) };
            pts.push(Pos2::new(x, a1.y));
            pts.push(Pos2::new(x, b1.y));
        } else if (b1.x - a1.x) * da.x >= 0.0 {
            let mx = (a1.x + b1.x) / 2.0;
            pts.push(Pos2::new(mx, a1.y));
            pts.push(Pos2::new(mx, b1.y));
        } else {
            let my = (a1.y + b1.y) / 2.0;
            pts.push(Pos2::new(a1.x, my));
            pts.push(Pos2::new(b1.x, my));
        }
    } else if !ah && !bh {
        if da.y == db.y {
            let y = if da.y > 0.0 { a1.y.max(b1.y) } else { a1.y.min(b1.y) };
            pts.push(Pos2::new(a1.x, y));
            pts.push(Pos2::new(b1.x, y));
        } else if (b1.y - a1.y) * da.y >= 0.0 {
            let my = (a1.y + b1.y) / 2.0;
            pts.push(Pos2::new(a1.x, my));
            pts.push(Pos2::new(b1.x, my));
        } else {
            let mx = (a1.x + b1.x) / 2.0;
            pts.push(Pos2::new(mx, a1.y));
            pts.push(Pos2::new(mx, b1.y));
        }
    } else if ah {
        // first go in its own direction; if the target is on the opposite side, go perpendicular first
        if (b1.x - a1.x) * da.x >= 0.0 {
            pts.push(Pos2::new(b1.x, a1.y));
        } else {
            pts.push(Pos2::new(a1.x, b1.y));
        }
    } else if (b1.y - a1.y) * da.y >= 0.0 {
        pts.push(Pos2::new(a1.x, b1.y));
    } else {
        pts.push(Pos2::new(b1.x, a1.y));
    }
    pts.push(b1);
    pts.push(b);
    pts.dedup_by(|p, q| p.distance(*q) < 1e-4);
    pts
}

/// The point on a polyline at distance `d` from the start.
fn point_along(pts: &[Pos2], mut d: f32) -> Option<Pos2> {
    for s in pts.windows(2) {
        let l = s[0].distance(s[1]);
        if d <= l {
            return Some(s[0] + (s[1] - s[0]) * (d / l.max(1e-6)));
        }
        d -= l;
    }
    None
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-6 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn wire_at(core: &Core, routed: &Routed, g: Pos2, tol: f32) -> Option<u32> {
    for w in core.circuit().wires.iter().rev() {
        let Some(pts) = routed.paths.get(&w.id).cloned().or_else(|| wire_pts(core, w)) else { continue };
        if pts.windows(2).any(|s| seg_dist(g, s[0], s[1]) < tol) {
            return Some(w.id);
        }
    }
    None
}

fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Icon color on the canvas: glowing red when the output is 1, light grey otherwise.
fn state_col(on: bool) -> Color32 {
    if on { Color32::from_rgb(255, 112, 84) } else { Color32::from_rgb(196, 201, 216) }
}

fn body_color(kind: Kind) -> Color32 {
    match kind {
        Kind::Power => Color32::from_rgb(150, 38, 38),
        Kind::Switch | Kind::Button | Kind::Clock => Color32::from_rgb(40, 62, 56),
        Kind::PinIn => Color32::from_rgb(36, 64, 110),
        Kind::PinOut => Color32::from_rgb(84, 48, 112),
        Kind::Hex | Kind::SevenSeg | Kind::NumDisp => Color32::from_rgb(20, 20, 22),
        Kind::HexIn => Color32::from_rgb(28, 44, 36),
        Kind::Custom => Color32::from_rgb(52, 56, 92),
        k => match k.info().cat {
            Cat::Transistor => Color32::from_rgb(70, 58, 40),
            Cat::Memory => Color32::from_rgb(36, 50, 80),
            Cat::Arith => Color32::from_rgb(78, 48, 50),
            Cat::Route => Color32::from_rgb(40, 68, 64),
            _ => Color32::from_rgb(50, 54, 64),
        },
    }
}

pub const SEG: [u8; 16] = [
    0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F, 0x77, 0x7C, 0x39, 0x5E, 0x79, 0x71,
];

/// Draws a 7-segment digit. mask: bit0=a ... bit6=g
fn draw_seg7(painter: &egui::Painter, inner: Rect, mask: u8, z: f32, a: u8, on_col: Color32) {
    let (l, rr, t, b) = (inner.left() + z * 0.25, inner.right() - z * 0.1, inner.top(), inner.bottom());
    let m = (t + b) / 2.0;
    let segs = [
        (l, t, rr, t),
        (rr, t, rr, m),
        (rr, m, rr, b),
        (l, b, rr, b),
        (l, m, l, b),
        (l, t, l, m),
        (l, m, rr, m),
    ];
    let off_col = Color32::from_rgb(on_col.r() / 5, on_col.g() / 5, on_col.b() / 5);
    for (i, (x1, y1, x2, y2)) in segs.iter().enumerate() {
        let on = (mask >> i) & 1 == 1;
        painter.line_segment(
            [Pos2::new(*x1, *y1), Pos2::new(*x2, *y2)],
            Stroke::new(z * 0.22, alpha(if on { on_col } else { off_col }, a)),
        );
    }
}


// ---------------- schematic symbols (parts without a box) ----------------


fn trim_num(x: f32, dec: usize) -> String {
    let s = format!("{:.*}", dec, x);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// Value with an SI prefix: 0.0193 A -> "19.3 mA"
pub fn fmt_si(v: f32, unit: &str) -> String {
    let a = v.abs();
    if a < 1e-7 {
        return format!("0 {unit}");
    }
    let (x, p) = if a >= 1e6 {
        (v / 1e6, "M")
    } else if a >= 1e3 {
        (v / 1e3, "k")
    } else if a >= 1.0 {
        (v, "")
    } else if a >= 1e-3 {
        (v * 1e3, "m")
    } else {
        (v * 1e6, "µ")
    };
    let dec = if x.abs() >= 100.0 { 0 } else if x.abs() >= 10.0 { 1 } else { 2 };
    format!("{} {p}{unit}", trim_num(x, dec))
}

fn led_rgb(c: u32) -> Color32 {
    match c % 4 {
        0 => Color32::from_rgb(255, 70, 55),
        1 => Color32::from_rgb(80, 235, 110),
        2 => Color32::from_rgb(90, 150, 255),
        _ => Color32::from_rgb(255, 220, 60),
    }
}

/// Where the symbol's input/output lead lines meet the body (fraction of the width).
fn gate_leads(k: Kind) -> (f32, f32) {
    match k {
        Kind::Buf => (0.22, 0.8),
        Kind::Not => (0.22, 0.84),
        Kind::And | Kind::And3 => (0.18, 0.82),
        Kind::Nand => (0.18, 0.86),
        Kind::Or | Kind::Or3 => (0.21, 0.86),
        Kind::Nor => (0.21, 0.88),
        Kind::Xor => (0.12, 0.86),
        _ => (0.12, 0.88),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_symbol(
    painter: &egui::Painter,
    core: &Core,
    c: &Component,
    lay: &Layout,
    view: &View,
    selected: bool,
    hovered: bool,
    ghost: bool,
) {
    let z = view.zoom;
    let a: u8 = if ghost { 120 } else { 255 };
    let rot = if c.kind.rotatable() { c.rot % 4 } else { 0 };
    let (w0, h0) = if rot % 2 == 1 { (lay.h, lay.w) } else { (lay.w, lay.h) };
    let (cx, cy) = (c.x as f32, c.y as f32);
    let to_screen = move |x: f32, y: f32| -> Pos2 {
        let (rx, ry) = match rot {
            1 => (h0 - y, x),
            2 => (w0 - x, h0 - y),
            3 => (y, w0 - x),
            _ => (x, y),
        };
        view.s(Pos2::new(cx + rx, cy + ry))
    };
    let r = Rect::from_min_size(view.s(Pos2::new(cx, cy)), Vec2::new(lay.w, lay.h) * z);
    if selected {
        painter.rect_filled(r.expand(z * 0.2), z * 0.3, Color32::from_rgba_unmultiplied(255, 210, 60, 18));
        painter.rect_stroke(r.expand(z * 0.2), z * 0.3, Stroke::new(1.2_f32, alpha(sel(), 200)));
    } else if hovered {
        painter.rect_filled(r.expand(z * 0.2), z * 0.3, Color32::from_rgba_unmultiplied(255, 255, 255, 12));
    }
    let val = |pin: &str| !ghost && core.pin_value(c.id, pin);
    let rd = if ghost { Default::default() } else { core.reading(c.id).unwrap_or_default() };
    let lw = (z * 0.08).max(1.3);
    let out_on = lay.pins.iter().find(|p| p.output && !p.elec).map(|p| val(&p.name)).unwrap_or(false);
    let live = rd.i.abs() > 2e-4;
    let col = if c.kind.is_electric() {
        alpha(if live { cur_col() } else { sym_col() }, a)
    } else {
        alpha(state_col(if matches!(c.kind, Kind::Lamp | Kind::PinOut) { val("A") } else { out_on }), a)
    };
    let st = Stroke::new(lw, col);
    let pen = icons::Pen::new(painter, to_screen, z, st);
    let thick = pen.with(Stroke::new(lw * 2.4, col));
    let txt_col = alpha(theme::label(), a);
    let meter_col = alpha(theme::meter(), a);
    // text aligned outward according to the rotation
    let side_text = |lx: f32, ly: f32, t: &str, tc: Color32, size: f32| {
        let p = to_screen(lx, ly);
        let d = p - r.center();
        let al = if d.x.abs() > d.y.abs() + 1.0 {
            if d.x > 0.0 { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER }
        } else if d.y < 0.0 {
            Align2::CENTER_BOTTOM
        } else {
            Align2::CENTER_TOP
        };
        painter.text(p, al, t, FontId::proportional((z * size).max(7.0)), tc);
    };
    let mut top = c.label.clone();
    let mut add_top = |s: String| {
        if top.is_empty() { top = s } else { top = format!("{top}  {s}") }
    };

    match c.kind {
        // ---------- electrical ----------
        Kind::Battery => {
            pen.line(&[(0.0, 1.0), (1.7, 1.0)]);
            pen.line(&[(1.7, 0.3), (1.7, 1.7)]);
            thick.line(&[(2.3, 0.62), (2.3, 1.38)]);
            pen.line(&[(2.3, 1.0), (4.0, 1.0)]);
            pen.text(1.2, 0.45, "+", 0.5, col);
            pen.text(2.8, 0.45, "−", 0.5, col);
            add_top(fmt_si(c.param(), "V"));
        }
        Kind::ESwitch | Kind::EButton | Kind::ESwitchLogic => {
            let y = if c.kind == Kind::ESwitchLogic { 2.0 } else { 1.0 };
            let closed = match c.kind {
                Kind::ESwitchLogic => val("G"),
                _ => c.on,
            };
            pen.line(&[(0.0, y), (1.18, y)]);
            pen.circle(1.25, y, 0.07);
            pen.circle(2.75, y, 0.07);
            pen.line(&[(2.82, y), (4.0, y)]);
            if c.kind == Kind::EButton && !c.data.is_empty() {
                // assigned keyboard key
                painter.text(
                    to_screen(3.3, y - 0.9),
                    Align2::LEFT_CENTER,
                    format!("⌨ {}", key_label(&c.data)),
                    FontId::proportional((z * 0.38).max(7.0)),
                    alpha(theme::ai(), a),
                );
            }
            if c.kind == Kind::EButton {
                let by = if closed { y - 0.12 } else { y - 0.5 };
                pen.line(&[(1.1, by), (2.9, by)]);
                pen.line(&[(2.0, by), (2.0, y - 0.9)]);
                pen.line(&[(1.7, y - 0.9), (2.3, y - 0.9)]);
            } else if closed {
                pen.line(&[(1.3, y), (2.72, y - 0.04)]);
            } else {
                pen.line(&[(1.3, y - 0.03), (2.6, y - 0.75)]);
            }
            if c.kind == Kind::ESwitchLogic {
                let gp = pen.with(Stroke::new(lw, alpha(state_col(val("G")), a)));
                gp.line(&[(2.0, 0.0), (2.0, 0.42)]);
                gp.poly(&[(1.78, 0.42), (2.22, 0.42), (2.0, 0.72)]);
                gp.dashed((2.0, 0.76), (2.0, if closed { 1.94 } else { 1.6 }), 4);
            }
        }
        Kind::Bulb => {
            let center = to_screen(2.0, 1.0);
            if rd.bright > 0.02 {
                let b = rd.bright;
                painter.circle_filled(center, z * (0.8 + 1.1 * b), Color32::from_rgba_unmultiplied(255, 214, 90, (30.0 * b) as u8));
                painter.circle_filled(center, z * (0.8 + 0.5 * b), Color32::from_rgba_unmultiplied(255, 214, 90, (60.0 * b) as u8));
                painter.circle_filled(center, z * 0.72, Color32::from_rgba_unmultiplied(255, 226, 120, (40.0 + 200.0 * b) as u8));
            }
            pen.line(&[(0.0, 1.0), (1.28, 1.0)]);
            pen.line(&[(2.72, 1.0), (4.0, 1.0)]);
            pen.circle(2.0, 1.0, 0.72);
            let d = 0.5;
            pen.line(&[(2.0 - d, 1.0 - d), (2.0 + d, 1.0 + d)]);
            pen.line(&[(2.0 - d, 1.0 + d), (2.0 + d, 1.0 - d)]);
        }
        Kind::Resistor => {
            pen.line(&[(0.0, 1.0), (0.9, 1.0)]);
            pen.zigzag(0.9, 3.1, 1.0, 0.38, 8);
            pen.line(&[(3.1, 1.0), (4.0, 1.0)]);
            add_top(fmt_si(c.param(), "Ω"));
        }
        Kind::Diode | Kind::Led => {
            if c.kind == Kind::Led {
                let lc = led_rgb(c.value);
                if rd.bright > 0.02 && !rd.burnt {
                    let b = rd.bright;
                    let g = to_screen(2.0, 1.0);
                    painter.circle_filled(g, z * (0.6 + 1.0 * b), Color32::from_rgba_unmultiplied(lc.r(), lc.g(), lc.b(), (35.0 * b) as u8));
                    pen.fill_poly(&[(1.5, 0.45), (1.5, 1.55), (2.5, 1.0)], alpha(lc, (90.0 + 160.0 * b) as u8));
                }
                for (x, y) in [(2.05, 0.42), (2.45, 0.55)] {
                    let ap = pen.with(Stroke::new(lw * 0.85, if rd.burnt { alpha(Color32::GRAY, a) } else { alpha(lc, a) }));
                    ap.line(&[(x, y), (x + 0.42, y - 0.42)]);
                    ap.poly(&[(x + 0.5, y - 0.5), (x + 0.24, y - 0.42), (x + 0.42, y - 0.24)]);
                }
            }
            pen.line(&[(0.0, 1.0), (1.5, 1.0)]);
            pen.poly(&[(1.5, 0.45), (1.5, 1.55), (2.5, 1.0)]);
            pen.line(&[(2.5, 0.45), (2.5, 1.55)]);
            pen.line(&[(2.5, 1.0), (4.0, 1.0)]);
            if rd.burnt {
                let bp = pen.with(Stroke::new(lw * 1.6, alpha(Color32::from_rgb(120, 110, 100), a)));
                bp.line(&[(1.4, 0.4), (2.6, 1.6)]);
                bp.line(&[(1.4, 1.6), (2.6, 0.4)]);
                side_text(2.0, 1.9, t("BURNT!"), alpha(Color32::from_rgb(255, 120, 80), a), 0.42);
            }
        }
        Kind::Voltmeter | Kind::Ammeter => {
            pen.line(&[(0.0, 1.0), (1.25, 1.0)]);
            pen.line(&[(2.75, 1.0), (4.0, 1.0)]);
            pen.circle(2.0, 1.0, 0.75);
            let letter = if c.kind == Kind::Voltmeter { "V" } else { "A" };
            pen.text(2.0, 1.0, letter, 0.85, col);
            pen.text(0.85, 0.5, "+", 0.45, col);
            if !ghost {
                let t = if c.kind == Kind::Voltmeter { fmt_si(rd.v, "V") } else { fmt_si(rd.i, "A") };
                side_text(2.0, 1.95, &t, meter_col, 0.48);
            }
        }
        Kind::Relay => {
            let coil = pen.with(Stroke::new(lw, alpha(if rd.i.abs() > 2e-4 { cur_col() } else { sym_col() }, a)));
            let cont = pen.with(Stroke::new(lw, alpha(if rd.i2.abs() > 2e-4 { cur_col() } else { sym_col() }, a)));
            coil.line(&[(0.0, 1.0), (1.2, 1.0), (1.2, 1.3)]);
            coil.line(&[(0.0, 3.0), (1.2, 3.0), (1.2, 2.7)]);
            coil.rect(0.75, 1.3, 1.65, 2.7);
            coil.line(&[(0.75, 2.7), (1.65, 1.3)]);
            cont.line(&[(4.0, 1.0), (3.1, 1.0), (3.1, 1.38)]);
            cont.circle(3.1, 1.45, 0.07);
            cont.line(&[(4.0, 3.0), (3.1, 3.0), (3.1, 2.62)]);
            cont.circle(3.1, 2.55, 0.07);
            if rd.on {
                cont.line(&[(3.1, 1.52), (3.06, 2.5)]);
            } else {
                cont.line(&[(3.08, 1.52), (2.5, 2.35)]);
            }
            pen.with(Stroke::new(lw * 0.8, alpha(sym_col(), a))).dashed((1.65, 2.0), (if rd.on { 3.04 } else { 2.75 }, 2.0), 5);
        }
        Kind::Pot => {
            pen.line(&[(0.0, 1.0), (0.7, 1.0)]);
            pen.zigzag(0.7, 3.3, 1.0, 0.35, 8);
            pen.line(&[(3.3, 1.0), (4.0, 1.0)]);
            let pos = c.value.min(100) as f32 / 100.0;
            let wx = 3.3 - 2.6 * pos;
            let wp = pen.with(Stroke::new(lw, alpha(Color32::from_rgb(255, 190, 90), a)));
            wp.line(&[(2.0, 3.0), (2.0, 2.3), (wx, 2.3), (wx, 1.6)]);
            wp.fill_poly(&[(wx, 1.42), (wx - 0.17, 1.72), (wx + 0.17, 1.72)], alpha(Color32::from_rgb(255, 190, 90), a));
            add_top(tf!("{r}  {p}%", r = fmt_si(c.param(), "Ω"), p = c.value.min(100)));
        }
        Kind::Ldr => {
            let light = c.value.min(100) as f32 / 100.0;
            pen.line(&[(0.0, 1.0), (0.9, 1.0)]);
            painter.rect_stroke(Rect::from_two_pos(to_screen(0.9, 0.7), to_screen(3.1, 1.3)), 0.0, st);
            pen.zigzag(1.1, 2.9, 1.0, 0.16, 8);
            pen.line(&[(3.1, 1.0), (4.0, 1.0)]);
            let lc = Color32::from_rgb(255, 220, 90);
            let ap = pen.with(Stroke::new(lw, alpha(lc, (60.0 + 195.0 * light) as u8 / if ghost { 2 } else { 1 })));
            for x in [1.3f32, 2.1] {
                ap.line(&[(x - 0.45, -0.1), (x, 0.5)]);
                ap.fill_poly(&[(x + 0.05, 0.62), (x - 0.22, 0.45), (x + 0.05, 0.33)], alpha(lc, (60.0 + 195.0 * light) as u8));
            }
            add_top(tf!("light {p}%", p = c.value.min(100)));
        }
        Kind::RgbLed => {
            let [r_, g_, b_] = rd.rgb;
            let m = r_.max(g_).max(b_);
            if m > 0.02 {
                let mix = Color32::from_rgb((r_ / m * 255.0) as u8, (g_ / m * 255.0) as u8, (b_ / m * 255.0) as u8);
                let gp = to_screen(1.9, 2.0);
                painter.circle_filled(gp, z * (1.0 + 1.2 * m), Color32::from_rgba_unmultiplied(mix.r(), mix.g(), mix.b(), (45.0 * m) as u8));
                painter.circle_filled(gp, z * 1.05, Color32::from_rgba_unmultiplied(mix.r(), mix.g(), mix.b(), (50.0 + 120.0 * m) as u8));
            }
            pen.circle(1.9, 2.0, 1.45);
            let chans = [Color32::from_rgb(255, 80, 70), Color32::from_rgb(80, 230, 110), Color32::from_rgb(90, 150, 255)];
            for (i, y) in [1.0f32, 2.0, 3.0].iter().enumerate() {
                let y = *y;
                let cp = pen.with(Stroke::new(lw, alpha(if rd.rgb[i] > 0.02 { chans[i] } else { sym_col() }, a)));
                cp.line(&[(0.0, y), (1.2, y)]);
                cp.poly(&[(1.2, y - 0.25), (1.2, y + 0.25), (1.65, y)]);
                cp.line(&[(1.65, y - 0.25), (1.65, y + 0.25)]);
                cp.line(&[(1.65, y), (2.7, y)]);
                pen.text(0.45, y - 0.28, ["R", "G", "B"][i], 0.3, alpha(chans[i], a));
            }
            pen.line(&[(2.7, 1.0), (2.7, 3.0)]);
            pen.line(&[(2.7, 2.0), (4.0, 2.0)]);
            pen.text(3.5, 1.7, "K", 0.3, col);
        }
        Kind::SevenSegE => {
            let body = Rect::from_two_pos(to_screen(1.0, 0.4), to_screen(4.6, 8.6));
            painter.rect_filled(body, z * 0.2, alpha(Color32::from_rgb(26, 26, 30), a));
            painter.rect_stroke(body, z * 0.2, st);
            let red = Color32::from_rgb(255, 60, 40);
            let inner = Rect::from_two_pos(to_screen(1.5, 1.2), to_screen(3.9, 7.6));
            draw_seg7(painter, inner, if ghost { 0x7F } else { rd.segs & 0x7F }, z, a, red);
            let dp = to_screen(4.15, 7.6);
            painter.circle_filled(dp, z * 0.2, alpha(if rd.segs & 0x80 != 0 { red } else { Color32::from_rgb(60, 30, 28) }, a));
            for (i, n) in ["a", "b", "c", "d", "e", "f", "g", "dp"].iter().enumerate() {
                let y = 1.0 + i as f32;
                let on = rd.segs & (1 << i) != 0;
                pen.with(Stroke::new(lw, alpha(if on { cur_col() } else { sym_col() }, a))).line(&[(0.0, y), (1.0, y)]);
                pen.text(0.5, y - 0.28, n, 0.28, txt_col);
            }
            pen.line(&[(4.6, 8.0), (5.0, 8.0)]);
            pen.text(4.75, 8.35, "COM", 0.24, txt_col);
        }
        Kind::Buzzer => {
            pen.line(&[(0.0, 1.0), (1.25, 1.0)]);
            pen.line(&[(2.75, 1.0), (4.0, 1.0)]);
            painter.circle_filled(to_screen(2.0, 1.0), z * 0.75, alpha(Color32::from_rgb(28, 28, 32), a));
            pen.circle(2.0, 1.0, 0.75);
            pen.circle(2.0, 1.0, 0.18);
            pen.text(0.75, 0.55, "+", 0.45, col);
            if rd.state > 0.0 && !ghost {
                let wc = Color32::from_rgb(120, 220, 200);
                for k in 0..3 {
                    let rr = 0.95 + 0.3 * k as f32;
                    let wp = pen.with(Stroke::new(lw, alpha(wc, (220 - 60 * k) as u8)));
                    wp.path(icons::arc(2.0, 1.0, rr, 235.0, 305.0, 8), false);
                }
                side_text(2.0, 1.95, &format!("{:.0} Hz", rd.state), alpha(wc, a), 0.42);
            }
        }
        Kind::Motor => {
            pen.line(&[(0.0, 1.0), (1.25, 1.0)]);
            pen.line(&[(2.75, 1.0), (4.0, 1.0)]);
            pen.circle(2.0, 1.0, 0.75);
            pen.text(2.0, 1.0, "M", 0.7, col);
            let ang = rd.state.to_radians();
            let mp = to_screen(2.0 + 0.58 * ang.cos(), 1.0 + 0.58 * ang.sin());
            painter.circle_filled(mp, z * 0.1, alpha(Color32::from_rgb(255, 190, 90), a));
            if rd.aux.abs() > 0.03 && !ghost {
                side_text(2.0, 1.95, &tf!("speed {p:.0}%{dir}", p = rd.aux.abs() * 100.0, dir = if rd.aux < 0.0 { " ↺" } else { "" }), meter_col, 0.42);
            }
        }
        Kind::Servo => {
            let wires = [Color32::from_rgb(255, 170, 60), Color32::from_rgb(230, 70, 60), Color32::from_rgb(140, 100, 70)];
            for (i, wc) in wires.iter().enumerate() {
                let y = 1.0 + i as f32;
                pen.with(Stroke::new(lw * 1.3, alpha(*wc, a))).line(&[(0.0, y), (0.8, y)]);
            }
            let body = Rect::from_two_pos(to_screen(0.8, 0.6), to_screen(4.6, 3.4));
            painter.rect_filled(body, z * 0.15, alpha(Color32::from_rgb(30, 60, 130), a));
            painter.rect_stroke(body, z * 0.15, st);
            pen.text(1.5, 1.0, "SIG", 0.26, txt_col);
            pen.text(1.5, 2.0, "V+", 0.26, txt_col);
            pen.text(1.5, 3.0, "GND", 0.26, txt_col);
            let th = (180.0 - rd.state).to_radians();
            let (hx, hy) = (3.4, 2.0);
            let tip = (hx + 1.5 * th.cos(), hy - 1.5 * th.sin());
            let horn = pen.with(Stroke::new(lw * 3.0, alpha(Color32::from_rgb(235, 235, 240), a)));
            horn.line(&[(hx, hy), tip]);
            painter.circle_filled(to_screen(hx, hy), z * 0.32, alpha(Color32::from_rgb(235, 235, 240), a));
            painter.circle_filled(to_screen(hx, hy), z * 0.1, alpha(Color32::from_rgb(60, 60, 70), a));
            if !ghost {
                side_text(2.7, 3.6, &format!("{:.0}°", rd.state), meter_col, 0.45);
            }
        }
        Kind::NpnE => {
            pen.circle(1.6, 2.0, 1.15);
            pen.line(&[(0.0, 2.0), (1.05, 2.0)]);
            thick.line(&[(1.05, 1.35), (1.05, 2.65)]);
            pen.line(&[(1.05, 1.7), (2.0, 1.1), (2.0, 0.0)]);
            pen.line(&[(1.05, 2.3), (2.0, 2.9), (2.0, 4.0)]);
            pen.fill_poly(&[(2.0, 2.9), (1.62, 2.88), (1.82, 2.57)], col);
            pen.text(0.45, 1.65, "B", 0.3, txt_col);
            pen.text(2.35, 0.35, "C", 0.3, txt_col);
            pen.text(2.35, 3.65, "E", 0.3, txt_col);
        }
        Kind::Keypad => {
            let fill = |x0: f32, y0: f32, x1: f32, y1: f32, col: Color32, rad: f32| {
                painter.rect_filled(Rect::from_two_pos(to_screen(x0, y0), to_screen(x1, y1)), z * rad, alpha(col, a));
            };
            // ribbon cable: 8 conductors
            fill(-0.3, 8.4, 7.3, 10.2, Color32::from_rgb(28, 30, 36), 0.1);
            for i in 0..8 {
                let x = i as f32;
                fill(x - 0.16, 8.6, x + 0.16, 10.9, Color32::from_rgb(150, 150, 158), 0.05);
            }
            // body
            fill(0.0, 0.0, 7.0, 8.7, Color32::from_rgb(18, 19, 24), 0.3);
            fill(0.12, 0.12, 6.88, 8.58, Color32::from_rgb(30, 32, 40), 0.25);
            let keys = if ghost { 0 } else { rd.state as u32 };
            for (i, ch) in crate::model::KEYPAD_KEYS.iter().enumerate() {
                let (r, cc) = ((i / 4) as f32, (i % 4) as f32);
                let (x0k, y0k) = (KP_X0 + cc * KP_PX, KP_Y0 + r * KP_PY);
                let base = match ch {
                    'A'..='D' => Color32::from_rgb(200, 56, 56),
                    '*' | '#' => Color32::from_rgb(90, 96, 110),
                    _ => Color32::from_rgb(40, 96, 200),
                };
                let down = keys & (1 << i) != 0;
                let (col, off) = if down { (Color32::from_rgb(base.r() / 2 + 110, base.g() / 2 + 110, base.b() / 2 + 110), 0.08) } else { (base, 0.0) };
                fill(x0k + 0.04, y0k + 0.1, x0k + KP_KW + 0.04, y0k + KP_KH + 0.1, Color32::from_rgb(8, 8, 10), 0.22);
                fill(x0k + off, y0k + off, x0k + KP_KW, y0k + KP_KH, col, 0.22);
                painter.text(
                    to_screen(x0k + KP_KW / 2.0 + off / 2.0, y0k + KP_KH / 2.0 + off / 2.0),
                    Align2::CENTER_CENTER,
                    ch.to_string(),
                    FontId::proportional((z * 0.85).max(7.0)),
                    alpha(Color32::from_rgb(245, 245, 250), a),
                );
            }
            if z > 12.0 {
                for (i, n) in ["R1", "R2", "R3", "R4", "C1", "C2", "C3", "C4"].iter().enumerate() {
                    painter.text(to_screen(i as f32, 9.55), Align2::CENTER_CENTER, *n, FontId::proportional((z * 0.26).max(5.0)), txt_col);
                }
            }
        }
        Kind::LcdPar | Kind::LcdI2c => {
            let fill = |x0: f32, y0: f32, x1: f32, y1: f32, col: Color32, rad: f32| {
                painter.rect_filled(Rect::from_two_pos(to_screen(x0, y0), to_screen(x1, y1)), z * rad, alpha(col, a));
            };
            let i2c = c.kind == Kind::LcdI2c;
            let x0 = if i2c { 1.4 } else { 0.2 };
            fill(x0, 0.5, 17.8, 7.8, Color32::from_rgb(22, 104, 58), 0.3);
            if i2c {
                // PCF8574 backpack board (sticks out on the left)
                fill(0.35, 1.3, 2.4, 6.2, Color32::from_rgb(25, 50, 120), 0.15);
                fill(0.15, 1.6, 0.6, 5.4, Color32::from_rgb(12, 12, 14), 0.08);
                painter.text(to_screen(1.55, 6.65), Align2::CENTER_CENTER, "I2C", FontId::proportional((z * 0.32).max(6.0)), txt_col);
                if z > 11.0 {
                    for (i, n) in ["GND", "VCC", "SDA", "SCL"].iter().enumerate() {
                        painter.text(to_screen(0.75, 2.0 + i as f32), Align2::LEFT_CENTER, *n, FontId::proportional((z * 0.27).max(6.0)), txt_col);
                    }
                }
            } else {
                fill(0.6, 0.25, 16.4, 0.75, Color32::from_rgb(12, 12, 14), 0.08);
                if z > 13.0 {
                    for (i, n) in crate::model::Kind::LcdPar.terminals().iter().enumerate() {
                        painter.text(to_screen(1.0 + i as f32, 1.1), Align2::CENTER_CENTER, *n, FontId::proportional((z * 0.24).max(5.0)), txt_col);
                    }
                }
            }
            fill(x0 + 0.8, 1.6, 17.0, 7.2, Color32::from_rgb(14, 14, 16), 0.15);
            let scr = if ghost { None } else { core.sim.screen(c.id) };
            let powered = !ghost && rd.v > 4.0;
            // backlight: A-K current on the parallel one, PCF8574 bit P3 on the I2C board
            let light = if ghost {
                0.0
            } else if i2c {
                if powered && scr.map(|s| s.pcf_backlight()).unwrap_or(false) { 1.0 } else { 0.0 }
            } else {
                rd.bright
            };
            // contrast: LCD drive voltage VDD - V0
            let (on_vis, ghost_vis) = if powered { crate::screen::lcd_visibility(crate::screen::lcd_vlcd(c, &rd)) } else { (0.0, 0.0) };
            let blue = c.value % 2 == 1;
            let mix = |x: Color32, y: Color32, t: f32| {
                let t = t.clamp(0.0, 1.0);
                let l = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
                Color32::from_rgb(l(x.r(), y.r()), l(x.g(), y.g()), l(x.b(), y.b()))
            };
            let (bg_dark, bg_lit, dot_on) = if blue {
                (Color32::from_rgb(16, 26, 62), Color32::from_rgb(36, 84, 225), mix(Color32::from_rgb(70, 90, 140), Color32::from_rgb(236, 244, 255), light))
            } else {
                (Color32::from_rgb(70, 84, 40), Color32::from_rgb(158, 204, 52), Color32::from_rgb(28, 46, 14))
            };
            let bg = mix(bg_dark, bg_lit, light);
            // empty cell: background, darkens when contrast is too high (the boxes show up)
            let cell_bg = mix(mix(bg, Color32::BLACK, 0.06), dot_on, ghost_vis);
            let (gx0, gx1, gy0, gy1) = (x0 + 1.3, 16.5, 2.2, 6.6);
            fill(gx0, gy0, gx1, gy1, bg, 0.1);
            if light > 0.05 {
                painter.rect_filled(
                    Rect::from_two_pos(to_screen(gx0, gy0), to_screen(gx1, gy1)).expand(z * 0.15),
                    z * 0.2,
                    Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), (40.0 * light) as u8),
                );
            }
            let pitch = (gx1 - gx0 - 0.3) / 16.0;
            let dp = pitch / 6.0;
            let chip = match scr {
                Some(crate::screen::Screen::Lcd { chip, .. }) if powered => Some(chip),
                _ => None,
            };
            let blink = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0) / 500) % 2 == 0;
            // at power-up (one-line mode, display off) the top row shows filled boxes
            let boxes = chip.is_some_and(|ch| !ch.two_line && !ch.display_on);
            let px_col = mix(cell_bg, dot_on, on_vis);
            for row in 0..2 {
                let cy0 = gy0 + 0.55 + row as f32 * (8.0 * dp + 0.45);
                for col in 0..16 {
                    let cx0 = gx0 + 0.2 + col as f32 * pitch;
                    let cell = Rect::from_two_pos(to_screen(cx0, cy0), to_screen(cx0 + 5.0 * dp, cy0 + 8.0 * dp));
                    painter.rect_filled(cell, 0.0, alpha(cell_bg, a));
                    let g = match chip {
                        Some(_) if boxes && row == 0 => [0x1F; 8],
                        Some(ch) if ch.display_on && (ch.two_line || row == 0) => {
                            let mut g = ch.glyph(ch.char_at(row, col));
                            let here = ch.cursor_cell() == Some((row, col));
                            if here && ch.cursor_on {
                                g[7] = 0x1F;
                            }
                            if here && ch.blink_on && blink {
                                g = [0x1F; 8];
                            }
                            g
                        }
                        _ => continue,
                    };
                    let col_now = if boxes { mix(cell_bg, dot_on, on_vis * 0.85) } else { px_col };
                    for (ry, bits) in g.iter().enumerate() {
                        for rx in 0..5 {
                            if bits >> (4 - rx) & 1 != 0 {
                                let px = cx0 + rx as f32 * dp;
                                let py = cy0 + ry as f32 * dp;
                                painter.rect_filled(
                                    Rect::from_two_pos(to_screen(px, py), to_screen(px + dp * 0.88, py + dp * 0.88)),
                                    0.0,
                                    alpha(col_now, a),
                                );
                            }
                        }
                    }
                }
            }
        }
        Kind::Oled => {
            let fill = |x0: f32, y0: f32, x1: f32, y1: f32, col: Color32, rad: f32| {
                painter.rect_filled(Rect::from_two_pos(to_screen(x0, y0), to_screen(x1, y1)), z * rad, alpha(col, a));
            };
            fill(0.2, 0.35, 9.8, 6.85, Color32::from_rgb(18, 44, 120), 0.3);
            for k in [0.6f32, 9.4] {
                painter.circle_filled(to_screen(k, 0.8), z * 0.22, alpha(bg(), a));
                painter.circle_filled(to_screen(k, 6.4), z * 0.22, alpha(bg(), a));
            }
            if z > 11.0 {
                for (i, n) in ["GND", "VCC", "SCL", "SDA"].iter().enumerate() {
                    painter.text(to_screen(3.0 + i as f32, 0.95), Align2::CENTER_CENTER, *n, FontId::proportional((z * 0.26).max(5.0)), txt_col);
                }
            }
            fill(0.55, 1.35, 9.45, 6.45, Color32::from_rgb(8, 8, 10), 0.08);
            let (ax0, ay0) = (0.8f32, 1.8f32);
            let px = 8.4 / 128.0;
            let oled = match (ghost, core.sim.screen(c.id)) {
                (false, Some(crate::screen::Screen::Oled(o))) if o.on && rd.v > 2.8 => Some(o),
                _ => None,
            };
            if let Some(o) = oled {
                let k = 0.55 + 0.45 * (o.contrast as f32 / 255.0);
                let tint = |col: Color32| Color32::from_rgb((col.r() as f32 * k) as u8, (col.g() as f32 * k) as u8, (col.b() as f32 * k) as u8);
                for y in 0..64usize {
                    let col = match c.value % 3 {
                        1 => Color32::from_rgb(110, 205, 255),
                        2 if y < 16 => Color32::from_rgb(255, 214, 60),
                        2 => Color32::from_rgb(110, 205, 255),
                        _ => Color32::from_rgb(235, 242, 255),
                    };
                    let col = alpha(tint(col), a);
                    let mut x = 0usize;
                    while x < 128 {
                        if !o.pixel(x, y) {
                            x += 1;
                            continue;
                        }
                        let s = x;
                        while x < 128 && o.pixel(x, y) {
                            x += 1;
                        }
                        painter.rect_filled(
                            Rect::from_two_pos(
                                to_screen(ax0 + s as f32 * px, ay0 + y as f32 * px),
                                to_screen(ax0 + x as f32 * px, ay0 + (y as f32 + 0.92) * px),
                            ),
                            0.0,
                            col,
                        );
                    }
                }
            }
        }
        Kind::Arduino => {
            let mcu = if ghost { None } else { core.sim.mcu(c.id) };
            let pins = if ghost { None } else { core.sim.ard_pins(c.id) };
            let fill = |x0: f32, y0: f32, x1: f32, y1: f32, col: Color32, rad: f32| {
                painter.rect_filled(Rect::from_two_pos(to_screen(x0, y0), to_screen(x1, y1)), z * rad, alpha(col, a));
            };
            // board
            fill(0.3, 0.55, 16.7, 9.45, Color32::from_rgb(0, 92, 104), 0.45);
            painter.rect_stroke(
                Rect::from_two_pos(to_screen(0.3, 0.55), to_screen(16.7, 9.45)),
                z * 0.45,
                Stroke::new(lw, alpha(Color32::from_rgb(70, 170, 180), a)),
            );
            for (x, y) in [(1.2, 1.5), (15.8, 1.5), (1.2, 8.6), (15.8, 8.6)] {
                painter.circle_stroke(to_screen(x, y), z * 0.22, Stroke::new(lw * 0.8, alpha(Color32::from_rgb(140, 200, 205), a)));
            }
            // headers
            let hdr = Color32::from_rgb(24, 26, 30);
            fill(0.55, 0.2, 7.45, 0.8, hdr, 0.1);
            fill(8.55, 0.2, 16.45, 0.8, hdr, 0.1);
            fill(2.55, 9.2, 5.45, 9.8, hdr, 0.1);
            fill(9.55, 9.2, 15.45, 9.8, hdr, 0.1);
            // USB and power jack
            fill(-0.4, 2.0, 1.9, 4.2, Color32::from_rgb(170, 176, 186), 0.12);
            fill(-0.2, 2.3, 1.7, 3.9, Color32::from_rgb(120, 126, 136), 0.08);
            fill(-0.3, 6.4, 1.5, 8.2, Color32::from_rgb(30, 30, 34), 0.15);
            // RESET button
            fill(2.6, 1.3, 3.4, 2.1, Color32::from_rgb(200, 200, 205), 0.1);
            painter.circle_filled(to_screen(3.0, 1.7), z * 0.25, alpha(Color32::from_rgb(190, 60, 50), a));
            // microcontroller
            fill(7.4, 5.9, 15.3, 7.5, Color32::from_rgb(28, 28, 32), 0.1);
            for i in 0..14 {
                let x = 7.75 + i as f32 * 0.55;
                fill(x - 0.1, 5.65, x + 0.1, 5.9, Color32::from_rgb(190, 190, 195), 0.0);
                fill(x - 0.1, 7.5, x + 0.1, 7.75, Color32::from_rgb(190, 190, 195), 0.0);
            }
            painter.circle_filled(to_screen(7.8, 6.7), z * 0.12, alpha(Color32::from_rgb(60, 60, 66), a));
            pen.text(11.35, 6.7, "ATmega328P", 0.5, alpha(Color32::from_rgb(190, 192, 200), a));
            pen.text(11.0, 3.5, "UNO", 1.5, alpha(Color32::from_rgb(225, 240, 242), a));
            pen.text(11.0, 4.75, "16 MHz • 32 KB flash • 2 KB RAM", 0.36, alpha(Color32::from_rgb(160, 210, 215), a));
            // pin labels
            let pt = alpha(Color32::from_rgb(215, 235, 238), a);
            pen.text(1.0, 1.1, "GND", 0.3, pt);
            for i in 0..14 {
                let x = if i <= 7 { 16.0 - i as f32 } else { 15.0 - i as f32 };
                let name = match i {
                    0 => "RX0".to_string(),
                    1 => "TX1".to_string(),
                    3 | 5 | 6 | 9 | 10 | 11 => format!("~{i}"),
                    _ => format!("{i}"),
                };
                pen.text(x, 1.1, &name, 0.3, pt);
            }
            for (x, n) in [(3.0, "3V3"), (4.0, "5V"), (5.0, "GND")] {
                pen.text(x, 8.9, n, 0.3, pt);
            }
            for i in 0..6 {
                pen.text(10.0 + i as f32, 8.9, &format!("A{i}"), 0.3, pt);
            }
            pen.text(4.0, 8.35, t("POWER"), 0.3, alpha(Color32::from_rgb(150, 200, 205), a));
            pen.text(12.5, 8.35, t("ANALOG IN"), 0.3, alpha(Color32::from_rgb(150, 200, 205), a));
            pen.text(12.5, 1.65, t("DIGITAL (PWM ~)"), 0.3, alpha(Color32::from_rgb(150, 200, 205), a));
            // LEDs
            let high13 = pins.map(|(v, _, _)| v.get(13).copied().unwrap_or(0.0) > 2.5).unwrap_or(false);
            let tx = mcu.map(|m| m.serial_out.len() > 0 && m.cycles.saturating_sub(m.last_tx) < 1_600_000).unwrap_or(false);
            let led = |x: f32, y: f32, on: bool, col: Color32, name: &str| {
                let p = to_screen(x, y);
                if on {
                    painter.circle_filled(p, z * 0.55, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 50));
                }
                fill(x - 0.22, y - 0.14, x + 0.22, y + 0.14, if on { col } else { Color32::from_rgb(70, 74, 70) }, 0.04);
                pen.text(x + 0.62, y, name, 0.3, pt);
            };
            led(4.6, 2.2, high13, Color32::from_rgb(255, 170, 40), "L");
            led(4.6, 2.85, tx, Color32::from_rgb(255, 210, 60), "TX");
            led(4.6, 3.5, false, Color32::from_rgb(255, 210, 60), "RX");
            led(14.4, 2.85, !ghost, Color32::from_rgb(90, 230, 110), "ON");
            // status
            let warn = alpha(Color32::from_rgb(255, 120, 80), a);
            if !ghost {
                match mcu {
                    None => pen.text(4.6, 7.4, t("no program"), 0.4, warn),
                    Some(m) => {
                        if let Some(e) = &m.error {
                            pen.text(8.0, 7.95, e, 0.34, warn);
                        } else {
                            pen.text(4.6, 7.4, &tf!("⏱ {s:.1} s", s = m.millis() as f32 / 1000.0), 0.36, alpha(Color32::from_rgb(160, 210, 215), a));
                        }
                    }
                }
                if rd.overload {
                    side_text(8.5, 10.5, t("A pin is supplying more than 40 mA! Add a resistor."), warn, 0.42);
                }
            }
        }
        Kind::Probe => {
            pen.line(&[(0.0, 1.0), (0.8, 1.0)]);
            pen.line(&[(0.0, 2.0), (0.8, 2.0)]);
            painter.rect_stroke(Rect::from_two_pos(to_screen(0.8, 0.45), to_screen(3.2, 2.55)), z * 0.2, st);
            pen.text(1.15, 1.0, "+", 0.45, col);
            pen.text(1.15, 2.0, "−", 0.45, col);
            pen.text(2.15, 1.5, "V>2.5", 0.4, col);
            pen.with(Stroke::new(lw, alpha(state_col(val("Q")), a))).line(&[(3.2, 1.5), (4.0, 1.5)]);
        }
        // ---------- logic ----------
        Kind::Power => {
            pen.line(&[(2.0, 1.0), (1.05, 1.0)]);
            thick.line(&[(1.05, 0.4), (1.05, 1.6)]);
            pen.text(0.5, 1.0, "1", 0.7, col);
        }
        Kind::Switch => {
            pen.circle(0.38, 1.0, 0.08);
            pen.circle(1.58, 1.0, 0.08);
            pen.line(&[(1.66, 1.0), (2.0, 1.0)]);
            if c.on {
                pen.line(&[(0.45, 1.0), (1.52, 0.97)]);
            } else {
                pen.line(&[(0.44, 0.96), (1.42, 0.38)]);
            }
            pen.text(0.38, 1.5, "1", 0.4, alpha(sym_col(), a));
        }
        Kind::Button => {
            pen.circle(0.38, 1.25, 0.08);
            pen.circle(1.62, 1.25, 0.08);
            pen.line(&[(1.7, 1.25), (2.0, 1.25), (2.0, 1.0)]);
            let by = if c.on { 1.12 } else { 0.78 };
            pen.line(&[(0.25, by), (1.75, by)]);
            pen.line(&[(1.0, by), (1.0, 0.25)]);
            pen.line(&[(0.75, 0.25), (1.25, 0.25)]);
        }
        Kind::Lamp => {
            let on = val("A");
            let center = to_screen(1.15, 1.0);
            if on {
                painter.circle_filled(center, z * 1.5, Color32::from_rgba_unmultiplied(255, 220, 90, 30));
                painter.circle_filled(center, z * 1.05, Color32::from_rgba_unmultiplied(255, 220, 90, 55));
                painter.circle_filled(center, z * 0.7, alpha(Color32::from_rgb(255, 226, 110), a));
            }
            let lp = pen.with(Stroke::new(lw, if on { alpha(Color32::from_rgb(255, 200, 80), a) } else { alpha(sym_col(), a) }));
            lp.line(&[(0.0, 1.0), (0.45, 1.0)]);
            lp.circle(1.15, 1.0, 0.7);
            let d = 0.49;
            lp.line(&[(1.15 - d, 1.0 - d), (1.15 + d, 1.0 + d)]);
            lp.line(&[(1.15 - d, 1.0 + d), (1.15 + d, 1.0 - d)]);
        }
        Kind::Clock => {
            pen.circle(0.95, 1.0, 0.72);
            pen.line(&[(0.5, 1.22), (0.73, 1.22), (0.73, 0.78), (0.97, 0.78), (0.97, 1.22), (1.2, 1.22), (1.2, 0.78), (1.4, 0.78)]);
            pen.line(&[(1.67, 1.0), (2.0, 1.0)]);
        }
        Kind::Npn | Kind::Pnp => {
            let tp = pen.with(Stroke::new(lw, alpha(state_col(val("E")), a)));
            tp.circle(1.6, 2.0, 1.15);
            tp.line(&[(0.0, 2.0), (1.05, 2.0)]);
            tp.with(Stroke::new(lw * 2.2, alpha(state_col(val("E")), a))).line(&[(1.05, 1.35), (1.05, 2.65)]);
            tp.line(&[(1.05, 1.7), (2.0, 1.1), (2.0, 0.0)]);
            tp.line(&[(1.05, 2.3), (2.0, 2.9), (2.0, 4.0)]);
            if c.kind == Kind::Npn {
                tp.poly(&[(2.0, 2.9), (1.62, 2.88), (1.82, 2.57)]);
            } else {
                tp.poly(&[(1.1, 2.33), (1.48, 2.35), (1.28, 2.66)]);
            }
        }
        Kind::Delay => {
            pen.line(&[(0.0, 1.0), (0.95, 1.0)]);
            pen.line(&[(2.05, 1.0), (3.0, 1.0)]);
            let ip = icons::Pen::new(painter, move |u, v| to_screen(0.75 + u * 1.5, 0.25 + v * 1.5), z * 1.5, st);
            icons::draw_with(&ip, Kind::Delay);
            side_text(1.5, 1.85, &tf!("{n} tick", n = c.period.clamp(1, 64)), txt_col, 0.32);
        }
        Kind::Random => {
            pen.line(&[(0.0, 1.0), (0.8, 1.0)]);
            pen.line(&[(2.2, 1.0), (3.0, 1.0)]);
            let ip = icons::Pen::new(painter, move |u, v| to_screen(0.65 + u * 1.7, 0.15 + v * 1.7), z * 1.7, st);
            icons::draw_with(&ip, Kind::Random);
        }
        Kind::PinIn | Kind::PinOut => {
            let pts: Vec<(f32, f32)> = if c.kind == Kind::PinIn {
                pen.line(&[(2.65, 1.0), (3.0, 1.0)]);
                vec![(0.1, 0.4), (2.15, 0.4), (2.65, 1.0), (2.15, 1.6), (0.1, 1.6)]
            } else {
                pen.line(&[(0.0, 1.0), (0.35, 1.0)]);
                vec![(0.35, 1.0), (0.85, 0.4), (2.9, 0.4), (2.9, 1.6), (0.85, 1.6)]
            };
            pen.fill_poly(&pts, alpha(Color32::from_rgb(34, 38, 48), a));
            pen.poly(&pts);
            let tx = if c.kind == Kind::PinIn { 1.3 } else { 1.8 };
            pen.text(tx, 1.0, &c.label, 0.42, txt_col);
        }
        k => {
            // logic gates: standard shape + lead lines
            let upen = icons::Pen::new(painter, move |u, v| to_screen(u * w0, v * h0), z * w0.min(h0), st);
            icons::draw_with(&upen, k);
            let (fin, fout) = gate_leads(k);
            let (ins, outs) = k.io();
            for (i, _) in ins.iter().enumerate() {
                let y = (i as f32 + 1.0) * h0 / (ins.len() as f32 + 1.0);
                let ip = pen.with(Stroke::new(lw, alpha(if val(ins[i]) { WIRE_ON } else { sym_col() }, a)));
                ip.line(&[(0.0, y), (fin * w0, y)]);
            }
            for (i, _) in outs.iter().enumerate() {
                let y = (i as f32 + 1.0) * h0 / (outs.len() as f32 + 1.0);
                pen.line(&[(fout * w0, y), (w0, y)]);
            }
        }
    }

    // label
    if !top.is_empty() && !matches!(c.kind, Kind::PinIn | Kind::PinOut) {
        if c.kind.is_electric() {
            let ly = match c.kind {
                Kind::Relay => -0.1,
                Kind::Arduino => 5.6,
                _ => 0.05,
            };
            if c.kind == Kind::Arduino {
                pen.text(4.6, 6.4, &top, 0.5, alpha(Color32::from_rgb(235, 245, 245), a));
            } else if matches!(c.kind, Kind::LcdPar | Kind::LcdI2c) {
                pen.text(9.6, 7.5, &top, 0.36, alpha(Color32::from_rgb(220, 240, 225), a));
            } else if c.kind == Kind::Oled {
                pen.text(5.0, 6.66, &top, 0.3, alpha(Color32::from_rgb(220, 230, 250), a));
            } else {
                side_text(w0 / 2.0, ly, &top, txt_col, 0.4);
            }
        } else {
            painter.text(Pos2::new(r.center().x, r.top() - 3.0), Align2::CENTER_BOTTOM, &top, FontId::proportional((z * 0.42).max(7.0)), txt_col);
        }
    }

    // pin ends
    for p in &lay.pins {
        let pp = view.s(Pos2::new(cx + p.dx, cy + p.dy));
        if c.kind == Kind::Arduino {
            // pin: red when output 1, dark when output 0, grey for input/power
            let k = crate::model::ARD_TERMS.iter().position(|t| *t == p.name).unwrap_or(0);
            let drive = if ghost || k < crate::elec::ARD_PIN0 {
                None
            } else {
                core.sim.ard_pins(c.id).and_then(|(_, _, d)| d.get(k - crate::elec::ARD_PIN0).copied())
            };
            let col = match drive {
                Some(crate::avr::Drive::Out(v)) if v > 2.5 => WIRE_ON,
                Some(crate::avr::Drive::Out(v)) if v > 0.05 => Color32::from_rgb(220, 120, 60),
                Some(crate::avr::Drive::Out(_)) => Color32::from_rgb(70, 40, 40),
                _ => Color32::from_rgb(190, 196, 200),
            };
            painter.rect_filled(Rect::from_center_size(pp, Vec2::splat((z * 0.3).max(4.0))), 1.0, alpha(Color32::from_rgb(10, 10, 12), a));
            painter.circle_filled(pp, (z * 0.11).max(2.0), alpha(col, a));
        } else if p.elec {
            painter.circle_filled(pp, (z * 0.1).max(2.0), alpha(if live { cur_col() } else { ewire_idle() }, a));
        } else {
            let on = val(&p.name);
            painter.circle_filled(pp, (z * 0.12).max(2.2), alpha(if on { WIRE_ON } else { PIN_OFF }, a));
        }
    }
}

/// Panel section heading: small caps and a thin line.
fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).small().strong().color(theme::head()));
        let r = ui.available_rect_before_wrap();
        let y = r.center().y;
        ui.painter().line_segment([Pos2::new(r.left() + 4.0, y), Pos2::new(r.right(), y)], ui.visuals().widgets.noninteractive.bg_stroke);
    });
    ui.add_space(2.0);
}

fn ghost_pos(core: &Core, kind: Kind, def: &str, rot: u8, g: Pos2) -> (i32, i32) {
    let mut temp = Component::new(0, kind, 0, 0);
    temp.def = def.to_string();
    temp.rot = rot;
    let lay = core.layout_of(&temp);
    ((g.x - lay.w / 2.0).round() as i32, (g.y - lay.h / 2.0).round() as i32)
}

fn draw_component(
    painter: &egui::Painter,
    core: &Core,
    c: &Component,
    view: &View,
    selected: bool,
    hovered: bool,
    ghost: bool,
) {
    let lay = core.layout_of(c);
    let z = view.zoom;
    let r = Rect::from_min_size(view.s(Pos2::new(c.x as f32, c.y as f32)), Vec2::new(lay.w, lay.h) * z);
    let a: u8 = if ghost { 120 } else { 255 };
    let stroke_col = if selected {
        sel()
    } else if hovered {
        Color32::from_rgb(170, 176, 196)
    } else {
        BORDER
    };
    let stroke = Stroke::new(if selected { 2.5 } else { 1.2_f32 }, alpha(stroke_col, a));
    let font = |s: f32| FontId::proportional((z * s).max(6.0));
    let txt = alpha(TEXT, a);
    let val = |pin: &str| !ghost && core.pin_value(c.id, pin);
    let rounding = z * 0.25;
    let red = Color32::from_rgb(255, 60, 40);
    let lw = (z * 0.075).max(1.2);

    if c.kind == Kind::Breadboard {
        draw_breadboard(painter, c, view, selected, ghost, &Default::default(), None);
        return;
    }
    if c.kind.boxless() {
        draw_symbol(painter, core, c, &lay, view, selected, hovered, ghost);
        return;
    }

    if c.kind == Kind::Lamp {
        let on = val("A");
        let rad = z * 0.8;
        if on {
            painter.circle_filled(r.center(), rad * 1.7, Color32::from_rgba_unmultiplied(255, 220, 90, 35));
            painter.circle_filled(r.center(), rad * 1.25, Color32::from_rgba_unmultiplied(255, 220, 90, 50));
        }
        let fill = if on { Color32::from_rgb(255, 226, 110) } else { Color32::from_rgb(60, 58, 48) };
        painter.circle_filled(r.center(), rad, alpha(fill, a));
        painter.circle_stroke(r.center(), rad, stroke);
    } else {
        painter.rect_filled(r, rounding, alpha(body_color(c.kind), a));
        painter.rect_stroke(r, rounding, stroke);
    }

    match c.kind {
        Kind::Power => {
            icons::draw(painter, c.kind, r.shrink(z * 0.15), alpha(Color32::from_rgb(255, 225, 215), a), lw);
        }
        Kind::Switch => {
            let track = Rect::from_center_size(r.center(), Vec2::new(z * 1.3, z * 0.65));
            let fill = if c.on { Color32::from_rgb(60, 190, 110) } else { Color32::from_rgb(70, 72, 80) };
            painter.rect_filled(track, z * 0.33, alpha(fill, a));
            let kx = if c.on { track.right() - z * 0.33 } else { track.left() + z * 0.33 };
            painter.circle_filled(Pos2::new(kx, track.center().y), z * 0.26, alpha(Color32::WHITE, a));
        }
        Kind::Button => {
            let fill = if c.on { Color32::from_rgb(255, 90, 70) } else { Color32::from_rgb(130, 40, 36) };
            painter.circle_filled(r.center(), z * 0.55, alpha(fill, a));
            painter.circle_stroke(r.center(), z * 0.55, Stroke::new(1.0_f32, alpha(Color32::WHITE, a)));
        }
        Kind::Clock => {
            icons::draw(painter, c.kind, r.shrink(z * 0.2), alpha(state_col(val("Q")), a), lw);
        }
        Kind::Hex => {
            let v = if ghost { 8 } else { core.hex_value(c.id) };
            draw_seg7(painter, r.shrink(z * 0.55), SEG[(v & 15) as usize], z, a, red);
        }
        Kind::HexIn => {
            let inner = Rect::from_min_max(r.min + Vec2::new(z * 0.45, z * 0.5), r.max - Vec2::new(z * 0.6, z * 0.9));
            draw_seg7(painter, inner, SEG[(c.value & 15) as usize], z, a, Color32::from_rgb(90, 230, 130));
            painter.text(
                Pos2::new(r.center().x, r.bottom() - z * 0.4),
                Align2::CENTER_CENTER,
                t("click +1"),
                font(0.28),
                alpha(Color32::from_rgb(140, 170, 150), a),
            );
        }
        Kind::SevenSeg => {
            let mask = ["a", "b", "c", "d", "e", "f", "g"]
                .iter()
                .enumerate()
                .fold(0u8, |m, (i, p)| m | ((val(p) as u8) << i));
            let inner = Rect::from_min_max(r.min + Vec2::new(z * 1.1, z * 1.0), r.max - Vec2::new(z * 0.6, z * 1.0));
            draw_seg7(painter, inner, if ghost { 0x7F } else { mask }, z, a, red);
        }
        Kind::NumDisp => {
            let v = if ghost { 0 } else { core.bus_value(c.id, &["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7"]) };
            painter.text(
                r.center() + Vec2::new(z * 0.4, 0.0),
                Align2::CENTER_CENTER,
                format!("{v}"),
                FontId::monospace((z * 1.2).max(6.0)),
                alpha(red, a),
            );
        }
        Kind::PinIn | Kind::PinOut => {
            let on = if c.kind == Kind::PinIn { val("Q") } else { val("A") };
            let dot = if c.kind == Kind::PinIn {
                r.left_center() + Vec2::new(z * 0.45, 0.0)
            } else {
                r.right_center() - Vec2::new(z * 0.45, 0.0)
            };
            painter.circle_filled(dot, z * 0.2, if on { WIRE_ON } else { WIRE_OFF });
            let tc = if c.kind == Kind::PinIn {
                r.center() + Vec2::new(z * 0.3, 0.0)
            } else {
                r.center() - Vec2::new(z * 0.3, 0.0)
            };
            painter.text(tc, Align2::CENTER_CENTER, &c.label, font(0.45), txt);
        }
        Kind::Delay => {
            let ir = Rect::from_center_size(r.center() - Vec2::new(z * 0.55, 0.0), Vec2::splat(z * 1.5));
            icons::draw(painter, c.kind, ir, alpha(state_col(val("Q")), a), lw);
            painter.text(r.center() + Vec2::new(z * 0.65, 0.0), Align2::CENTER_CENTER, format!("{}", c.period.clamp(1, 64)), font(0.45), txt);
        }
        Kind::Custom => {
            painter.text(r.center(), Align2::CENTER_CENTER, &c.def, font(0.5), txt);
        }
        Kind::Tv => retro_ui::draw_tv(painter, core, c.id, r, z, ghost),
        // zoomed in on the Z80: the microscope
        Kind::Z80 if !ghost && z >= retro_ui::INSIDE_ZOOM => retro_ui::draw_z80_inside(painter, core, c, r, z, a),
        // zoomed in on a 74HC chip: the gates inside it, live
        k if !ghost && z >= retro_ui::INSIDE_ZOOM && crate::retro::internals::internal(k).is_some() => {
            retro_ui::draw_internals(painter, core, c, &lay, r, z, a)
        }
        k => {
            let sym = k.info().sym;
            let first_out = lay.pins.iter().find(|p| p.output).map(|p| val(&p.name)).unwrap_or(false);
            if !k.shows_pin_names() || matches!(k, Kind::Npn | Kind::Pnp) {
                // gates and simple parts: the icon fills the body and is colored by the output
                let ir = r.shrink(z * 0.12);
                icons::draw(painter, k, ir, alpha(state_col(first_out), a), lw * 1.2);
            } else {
                // complex parts: icon on top, name or stored value below
                let stored = if ghost {
                    None
                } else {
                    match k {
                        Kind::Reg4 | Kind::Counter4 | Kind::Shift4 => core.sim.memory(c.id).map(|m| format!("{:X}", m[0])),
                        Kind::Reg8 => core.sim.memory(c.id).map(|m| format!("{:02X}", m[0])),
                        Kind::Rom => {
                            let adr = core.bus_value(c.id, &["A0", "A1", "A2", "A3"]) as usize;
                            core.sim.memory(c.id).map(|m| format!("► {}", crate::asm::disasm(m[adr & 15] as u8)))
                        }
                        _ => None,
                    }
                };
                let tall = r.height() >= z * 3.5;
                let (isz, iy, ty) = if tall { (z * 2.5, -z * 0.6, z * 1.25) } else { (z * 1.6, -z * 0.3, z * 0.95) };
                let ir = Rect::from_center_size(r.center() + Vec2::new(0.0, iy), Vec2::splat(isz));
                icons::draw(painter, k, ir, alpha(icons::accent(k), a), lw);
                let tp = r.center() + Vec2::new(0.0, ty);
                match stored {
                    Some(v) => {
                        painter.text(tp, Align2::CENTER_CENTER, v, FontId::monospace((z * 0.55).max(6.0)), alpha(Color32::from_rgb(130, 200, 255), a));
                    }
                    None => {
                        painter.text(tp, Align2::CENTER_CENTER, sym, font(0.36), alpha(Color32::from_rgb(170, 176, 196), a));
                        if z >= 20.0 && (crate::retro::internals::internal(k).is_some() || k == Kind::Z80) {
                            painter.text(tp + Vec2::new(0.0, z * 0.5), Align2::CENTER_CENTER, t("🔍 zoom in to look inside"), font(0.24), alpha(Color32::from_rgb(130, 136, 156), a));
                        }
                    }
                }
            }
        }
    }

    // pin names
    if (c.kind.shows_pin_names() || c.kind == Kind::Custom) && z > 13.0 {
        for p in &lay.pins {
            let pp = view.s(Pos2::new(c.x as f32 + p.dx, c.y as f32 + p.dy));
            // names sit inside the body, next to their pin
            let right = if crate::retro::chips::dip(c.kind).is_some() || c.kind == Kind::Gamepad { p.dx > lay.w / 2.0 } else { p.output };
            let inside = z >= retro_ui::INSIDE_ZOOM && crate::retro::internals::internal(c.kind).is_some();
            let lift = if inside { -z * 0.2 } else { 0.0 };
            let (off, al) = if right {
                (Vec2::new(-z * 0.25, lift), Align2::RIGHT_CENTER)
            } else {
                (Vec2::new(z * 0.25, lift), Align2::LEFT_CENTER)
            };
            painter.text(pp + off, al, &p.name, font(0.3), alpha(Color32::from_rgb(175, 180, 205), a));
        }
    }

    if !c.label.is_empty() && !matches!(c.kind, Kind::PinIn | Kind::PinOut) {
        painter.text(
            Pos2::new(r.center().x, r.top() - 3.0),
            Align2::CENTER_BOTTOM,
            &c.label,
            font(0.45),
            alpha(theme::label(), a),
        );
    }

    for p in &lay.pins {
        let pp = view.s(Pos2::new(c.x as f32 + p.dx, c.y as f32 + p.dy));
        let on = val(&p.name);
        painter.circle_filled(pp, (z * 0.17).max(2.5), alpha(if on { WIRE_ON } else { PIN_OFF }, a));
    }
}

// ---------------- interface ----------------

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // the last EEPROM writes go to the file before closing
        if let Ok(mut core) = self.core.lock() {
            core.flush_eeprom();
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(l) = self.theme_light.take() {
            theme::apply(ctx, l);
        }
        if let Some(t) = self.clip_text.take() {
            ctx.copy_text(t);
        }
        self.handle_pending();
        let core_arc = self.core.clone();
        let mut core = core_arc.lock().unwrap();
        if core.repaint.is_none() {
            core.repaint = Some(ctx.clone());
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        core.advance(dt);
        if let Some(list) = core.check_show.take() {
            self.check = Some(list);
        }
        if let Some(sel) = core.select_req.take() {
            self.selected = sel;
            self.selected_wire = None;
        }
        if let Some((id, code, asm, rx)) = &self.ard_job {
            match rx.try_recv() {
                Ok(res) => {
                    self.ard_msg = Some(match res.and_then(|b| core.load_program(*id, code, *asm, &b.hex).map(|_| b.info)) {
                        Ok(info) => (true, tf!("{info}. The board restarted.", info)),
                        Err(e) => (false, e),
                    });
                    self.ard_job = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                Err(_) => self.ard_job = None,
            }
        }
        core.ensure_compiled();
        if core.running {
            ctx.request_repaint();
        }
        // do the selected items still exist?
        {
            let circ = core.circuit();
            self.selected.retain(|id| circ.comp(*id).is_some());
            if let Some(w) = self.selected_wire {
                if !circ.wires.iter().any(|x| x.id == w) {
                    self.selected_wire = None;
                }
            }
        }

        // sounding buzzers go to the speaker (only while the simulation runs in real time)
        let pcm = std::mem::take(&mut core.sim.audio);
        if core.running && !pcm.is_empty() {
            self.audio.push_pcm(&pcm);
        }
        let tones: Vec<(f32, f32)> = if core.running {
            core.circuit()
                .components
                .iter()
                .filter(|c| c.kind == Kind::Buzzer && !core.sim.audio_direct.contains(&c.id))
                .filter_map(|c| core.sim.reading(c.id))
                .filter(|r| r.state > 0.0)
                .map(|r| (r.state, 1.0))
                .collect()
        } else {
            Vec::new()
        };
        self.audio.set_tones(tones);
        if self.play.tv.is_some() {
            self.play_ui(ctx, &mut core);
            return;
        }
        self.keyboard(ctx, &mut core);
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.start_play(ctx, &mut core, None);
        }
        self.top_bar(ctx, &mut core);
        self.status_bar(ctx, &core);
        self.palette(ctx, &mut core);
        self.inspector(ctx, &mut core);
        self.canvas(ctx, &mut core);
        self.dialogs(ctx, &mut core);
        self.block_dialogs(ctx, &mut core);
        self.gallery_ui(ctx, &mut core);
        self.connect_ui(ctx, &core);
        // autosave (~1 s after a change)
        if let Some(r) = core.autosave(false) {
            if let Err(e) = r {
                self.status = tf!("Autosave failed: {e}", e);
            }
            self.gal.loaded_at = 0.0;
        }
        if core.version != core.saved_version {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        let title = format!("{} — Circuitelier", if core.title.is_empty() { t("Untitled project") } else { &core.title });
        let key = (core.file.clone(), core.title.clone());
        if key != self.gal.project_key {
            // another project was opened: the old project's check and selection are no longer valid
            if self.gal.project_key.0.is_some() || !self.gal.project_key.1.is_empty() {
                self.check = None;
                self.selected.clear();
                self.selected_wire = None;
            }
            self.gal.project_key = key;
        }
        if title != self.gal.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.gal.last_title = title;
        }
    }
}

impl App {
    fn handle_pending(&mut self) {
        let Some(p) = self.pending.take() else { return };
        let filter = |d: rfd::FileDialog| d.add_filter(t("Circuit project"), &["json"]);
        match p {
            Pending::Save if self.core.lock().unwrap().file.as_ref().is_none_or(|f| crate::library::in_library(f)) => {
                // save to My projects ("New project" if it has no name)
                let mut core = self.core.lock().unwrap();
                let r = match core.file.clone() {
                    Some(p) => core.save(&p).map(|_| p),
                    None if core.is_empty() => Err(t("The circuit is empty").into()),
                    None => core.autosave(true).unwrap_or(Err(t("No changes to save").into())),
                };
                self.status = match r {
                    Ok(_) => tf!("Saved: {name} (My projects)", name = &core.title),
                    Err(e) => tf!("Could not save: {e}", e),
                };
            }
            Pending::Save | Pending::SaveAs => {
                let cur = self.core.lock().unwrap().file.clone();
                let path = if p == Pending::Save && cur.is_some() {
                    cur
                } else {
                    let title = self.core.lock().unwrap().title.clone();
                    let name = if title.is_empty() { "circuit".to_string() } else { crate::library::safe_name(&title) };
                    filter(rfd::FileDialog::new()).set_file_name(format!("{name}.json")).save_file()
                };
                if let Some(path) = path {
                    match self.core.lock().unwrap().save(&path) {
                        Ok(()) => {
                            self.status = tf!("Saved: {path}", path = path.display().to_string());
                        }
                        Err(e) => self.status = tf!("Could not save: {e}", e),
                    }
                }
            }
            Pending::Open => {
                if let Some(path) = filter(rfd::FileDialog::new()).pick_file() {
                    match self.core.lock().unwrap().load(&path) {
                        Ok(()) => {
                            self.status = tf!("Opened: {path} (Ctrl+S saves to this file)", path = path.display().to_string());
                            self.selected.clear();
                            self.selected_wire = None;
                        }
                        Err(e) => self.status = e,
                    }
                }
            }
        }
    }

    /// Places the selected tool (part or block) on the canvas at point `g`.
    fn place_tool_at(&mut self, core: &mut Core, t: Tool, g: Pos2) {
        match t {
            Tool::Block(name) => self.place_block_at(core, &name, g),
            Tool::Place(kind, def) => {
                let rot = if kind.rotatable() { self.place_rot } else { 0 };
                let (x, y) = ghost_pos(core, kind, &def, rot, g);
                match core.add_component(kind, &def, x, y) {
                    Ok(id) => {
                        if rot != 0 {
                            core.set_rot(id, rot);
                        }
                        self.selected = vec![id];
                        self.selected_wire = None;
                        self.pal.used(kind);
                    }
                    Err(e) => self.status = e,
                }
            }
            Tool::Select => {}
        }
    }

    fn delete_selection(&mut self, core: &mut Core) {
        if !self.selected.is_empty() {
            core.remove_components(&self.selected);
            self.selected.clear();
        }
        if let Some(w) = self.selected_wire.take() {
            core.remove_wire(w);
        }
    }

    /// Playing with the keyboard: keypads (0-9, A-D, *, #) and buttons with an assigned keyboard key.
    /// Returns the keys used for play this frame (they are not handled as shortcuts).
    fn play_keys(&mut self, ctx: &egui::Context, core: &mut Core) -> Vec<Key> {
        let typing = ctx.wants_keyboard_input();
        let now = ctx.input(|i| i.time);
        // characters like '*' and '#': a short press (repeats while held)
        if !typing {
            let chars: Vec<char> = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Text(t) => Some(t.chars().filter(|c| matches!(c, '*' | '#')).collect::<Vec<_>>()),
                        _ => None,
                    })
                    .flatten()
                    .collect()
            });
            for ch in chars {
                self.char_hold.retain(|h| h.0 != ch);
                self.char_hold.push((ch, now + 0.6));
            }
        }
        self.char_hold.retain(|h| h.1 > now);
        if !self.char_hold.is_empty() {
            ctx.request_repaint();
        }
        let mut used = Vec::new();
        let down = |k: Key| !typing && ctx.input(|i| i.key_down(k) && !i.modifiers.command);
        let mut kb_mask = 0u16;
        for (i, ch) in crate::model::KEYPAD_KEYS.iter().enumerate() {
            let pressed = match keypad_pc_key(*ch) {
                Some(k) => down(k),
                None => self.char_hold.iter().any(|h| h.0 == *ch),
            };
            if pressed {
                kb_mask |= 1 << i;
            }
        }
        let comps: Vec<(u32, Kind, u32, bool, String)> =
            core.circuit().components.iter().filter(|c| matches!(c.kind, Kind::Keypad | Kind::EButton)).map(|c| (c.id, c.kind, c.value, c.on, c.data.clone())).collect();
        // a gamepad part also answers to the keyboard on the canvas: arrows, Z = A, X = B, Enter = START
        if core.circuit().components.iter().any(|c| c.kind == Kind::Gamepad) {
            use crate::retro::gamepad as gp;
            let map = [(Key::ArrowUp, gp::UP), (Key::ArrowDown, gp::DOWN), (Key::ArrowLeft, gp::LEFT), (Key::ArrowRight, gp::RIGHT), (Key::Z, gp::A), (Key::X, gp::B), (Key::Enter, gp::START)];
            let mut m = 0;
            for (k, b) in map {
                used.push(k);
                if down(k) {
                    m |= b;
                }
            }
            gp::set_keyboard(m);
        }
        let has_keypad = comps.iter().any(|c| c.1 == Kind::Keypad);
        if has_keypad {
            used.extend(crate::model::KEYPAD_KEYS.iter().filter_map(|c| keypad_pc_key(*c)));
        }
        for (id, kind, value, on, data) in comps {
            if kind == Kind::Keypad {
                let mut mask = kb_mask;
                if let Some((mid, k)) = self.mouse_key {
                    if mid == id {
                        mask |= 1 << k;
                    }
                }
                let prev = self.prev_input.insert(id, mask as u32).unwrap_or(0);
                if mask as u32 != prev && mask as u32 != value {
                    core.set_keys(id, mask);
                }
            } else if let Some(k) = Key::from_name(&data) {
                used.push(k);
                if self.pressed_button == Some(id) {
                    continue;
                }
                let d = down(k);
                let prev = self.prev_input.insert(id, d as u32).unwrap_or(0);
                if d as u32 != prev && d != on {
                    let _ = core.set_on(id, d);
                }
            }
        }
        used
    }

    fn keyboard(&mut self, ctx: &egui::Context, core: &mut Core) {
        // assigning a key to a button: the first key pressed
        if let Some(id) = self.capture_key {
            let k = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, .. } => Some(*key),
                    _ => None,
                })
            });
            if let Some(k) = k {
                self.capture_key = None;
                if k != Key::Escape {
                    core.snapshot();
                    core.set_data(id, k.name());
                    self.status = tf!("Key '{key}' assigned to the button. While the simulation runs, pressing it presses the button.", key = key_label(k.name()));
                }
            }
            return;
        }
        let used = self.play_keys(ctx, core);
        if ctx.wants_keyboard_input() {
            return;
        }
        if !used.is_empty() {
            // play keys must not be handled as shortcuts
            ctx.input_mut(|i| {
                for k in &used {
                    i.consume_key(egui::Modifiers::NONE, *k);
                }
            });
        }
        if ctx.input(|i| i.key_pressed(Key::R) && !i.modifiers.command) {
            if let Tool::Place(k, _) = &self.tool {
                if k.rotatable() {
                    self.place_rot = (self.place_rot + 1) % 4;
                }
            } else if !core.rotate(&self.selected) && !self.selected.is_empty() {
                self.status = t("This part can't be rotated (electrical parts and logic gates can).").into();
            }
        }
        let (del, esc, undo, redo, space, save) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.key_pressed(Key::Escape),
                cmd && !i.modifiers.shift && i.key_pressed(Key::Z),
                cmd && (i.key_pressed(Key::Y) || (i.modifiers.shift && i.key_pressed(Key::Z))),
                i.key_pressed(Key::Space),
                cmd && i.key_pressed(Key::S),
            )
        });
        if del {
            self.delete_selection(core);
        }
        if esc {
            self.tool = Tool::Select;
            self.drag = Drag::None;
            self.selected.clear();
            self.selected_wire = None;
        }
        if undo {
            core.undo();
        }
        if redo {
            core.redo();
        }
        if space {
            core.running = !core.running;
        }
        if save {
            self.pending = Some(Pending::Save);
        }
        let (copy, cut, paste, dup, all, fit) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
                i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
                i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))),
                cmd && i.key_pressed(Key::D),
                cmd && i.key_pressed(Key::A),
                !cmd && i.key_pressed(Key::F),
            )
        });
        if copy || cut {
            if self.copy_selection(core) && cut {
                self.delete_selection(core);
            }
        }
        if paste {
            let at = ctx.input(|i| i.pointer.hover_pos()).filter(|p| self.canvas_rect.contains(*p)).map(|p| ((p - (self.canvas_rect.min + self.offset)) / self.zoom).to_pos2());
            self.paste(core, at);
        }
        if dup {
            self.duplicate_selection(core);
        }
        if all {
            self.select_all(core);
        }
        if fit {
            core.fit_req = true;
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context, core: &Core) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(&core.mcp_status).small().color(theme::ok()),
                    );
                    ui.separator();
                    let lib = core.file.as_ref().is_none_or(|f| crate::library::in_library(f));
                    let (st, col) = if core.is_empty() && core.file.is_none() {
                        (t("empty"), theme::weak())
                    } else if core.file.is_none() && core.version == core.saved_version {
                        (t("saved when you make a change"), theme::weak())
                    } else if core.version == core.saved_version {
                        (t("✔ saved"), theme::ok())
                    } else if lib {
                        (t("saving…"), theme::weak())
                    } else {
                        (t("● not saved (Ctrl+S)"), theme::warn())
                    };
                    ui.label(RichText::new(st).small().color(col));
                    let name = if core.title.is_empty() { t("Untitled project") } else { core.title.as_str() };
                    if ui
                        .add(egui::Label::new(RichText::new(format!("📄 {name}")).small().strong()).sense(Sense::click()))
                        .on_hover_text(core.file.as_ref().map(|f| f.display().to_string()).unwrap_or_else(|| t("Not saved yet: it is saved to My projects on the first change").into()))
                        .clicked()
                    {
                        self.open_gallery(core);
                    }
                    ui.separator();
                    ui.label(RichText::new(tf!("{n} basic elements", n = core.sim.gate_count)).small());
                    if let Some(l) = core.mcp_log.last() {
                        ui.separator();
                        ui.add(egui::Label::new(RichText::new(format!("AI: {l}")).small().color(theme::ai())).truncate());
                    }
                    ui.separator();
                    // the status message gets what is left and is cut off with "…" if too long
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(&self.status).truncate()).on_hover_text(&self.status);
                    });
                });
            });
        });
    }

    fn inspector(&mut self, ctx: &egui::Context, core: &mut Core) {
        if self.selected.len() != 1 {
            return;
        }
        let id = self.selected[0];
        let Some(c) = core.circuit().comp(id).cloned() else { return };
        let ard = c.kind == Kind::Arduino;
        egui::SidePanel::right(if ard { "inspector_ard" } else { "inspector" })
            .default_width(if ard { 450.0 } else { 260.0 })
            .width_range(220.0..=900.0)
            .frame(egui::Frame::none().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin { left: 10.0, right: 8.0, top: 10.0, bottom: 4.0 }))
            .show(ctx, |ui| {
          egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let title = if c.kind == Kind::Custom { c.def.clone() } else { t(c.kind.name_tr()).to_string() };
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                ui.painter().rect_filled(ir, 8.0, theme::thumb_bg());
                icons::draw(ui.painter(), c.kind, ir.shrink(8.0), icons::accent(c.kind), 1.8);
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).strong().size(16.0));
                    ui.label(RichText::new(format!("{}  ·  ({}, {})", t(c.kind.info().cat.title()), c.x, c.y)).small().color(theme::weak()));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if ui.add(egui::Button::new(RichText::new("×").size(20.0)).frame(false)).on_hover_text(t("Deselect (Esc)")).clicked() {
                        self.selected.clear();
                    }
                });
            });
            ui.add_space(2.0);
            ui.label(RichText::new(t(c.kind.desc_tr())).small());
            ui.add_space(6.0);
            let mut label = c.label.clone();
            if ui
                .add(egui::TextEdit::singleline(&mut label).hint_text(t("Label (e.g. Red LED)")).desired_width(f32::INFINITY).margin(egui::vec2(8.0, 5.0)))
                .on_hover_text(t("Name shown above the part on the canvas"))
                .changed()
            {
                core.set_label(id, &label);
            }
            ui.add_space(2.0);
            if c.kind == Kind::Clock {
                let mut p = c.period;
                if ui.add(egui::Slider::new(&mut p, 1..=200).text(t("half period"))).changed() {
                    core.set_period(id, p);
                }
            }
            if c.kind == Kind::Delay {
                let mut p = c.period.clamp(1, 64);
                if ui.add(egui::Slider::new(&mut p, 1..=64).text(t("delay (ticks)"))).changed() {
                    core.set_period(id, p);
                }
            }
            if c.kind == Kind::HexIn {
                let mut v = c.value;
                if ui.add(egui::Slider::new(&mut v, 0..=15).text(t("value"))).changed() {
                    let _ = core.set_value(id, v);
                }
            } else if c.kind.is_input_source() {
                let mut on = c.on;
                if ui.checkbox(&mut on, t("On (1)")).changed() {
                    let _ = core.set_on(id, on);
                }
            }
            if c.kind == Kind::Battery {
                let mut v = c.param();
                if ui.add(egui::DragValue::new(&mut v).speed(0.1).range(0.1..=1000.0).suffix(" V").prefix(t("Voltage: "))).changed() {
                    let _ = core.set_param(id, v);
                }
                ui.horizontal(|ui| {
                    for p in [1.5_f32, 3.0, 5.0, 9.0, 12.0] {
                        if ui.small_button(format!("{} V", trim_num(p, 1))).clicked() {
                            let _ = core.set_param(id, p);
                        }
                    }
                });
            }
            if c.kind == Kind::Resistor {
                let mut v = c.param();
                if ui
                    .add(egui::DragValue::new(&mut v).speed(c.param().max(1.0) * 0.01).range(0.01..=1e9).suffix(" Ω").prefix(t("Resistance: ")))
                    .changed()
                {
                    let _ = core.set_param(id, v);
                }
                ui.horizontal_wrapped(|ui| {
                    for p in [10.0_f32, 100.0, 220.0, 470.0, 1e3, 4.7e3, 10e3, 100e3] {
                        if ui.small_button(fmt_si(p, "Ω")).clicked() {
                            let _ = core.set_param(id, p);
                        }
                    }
                });
            }
            if matches!(c.kind, Kind::Pot | Kind::Ldr) {
                let mut v = c.value.min(100);
                let txt = if c.kind == Kind::Pot { t("position %") } else { t("light %") };
                if ui.add(egui::Slider::new(&mut v, 0..=100).text(txt)).changed() {
                    let _ = core.set_value(id, v);
                }
                ui.small(t("Tip: hover over it on the canvas and turn the mouse wheel."));
            }
            self.retro_inspector(ui, ctx, core, id, c.kind);
            if matches!(c.kind, Kind::LcdPar | Kind::LcdI2c | Kind::Oled) {
                ui.horizontal(|ui| {
                    ui.label(t("Color:"));
                    let names: &[&str] = if c.kind == Kind::Oled { &["white", "blue", "yellow-blue"] } else { &["green", "blue"] };
                    for (i, n) in names.iter().enumerate() {
                        if ui.selectable_label(c.value as usize % names.len() == i, t(n)).clicked() {
                            let _ = core.set_value(id, i as u32);
                        }
                    }
                });
            }
            if c.kind == Kind::EButton {
                ui.horizontal(|ui| {
                    ui.label(t("Keyboard key:"));
                    if self.capture_key == Some(id) {
                        ui.label(RichText::new(t("press a key… (Esc: cancel)")).color(Color32::from_rgb(255, 210, 90)));
                    } else {
                        let txt = if c.data.is_empty() { t("none").to_string() } else { key_label(&c.data) };
                        if ui.button(txt).on_hover_text(t("Click, then press a key on the keyboard")).clicked() {
                            self.capture_key = Some(id);
                        }
                        if !c.data.is_empty() && ui.small_button("×").clicked() {
                            core.snapshot();
                            core.set_data(id, "");
                        }
                    }
                });
            }
            if c.kind == Kind::Keypad {
                ui.small(t("From the keyboard: keys 0-9, A-D, * and # (while running). You can also press the keys with the mouse."));
            }
            if c.kind == Kind::LcdI2c {
                let mut t = crate::screen::lcd_trim(&c);
                if ui.add(egui::Slider::new(&mut t, 0.0..=100.0).text(crate::i18n::t("contrast trimmer %")).fixed_decimals(0)).changed() {
                    core.set_data(id, &format!("{t:.0}"));
                }
            }
            if matches!(c.kind, Kind::LcdI2c | Kind::Oled) {
                ui.horizontal(|ui| {
                    ui.label(t("I2C address:"));
                    let opts: &[u8] = if c.kind == Kind::Oled { &[0x3C, 0x3D] } else { &[0x27, 0x3F] };
                    for &ad in opts {
                        if ui.selectable_label(c.param() as u8 == ad, format!("0x{ad:02X}")).clicked() {
                            let _ = core.set_param(id, ad as f32);
                        }
                    }
                });
            }
            if c.kind == Kind::Pot {
                ui.horizontal(|ui| {
                    ui.label(t("Total:"));
                    for p in [1e3_f32, 10e3, 100e3] {
                        if ui.selectable_label((c.param() - p).abs() < 1.0, fmt_si(p, "Ω")).clicked() {
                            let _ = core.set_param(id, p);
                        }
                    }
                });
            }
            if c.kind == Kind::Led {
                ui.horizontal(|ui| {
                    ui.label(t("Color:"));
                    for (i, n) in ["red", "green", "blue", "yellow"].iter().enumerate() {
                        if ui.selectable_label(c.value % 4 == i as u32, RichText::new(t(n)).color(led_rgb(i as u32))).clicked() {
                            let _ = core.set_value(id, i as u32);
                        }
                    }
                });
                ui.small(tf!("Forward voltage: {v:.1} V", v = crate::elec::led_vf(c.value)));
            }
            if ard {
                self.arduino_panel(ui, core, &c);
            }
            if c.kind.rotatable() && ui.button(t("↻ Rotate")).on_hover_text("R").clicked() {
                core.rotate(&[id]);
            }
            if let Some(rd) = core.reading(id) {
                section(ui, t("MEASUREMENTS"));
                let mono = |ui: &mut egui::Ui, t: String| {
                    // "Name : value" goes into two columns
                    match t.split_once(':') {
                        Some((k, v)) if !k.contains('│') => {
                            ui.horizontal(|ui| {
                                ui.add_sized([86.0, 18.0], egui::Label::new(RichText::new(k.trim()).color(theme::weak())));
                                ui.label(RichText::new(v.trim()).monospace().strong().color(cur_col()));
                            });
                        }
                        _ => {
                            ui.label(RichText::new(t).monospace().color(cur_col()));
                        }
                    }
                };
                mono(ui, tf!("Voltage : {v}", v = fmt_si(rd.v, "V")));
                mono(ui, tf!("Current : {v}", v = fmt_si(rd.i, "A")));
                if matches!(c.kind, Kind::Bulb | Kind::Resistor | Kind::Led | Kind::Diode | Kind::Battery) {
                    mono(ui, tf!("Power : {v}", v = fmt_si((rd.v * rd.i).abs(), "W")));
                }
                if matches!(c.kind, Kind::Bulb | Kind::Led) {
                    mono(ui, tf!("Brightness: {p:.0}%", p = rd.bright * 100.0));
                }
                if rd.burnt {
                    ui.label(RichText::new(t("This LED burnt out! Too much current flowed. Put a resistor in front of it, then press Reset.")).color(Color32::from_rgb(255, 120, 80)));
                }
                if c.kind == Kind::Relay {
                    mono(ui, tf!("Contact : {s}", s = if rd.on { t("closed") } else { t("open") }));
                }
                match c.kind {
                    Kind::Pot => mono(ui, tf!("Wiper : {v}", v = fmt_si(rd.aux, "V"))),
                    Kind::Ldr => mono(ui, tf!("Resistance : {v}", v = fmt_si(rd.aux, "Ω"))),
                    Kind::Motor => mono(ui, tf!("Speed : {p:.0}% {dir}", p = rd.aux.abs() * 100.0, dir = if rd.aux < -0.03 { t("(reverse)") } else { "" })),
                    Kind::Servo => mono(ui, tf!("Angle : {a:.0}°", a = rd.state)),
                    Kind::Keypad => {
                        let k: String = crate::model::KEYPAD_KEYS.iter().enumerate().filter(|(i, _)| (rd.state as u32) & (1 << i) != 0).map(|(_, c)| *c).collect();
                        mono(ui, tf!("Pressed : {k}", k = if k.is_empty() { "-".into() } else { k }));
                    }
                    Kind::LcdPar | Kind::LcdI2c => {
                        if rd.v > 4.0 {
                            let v = crate::screen::lcd_vlcd(&c, &rd);
                            mono(ui, tf!("Contrast: {v:.2} V ({w})", v, w = t(crate::screen::lcd_contrast_word(v))));
                            if c.kind == Kind::LcdPar {
                                mono(ui, tf!("Backlight: {p:.0}%", p = rd.bright * 100.0));
                            }
                        }
                        if let Some(crate::screen::Screen::Lcd { chip, .. }) = core.sim.screen(c.id) {
                            if chip.lost > 0 {
                                ui.label(RichText::new(tf!("{n} commands arrived while the chip was busy and were lost (the delay is too short).", n = chip.lost)).color(Color32::from_rgb(230, 190, 90)));
                            }
                            for l in chip.lines() {
                                mono(ui, format!("│{l}│"));
                            }
                            if chip.writes == 0 && rd.v > 4.0 {
                                ui.label(RichText::new(t("The display has not received any commands yet.")).color(Color32::from_rgb(230, 190, 90)));
                            }
                        }
                    }
                    Kind::Oled => {
                        if let Some(crate::screen::Screen::Oled(o)) = core.sim.screen(c.id) {
                            mono(ui, tf!("Pixels : {n} lit", n = o.lit_count()));
                        }
                    }
                    Kind::Buzzer => mono(ui, tf!("Sound : {s}", s = if rd.state > 0.0 { format!("{:.0} Hz", rd.state) } else { t("silent").into() })),
                    Kind::NpnE => {
                        mono(ui, tf!("Base (Ib): {v}", v = fmt_si(rd.i2, "A")));
                        mono(ui, tf!("State : {s}", s = if !rd.on { t("cutoff (off)") } else if rd.v < 0.3 { t("saturation (fully on)") } else { t("active (amplifier)") }));
                    }
                    Kind::RgbLed => mono(ui, tf!("R G B : {r:.0}% {g:.0}% {b:.0}%", r = rd.rgb[0] * 100.0, g = rd.rgb[1] * 100.0, b = rd.rgb[2] * 100.0)),
                    _ => {}
                }
                if rd.short {
                    ui.label(RichText::new(t("Short circuit!")).color(Color32::from_rgb(255, 90, 60)));
                }
                if rd.overload {
                    ui.label(RichText::new(t("A pin is supplying more than 40 mA: on a real board the pin could be damaged. Add a series resistor.")).color(Color32::from_rgb(255, 120, 80)));
                }
            }
            if c.kind == Kind::Rom {
                section(ui, t("ROM CONTENTS"));
                ui.small(t("Type up to 16 hex bytes, starting at address 0, e.g. 1F 02 A3 ..."));
                let mut d = c.data.clone();
                if ui
                    .add(egui::TextEdit::multiline(&mut d).font(egui::TextStyle::Monospace).desired_rows(3))
                    .changed()
                {
                    core.set_data(id, &d);
                }
                let bytes = parse_rom(&d);
                ui.label(RichText::new(tf!("{n} bytes read", n = bytes.len())).small().weak());
                section(ui, t("ASSEMBLY (DA-4 CPU)"));
                ui.small(t("Write the code, then load it into the ROM with 'Assemble → ROM'. Hover here for the instructions."))
                    .on_hover_text(crate::asm::isa_text());
                let mut code = c.code.clone();
                if code.is_empty() {
                    code = "; example\n      LDI 0\nloop:  ADDI 1\n      OUT\n      JMP loop\n".into();
                }
                let errs = match &self.asm_msg {
                    Some((false, m)) => code::error_lines(m),
                    _ => Vec::new(),
                };
                if code::editor(ui, ("rom_code", id), &mut code, code::Lang::Da4Asm, &errs, 300.0) {
                    core.set_code(id, &code);
                }
                if ui.button(t("Assemble → ROM")).clicked() {
                    self.asm_msg = Some(match core.assemble_into(id, &code) {
                        Ok(a) => (true, tf!("{n} bytes written", n = a.bytes.len())),
                        Err(e) => (false, e),
                    });
                }
                if let Some((ok, m)) = &self.asm_msg {
                    let col = if *ok { theme::ok() } else { Color32::from_rgb(255, 120, 90) };
                    ui.label(RichText::new(m).color(col).small());
                }
            }
            ui.vertical(|ui| {
                // internal memory
                if let Some(mem) = core.sim.memory(id) {
                    match c.kind {
                        Kind::Rom => {
                            section(ui, t("PROGRAM (► RUNNING NOW)"));
                            let cur = core.bus_value(id, &["A0", "A1", "A2", "A3"]) as usize;
                            for (adr, b) in mem.iter().enumerate().take(16) {
                                let t = format!("{} {:X}: {:02X}  {}", if adr == cur { "►" } else { " " }, adr, b, crate::asm::disasm(*b as u8));
                                let rt = RichText::new(t).monospace();
                                ui.label(if adr == cur { rt.color(sel()) } else { rt });
                            }
                        }
                        Kind::Ram => {
                            section(ui, t("MEMORY"));
                            let w = if c.kind == Kind::Ram { 1 } else { 2 };
                            for row in 0..4 {
                                let line: Vec<String> =
                                    (0..4).map(|k| format!("{:0w$X}", mem[row * 4 + k], w = w)).collect();
                                ui.label(RichText::new(format!("{:X}: {}", row * 4, line.join(" "))).monospace());
                            }
                        }
                        Kind::Reg4 | Kind::Reg8 | Kind::Counter4 | Kind::Shift4 => {
                            ui.label(RichText::new(tf!("Stored value: {v} (0x{v:X})", v = mem[0])).monospace());
                        }
                        _ => {}
                    }
                }
                let lay = core.layout_of(&c);
                if !ard && !lay.pins.is_empty() {
                    section(ui, t("PINS"));
                }
                for p in &lay.pins {
                    if ard {
                        break;
                    }
                    if p.elec {
                        ui.label(RichText::new(format!("◇ {}", p.name)).monospace().color(theme::weak()));
                        continue;
                    }
                    let v = core.pin_value(id, &p.name);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(if v { "●" } else { "○" }).color(if v { WIRE_ON } else { theme::weak() }));
                        ui.add_sized([46.0, 18.0], egui::Label::new(RichText::new(&p.name).monospace()));
                        ui.label(RichText::new(if p.output { t("output") } else { t("input") }).small().color(theme::weak()));
                        ui.label(RichText::new(format!("{}", v as u8)).monospace().strong());
                    });
                }
                if c.kind == Kind::Hex {
                    ui.label(tf!("Value: {v:X}  ({v})", v = core.hex_value(id)));
                }
            });
            ui.add_space(10.0);
            ui.separator();
            ui.horizontal(|ui| {
                if c.kind == Kind::Custom && ui.button(t("Open inside")).clicked() {
                    let _ = core.set_active(Some(c.def.clone()));
                    self.selected.clear();
                }
                if ui.button(t("Duplicate")).on_hover_text("Ctrl+D").clicked() {
                    self.duplicate_selection(core);
                }
                if ui.button(RichText::new(t("Delete")).color(theme::err())).on_hover_text("Delete").clicked() {
                    core.remove_components(&[id]);
                    self.selected.clear();
                }
            });
            ui.add_space(6.0);
          });
        });
    }

    fn arduino_panel(&mut self, ui: &mut egui::Ui, core: &mut Core, c: &Component) {
        let id = c.id;
        let asm = c.value == 1;
        section(ui, "PROGRAM");
        ui.horizontal(|ui| {
            for (is_asm, name) in [(false, "Arduino C++"), (true, "AVR Assembly")] {
                if ui.selectable_label(asm == is_asm, name).clicked() && asm != is_asm {
                    let defaults = [crate::arduino::DEFAULT_SKETCH, crate::arduino::DEFAULT_ASM];
                    if let Some(cm) = core.circuit_mut().comp_mut(id) {
                        cm.value = is_asm as u32;
                        if cm.code.trim().is_empty() || defaults.contains(&cm.code.as_str()) {
                            cm.code = defaults[is_asm as usize].to_string();
                        }
                    }
                }
            }
        });
        let mut code = c.code.clone();
        let errs = match &self.ard_msg {
            Some((false, m)) => code::error_lines(m),
            _ => Vec::new(),
        };
        let lang = if asm { code::Lang::AvrAsm } else { code::Lang::Cpp };
        if code::editor(ui, ("ard_code", id), &mut code, lang, &errs, 460.0) {
            core.set_code(id, &code);
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let busy = self.ard_job.is_some();
            let b = egui::Button::new(RichText::new(t("▶  Compile & Upload")).color(Color32::WHITE).strong()).fill(theme::accent()).min_size(Vec2::new(0.0, 28.0));
            if ui.add_enabled(!busy, b).clicked() {
                let (tx, rx) = std::sync::mpsc::channel();
                let (src, is_asm) = (code.clone(), asm);
                std::thread::spawn(move || {
                    let _ = tx.send(crate::arduino::compile(&src, is_asm));
                });
                self.ard_job = Some((id, code.clone(), asm, rx));
                self.ard_msg = Some((true, t("Compiling... (the first time takes a while)").into()));
            }
            if busy {
                ui.spinner();
            }
            if ui.add(egui::Button::new("⟲ RESET").min_size(Vec2::new(0.0, 28.0))).on_hover_text(t("The board's RESET button: the program starts over")).clicked() {
                core.arduino_reset(id);
            }
        });
        if let Some((ok, m)) = &self.ard_msg {
            let col = if *ok { theme::ok() } else { theme::err() };
            egui::Frame::none()
                .fill(col.gamma_multiply(0.12))
                .stroke(Stroke::new(1.0_f32, col.gamma_multiply(0.5)))
                .rounding(6.0)
                .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new(m).color(col).monospace().small());
                });
        }

        // EEPROM: 1 KB of persistent memory
        let ee = core.sim.mcu(id).map(|m| {
            let used = m.eeprom.iter().rposition(|&b| b != 0xFF).map(|i| i + 1).unwrap_or(0);
            (used, m.ee_writes, m.ee_wear.iter().max().copied().unwrap_or(0), m.eeprom[..64].to_vec())
        });
        if let Some((used, writes, wear, bytes)) = ee {
            let mut erase = false;
            section(ui, "EEPROM");
            ui.horizontal(|ui| {
                let txt = if used == 0 { t("empty (1024 bytes, all 0xFF)").to_string() } else { tf!("{used} / 1024 bytes used", used) };
                ui.label(RichText::new(txt).small().weak());
                if ui.small_button(t("Erase")).on_hover_text(t("Sets every byte to 0xFF (like a new chip). High scores and settings are erased.")).clicked() {
                    erase = true;
                }
            });
            let saved = match &core.file {
                Some(f) => tf!("Kept after closing and reopening: stored in the file {file}.", file = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
                None => t("Save the project to keep it after closing and reopening (it then updates on its own).").to_string(),
            };
            ui.label(RichText::new(saved).small().weak());
            if writes > 0 {
                let life = wear as f32 / 100_000.0 * 100.0;
                ui.label(RichText::new(tf!("{writes} writes · most-written cell {wear} times ({life:.3}% of its life)", writes, wear, life)).small().weak())
                    .on_hover_text(t("A real EEPROM cell wears out after about 100,000 writes. Use EEPROM.update / put to avoid writing a value that hasn't changed."));
            }
            if used > 0 {
                egui::CollapsingHeader::new(RichText::new(t("Contents (first 64 bytes)")).small()).id_salt(("ee", id)).show(ui, |ui| {
                    for row in 0..4 {
                        let hex: Vec<String> = bytes[row * 16..row * 16 + 16].iter().map(|b| format!("{b:02X}")).collect();
                        ui.label(RichText::new(format!("{:03X}: {}", row * 16, hex.join(" "))).monospace().small());
                    }
                });
            }
            if erase {
                core.erase_eeprom(id);
            }
        }

        section(ui, t("SERIAL MONITOR"));
        ui.horizontal(|ui| {
            if let Some(m) = core.sim.mcu(id) {
                ui.label(RichText::new(tf!("running for {s:.1} s", s = m.millis() as f32 / 1000.0)).small().weak());
            }
        });
        let text = core.sim.mcu(id).map(|m| m.serial_text()).unwrap_or_default();
        egui::Frame::none().fill(Color32::from_rgb(14, 15, 18)).rounding(8.0).inner_margin(8.0).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("serial").max_height(160.0).stick_to_bottom(true).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let shown: String = text.chars().rev().take(6000).collect::<Vec<_>>().into_iter().rev().collect();
                ui.label(RichText::new(if shown.is_empty() { t("(no output yet)").to_string() } else { shown }).monospace().color(Color32::from_rgb(170, 230, 180)));
            });
        });
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.serial_in).hint_text(t("send to the board...")).desired_width(ui.available_width() - 70.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (ui.button(t("Send")).clicked() || enter) && !self.serial_in.is_empty() {
                let t = format!("{}\n", self.serial_in);
                let _ = core.serial_send(id, &t);
                self.serial_in.clear();
            }
        });

        if let Some((v, i, d)) = core.sim.ard_pins(id) {
            section(ui, t("PINS"));
            egui::Grid::new("ard_pins").num_columns(4).spacing([14.0, 2.0]).show(ui, |ui| {
                for k in 0..20usize {
                    let name = if k < 14 { format!("D{k}") } else { format!("A{}", k - 14) };
                    let mode = match d.get(k) {
                        Some(crate::avr::Drive::Out(x)) if *x > 0.05 && *x < 4.95 => "PWM",
                        Some(crate::avr::Drive::Out(_)) => t("output"),
                        Some(crate::avr::Drive::Pullup) => "pull-up",
                        _ => t("input"),
                    };
                    let vv = v.get(k).copied().unwrap_or(0.0);
                    let vv = if vv.abs() < 1e-3 { 0.0 } else { vv };
                    let ii = i.get(k).copied().unwrap_or(0.0);
                    let col = if vv > 2.5 { WIRE_ON } else { theme::head() };
                    ui.label(RichText::new(name).monospace().color(col));
                    ui.label(RichText::new(mode).small());
                    ui.label(RichText::new(fmt_si(vv, "V")).monospace());
                    ui.label(RichText::new(if ii.abs() > 1e-5 { fmt_si(ii, "A") } else { String::new() }).monospace().weak());
                    ui.end_row();
                }
            });
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context, core: &mut Core) {
        if let Some(mut nd) = self.new_def.take() {
            let mut create = false;
            let mut cancel = false;
            egui::Window::new(t("New component"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(t("Component name:"));
                    let r = ui.text_edit_singleline(&mut nd.0);
                    r.request_focus();
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        create = true;
                    }
                    ui.label(t("Description (optional):"));
                    ui.text_edit_singleline(&mut nd.1);
                    ui.add_space(4.0);
                    ui.small(t("A blank sheet will open. Put Input Pins and Output Pins in it: they become the component's outside connections."));
                    ui.horizontal(|ui| {
                        if ui.button(t("Create")).clicked() {
                            create = true;
                        }
                        if ui.button(t("Cancel")).clicked() {
                            cancel = true;
                        }
                    });
                });
            if create {
                match core.create_def(&nd.0, &nd.1) {
                    Ok(()) => {
                        self.status = tf!("'{name}' created. Now design its inside.", name = nd.0.trim());
                        self.selected.clear();
                        self.tool = Tool::Select;
                    }
                    Err(e) => {
                        self.status = e;
                        self.new_def = Some(nd);
                    }
                }
            } else if !cancel {
                self.new_def = Some(nd);
            }
        }

        if self.show_help {
            let mut open = true;
            egui::Window::new(t("How to use")).open(&mut open).default_width(380.0).show(ctx, |ui| {
                ui.label(RichText::new(t("Mouse")).strong());
                ui.label(t("• Pick a part on the left, click on the canvas: places it (Esc or right-click: drop the tool)"));
                ui.label(t("• Drag from one pin to another: draws a wire"));
                ui.label(t("• Drag a part: moves it. Drag on empty space: box selection"));
                ui.label(t("• Click a switch / input pin: toggles it. Hold a button down"));
                ui.label(t("• Right-click: deletes the part or wire"));
                ui.label(t("• Drag with the right or middle button: pan. Wheel: zoom"));
                ui.add_space(6.0);
                ui.label(RichText::new(t("Keyboard")).strong());
                ui.label(t("Delete: delete • Ctrl+Z / Ctrl+Y: undo / redo • Space: run/pause • Ctrl+S: save"));
                ui.add_space(6.0);
                ui.label(RichText::new(t("Rules")).strong());
                ui.label(t("• Wires carry 1 (red, lit) or 0 (dark)"));
                ui.label(t("• Several outputs on the same wire behave like OR"));
                ui.label(t("• Every basic element works with a 1-tick delay, so you can build memory circuits"));
                ui.label(t("• Make your own component: '+ New component', put Input/Output Pins in it, go back to the main circuit and place it from 'My components'"));
            });
            self.show_help = open;
        }

        if let Some(list) = self.check.clone() {
            let mut open = true;
            egui::Window::new(t("Circuit check")).open(&mut open).default_width(460.0).show(ctx, |ui| {
                let n = |s: crate::check::Sev| list.iter().filter(|i| i.sev == s).count();
                let (e, w) = (n(crate::check::Sev::Error), n(crate::check::Sev::Warning));
                if list.is_empty() {
                    ui.label(RichText::new(t("✔ No problems found. The circuit looks ready to build for real.")).color(theme::ok()));
                } else {
                    ui.label(tf!("{e} errors, {w} warnings, {i} notes", e, w, i = list.len() - e - w));
                }
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                    for it in &list {
                        let (icon, col) = match it.sev {
                            crate::check::Sev::Error => ("⛔", Color32::from_rgb(255, 110, 90)),
                            crate::check::Sev::Warning => ("⚠", Color32::from_rgb(255, 200, 80)),
                            crate::check::Sev::Info => ("ℹ", Color32::from_rgb(140, 180, 255)),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(icon).color(col));
                            let r = ui.add(egui::Label::new(RichText::new(&it.msg).color(col)).sense(Sense::click()));
                            if let Some(id) = it.comp {
                                if r.on_hover_text(t("Click: select the part")).clicked() {
                                    self.selected = vec![id];
                                }
                            }
                        });
                        // the UI font has no arrow glyph
                        ui.label(RichText::new(format!("      {}", tf!("Fix: {fix}", fix = it.fix.replace('→', "->")))).small().weak());
                        ui.add_space(3.0);
                    }
                });
                ui.separator();
                if ui.button(t("⟳ Check again")).clicked() {
                    self.check_rerun = true;
                }
            });
            if !open {
                self.check = None;
            }
        }
    }

    fn canvas(&mut self, ctx: &egui::Context, core: &mut Core) {
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
            let rect = resp.rect;
            self.canvas_rect = rect;
            if std::mem::take(&mut self.cv.fit_next) {
                core.fit_req = true;
            }
            painter.rect_filled(rect, 0.0, bg());
            if std::mem::take(&mut core.fit_req) {
                let mut bb = Rect::NOTHING;
                for c in &core.circuit().components {
                    bb = bb.union(comp_rect(core, c));
                }
                if bb.is_positive() {
                    let bb = bb.expand(2.5);
                    self.zoom = (rect.width() / bb.width()).min(rect.height() / bb.height()).clamp(6.0, 40.0);
                    self.offset = rect.center() - rect.min - bb.center().to_vec2() * self.zoom;
                }
            }

            // zoom
            if resp.hovered() {
                let (scroll, hover) = ctx.input(|i| (i.smooth_scroll_delta.y, i.pointer.hover_pos()));
                let knob = hover.and_then(|h| {
                    let g = ((h - (rect.min + self.offset)) / self.zoom).to_pos2();
                    comp_at(core, g).filter(|&id| matches!(core.circuit().comp(id).map(|c| c.kind), Some(Kind::Pot | Kind::Ldr)))
                });
                if let (Some(id), true) = (knob, scroll != 0.0) {
                    // wheel over a potentiometer / LDR: change its setting
                    self.knob_acc += scroll;
                    let steps = (self.knob_acc / 25.0).trunc();
                    if steps != 0.0 {
                        self.knob_acc -= steps * 25.0;
                        let v = core.circuit().comp(id).map(|c| c.value).unwrap_or(50) as i32;
                        let _ = core.set_value(id, (v + steps as i32 * 2).clamp(0, 100) as u32);
                    }
                } else if scroll != 0.0 {
                    if let Some(h) = hover {
                        let old = self.zoom;
                        self.zoom = (self.zoom * (scroll * 0.0025).exp()).clamp(6.0, 140.0);
                        let g = (h - (rect.min + self.offset)) / old;
                        self.offset = h - rect.min - g * self.zoom;
                    }
                }
            }
            let view = View { origin: rect.min + self.offset, zoom: self.zoom };

            // grid
            let step = if self.zoom < 12.0 { 5 } else { 1 };
            let g0 = view.g(rect.min);
            let g1 = view.g(rect.max);
            let (x0, x1) = ((g0.x.floor() as i32).div_euclid(step) * step, g1.x.ceil() as i32);
            let (y0, y1) = ((g0.y.floor() as i32).div_euclid(step) * step, g1.y.ceil() as i32);
            let mut x = x0;
            while x <= x1 {
                let mut y = y0;
                while y <= y1 {
                    painter.circle_filled(view.s(Pos2::new(x as f32, y as f32)), 1.1, grid());
                    y += step;
                }
                x += step;
            }

            // wire paths: recompute if the layout changed
            let sig = router::signature(core);
            if sig != self.route_sig {
                self.routed = router::route_all(core);
                self.route_sig = sig;
            }
            let ptr_s = ctx.input(|i| i.pointer.latest_pos());
            let ptr_g = ptr_s.map(|p| view.g(p));
            let hover_g = ctx.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p)).map(|p| view.g(p));
            let pin_r = (9.0 / self.zoom).max(0.3);
            let hover_pin = hover_g.and_then(|g| pin_at(core, g, pin_r));
            let hover_comp = if hover_pin.is_none() { hover_g.and_then(|g| comp_at(core, g)) } else { None };
            let hover_wire = if hover_pin.is_none() && hover_comp.is_none() {
                hover_g.and_then(|g| wire_at(core, &self.routed, g, 6.0 / self.zoom))
            } else {
                None
            };
            let placing = matches!(self.tool, Tool::Place(..) | Tool::Block(..));

            // momentary buttons
            let (pressed, released) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released()));
            if pressed && !placing {
                if let Some(id) = hover_comp {
                    if matches!(core.circuit().comp(id).map(|c| c.kind), Some(Kind::Button | Kind::EButton)) {
                        let _ = core.set_on(id, true);
                        self.pressed_button = Some(id);
                    }
                    if let Some(c) = core.circuit().comp(id).filter(|c| c.kind == Kind::Keypad) {
                        if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
                            let g = view.g(p);
                            if let Some(k) = keypad_key_at(g.x - c.x as f32, g.y - c.y as f32) {
                                self.mouse_key = Some((id, k));
                            }
                        }
                    }
                }
            }
            if released {
                self.mouse_key = None;
                if let Some(id) = self.pressed_button.take() {
                    let _ = core.set_on(id, false);
                }
            }

            // drag start
            if resp.drag_started_by(PointerButton::Primary) && !placing {
                let origin = ctx.input(|i| i.pointer.press_origin()).map(|p| view.g(p));
                if let Some(og) = origin {
                    if let Some((pr, pp)) = pin_at(core, og, pin_r) {
                        let dir = pin_geo(core, &pr).map(|g| g.1).unwrap_or(Vec2::X);
                        self.drag = Drag::Wire { from: pr, from_pos: pp, from_dir: dir };
                    } else if let Some(id) = comp_at(core, og) {
                        if !self.selected.contains(&id) {
                            self.selected = vec![id];
                        }
                        let mut orig: Vec<(u32, i32, i32)> = self
                            .selected
                            .iter()
                            .filter_map(|i| core.circuit().comp(*i).map(|c| (c.id, c.x, c.y)))
                            .collect();
                        // moving a breadboard also moves the parts plugged into it
                        for bb in core.circuit().components.iter().filter(|c| c.kind == Kind::Breadboard && self.selected.contains(&c.id)) {
                            let br = comp_rect(core, bb);
                            for c in &core.circuit().components {
                                if c.kind != Kind::Breadboard && !orig.iter().any(|o| o.0 == c.id) && br.contains_rect(comp_rect(core, c)) {
                                    orig.push((c.id, c.x, c.y));
                                }
                            }
                        }
                        self.drag = Drag::Move { origin: og, orig, moved: false };
                    } else {
                        self.drag = Drag::Box { origin: og };
                    }
                }
            }
            if resp.drag_started_by(PointerButton::Secondary) || resp.drag_started_by(PointerButton::Middle) {
                self.drag = Drag::Pan;
            }

            match &mut self.drag {
                Drag::Move { origin, orig, moved } => {
                    if let Some(g) = ptr_g {
                        let d = g - *origin;
                        let (dx, dy) = (d.x.round() as i32, d.y.round() as i32);
                        if (dx, dy) != (0, 0) && !*moved {
                            core.snapshot();
                            *moved = true;
                        }
                        if *moved {
                            for (id, x, y) in orig.iter() {
                                core.move_component(*id, x + dx, y + dy);
                            }
                        }
                    }
                }
                Drag::Pan => self.offset += resp.drag_delta(),
                _ => {}
            }

            if resp.drag_stopped() {
                match std::mem::replace(&mut self.drag, Drag::None) {
                    Drag::Wire { from, .. } => {
                        if let Some(g) = ptr_g {
                            if let Some((to, _)) = pin_at(core, g, pin_r) {
                                if to != from {
                                    match core.add_wire(from, to) {
                                        Ok(_) => {}
                                        Err(e) => self.status = e,
                                    }
                                }
                            }
                        }
                    }
                    Drag::Box { origin } => {
                        if let Some(g) = ptr_g {
                            let r = Rect::from_two_pos(origin, g);
                            self.selected = core
                                .circuit()
                                .components
                                .iter()
                                .filter(|c| r.intersects(comp_rect(core, c)))
                                .map(|c| c.id)
                                .collect();
                            self.selected_wire = None;
                        }
                    }
                    _ => {}
                }
            }

            // clicks
            // a part dragged from the palette and dropped
            if released {
                if let Some(t) = self.pal.drag.take() {
                    match hover_g {
                        Some(g) => {
                            self.place_tool_at(core, t, g);
                            self.tool = Tool::Select;
                        }
                        None => self.tool = Tool::Select,
                    }
                }
            }
            if resp.clicked() {
                if placing {
                    if let Some(g) = hover_g {
                        self.place_tool_at(core, self.tool.clone(), g);
                    }
                } else if let Some(id) = hover_comp {
                    let kind = core.circuit().comp(id).map(|c| c.kind);
                    if matches!(kind, Some(Kind::Switch | Kind::PinIn | Kind::HexIn | Kind::ESwitch)) {
                        core.toggle(id);
                    }
                    self.selected = vec![id];
                    self.selected_wire = None;
                } else if let Some(w) = hover_wire {
                    self.selected_wire = Some(w);
                    self.selected.clear();
                } else {
                    self.selected.clear();
                    self.selected_wire = None;
                }
            }
            if resp.double_clicked() {
                if let Some(id) = hover_comp {
                    if let Some(c) = core.circuit().comp(id) {
                        if c.kind == Kind::Custom {
                            let d = c.def.clone();
                            let _ = core.set_active(Some(d));
                            self.selected.clear();
                        }
                    }
                }
            }
            if resp.secondary_clicked() {
                if placing {
                    self.tool = Tool::Select;
                    self.cv.ctx = None;
                } else if let Some(id) = hover_comp {
                    self.cv.ctx = Some(canvas_tools::CtxTarget::Comp(id));
                } else if let Some(w) = hover_wire {
                    self.cv.ctx = Some(canvas_tools::CtxTarget::Wire(w));
                    self.selected_wire = Some(w);
                    self.selected.clear();
                } else if let Some(g) = hover_g {
                    self.cv.ctx = Some(canvas_tools::CtxTarget::Empty(g));
                }
            }
            resp.context_menu(|ui| self.context_menu_ui(ui, core));

            // ---------- drawing ----------
            let core: &Core = core;
            let time = ctx.input(|i| i.time) as f32;
            let mut animating = false;
            if core.circuit().components.iter().any(|c| c.kind == Kind::Breadboard) {
                let used = plugged_positions(core);
                for c in core.circuit().components.iter().filter(|c| c.kind == Kind::Breadboard) {
                    let hh = hover_pin.as_ref().filter(|(pr, _)| pr.comp == c.id).map(|(pr, _)| pr.pin.as_str());
                    draw_breadboard(&painter, c, &view, self.selected.contains(&c.id), false, &used, hh);
                }
            }
            for w in &core.circuit().wires {
                let Some(gpts) = self.routed.paths.get(&w.id).cloned().or_else(|| wire_pts(core, w)) else { continue };
                let pts: Vec<Pos2> = gpts.iter().map(|p| view.s(*p)).collect();
                let hl = self.selected_wire == Some(w.id) || hover_wire == Some(w.id);
                let width = (self.zoom * 0.1).max(1.4) * if hl { 1.9 } else { 1.0 };
                let cur = core.wire_current(w.id);
                let real = self.cv.real_wires && cur.is_some();
                let col = if self.selected_wire == Some(w.id) {
                    sel()
                } else if real {
                    canvas_tools::jumper_color(core, w)
                } else {
                    match cur {
                        Some(i) if i.abs() > 2e-4 => cur_col(),
                        Some(_) => ewire_idle(),
                        None if core.pin_value(w.a.comp, &w.a.pin) => WIRE_ON,
                        None => WIRE_OFF,
                    }
                };
                if real {
                    // real wire: thin dark edge so it stays readable
                    let edge = if theme::light() { Color32::from_black_alpha(70) } else { Color32::from_rgb(120, 124, 136) };
                    let edge = if canvas_tools::wire_role(core, w) == canvas_tools::Role::Ground || theme::light() { edge } else { Color32::from_black_alpha(110) };
                    painter.add(Shape::line(pts.clone(), Stroke::new(width + 2.0, edge)));
                }
                painter.add(Shape::line(pts.clone(), Stroke::new(width, col)));
                // current animation: conventional current direction (+ to -), not electrons
                if let Some(i) = cur {
                    if i.abs() > 2e-4 {
                        animating = true;
                        let mut path = pts;
                        if i < 0.0 {
                            path.reverse();
                        }
                        let len: f32 = path.windows(2).map(|s| s[0].distance(s[1])).sum();
                        let gap = self.zoom * 0.9;
                        let speed = self.zoom * (0.8 + (i.abs() * 1000.0).log10().clamp(0.0, 4.0) * 0.9);
                        let mut d = (time * speed) % gap;
                        while d < len {
                            if let Some(p) = point_along(&path, d) {
                                painter.circle_filled(p, (self.zoom * 0.09).max(1.6), Color32::from_rgb(225, 248, 255));
                            }
                            d += gap;
                        }
                    }
                }
            }
            if animating {
                ctx.request_repaint();
            }
            // junctions: where branches of the same signal meet
            for (p, wid) in &self.routed.junctions {
                let wobj = core.circuit().wires.iter().find(|w| w.id == *wid);
                let col = match core.wire_current(*wid) {
                    Some(_) if self.cv.real_wires && wobj.is_some() => canvas_tools::jumper_color(core, wobj.unwrap()),
                    Some(i) if i.abs() > 2e-4 => cur_col(),
                    Some(_) => ewire_idle(),
                    None => {
                        let w = core.circuit().wires.iter().find(|w| w.id == *wid);
                        if w.map(|w| core.pin_value(w.a.comp, &w.a.pin)).unwrap_or(false) { WIRE_ON } else { WIRE_OFF }
                    }
                };
                painter.circle_filled(view.s(*p), (self.zoom * 0.16).max(2.6), col);
            }
            let boards: Vec<Rect> = core
                .circuit()
                .components
                .iter()
                .filter(|c| c.kind == Kind::Breadboard)
                .map(|c| comp_rect(core, c))
                .collect();
            for c in core.circuit().components.iter().filter(|c| c.kind != Kind::Breadboard) {
                // part on a breadboard: dark base so it reads well on the light background
                let cr = comp_rect(core, c);
                if boards.iter().any(|b| b.intersects(cr)) {
                    let mut plate = cr.shrink2(Vec2::new(0.15, 0.15));
                    if !c.label.is_empty() || c.kind.boxless() {
                        plate.min.y -= 0.75;
                    }
                    let sr = Rect::from_min_max(view.s(plate.min), view.s(plate.max));
                    painter.rect_filled(sr.translate(Vec2::splat(self.zoom * 0.1)), self.zoom * 0.25, Color32::from_rgba_unmultiplied(0, 0, 0, 60));
                    painter.rect_filled(sr, self.zoom * 0.25, Color32::from_rgba_unmultiplied(24, 26, 32, 235));
                }
                draw_component(
                    &painter,
                    core,
                    c,
                    &view,
                    self.selected.contains(&c.id),
                    hover_comp == Some(c.id),
                    false,
                );
            }
            if let Drag::Wire { from_pos, from_dir, .. } = &self.drag {
                if let Some(p) = ptr_g {
                    let pts: Vec<Pos2> = route(*from_pos, *from_dir, p, -*from_dir).into_iter().map(|p| view.s(p)).collect();
                    painter.add(Shape::line(pts, Stroke::new(2.0_f32, Color32::from_rgb(255, 220, 120))));
                }
            }
            if let Drag::Box { origin } = &self.drag {
                if let Some(p) = ptr_g {
                    let r = Rect::from_two_pos(view.s(*origin), view.s(p));
                    painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 210, 60, 18));
                    painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, sel()));
                }
            }
            if let Tool::Place(kind, def) = &self.tool {
                if let Some(g) = hover_g {
                    let rot = if kind.rotatable() { self.place_rot } else { 0 };
                    let (x, y) = ghost_pos(core, *kind, def, rot, g);
                    let mut temp = Component::new(u32::MAX, *kind, x, y);
                    temp.def = def.clone();
                    temp.rot = rot;
                    draw_component(&painter, core, &temp, &view, false, false, true);
                }
            }
            if let (Tool::Block(name), Some(g)) = (&self.tool, hover_g) {
                self.draw_block_ghost(&painter, core, &view, name, g);
            }
            if let Some((pr, pp)) = &hover_pin {
                if !placing {
                    let sp = view.s(*pp);
                    painter.circle_stroke(sp, self.zoom * 0.32, Stroke::new(2.0_f32, sel()));
                    let mut label = pr.pin.clone();
                    if core.circuit().comp(pr.comp).map(|c| c.kind) == Some(Kind::Breadboard) {
                        if let Some(h) = crate::model::bb_holes().iter().find(|h| h.name == pr.pin) {
                            label = format!("{}  ·  {}", pr.pin, crate::model::bb_strip_name(h.strip));
                            if let Some(v) = core.sim.elec.strip_v(pr.comp, h.strip) {
                                label += &format!("  ·  {}", fmt_si(v, "V"));
                            }
                        }
                    }
                    let galley = painter.layout_no_wrap(label, FontId::proportional(13.0), Color32::WHITE);
                    let tr = Rect::from_center_size(
                        sp - Vec2::new(0.0, self.zoom * 0.45 + galley.size().y / 2.0 + 3.0),
                        galley.size() + Vec2::new(10.0, 4.0),
                    );
                    painter.rect_filled(tr, 4.0, Color32::from_rgba_unmultiplied(16, 18, 24, 225));
                    painter.galley(tr.min + Vec2::new(5.0, 2.0), galley, Color32::WHITE);
                }
            }
            if let (Some(id), Some(hp)) = (hover_comp, ptr_s) {
                if let (Some(c), Some(rd)) = (core.circuit().comp(id), core.reading(id)) {
                    let mut lines = vec![t(c.kind.name_tr()).to_string()];
                    match c.kind {
                        Kind::Relay => {
                            lines.push(tf!("coil: {v}  {i}", v = fmt_si(rd.v, "V"), i = fmt_si(rd.i.abs(), "A")));
                            lines.push(if rd.on { t("contact: CLOSED").into() } else { t("contact: open").into() });
                        }
                        Kind::Probe => lines.push(tf!("voltage: {v}", v = fmt_si(rd.v, "V"))),
                        _ => {
                            lines.push(tf!("voltage: {v}", v = fmt_si(rd.v.abs(), "V")));
                            lines.push(tf!("current: {v}", v = fmt_si(rd.i.abs(), "A")));
                            if matches!(c.kind, Kind::Bulb | Kind::Resistor | Kind::Led | Kind::Diode) {
                                lines.push(tf!("power: {v}", v = fmt_si((rd.v * rd.i).abs(), "W")));
                            }
                        }
                    }
                    let t = lines.join("\n");
                    let galley = painter.layout_no_wrap(t, FontId::monospace(12.0), Color32::from_rgb(220, 240, 255));
                    let tr = Rect::from_min_size(hp + Vec2::new(16.0, 16.0), galley.size() + Vec2::splat(12.0));
                    painter.rect_filled(tr, 5.0, Color32::from_rgba_unmultiplied(12, 18, 28, 235));
                    painter.rect_stroke(tr, 5.0, Stroke::new(1.0_f32, cur_col()));
                    painter.galley(tr.min + Vec2::splat(6.0), galley, Color32::WHITE);
                }
            }
            // wire info
            if let (Some(wid), Some(hp), true) = (hover_wire, ptr_s, matches!(self.drag, Drag::None) && !placing) {
                if let Some(w) = core.circuit().wires.iter().find(|w| w.id == wid) {
                    let t = canvas_tools::wire_info(core, w);
                    let galley = painter.layout_no_wrap(t, FontId::proportional(12.5), Color32::from_rgb(225, 232, 245));
                    let tr = Rect::from_min_size(hp + Vec2::new(16.0, 16.0), galley.size() + Vec2::splat(12.0));
                    let edge = if self.cv.real_wires && core.wire_current(wid).is_some() { canvas_tools::jumper_color(core, w) } else { cur_col() };
                    painter.rect_filled(tr, 5.0, Color32::from_rgba_unmultiplied(12, 18, 28, 235));
                    painter.rect_stroke(tr, 5.0, Stroke::new(1.5_f32, edge));
                    painter.galley(tr.min + Vec2::splat(6.0), galley, Color32::WHITE);
                }
            }
            self.canvas_overlay(ui, core, rect);
            if core.sim.elec.short {
                painter.text(
                    rect.center_top() + Vec2::new(0.0, 34.0),
                    Align2::CENTER_TOP,
                    t("⚠ SHORT CIRCUIT! There is no resistance between the battery terminals, so a huge current is flowing."),
                    FontId::proportional(16.0),
                    Color32::from_rgb(255, 90, 60),
                );
            }
            if let Some(n) = &core.active {
                painter.text(
                    rect.center_top() + Vec2::new(0.0, 10.0),
                    Align2::CENTER_TOP,
                    tf!("You are editing the inside of component '{n}'", n = n.as_str()),
                    FontId::proportional(15.0),
                    theme::ai(),
                );
            }
            if let Some(e) = &core.sim.error {
                painter.text(
                    rect.left_top() + Vec2::new(12.0, 12.0),
                    Align2::LEFT_TOP,
                    tf!("Error: {e}", e = e.to_string()),
                    FontId::proportional(15.0),
                    Color32::from_rgb(255, 120, 80),
                );
            }
        });
    }
}
