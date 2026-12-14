//! Top toolbar: vector-drawn icons, grouped buttons.

use super::*;
use crate::i18n::t;

#[derive(Clone, Copy, PartialEq)]
pub enum Ico {
    Play,
    Pause,
    Step,
    Reset,
    Undo,
    Redo,
    Trash,
    Fit,
    Check,
    Sound,
    Mute,
    Sun,
    Moon,
    Help,
    Folder,
    Doc,
    ZoomIn,
    ZoomOut,
    Globe,
    Plug,
}

fn arc(c: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = 14;
    (0..=n).map(|i| {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        c + Vec2::new(a.cos(), a.sin()) * r
    }).collect()
}

/// Draws the icon inside box `r` in color `col`.
pub fn paint(p: &egui::Painter, ico: Ico, r: Rect, col: Color32) {
    let c = r.center();
    let s = r.width().min(r.height()) / 2.0;
    let st = Stroke::new((s * 0.16).max(1.4), col);
    let line = |a: Vec2, b: Vec2| p.line_segment([c + a * s, c + b * s], st);
    let poly = |pts: &[Vec2], fill: bool| {
        let v: Vec<Pos2> = pts.iter().map(|q| c + *q * s).collect();
        if fill {
            p.add(egui::Shape::convex_polygon(v, col, Stroke::NONE));
        } else {
            p.add(egui::Shape::line(v, st));
        }
    };
    let v = Vec2::new;
    match ico {
        Ico::Play => poly(&[v(-0.45, -0.62), v(0.62, 0.0), v(-0.45, 0.62)], true),
        Ico::Pause => {
            p.rect_filled(Rect::from_min_max(c + v(-0.5, -0.58) * s, c + v(-0.14, 0.58) * s), 1.5, col);
            p.rect_filled(Rect::from_min_max(c + v(0.14, -0.58) * s, c + v(0.5, 0.58) * s), 1.5, col);
        }
        Ico::Step => {
            poly(&[v(-0.6, -0.55), v(0.25, 0.0), v(-0.6, 0.55)], true);
            p.rect_filled(Rect::from_min_max(c + v(0.32, -0.55) * s, c + v(0.58, 0.55) * s), 1.0, col);
        }
        Ico::Reset => {
            p.add(egui::Shape::line(arc(c, s * 0.56, -2.6, 2.2), st));
            let tip = c + Vec2::angled(-2.6) * s * 0.56;
            p.add(egui::Shape::convex_polygon(vec![tip + v(-0.32, -0.12) * s, tip + v(0.2, -0.3) * s, tip + v(0.08, 0.25) * s], col, Stroke::NONE));
        }
        Ico::Undo | Ico::Redo => {
            // arc over the top; the arrowhead points down, on the left for undo and on the right for redo
            let flip = ico == Ico::Redo;
            let fx = |q: Pos2| if flip { Pos2::new(2.0 * c.x - q.x, q.y) } else { q };
            let pts: Vec<Pos2> = arc(c + v(0.05, 0.12) * s, s * 0.5, -std::f32::consts::PI, 0.55).into_iter().map(fx).collect();
            p.add(egui::Shape::line(pts.clone(), st));
            let e = pts[0];
            p.add(egui::Shape::convex_polygon(vec![e + v(-0.3, -0.06) * s, e + v(0.3, -0.06) * s, e + v(0.0, 0.36) * s], col, Stroke::NONE));
        }
        Ico::Trash => {
            line(v(-0.6, -0.42), v(0.6, -0.42));
            line(v(-0.2, -0.62), v(0.2, -0.62));
            poly(&[v(-0.45, -0.3), v(-0.36, 0.66), v(0.36, 0.66), v(0.45, -0.3)], false);
            line(v(-0.12, -0.12), v(-0.12, 0.45));
            line(v(0.12, -0.12), v(0.12, 0.45));
        }
        Ico::Fit => {
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                poly(&[v(0.62 * sx, 0.2 * sy), v(0.62 * sx, 0.62 * sy), v(0.2 * sx, 0.62 * sy)], false);
            }
            p.rect_stroke(Rect::from_center_size(c, Vec2::splat(s * 0.5)), 1.0, st);
        }
        Ico::Check => {
            p.circle_stroke(c + v(-0.12, -0.12) * s, s * 0.42, st);
            line(v(0.18, 0.18), v(0.62, 0.62));
            poly(&[v(-0.32, -0.12), v(-0.16, 0.04), v(0.1, -0.3)], false);
        }
        Ico::Sound | Ico::Mute => {
            poly(&[v(-0.62, -0.22), v(-0.3, -0.22), v(0.05, -0.56), v(0.05, 0.56), v(-0.3, 0.22), v(-0.62, 0.22)], true);
            if ico == Ico::Sound {
                p.add(egui::Shape::line(arc(c + v(0.05, 0.0) * s, s * 0.34, -0.9, 0.9), st));
                p.add(egui::Shape::line(arc(c + v(0.05, 0.0) * s, s * 0.6, -0.9, 0.9), st));
            } else {
                line(v(0.25, -0.25), v(0.65, 0.25));
                line(v(0.25, 0.25), v(0.65, -0.25));
            }
        }
        Ico::Sun => {
            p.circle_filled(c, s * 0.3, col);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let d = Vec2::angled(a);
                line(d * 0.46, d * 0.68);
            }
        }
        Ico::Moon => {
            p.add(egui::Shape::line(arc(c, s * 0.6, 0.55, 5.6), st));
            p.add(egui::Shape::line(arc(c + v(0.34, -0.2) * s, s * 0.42, 1.75, 4.35), st));
        }
        Ico::Help => {
            p.circle_stroke(c, s * 0.68, st);
            p.add(egui::Shape::line(arc(c + v(0.0, -0.16) * s, s * 0.22, -3.3, 0.7), st));
            line(v(0.15, 0.0), v(0.0, 0.16));
            line(v(0.0, 0.16), v(0.0, 0.26));
            p.circle_filled(c + v(0.0, 0.44) * s, s * 0.07, col);
        }
        Ico::Folder => {
            poly(&[v(-0.66, -0.4), v(-0.25, -0.4), v(-0.12, -0.24), v(0.66, -0.24), v(0.66, 0.5), v(-0.66, 0.5), v(-0.66, -0.4)], false);
            line(v(-0.66, -0.06), v(0.66, -0.06));
        }
        Ico::Doc => {
            poly(&[v(-0.45, -0.62), v(0.15, -0.62), v(0.45, -0.32), v(0.45, 0.62), v(-0.45, 0.62), v(-0.45, -0.62)], false);
            line(v(-0.22, 0.0), v(0.22, 0.0));
            line(v(-0.22, 0.25), v(0.22, 0.25));
        }
        Ico::Globe => {
            p.circle_stroke(c, s * 0.66, st);
            p.add(egui::Shape::line(arc(c + v(0.0, 0.0), s * 0.66, -1.57, 1.57).into_iter().map(|q| Pos2::new(c.x + (q.x - c.x) * 0.45, q.y)).collect(), st));
            p.add(egui::Shape::line(arc(c, s * 0.66, 1.57, 4.71).into_iter().map(|q| Pos2::new(c.x + (q.x - c.x) * 0.45, q.y)).collect(), st));
            line(v(-0.66, 0.0), v(0.66, 0.0));
            line(v(-0.56, -0.33), v(0.56, -0.33));
            line(v(-0.56, 0.33), v(0.56, 0.33));
        }
        Ico::Plug => {
            // plug body with two prongs and a cable
            p.rect_stroke(Rect::from_min_max(c + v(-0.42, -0.2) * s, c + v(0.42, 0.32) * s), 3.0, st);
            line(v(-0.2, -0.2), v(-0.2, -0.62));
            line(v(0.2, -0.2), v(0.2, -0.62));
            line(v(0.0, 0.32), v(0.0, 0.7));
        }
        Ico::ZoomIn | Ico::ZoomOut => {
            line(v(-0.42, 0.0), v(0.42, 0.0));
            if ico == Ico::ZoomIn {
                line(v(0.0, -0.42), v(0.0, 0.42));
            }
        }
    }
}

