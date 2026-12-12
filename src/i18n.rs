//! Translations.
//!
//! Source strings are written in English directly in the code:
//!
//! ```ignore
//! ui.label(t("Save"));                               // plain text
//! self.status = tf!("Saved {n} parts to {name}", n, name = p.name);
//! tf!("Voltage: {v:.2} V", v = rd.v);                // format specs: .N, width, 0-pad, x/X
//! ```
//!
//! `t` looks the English text up in `i18n/<lang>.json` (key = the English text) and falls
//! back to English. `tf!` does the same for a template and then fills in the `{name}`
//! placeholders, so translators can move them around.
//!
//! The MCP server thread calls [`force_english`]: everything it returns stays in English,
//! whatever language the user picked.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Tr,
    De,
    Es,
    Fr,
    Pt,
}

impl Lang {
    pub const ALL: [Lang; 6] = [Lang::En, Lang::Tr, Lang::De, Lang::Es, Lang::Fr, Lang::Pt];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Tr => "tr",
            Lang::De => "de",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::Pt => "pt",
        }
    }

    /// The language's own name, for the language menu.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Tr => "Türkçe",
            Lang::De => "Deutsch",
            Lang::Es => "Español",
            Lang::Fr => "Français",
            Lang::Pt => "Português",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        let c = code.trim().to_ascii_lowercase();
        let c = c.split(['-', '_']).next().unwrap_or("");
        Lang::ALL.into_iter().find(|l| l.code() == c)
    }

    fn table_src(self) -> &'static str {
        match self {
            Lang::En => "{}",
            Lang::Tr => include_str!("../i18n/tr.json"),
            Lang::De => include_str!("../i18n/de.json"),
            Lang::Es => include_str!("../i18n/es.json"),
            Lang::Fr => include_str!("../i18n/fr.json"),
            Lang::Pt => include_str!("../i18n/pt.json"),
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);
static TABLES: [OnceLock<HashMap<&'static str, &'static str>>; 6] =
    [OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new()];

thread_local! {
    static FORCE_EN: Cell<bool> = const { Cell::new(false) };
}

pub fn current() -> Lang {
    Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize % Lang::ALL.len()]
}

pub fn set_current(l: Lang) {
    let i = Lang::ALL.iter().position(|x| *x == l).unwrap_or(0);
    CURRENT.store(i as u8, Ordering::Relaxed);
}

/// Everything translated on this thread stays English (used by the MCP server).
pub fn force_english() {
    FORCE_EN.with(|f| f.set(true));
}

/// The language text is shown in on this thread.
pub fn effective() -> Lang {
    if FORCE_EN.with(|f| f.get()) { Lang::En } else { current() }
}

fn table(l: Lang) -> &'static HashMap<&'static str, &'static str> {
    let i = Lang::ALL.iter().position(|x| *x == l).unwrap_or(0);
    TABLES[i].get_or_init(|| {
        let map: HashMap<String, String> = serde_json::from_str(l.table_src()).unwrap_or_else(|e| {
            eprintln!("i18n/{}.json: {e}", l.code());
            HashMap::new()
        });
        map.into_iter()
            .filter(|(k, v)| !k.starts_with('_') && !v.is_empty())
            .map(|(k, v)| (&*Box::leak(k.into_boxed_str()), &*Box::leak(v.into_boxed_str())))
            .collect()
    })
}

/// Translates an English text into the current language.
pub fn t(s: &str) -> &str {
    let l = effective();
    if l == Lang::En {
        return s;
    }
    table(l).get(s).copied().unwrap_or(s)
}

/// Like [`t`], for a text that is only known at run time (returns English when missing).
pub fn t_owned(s: &str) -> String {
    t(s).to_string()
}

/// A value for a `tf!` placeholder.
pub enum Arg {
    S(String),
    F(f64),
    I(i128),
}

macro_rules! arg_from {
    (int: $($t:ty),*) => { $(
        impl From<$t> for Arg { fn from(v: $t) -> Self { Arg::I(v as i128) } }
        impl From<&$t> for Arg { fn from(v: &$t) -> Self { Arg::I(*v as i128) } }
    )* };
    (float: $($t:ty),*) => { $(
        impl From<$t> for Arg { fn from(v: $t) -> Self { Arg::F(v as f64) } }
        impl From<&$t> for Arg { fn from(v: &$t) -> Self { Arg::F(*v as f64) } }
    )* };
}
arg_from!(int: i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);
arg_from!(float: f32, f64);
impl From<String> for Arg {
    fn from(v: String) -> Self {
        Arg::S(v)
    }
}
impl From<&String> for Arg {
    fn from(v: &String) -> Self {
        Arg::S(v.clone())
    }
}
impl From<&str> for Arg {
    fn from(v: &str) -> Self {
        Arg::S(v.to_string())
    }
}
impl From<&&str> for Arg {
    fn from(v: &&str) -> Self {
        Arg::S(v.to_string())
    }
}
impl From<char> for Arg {
    fn from(v: char) -> Self {
        Arg::S(v.to_string())
    }
}
impl From<bool> for Arg {
    fn from(v: bool) -> Self {
        Arg::S(v.to_string())
    }
}
impl From<&char> for Arg {
    fn from(v: &char) -> Self {
        Arg::S(v.to_string())
    }
}
impl From<&bool> for Arg {
    fn from(v: &bool) -> Self {
        Arg::S(v.to_string())
    }
}
impl From<std::borrow::Cow<'_, str>> for Arg {
    fn from(v: std::borrow::Cow<'_, str>) -> Self {
        Arg::S(v.into_owned())
    }
}

