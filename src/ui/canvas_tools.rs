//! Canvas helpers: realistic wire colors, wire info, right-click menu,
//! copy / paste / duplicate, zoom buttons and the minimap.

use super::*;
use crate::i18n::t;
use crate::library;

/// What was right-clicked.
#[derive(Clone, Copy, PartialEq)]
pub enum CtxTarget {
    Comp(u32),
    Wire(u32),
    Empty(Pos2),
}

#[derive(Default)]
pub struct CanvasState {
    /// Parts copied to the clipboard and where they were copied from.
    pub clip: Option<(library::Block, i32, i32)>,
    pub paste_n: i32,
    pub ctx: Option<CtxTarget>,
    /// Are wires drawn in real jumper wire colors (or colored by current)?
    pub real_wires: bool,
    pub minimap: bool,
    /// Fit the circuit on the next frame.
    pub fit_next: bool,
}

impl CanvasState {
    pub fn load() -> Self {
        Self {
            real_wires: theme::setting_or_old("real_wire_colors", "gercek_kablo").and_then(|v| v.as_bool()).unwrap_or(true),
            minimap: theme::setting_or_old("minimap", "mini_harita").and_then(|v| v.as_bool()).unwrap_or(true),
            ..Default::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    Ground,
    Power,
    Signal,
}

fn pin_role(core: &Core, r: &PinRef) -> Option<Role> {
    let kind = core.circuit().comp(r.comp).map(|c| c.kind)?;
    let p = r.pin.as_str();
    if kind == Kind::Breadboard {
        if p.starts_with("B-") || p.starts_with("T-") {
            return Some(Role::Ground);
        }
        if p.starts_with("B+") || p.starts_with("T+") {
            return Some(Role::Power);
        }
        return None;
    }
    match p {
        "GND" | "GND2" | "VSS" => Some(Role::Ground),
        "-" if matches!(kind, Kind::Battery) => Some(Role::Ground),
        "5V" | "3V3" | "VCC" | "VDD" | "V+" => Some(Role::Power),
        "+" if matches!(kind, Kind::Battery) => Some(Role::Power),
        _ => None,
    }
}

/// The wire's role: ground, power or signal.
pub fn wire_role(core: &Core, w: &Wire) -> Role {
    let (a, b) = (pin_role(core, &w.a), pin_role(core, &w.b));
    match (a, b) {
        (Some(Role::Ground), _) | (_, Some(Role::Ground)) => Role::Ground,
        (Some(Role::Power), _) | (_, Some(Role::Power)) => Role::Power,
        _ => Role::Signal,
    }
}

/// Real jumper wire color: ground black, power red, signals in various colors.
pub fn jumper_color(core: &Core, w: &Wire) -> Color32 {
    let light = theme::light();
    match wire_role(core, w) {
        Role::Ground => if light { Color32::from_rgb(40, 42, 48) } else { Color32::from_rgb(64, 66, 74) },
        Role::Power => Color32::from_rgb(226, 54, 48),
        Role::Signal => {
            // wires going to the same Arduino pin get the same color
            let key = [&w.a, &w.b]
                .iter()
                .find(|r| core.circuit().comp(r.comp).is_some_and(|c| c.kind == Kind::Arduino))
                .map(|r| r.pin.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)))
                .unwrap_or(w.id.wrapping_mul(2654435761));
            const SIG: [(u8, u8, u8); 6] = [(240, 196, 40), (60, 180, 90), (50, 130, 240), (250, 140, 40), (170, 100, 240), (40, 190, 200)];
            let (r, g, b) = SIG[(key % SIG.len() as u32) as usize];
            Color32::from_rgb(r, g, b)
        }
    }
}

