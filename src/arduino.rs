//! Compiles Arduino sketches (C++) and AVR assembly.
//!
//! Uses the `arduino-cli` installed on the computer (it comes with Arduino IDE 2). Compiling
//! must run on a separate thread, without holding the app lock.

use crate::i18n::t;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

pub const DEFAULT_SKETCH: &str = r#"// Yanıp sönen LED: 13. pindeki LED (kartta "L") yarım saniyede bir yanar.
void setup() {
  pinMode(13, OUTPUT);
  Serial.begin(9600);
  Serial.println("Merhaba! Arduino calisiyor.");
}

void loop() {
  digitalWrite(13, HIGH);
  delay(500);
  digitalWrite(13, LOW);
  delay(500);
}
"#;

pub const DEFAULT_ASM: &str = r#"; AVR assembly: 13. pin (PB5) yanıp söner.
; PORTB, DDRB gibi adlar hazır; 'out' ve 'sbi' ile kullanılabilir.
.global main
main:
    sbi DDRB, 5        ; PB5 çıkış
dongu:
    sbi PORTB, 5       ; yak
    rcall bekle
    cbi PORTB, 5       ; söndür
    rcall bekle
    rjmp dongu

; ~0.5 sn bekleme (16 MHz)
bekle:
    ldi r18, 41
d1: ldi r19, 255
d2: ldi r20, 255
d3: dec r20
    brne d3
    dec r19
    brne d2
    dec r18
    brne d1
    ret
"#;

/// The precompiled default program shipped with the app (DEFAULT_SKETCH).
pub const DEFAULT_HEX: &str = include_str!("blink.hex");

pub struct Built {
    pub hex: String,
    pub info: String,
}

static LOCK: Mutex<()> = Mutex::new(());

/// Finds arduino-cli.
pub fn find_cli() -> Option<PathBuf> {
    if let Some(p) = ["CIRCUITELIER_ARDUINO_CLI", "DEVRE_ARDUINO_CLI"].iter().find_map(|k| std::env::var(k).ok()) {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    let rel = ["resources", "app", "lib", "backend", "resources", "arduino-cli.exe"];
    let mut cands: Vec<PathBuf> = Vec::new();
    for var in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(var) {
            let mut p = PathBuf::from(&base);
            if var == "LOCALAPPDATA" {
                p.push("Programs");
            }
            p.push("Arduino IDE");
            for r in rel {
                p.push(r);
            }
            cands.push(p);
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            cands.push(dir.join("arduino-cli.exe"));
            cands.push(dir.join("arduino-cli"));
        }
    }
    cands.into_iter().find(|p| p.is_file())
}

/// Arduino libraries embedded in the program (OLED, graphics, servo): written to disk before compiling.
const BUNDLED_LIBS: &[(&str, &str)] = &[
    ("DA_GFX/library.properties", include_str!("../libs/DA_GFX/library.properties")),
    ("DA_GFX/src/Adafruit_GFX.cpp", include_str!("../libs/DA_GFX/src/Adafruit_GFX.cpp")),
    ("DA_GFX/src/Adafruit_GFX.h", include_str!("../libs/DA_GFX/src/Adafruit_GFX.h")),
    ("DA_GFX/src/da_font5x7.h", include_str!("../libs/DA_GFX/src/da_font5x7.h")),
    ("DA_Keypad/library.properties", include_str!("../libs/DA_Keypad/library.properties")),
    ("DA_Keypad/src/Key.cpp", include_str!("../libs/DA_Keypad/src/Key.cpp")),
    ("DA_Keypad/src/Key.h", include_str!("../libs/DA_Keypad/src/Key.h")),
    ("DA_Keypad/src/Keypad.cpp", include_str!("../libs/DA_Keypad/src/Keypad.cpp")),
    ("DA_Keypad/src/Keypad.h", include_str!("../libs/DA_Keypad/src/Keypad.h")),
    ("DA_SSD1306/library.properties", include_str!("../libs/DA_SSD1306/library.properties")),
    ("DA_SSD1306/src/Adafruit_SSD1306.cpp", include_str!("../libs/DA_SSD1306/src/Adafruit_SSD1306.cpp")),
    ("DA_SSD1306/src/Adafruit_SSD1306.h", include_str!("../libs/DA_SSD1306/src/Adafruit_SSD1306.h")),
    ("DA_Servo/library.properties", include_str!("../libs/DA_Servo/library.properties")),
    ("DA_Servo/src/Servo.cpp", include_str!("../libs/DA_Servo/src/Servo.cpp")),
    ("DA_Servo/src/Servo.h", include_str!("../libs/DA_Servo/src/Servo.h")),
];

