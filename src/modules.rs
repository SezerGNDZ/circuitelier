//! Ready-made modules: wire up common Arduino hookups correctly (LED with its resistor, button
//! with pull-up, motor with a transistor, I2C display...) and provide the code to use them.
//!
//! Each module produces a `build` request (parts + wires) and code snippets. If no pin is given,
//! a free pin suited to the job is chosen (a PWM pin if PWM is needed, A0-A3 for analog...).

use crate::i18n::t;
use serde_json::{json, Value};

/// Module name, description, pin names (in order).
pub const MODULES: &[(&str, &str, &[&str])] = &[
    ("led", "LED + 220 Ω series resistor, pin → resistor → LED → GND. color: red/green/blue/yellow", &["pin"]),
    ("button", "Button between the pin and GND; read with INPUT_PULLUP (LOW while pressed)", &["pin"]),
    ("potentiometer", "10 kΩ potentiometer: ends to 5V/GND, wiper to an analog pin", &["pin"]),
    ("ldr", "Light sensor + 10 kΩ divider resistor, to an analog pin", &["pin"]),
    ("buzzer", "Piezo buzzer, pin → + , − → GND; plays with tone()", &["pin"]),
    ("servo", "Servo: SIG → pin, V+ → 5V, GND → GND", &["pin"]),
    ("rgb_led", "Common-cathode RGB LED, 220 Ω on each color, PWM pins", &["r", "g", "b"]),
    ("dc_motor", "DC motor: NPN transistor (1 kΩ to the base) + flyback diode, speed via PWM", &["pin"]),
    ("seven_segment", "Common-cathode 7-segment, 220 Ω on each segment", &["a", "b", "c", "d", "e", "f", "g"]),
    ("keypad", "4x4 keypad: R1-R4 and C1-C4 to eight digital pins", &["r1", "r2", "r3", "r4", "c1", "c2", "c3", "c4"]),
    ("lcd_i2c", "I2C LCD 16x2: SDA → A4, SCL → A5 (fixed), address 0x27", &[]),
    ("oled", "SSD1306 OLED 128x64: SDA → A4, SCL → A5 (fixed), address 0x3C", &[]),
    ("lcd_16x2", "Parallel LCD 16x2 (4-bit): contrast pot, RW → GND, backlight resistor included", &["rs", "e", "d4", "d5", "d6", "d7"]),
];

const PWM: &[usize] = &[9, 10, 11, 6, 5, 3];
const DIGITAL: &[usize] = &[13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2];
const INPUTS: &[usize] = &[2, 3, 4, 7, 8, 12, 13, 5, 6, 9, 10, 11];
const ANALOG: &[usize] = &[14, 15, 16, 17, 18, 19];

pub struct Plan {
    /// Request to pass to the build tool
    pub build: Value,
    /// Code snippets
    pub code: Value,
    /// Chosen pins: name -> pin
    pub pins: Vec<(String, String)>,
    pub notes: Vec<String>,
}

pub fn pin_name(k: usize) -> String {
    crate::check::ard_pin_name(k)
}

/// "9", "D9", "A0", 14 -> signal pin number (0..19).
pub fn parse_pin(v: &Value) -> Option<usize> {
    if let Some(n) = v.as_u64() {
        return (n < 20).then_some(n as usize);
    }
    let s = v.as_str()?.trim().to_ascii_uppercase();
    if let Some(r) = s.strip_prefix('A') {
        let n: usize = r.parse().ok()?;
        return (n < 6).then_some(14 + n);
    }
    let n: usize = s.strip_prefix('D').unwrap_or(&s).parse().ok()?;
    (n < 20).then_some(n)
}

/// Pin as written in code: a number for digital, A0 for analog.
fn cpin(k: usize) -> String {
    if k < 14 { k.to_string() } else { format!("A{}", k - 14) }
}

