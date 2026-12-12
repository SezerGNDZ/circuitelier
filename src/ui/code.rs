//! Code editor: syntax highlighting, line numbers, error line highlighting.

use super::*;
use egui::text::{LayoutJob, TextFormat};

#[derive(Clone, Copy, PartialEq)]
pub enum Lang {
    Cpp,
    AvrAsm,
    Da4Asm,
}

struct Pal {
    text: Color32,
    kw: Color32,
    ty: Color32,
    func: Color32,
    num: Color32,
    string: Color32,
    comment: Color32,
    pre: Color32,
    konst: Color32,
}

fn pal() -> Pal {
    if theme::light() {
        Pal {
            text: Color32::from_rgb(30, 34, 46),
            kw: Color32::from_rgb(160, 40, 150),
            ty: Color32::from_rgb(20, 110, 160),
            func: Color32::from_rgb(150, 90, 0),
            num: Color32::from_rgb(20, 130, 90),
            string: Color32::from_rgb(170, 60, 20),
            comment: Color32::from_rgb(120, 128, 140),
            pre: Color32::from_rgb(110, 80, 190),
            konst: Color32::from_rgb(0, 120, 140),
        }
    } else {
        Pal {
            text: Color32::from_rgb(214, 218, 228),
            kw: Color32::from_rgb(220, 140, 230),
            ty: Color32::from_rgb(110, 190, 250),
            func: Color32::from_rgb(240, 200, 120),
            num: Color32::from_rgb(150, 220, 150),
            string: Color32::from_rgb(240, 160, 110),
            comment: Color32::from_rgb(110, 120, 138),
            pre: Color32::from_rgb(180, 150, 255),
            konst: Color32::from_rgb(110, 220, 220),
        }
    }
}

const CPP_KW: &[&str] = &[
    "if", "else", "for", "while", "do", "switch", "case", "default", "break", "continue", "return", "goto", "sizeof",
    "struct", "class", "enum", "union", "typedef", "static", "const", "volatile", "extern", "inline", "new", "delete",
    "public", "private", "protected", "namespace", "using", "template", "typename", "true", "false", "nullptr",
    "constexpr", "this", "operator", "virtual",
];
const CPP_TY: &[&str] = &[
    "void", "int", "long", "short", "char", "float", "double", "bool", "boolean", "byte", "word", "unsigned", "signed",
    "uint8_t", "uint16_t", "uint32_t", "uint64_t", "int8_t", "int16_t", "int32_t", "int64_t", "size_t", "String",
    "auto",
];
const ARD_CONST: &[&str] = &[
    "HIGH", "LOW", "INPUT", "OUTPUT", "INPUT_PULLUP", "LED_BUILTIN", "A0", "A1", "A2", "A3", "A4", "A5", "PI",
    "DEC", "HEX", "BIN", "CHANGE", "RISING", "FALLING", "Serial", "Wire", "EEPROM", "PORTB", "PORTC", "PORTD",
    "DDRB", "DDRC", "DDRD", "PINB", "PINC", "PIND", "TCCR1A", "TCCR1B", "TCCR2A", "TCCR2B", "OCR1A", "OCR2A", "TIMSK1",
    "TIMSK2", "TCNT1", "TCNT2", "SREG",
];
const ASM_DIR: &[&str] = &[".org", ".equ", ".def", ".db", ".dw", ".include", ".global", ".section", ".byte", ".word"];

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Turns code into a colored LayoutJob.
pub fn highlight(code: &str, lang: Lang, font: FontId) -> LayoutJob {
    let p = pal();
    let mut job = LayoutJob::default();
    let fmt = |c: Color32| TextFormat { font_id: font.clone(), color: c, ..Default::default() };
    let push = |job: &mut LayoutJob, s: &str, c: Color32| job.append(s, 0.0, fmt(c));
    let comment_start: &[&str] = match lang {
        Lang::Cpp => &["//"],
        Lang::AvrAsm | Lang::Da4Asm => &[";", "//"],
    };
    let mut in_block = false;
    for line in code.split_inclusive('\n') {
        let mut rest = line;
        // preprocessor line
        if lang == Lang::Cpp && !in_block && rest.trim_start().starts_with('#') {
            let cut = rest.find("//").unwrap_or(rest.len());
            let (pre, tail) = rest.split_at(cut);
            // the file name inside #include <...> keeps the text color
            push(&mut job, pre, p.pre);
            if !tail.is_empty() {
                push(&mut job, tail, p.comment);
            }
            continue;
        }
        while !rest.is_empty() {
            if in_block {
                match rest.find("*/") {
                    Some(e) => {
                        push(&mut job, &rest[..e + 2], p.comment);
                        rest = &rest[e + 2..];
                        in_block = false;
                    }
                    None => {
                        push(&mut job, rest, p.comment);
                        rest = "";
                    }
                }
                continue;
            }
            if comment_start.iter().any(|cs| rest.starts_with(cs)) {
                push(&mut job, rest, p.comment);
                break;
            }
            if lang == Lang::Cpp && rest.starts_with("/*") {
                in_block = true;
                push(&mut job, "/*", p.comment);
                rest = &rest[2..];
                continue;
            }
            let c = rest.chars().next().unwrap();
            if c == '"' || c == '\'' {
                let mut end = rest.len();
                let mut esc = false;
                for (i, ch) in rest.char_indices().skip(1) {
                    if esc {
                        esc = false;
                    } else if ch == '\\' {
                        esc = true;
                    } else if ch == c {
                        end = i + ch.len_utf8();
                        break;
                    } else if ch == '\n' {
                        end = i;
                        break;
                    }
                }
                push(&mut job, &rest[..end], p.string);
                rest = &rest[end..];
                continue;
            }
            if c.is_ascii_digit() {
                let end = rest.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '.' || ch == '_')).unwrap_or(rest.len());
                push(&mut job, &rest[..end], p.num);
                rest = &rest[end..];
                continue;
            }
            if is_ident(c) || (c == '.' && lang == Lang::AvrAsm) || (c == '$' && lang != Lang::Cpp) {
                let end = rest.char_indices().skip(1).find(|(_, ch)| !is_ident(*ch)).map(|(i, _)| i).unwrap_or(rest.len());
                let w = &rest[..end];
                let after = rest[end..].trim_start();
                let col = match lang {
                    Lang::Cpp => {
                        if CPP_KW.contains(&w) {
                            p.kw
                        } else if CPP_TY.contains(&w) {
                            p.ty
                        } else if ARD_CONST.contains(&w) || (w.len() > 1 && w.chars().all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_') && w.chars().next().is_some_and(|ch| ch.is_ascii_uppercase())) {
                            p.konst
                        } else if after.starts_with('(') {
                            p.func
                        } else {
                            p.text
                        }
                    }
                    Lang::AvrAsm | Lang::Da4Asm => {
                        let lw = w.to_ascii_lowercase();
                        let first = job.text.rsplit('\n').next().map(|l| l.trim().is_empty()).unwrap_or(true);
                        if ASM_DIR.contains(&lw.as_str()) {
                            p.pre
                        } else if after.starts_with(':') {
                            p.func
                        } else if first {
                            p.kw
                        } else if lang == Lang::AvrAsm && (lw.starts_with('r') && lw[1..].parse::<u8>().is_ok() || ["x", "y", "z", "xl", "xh", "yl", "yh", "zl", "zh"].contains(&lw.as_str())) {
                            p.ty
                        } else if w.starts_with('$') {
                            p.num
                        } else {
                            p.konst
                        }
                    }
                };
                push(&mut job, w, col);
                rest = &rest[end..];
                continue;
            }
            let len = c.len_utf8();
            push(&mut job, &rest[..len], p.text);
            rest = &rest[len..];
        }
    }
    job
}