/// Short description of a wire: ends, voltage, current.
pub fn wire_info(core: &Core, w: &Wire) -> String {
    let end = |r: &PinRef| {
        let c = core.circuit().comp(r.comp);
        let name = c.map(|c| if c.label.is_empty() { c.kind.name_tr().to_string() } else { c.label.clone() }).unwrap_or_default();
        format!("{name} {}", r.pin)
    };
    let mut s = format!("{}  →  {}", end(&w.a), end(&w.b));
    let role = match wire_role(core, w) {
        Role::Ground => t("ground (GND)"),
        Role::Power => t("power"),
        Role::Signal => t("signal"),
    };
    s += &format!("\n{role}");
    if core.active.is_none() {
        if let Some((va, vb)) = core.sim.wire_v(w.id) {
            if (va - vb).abs() < 0.01 {
                s += &format!("  ·  {}", fmt_si(va, "V"));
            } else {
                s += &format!("  ·  {} / {}", fmt_si(va, "V"), fmt_si(vb, "V"));
            }
        }
        if let Some(i) = core.wire_current(w.id) {
            s += &format!("  ·  {}", if i.abs() > 2e-6 { fmt_si(i.abs(), "A") } else { t("no current").into() });
        } else {
            s += &tf!("  ·  logic {v}", v = core.pin_value(w.a.comp, &w.a.pin) as u8);
        }
    }
    s
}

