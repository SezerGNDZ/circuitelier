//! Application core: project + simulation + editing operations.
//! Both the GUI and the MCP server make every change through here.

use crate::i18n::t;
use crate::model::*;
use crate::sim::Sim;

pub struct Core {
    pub project: Project,
    /// None = main circuit, Some(name) = the inside of that custom component is being edited.
    pub active: Option<String>,
    pub sim: Sim,
    pub running: bool,
    pub tps: f32,
    acc: f32,
    pub version: u64,
    undo: Vec<Project>,
    redo: Vec<Project>,
    pub repaint: Option<eframe::egui::Context>,
    pub mcp_status: String,
    pub mcp_log: Vec<String>,
    /// Parts the AI wants selected on screen (the UI reads this once).
    pub select_req: Option<Vec<u32>>,
    /// Should the UI fit the view to the circuit?
    pub fit_req: bool,
    /// File the project was opened from / saved to (EEPROM changes are written there too).
    pub file: Option<std::path::PathBuf>,
    /// The AI's latest check result: the UI takes it once and shows it in a window.
    pub check_show: Option<Vec<crate::check::Issue>>,
    /// Project name (empty = no name yet: saved as "New project" on the first change).
    pub title: String,
    /// Last version written to the file; if `version` differs there are unsaved changes.
    pub saved_version: u64,
    dirty_at: Option<std::time::Instant>,
    ee_saved_at: Option<std::time::Instant>,
}

impl Core {
    pub fn new() -> Self {
        let mut c = Core {
            project: Project::default(),
            active: None,
            sim: Sim::default(),
            running: true,
            tps: 20.0,
            acc: 0.0,
            version: 1,
            undo: Vec::new(),
            redo: Vec::new(),
            repaint: None,
            select_req: None,
            fit_req: true,
            file: None,
            check_show: None,
            title: String::new(),
            saved_version: 0,
            dirty_at: None,
            ee_saved_at: None,
            mcp_status: String::new(),
            mcp_log: Vec::new(),
        };
        // Starter example: a closed circuit of a battery, a switch and a bulb
        let bat = c.add_component(Kind::Battery, "", 2, 3).unwrap();
        let sw = c.add_component(Kind::ESwitch, "", 6, 0).unwrap();
        let lb = c.add_component(Kind::Bulb, "", 13, 3).unwrap();
        c.set_rot(bat, 1);
        c.set_rot(lb, 1);
        c.set_label(sw, t("S1 (click)"));
        let _ = c.add_wire(PinRef::new(bat, "+"), PinRef::new(sw, "1"));
        let _ = c.add_wire(PinRef::new(sw, "2"), PinRef::new(lb, "1"));
        let _ = c.add_wire(PinRef::new(lb, "2"), PinRef::new(bat, "-"));
        c.undo.clear();
        // intro circuit: not saved unless it is changed
        c.saved_version = c.version;
        c
    }

    pub fn circuit(&self) -> &Circuit {
        active_circuit(&self.project, &self.active)
    }

    pub fn circuit_mut(&mut self) -> &mut Circuit {
        active_circuit_mut(&mut self.project, &self.active)
    }

    pub fn active_name(&self) -> String {
        self.active.clone().unwrap_or_else(|| t("Main circuit").into())
    }

    pub fn request_repaint(&self) {
        if let Some(c) = &self.repaint {
            c.request_repaint();
        }
    }

