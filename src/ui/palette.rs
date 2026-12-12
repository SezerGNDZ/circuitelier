//! Left panel: part search, recently used, categories, preview card, drag and drop onto the canvas.

use super::*;
use crate::i18n::t;

pub struct PalState {
    pub search: String,
    pub focus_search: bool,
    /// Tool being dragged from the palette onto the canvas (placed on drop).
    pub drag: Option<Tool>,
    pub recent: Vec<Kind>,
}

impl PalState {
    pub fn load() -> Self {
        let recent = theme::setting_or_old("recent_parts", "son_parcalar")
            .and_then(|v| v.as_array().cloned())
            .map(|a| a.iter().filter_map(|k| k.as_str().and_then(Kind::from_key)).collect())
            .unwrap_or_default();
        Self { search: String::new(), focus_search: false, drag: None, recent }
    }

    pub fn used(&mut self, k: Kind) {
        if k == Kind::Custom {
            return;
        }
        self.recent.retain(|x| *x != k);
        self.recent.insert(0, k);
        self.recent.truncate(8);
        theme::set_setting("recent_parts", serde_json::Value::Array(self.recent.iter().map(|k| k.key().into()).collect()));
    }
}

/// Search form that ignores case and Turkish accents/dots (so Turkish names can be typed without special letters).
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            'İ' | 'I' | 'ı' | 'i' => vec!['i'],
            'Ç' | 'ç' => vec!['c'],
            'Ş' | 'ş' => vec!['s'],
            'Ğ' | 'ğ' => vec!['g'],
            'Ü' | 'ü' => vec!['u'],
            'Ö' | 'ö' => vec!['o'],
            'Â' | 'â' => vec!['a'],
            c => c.to_lowercase().collect(),
        })
        .collect()
}

fn matches(q: &str, k: Kind) -> bool {
    let i = k.info();
    // English text, the translation in the current language, the key and the aliases.
    let hay = fold(&format!("{} {} {} {} {} {}", i.name, i.desc, t(i.name), t(i.desc), i.key, i.aliases.join(" ")));
    q.split_whitespace().all(|w| hay.contains(w))
}

/// Palette row: icon + name; can be clicked and dragged.
pub fn row(ui: &mut egui::Ui, selected: bool, text: &str, icon: impl FnOnce(&egui::Painter, Rect)) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click_and_drag());
    let vis = ui.visuals();
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 6.0, vis.selection.bg_fill);
    } else if resp.hovered() {
        p.rect_filled(rect, 6.0, vis.widgets.hovered.bg_fill);
    }
    let ir = Rect::from_center_size(Pos2::new(rect.left() + 15.0, rect.center().y), Vec2::splat(19.0));
    icon(p, ir);
    let col = if selected { vis.selection.stroke.color } else { vis.widgets.inactive.fg_stroke.color };
    let font = FontId::proportional(13.5);
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, col);
    job.wrap = egui::text::TextWrapping::truncate_at_width(w - 36.0);
    let g = p.layout_job(job);
    p.galley(Pos2::new(rect.left() + 31.0, rect.center().y - g.size().y / 2.0), g, col);
    resp.on_hover_cursor(egui::CursorIcon::Grab)
}

/// Part preview card (on hover).
pub fn preview(ui: &mut egui::Ui, k: Kind) {
    ui.set_max_width(300.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
        ui.painter().rect_filled(r, 8.0, theme::thumb_bg());
        icons::draw(ui.painter(), k, r.shrink(10.0), icons::accent(k), 2.2);
        ui.vertical(|ui| {
            ui.label(RichText::new(k.name_tr()).strong().size(15.0));
            ui.label(RichText::new(k.info().cat.title()).small().color(theme::weak()));
            let t = k.terminals();
            let pins: Vec<&str> = if k.is_electric() && !t.is_empty() && t.len() <= 12 {
                t.to_vec()
            } else {
                let (i, o) = k.io();
                i.iter().chain(o.iter()).copied().collect()
            };
            if !pins.is_empty() && pins.len() <= 14 {
                ui.label(RichText::new(tf!("Pins: {pins}", pins = pins.join(", "))).small().color(theme::head()));
            }
        });
    });
    ui.add_space(2.0);
    ui.label(k.desc_tr());
    ui.label(RichText::new(t("Click, then place it on the canvas, or drag it onto the canvas.")).small().color(theme::weak()));
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(title).small().strong().color(theme::head()));
    ui.add_space(1.0);
}