/// Which real libraries each embedded library stands in for. If the real ones are installed,
/// they are used instead (OLED and graphics depend on each other, so they are chosen together).
const REAL_FOR: &[(&str, &[&str])] = &[
    ("DA_GFX", &["Adafruit GFX Library", "Adafruit SSD1306", "Adafruit BusIO"]),
    ("DA_SSD1306", &["Adafruit GFX Library", "Adafruit SSD1306", "Adafruit BusIO"]),
    ("DA_Keypad", &["Keypad"]),
    ("DA_Servo", &["Servo"]),
];

/// The Arduino IDE's own library folder (e.g. Servo): the command-line arduino-cli doesn't look here by itself.
fn ide_builtin_libs() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var("LOCALAPPDATA").ok()?).join("Arduino15").join("libraries");
    p.is_dir().then_some(p)
}

/// Names of the installed real libraries (arduino-cli lib list + the IDE folder).
fn installed_libs(cli: &std::path::Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut cmd = Command::new(cli);
    cmd.args(["lib", "list", "--format", "json"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    if let Ok(o) = cmd.output() {
        fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
            match v {
                serde_json::Value::Object(m) => {
                    if let (Some(serde_json::Value::String(n)), true) = (m.get("name"), m.contains_key("install_dir") || m.contains_key("location")) {
                        out.push(n.clone());
                    }
                    m.values().for_each(|x| walk(x, out));
                }
                serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
                _ => {}
            }
        }
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&o.stdout) {
            walk(&v, &mut names);
        }
    }
    if let Some(dir) = ide_builtin_libs() {
        if let Ok(rd) = std::fs::read_dir(dir) {
            names.extend(rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()));
        }
    }
    names
}

/// Writes the embedded libraries whose real version isn't installed to a temp folder and returns the folder.
fn write_libs(installed: &[String]) -> Option<std::path::PathBuf> {
    let need: Vec<&str> = REAL_FOR
        .iter()
        .filter(|(_, real)| !real.iter().all(|r| installed.iter().any(|i| i == r)))
        .map(|(da, _)| *da)
        .collect();
    if need.is_empty() {
        return None;
    }
    let dir = std::env::temp_dir().join("circuitelier").join(format!("kutuphaneler-{}", need.join("-")));
    for (rel, text) in BUNDLED_LIBS {
        if !need.iter().any(|d| rel.starts_with(&format!("{d}/"))) {
            continue;
        }
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent()?).ok()?;
        if std::fs::read_to_string(&p).ok().as_deref() != Some(*text) {
            std::fs::write(&p, text).ok()?;
        }
    }
    Some(dir)
}

/// Compiles the code. `asm`: the code is plain AVR assembly (must have a main label).
pub fn compile(code: &str, asm: bool) -> Result<Built, String> {
    let cli = find_cli().ok_or(t(
        "Compiler not found. Install Arduino IDE 2 (arduino.cc) or set the DEVRE_ARDUINO_CLI environment \
         variable to the path of arduino-cli.",
    ))?;
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join("circuitelier").join(if asm { "asm" } else { "cpp" });
    let dir = root.join("cizim");
    let out = root.join("cikti");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&out);
    let asm_pre = "#define __SFR_OFFSET 0\n#include <avr/io.h>\n";
    if asm {
        std::fs::write(dir.join("cizim.ino"), "// assembly program: program.S\n").map_err(|e| e.to_string())?;
        std::fs::write(dir.join("program.S"), format!("{asm_pre}{code}\n")).map_err(|e| e.to_string())?;
    } else {
        std::fs::write(dir.join("cizim.ino"), code).map_err(|e| e.to_string())?;
    }
    let mut cmd = Command::new(&cli);
    cmd.args(["compile", "-v", "--fqbn", "arduino:avr:uno", "--output-dir"]).arg(&out);
    let installed = installed_libs(&cli);
    if let Some(libs) = write_libs(&installed) {
        cmd.arg("--libraries").arg(libs);
    }
    if let Some(b) = ide_builtin_libs() {
        cmd.arg("--libraries").arg(b);
    }
    cmd.arg(&dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // don't open a console window
    }
    let o = cmd.output().map_err(|e| tf!("Couldn't run arduino-cli: {e}", e = e.to_string()))?;
    let text = format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    if !o.status.success() {
        return Err(errors(&text, asm));
    }
    let hex = std::fs::read_to_string(out.join("cizim.ino.hex")).map_err(|e| tf!("Couldn't read the HEX: {e}", e = e.to_string()))?;
    let size = crate::avr::parse_ihex(&hex).map(|f| f.iter().rposition(|&b| b != 0xFF).map_or(0, |i| i + 1)).unwrap_or(0);
    Ok(Built { hex, info: tf!("Compiled: program {size} bytes ({pct}% of flash){libs}", size, pct = size * 100 / 32256, libs = used_libs(&text)) })
}

