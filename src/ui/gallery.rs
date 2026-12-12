//! Project gallery ("My projects") and block library UI.

use super::*;
use crate::i18n::t;
use crate::library::{self, Block, Entry};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

/// Small circuit picture on a card (boxes and wires scaled to the 0..1 range).
#[derive(Default, Clone)]
pub struct Thumb {
    boxes: Vec<(Rect, Color32)>,
    lines: Vec<(Pos2, Pos2)>,
    parts: usize,
    arduino: bool,
    /// width / height
    aspect: f32,
}

#[derive(Default)]
pub struct GalState {
    items: Vec<Entry>,
    examples: Vec<Entry>,
    pub loaded_at: f64,
    thumbs: HashMap<PathBuf, (Option<SystemTime>, Thumb)>,
    search: String,
    new_name: Option<String>,
    rename: Option<(PathBuf, String)>,
    delete: Option<(PathBuf, String)>,
    /// If the circuit changes while the gallery is open (the AI is working), the gallery closes.
    pub version: u64,
    pub blocks: Vec<Block>,
    blocks_at: f64,
    /// Save-block dialog: (name, description, keep Arduino code)
    pub save_block: Option<(String, String, bool)>,
    /// Code of the placed block: (block name, code, Arduino it is attached to)
    block_code: Option<(String, String, Option<u32>)>,
    pub last_title: String,
    /// (file, name): when it changes, another project has been opened
    pub project_key: (Option<PathBuf>, String),
}

enum GalAction {
    Open(Entry),
    New(String),
    Rename(PathBuf, String),
    Duplicate(PathBuf),
    Delete(PathBuf),
    OpenFile,
}

pub fn thumb_color(k: Kind) -> Color32 {
    match k {
        Kind::Arduino => Color32::from_rgb(0, 128, 135),
        Kind::LcdI2c | Kind::LcdPar => Color32::from_rgb(70, 150, 60),
        Kind::Oled => Color32::from_rgb(40, 60, 150),
        Kind::Breadboard => Color32::from_rgb(214, 212, 200),
        Kind::Keypad => Color32::from_rgb(60, 70, 120),
        Kind::Led | Kind::Lamp | Kind::RgbLed | Kind::SevenSegE | Kind::Bulb => Color32::from_rgb(210, 70, 60),
        Kind::Resistor => Color32::from_rgb(196, 166, 112),
        Kind::Battery => Color32::from_rgb(160, 50, 50),
        Kind::Servo => Color32::from_rgb(50, 90, 170),
        Kind::Buzzer | Kind::Motor => Color32::from_rgb(120, 124, 134),
        k => {
            let c = body_color(k);
            Color32::from_rgb(c.r().saturating_add(40), c.g().saturating_add(40), c.b().saturating_add(46))
        }
    }
}

fn make_thumb(p: &Project) -> Thumb {
    let comps = &p.main.components;
    if comps.is_empty() {
        return Thumb::default();
    }
    let lays: Vec<_> = comps.iter().map(|c| crate::model::layout(p, c)).collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (c, l) in comps.iter().zip(&lays) {
        x0 = x0.min(c.x as f32);
        y0 = y0.min(c.y as f32);
        x1 = x1.max(c.x as f32 + l.w);
        y1 = y1.max(c.y as f32 + l.h);
    }
    let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
    let n = |x: f32, y: f32| Pos2::new((x - x0) / w, (y - y0) / h);
    let mut t = Thumb { aspect: w / h, parts: comps.len(), arduino: comps.iter().any(|c| c.kind == Kind::Arduino), ..Default::default() };
    // draw large bases such as breadboards first
    let mut order: Vec<usize> = (0..comps.len()).collect();
    order.sort_by_key(|i| comps[*i].kind != Kind::Breadboard);
    for i in order {
        let (c, l) = (&comps[i], &lays[i]);
        t.boxes.push((Rect::from_two_pos(n(c.x as f32, c.y as f32), n(c.x as f32 + l.w, c.y as f32 + l.h)), thumb_color(c.kind)));
    }
    let pin = |r: &PinRef| -> Option<Pos2> {
        let i = comps.iter().position(|c| c.id == r.comp)?;
        let p = lays[i].pin(&r.pin)?;
        Some(n(comps[i].x as f32 + p.dx, comps[i].y as f32 + p.dy))
    };
    for wv in &p.main.wires {
        if let (Some(a), Some(b)) = (pin(&wv.a), pin(&wv.b)) {
            t.lines.push((a, b));
        }
    }
    t
}

