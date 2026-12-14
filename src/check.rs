//! Circuit check: finds mistakes that would burn the circuit or keep it from working when built for real.
//!
//! Looks at the connections (which terminal is on which node) and at the simulation's readings
//! (current, voltage, pin mode). Every finding has a severity, the part involved, an explanation
//! and how to fix it.

use std::collections::{HashMap, HashSet};

use crate::avr::Drive;
use crate::i18n::t;
use crate::engine::Core;
use crate::model::Kind;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sev {
    /// The circuit won't work or a part burns out.
    Error,
    /// Likely to cause trouble.
    Warning,
    /// Information / suggestion.
    Info,
}

impl Sev {
    pub fn word(&self) -> &'static str {
        match self {
            Sev::Error => "error",
            Sev::Warning => "warning",
            Sev::Info => "info",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub sev: Sev,
    pub comp: Option<u32>,
    pub msg: String,
    pub fix: String,
}

/// Name of the Arduino's 20 signal pins (D0..D13, A0..A5).
pub fn ard_pin_name(k: usize) -> String {
    if k < 14 { format!("D{k}") } else { format!("A{}", k - 14) }
}

/// Index of signal pin k within ARD_TERMS.
fn ard_term(k: usize) -> usize {
    k + 4
}

struct Net {
    /// (part index, terminal name)
    members: Vec<(usize, &'static str)>,
}

pub fn check(core: &mut Core) -> Vec<Issue> {
    let mut out = Vec::new();
    if core.active.is_some() {
        out.push(Issue { sev: Sev::Info, comp: None, msg: t("The check only runs on the main circuit.").into(), fix: t("Open the main circuit with open_circuit.").into() });
        return out;
    }
    // make sure the readings are up to date
    core.step(1);
    // the Z80 computer: what the wiring analysis found
    if let Some(con) = &core.sim.console {
        for n in &con.notes {
            out.push(Issue { sev: if n.error { Sev::Error } else { Sev::Warning }, comp: Some(n.comp), msg: n.msg.clone(), fix: n.fix.clone() });
        }
    }
    let circuit = core.circuit().clone();
    let elec = &core.sim.elec;
    let label = |id: Option<u32>| -> String {
        id.and_then(|i| circuit.comp(i)).map(|c| if c.label.is_empty() { format!("{} #{}", c.kind.info().name, c.id) } else { c.label.clone() }).unwrap_or_default()
    };

    // nodes: wires are separate elements, so merge their ends
    let canon = canonical(elec);
    let cn = |n: usize| -> usize { canon.get(&n).copied().unwrap_or(n) };
    let mut nets: HashMap<usize, Net> = HashMap::new();
    for (pi, p) in elec.parts.iter().enumerate() {
        for (ti, &n) in p.terms.iter().enumerate() {
            let n = cn(n);
            let name = p.kind.terminals().get(ti).copied().unwrap_or("?");
            nets.entry(n).or_insert(Net { members: Vec::new() }).members.push((pi, name));
        }
    }
    let term_net = |pi: usize, name: &str| -> Option<usize> {
        let p = &elec.parts[pi];
        let ti = p.kind.terminals().iter().position(|t| *t == name)?;
        p.terms.get(ti).map(|&n| cn(n))
    };
    // does a terminal's node hold a terminal of another part?
    let connected = |pi: usize, name: &str| -> bool {
        term_net(pi, name).and_then(|n| nets.get(&n)).is_some_and(|net| net.members.iter().any(|(q, _)| *q != pi))
    };
    let kinds_on = |n: usize| -> Vec<(usize, Kind, &'static str)> {
        nets.get(&n).map(|net| net.members.iter().map(|&(q, t)| (q, elec.parts[q].kind, t)).collect()).unwrap_or_default()
    };

    // Arduinos
    let ards: Vec<usize> = elec.parts.iter().enumerate().filter(|(_, p)| p.kind == Kind::Arduino).map(|(i, _)| i).collect();
    let mut gnd_nets: HashSet<usize> = HashSet::new();
    let mut v5_nets: HashSet<usize> = HashSet::new();
    let mut v33_nets: HashSet<usize> = HashSet::new();
    // node -> (arduino part, signal pin)
    let mut pin_of: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for &a in &ards {
        for t in ["GND", "GND2"] {
            if let Some(n) = term_net(a, t) {
                gnd_nets.insert(n);
            }
        }
        if let Some(n) = term_net(a, "5V") {
            v5_nets.insert(n);
        }
        if let Some(n) = term_net(a, "3V3") {
            v33_nets.insert(n);
        }
        for k in 0..20 {
            if let Some(&n) = elec.parts[a].terms.get(ard_term(k)) {
                pin_of.entry(cn(n)).or_default().push((a, k));
            }
        }
    }
    let ard_pin = |n: usize| -> Option<(usize, usize)> { pin_of.get(&n).and_then(|v| v.first().copied()) };

    // --- Arduino checks ---
    for &a in &ards {
        let p = &elec.parts[a];
        let comp = p.comp;
        let program = comp.and_then(|i| circuit.comp(i)).is_some_and(|c| !c.data.trim().is_empty());
        if !program {
            out.push(Issue { sev: Sev::Info, comp, msg: tf!("{label}: no program uploaded yet.", label = label(comp)), fix: t("Upload code with upload_sketch.").into() });
        }
        for k in 0..20 {
            let i = p.pin_i.get(k).copied().unwrap_or(0.0).abs() * 1000.0;
            let v = p.pin_v.get(k).copied().unwrap_or(0.0);
            let pn = ard_pin_name(k);
            if i > 40.0 {
                out.push(Issue { sev: Sev::Error, comp, msg: tf!("{i:.0} mA flows through pin {pn} (limit 40 mA): on a real board the pin burns out.", i, pn), fix: t("Add a series resistor (220 Ω for an LED) or drive the load with a transistor.").into() });
            } else if i > 20.0 {
                out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{i:.0} mA flows through pin {pn}: the recommended maximum is 20 mA.", i, pn), fix: t("Use a bigger resistor (e.g. 330 Ω instead of 220 Ω).").into() });
            }
            if v > 5.5 {
                out.push(Issue { sev: Sev::Error, comp, msg: tf!("Pin {pn} sees {v:.1} V: Arduino pins handle at most 5 V.", pn, v), fix: t("Lower the voltage with a divider or disconnect the pin from that source.").into() });
            }
            let Some(n) = p.terms.get(ard_term(k)).map(|&n| cn(n)) else { continue };
            let net = kinds_on(n);
            // two output pins on the same node
            let outs: Vec<String> = pin_of
                .get(&n)
                .map(|v| v.iter().filter(|(q, kk)| matches!(elec.parts[*q].drive.get(*kk), Some(Drive::Out(_)))).map(|(_, kk)| ard_pin_name(*kk)).collect())
                .unwrap_or_default();
            if outs.len() > 1 && outs[0] == pn {
                out.push(Issue { sev: Sev::Error, comp, msg: tf!("Pins {pins} are connected together and both are outputs: if one is HIGH and the other LOW, that's a short circuit.", pins = outs.join(", ")), fix: t("Separate the pins.").into() });
            }
            // output wired straight to GND / 5V
            if matches!(p.drive.get(k), Some(Drive::Out(_))) {
                if gnd_nets.contains(&n) {
                    out.push(Issue { sev: Sev::Error, comp, msg: tf!("{pn} is an output but wired straight to GND: short circuit when it goes HIGH.", pn), fix: t("There must be a load and a resistor in between.").into() });
                } else if v5_nets.contains(&n) {
                    out.push(Issue { sev: Sev::Error, comp, msg: tf!("{pn} is an output but wired straight to 5V: short circuit when it goes LOW.", pn), fix: t("There must be a load and a resistor in between.").into() });
                }
            }
            // floating input: only connected to a button/switch, no pull-up
            if program && matches!(p.drive.get(k), Some(Drive::HiZ)) {
                let others: Vec<&(usize, Kind, &str)> = net.iter().filter(|(q, _, _)| *q != a).collect();
                let only_switch = !others.is_empty() && others.iter().all(|(_, kd, _)| matches!(kd, Kind::EButton | Kind::ESwitch | Kind::Keypad));
                let has_open = others.iter().any(|(q, kd, _)| matches!(kd, Kind::EButton | Kind::ESwitch) && !elec.parts[*q].r.closed);
                if only_switch && has_open && !gnd_nets.contains(&n) && !v5_nets.contains(&n) {
                    out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{pn} is an input but floats while the button is open: the reading is random (on a real board).", pn), fix: tf!("Use pinMode({k}, INPUT_PULLUP) (reads LOW when the button is pressed) or put 10 kΩ between the pin and GND.", k) });
                }
            }
        }
        let total = p.r.i.abs();
        if total > 0.45 {
            out.push(Issue { sev: Sev::Warning, comp, msg: tf!("The board draws {ma:.0} mA in total: USB supplies at most 500 mA.", ma = total * 1000.0), fix: t("Power big loads like motors/servos from an external supply (with a common GND).").into() });
        }
    }

    // --- part checks ---
    let need = |pi: usize, terms: &[&str], sev: Sev, why: &str, out: &mut Vec<Issue>| {
        let miss: Vec<&str> = terms.iter().copied().filter(|t| !connected(pi, t)).collect();
        if !miss.is_empty() {
            let comp = elec.parts[pi].comp;
            out.push(Issue { sev, comp, msg: tf!("{label}: {terms} not connected{why}.", label = label(comp), terms = miss.join(", "), why), fix: t("Connect the missing wires.").into() });
        }
    };
    let mut servos_on_5v = 0;
    let mut i2c: HashMap<(usize, usize, u32), Vec<Option<u32>>> = HashMap::new();
    for (pi, p) in elec.parts.iter().enumerate() {
        let comp = p.comp;
        if comp.is_none() {
            continue; // inside sub-circuits
        }
        let any = p.kind.terminals().iter().any(|t| connected(pi, t));
        if !any && p.kind != Kind::Arduino && !p.kind.terminals().is_empty() {
            out.push(Issue { sev: Sev::Info, comp, msg: tf!("{label} isn't connected to anything.", label = label(comp)), fix: t("Connect it or delete it.").into() });
            continue;
        }
        match p.kind {
            Kind::Led => {
                need(pi, &["A", "K"], Sev::Error, "", &mut out);
                if p.r.burnt {
                    out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: burnt out from too much current (it would in real life too).", label = label(comp)), fix: t("Put a 220 Ω resistor in series with the LED. In the simulation, Reset brings it back.").into() });
                } else if p.r.i > 0.03 {
                    out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: {ma:.0} mA, the LED burns out (max ~20 mA).", label = label(comp), ma = p.r.i * 1000.0), fix: t("Put a 220 Ω resistor in series with the LED.").into() });
                }
                // is the LED directly between a pin and GND? (no resistor)
                if let (Some(a), Some(k)) = (term_net(pi, "A"), term_net(pi, "K")) {
                    if ard_pin(a).is_some() && gnd_nets.contains(&k) {
                        out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: connected to an Arduino pin without a resistor.", label = label(comp)), fix: t("Put a 220 Ω resistor between the pin and the LED's A lead.").into() });
                    }
                    if gnd_nets.contains(&a) && (ard_pin(k).is_some() || v5_nets.contains(&k)) {
                        out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{label}: looks reversed (A lead on GND).", label = label(comp)), fix: t("The LED's long leg (A) goes to the + side, the short leg (K) to GND.").into() });
                    }
                }
            }
            Kind::RgbLed => need(pi, &["K"], Sev::Error, t(" (common cathode to GND)"), &mut out),
            Kind::Resistor => {
                let a = connected(pi, "1");
                let b = connected(pi, "2");
                if a != b {
                    out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{label}: one end is floating, no current flows.", label = label(comp)), fix: t("Connect the other end too.").into() });
                }
            }
            Kind::Buzzer => need(pi, &["+", "-"], Sev::Error, "", &mut out),
            Kind::Pot => {
                need(pi, &["1", "W", "2"], Sev::Warning, t(" (ends 1 and 2 to 5V/GND, W to an analog pin)"), &mut out);
                if let Some(w) = term_net(pi, "W") {
                    if let Some((_, k)) = ard_pin(w) {
                        if k < 14 {
                            out.push(Issue { sev: Sev::Info, comp, msg: tf!("{label}: the middle pin is connected to a digital pin (D{k}); analogRead needs A0–A5.", label = label(comp), k), fix: t("Connect the W pin to one of A0–A5.").into() });
                        }
                    }
                }
            }
            Kind::Ldr => {
                need(pi, &["1", "2"], Sev::Warning, "", &mut out);
                // is there a divider resistor?
                let nets_ldr: Vec<usize> = ["1", "2"].iter().filter_map(|t| term_net(pi, t)).collect();
                let sense = nets_ldr.iter().find(|n| ard_pin(**n).is_some());
                if let Some(&n) = sense {
                    let has_r = kinds_on(n).iter().any(|(q, k, _)| *q != pi && matches!(k, Kind::Resistor | Kind::Pot));
                    if !has_r && !matches!(ard_pin(n).and_then(|(a, k)| elec.parts[a].drive.get(k).cloned()), Some(Drive::Pullup)) {
                        out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{label}: no voltage divider resistor, the reading never changes.", label = label(comp)), fix: t("Put 10 kΩ between the LDR's pin-side lead and GND.").into() });
                    }
                }
            }
            Kind::Servo => {
                need(pi, &["SIG", "V+", "GND"], Sev::Error, "", &mut out);
                if let Some(v) = term_net(pi, "V+") {
                    if ard_pin(v).is_some() {
                        out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: the power pin (V+) is connected to a signal pin.", label = label(comp)), fix: t("V+ → 5V, SIG → a PWM pin (e.g. D9).").into() });
                    }
                    if v5_nets.contains(&v) {
                        servos_on_5v += 1;
                    }
                }
                if let Some(s) = term_net(pi, "SIG") {
                    if ard_pin(s).is_none() {
                        out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{label}: the SIG pin doesn't go to an Arduino pin.", label = label(comp)), fix: t("Connect SIG to a digital pin.").into() });
                    }
                }
                if let Some(g) = term_net(pi, "GND") {
                    if !ards.is_empty() && !gnd_nets.contains(&g) {
                        out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: its GND isn't connected to the Arduino's GND; the signal won't be recognised.", label = label(comp)), fix: t("Connect the servo GND to the Arduino GND (with an external supply too).").into() });
                    }
                }
            }
            Kind::Motor => {
                need(pi, &["1", "2"], Sev::Warning, "", &mut out);
                for t in ["1", "2"] {
                    if let Some(n) = term_net(pi, t) {
                        if let Some((_, k)) = ard_pin(n) {
                            out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: connected straight to pin {pin}. A motor draws hundreds of mA, the pin burns out.", label = label(comp), pin = ard_pin_name(k)), fix: crate::i18n::t("Drive the motor with an NPN transistor (1 kΩ to the base) and put a reverse diode across the motor (add_module dc_motor).").into() });
                        }
                    }
                }
                let has_diode = ["1", "2"].iter().filter_map(|t| term_net(pi, t)).any(|n| kinds_on(n).iter().any(|(_, k, _)| *k == Kind::Diode));
                if !has_diode {
                    out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{label}: no protection diode.", label = label(comp)), fix: t("Put a diode (1N4007) across the motor in reverse: the voltage spike when the motor stops can damage the transistor.").into() });
                }
            }
            Kind::NpnE => {
                need(pi, &["C", "B", "E"], Sev::Warning, "", &mut out);
                if let Some(b) = term_net(pi, "B") {
                    if ard_pin(b).is_some() {
                        out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: the base is connected straight to a pin, without a resistor.", label = label(comp)), fix: t("Put a 1 kΩ resistor between the pin and the base.").into() });
                    }
                }
            }
            Kind::Keypad => {
                let miss: Vec<&str> = p.kind.terminals().iter().copied().filter(|t| term_net(pi, t).and_then(ard_pin).is_none()).collect();
                if !miss.is_empty() {
                    out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{label}: pins {pins} aren't connected to Arduino pins; keys in that row/column can't be read.", label = label(comp), pins = miss.join(", ")), fix: t("Connect all 8 pins to separate digital pins (e.g. R1–R4 → D9–D6, C1–C4 → D5–D2).").into() });
                }
            }
            Kind::LcdI2c | Kind::Oled => {
                need(pi, &["GND", "VCC", "SDA", "SCL"], Sev::Error, "", &mut out);
                let sda = term_net(pi, "SDA").and_then(ard_pin);
                let scl = term_net(pi, "SCL").and_then(ard_pin);
                match (sda, scl) {
                    (Some((_, 19)), Some((_, 18))) => out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: SDA and SCL are swapped.", label = label(comp)), fix: t("SDA → A4, SCL → A5.").into() }),
                    (s, c) => {
                        if s.is_some_and(|(_, k)| k != 18) || (s.is_none() && connected(pi, "SDA")) {
                            out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: SDA isn't connected to A4.", label = label(comp)), fix: t("The I2C pins are fixed on the Uno: SDA → A4.").into() });
                        }
                        if c.is_some_and(|(_, k)| k != 19) || (c.is_none() && connected(pi, "SCL")) {
                            out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: SCL isn't connected to A5.", label = label(comp)), fix: t("The I2C pins are fixed on the Uno: SCL → A5.").into() });
                        }
                    }
                }
                if let Some(v) = term_net(pi, "VCC") {
                    if connected(pi, "VCC") && !v5_nets.contains(&v) && !v33_nets.contains(&v) && !ards.is_empty() {
                        out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{label}: VCC isn't connected to the Arduino's 5V.", label = label(comp)), fix: t("VCC → 5V.").into() });
                    }
                }
                if let Some(g) = term_net(pi, "GND") {
                    if connected(pi, "GND") && !gnd_nets.contains(&g) && !ards.is_empty() {
                        out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: GND isn't connected to the Arduino's GND.", label = label(comp)), fix: t("GND → GND.").into() });
                    }
                }
                if let Some((a, _)) = sda {
                    let addr = comp.and_then(|i| circuit.comp(i)).map(|c| c.param() as u32).unwrap_or(0);
                    i2c.entry((a, 18, addr)).or_default().push(comp);
                }
            }
            Kind::LcdPar => {
                need(pi, &["VSS", "VDD", "RS", "E", "D4", "D5", "D6", "D7"], Sev::Error, "", &mut out);
                if !connected(pi, "V0") {
                    out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{label}: V0 (contrast) is floating: the backlight is on but no text shows.", label = label(comp)), fix: t("Connect a 10 kΩ pot's ends to 5V/GND and its middle pin to V0 (or V0 to GND through ~1 kΩ).").into() });
                } else if let Some(c) = comp.and_then(|i| circuit.comp(i)) {
                    // V0 is wired: is the contrast actually readable? (VDD - V0 should be ~4-4.5 V)
                    let vdd = p.r.tv[1] - p.r.tv[0];
                    let v = crate::screen::lcd_vlcd(c, &p.r);
                    if vdd > 4.0 && v < 2.9 {
                        out.push(Issue { sev: Sev::Warning, comp, msg: tf!("{label}: V0 is too high ({v0:.1} V): the contrast is too low and no text shows.", label = label(comp), v0 = p.r.tv[2] - p.r.tv[0]), fix: t("Turn the contrast pot towards GND: V0 should be about 0.5-1 V.").into() });
                    }
                }
                if !connected(pi, "RW") {
                    out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: RW is floating: the chip stays in read mode and nothing gets written.", label = label(comp)), fix: t("Connect RW to GND.").into() });
                }
                if !connected(pi, "A") || !connected(pi, "K") {
                    out.push(Issue { sev: Sev::Info, comp, msg: tf!("{label}: the backlight (A/K) isn't connected, the screen stays dark.", label = label(comp)), fix: t("A → 220 Ω → 5V, K → GND.").into() });
                }
            }
            Kind::SevenSegE => need(pi, &["COM"], Sev::Error, t(" (common cathode to GND)"), &mut out),
            Kind::Battery => {
                if p.r.short {
                    out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: short circuit! The battery terminals are connected almost directly.", label = label(comp)), fix: t("There must be a load in between; check the wires.").into() });
                }
                // common ground
                if let (Some(neg), false) = (term_net(pi, "-"), ards.is_empty()) {
                    if !gnd_nets.contains(&neg) && reaches_arduino(elec, pi, &pin_of, &canon) {
                        out.push(Issue { sev: Sev::Error, comp, msg: tf!("{label}: the − terminal isn't connected to the Arduino GND, but its circuit is connected to Arduino pins.", label = label(comp)), fix: t("Connect the battery's − terminal to the Arduino GND (common ground): otherwise the pin signals are meaningless.").into() });
                    }
                }
            }
            _ => {}
        }
    }
    if servos_on_5v >= 2 {
        out.push(Issue { sev: Sev::Warning, comp: None, msg: tf!("{servos_on_5v} servos are powered from the Arduino's 5V. Each can draw ~500 mA while moving; the board resets.", servos_on_5v), fix: t("Power the servos from an external 5 V (4×AA or an adapter) and join the GNDs.").into() });
    }
    for ((_, _, addr), list) in &i2c {
        if list.len() > 1 {
            let names: Vec<String> = list.iter().map(|c| label(*c)).collect();
            out.push(Issue { sev: Sev::Error, comp: list[0], msg: tf!("{names} share the same I2C address (0x{addr:02X}): both answer at once and both get garbled.", names = names.join(t(" and ")), addr = *addr), fix: t("Change the address of one of them (LCD: 0x27/0x3F, OLED: 0x3C/0x3D).").into() });
        }
    }
    out.sort_by(|a, b| a.sev.cmp(&b.sev));
    out
}

/// Does the battery's circuit (passing through parts) reach an Arduino signal pin?
fn reaches_arduino(elec: &crate::elec::Elec, bat: usize, pin_of: &HashMap<usize, Vec<(usize, usize)>>, canon: &HashMap<usize, usize>) -> bool {
    let cn = |n: usize| -> usize { canon.get(&n).copied().unwrap_or(n) };
    // every part (except the Arduino) joins its terminals
    let mut seen_nets: HashSet<usize> = HashSet::new();
    let mut stack: Vec<usize> = elec.parts[bat].terms.iter().map(|&n| cn(n)).collect();
    let mut by_net: HashMap<usize, Vec<usize>> = HashMap::new();
    for (pi, p) in elec.parts.iter().enumerate() {
        if p.kind == Kind::Arduino {
            continue;
        }
        for &n in &p.terms {
            by_net.entry(cn(n)).or_default().push(pi);
        }
    }
    while let Some(n) = stack.pop() {
        if !seen_nets.insert(n) {
            continue;
        }
        if pin_of.contains_key(&n) {
            return true;
        }
        for &pi in by_net.get(&n).into_iter().flatten() {
            for &m in &elec.parts[pi].terms {
                let m = cn(m);
                if !seen_nets.contains(&m) {
                    stack.push(m);
                }
            }
        }
    }
    false
}

/// Representative node for nodes joined by wires.
fn canonical(elec: &crate::elec::Elec) -> HashMap<usize, usize> {
    let mut parent: HashMap<usize, usize> = HashMap::new();
    fn find(p: &mut HashMap<usize, usize>, x: usize) -> usize {
        let mut r = x;
        while let Some(&q) = p.get(&r) {
            if q == r {
                break;
            }
            r = q;
        }
        // path compression
        let mut y = x;
        while let Some(&q) = p.get(&y) {
            if q == r {
                break;
            }
            p.insert(y, r);
            y = q;
        }
        r
    }
    for w in &elec.wires {
        let (a, b) = (find(&mut parent, w.a), find(&mut parent, w.b));
        if a != b {
            parent.insert(a, b);
        }
    }
    let keys: Vec<usize> = parent.keys().copied().collect();
    keys.into_iter().map(|k| (k, find(&mut parent, k))).collect()
}

/// JSON for MCP.
pub fn to_json(core: &Core, list: &[Issue]) -> serde_json::Value {
    let items: Vec<serde_json::Value> = list
        .iter()
        .map(|i| {
            let mut v = serde_json::json!({"severity": i.sev.word(), "message": i.msg, "fix": i.fix});
            if let Some(c) = i.comp {
                v["component"] = serde_json::json!(c);
                if let Some(cc) = core.circuit().comp(c) {
                    if !cc.label.is_empty() {
                        v["label"] = serde_json::json!(cc.label);
                    }
                }
            }
            v
        })
        .collect();
    let n = |s: Sev| list.iter().filter(|i| i.sev == s).count();
    serde_json::json!({
        "errors": n(Sev::Error), "warnings": n(Sev::Warning), "infos": n(Sev::Info),
        "ok": n(Sev::Error) == 0,
        "issues": items
    })
}