/// Icon button. With `label`, text is shown right of the icon; `primary` uses the accent color.
pub fn button(ui: &mut egui::Ui, ico: Ico, label: Option<&str>, tip: &str, active: bool, primary: bool) -> egui::Response {
    let font = egui::FontId::proportional(13.5);
    let galley = label.map(|t| ui.painter().layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE));
    let w = 30.0 + galley.as_ref().map(|g| g.size().x + 6.0).unwrap_or(0.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let vis = ui.visuals();
    let hovered = resp.hovered();
    let (bg, fg) = if primary {
        let a = theme::accent();
        (if hovered { a.gamma_multiply(1.15) } else { a }, Color32::WHITE)
    } else if active {
        (vis.selection.bg_fill, vis.selection.stroke.color)
    } else if hovered {
        (vis.widgets.hovered.bg_fill, vis.widgets.hovered.fg_stroke.color)
    } else {
        (Color32::TRANSPARENT, vis.widgets.inactive.fg_stroke.color)
    };
    let p = ui.painter();
    if bg != Color32::TRANSPARENT {
        p.rect_filled(rect, 6.0, bg);
    }
    let ir = Rect::from_center_size(Pos2::new(rect.left() + 15.0, rect.center().y), Vec2::splat(16.0));
    paint(p, ico, ir, fg);
    if let Some(g) = galley {
        let pos = Pos2::new(rect.left() + 28.0, rect.center().y - g.size().y / 2.0);
        p.galley_with_override_text_color(pos, g, fg);
    }
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Surrounds a button group with a light background.
pub fn group<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::none()
        .fill(ui.visuals().faint_bg_color)
        .rounding(8.0)
        .inner_margin(egui::Margin::symmetric(3.0, 2.0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.set_height(28.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), add).inner
        })
        .inner
}