fn draw_thumb(painter: &egui::Painter, r: Rect, th: &Thumb) {
    painter.rect_filled(r, 4.0, theme::thumb_bg());
    if th.parts == 0 {
        painter.text(r.center(), Align2::CENTER_CENTER, t("empty"), egui::FontId::proportional(13.0), Color32::from_gray(90));
        return;
    }
    // fit while keeping the aspect ratio
    let area = r.shrink(8.0);
    let (w, h) = if th.aspect > area.width() / area.height() {
        (area.width(), area.width() / th.aspect)
    } else {
        (area.height() * th.aspect, area.height())
    };
    let inner = Rect::from_center_size(area.center(), Vec2::new(w, h));
    let m = |p: Pos2| inner.min + Vec2::new(p.x * inner.width(), p.y * inner.height());
    for (a, b) in &th.lines {
        painter.line_segment([m(*a), m(*b)], Stroke::new(1.0_f32, if theme::light() { Color32::from_rgba_unmultiplied(70, 110, 180, 140) } else { Color32::from_rgba_unmultiplied(120, 170, 230, 110) }));
    }
    for (b, c) in &th.boxes {
        let rr = Rect::from_min_max(m(b.min), m(b.max));
        let rr = if rr.width() < 2.0 || rr.height() < 2.0 { rr.expand(1.0) } else { rr };
        painter.rect_filled(rr, 1.5, *c);
    }
}

impl GalState {
    pub fn with_version(version: u64) -> Self {
        GalState { version, ..Default::default() }
    }

    fn refresh(&mut self) {
        self.items = library::list_projects();
        self.examples = library::list_examples();
        let paths: Vec<(PathBuf, Option<SystemTime>)> =
            self.items.iter().chain(self.examples.iter()).map(|e| (e.path.clone(), e.modified)).collect();
        for (p, m) in paths {
            let fresh = self.thumbs.get(&p).is_some_and(|(t, _)| *t == m);
            if !fresh {
                let th = library::read_project(&p).map(|pr| make_thumb(&pr)).unwrap_or_default();
                self.thumbs.insert(p, (m, th));
            }
        }
    }

    pub fn refresh_blocks(&mut self, now: f64, force: bool) {
        if force || self.blocks_at == 0.0 || now - self.blocks_at > 3.0 {
            self.blocks = library::list_blocks();
            self.blocks_at = now.max(0.001);
        }
    }
}

