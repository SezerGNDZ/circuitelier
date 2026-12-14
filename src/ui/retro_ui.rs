//! The retro computer in the window: the TV picture, full-screen play mode, loading ROMs.

use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Rect, RichText, Vec2};

use super::App;
use crate::engine::Core;
use crate::i18n::t;
use crate::model::Kind;
use crate::retro::{gamepad, vdp};

/// Full-screen play state.
#[derive(Default)]
pub struct PlayState {
    /// TV being played (None = not playing).
    pub tv: Option<u32>,
    /// running / ticks per second before playing
    restore: (bool, f32),
    started: f64,
}

/// The picture of a TV wired to a video chip, as a texture (updated once per video frame).
pub fn tv_texture(ctx: &egui::Context, core: &Core, tv: u32) -> Option<egui::TextureHandle> {
    let con = core.sim.console.as_ref()?;
    if !con.tvs.contains(&tv) {
        return None;
    }
    let vd = con.vdp()?;
    let id = egui::Id::new(("tv_texture", tv));
    let cached: Option<(u64, egui::TextureHandle)> = ctx.data(|d| d.get_temp(id));
    if let Some((f, h)) = &cached {
        if *f == vd.frames {
            return Some(h.clone());
        }
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([vdp::W, vdp::H], &vd.rgba());
    let h = match cached {
        Some((_, mut h)) => {
            h.set(img, egui::TextureOptions::NEAREST);
            h
        }
        None => ctx.load_texture(format!("tv{tv}"), img, egui::TextureOptions::NEAREST),
    };
    ctx.data_mut(|d| d.insert_temp(id, (vd.frames, h.clone())));
    Some(h)
}

/// Draws the TV screen inside its body.
pub fn draw_tv(painter: &egui::Painter, core: &Core, id: u32, body: Rect, z: f32, ghost: bool) {
    let screen = Rect::from_min_size(body.min + Vec2::new(z * 1.2, z * 0.8), Vec2::new(body.width() - z * 2.0, body.height() - z * 2.4));
    painter.rect_filled(screen.expand(z * 0.2), z * 0.5, Color32::from_rgb(28, 28, 32));
    match (!ghost).then(|| tv_texture(painter.ctx(), core, id)).flatten() {
        Some(tex) => {
            painter.image(tex.id(), screen, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            painter.rect_filled(screen, z * 0.3, Color32::from_rgb(18, 20, 24));
            painter.text(screen.center(), Align2::CENTER_CENTER, t("NO SIGNAL"), FontId::monospace((z * 0.7).max(6.0)), Color32::from_rgb(90, 96, 110));
        }
    }
    // the knob row under the screen
    for k in 0..2 {
        painter.circle_filled(Pos2::new(body.right() - z * (1.4 + k as f32 * 1.1), body.bottom() - z * 0.8), z * 0.35, Color32::from_rgb(70, 72, 80));
    }
}

impl App {
    /// Starts full-screen play on a TV (the first TV with a picture if None).
    pub fn start_play(&mut self, ctx: &egui::Context, core: &mut Core, tv: Option<u32>) {
        let tv = tv.or_else(|| core.sim.console.as_ref().and_then(|c| c.tvs.first().copied()));
        let Some(tv) = tv else {
            self.status = t("No TV is wired to a TMS9918A video chip (TV VIDEO to COMVID).").into();
            return;
        };
        self.play = PlayState { tv: Some(tv), restore: (core.running, core.tps), started: ctx.input(|i| i.time) };
        core.running = true;
        core.tps = 60.0;
        crate::retro::console::speed::set(0.0);
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
    }

    fn stop_play(&mut self, ctx: &egui::Context, core: &mut Core) {
        let (running, tps) = self.play.restore;
        self.play.tv = None;
        core.running = running;
        core.tps = tps;
        gamepad::set_keyboard(0);
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }

    /// Full-screen play: only the picture, keyboard as a joystick. Esc (or F11) leaves.
    pub fn play_ui(&mut self, ctx: &egui::Context, core: &mut Core) {
        let Some(tv) = self.play.tv else { return };
        let (exit, mask) = ctx.input(|i| {
            let d = |k: Key| i.key_down(k);
            let mut m = 0;
            for (keys, bit) in [
                (&[Key::ArrowUp][..], gamepad::UP),
                (&[Key::ArrowDown], gamepad::DOWN),
                (&[Key::ArrowLeft], gamepad::LEFT),
                (&[Key::ArrowRight], gamepad::RIGHT),
                (&[Key::Z, Key::Space], gamepad::A),
                (&[Key::X], gamepad::B),
                (&[Key::A], gamepad::X),
                (&[Key::S], gamepad::Y),
                (&[Key::Enter], gamepad::START),
                (&[Key::Backspace], gamepad::BACK),
            ] {
                if keys.iter().any(|k| d(*k)) {
                    m |= bit;
                }
            }
            (i.key_pressed(Key::Escape) || i.key_pressed(Key::F11), m)
        });
        gamepad::set_keyboard(mask);
        if exit || core.circuit().comp(tv).is_none() {
            self.stop_play(ctx, core);
            return;
        }
        ctx.request_repaint();
        let now = ctx.input(|i| i.time);
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx, |ui| {
            let area = ui.max_rect();
            // 4:3 picture, as big as fits
            let w = area.width().min(area.height() * 4.0 / 3.0);
            let rect = Rect::from_center_size(area.center(), Vec2::new(w, w * 3.0 / 4.0));
            match tv_texture(ctx, core, tv) {
                Some(tex) => {
                    ui.painter().image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
                None => {
                    ui.painter().text(area.center(), Align2::CENTER_CENTER, t("NO SIGNAL"), FontId::monospace(40.0), Color32::from_rgb(90, 96, 110));
                }
            }
            // help for the first seconds, then only while the mouse moves
            let moving = ui.input(|i| i.pointer.velocity().length() > 1.0);
            if now - self.play.started < 4.0 || moving {
                let pad = if gamepad::connected() { t("Xbox controller connected") } else { t("No controller: keyboard") };
                let help = format!("{pad}  ·  {}  ·  Esc: {}", t("Arrows move · Z/Space = A · X = B · Enter = START"), t("leave"));
                let p = Pos2::new(area.center().x, area.bottom() - 24.0);
                let g = ui.painter().layout_no_wrap(help, FontId::proportional(15.0), Color32::from_rgb(220, 224, 236));
                ui.painter().rect_filled(Rect::from_center_size(p, g.size() + Vec2::new(24.0, 12.0)), 8.0, Color32::from_black_alpha(170));
                ui.painter().galley(p - g.size() / 2.0, g, Color32::WHITE);
                ctx.request_repaint();
            }
        });
    }

    /// Inspector rows of the retro parts.
    pub fn retro_inspector(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, core: &mut Core, id: u32, kind: Kind) {
        match kind {
            Kind::Eprom => {
                let size = core.sim.console.as_ref().and_then(|c| c.memory(id)).map(|m| m.len()).unwrap_or(0);
                ui.label(if size > 0 { tf!("Contents: {n} bytes", n = size) } else { t("Empty (no ROM burned)").into() });
                if ui.button(t("📂 Burn a ROM file…")).clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("ROM", &["sg", "sc", "bin", "rom"]).pick_file() {
                        match std::fs::read(&path) {
                            Ok(b) if !b.is_empty() && b.len() <= 0x10000 => {
                                core.snapshot();
                                core.set_data(id, &format!("b64:{}", crate::retro::b64_encode(&b)));
                                core.reset_sim();
                                self.status = tf!("Burned {n} bytes into the EPROM.", n = b.len());
                            }
                            Ok(b) => self.status = tf!("The file is {n} bytes; the EPROM holds at most 65536.", n = b.len()),
                            Err(e) => self.status = tf!("Couldn't read the file: {e}", e = e.to_string()),
                        }
                    }
                }
            }
            Kind::Tv => {
                let ok = core.sim.console.as_ref().is_some_and(|c| c.tvs.contains(&id));
                if ui.add_enabled(ok, egui::Button::new(RichText::new(t("▶ Play full screen (F11)")).strong())).clicked() {
                    self.start_play(ctx, core, Some(id));
                }
                if !ok {
                    ui.small(t("Wire VIDEO to the COMVID pin of a TMS9918A."));
                }
            }
            Kind::Gamepad => {
                ui.label(if gamepad::connected() { t("🎮 Xbox controller connected") } else { t("No Xbox controller found: keyboard in full-screen play") });
            }
            Kind::Z80 => {
                if let Some(con) = &core.sim.console {
                    ui.label(RichText::new(t("Memory map from the wiring:")).strong());
                    for l in con.map.iter().take(40) {
                        ui.label(RichText::new(l).monospace().small());
                    }
                    for n in &con.notes {
                        ui.colored_label(if n.error { Color32::from_rgb(255, 110, 90) } else { Color32::from_rgb(240, 190, 90) }, &n.msg);
                    }
                    ui.label(RichText::new(format!("PC {:04X}  ·  {:.3} MHz", con.cpu.pc, con.cpu_hz / 1e6)).monospace().small());
                    ui.separator();
                    speed_controls(ui, core.running);
                }
            }
            _ => {}
        }
    }
}

/// Zoom (pixels per grid unit) from which a 74HC chip shows the gates inside it.
pub const INSIDE_ZOOM: f32 = 40.0;

/// Draws the gates inside a 74HC chip with live values. `a`: alpha.
pub fn draw_internals(painter: &egui::Painter, core: &Core, c: &crate::model::Component, lay: &crate::model::Layout, body: Rect, z: f32, a: u8) {
    use crate::retro::internals::{internal, GOp, Src};
    let Some(int) = internal(c.kind) else { return };
    let (ins, _) = crate::retro::chips::dip_io(c.kind);
    let x: Vec<bool> = ins.iter().map(|n| core.pin_value(c.id, n)).collect();
    let mut nodes = Vec::new();
    int.eval(&x, &mut nodes);
    let al = |col: Color32| Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), a);
    let on_col = al(super::WIRE_ON);
    let off_col = al(Color32::from_rgb(105, 112, 132));
    let col = |v: bool| if v { on_col } else { off_col };
    let lw = (z * 0.035).max(1.2);
    // the silicon
    painter.rect_filled(body.shrink(z * 0.55), z * 0.15, al(Color32::from_rgb(30, 33, 42)));
    let to_s = |gx: f32, gy: f32| body.min + Vec2::new(gx, gy) * z;
    let pin_pos = |name: &str| lay.pins.iter().find(|p| p.name == name).map(|p| (to_s(p.dx, p.dy), if p.dx < lay.w / 2.0 { 1.0 } else { -1.0 }));
    // geometry of a gate in its unit square
    let in_u = |op: GOp| match op {
        GOp::Or | GOp::Nor => 0.24,
        _ => 0.2,
    };
    let out_u = |op: GOp| match op {
        GOp::And => 0.82,
        GOp::Nand => 0.86,
        GOp::Or => 0.86,
        GOp::Nor => 0.88,
        GOp::Not => 0.84,
        GOp::Buf3 => 0.8,
    };
    let local = |g: &crate::retro::internals::IGate, u: f32, v: f32| to_s(g.x + (u - 0.5) * g.face * g.size, g.y + (v - 0.5) * g.size);
    let in_v = |n: usize, i: usize| if n <= 1 { 0.5 } else { 0.3 + 0.4 * i as f32 / (n - 1) as f32 };
    let curve = |p0: Pos2, d0: Vec2, p3: Pos2, d3: Vec2, color: Color32| {
        let k = ((p3 - p0).length() * 0.45).clamp(z * 0.25, z * 2.0);
        let (p1, p2) = (p0 + d0 * k, p3 - d3 * k);
        let pts: Vec<Pos2> = (0..=18)
            .map(|i| {
                let t = i as f32 / 18.0;
                let u = 1.0 - t;
                (p0.to_vec2() * (u * u * u) + p1.to_vec2() * (3.0 * u * u * t) + p2.to_vec2() * (3.0 * u * t * t) + p3.to_vec2() * (t * t * t)).to_pos2()
            })
            .collect();
        painter.add(egui::Shape::line(pts, egui::Stroke::new(lw, color)));
    };
    let src_point = |s: &Src| -> (Pos2, Vec2, bool) {
        match *s {
            Src::Pin(i) => {
                let (p, dir) = pin_pos(ins[i]).unwrap_or((body.center(), 1.0));
                (p, Vec2::new(dir, 0.0), x[i])
            }
            Src::Gate(j) => {
                let g = &int.gates[j];
                (local(g, 0.98, 0.5), Vec2::new(g.face, 0.0), nodes[j])
            }
        }
    };
    // wires into every gate input
    for g in &int.gates {
        let n = if g.op == GOp::Buf3 { 1 } else { g.ins.len() };
        for (i, s) in g.ins.iter().enumerate() {
            let (p0, d0, v) = src_point(s);
            if g.op == GOp::Buf3 && i == 1 {
                // enable comes in from above
                let top = local(g, 0.47, 0.0);
                curve(p0, d0, top, Vec2::new(0.0, 1.0), col(v));
                painter.line_segment([top, local(g, 0.47, 0.34)], egui::Stroke::new(lw, col(v)));
                continue;
            }
            let end = local(g, 0.04, in_v(n, i));
            curve(p0, d0, end, Vec2::new(g.face, 0.0), col(v));
            painter.line_segment([end, local(g, in_u(g.op), in_v(n, i))], egui::Stroke::new(lw, col(v)));
        }
    }
    // gate outputs to the output pins
    let (_, outs) = crate::retro::chips::dip_io(c.kind);
    for &(o, gi) in &int.outs {
        let g = &int.gates[gi];
        if let Some((p, dir)) = pin_pos(outs[o]) {
            curve(local(g, 0.98, 0.5), Vec2::new(g.face, 0.0), p, Vec2::new(-dir, 0.0), col(nodes[gi]));
        }
    }
    // the gates on top
    for (gi, g) in int.gates.iter().enumerate() {
        let v = nodes[gi];
        painter.line_segment([local(g, out_u(g.op), 0.5), local(g, 0.98, 0.5)], egui::Stroke::new(lw, col(v)));
        let kind = match g.op {
            GOp::Not => Kind::Not,
            GOp::And => Kind::And,
            GOp::Nand => Kind::Nand,
            GOp::Or => Kind::Or,
            GOp::Nor => Kind::Nor,
            GOp::Buf3 => Kind::Buf,
        };
        let (gx, gy, f, s) = (g.x, g.y, g.face, g.size);
        // fill the body so wires passing behind don't show through
        let fill = egui::Shape::rect_filled(Rect::from_center_size(to_s(gx, gy), Vec2::splat(s * z * 0.5)), 0.0, al(Color32::from_rgb(30, 33, 42)));
        painter.add(fill);
        let pen = crate::icons::Pen::new(painter, move |u, w| body.min + Vec2::new(gx + (u - 0.5) * f * s, gy + (w - 0.5) * s) * z, s * z, egui::Stroke::new(lw * 1.3, col(v)));
        crate::icons::draw_with(&pen, kind);
    }
}