/// `used`: signal pins on the Arduino that already have a wire. `given`: pins the user gave.
/// `servo`: whether the circuit has a servo (the Servo library takes Timer1: analogWrite stops working on D9/D10).
/// `pwm_used`: pins of parts driven with PWM (motor, RGB).
pub fn plan(kind: &str, ard: u32, given: &Value, label: Option<&str>, opts: &Value, used: &mut Vec<usize>, servo: bool, pwm_used: &[usize]) -> Result<Plan, String> {
    let (_, _, pin_names) = MODULES.iter().find(|m| m.0 == kind).ok_or_else(|| {
        tf!("Unknown module '{kind}'. Options: {list}", kind, list = MODULES.iter().map(|m| m.0).collect::<Vec<_>>().join(", "))
    })?;
    let mut notes = Vec::new();
    // pin selection
    let pwm_free: Vec<usize> = PWM.iter().copied().filter(|k| !(servo && (*k == 9 || *k == 10))).collect();
    let pref: &[usize] = match kind {
        "potentiometer" | "ldr" => &ANALOG[..4],
        "servo" => &[9, 10, 11, 6, 5, 3, 13, 12, 8, 7, 4, 2],
        "dc_motor" | "rgb_led" => &pwm_free,
        "button" | "keypad" => INPUTS,
        _ => DIGITAL,
    };
    let mut chosen: Vec<usize> = Vec::new();
    for (i, name) in pin_names.iter().enumerate() {
        // for a single-pin module, "pins": 9 or "D9" is the pin itself
        let single = (pin_names.len() == 1 && (given.is_u64() || given.is_string())).then_some(given);
        let g = given.get(*name).or_else(|| if pin_names.len() == 1 { given.get("pin") } else { None }).or_else(|| given.as_array().and_then(|a| a.get(i))).or(single);
        let k = match g {
            Some(v) => parse_pin(v).ok_or_else(|| tf!("Couldn't read pin '{name}': {v} (example: 9, \"D9\", \"A0\")", name = *name, v = v.to_string()))?,
            None => {
                let k = pref
                    .iter()
                    .chain(DIGITAL.iter())
                    .copied()
                    .find(|k| !used.contains(k) && !chosen.contains(k))
                    .ok_or(t("No free pins left."))?;
                k
            }
        };
        if used.contains(&k) || chosen.contains(&k) {
            notes.push(tf!("Pin {pin} is already in use; two things are connected to the same pin.", pin = pin_name(k)));
        }
        if k <= 1 {
            notes.push(tf!("{pin} is a serial port (USB) pin; it conflicts with uploading code and with Serial.", pin = pin_name(k)));
        }
        if matches!(kind, "dc_motor" | "rgb_led") && (servo || kind == "servo") && (k == 9 || k == 10) {
            notes.push(tf!("The Servo library uses Timer1: analogWrite doesn't work on pin {pin}. Use 3, 5, 6 or 11.", pin = pin_name(k)));
        }
        if kind == "servo" {
            for p in pwm_used.iter().filter(|p| **p == 9 || **p == 10) {
                notes.push(tf!("The Servo library uses Timer1: PWM (analogWrite) on pin {pin} no longer works; move that part to 3, 5, 6 or 11.", pin = pin_name(*p)));
            }
        }
        if matches!(kind, "dc_motor" | "rgb_led") && !PWM.contains(&k) {
            notes.push(tf!("{pin} is not a PWM pin (PWM: 3, 5, 6, 9, 10, 11); analogWrite / servo won't work.", pin = pin_name(k)));
        }
        if matches!(kind, "potentiometer" | "ldr") && k < 14 {
            notes.push(tf!("{pin} is not analog; use A0-A5 for analogRead.", pin = pin_name(k)));
        }
        chosen.push(k);
    }
    used.extend(chosen.iter().copied());
    let a = |p: &str| format!("{ard}.{p}");
    let pn = |i: usize| a(&pin_name(chosen[i]));
    let lab = |d: &str| label.map(|s| s.to_string()).unwrap_or_else(|| d.to_string());
    let mut comps: Vec<Value> = Vec::new();
    let mut wires: Vec<Value> = Vec::new();
    let w = |wires: &mut Vec<Value>, x: String, y: String| wires.push(json!([x, y]));
    let p0 = chosen.first().copied().map(cpin).unwrap_or_default();
    let var = label.map(ident).unwrap_or_else(|| kind.replace('_', ""));
    let (includes, globals, setup, lp): (String, String, String, String);
    match kind {
        "led" => {
            let col = match opts.get("color").and_then(|v| v.as_str()).unwrap_or("red") {
                "green" | "yeşil" | "yesil" => 1,
                "blue" | "mavi" => 2,
                "yellow" | "sarı" | "sari" => 3,
                _ => 0,
            };
            comps.push(json!({"ref": "r", "type": "resistor", "param": 220, "label": tf!("{name} resistor", name = lab("LED"))}));
            comps.push(json!({"ref": "led", "type": "led_e", "value": col, "label": lab("LED")}));
            w(&mut wires, pn(0), "r.1".into());
            w(&mut wires, "r.2".into(), "led.A".into());
            w(&mut wires, "led.K".into(), a("GND"));
            includes = String::new();
            globals = format!("const int {var}Pin = {p0};");
            setup = format!("pinMode({var}Pin, OUTPUT);");
            lp = format!("digitalWrite({var}Pin, HIGH); delay(500);\ndigitalWrite({var}Pin, LOW); delay(500);");
        }
        "button" => {
            comps.push(json!({"ref": "b", "type": "e_button", "label": lab(t("Button"))}));
            w(&mut wires, pn(0), "b.1".into());
            w(&mut wires, "b.2".into(), a("GND"));
            includes = String::new();
            globals = format!("const int {var}Pin = {p0};");
            setup = format!("pinMode({var}Pin, INPUT_PULLUP);  // internal pull-up: HIGH when idle");
            lp = format!("if (digitalRead({var}Pin) == LOW) {{\n  // button is pressed\n}}");
        }
        "potentiometer" => {
            comps.push(json!({"ref": "p", "type": "potentiometer", "label": lab("Pot")}));
            w(&mut wires, "p.1".into(), a("5V"));
            w(&mut wires, "p.2".into(), a("GND"));
            w(&mut wires, "p.W".into(), pn(0));
            includes = String::new();
            globals = String::new();
            setup = String::new();
            lp = format!("int {var} = analogRead({p0});  // 0..1023\nfloat volt = {var} * 5.0 / 1023;");
        }
        "ldr" => {
            comps.push(json!({"ref": "l", "type": "ldr", "label": lab("LDR")}));
            comps.push(json!({"ref": "r", "type": "resistor", "param": 10000, "label": format!("{} 10k", lab("LDR"))}));
            w(&mut wires, "l.1".into(), a("5V"));
            w(&mut wires, "l.2".into(), pn(0));
            w(&mut wires, pn(0), "r.1".into());
            w(&mut wires, "r.2".into(), a("GND"));
            includes = String::new();
            globals = String::new();
            setup = String::new();
            lp = format!("int light = analogRead({p0});  // high in bright light, low in the dark");
        }
        "buzzer" => {
            // 100 Ω series resistor: keeps the pin current around 20 mA, still loud
            comps.push(json!({"ref": "r", "type": "resistor", "param": 100, "label": lab(t("Buzzer resistor"))}));
            comps.push(json!({"ref": "bz", "type": "buzzer", "label": lab("Buzzer")}));
            w(&mut wires, pn(0), "r.1".into());
            w(&mut wires, "r.2".into(), "bz.+".into());
            w(&mut wires, "bz.-".into(), a("GND"));
            includes = String::new();
            globals = format!("const int {var}Pin = {p0};");
            setup = String::new();
            lp = format!("tone({var}Pin, 440, 200);  // 440 Hz, 200 ms\ndelay(1000);");
        }
        "servo" => {
            comps.push(json!({"ref": "s", "type": "servo", "label": lab("Servo")}));
            w(&mut wires, "s.SIG".into(), pn(0));
            w(&mut wires, "s.V+".into(), a("5V"));
            w(&mut wires, "s.GND".into(), a("GND"));
            includes = "#include <Servo.h>".into();
            globals = format!("Servo {var};");
            setup = format!("{var}.attach({p0});");
            lp = format!("{var}.write(0); delay(1000);\n{var}.write(180); delay(1000);");
        }
        "rgb_led" => {
            comps.push(json!({"ref": "rgb", "type": "rgb_led", "label": lab("RGB LED")}));
            for (i, c) in ["R", "G", "B"].iter().enumerate() {
                comps.push(json!({"ref": format!("r{c}"), "type": "resistor", "param": 220, "label": format!("{} {c}", lab("RGB"))}));
                w(&mut wires, pn(i), format!("r{c}.1"));
                w(&mut wires, format!("r{c}.2"), format!("rgb.{c}"));
            }
            w(&mut wires, "rgb.K".into(), a("GND"));
            includes = String::new();
            globals = format!("const int rPin = {}, gPin = {}, bPin = {};  // red, green, blue", cpin(chosen[0]), cpin(chosen[1]), cpin(chosen[2]));
            setup = String::new();
            lp = "analogWrite(rPin, 255); analogWrite(gPin, 0); analogWrite(bPin, 128);  // purple\ndelay(500);".into();
        }
        "dc_motor" => {
            comps.push(json!({"ref": "rb", "type": "resistor", "param": 1000, "label": tf!("{name} base 1k", name = lab("Motor"))}));
            comps.push(json!({"ref": "q", "type": "npn_e", "label": tf!("{name} transistor", name = lab("Motor"))}));
            comps.push(json!({"ref": "m", "type": "dc_motor", "label": lab("Motor")}));
            comps.push(json!({"ref": "d", "type": "diode", "label": tf!("{name} diode", name = lab("Motor"))}));
            w(&mut wires, pn(0), "rb.1".into());
            w(&mut wires, "rb.2".into(), "q.B".into());
            w(&mut wires, "q.E".into(), a("GND"));
            w(&mut wires, "m.1".into(), a("5V"));
            w(&mut wires, "m.2".into(), "q.C".into());
            w(&mut wires, "d.A".into(), "q.C".into());
            w(&mut wires, "d.K".into(), a("5V"));
            notes.push(t("In a real build it's safer to power the motor from an external supply instead of the Arduino's 5V (with the GNDs connected).").into());
            includes = String::new();
            globals = format!("const int {var}Pin = {p0};");
            setup = format!("pinMode({var}Pin, OUTPUT);");
            lp = format!("analogWrite({var}Pin, 180);  // speed 0..255\ndelay(2000);\nanalogWrite({var}Pin, 0);\ndelay(1000);");
        }
        "seven_segment" => {
            comps.push(json!({"ref": "seg", "type": "seven_segment_e", "label": lab(t("7-Segment"))}));
            for (i, s) in ["a", "b", "c", "d", "e", "f", "g"].iter().enumerate() {
                comps.push(json!({"ref": format!("r{s}"), "type": "resistor", "param": 220, "label": format!("seg {s}")}));
                w(&mut wires, pn(i), format!("r{s}.1"));
                w(&mut wires, format!("r{s}.2"), format!("seg.{s}"));
            }
            w(&mut wires, "seg.COM".into(), a("GND"));
            let list: Vec<String> = chosen.iter().map(|k| cpin(*k)).collect();
            includes = String::new();
            globals = format!(
                "const int segPin[7] = {{{}}};  // a b c d e f g\nconst byte digits[10] = {{0x3F,0x06,0x5B,0x4F,0x66,0x6D,0x7D,0x07,0x7F,0x6F}};\nvoid show(int n) {{ for (int i = 0; i < 7; i++) digitalWrite(segPin[i], (digits[n] >> i) & 1); }}",
                list.join(", ")
            );
            setup = "for (int i = 0; i < 7; i++) pinMode(segPin[i], OUTPUT);".into();
            lp = "for (int n = 0; n < 10; n++) { show(n); delay(500); }".into();
        }
        "keypad" => {
            comps.push(json!({"ref": "kp", "type": "keypad_4x4", "label": lab(t("Keypad"))}));
            for (i, t) in ["R1", "R2", "R3", "R4", "C1", "C2", "C3", "C4"].iter().enumerate() {
                w(&mut wires, format!("kp.{t}"), pn(i));
            }
            let rows: Vec<String> = chosen[..4].iter().map(|k| cpin(*k)).collect();
            let cols: Vec<String> = chosen[4..].iter().map(|k| cpin(*k)).collect();
            includes = "#include <Keypad.h>".into();
            globals = format!(
                "char keys[4][4] = {{{{'1','2','3','A'}},{{'4','5','6','B'}},{{'7','8','9','C'}},{{'*','0','#','D'}}}};\nbyte rowPins[4] = {{{}}};\nbyte colPins[4] = {{{}}};\nKeypad {var} = Keypad(makeKeymap(keys), rowPins, colPins, 4, 4);",
                rows.join(", "),
                cols.join(", ")
            );
            setup = "Serial.begin(9600);".into();
            lp = format!("char k = {var}.getKey();\nif (k) Serial.println(k);");
        }
        "lcd_i2c" | "oled" => {
            let (ty, def, sda, scl) = if kind == "oled" { ("oled_ssd1306", "OLED", "SDA", "SCL") } else { ("lcd_i2c", "LCD", "SDA", "SCL") };
            let mut c = json!({"ref": "d", "type": ty, "label": lab(def)});
            if let Some(ad) = opts.get("address") {
                c["address"] = ad.clone();
            }
            comps.push(c);
            w(&mut wires, format!("d.{sda}"), a("A4"));
            w(&mut wires, format!("d.{scl}"), a("A5"));
            w(&mut wires, "d.VCC".into(), a("5V"));
            w(&mut wires, "d.GND".into(), a("GND"));
            for k in [18usize, 19] {
                if !used.contains(&k) {
                    used.push(k);
                }
            }
            let addr = opts.get("address").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| if kind == "oled" { "0x3C".into() } else { "0x27".into() });
            if kind == "oled" {
                includes = "#include <Wire.h>\n#include <Adafruit_GFX.h>\n#include <Adafruit_SSD1306.h>".into();
                globals = format!("Adafruit_SSD1306 {var}(128, 64, &Wire, -1);");
                setup = format!("{var}.begin(SSD1306_SWITCHCAPVCC, {addr});\n{var}.clearDisplay();\n{var}.setTextColor(SSD1306_WHITE);");
                lp = format!("{var}.clearDisplay();\n{var}.setTextSize(2);\n{var}.setCursor(0, 0);\n{var}.print(\"Hello\");\n{var}.display();\ndelay(100);");
            } else {
                includes = "#include <Wire.h>\n#include <LiquidCrystal_I2C.h>".into();
                globals = format!("LiquidCrystal_I2C {var}({addr}, 16, 2);");
                setup = format!("{var}.init();\n{var}.backlight();\n{var}.print(\"Hello\");");
                lp = format!("{var}.setCursor(0, 1);\n{var}.print(millis() / 1000);");
            }
        }
        "lcd_16x2" => {
            comps.push(json!({"ref": "lcd", "type": "lcd_16x2", "label": lab("LCD")}));
            comps.push(json!({"ref": "kp", "type": "potentiometer", "label": tf!("{name} contrast", name = lab("LCD")), "value": 10}));  // wiper near GND: V0 ≈ 0.5-1 V, VDD-V0 ≈ 4 V (good contrast)
            comps.push(json!({"ref": "rbl", "type": "resistor", "param": 220, "label": tf!("{name} backlight 220", name = lab("LCD"))}));
            for (i, t) in ["RS", "E", "D4", "D5", "D6", "D7"].iter().enumerate() {
                w(&mut wires, format!("lcd.{t}"), pn(i));
            }
            w(&mut wires, "lcd.VSS".into(), a("GND"));
            w(&mut wires, "lcd.VDD".into(), a("5V"));
            w(&mut wires, "lcd.RW".into(), a("GND"));
            w(&mut wires, "kp.1".into(), a("5V"));
            w(&mut wires, "kp.2".into(), a("GND"));
            w(&mut wires, "kp.W".into(), "lcd.V0".into());
            w(&mut wires, "lcd.A".into(), "rbl.1".into());
            w(&mut wires, "rbl.2".into(), a("5V"));
            w(&mut wires, "lcd.K".into(), a("GND"));
            let l: Vec<String> = chosen.iter().map(|k| cpin(*k)).collect();
            includes = "#include <LiquidCrystal.h>".into();
            globals = format!("LiquidCrystal {var}({});  // rs, e, d4, d5, d6, d7", l.join(", "));
            setup = format!("{var}.begin(16, 2);\n{var}.print(\"Hello\");");
            lp = format!("{var}.setCursor(0, 1);\n{var}.print(millis() / 1000);");
        }
        _ => unreachable!(),
    }
    let example = sketch(&includes, &globals, &setup, &lp);
    Ok(Plan {
        build: json!({"components": comps, "wires": wires}),
        code: json!({"includes": includes, "globals": globals, "setup": setup, "loop": lp, "example_sketch": example}),
        pins: pin_names.iter().zip(&chosen).map(|(n, k)| (n.to_string(), pin_name(*k))).collect(),
        notes,
    })
}

