//! Library: saved projects and blocks.
//!
//! Everything lives under Documents\Circuitelier:
//!   Projects\<name>.json   the user's projects (saved automatically)
//!   Blocks\<name>.json     reusable groups of parts
//!   Trash\                 deleted projects and blocks (move them back from here to restore)
//!   settings.json          theme, language and other preferences
//! The CIRCUITELIER_LIBRARY environment variable overrides this folder (for tests).
//! A library from the old Turkish version (Documents\Devre Atölyesi) is copied over once.

use crate::engine::Core;
use crate::i18n::t;
use crate::model::{Component, ComponentDef, Kind, PinRef, Project, Wire};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

pub fn root() -> PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let env = ["CIRCUITELIER_LIBRARY", "DEVRE_KITAPLIK"].iter().find_map(|k| std::env::var(k).ok().filter(|p| !p.trim().is_empty()));
        match env {
            // a custom folder (tests): only rename an old layout inside it
            Some(p) => {
                let root = PathBuf::from(p);
                migrate(&root, &root.clone());
                root
            }
            None => {
                let root = documents().join("Circuitelier");
                migrate(&root, &documents().join("Devre Atölyesi"));
                root
            }
        }
    })
    .clone()
}

/// Folder and file names of the old Turkish version -> new names.
const OLD_NAMES: [(&str, &str); 4] = [("Projeler", "Projects"), ("Bloklar", "Blocks"), ("Silinenler", "Trash"), ("ayarlar.json", "settings.json")];

/// Copies (never moves) the old version's library into the new one, once: only names that do
/// not exist in the new library yet are copied. With `old == root` it renames in place
/// (a test library that already had the old layout).
fn migrate(root: &Path, old: &Path) {
    if !old.is_dir() {
        return;
    }
    for (o, n) in OLD_NAMES {
        let (src, dst) = (old.join(o), root.join(n));
        if !src.exists() || dst.exists() {
            continue;
        }
        if old == root {
            let _ = std::fs::rename(&src, &dst);
        } else {
            let _ = copy_all(&src, &dst);
        }
    }
}

fn copy_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_file() {
        if let Some(d) = dst.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::copy(src, dst)?;
        return Ok(());
    }
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)?.flatten() {
        copy_all(&e.path(), &dst.join(e.file_name()))?;
    }
    Ok(())
}

/// The Documents folder (finds the right place even if it was moved to OneDrive).
fn documents() -> PathBuf {
    let home = std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders", "/v", "Personal"])
            .creation_flags(0x0800_0000) // don't open a console window
            .output();
        if let Ok(o) = out {
            let text = String::from_utf8_lossy(&o.stdout);
            if let Some(line) = text.lines().find(|l| l.contains("Personal")) {
                if let Some(i) = line.find("REG_") {
                    let rest = &line[i..];
                    if let Some(j) = rest.find(char::is_whitespace) {
                        let raw = rest[j..].trim();
                        let p = expand_env(raw);
                        if !p.is_empty() && Path::new(&p).is_dir() {
                            return PathBuf::from(p);
                        }
                    }
                }
            }
        }
    }
    home.join("Documents")
}

fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(j) => {
                let name = &after[..j];
                out.push_str(&std::env::var(name).unwrap_or_default());
                rest = &after[j + 1..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn dir(name: &str) -> PathBuf {
    let d = root().join(name);
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn projects_dir() -> PathBuf {
    dir("Projects")
}
pub fn blocks_dir() -> PathBuf {
    dir("Blocks")
}
fn trash_dir() -> PathBuf {
    dir("Trash")
}

/// A name that is safe to use as a file name.
pub fn safe_name(s: &str) -> String {
    let t: String = s
        .trim()
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '-' } else { c })
        .take(60)
        .collect();
    let t = t.trim().trim_end_matches('.').to_string();
    if t.is_empty() { crate::i18n::t("Untitled").into() } else { t }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub example: bool,
}

fn list_json(d: &Path, example: bool) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(d) else { return Vec::new() };
    rd.flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")))
        .map(|p| Entry {
            name: p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            modified: std::fs::metadata(&p).and_then(|m| m.modified()).ok(),
            path: p,
            example,
        })
        .collect()
}

/// The user's projects, most recently edited first.
pub fn list_projects() -> Vec<Entry> {
    let mut v = list_json(&projects_dir(), false);
    v.sort_by(|a, b| b.modified.cmp(&a.modified));
    v
}