impl App {
    pub(super) fn top_bar(&mut self, ctx: &egui::Context, core: &mut Core) {
        egui::TopBottomPanel::top("top")
            .frame(egui::Frame::none().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin::symmetric(10.0, 6.0)))
            .show(ctx, |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // logo
                    let (lr, _) = ui.allocate_exact_size(Vec2::new(22.0, 28.0), Sense::hover());
                    let bolt = [Vec2::new(0.15, -0.75), Vec2::new(-0.45, 0.1), Vec2::new(0.0, 0.1), Vec2::new(-0.15, 0.75), Vec2::new(0.45, -0.1), Vec2::new(0.0, -0.1)];
                    let pts: Vec<Pos2> = bolt.iter().map(|q| lr.center() + *q * 11.0).collect();
                    ui.painter().add(egui::Shape::closed_line(pts.clone(), Stroke::new(1.5_f32, sel())));
                    ui.painter().add(egui::Shape::convex_polygon(pts[0..3].to_vec(), sel(), Stroke::NONE));
                    ui.painter().add(egui::Shape::convex_polygon(pts[3..6].to_vec(), sel(), Stroke::NONE));
                    ui.label(RichText::new("Circuitelier").strong().size(16.0));

                    // project name and menu
                    let name = if core.title.is_empty() { t("Untitled project").to_string() } else { core.title.clone() };
                    let short: String = if name.chars().count() > 22 { name.chars().take(21).collect::<String>() + "…" } else { name.clone() };
                    let r = button(ui, Ico::Folder, Some(&short), t("My projects: all projects and examples"), self.gallery, false);
                    if r.clicked() {
                        if self.gallery { self.gallery = false } else { self.open_gallery(core) }
                    }
                    ui.menu_button(RichText::new(t("File")).size(13.5), |ui| {
                        if ui.button(t("My projects…")).clicked() {
                            self.open_gallery(core);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button(t("Save          Ctrl+S")).on_hover_text(t("Your projects are saved automatically anyway")).clicked() {
                            self.pending = Some(Pending::Save);
                            ui.close_menu();
                        }
                        if ui.button(t("Save as…")).on_hover_text(t("Save as a .json file anywhere on your computer")).clicked() {
                            self.pending = Some(Pending::SaveAs);
                            ui.close_menu();
                        }
                        if ui.button(t("Open from file…")).clicked() {
                            self.pending = Some(Pending::Open);
                            ui.close_menu();
                        }
                    });
                    // inside a custom component: where you are and the way back
                    if let Some(name) = core.active.clone() {
                        ui.separator();
                        if ui.link(t("Main circuit")).on_hover_text(t("Back to main circuit")).clicked() {
                            let _ = core.set_active(None);
                            self.selected.clear();
                            self.selected_wire = None;
                        }
                        ui.label(RichText::new("›").color(theme::weak()));
                        ui.label(RichText::new(name).strong().color(sel()));
                    }

                    ui.add_space(6.0);
                    // simulation
                    group(ui, |ui| {
                        let (ico, txt, tip) = if core.running { (Ico::Pause, t("Pause"), t("Pause the simulation (Space)")) } else { (Ico::Play, t("Run"), t("Start the simulation (Space)")) };
                        if button(ui, ico, Some(txt), tip, false, !core.running).clicked() {
                            core.running = !core.running;
                        }
                        if button(ui, Ico::Step, None, t("Step forward (1 tick)"), false, false).clicked() {
                            core.step(1);
                        }
                        if button(ui, Ico::Reset, None, t("Reset: memories, clocks and Arduinos start over"), false, false).clicked() {
                            core.reset_sim();
                        }
                        ui.add_space(4.0);
                        ui.spacing_mut().slider_width = 80.0;
                        ui.add(egui::Slider::new(&mut core.tps, 1.0..=200_000.0).logarithmic(true).show_value(false))
                            .on_hover_text(tf!("Speed: {tps:.0} ticks per second", tps = core.tps));
                        ui.label(RichText::new(tf!("{tps:.0}/s", tps = core.tps)).small().color(theme::weak()));
                        ui.add_space(2.0);
                    });
                    // editing
                    group(ui, |ui| {
                        if button(ui, Ico::Undo, None, t("Undo (Ctrl+Z)"), false, false).clicked() {
                            core.undo();
                        }
                        if button(ui, Ico::Redo, None, t("Redo (Ctrl+Y)"), false, false).clicked() {
                            core.redo();
                        }
                        if button(ui, Ico::Trash, None, t("Clear: a new, empty circuit (the old project stays saved)"), false, false).clicked() {
                            core.clear();
                            self.selected.clear();
                        }
                    });
                    // view and tools
                    group(ui, |ui| {
                        if button(ui, Ico::Fit, None, t("Fit the whole circuit on screen"), false, false).clicked() {
                            core.fit_req = true;
                        }
                        if button(ui, Ico::Check, Some(t("Check")), t("Check the circuit before you build it for real: LED without a resistor, floating input, common ground, I2C pins..."), self.check.is_some(), false).clicked()
                            || self.check_rerun
                        {
                            self.check_rerun = false;
                            self.check = Some(crate::check::check(core));
                        }
                        if self.audio.available {
                            let muted = self.audio.muted();
                            let r = button(ui, if muted { Ico::Mute } else { Ico::Sound }, None, t("Buzzer sound: click to turn on/off, scroll the wheel over it for volume"), false, false);
                            if r.clicked() {
                                self.audio.set_muted(!muted);
                            }
                            if r.hovered() {
                                let d = ctx.input(|i| i.raw_scroll_delta.y);
                                if d != 0.0 {
                                    self.audio.set_volume(self.audio.volume() + d.signum() * 0.1);
                                    self.status = tf!("Volume: {v:.0}%", v = self.audio.volume() * 100.0);
                                }
                            }
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if button(ui, Ico::Help, None, t("Help and shortcuts"), self.show_help, false).clicked() {
                            self.show_help = !self.show_help;
                        }
                        let light = theme::light();
                        if button(ui, if light { Ico::Moon } else { Ico::Sun }, None, if light { t("Switch to dark theme") } else { t("Switch to light theme") }, false, false).clicked() {
                            theme::apply(ctx, !light);
                            theme::save_light(!light);
                        }
                        // language
                        let cur = crate::i18n::current();
                        let r = button(ui, Ico::Globe, Some(&cur.code().to_uppercase()), t("Language"), false, false);
                        let popup = ui.make_persistent_id("lang_popup");
                        if r.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(popup));
                        }
                        egui::popup_below_widget(ui, popup, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                            ui.set_min_width(130.0);
                            for l in crate::i18n::Lang::ALL {
                                if ui.selectable_label(l == cur, l.native_name()).clicked() {
                                    crate::i18n::set_current(l);
                                    theme::set_setting("language", l.code().into());
                                }
                            }
                        });
                        ui.add_space(6.0);
                        if button(ui, Ico::Plug, Some(t("Connect AI")), t("Connect Claude or another AI assistant (MCP)"), self.connect.open, false).clicked() {
                            self.connect.open = !self.connect.open;
                        }
                        ui.label(RichText::new(tf!("tick {n}", n = core.sim.ticks)).small().monospace().color(theme::weak()));
                    });
                });
            });
    }
}