/// Line numbers from error messages containing "line N" (or the older Turkish "satır N").
pub fn error_lines(msg: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for marker in ["line ", "satır "] {
        let mut s = msg;
        while let Some(i) = s.find(marker) {
            // whole word only ("line 3", not "inline 3")
            let word_start = !s[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric());
            s = &s[i + marker.len()..];
            if !word_start {
                continue;
            }
            let n: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = n.parse::<usize>() {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
    }
    out
}

/// Colored code editor with line numbers. Returns true if the code changed.
pub fn editor(ui: &mut egui::Ui, salt: impl std::hash::Hash, code: &mut String, lang: Lang, errors: &[usize], max_h: f32) -> bool {
    let font = FontId::monospace(13.0);
    let row_h = ui.fonts(|f| f.row_height(&font));
    let lines = code.split('\n').count().max(1);
    let mut changed = false;
    let vis = ui.visuals().clone();
    let bg = if theme::light() { Color32::from_rgb(250, 251, 253) } else { Color32::from_rgb(19, 21, 26) };
    let gutter_bg = if theme::light() { Color32::from_rgb(238, 241, 246) } else { Color32::from_rgb(25, 28, 34) };
    egui::Frame::none()
        .fill(bg)
        .rounding(8.0)
        .stroke(vis.widgets.noninteractive.bg_stroke)
        .show(ui, |ui| {
            egui::ScrollArea::both().id_salt(salt).max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let digits = lines.to_string().len().max(2) as f32;
                    let gw = digits * 8.0 + 18.0;
                    let (gr, _) = ui.allocate_exact_size(Vec2::new(gw, row_h * lines as f32 + 8.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(gr, egui::Rounding { nw: 8.0, sw: 8.0, ..Default::default() }, gutter_bg);
                    for i in 0..lines {
                        let y = gr.top() + 4.0 + row_h * i as f32;
                        let err = errors.contains(&(i + 1));
                        if err {
                            let full = Rect::from_min_size(Pos2::new(gr.left(), y), Vec2::new(ui.clip_rect().right() - gr.left(), row_h));
                            p.rect_filled(full, 0.0, Color32::from_rgba_unmultiplied(230, 60, 50, if theme::light() { 40 } else { 50 }));
                            p.circle_filled(Pos2::new(gr.left() + 6.0, y + row_h / 2.0), 3.0, theme::err());
                        }
                        let col = if err { theme::err() } else { theme::weak().gamma_multiply(0.8) };
                        p.text(Pos2::new(gr.right() - 8.0, y + row_h / 2.0), Align2::RIGHT_CENTER, format!("{}", i + 1), font.clone(), col);
                    }
                    let f2 = font.clone();
                    let mut layouter = move |ui: &egui::Ui, s: &str, _w: f32| {
                        let job = highlight(s, lang, f2.clone());
                        ui.fonts(|f| f.layout_job(job))
                    };
                    let r = ui.add(
                        egui::TextEdit::multiline(code)
                            .font(font.clone())
                            .code_editor()
                            .frame(false)
                            .margin(egui::Margin { left: 8.0, right: 8.0, top: 4.0, bottom: 4.0 })
                            .desired_rows(lines.max(8))
                            .desired_width(f32::INFINITY)
                            .lock_focus(true)
                            .layouter(&mut layouter),
                    );
                    changed = r.changed();
                });
            });
        });
    changed
}
