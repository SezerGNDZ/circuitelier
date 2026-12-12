//! Theme: dark and light. Every UI and canvas color that changes with the theme comes from here.
//! Parts' own colors (the Arduino blue, LEDs, displays) are the same in both themes.

use eframe::egui::{self, Color32, Rounding, Stroke};
use std::sync::atomic::{AtomicBool, Ordering};

static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

fn pick(dark: Color32, light_c: Color32) -> Color32 {
    if light() { light_c } else { dark }
}
const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

// ---- canvas ----
pub fn bg() -> Color32 {
    pick(rgb(22, 24, 29), rgb(247, 248, 251))
}
pub fn grid() -> Color32 {
    pick(rgb(48, 52, 60), rgb(206, 211, 221))
}
/// Selection highlight
pub fn sel() -> Color32 {
    pick(rgb(255, 210, 60), rgb(232, 140, 0))
}
/// Line color of electrical symbols
pub fn sym_col() -> Color32 {
    pick(rgb(200, 206, 222), rgb(52, 58, 74))
}
/// Symbol / wire carrying current
pub fn cur_col() -> Color32 {
    pick(rgb(110, 205, 255), rgb(0, 128, 214))
}
/// Electrical wire with no current
pub fn ewire_idle() -> Color32 {
    pick(rgb(112, 122, 142), rgb(128, 136, 154))
}
/// Part labels on the canvas
pub fn label() -> Color32 {
    pick(rgb(200, 205, 225), rgb(44, 50, 64))
}
/// Measurement text on the canvas (V, mA)
pub fn meter() -> Color32 {
    pick(rgb(120, 215, 255), rgb(0, 110, 190))
}

// ---- UI ----
/// Section titles
pub fn head() -> Color32 {
    pick(rgb(170, 180, 210), rgb(70, 82, 112))
}
/// Faded text
pub fn weak() -> Color32 {
    pick(rgb(150, 154, 166), rgb(110, 116, 130))
}
pub fn ok() -> Color32 {
    pick(rgb(120, 210, 150), rgb(24, 140, 70))
}
pub fn warn() -> Color32 {
    pick(rgb(255, 196, 90), rgb(190, 110, 0))
}
pub fn err() -> Color32 {
    pick(rgb(255, 120, 110), rgb(200, 40, 40))
}
/// AI-related text
pub fn ai() -> Color32 {
    pick(rgb(150, 180, 255), rgb(60, 90, 200))
}
/// Accent (primary buttons, selected tab)
pub fn accent() -> Color32 {
    pick(rgb(74, 132, 230), rgb(42, 110, 220))
}
/// Card background (gallery, sections)
pub fn card() -> Color32 {
    pick(rgb(38, 42, 52), rgb(255, 255, 255))
}
pub fn card_hover() -> Color32 {
    pick(rgb(48, 53, 66), rgb(240, 244, 252))
}
pub fn card_line() -> Color32 {
    pick(rgb(60, 66, 80), rgb(214, 219, 228))
}
pub fn thumb_bg() -> Color32 {
    pick(rgb(22, 24, 30), rgb(238, 241, 246))
}
pub fn text() -> Color32 {
    pick(rgb(232, 232, 238), rgb(28, 32, 42))
}