fn sketch(inc: &str, glob: &str, setup: &str, lp: &str) -> String {
    let ind = |s: &str| s.lines().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n");
    let mut s = String::new();
    if !inc.is_empty() {
        s += inc;
        s += "\n\n";
    }
    if !glob.is_empty() {
        s += glob;
        s += "\n\n";
    }
    s += &format!("void setup() {{\n{}\n}}\n\nvoid loop() {{\n{}\n}}\n", ind(setup), ind(lp));
    s
}

/// C variable name from a label: "Kırmızı LED" -> "kirmiziLed", "Red LED" -> "redLed".
fn ident(s: &str) -> String {
    let map = |c: char| match c {
        'ç' | 'Ç' => 'c',
        'ğ' | 'Ğ' => 'g',
        'ı' | 'I' | 'İ' => 'i',
        'ö' | 'Ö' => 'o',
        'ş' | 'Ş' => 's',
        'ü' | 'Ü' => 'u',
        c => c,
    };
    let mut out = String::new();
    for (i, w) in s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).enumerate() {
        let w: String = w.chars().map(map).filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        if i == 0 {
            out += &w;
        } else {
            let mut ch = w.chars();
            if let Some(f) = ch.next() {
                out.push(f.to_ascii_uppercase());
                out.extend(ch);
            }
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'm');
    }
    out
}