fn apply_spec(a: &Arg, spec: &str) -> String {
    // spec: [0][width][.prec][x|X|b]
    let mut s = spec;
    let zero = s.starts_with('0') && s.len() > 1;
    if zero {
        s = &s[1..];
    }
    let (radix, s) = match s.chars().last() {
        Some('x') => (Some('x'), &s[..s.len() - 1]),
        Some('X') => (Some('X'), &s[..s.len() - 1]),
        Some('b') => (Some('b'), &s[..s.len() - 1]),
        _ => (None, s),
    };
    let (w, prec) = match s.split_once('.') {
        Some((w, p)) => (w.parse::<usize>().unwrap_or(0), p.parse::<usize>().ok()),
        None => (s.parse::<usize>().unwrap_or(0), None),
    };
    let body = match (a, radix, prec) {
        (Arg::I(v), Some('x'), _) => format!("{v:x}"),
        (Arg::I(v), Some('X'), _) => format!("{v:X}"),
        (Arg::I(v), Some('b'), _) => format!("{v:b}"),
        (Arg::F(v), _, Some(p)) => format!("{v:.p$}"),
        (Arg::I(v), _, Some(p)) => format!("{:.p$}", *v as f64),
        (Arg::F(v), _, None) => format!("{v}"),
        (Arg::I(v), _, None) => format!("{v}"),
        (Arg::S(v), _, _) => v.clone(),
    };
    let n = body.chars().count();
    if n >= w {
        body
    } else if zero {
        let neg = body.starts_with('-');
        let digits = if neg { &body[1..] } else { &body[..] };
        format!("{}{}{}", if neg { "-" } else { "" }, "0".repeat(w - n), digits)
    } else if matches!(a, Arg::S(_)) {
        format!("{body}{}", " ".repeat(w - n))
    } else {
        format!("{}{body}", " ".repeat(w - n))
    }
}

/// Fills `{name}` / `{name:spec}` placeholders; `{{` and `}}` are literal braces.
pub fn fill(template: &str, args: &[(&str, Arg)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut it = template.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '{' if matches!(it.peek(), Some((_, '{'))) => {
                it.next();
                out.push('{');
            }
            '}' if matches!(it.peek(), Some((_, '}'))) => {
                it.next();
                out.push('}');
            }
            '{' => {
                let rest = &template[i + 1..];
                match rest.find('}') {
                    Some(end) => {
                        let inner = &rest[..end];
                        let (name, spec) = inner.split_once(':').unwrap_or((inner, ""));
                        match args.iter().find(|(k, _)| *k == name) {
                            Some((_, a)) => out.push_str(&apply_spec(a, spec)),
                            None => {
                                out.push('{');
                                out.push_str(inner);
                                out.push('}');
                            }
                        }
                        for _ in 0..inner.chars().count() + 1 {
                            it.next();
                        }
                    }
                    None => out.push('{'),
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// Translated, formatted text. `tf!("Hello {name}, {n} parts", name, n = list.len())`
#[macro_export]
macro_rules! tf {
    ($s:literal $(,)?) => {
        $crate::i18n::t($s).to_string()
    };
    ($s:literal, $($rest:tt)+) => {{
        let mut args: Vec<(&str, $crate::i18n::Arg)> = Vec::new();
        $crate::tf!(@args args; $($rest)+);
        $crate::i18n::fill($crate::i18n::t($s), &args)
    }};
    (@args $a:ident; $k:ident = $v:expr, $($rest:tt)+) => {
        $a.push((stringify!($k), $crate::i18n::Arg::from($v)));
        $crate::tf!(@args $a; $($rest)+);
    };
    (@args $a:ident; $k:ident = $v:expr $(,)?) => {
        $a.push((stringify!($k), $crate::i18n::Arg::from($v)));
    };
    (@args $a:ident; $k:ident, $($rest:tt)+) => {
        $a.push((stringify!($k), $crate::i18n::Arg::from(&$k)));
        $crate::tf!(@args $a; $($rest)+);
    };
    (@args $a:ident; $k:ident $(,)?) => {
        $a.push((stringify!($k), $crate::i18n::Arg::from(&$k)));
    };
}

// ---- language setting ----

/// Picks the language at start-up: the saved choice, else the system language, else English.
pub fn init() {
    let saved = std::fs::read_to_string(crate::library::root().join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("language").and_then(|l| l.as_str()).and_then(Lang::from_code));
    set_current(saved.or_else(system_lang).unwrap_or(Lang::En));
}

/// The operating system's language (Windows: the user's locale), if it is one we have.
pub fn system_lang() -> Option<Lang> {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(var) {
            if let Some(l) = Lang::from_code(&v) {
                return Some(l);
            }
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .args(["query", r"HKCU\Control Panel\International", "/v", "LocaleName"])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout);
        let code = s.lines().find(|l| l.contains("LocaleName"))?.split_whitespace().last()?.to_string();
        return Lang::from_code(&code);
    }
    #[allow(unreachable_code)]
    None
}

/// Compile-time check of every `tf!` form.
#[allow(dead_code)]
fn _macro_forms(name: &str, owned: String, n: usize, v: f32, ch: char) -> Vec<String> {
    vec![
        tf!("plain"),
        tf!("{name}", name),
        tf!("{owned} {n}", owned, n),
        tf!("{x:.2} {y:02X}", x = v, y = n as u8),
        tf!("{c} {name}", c = ch, name,),
        tf!("{s}", s = owned.as_str()),
        tf!("{s}", s = format!("{n}")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_specs() {
        let a = vec![("v", Arg::from(3.14159_f32)), ("n", Arg::from(7_u8)), ("s", Arg::from("ab"))];
        assert_eq!(fill("{v:.2} V, {n:02X}, {s}, {{x}}", &a), "3.14 V, 07, ab, {x}");
        assert_eq!(fill("{missing}", &a), "{missing}");
    }
}