    /// Takes a snapshot for undo.
    pub fn snapshot(&mut self) {
        self.undo.push(self.project.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn touch(&mut self) {
        self.version += 1;
    }

    pub fn undo(&mut self) -> bool {
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.project, p));
            self.fix_active();
            self.touch();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(p) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.project, p));
            self.fix_active();
            self.touch();
            true
        } else {
            false
        }
    }

    fn fix_active(&mut self) {
        if let Some(n) = &self.active {
            if self.project.def(n).is_none() {
                self.active = None;
            }
        }
    }

    pub fn layout_of(&self, c: &Component) -> Layout {
        layout(&self.project, c)
    }

    pub fn add_component(&mut self, kind: Kind, def: &str, x: i32, y: i32) -> Result<u32, String> {
        if kind == Kind::Custom {
            if self.project.def(def).is_none() {
                return Err(tf!("There is no component named '{def}'", def));
            }
            if let Some(cur) = &self.active {
                if cur == def || self.project.def_contains(def, cur, 0) {
                    return Err(tf!(
                        "Component '{def}' can't be placed inside '{cur}': a component can't contain itself",
                        def,
                        cur = cur.as_str()
                    ));
                }
            }
        }
        self.snapshot();
        let circ = self.circuit_mut();
        let id = circ.alloc_id();
        let label = match kind {
            Kind::PinIn | Kind::PinOut => {
                let pre = if kind == Kind::PinIn { "in" } else { "out" };
                let mut n = 1;
                while circ.components.iter().any(|c| c.label == format!("{pre}{n}")) {
                    n += 1;
                }
                format!("{pre}{n}")
            }
            _ => String::new(),
        };
        let mut comp = Component::new(id, kind, x, y);
        comp.label = label;
        if kind == Kind::Custom {
            comp.def = def.to_string();
        }
        if matches!(kind, Kind::Pot | Kind::Ldr) {
            comp.value = 50;
        }
        if kind == Kind::Arduino {
            comp.code = crate::arduino::DEFAULT_SKETCH.to_string();
            comp.data = crate::arduino::DEFAULT_HEX.to_string();
        }
        circ.components.push(comp);
        self.touch();
        Ok(id)
    }

    pub fn add_wire(&mut self, a: PinRef, b: PinRef) -> Result<u32, String> {
        if a == b {
            return Err(t("A pin can't be connected to itself").into());
        }
        for r in [&a, &b] {
            let c = self.circuit().comp(r.comp).ok_or(tf!("There is no part with id {id}", id = r.comp))?;
            let lay = self.layout_of(c);
            if lay.pin(&r.pin).is_none() {
                let names: Vec<_> = lay.pins.iter().map(|p| p.name.clone()).collect();
                return Err(tf!(
                    "Part {id} has no pin '{pin}' (pins: {pins})",
                    id = r.comp,
                    pin = &r.pin,
                    pins = names.join(", ")
                ));
            }
        }
        let is_elec = |s: &Self, r: &PinRef| {
            let c = s.circuit().comp(r.comp).unwrap();
            s.layout_of(c).pin(&r.pin).map(|p| p.elec).unwrap_or(false)
        };
        if is_elec(self, &a) != is_elec(self, &b) {
            return Err(t("An electric terminal (carries current) can't be connected directly to a logic pin (0/1). Put a 'Voltage Sensor' (electric → logic) or an 'Electronic Switch' (logic → electric) in between.").into());
        }
        if self
            .circuit()
            .wires
            .iter()
            .any(|w| (w.a == a && w.b == b) || (w.a == b && w.b == a))
        {
            return Err(t("These two pins are already connected").into());
        }
        self.snapshot();
        let circ = self.circuit_mut();
        let id = circ.alloc_id();
        circ.wires.push(Wire { id, a, b });
        self.touch();
        Ok(id)
    }

    pub fn remove_components(&mut self, ids: &[u32]) {
        if ids.is_empty() {
            return;
        }
        self.snapshot();
        let circ = self.circuit_mut();
        circ.components.retain(|c| !ids.contains(&c.id));
        circ.wires.retain(|w| !ids.contains(&w.a.comp) && !ids.contains(&w.b.comp));
        self.touch();
    }

    pub fn remove_wire(&mut self, id: u32) -> bool {
        if !self.circuit().wires.iter().any(|w| w.id == id) {
            return false;
        }
        self.snapshot();
        self.circuit_mut().wires.retain(|w| w.id != id);
        self.touch();
        true
    }

    pub fn set_on(&mut self, id: u32, on: bool) -> Result<(), String> {
        let c = self.circuit_mut().comp_mut(id).ok_or(t("No such part"))?;
        if !c.kind.is_input_source() {
            return Err(t("This part isn't a switch, button or input pin").into());
        }
        c.on = on;
        let root = active_circuit(&self.project, &self.active);
        self.sim.refresh(root);
        Ok(())
    }

    /// Keys held on the keypad (bit mask, bit i = KEYPAD_KEYS[i]).
    pub fn set_keys(&mut self, id: u32, mask: u16) {
        if let Some(c) = self.circuit_mut().comp_mut(id).filter(|c| c.kind == Kind::Keypad) {
            c.value = mask as u32;
            let root = active_circuit(&self.project, &self.active);
            self.sim.refresh(root);
        }
    }

    pub fn toggle(&mut self, id: u32) {
        if let Some(c) = self.circuit().comp(id) {
            if c.kind == Kind::HexIn {
                let v = (c.value + 1) & 15;
                let _ = self.set_value(id, v);
            } else {
                let v = !c.on;
                let _ = self.set_on(id, v);
            }
        }
    }

    /// Sets the value of a number input (0-15).
    pub fn set_value(&mut self, id: u32, value: u32) -> Result<(), String> {
        let c = self.circuit_mut().comp_mut(id).ok_or(t("No such part"))?;
        match c.kind {
            Kind::HexIn => c.value = value & 15,
            Kind::Led => {
                c.value = value % 4;
                self.touch();
                return Ok(());
            }
            Kind::Pot | Kind::Ldr => {
                c.value = value.min(100);
                self.touch();
                return Ok(());
            }
            Kind::LcdPar | Kind::LcdI2c | Kind::Oled => {
                // screen colour: LCD 0 green / 1 blue; OLED 0 white / 1 blue / 2 yellow-blue
                c.value = value % if c.kind == Kind::Oled { 3 } else { 2 };
                self.touch();
                return Ok(());
            }
            k if k.is_input_source() => c.on = value != 0,
            _ => return Err(t("This part isn't an input").into()),
        }
        let root = active_circuit(&self.project, &self.active);
        self.sim.refresh(root);
        Ok(())
    }

    /// Sets the ROM contents.
    pub fn set_data(&mut self, id: u32, data: &str) {
        if let Some(c) = self.circuit_mut().comp_mut(id) {
            c.data = data.to_string();
        }
        self.touch();
    }

    /// Stores the ROM's assembly source (without assembling it).
    pub fn set_code(&mut self, id: u32, code: &str) {
        if let Some(c) = self.circuit_mut().comp_mut(id) {
            c.code = code.to_string();
        }
    }

    /// Assembles the code and writes it into the ROM.
    pub fn assemble_into(&mut self, id: u32, code: &str) -> Result<crate::asm::Assembled, String> {
        let c = self.circuit().comp(id).ok_or(t("No such part"))?;
        if c.kind != Kind::Rom {
            return Err(t("Assembly can only be written into a ROM").into());
        }
        let out = crate::asm::assemble(code).map_err(|es| {
            es.iter().map(|e| tf!("line {ln}: {msg}", ln = e.line, msg = &e.msg)).collect::<Vec<_>>().join("\n")
        })?;
        self.snapshot();
        self.set_code(id, code);
        self.set_data(id, &out.hex());
        Ok(out)
    }

    /// Uploads a compiled program to the Arduino (the CPU restarts).
    pub fn load_program(&mut self, id: u32, code: &str, asm: bool, hex: &str) -> Result<(), String> {
        let c = self.circuit().comp(id).ok_or(t("No such part"))?;
        if c.kind != Kind::Arduino {
            return Err(t("A program can only be uploaded to an Arduino").into());
        }
        crate::avr::parse_ihex(hex)?;
        self.snapshot();
        let c = self.circuit_mut().comp_mut(id).unwrap();
        c.code = code.to_string();
        c.value = asm as u32;
        c.data = hex.to_string();
        self.touch();
        self.ensure_compiled();
        if let Some(m) = self.sim.mcu_mut(id) {
            m.reset();
        }
        Ok(())
    }

    /// The Arduino's RESET button.
    pub fn arduino_reset(&mut self, id: u32) {
        self.ensure_compiled();
        if let Some(m) = self.sim.mcu_mut(id) {
            m.reset();
        }
    }

    /// Sends text to the Arduino over the serial port.
    pub fn serial_send(&mut self, id: u32, text: &str) -> Result<(), String> {
        self.ensure_compiled();
        let m = self.sim.mcu_mut(id).ok_or(t("No program is running on this Arduino"))?;
        m.rx.extend(text.bytes());
        Ok(())
    }

    /// Battery voltage (V) or resistance (Ω).
    pub fn set_param(&mut self, id: u32, v: f32) -> Result<(), String> {
        let c = self.circuit_mut().comp_mut(id).ok_or(t("No such part"))?;
        match c.kind {
            Kind::Battery => c.param = v.clamp(0.1, 1000.0),
            Kind::Resistor | Kind::Pot => c.param = v.clamp(0.01, 1e9),
            Kind::LcdI2c | Kind::Oled => c.param = v.round().clamp(1.0, 127.0),
            Kind::Osc => c.param = v.clamp(0.001, 100.0),
            _ => return Err(t("This part has no adjustable value (volts/ohms)").into()),
        }
        self.touch();
        Ok(())
    }

    /// Rotates 90° clockwise (parts that can rotate).
    pub fn rotate(&mut self, ids: &[u32]) -> bool {
        let ok: Vec<u32> = ids
            .iter()
            .copied()
            .filter(|id| self.circuit().comp(*id).map(|c| c.kind.rotatable()).unwrap_or(false))
            .collect();
        if ok.is_empty() {
            return false;
        }
        self.snapshot();
        for id in ok {
            if let Some(c) = self.circuit_mut().comp_mut(id) {
                c.rot = (c.rot + 1) % 4;
            }
        }
        self.touch();
        true
    }

    pub fn set_rot(&mut self, id: u32, rot: u8) {
        if let Some(c) = self.circuit_mut().comp_mut(id) {
            if c.kind.rotatable() {
                c.rot = rot % 4;
            }
        }
        self.touch();
    }

    pub fn set_period(&mut self, id: u32, period: u32) {
        if let Some(c) = self.circuit_mut().comp_mut(id) {
            c.period = period.max(1);
        }
        self.touch();
    }

    /// Changes the label. For a pin inside a custom component, also moves the wires
    /// wherever that component is used over to the new name.
    pub fn set_label(&mut self, id: u32, label: &str) {
        let Some(c) = self.circuit().comp(id) else { return };
        let kind = c.kind;
        let old_iface = self.circuit().interface();
        if let Some(c) = self.circuit_mut().comp_mut(id) {
            c.label = label.to_string();
        }
        if let (Some(def), Kind::PinIn | Kind::PinOut) = (self.active.clone(), kind) {
            let new_iface = self.circuit().interface();
            let find = |iface: &(Vec<(u32, String)>, Vec<(u32, String)>)| {
                iface.0.iter().chain(iface.1.iter()).find(|(i, _)| *i == id).map(|x| x.1.clone())
            };
            if let (Some(old), Some(new)) = (find(&old_iface), find(&new_iface)) {
                if old != new {
                    let rename = |circ: &mut Circuit| {
                        let ids: Vec<u32> = circ
                            .components
                            .iter()
                            .filter(|c| c.kind == Kind::Custom && c.def == def)
                            .map(|c| c.id)
                            .collect();
                        for w in &mut circ.wires {
                            for r in [&mut w.a, &mut w.b] {
                                if ids.contains(&r.comp) && r.pin == old {
                                    r.pin = new.clone();
                                }
                            }
                        }
                    };
                    rename(&mut self.project.main);
                    for d in &mut self.project.defs {
                        rename(&mut d.circuit);
                    }
                }
            }
        }
        self.touch();
    }

    pub fn move_component(&mut self, id: u32, x: i32, y: i32) {
        let is_pin = if let Some(c) = self.circuit_mut().comp_mut(id) {
            c.x = x;
            c.y = y;
            matches!(c.kind, Kind::PinIn | Kind::PinOut)
        } else {
            false
        };
        // Pin order depends on position: the outside view changes
        if is_pin && self.active.is_some() {
            self.touch();
        }
    }

    pub fn set_active(&mut self, name: Option<String>) -> Result<(), String> {
        if let Some(n) = &name {
            if self.project.def(n).is_none() {
                return Err(tf!("There is no component named '{def}'", def = n));
            }
        }
        self.active = name;
        self.sim.ticks = 0;
        self.touch();
        Ok(())
    }

    pub fn create_def(&mut self, name: &str, description: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(t("The name can't be empty").into());
        }
        if self.project.def(name).is_some() {
            return Err(tf!("A component named '{name}' already exists", name));
        }
        if Kind::from_key(name).is_some() || name.eq_ignore_ascii_case("main") {
            return Err(tf!("'{name}' is a reserved name, choose another one", name));
        }
        self.snapshot();
        self.project.defs.push(ComponentDef {
            name: name.to_string(),
            description: description.to_string(),
            circuit: Circuit::default(),
        });
        self.set_active(Some(name.to_string()))
    }

    pub fn def_usage(&self, name: &str) -> Vec<String> {
        let mut used = Vec::new();
        if self.project.main.components.iter().any(|c| c.kind == Kind::Custom && c.def == name) {
            used.push(t("Main circuit").to_string());
        }
        for d in &self.project.defs {
            if d.circuit.components.iter().any(|c| c.kind == Kind::Custom && c.def == name) {
                used.push(d.name.clone());
            }
        }
        used
    }

    pub fn delete_def(&mut self, name: &str) -> Result<(), String> {
        let used = self.def_usage(name);
        if !used.is_empty() {
            return Err(tf!("'{name}' is used in these circuits: {list}", name, list = used.join(", ")));
        }
        self.snapshot();
        self.project.defs.retain(|d| d.name != name);
        self.fix_active();
        self.touch();
        Ok(())
    }

    pub fn clear(&mut self) {
        self.snapshot();
        *self.circuit_mut() = Circuit::default();
        if self.active.is_none() {
            // a new circuit: EEPROM no longer goes to the old file, and autosave starts a new project
            self.file = None;
            self.title.clear();
        }
        self.touch();
    }

    // ---------- simulation ----------

    pub fn ensure_compiled(&mut self) {
        if self.sim.compiled_version != Some(self.version) {
            let root = active_circuit(&self.project, &self.active);
            self.sim.compile(&self.project, root, self.version);
        }
    }

    pub fn step(&mut self, n: u64) {
        self.ensure_compiled();
        // The Arduino runs in real time: one tick = 1/tps seconds
        self.sim.mcu_cycles = (crate::avr::F_CPU as f64 / self.tps.max(0.1) as f64) as u64;
        let root = active_circuit(&self.project, &self.active);
        for _ in 0..n {
            self.sim.tick(root);
        }
    }

    pub fn settle(&mut self, max: u64) -> (u64, bool) {
        self.ensure_compiled();
        let root = active_circuit(&self.project, &self.active);
        self.sim.settle(root, max)
    }

    pub fn advance(&mut self, dt: f32) {
        self.persist_eeprom();
        if !self.running {
            self.acc = 0.0;
            return;
        }
        self.acc += dt * self.tps;
        let n = self.acc.floor();
        self.acc -= n;
        // run in chunks within a time budget so a big circuit at a high speed slows down
        // instead of freezing the window
        let t0 = std::time::Instant::now();
        let mut left = (n as u64).min(500_000);
        while left > 0 {
            let k = left.min(256);
            self.step(k);
            left -= k;
            if t0.elapsed().as_secs_f32() > 0.012 {
                self.acc = 0.0;
                break;
            }
        }
    }

    pub fn reset_sim(&mut self) {
        self.ensure_compiled();
        let root = active_circuit(&self.project, &self.active);
        self.sim.reset(root);
    }

    pub fn pin_value(&self, comp: u32, pin: &str) -> bool {
        self.sim.pin_value(comp, pin).unwrap_or(false)
    }

    pub fn reading(&self, comp: u32) -> Option<crate::elec::EReading> {
        self.sim.reading(comp)
    }

    pub fn wire_current(&self, wire: u32) -> Option<f32> {
        self.sim.wire_current(wire)
    }

    /// Value of the hex display.
    pub fn hex_value(&self, comp: u32) -> u8 {
        self.bus_value(comp, &["1", "2", "4", "8"]) as u8
    }

    /// Reads the given pins as a number (first = lowest bit).
    pub fn bus_value(&self, comp: u32, pins: &[&str]) -> u32 {
        pins.iter().enumerate().fold(0, |v, (i, p)| v | ((self.pin_value(comp, p) as u32) << i))
    }

    // ---------- file ----------

    pub fn save(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.sync_eeprom();
        let s = serde_json::to_string_pretty(&self.project).map_err(|e| e.to_string())?;
        std::fs::write(path, s).map_err(|e| e.to_string())?;
        self.file = Some(path.to_path_buf());
        self.title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.saved_version = self.version;
        self.dirty_at = None;
        Ok(())
    }

    /// Are there unsaved changes?
    pub fn dirty(&self) -> bool {
        self.version != self.saved_version && !self.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.project.main.components.is_empty() && self.project.defs.is_empty()
    }

    /// Saves a library project automatically shortly after a change.
    /// A new unnamed project is written to the Projeler folder as "New project" on its first change.
    /// Files outside the library (opened with Open) are only written by Save.
    /// `now`: save without waiting. Returns the file path if it saved.
    pub fn autosave(&mut self, now: bool) -> Option<Result<std::path::PathBuf, String>> {
        if self.version == self.saved_version {
            self.dirty_at = None;
            return None;
        }
        if self.is_empty() && self.file.is_none() {
            self.saved_version = self.version;
            return None;
        }
        let t = *self.dirty_at.get_or_insert_with(std::time::Instant::now);
        if !now && t.elapsed().as_secs_f32() < 1.0 {
            return None;
        }
        let path = match &self.file {
            Some(p) if crate::library::in_library(p) => p.clone(),
            Some(_) => return None,
            None => {
                let base = if self.title.trim().is_empty() { crate::i18n::t("New project").to_string() } else { self.title.clone() };
                crate::library::project_path(&crate::library::unique_name(&base))
            }
        };
        Some(self.save(&path).map(|_| path))
    }

    /// Before switching projects: writes unsaved changes to the project's file (or to My projects).
    pub fn flush(&mut self) -> Result<(), String> {
        if !self.dirty() {
            return Ok(());
        }
        match self.file.clone() {
            Some(p) => self.save(&p),
            None => self.autosave(true).unwrap_or(Ok(Default::default())).map(|_| ()),
        }
    }

    /// An empty, named new project (saved on its first change).
    pub fn new_project(&mut self, title: &str) {
        self.clear();
        self.project.defs.clear();
        self.active = None;
        self.title = title.trim().to_string();
        self.saved_version = self.version;
        self.fit_req = true;
    }

    /// Copies the Arduinos' EEPROM into the project. Returns the ids of the Arduinos that changed.
    pub fn sync_eeprom(&mut self) -> Vec<(u32, String)> {
        if self.active.is_some() {
            return Vec::new();
        }
        let ids: Vec<u32> = self.project.main.components.iter().filter(|c| c.kind == Kind::Arduino).map(|c| c.id).collect();
        let mut out = Vec::new();
        for id in ids {
            let Some(m) = self.sim.mcu_mut(id) else { continue };
            if !m.ee_dirty {
                continue;
            }
            m.ee_dirty = false;
            let hex = m.eeprom_hex();
            if let Some(c) = self.project.main.comp_mut(id) {
                if c.eeprom != hex {
                    c.eeprom = hex.clone();
                    out.push((id, hex));
                }
            }
        }
        out
    }

    /// EEPROM is persistent like on the real chip: when it changes (at most every 2 seconds) only the
    /// EEPROM field is written to the project file; everything else in the file stays as it is.
    pub fn persist_eeprom(&mut self) {
        if self.running && self.ee_saved_at.is_some_and(|t| t.elapsed().as_secs_f32() < 2.0) {
            return;
        }
        let changed = self.sync_eeprom();
        if changed.is_empty() {
            return;
        }
        self.ee_saved_at = Some(std::time::Instant::now());
        let Some(path) = self.file.clone() else { return };
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        let Some(comps) = v.pointer_mut("/main/components").and_then(|c| c.as_array_mut()) else { return };
        for (id, hex) in changed {
            if let Some(c) = comps.iter_mut().find(|c| c["id"].as_u64() == Some(id as u64) && c["kind"] == "Arduino") {
                c["eeprom"] = serde_json::Value::String(hex);
            }
        }
        if let Ok(s) = serde_json::to_string_pretty(&v) {
            let _ = std::fs::write(&path, s);
        }
    }

    /// Writes pending EEPROM changes to the file right away (on stop and on exit).
    pub fn flush_eeprom(&mut self) {
        self.ee_saved_at = None;
        self.persist_eeprom();
    }

    /// Erases the Arduino's EEPROM (all bytes 0xFF).
    pub fn erase_eeprom(&mut self, id: u32) {
        self.ensure_compiled();
        if let Some(m) = self.sim.mcu_mut(id) {
            m.eeprom = vec![0xFF; crate::avr::EEPROM_SIZE];
            m.ee_dirty = true;
        }
        self.ee_saved_at = None;
        self.persist_eeprom();
    }

    pub fn load(&mut self, path: &std::path::Path) -> Result<(), String> {
        let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let p: Project = serde_json::from_str(&s).map_err(|e| tf!("Couldn't read the file: {e}", e = e.to_string()))?;
        self.snapshot();
        self.project = p;
        self.active = None;
        self.sim = Sim::default();
        self.touch();
        self.fit_req = true;
        self.file = Some(path.to_path_buf());
        self.title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.saved_version = self.version;
        self.dirty_at = None;
        Ok(())
    }

    /// Opens an example: its file isn't kept; on the first change a copy is saved to your projects.
    pub fn open_example(&mut self, path: &std::path::Path, title: &str) -> Result<(), String> {
        self.load(path)?;
        self.file = None;
        self.title = title.to_string();
        Ok(())
    }
}