/// Sets up egui visuals for the theme.
pub fn apply(ctx: &egui::Context, light_on: bool) {
    LIGHT.store(light_on, Ordering::Relaxed);
    let mut v = if light_on { egui::Visuals::light() } else { egui::Visuals::dark() };
    let r6 = Rounding::same(6.0);
    if light_on {
        v.panel_fill = rgb(240, 242, 246);
        v.window_fill = rgb(252, 252, 254);
        v.extreme_bg_color = rgb(255, 255, 255);
        v.faint_bg_color = rgb(234, 237, 242);
        v.code_bg_color = rgb(236, 239, 244);
        v.window_stroke = Stroke::new(1.0_f32, rgb(206, 211, 220));
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, rgb(216, 220, 228));
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, rgb(40, 44, 56));
        v.widgets.inactive.bg_fill = rgb(226, 230, 237);
        v.widgets.inactive.weak_bg_fill = rgb(226, 230, 237);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, rgb(30, 34, 46));
        v.widgets.hovered.bg_fill = rgb(212, 220, 234);
        v.widgets.hovered.weak_bg_fill = rgb(212, 220, 234);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, rgb(150, 170, 210));
        v.widgets.active.bg_fill = rgb(196, 208, 230);
        v.widgets.active.weak_bg_fill = rgb(196, 208, 230);
        v.selection.bg_fill = rgb(190, 212, 250);
        v.selection.stroke = Stroke::new(1.0_f32, rgb(30, 80, 180));
        v.hyperlink_color = rgb(30, 90, 200);
    } else {
        v.panel_fill = rgb(27, 29, 35);
        v.window_fill = rgb(32, 35, 42);
        v.extreme_bg_color = rgb(18, 20, 24);
        v.faint_bg_color = rgb(34, 37, 45);
        v.code_bg_color = rgb(20, 22, 27);
        v.window_stroke = Stroke::new(1.0_f32, rgb(58, 63, 76));
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, rgb(46, 50, 60));
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, rgb(205, 208, 218));
        v.widgets.inactive.bg_fill = rgb(44, 48, 58);
        v.widgets.inactive.weak_bg_fill = rgb(44, 48, 58);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, rgb(222, 225, 234));
        v.widgets.hovered.bg_fill = rgb(58, 64, 78);
        v.widgets.hovered.weak_bg_fill = rgb(58, 64, 78);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, rgb(96, 110, 140));
        v.widgets.active.bg_fill = rgb(70, 78, 96);
        v.widgets.active.weak_bg_fill = rgb(70, 78, 96);
        v.selection.bg_fill = rgb(44, 86, 160);
        v.selection.stroke = Stroke::new(1.0_f32, rgb(190, 214, 255));
        v.hyperlink_color = rgb(120, 170, 255);
    }
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.rounding = r6;
    }
    v.window_rounding = Rounding::same(10.0);
    v.menu_rounding = Rounding::same(8.0);
    v.window_shadow = egui::epaint::Shadow { offset: egui::vec2(0.0, 6.0), blur: 22.0, spread: 0.0, color: Color32::from_black_alpha(if light_on { 40 } else { 110 }) };
    v.popup_shadow = egui::epaint::Shadow { offset: egui::vec2(0.0, 4.0), blur: 14.0, spread: 0.0, color: Color32::from_black_alpha(if light_on { 30 } else { 90 }) };
    v.striped = true;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(7.0, 5.0);
        s.spacing.button_padding = egui::vec2(8.0, 4.0);
        s.spacing.menu_margin = egui::Margin::same(8.0);
        s.spacing.window_margin = egui::Margin::same(12.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.scroll.floating = true;
        use egui::{FontFamily, FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(14.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(11.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(19.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace));
    });
}

// ---- persistent settings ----
fn settings_path() -> std::path::PathBuf {
    crate::library::root().join("settings.json")
}

fn read_settings() -> serde_json::Value {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}))
}

/// Reads a value from the settings file.
pub fn setting(key: &str) -> Option<serde_json::Value> {
    read_settings().get(key).cloned()
}

/// Writes a value to the settings file (other settings are kept).
pub fn set_setting(key: &str, val: serde_json::Value) {
    let p = settings_path();
    let mut v = read_settings();
    v[key] = val;
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&p, serde_json::to_string_pretty(&v).unwrap_or_default());
}

/// Reads a setting under its new English key, falling back to the old Turkish key
/// written by earlier versions.
pub fn setting_or_old(key: &str, old_key: &str) -> Option<serde_json::Value> {
    let v = read_settings();
    v.get(key).or_else(|| v.get(old_key)).cloned()
}

pub fn load_light() -> bool {
    // "theme": "light"/"dark"; older versions wrote "tema": "açık"/"koyu".
    setting_or_old("theme", "tema")
        .and_then(|t| t.as_str().map(|t| t == "light" || t == "açık"))
        .unwrap_or(false)
}

pub fn save_light(light_on: bool) {
    set_setting("theme", serde_json::Value::String(if light_on { "light" } else { "dark" }.into()));
}