/// Zoomed in on the Z80: its registers, flags, the instructions it is running and its bus.
pub fn draw_z80_inside(painter: &egui::Painter, core: &Core, c: &crate::model::Component, body: Rect, z: f32, a: u8) {
    use crate::retro::console::speed;
    use crate::retro::disasm::disasm;
    let al = |col: Color32| Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), a);
    let to_s = |gx: f32, gy: f32| body.min + Vec2::new(gx, gy) * z;
    let panel = Rect::from_min_max(to_s(1.85, 0.55), to_s(body.width() / z - 1.85, body.height() / z - 0.55));
    painter.rect_filled(panel, z * 0.15, al(Color32::from_rgb(24, 27, 36)));
    let Some(con) = core.sim.console.as_ref().filter(|con| con.z80_id == c.id) else {
        painter.text(panel.center(), Align2::CENTER_CENTER, t("Not running"), FontId::proportional(z * 0.32), al(Color32::GRAY));
        return;
    };
    let cpu = &con.cpu;
    let mono = |s: f32| FontId::monospace(z * s);
    let txt = al(Color32::from_rgb(214, 220, 236));
    let dim = al(Color32::from_rgb(120, 128, 150));
    let on = al(super::WIRE_ON);
    let off = al(Color32::from_rgb(70, 60, 64));
    let accent = al(Color32::from_rgb(255, 170, 90));
    let x0 = panel.left() + z * 0.25;
    let w = panel.width() - z * 0.5;
    let mut y = panel.top() + z * 0.2;
    let block = |y0: f32, y1: f32, title: &str| {
        let r = Rect::from_min_max(Pos2::new(x0 - z * 0.1, y0), Pos2::new(x0 + w + z * 0.1, y1));
        painter.rect_stroke(r, z * 0.1, egui::Stroke::new((z * 0.03).max(1.0), al(Color32::from_rgb(70, 78, 100))));
        painter.text(Pos2::new(x0, y0 + z * 0.08), Align2::LEFT_TOP, title, FontId::proportional(z * 0.24), accent);
    };
    let lamp = |p: Pos2, v: bool| {
        painter.circle_filled(p, z * 0.11, if v { on } else { off });
    };
    let row = z * 0.36;

    // registers
    let h = row * 6.0 + z * 0.45;
    block(y, y + h, t("Registers"));
    let mut ry = y + z * 0.42;
    let regs = [
        format!("A  {:02X}    F  {:02X}", cpu.a, cpu.f),
        format!("B  {:02X}    C  {:02X}", cpu.b, cpu.c),
        format!("D  {:02X}    E  {:02X}", cpu.d, cpu.e),
        format!("H  {:02X}    L  {:02X}", cpu.h, cpu.l),
        format!("IX {:04X}  IY {:04X}", cpu.ix, cpu.iy),
        format!("SP {:04X}  PC {:04X}", cpu.sp, cpu.pc),
    ];
    for r in &regs {
        painter.text(Pos2::new(x0 + z * 0.1, ry), Align2::LEFT_TOP, r, mono(0.27), txt);
        ry += row;
    }
    y += h + z * 0.2;

    // flags
    let h = z * 0.95;
    block(y, y + h, t("Flags"));
    for (i, (name, bit)) in [("S", 7), ("Z", 6), ("H", 4), ("P/V", 2), ("N", 1), ("C", 0)].iter().enumerate() {
        let cx = x0 + w * (i as f32 + 0.5) / 6.0;
        lamp(Pos2::new(cx, y + z * 0.5), cpu.f >> bit & 1 == 1);
        painter.text(Pos2::new(cx, y + z * 0.66), Align2::CENTER_TOP, *name, mono(0.17), dim);
    }
    y += h + z * 0.2;

    // instructions: the last ones run, then the one at PC and the next ones
    let lines = 7;
    let h = row * lines as f32 + z * 0.45;
    block(y, y + h, t("Instruction decoder"));
    let peek = |a: u16| con.peek(a);
    let mut ly = y + z * 0.42;
    let hist = con.history();
    let past: Vec<u16> = hist.iter().rev().skip(1).take(3).rev().copied().collect();
    for &pc in &past {
        let (s, _) = disasm(&peek, pc);
        painter.text(Pos2::new(x0 + z * 0.1, ly), Align2::LEFT_TOP, format!("  {pc:04X} {s}"), mono(0.25), dim);
        ly += row;
    }
    let mut pc = cpu.pc;
    for k in 0..(lines - past.len()) {
        let (s, n) = disasm(&peek, pc);
        let (col, mark) = if k == 0 { (on, "▶") } else { (txt, " ") };
        if k == 0 {
            painter.rect_filled(Rect::from_min_size(Pos2::new(x0, ly - z * 0.03), Vec2::new(w, row)), z * 0.05, al(Color32::from_rgb(60, 32, 30)));
        }
        painter.text(Pos2::new(x0 + z * 0.1, ly), Align2::LEFT_TOP, format!("{mark} {pc:04X} {s}"), mono(0.25), col);
        ly += row;
        pc = pc.wrapping_add(n);
    }
    y += h + z * 0.2;

    // the bus: address and data lines of the last cycle, then the last few cycles
    let log = con.bus_log();
    let last = log.last().copied().unwrap_or_default();
    let cycles = 5;
    let h = z * 1.75 + row * cycles as f32;
    block(y, y + h, t("Bus"));
    let by = y + z * 0.62;
    for b in 0..16 {
        lamp(Pos2::new(x0 + w * (b as f32 + 0.5) / 16.0 * 0.78, by), last.addr >> (15 - b) & 1 == 1);
    }
    painter.text(Pos2::new(x0 + w, by), Align2::RIGHT_CENTER, format!("A {:04X}", last.addr), mono(0.24), txt);
    let dy = by + z * 0.42;
    for b in 0..8 {
        lamp(Pos2::new(x0 + w * (b as f32 + 0.5) / 16.0 * 0.78, dy), last.val >> (7 - b) & 1 == 1);
    }
    painter.text(Pos2::new(x0 + w, dy), Align2::RIGHT_CENTER, format!("D {:02X}", last.val), mono(0.24), txt);
    let mut ly = dy + z * 0.32;
    let kinds = [t("read"), t("write"), t("in"), t("out")];
    for cy in log.iter().rev().take(cycles) {
        let arrow = if cy.kind % 2 == 0 { "→" } else { "←" };
        let addr = if cy.kind >= 2 { format!("{:02X}", cy.addr & 0xFF) } else { format!("{:04X}", cy.addr) };
        let name: String = con.dev_name(cy.dev).chars().take(14).collect();
        painter.text(Pos2::new(x0 + z * 0.1, ly), Align2::LEFT_TOP, format!("{:<6}{addr:>4} {arrow} {:02X} {name}", kinds[cy.kind as usize & 3], cy.val), mono(0.22), if cy.kind % 2 == 1 { accent } else { txt });
        ly += row;
    }
    y += h + z * 0.2;

    // speed
    let ips = speed::get();
    let s = if ips == 0.0 {
        t("Full speed").to_string()
    } else if ips > 0.0 {
        crate::tf!("Slow motion: {n} instructions/s", n = ips as u32)
    } else {
        t("Paused: one instruction per step").to_string()
    };
    if y < panel.bottom() - z * 0.3 {
        painter.text(Pos2::new(panel.center().x, y + z * 0.05), Align2::CENTER_TOP, s, FontId::proportional(z * 0.24), if ips == 0.0 { dim } else { accent });
    }
}

/// Speed buttons of the CPU (inspector).
pub fn speed_controls(ui: &mut egui::Ui, running: bool) {
    ui.push_id("z80_speed", |ui| speed_controls_inner(ui, running));
}

fn speed_controls_inner(ui: &mut egui::Ui, running: bool) {
    use crate::retro::console::speed;
    let ips = speed::get();
    ui.label(RichText::new(t("Microscope: zoom in on the Z80 to watch it work.")).small());
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(ips == 0.0, t("▶ Full speed")).clicked() {
            speed::set(0.0);
        }
        if ui.selectable_label(ips < 0.0, t("⏸ Pause CPU")).clicked() {
            speed::set(-1.0);
        }
        if ui.add_enabled(ips < 0.0, egui::Button::new(t("⏭ Step"))).on_hover_text(t("Runs one instruction")).clicked() {
            speed::step();
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Slow motion:"));
        for n in [1.0, 4.0, 20.0, 100.0, 1000.0] {
            if ui.selectable_label(ips == n, format!("{n}/s")).clicked() {
                speed::set(n);
            }
        }
    });
    if !running && ips != 0.0 {
        ui.colored_label(Color32::from_rgb(240, 190, 90), t("Start the simulation to step the CPU."));
    }
}