impl App {
    pub(super) fn copy_selection(&mut self, core: &Core) -> bool {
        if self.selected.is_empty() {
            return false;
        }
        match library::block_from(core, &self.selected, "pano", "", "") {
            Ok(b) => {
                let circ = core.circuit();
                let sel: Vec<&Component> = circ.components.iter().filter(|c| self.selected.contains(&c.id)).collect();
                let x = sel.iter().map(|c| c.x).min().unwrap_or(0);
                let y = sel.iter().map(|c| c.y).min().unwrap_or(0);
                self.cv.clip = Some((b, x, y));
                self.cv.paste_n = 0;
                // put some text on the system clipboard too, so the Ctrl+V event arrives
                self.clip_text = Some(tf!("Circuitelier: {n} parts", n = self.selected.len()));
                self.status = tf!("{n} parts copied. Paste with Ctrl+V.", n = self.selected.len());
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    /// Pastes the clipboard: at the mouse if it is over the canvas, otherwise slightly offset.
    pub(super) fn paste(&mut self, core: &mut Core, at: Option<Pos2>) {
        let Some((b, x0, y0)) = self.cv.clip.clone() else {
            self.status = t("Clipboard is empty: select parts first, then press Ctrl+C.").into();
            return;
        };
        let (x, y) = match at {
            Some(g) => gallery_origin(core, &b, g),
            None => {
                self.cv.paste_n += 1;
                (x0 + 2 * self.cv.paste_n, y0 + 2 * self.cv.paste_n)
            }
        };
        match library::place_block(core, &b, x, y, false) {
            Ok(p) => {
                self.selected = p.ids.iter().map(|x| x.1).collect();
                self.selected_wire = None;
                self.status = tf!("{n} parts pasted.", n = p.ids.len());
            }
            Err(e) => self.status = e,
        }
    }

    pub(super) fn duplicate_selection(&mut self, core: &mut Core) {
        let keep = self.cv.clip.take();
        if self.copy_selection(core) {
            self.paste(core, None);
        }
        if keep.is_some() {
            self.cv.clip = keep;
        }
    }

    pub(super) fn select_all(&mut self, core: &Core) {
        self.selected = core.circuit().components.iter().map(|c| c.id).collect();
        self.selected_wire = None;
    }

    /// Contents of the right-click menu.
    pub(super) fn context_menu_ui(&mut self, ui: &mut egui::Ui, core: &mut Core) {
        ui.set_min_width(190.0);
        let item = |ui: &mut egui::Ui, text: &str, key: &str| -> bool {
            let r = ui.add(egui::Button::new(text).shortcut_text(key).min_size(Vec2::new(180.0, 0.0)));
            if r.clicked() {
                ui.close_menu();
            }
            r.clicked()
        };
        match self.cv.ctx {
            Some(CtxTarget::Comp(id)) => {
                let Some(c) = core.circuit().comp(id).cloned() else { return };
                if !self.selected.contains(&id) {
                    self.selected = vec![id];
                    self.selected_wire = None;
                }
                let n = self.selected.len();
                let title = if n > 1 { tf!("{n} parts", n) } else if c.label.is_empty() { c.kind.name_tr().to_string() } else { c.label.clone() };
                ui.label(RichText::new(title).strong());
                ui.separator();
                if c.kind == Kind::Custom && n == 1 && item(ui, t("Open inside"), t("double-click")) {
                    let _ = core.set_active(Some(c.def.clone()));
                    self.selected.clear();
                    return;
                }
                if c.kind.rotatable() && item(ui, t("Rotate"), "R") {
                    core.rotate(&self.selected.clone());
                }
                if item(ui, t("Copy"), "Ctrl+C") {
                    self.copy_selection(core);
                }
                if item(ui, t("Duplicate"), "Ctrl+D") {
                    self.duplicate_selection(core);
                }
                if item(ui, t("Save as block…"), "") {
                    let has_code = self.block_arduino(core).is_some();
                    self.gal.save_block = Some((String::new(), String::new(), has_code));
                }
                ui.separator();
                if item(ui, t("Delete"), "Delete") {
                    let ids = self.selected.clone();
                    core.remove_components(&ids);
                    self.selected.clear();
                }
            }
            Some(CtxTarget::Wire(w)) => {
                if let Some(wire) = core.circuit().wires.iter().find(|x| x.id == w).cloned() {
                    ui.label(RichText::new(wire_info(core, &wire)).small());
                    ui.separator();
                }
                if item(ui, t("Delete wire"), "Delete") {
                    core.remove_wire(w);
                    self.selected_wire = None;
                }
            }
            Some(CtxTarget::Empty(g)) => {
                let can_paste = self.cv.clip.is_some();
                if ui.add_enabled(can_paste, egui::Button::new(t("Paste here")).shortcut_text("Ctrl+V").min_size(Vec2::new(180.0, 0.0))).clicked() {
                    self.paste(core, Some(g));
                    ui.close_menu();
                }
                if item(ui, t("Select all"), "Ctrl+A") {
                    self.select_all(core);
                }
                if item(ui, t("Fit circuit on screen"), "F") {
                    core.fit_req = true;
                }
                ui.separator();
                let mut rw = self.cv.real_wires;
                if ui.checkbox(&mut rw, t("Real wire colors")).on_hover_text(t("On: ground black, power red, signals colored (use the same colors when you build it). Off: wires turn blue when current flows.")).changed() {
                    self.cv.real_wires = rw;
                    theme::set_setting("real_wire_colors", rw.into());
                }
                let mut mm = self.cv.minimap;
                if ui.checkbox(&mut mm, t("Minimap")).changed() {
                    self.cv.minimap = mm;
                    theme::set_setting("minimap", mm.into());
                }
            }
            None => {
                ui.close_menu();
            }
        }
    }

    /// Bottom-right corner of the canvas: zoom buttons and the minimap.
    pub(super) fn canvas_overlay(&mut self, ui: &mut egui::Ui, core: &Core, rect: Rect) {
        let vis = ui.visuals().clone();
        let panel_bg = vis.window_fill.gamma_multiply(0.94);
        let stroke = vis.window_stroke;
        // zoom
        let bw = 30.0;
        let zr = Rect::from_min_size(rect.right_bottom() - Vec2::new(12.0 + bw * 4.0 + 36.0, 12.0 + bw), Vec2::new(bw * 4.0 + 36.0, bw));
        ui.painter().rect(zr, 8.0, panel_bg, stroke);
        let center = rect.center();
        let mut zoom_to = |app: &mut Self, nz: f32| {
            let nz = nz.clamp(6.0, 140.0);
            let g = (center - (rect.min + app.offset)) / app.zoom;
            app.zoom = nz;
            app.offset = center - rect.min - g * nz;
        };
        let cells = [Rect::from_min_size(zr.min, Vec2::new(bw, bw)), Rect::from_min_size(zr.min + Vec2::new(bw, 0.0), Vec2::new(bw + 36.0, bw)), Rect::from_min_size(zr.min + Vec2::new(bw * 2.0 + 36.0, 0.0), Vec2::new(bw, bw)), Rect::from_min_size(zr.min + Vec2::new(bw * 3.0 + 36.0, 0.0), Vec2::new(bw, bw))];
        let fg = vis.widgets.inactive.fg_stroke.color;
        for (i, cr) in cells.iter().enumerate() {
            let r = ui.interact(*cr, ui.id().with(("zoom", i)), Sense::click());
            if r.hovered() {
                ui.painter().rect_filled(cr.shrink(2.0), 6.0, vis.widgets.hovered.bg_fill);
            }
            match i {
                0 => {
                    toolbar::paint(ui.painter(), toolbar::Ico::ZoomOut, Rect::from_center_size(cr.center(), Vec2::splat(14.0)), fg);
                    if r.on_hover_text(t("Zoom out")).clicked() {
                        zoom_to(self, self.zoom / 1.25);
                    }
                }
                1 => {
                    ui.painter().text(cr.center(), Align2::CENTER_CENTER, tf!("{z:.0}%", z = self.zoom / 26.0 * 100.0), FontId::proportional(12.5), fg);
                    if r.on_hover_text(t("Actual size (100%)")).clicked() {
                        zoom_to(self, 26.0);
                    }
                }
                2 => {
                    toolbar::paint(ui.painter(), toolbar::Ico::ZoomIn, Rect::from_center_size(cr.center(), Vec2::splat(14.0)), fg);
                    if r.on_hover_text(t("Zoom in")).clicked() {
                        zoom_to(self, self.zoom * 1.25);
                    }
                }
                _ => {
                    toolbar::paint(ui.painter(), toolbar::Ico::Fit, Rect::from_center_size(cr.center(), Vec2::splat(16.0)), fg);
                    if r.on_hover_text(t("Fit the whole circuit on screen (F)")).clicked() {
                        self.cv.fit_next = true;
                    }
                }
            }
        }

        // minimap
        if !self.cv.minimap || rect.width() < 620.0 || rect.height() < 420.0 {
            return;
        }
        let comps = &core.circuit().components;
        if comps.len() < 2 {
            return;
        }
        let mut bb = Rect::NOTHING;
        for c in comps {
            bb = bb.union(comp_rect(core, c));
        }
        let view_g = Rect::from_min_max(((rect.min - (rect.min + self.offset)) / self.zoom).to_pos2(), ((rect.max - (rect.min + self.offset)) / self.zoom).to_pos2());
        // no map needed if the whole circuit is already visible
        if view_g.contains_rect(bb) {
            return;
        }
        let world = bb.union(view_g).expand(2.0);
        let mw = (rect.width() * 0.2).clamp(140.0, 200.0);
        let mh = (mw * world.height() / world.width()).clamp(60.0, 150.0);
        let mr = Rect::from_min_size(Pos2::new(zr.right() - mw, zr.top() - 8.0 - mh), Vec2::new(mw, mh));
        let p = ui.painter();
        p.rect(mr, 8.0, panel_bg, stroke);
        let inner = mr.shrink(6.0);
        let sc = (inner.width() / world.width()).min(inner.height() / world.height());
        let off = inner.center() - world.center().to_vec2() * sc;
        let to_m = |g: Pos2| off + g.to_vec2() * sc;
        for c in comps {
            let r = comp_rect(core, c);
            let col = if self.selected.contains(&c.id) { sel() } else { gallery::thumb_color(c.kind).gamma_multiply(0.9) };
            p.rect_filled(Rect::from_min_max(to_m(r.min), to_m(r.max)), 1.5, col);
        }
        let vr = Rect::from_min_max(to_m(view_g.min), to_m(view_g.max)).intersect(inner.expand(1.0));
        p.rect_stroke(vr, 2.0, Stroke::new(1.5_f32, theme::accent()));
        let r = ui.interact(mr, ui.id().with("minimap"), Sense::click_and_drag()).on_hover_text(t("Minimap: click or drag"));
        if r.clicked() || r.dragged() {
            if let Some(pp) = r.interact_pointer_pos() {
                let g = ((pp - off) / sc).to_pos2();
                self.offset = rect.center() - rect.min - g.to_vec2() * self.zoom;
            }
        }
    }
}

fn gallery_origin(core: &Core, b: &library::Block, g: Pos2) -> (i32, i32) {
    let (w, h) = b.components.iter().fold((0.0f32, 0.0f32), |a, c| {
        let l = core.layout_of(c);
        (a.0.max(c.x as f32 + l.w), a.1.max(c.y as f32 + l.h))
    });
    ((g.x - w / 2.0).round() as i32, (g.y - h / 2.0).round() as i32)
}