/// A project card. Response.clicked() when clicked.
fn card(ui: &mut egui::Ui, thumb: Option<&Thumb>, name: &str, sub: &str, current: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(212.0, 176.0), Sense::click());
    let p = ui.painter();
    let hover = resp.hovered();
    p.rect_filled(rect, 8.0, if hover { theme::card_hover() } else { theme::card() });
    let stroke = if current {
        Stroke::new(2.0_f32, sel())
    } else if hover {
        Stroke::new(1.5_f32, Color32::from_rgb(150, 170, 220))
    } else {
        Stroke::new(1.0_f32, theme::card_line())
    };
    p.rect_stroke(rect, 8.0, stroke);
    let tr = Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::new(196.0, 112.0));
    match thumb {
        Some(t) => draw_thumb(p, tr, t),
        None => {
            p.rect_filled(tr, 4.0, theme::thumb_bg());
        }
    }
    let mut nm = name.to_string();
    if nm.chars().count() > 24 {
        nm = nm.chars().take(23).collect::<String>() + "…";
    }
    p.text(rect.min + Vec2::new(10.0, 128.0), Align2::LEFT_TOP, nm, egui::FontId::proportional(15.0), theme::text());
    p.text(rect.min + Vec2::new(10.0, 150.0), Align2::LEFT_TOP, sub, egui::FontId::proportional(12.0), theme::weak());
    if current {
        p.text(rect.right_top() + Vec2::new(-10.0, 12.0), Align2::RIGHT_TOP, t("open"), egui::FontId::proportional(11.0), sel());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn new_card(ui: &mut egui::Ui) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(212.0, 176.0), Sense::click());
    let p = ui.painter();
    let col = if resp.hovered() { sel() } else { Color32::from_rgb(110, 120, 140) };
    p.rect_filled(rect, 8.0, theme::card());
    let dash = egui::Shape::dashed_line(
        &[rect.left_top() + Vec2::new(8.0, 0.0), rect.right_top() - Vec2::new(8.0, 0.0)],
        Stroke::new(1.0_f32, col),
        6.0,
        4.0,
    );
    p.extend(dash);
    p.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, col.gamma_multiply(0.6)));
    p.text(rect.center() - Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, "+", egui::FontId::proportional(44.0), col);
    p.text(rect.center() + Vec2::new(0.0, 30.0), Align2::CENTER_CENTER, t("New project"), egui::FontId::proportional(15.0), col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl App {
    /// Writes the open project's changes before switching to another project.
    fn flush_current(&mut self, core: &mut Core) {
        if let Err(e) = core.flush() {
            self.status = tf!("Could not save: {e}", e);
        }
    }

    pub(super) fn open_gallery(&mut self, core: &Core) {
        self.gallery = true;
        self.gal.loaded_at = 0.0;
        self.gal.version = core.version;
    }

    pub(super) fn gallery_ui(&mut self, ctx: &egui::Context, core: &mut Core) {
        if !self.gallery {
            return;
        }
        if core.version != self.gal.version {
            // the circuit changed elsewhere (the AI): show the canvas
            self.gallery = false;
            return;
        }
        let now = ctx.input(|i| i.time);
        if self.gal.loaded_at == 0.0 || now - self.gal.loaded_at > 2.0 {
            self.gal.refresh();
            self.gal.loaded_at = now.max(0.001);
        }
        let screen = ctx.screen_rect();
        let size = Vec2::new((screen.width() * 0.88).min(1200.0), screen.height() * 0.82);
        let mut open = true;
        let mut action: Option<GalAction> = None;
        let current = core.file.clone();
        egui::Window::new(RichText::new(t("My projects")).size(17.0))
            .id(egui::Id::new("gallery"))
            .collapsible(false)
            .resizable(false)
            .fixed_size(size)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(RichText::new(t("+ New project")).strong()).clicked() {
                        self.gal.new_name = Some(String::new());
                    }
                    if ui.button(t("Open from file…")).on_hover_text(t("Open a .json circuit file from your computer")).clicked() {
                        action = Some(GalAction::OpenFile);
                    }
                    let dir = library::projects_dir();
                    if ui.button(t("Show folder")).on_hover_text(dir.display().to_string()).clicked() {
                        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                    }
                    ui.add(egui::TextEdit::singleline(&mut self.gal.search).hint_text(t("🔍 Search")).desired_width(170.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(t("Back to canvas (Esc)")).clicked() {
                            self.gallery = false;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.separator();
                let q = self.gal.search.trim().to_lowercase();
                let matches = |e: &Entry| q.is_empty() || e.name.to_lowercase().contains(&q);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add_space(4.0);
                    let mine: Vec<Entry> = self.gal.items.iter().filter(|e| matches(e)).cloned().collect();
                    ui.label(RichText::new(tf!("My projects  ({n})", n = self.gal.items.len())).strong().size(15.0).color(theme::head()));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
                        if q.is_empty() && new_card(ui).clicked() {
                            self.gal.new_name = Some(String::new());
                        }
                        for e in &mine {
                            let th = self.gal.thumbs.get(&e.path).map(|t| &t.1);
                            let parts = th.map(|t| t.parts).unwrap_or(0);
                            let sub = tf!("{ago} · {n} parts{ard}", ago = library::ago(e.modified), n = parts, ard = if th.is_some_and(|t| t.arduino) { " · Arduino" } else { "" });
                            let is_cur = current.as_ref().is_some_and(|c| c == &e.path);
                            let r = card(ui, th, &e.name, &sub, is_cur);
                            if r.clicked() {
                                action = Some(GalAction::Open(e.clone()));
                            }
                            r.context_menu(|ui| {
                                if ui.button(t("Open")).clicked() {
                                    action = Some(GalAction::Open(e.clone()));
                                    ui.close_menu();
                                }
                                if ui.button(t("Rename")).clicked() {
                                    self.gal.rename = Some((e.path.clone(), e.name.clone()));
                                    ui.close_menu();
                                }
                                if ui.button(t("Make a copy")).clicked() {
                                    action = Some(GalAction::Duplicate(e.path.clone()));
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button(t("Delete")).clicked() {
                                    self.gal.delete = Some((e.path.clone(), e.name.clone()));
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                    if self.gal.items.is_empty() {
                        ui.add_space(6.0);
                        ui.label(RichText::new(t("You have no saved projects yet. Start a new project or begin from one of the examples below: as soon as you change an example, it is copied to your projects and the original stays untouched.")).color(theme::weak()));
                    } else {
                        ui.add_space(2.0);
                        ui.small(t("Projects are saved automatically as they change. Right-click: rename, copy, delete."));
                    }
                    let ex: Vec<Entry> = self.gal.examples.iter().filter(|e| matches(e)).cloned().collect();
                    if !ex.is_empty() {
                        ui.add_space(14.0);
                        ui.label(RichText::new(t("Examples")).strong().size(15.0).color(theme::head()));
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
                            for e in &ex {
                                let th = self.gal.thumbs.get(&e.path).map(|t| &t.1);
                                let parts = th.map(|t| t.parts).unwrap_or(0);
                                let sub = tf!("example · {parts} parts", parts);
                                if card(ui, th, &e.name, &sub, false).on_hover_text(t("When you open it, you work on a copy")).clicked() {
                                    action = Some(GalAction::Open(e.clone()));
                                }
                            }
                        });
                    }
                });
            });
        if !open || ctx.input(|i| i.key_pressed(Key::Escape)) && self.gal.new_name.is_none() && self.gal.rename.is_none() && self.gal.delete.is_none() {
            self.gallery = false;
        }

        // --- small dialogs ---
        if let Some(mut name) = self.gal.new_name.take() {
            let (mut ok, mut cancel) = (false, false);
            egui::Window::new(t("New project")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).order(egui::Order::Foreground).show(ctx, |ui| {
                ui.label(t("Project name:"));
                let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text(t("New project")));
                r.request_focus();
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    ok = true;
                }
                ui.horizontal(|ui| {
                    ok |= ui.button(t("Create")).clicked();
                    cancel = ui.button(t("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
                });
            });
            if ok {
                action = Some(GalAction::New(name));
            } else if !cancel {
                self.gal.new_name = Some(name);
            }
        }
        if let Some((path, mut name)) = self.gal.rename.take() {
            let (mut ok, mut cancel) = (false, false);
            egui::Window::new(t("Rename")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).order(egui::Order::Foreground).show(ctx, |ui| {
                let r = ui.text_edit_singleline(&mut name);
                r.request_focus();
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    ok = true;
                }
                ui.horizontal(|ui| {
                    ok |= ui.button(t("OK")).clicked();
                    cancel = ui.button(t("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
                });
            });
            if ok {
                action = Some(GalAction::Rename(path, name));
            } else if !cancel {
                self.gal.rename = Some((path, name));
            }
        }
        if let Some((path, name)) = self.gal.delete.take() {
            let (mut ok, mut cancel) = (false, false);
            egui::Window::new(t("Delete project?")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).order(egui::Order::Foreground).show(ctx, |ui| {
                ui.label(tf!("\"{name}\" will be removed from your projects.", name));
                ui.small(t("The file is moved to the Trash folder; you can restore it from there if you want."));
                ui.horizontal(|ui| {
                    ok = ui.button(RichText::new(t("Delete")).color(theme::err())).clicked();
                    cancel = ui.button(t("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
                });
            });
            if ok {
                action = Some(GalAction::Delete(path));
            } else if !cancel {
                self.gal.delete = Some((path, name));
            }
        }

        let Some(action) = action else { return };
        match action {
            GalAction::Open(e) => {
                self.flush_current(core);
                let r = if e.example { core.open_example(&e.path, &e.name) } else { core.load(&e.path) };
                match r {
                    Ok(()) => {
                        self.status = if e.example {
                            tf!("Example opened: {name}. When you change it, it is saved to your projects as a copy.", name = &e.name)
                        } else {
                            tf!("Opened: {name}", name = &e.name)
                        };
                        self.selected.clear();
                        self.selected_wire = None;
                        self.gallery = false;
                    }
                    Err(err) => self.status = err,
                }
            }
            GalAction::New(name) => {
                self.flush_current(core);
                let name = if name.trim().is_empty() { t("New project").to_string() } else { name };
                core.new_project(&name);
                let path = library::project_path(&library::unique_name(&name));
                match core.save(&path) {
                    Ok(()) => self.status = tf!("New project: {name}. Pick a part on the left and place it on the canvas.", name = &core.title),
                    Err(e) => self.status = tf!("Could not save: {e}", e),
                }
                self.selected.clear();
                self.selected_wire = None;
                self.gallery = false;
            }
            GalAction::Rename(path, name) => match library::rename_project(&path, &name) {
                Ok(to) => {
                    if core.file.as_ref() == Some(&path) {
                        core.file = Some(to.clone());
                        core.title = to.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    }
                    self.status = tf!("New name: {name}", name = library::safe_name(&name));
                    self.gal.loaded_at = 0.0;
                }
                Err(e) => self.status = e,
            },
            GalAction::Duplicate(path) => match library::duplicate_project(&path) {
                Ok(to) => {
                    self.status = tf!("Copy created: {name}", name = to.file_stem().unwrap_or_default().to_string_lossy());
                    self.gal.loaded_at = 0.0;
                }
                Err(e) => self.status = e,
            },
            GalAction::Delete(path) => match library::move_to_trash(&path) {
                Ok(_) => {
                    if core.file.as_ref() == Some(&path) {
                        core.file = None;
                        core.title.clear();
                        core.saved_version = core.version;
                    }
                    self.status = t("Project moved to the Trash folder.").into();
                    self.gal.loaded_at = 0.0;
                }
                Err(e) => self.status = e,
            },
            GalAction::OpenFile => {
                self.flush_current(core);
                self.gallery = false;
                self.pending = Some(Pending::Open);
            }
        }
        self.gal.version = core.version;
    }

    // ------------------------------------------------------------ blocks

    /// The "My blocks" section in the left panel.
    pub(super) fn blocks_palette(&mut self, ui: &mut egui::Ui, core: &mut Core) {
        let now = ui.input(|i| i.time);
        self.gal.refresh_blocks(now, false);
        ui.add_space(8.0);
        ui.label(RichText::new(t("MY BLOCKS")).small().strong().color(theme::head()))
            .on_hover_text(t("Groups of parts you saved. Usable in every project."));
        ui.add_space(1.0);
        if self.gal.blocks.is_empty() {
            ui.label(RichText::new(t("Select parts on the canvas, then save them as a block with the button below; you can use it in every project.")).small().color(theme::weak()));
        }
        let mut delete: Option<String> = None;
        for b in self.gal.blocks.clone() {
            let tool = Tool::Block(b.name.clone());
            let sel = self.tool == tool;
            let r = super::palette::row(ui, sel, &b.name, block_icon).on_hover_ui(|ui| {
                ui.label(RichText::new(&b.name).strong());
                if !b.description.is_empty() {
                    ui.label(&b.description);
                }
                ui.label(RichText::new(b.summary()).small());
                if !b.ext.is_empty() {
                    ui.label(RichText::new(tf!("Connects to: {ext}", ext = b.ext_summary())).small().color(theme::ai()));
                }
                if !b.code.is_empty() {
                    ui.label(RichText::new(t("Has Arduino code")).small().color(theme::ok()));
                }
                ui.label(RichText::new(t("Click or drag onto the canvas · right-click: delete")).small().color(theme::weak()));
            });
            self.pal_interact(&r, tool, sel);
            r.context_menu(|ui| {
                if ui.button(t("Delete")).clicked() {
                    delete = Some(b.name.clone());
                    ui.close_menu();
                }
            });
        }
        if let Some(n) = delete {
            match library::delete_block(&n) {
                Ok(()) => self.status = tf!("Block '{n}' moved to the Trash folder.", n),
                Err(e) => self.status = e,
            }
            self.gal.refresh_blocks(now, true);
        }
        ui.add_space(4.0);
        let r = ui
            .add_enabled(!self.selected.is_empty(), egui::Button::new(t("+ Save selection as block")).small())
            .on_disabled_hover_text(t("Select parts on the canvas first (drag a box or Shift+click)"));
        if r.clicked() {
            let has_code = self.block_arduino(core).is_some();
            self.gal.save_block = Some((String::new(), String::new(), has_code));
        }
    }

    /// The single Arduino inside the selection or wired to it.
    pub(super) fn block_arduino(&self, core: &Core) -> Option<u32> {
        let circ = core.circuit();
        let inside: Vec<u32> = self.selected.iter().copied().filter(|id| circ.comp(*id).is_some_and(|c| c.kind == Kind::Arduino)).collect();
        if let [one] = inside.as_slice() {
            return Some(*one);
        }
        let mut out: Vec<u32> = circ
            .wires
            .iter()
            .filter_map(|w| {
                let (a, b) = (self.selected.contains(&w.a.comp), self.selected.contains(&w.b.comp));
                if a && !b { Some(w.b.comp) } else if b && !a { Some(w.a.comp) } else { None }
            })
            .filter(|id| circ.comp(*id).is_some_and(|c| c.kind == Kind::Arduino))
            .collect();
        out.sort();
        out.dedup();
        (out.len() == 1).then(|| out[0])
    }

    pub(super) fn block_dialogs(&mut self, ctx: &egui::Context, core: &mut Core) {
        if let Some((mut name, mut desc, mut keep)) = self.gal.save_block.take() {
            let ard = self.block_arduino(core);
            let (mut ok, mut cancel) = (false, false);
            egui::Window::new(t("Save as block")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label(tf!("{n} parts selected.", n = self.selected.len()));
                ui.label(t("Block name:"));
                let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text(t("e.g. LED with resistor")));
                if name.is_empty() {
                    r.request_focus();
                }
                ui.label(t("Description (optional):"));
                ui.text_edit_singleline(&mut desc);
                if ard.is_some() {
                    ui.checkbox(&mut keep, t("Keep the Arduino code too"));
                }
                ui.small(t("Wires leaving the selection (e.g. to the Arduino's D10 or GND pin) are remembered. When the block is placed in another project, it connects to the same pins automatically."));
                ui.horizontal(|ui| {
                    ok = ui.add_enabled(!name.trim().is_empty(), egui::Button::new(t("Save"))).clicked()
                        || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !name.trim().is_empty());
                    cancel = ui.button(t("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
                });
            });
            if ok {
                let code = if keep { ard.and_then(|id| core.circuit().comp(id)).map(|c| c.code.clone()).unwrap_or_default() } else { String::new() };
                let replace = library::find_block(&name).is_some();
                match library::block_from(core, &self.selected, &name, &desc, &code).and_then(|b| library::save_block(&b, replace).map(|_| b)) {
                    Ok(b) => {
                        self.status = if replace {
                            tf!("Block '{name}' saved ({summary}), replacing the old one. Find it under My blocks in the left panel.", name = &b.name, summary = b.summary())
                        } else {
                            tf!("Block '{name}' saved ({summary}). Find it under My blocks in the left panel.", name = &b.name, summary = b.summary())
                        };
                        self.gal.refresh_blocks(ctx.input(|i| i.time), true);
                    }
                    Err(e) => self.status = e,
                }
            } else if !cancel {
                self.gal.save_block = Some((name, desc, keep));
            }
        }
        if let Some((name, code, ard)) = self.gal.block_code.take() {
            let mut open = true;
            let mut keep = true;
            egui::Window::new(tf!("{name}: Arduino code", name)).open(&mut open).default_width(520.0).show(ctx, |ui| {
                ui.small(t("The program saved with this block."));
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    let mut c = code.clone();
                    ui.add(egui::TextEdit::multiline(&mut c).code_editor().desired_width(f32::INFINITY).interactive(false));
                });
                ui.horizontal(|ui| {
                    if ui.button(t("Copy to clipboard")).clicked() {
                        ui.ctx().copy_text(code.clone());
                        self.status = t("Code copied to the clipboard.").into();
                    }
                    if let Some(id) = ard {
                        let busy = self.ard_job.is_some();
                        if ui.add_enabled(!busy, egui::Button::new(t("▶ Upload to Arduino"))).on_hover_text(t("Replaces the Arduino's current code")).clicked() {
                            core.set_code(id, &code);
                            let (tx, rx) = std::sync::mpsc::channel();
                            let src = code.clone();
                            std::thread::spawn(move || {
                                let _ = tx.send(crate::arduino::compile(&src, false));
                            });
                            self.ard_job = Some((id, code.clone(), false, rx));
                            self.selected = vec![id];
                            self.status = t("Compiling…").into();
                            keep = false;
                        }
                    }
                });
            });
            if open && keep {
                self.gal.block_code = Some((name, code, ard));
            }
        }
    }

    /// Top-left corner under the mouse while placing a block.
    fn block_origin(core: &Core, b: &Block, g: Pos2) -> (i32, i32) {
        let (w, h) = b.components.iter().fold((0.0f32, 0.0f32), |a, c| {
            let l = core.layout_of(c);
            (a.0.max(c.x as f32 + l.w), a.1.max(c.y as f32 + l.h))
        });
        ((g.x - w / 2.0).round() as i32, (g.y - h / 2.0).round() as i32)
    }

    pub(super) fn draw_block_ghost(&self, painter: &egui::Painter, core: &Core, view: &View, name: &str, g: Pos2) {
        let Some(b) = self.gal.blocks.iter().find(|b| b.name == name) else { return };
        let (x, y) = Self::block_origin(core, b, g);
        for c in &b.components {
            let mut t = c.clone();
            t.id = u32::MAX;
            t.x += x;
            t.y += y;
            draw_component(painter, core, &t, view, false, false, true);
        }
    }

    pub(super) fn place_block_at(&mut self, core: &mut Core, name: &str, g: Pos2) {
        let Some(b) = self.gal.blocks.iter().find(|b| b.name == name).cloned() else {
            self.status = tf!("Block '{name}' not found", name);
            self.tool = Tool::Select;
            return;
        };
        let (x, y) = Self::block_origin(core, &b, g);
        match library::place_block(core, &b, x, y, true) {
            Ok(p) => {
                self.selected = p.ids.iter().map(|x| x.1).collect();
                self.selected_wire = None;
                let mut s = tf!("'{name}' placed.", name = &b.name);
                if !p.connected.is_empty() {
                    s += &tf!(" Connected: {n}.", n = p.connected.len());
                }
                if !p.skipped.is_empty() {
                    s += &tf!(" Could not connect: {list}", list = p.skipped.join("; "));
                }
                self.status = s;
                if !b.code.is_empty() {
                    self.gal.block_code = Some((b.name.clone(), b.code.clone(), p.arduino));
                }
            }
            Err(e) => self.status = e,
        }
        self.tool = Tool::Select;
    }
}

/// Block icon: four small squares.
pub fn block_icon(p: &egui::Painter, ir: Rect) {
    let c = ir.center();
    for (dx, dy) in [(-4.0, -4.0), (4.0, -4.0), (-4.0, 4.0), (4.0, 4.0)] {
        p.rect_filled(Rect::from_center_size(c + Vec2::new(dx, dy), Vec2::splat(6.5)), 1.5, Color32::from_rgb(110, 160, 230));
    }
}