/// Libraries used, taken from the "Using library X at version V in folder: P" lines of the compiler's
/// verbose output. The fallback versions shipped with the program are marked "(fallback)".
fn used_libs(text: &str) -> String {
    let mut v = Vec::new();
    for l in text.lines() {
        let Some(rest) = l.trim().strip_prefix("Using library ") else { continue };
        let Some((name, rest)) = rest.split_once(" at version ") else { continue };
        let (ver, path) = rest.split_once(" in folder: ").unwrap_or((rest, ""));
        if ["Wire", "SPI", "EEPROM", "SoftwareSerial", "HID"].contains(&name) {
            continue;
        }
        let tag = if path.contains("circuitelier") { t(" (fallback)") } else { "" };
        let e = format!("{name} {ver}{tag}");
        if !v.contains(&e) {
            v.push(e);
        }
    }
    if v.is_empty() { String::new() } else { tf!(", libraries: {list}", list = v.join(", ")) }
}

/// A readable error list from the compiler output.
fn errors(text: &str, asm: bool) -> String {
    let mut v = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        let Some(pos) = l.find(if asm { "program.S:" } else { "cizim.ino:" }) else {
            if l.contains("undefined reference") {
                v.push(l.rsplit(": ").next().unwrap_or(l).to_string());
            }
            continue;
        };
        let rest = &l[pos..];
        let mut parts = rest.splitn(4, ':');
        let _file = parts.next();
        let Some(ln) = parts.next().and_then(|x| x.trim().parse::<i64>().ok()) else { continue };
        let a = parts.next().unwrap_or("");
        let b = parts.next().unwrap_or("");
        // "line:column: error: message" or "line: Error: message"
        let msg = if a.trim().parse::<i64>().is_ok() { b } else { &rest[rest.find(a).unwrap_or(0)..] };
        let msg = msg.trim();
        if !(msg.starts_with("error") || msg.starts_with("Error") || msg.starts_with("fatal")) {
            continue;
        }
        let msg = msg.trim_start_matches("fatal error:").trim_start_matches("error:").trim_start_matches("Error:").trim();
        let ln = if asm { ln - 2 } else { ln };
        let e = tf!("line {ln}: {msg}", ln, msg);
        if !v.contains(&e) {
            v.push(e);
        }
    }
    if v.is_empty() {
        let tail: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let n = tail.len();
        tail[n.saturating_sub(6)..].join("\n")
    } else {
        v.join("\n")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn compile_both() {
        if super::find_cli().is_none() {
            return;
        }
        let c = super::compile(super::DEFAULT_SKETCH, false).unwrap();
        println!("C++: {}", c.info);
        let mut m = crate::avr::Mcu::new(&c.hex).unwrap();
        m.run(16_000 * 50);
        println!("serial: {:?}", m.serial_text());
        let a = super::compile(super::DEFAULT_ASM, true).unwrap_or_else(|e| panic!("{e}"));
        println!("ASM: {}", a.info);
        let mut m = crate::avr::Mcu::new(&a.hex).unwrap();
        let mut ch = vec![];
        let mut last = None;
        for i in 0..1500 {
            m.run(16_000);
            let d = m.drives()[13];
            if Some(d) != last {
                ch.push((i, d));
                last = Some(d);
            }
        }
        println!("asm pin13: {ch:?} err={:?}", m.error);
        let e = super::compile("void setup(){ pinMode(13 OUTPUT); }\nvoid loop(){ foo(); }", false).err().unwrap();
        println!("error:\n{e}");
        let e = super::compile(".global main\nmain:\n  ldi r40, 1\n  bogus r1\n", true).err().unwrap();
        println!("asm error:\n{e}");
    }
}