/// Examples shipped with the program ("examples" next to the exe or in the working folder).
pub fn examples_dir() -> Option<PathBuf> {
    let mut cands = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("examples"));
        }
    }
    cands.push(PathBuf::from("examples"));
    cands.into_iter().find(|d| d.is_dir())
}

pub fn list_examples() -> Vec<Entry> {
    let mut v = examples_dir().map(|d| list_json(&d, true)).unwrap_or_default();
    for e in &mut v {
        e.name = example_title(&e.name);
    }
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// "meteor-hunter" -> "Meteor Hunter" (a readable name from the file name).
/// Known examples get a translated title; both the old Turkish and the new English stems work.
pub fn example_title(stem: &str) -> String {
    let known = [
        ("arduino-gosteri", "arduino-demo", "Arduino Demo"),
        ("breadboard-ilk-devre", "breadboard-first-circuit", "Breadboard: First Circuit"),
        ("da4-islemci", "da4-processor", "DA-4 Processor"),
        ("ekranlar", "displays", "Displays"),
        ("meteor-avcisi", "meteor-hunter", "Meteor Hunter"),
        ("muzik-kutusu", "music-box", "Music Box"),
        ("sensorler-ve-hareket", "sensors-and-motion", "Sensors and Motion"),
        ("trafik-lambasi", "traffic-light", "Traffic Light"),
    ];
    if let Some((_, _, title)) = known.iter().find(|(tr, en, _)| *tr == stem || *en == stem) {
        return t(title).to_string();
    }
    stem.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn project_path(name: &str) -> PathBuf {
    projects_dir().join(format!("{}.json", safe_name(name)))
}

/// A free name in the projects folder: "Name", "Name (2)", "Name (3)", ...
pub fn unique_name(base: &str) -> String {
    let base = safe_name(base);
    if !project_path(&base).exists() {
        return base;
    }
    (2..).map(|n| format!("{base} ({n})")).find(|n| !project_path(n).exists()).unwrap()
}

pub fn in_library(p: &Path) -> bool {
    let (Ok(a), Ok(b)) = (p.parent().map(|x| x.to_path_buf()).unwrap_or_default().canonicalize(), projects_dir().canonicalize()) else {
        return false;
    };
    a == b
}

/// Finds the named project (the user's first, then the examples). Case-insensitive.
pub fn find_project(name: &str) -> Option<Entry> {
    let n = name.trim().to_lowercase();
    let n = n.trim_end_matches(".json");
    list_projects()
        .into_iter()
        .chain(list_examples())
        .find(|e| e.name.to_lowercase() == n || e.path.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == n))
}

pub fn rename_project(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let to = project_path(new_name);
    if to == path {
        return Ok(to);
    }
    if to.exists() {
        return Err(tf!("A project named '{name}' already exists", name = safe_name(new_name)));
    }
    std::fs::rename(path, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

pub fn duplicate_project(path: &Path) -> Result<PathBuf, String> {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let to = project_path(&unique_name(&tf!("{stem} copy", stem)));
    std::fs::copy(path, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

/// A deleted file is moved to the trash folder (Silinenler), so it can be restored.
pub fn move_to_trash(path: &Path) -> Result<PathBuf, String> {
    let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut to = trash_dir().join(&name);
    let mut n = 2;
    while to.exists() {
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        to = trash_dir().join(format!("{stem} ({n}).json"));
        n += 1;
    }
    std::fs::rename(path, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

pub fn read_project(path: &Path) -> Option<Project> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// "just now", "5 min ago", "yesterday", "12.12.2026"
pub fn ago(t: Option<SystemTime>) -> String {
    let Some(t) = t else { return String::new() };
    let s = SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
    match s {
        0..60 => crate::i18n::t("just now").into(),
        60..3600 => tf!("{n} min ago", n = s / 60),
        3600..86400 => tf!("{n} h ago", n = s / 3600),
        86400..172800 => crate::i18n::t("yesterday").into(),
        172800..604800 => tf!("{n} days ago", n = s / 86400),
        _ => {
            let days = t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() / 86400).unwrap_or(0) as i64;
            let (y, m, d) = civil(days);
            format!("{d:02}.{m:02}.{y}")
        }
    }
}

/// (year, month, day) from a Unix day number.
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ---------------------------------------------------------------- blocks

/// A connection to a part outside the block (e.g. the Arduino's D10).
/// When the block is placed and the circuit has exactly one part of that kind, it is reconnected to the same pin.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ext {
    pub inner: PinRef,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub pin: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Block {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Optional Arduino code (the program to use with the block).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code: String,
    pub components: Vec<Component>,
    pub wires: Vec<Wire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ext: Vec<Ext>,
    /// Definitions of the custom components used in the block.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub defs: Vec<ComponentDef>,
}

impl Block {
    /// Short summary of the contents, such as "2 resistor, 3 buzzer".
    pub fn summary(&self) -> String {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for c in &self.components {
            let n = if c.kind == Kind::Custom { c.def.clone() } else { c.kind.name_tr().to_lowercase() };
            match counts.iter_mut().find(|x| x.0 == n) {
                Some(x) => x.1 += 1,
                None => counts.push((n, 1)),
            }
        }
        counts.iter().map(|(n, k)| if *k > 1 { format!("{k} {n}") } else { n.clone() }).collect::<Vec<_>>().join(", ")
    }

    /// Outside connections, such as "Arduino D10, Arduino GND".
    pub fn ext_summary(&self) -> String {
        let mut v: Vec<String> = Vec::new();
        for e in &self.ext {
            let s = format!("{} {}", e.kind.name_tr(), e.pin);
            if !v.contains(&s) {
                v.push(s);
            }
        }
        v.join(", ")
    }
}

/// Makes a block from the selected parts. Wires inside the selection go into the block; wires
/// leading outside are remembered as Ext.
pub fn block_from(core: &Core, ids: &[u32], name: &str, description: &str, code: &str) -> Result<Block, String> {
    let circ = core.circuit();
    let mut comps: Vec<Component> = circ.components.iter().filter(|c| ids.contains(&c.id)).cloned().collect();
    if comps.is_empty() {
        return Err(t("Select some parts first to make a block").into());
    }
    let name = name.trim();
    if name.is_empty() {
        return Err(t("Give the block a name").into());
    }
    let (mx, my) = (comps.iter().map(|c| c.x).min().unwrap_or(0), comps.iter().map(|c| c.y).min().unwrap_or(0));
    for c in &mut comps {
        c.x -= mx;
        c.y -= my;
        c.eeprom.clear();
    }
    let inside = |id: u32| ids.contains(&id);
    let mut wires = Vec::new();
    let mut ext = Vec::new();
    for w in &circ.wires {
        match (inside(w.a.comp), inside(w.b.comp)) {
            (true, true) => wires.push(w.clone()),
            (true, false) | (false, true) => {
                let (i, o) = if inside(w.a.comp) { (&w.a, &w.b) } else { (&w.b, &w.a) };
                if let Some(oc) = circ.comp(o.comp) {
                    ext.push(Ext { inner: i.clone(), kind: oc.kind, label: oc.label.clone(), pin: o.pin.clone() });
                }
            }
            _ => {}
        }
    }
    // custom component definitions in use (nested ones included)
    let mut names: Vec<String> = comps.iter().filter(|c| c.kind == Kind::Custom).map(|c| c.def.clone()).collect();
    let mut defs: Vec<ComponentDef> = Vec::new();
    while let Some(n) = names.pop() {
        if defs.iter().any(|d| d.name == n) {
            continue;
        }
        if let Some(d) = core.project.def(&n) {
            names.extend(d.circuit.components.iter().filter(|c| c.kind == Kind::Custom).map(|c| c.def.clone()));
            defs.push(d.clone());
        }
    }
    Ok(Block { name: name.to_string(), description: description.trim().to_string(), code: code.to_string(), components: comps, wires, ext, defs })
}

pub fn block_path(name: &str) -> PathBuf {
    blocks_dir().join(format!("{}.json", safe_name(name)))
}

pub fn save_block(b: &Block, replace: bool) -> Result<PathBuf, String> {
    let p = block_path(&b.name);
    if p.exists() && !replace {
        return Err(tf!("A block named '{name}' already exists", name = &b.name));
    }
    let s = serde_json::to_string_pretty(b).map_err(|e| e.to_string())?;
    std::fs::write(&p, s).map_err(|e| e.to_string())?;
    Ok(p)
}

pub fn list_blocks() -> Vec<Block> {
    let mut v: Vec<Block> = list_json(&blocks_dir(), false)
        .into_iter()
        .filter_map(|e| serde_json::from_str::<Block>(&std::fs::read_to_string(&e.path).ok()?).ok())
        .collect();
    v.sort_by_key(|b| b.name.to_lowercase());
    v
}

pub fn find_block(name: &str) -> Option<Block> {
    let n = name.trim().to_lowercase();
    list_blocks().into_iter().find(|b| b.name.to_lowercase() == n || safe_name(&b.name).to_lowercase() == n)
}

pub fn delete_block(name: &str) -> Result<(), String> {
    let p = block_path(name);
    if !p.exists() {
        return Err(tf!("No block named '{name}'", name));
    }
    move_to_trash(&p).map(|_| ())
}

#[derive(Debug, Default)]
pub struct Placed {
    /// (id in the block, new id in the circuit)
    pub ids: Vec<(u32, u32)>,
    /// Outside connections made: "Melody.+ -> Arduino D10"
    pub connected: Vec<String>,
    /// Connections that could not be made, and why
    pub skipped: Vec<String>,
    /// The Arduino the code can be written to (the one the block connects to)
    pub arduino: Option<u32>,
}

const SHARED_PINS: [&str; 6] = ["GND", "GND2", "5V", "3V3", "VCC", "-"];

/// Places the block with its top-left corner at (x, y); if `connect`, makes the outside connections.
pub fn place_block(core: &mut Core, b: &Block, x: i32, y: i32, connect: bool) -> Result<Placed, String> {
    if let Some(cur) = core.active.clone() {
        for c in b.components.iter().filter(|c| c.kind == Kind::Custom) {
            if c.def == cur || core.project.def_contains(&c.def, &cur, 0) {
                return Err(tf!("This block contains '{name}': a component can't contain itself", name = &c.def));
            }
        }
    }
    core.snapshot();
    for d in &b.defs {
        if core.project.def(&d.name).is_none() {
            core.project.defs.push(d.clone());
        }
    }
    let mut out = Placed::default();
    let before: Vec<u32> = core.circuit().components.iter().map(|c| c.id).collect();
    {
        let circ = core.circuit_mut();
        for c in &b.components {
            let id = circ.alloc_id();
            let mut n = c.clone();
            n.id = id;
            n.x += x;
            n.y += y;
            circ.components.push(n);
            out.ids.push((c.id, id));
        }
        let map = |old: u32| out.ids.iter().find(|p| p.0 == old).map(|p| p.1);
        for w in &b.wires {
            let (Some(a), Some(bb)) = (map(w.a.comp), map(w.b.comp)) else { continue };
            let id = circ.alloc_id();
            circ.wires.push(Wire { id, a: PinRef::new(a, w.a.pin.clone()), b: PinRef::new(bb, w.b.pin.clone()) });
        }
    }
    if connect {
        for e in &b.ext {
            let Some(inner) = out.ids.iter().find(|p| p.0 == e.inner.comp).map(|p| p.1) else { continue };
            let inner_label = {
                let c = core.circuit().comp(inner);
                c.map(|c| if c.label.is_empty() { c.kind.name_tr().to_string() } else { c.label.clone() }).unwrap_or_default()
            };
            let what = format!("{}.{} -> {} {}", inner_label, e.inner.pin, e.kind.name_tr(), e.pin);
            let cands: Vec<u32> = core
                .circuit()
                .components
                .iter()
                .filter(|c| before.contains(&c.id) && c.kind == e.kind)
                .map(|c| c.id)
                .collect();
            let target = match cands.as_slice() {
                [one] => Some(*one),
                [] => None,
                many => many.iter().copied().find(|id| core.circuit().comp(*id).is_some_and(|c| !e.label.is_empty() && c.label == e.label)),
            };
            let Some(t) = target else {
                out.skipped.push(if cands.is_empty() {
                    tf!("{what}: not in the circuit", what)
                } else {
                    tf!("{what}: there is more than one, not clear which", what)
                });
                continue;
            };
            let busy = !SHARED_PINS.contains(&e.pin.as_str())
                && core.circuit().wires.iter().any(|w| (w.a.comp == t && w.a.pin == e.pin) || (w.b.comp == t && w.b.pin == e.pin));
            if busy {
                out.skipped.push(tf!("{what}: that pin is taken", what));
                continue;
            }
            if core.circuit().comp(t).map(|c| core.layout_of(c).pin(&e.pin).is_some()) != Some(true) {
                out.skipped.push(tf!("{what}: pin not found", what));
                continue;
            }
            let circ = core.circuit_mut();
            let id = circ.alloc_id();
            circ.wires.push(Wire { id, a: PinRef::new(inner, e.inner.pin.clone()), b: PinRef::new(t, e.pin.clone()) });
            out.connected.push(what);
            if e.kind == Kind::Arduino {
                out.arduino = Some(t);
            }
        }
    }
    if out.arduino.is_none() {
        out.arduino = out.ids.iter().map(|p| p.1).find(|id| core.circuit().comp(*id).is_some_and(|c| c.kind == Kind::Arduino));
    }
    core.touch();
    Ok(out)
}