impl App {
    fn kind_row(&mut self, ui: &mut egui::Ui, kind: Kind) {
        let t = Tool::Place(kind, String::new());
        let sel = self.tool == t;
        let r = row(ui, sel, kind.name_tr(), |p, ir| icons::draw(p, kind, ir, icons::accent(kind), 1.4))
            .on_hover_ui(|ui| preview(ui, kind));
        self.pal_interact(&r, t, sel);
    }

    /// Row click (select / deselect) and drag start.
    pub(super) fn pal_interact(&mut self, r: &egui::Response, t: Tool, sel: bool) {
        if r.drag_started() {
            self.tool = t.clone();
            self.pal.drag = Some(t);
        } else if r.clicked() {
            self.tool = if sel { Tool::Select } else { t };
        }
    }

    pub(super) fn palette(&mut self, ctx: &egui::Context, core: &mut Core) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
            self.pal.focus_search = true;
        }
        egui::SidePanel::left("palette")
            .resizable(true)
            .default_width(212.0)
            .width_range(170.0..=360.0)
            .frame(egui::Frame::none().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin { left: 8.0, right: 6.0, top: 8.0, bottom: 4.0 }))
            .show(ctx, |ui| {
                // search
                let te = egui::TextEdit::singleline(&mut self.pal.search)
                    .hint_text(t("🔍  Search parts   Ctrl+F"))
                    .desired_width(f32::INFINITY)
                    .margin(egui::vec2(8.0, 5.0));
                let r = ui.add(te);
                if std::mem::take(&mut self.pal.focus_search) {
                    r.request_focus();
                }
                if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.pal.search.clear();
                }
                // Enter in search: pick the first result
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.add_space(4.0);
                let st = self.tool == Tool::Select;
                let rs = row(ui, st, t("Select and connect   (Esc)"), |p, ir| {
                    let c = ir.center();
                    let col = if theme::light() { Color32::from_rgb(60, 66, 80) } else { Color32::from_rgb(220, 224, 234) };
                    let pts = vec![c + Vec2::new(-5.0, -8.0), c + Vec2::new(6.0, 2.0), c + Vec2::new(0.5, 2.5), c + Vec2::new(-2.0, 8.0), c + Vec2::new(-5.0, -8.0)];
                    p.add(egui::Shape::line(pts, Stroke::new(1.5_f32, col)));
                })
                .on_hover_text(t("Select and move parts; drag from pin to pin to draw a wire"));
                if rs.clicked() {
                    self.tool = Tool::Select;
                }
                ui.separator();

                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let q = fold(self.pal.search.trim());
                    if !q.is_empty() {
                        let found: Vec<Kind> = Kind::ALL.iter().copied().filter(|k| *k != Kind::Custom && matches(&q, *k)).collect();
                        let defs: Vec<String> = core.project.defs.iter().filter(|d| fold(&d.name).contains(&q)).map(|d| d.name.clone()).collect();
                        let blocks: Vec<String> = self.gal.blocks.iter().filter(|b| fold(&format!("{} {}", b.name, b.description)).contains(&q)).map(|b| b.name.clone()).collect();
                        if enter {
                            if let Some(k) = found.first() {
                                self.tool = Tool::Place(*k, String::new());
                            }
                        }
                        section(ui, &tf!("{n} results", n = found.len() + defs.len() + blocks.len()));
                        for k in found {
                            self.kind_row(ui, k);
                        }
                        for d in defs {
                            let t = Tool::Place(Kind::Custom, d.clone());
                            let sel = self.tool == t;
                            let r = row(ui, sel, &d, |p, ir| icons::draw(p, Kind::Custom, ir, icons::accent(Kind::Custom), 1.4));
                            self.pal_interact(&r, t, sel);
                        }
                        for b in blocks {
                            let t = Tool::Block(b.clone());
                            let sel = self.tool == t;
                            let r = row(ui, sel, &b, gallery::block_icon);
                            self.pal_interact(&r, t, sel);
                        }
                        if self.pal.search.trim().len() > 0 && ui.small_button(t("Clear search")).clicked() {
                            self.pal.search.clear();
                        }
                        return;
                    }

                    if !self.pal.recent.is_empty() {
                        section(ui, t("RECENTLY USED"));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                            for k in self.pal.recent.clone() {
                                let t = Tool::Place(k, String::new());
                                let sel = self.tool == t;
                                let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click_and_drag());
                                let vis = ui.visuals();
                                let bg = if sel { vis.selection.bg_fill } else if resp.hovered() { vis.widgets.hovered.bg_fill } else { vis.faint_bg_color };
                                ui.painter().rect_filled(r, 6.0, bg);
                                icons::draw(ui.painter(), k, r.shrink(6.0), icons::accent(k), 1.4);
                                let resp = resp.on_hover_ui(|ui| preview(ui, k)).on_hover_cursor(egui::CursorIcon::Grab);
                                self.pal_interact(&resp, t, sel);
                            }
                        });
                    }

                    for cat in Cat::ORDER {
                        let kinds: Vec<Kind> = Kind::ALL.iter().copied().filter(|k| k.info().cat == cat).collect();
                        ui.add_space(3.0);
                        egui::CollapsingHeader::new(
                            RichText::new(format!("{}  ", cat.title())).strong().color(theme::head()),
                        )
                        .id_salt(cat.title())
                        .default_open(matches!(cat, Cat::Electric | Cat::Mcu))
                        .show(ui, |ui| {
                            for k in kinds {
                                self.kind_row(ui, k);
                            }
                        })
                        .header_response
                        .on_hover_text(tf!("{n} parts", n = Kind::ALL.iter().filter(|k| k.info().cat == cat).count()));
                    }

                    section(ui, t("THIS PROJECT'S COMPONENTS"));
                    let names: Vec<(String, String)> = core.project.defs.iter().map(|d| (d.name.clone(), d.description.clone())).collect();
                    if names.is_empty() {
                        ui.label(RichText::new(t("Turn a logic circuit into your own part with pins.")).small().color(theme::weak()));
                    }
                    for (name, desc) in names {
                        let tool = Tool::Place(Kind::Custom, name.clone());
                        let sel = self.tool == tool;
                        let mut r = row(ui, sel, &name, |p, ir| icons::draw(p, Kind::Custom, ir, icons::accent(Kind::Custom), 1.4));
                        if !desc.is_empty() {
                            r = r.on_hover_text(desc);
                        }
                        self.pal_interact(&r, tool, sel);
                        r.context_menu(|ui| {
                            if ui.button(t("Open and edit")).clicked() {
                                let _ = core.set_active(Some(name.clone()));
                                self.selected.clear();
                                self.tool = Tool::Select;
                                ui.close_menu();
                            }
                            if ui.button(t("Delete")).clicked() {
                                if let Err(e) = core.delete_def(&name) {
                                    self.status = e;
                                }
                                ui.close_menu();
                            }
                        });
                    }
                    if ui.small_button(t("+ New component")).on_hover_text(t("Opens an empty sub-circuit; Input Pin and Output Pin connect it to the outside")).clicked() {
                        self.new_def = Some((String::new(), String::new()));
                    }
                    if !core.project.defs.is_empty() {
                        ui.label(RichText::new(t("Right-click: edit, delete")).small().color(theme::weak()));
                    }
                    self.blocks_palette(ui, core);
                    if core.active.is_some() {
                        ui.add_space(8.0);
                        ui.separator();
                        ui.label(RichText::new(t("You are inside a component. Input Pin and Output Pin are the connection points seen from outside.")).small());
                        if ui.button(t("← Back to main circuit")).clicked() {
                            let _ = core.set_active(None);
                            self.selected.clear();
                        }
                    }
                    ui.add_space(10.0);
                });
            });
    }
}
