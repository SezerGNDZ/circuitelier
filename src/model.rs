//! Circuit data model: parts, wires, circuits and the project.
//!
//! Coordinates are in grid units. A part's (x, y) is its top-left corner.
//! Inputs are on the left of a part, outputs on the right.
//! In multi-bit pins, bit 0 (D0, A0, Q0...) is the least significant bit.

use crate::i18n::t;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// A breadboard hole: name (a5, T+3...), position relative to the part, and the strip it belongs to.
pub struct BbHole {
    pub name: String,
    pub dx: i32,
    pub dy: i32,
    pub strip: usize,
}

pub const BB_COLS: i32 = 30;
pub const BB_W: f32 = 31.0;
pub const BB_H: f32 = 18.0;

/// All breadboard holes. Strips: 0 top +, 1 top -, 2 bottom +, 3 bottom -,
/// 4..33 the a-e group of each column, 34..63 the f-j group of each column.
pub fn bb_holes() -> &'static [BbHole] {
    static H: OnceLock<Vec<BbHole>> = OnceLock::new();
    H.get_or_init(|| {
        let mut v = Vec::new();
        let rails = [("T+", 1, 0usize), ("T-", 2, 1), ("B+", 16, 2), ("B-", 17, 3)];
        for (p, y, s) in rails {
            for c in 1..=BB_COLS {
                v.push(BbHole { name: format!("{p}{c}"), dx: c, dy: y, strip: s });
            }
        }
        for (ri, r) in "abcdefghij".chars().enumerate() {
            let (y, base) = if ri < 5 { (4 + ri as i32, 3) } else { (5 + ri as i32, 33) };
            for c in 1..=BB_COLS {
                v.push(BbHole { name: format!("{r}{c}"), dx: c, dy: y, strip: base + c as usize });
            }
        }
        v
    })
}

/// Readable name of a strip.
pub fn bb_strip_name(s: usize) -> String {
    match s {
        0 => t("top + rail").into(),
        1 => t("top − rail").into(),
        2 => t("bottom + rail").into(),
        3 => t("bottom − rail").into(),
        4..=33 => tf!("column {n} (a-e)", n = s - 3),
        _ => tf!("column {n} (f-j)", n = s - 33),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    // basic
    Power,
    Switch,
    Button,
    Lamp,
    Clock,
    // transistor
    Npn,
    Pnp,
    // gates
    Buf,
    Not,
    And,
    Or,
    Nand,
    Nor,
    Xor,
    Xnor,
    And3,
    Or3,
    Delay,
    // memory
    SrLatch,
    DFlip,
    JkFlip,
    TFlip,
    Reg4,
    Reg8,
    Counter4,
    Shift4,
    Ram,
    Rom,
    // arithmetic
    HalfAdd,
    FullAdd,
    Adder4,
    Cmp4,
    Alu4,
    // routing
    Mux2,
    Mux4,
    Demux4,
    Dec2,
    Dec3,
    Enc4,
    // input / output
    HexIn,
    Random,
    PinIn,
    PinOut,
    Hex,
    NumDisp,
    SevenSeg,
    // electric (current)
    Battery,
    ESwitch,
    EButton,
    Bulb,
    Resistor,
    Led,
    Diode,
    Relay,
    Voltmeter,
    Ammeter,
    Probe,
    ESwitchLogic,
    Breadboard,
    Pot,
    Ldr,
    RgbLed,
    SevenSegE,
    Buzzer,
    Motor,
    Servo,
    NpnE,
    Keypad,
    // microcontroller
    Arduino,
    LcdPar,
    LcdI2c,
    Oled,
    // retro computer
    Z80,
    Eprom,
    Sram,
    Vdp,
    Vram,
    Psg,
    Hc00,
    Hc04,
    Hc08,
    Hc11,
    Hc32,
    Hc138,
    Hc541,
    Osc,
    Ground,
    Gamepad,
    Tv,
    Speaker,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cat {
    Basic,
    Transistor,
    Gate,
    Memory,
    Arith,
    Route,
    Io,
    Electric,
    Mcu,
    Retro,
    Custom,
}

impl Cat {
    pub const ORDER: [Cat; 10] =
        [Cat::Electric, Cat::Mcu, Cat::Retro, Cat::Basic, Cat::Transistor, Cat::Gate, Cat::Memory, Cat::Arith, Cat::Route, Cat::Io];
    pub fn title(self) -> &'static str {
        match self {
            Cat::Basic => t("Logic basics"),
            Cat::Transistor => t("Transistors"),
            Cat::Gate => t("Logic gates"),
            Cat::Memory => t("Memory"),
            Cat::Arith => t("Arithmetic"),
            Cat::Route => t("Routing"),
            Cat::Io => t("Input / Output"),
            Cat::Electric => t("Electric (current)"),
            Cat::Mcu => t("Microcontroller"),
            Cat::Retro => t("Retro computer"),
            Cat::Custom => t("My components"),
        }
    }
}

pub struct Info {
    pub key: &'static str,
    pub aliases: &'static [&'static str],
    pub name: &'static str,
    pub desc: &'static str,
    pub cat: Cat,
    pub ins: &'static [&'static str],
    pub outs: &'static [&'static str],
    /// Short symbol written on the body.
    pub sym: &'static str,
}

/// Arduino terminals: power first, then D0-D13, A0-A5 (MCU pin number = index - 4).
pub const ARD_TERMS: &[&str] = &[
    "GND", "GND2", "5V", "3V3", "D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10", "D11", "D12",
    "D13", "A0", "A1", "A2", "A3", "A4", "A5",
];

const Q: &[&str] = &["Q"];
const QNQ: &[&str] = &["Q", "NQ"];
const AB: &[&str] = &["A", "B"];
const Q4: &[&str] = &["Q0", "Q1", "Q2", "Q3"];
const Y4: &[&str] = &["Y0", "Y1", "Y2", "Y3"];

impl Kind {
    pub const ALL: [Kind; 91] = [
        Kind::Arduino,
        Kind::LcdPar,
        Kind::LcdI2c,
        Kind::Oled,
        Kind::Battery,
        Kind::ESwitch,
        Kind::EButton,
        Kind::Keypad,
        Kind::Bulb,
        Kind::Resistor,
        Kind::Led,
        Kind::Diode,
        Kind::Relay,
        Kind::Voltmeter,
        Kind::Ammeter,
        Kind::Probe,
        Kind::ESwitchLogic,
        Kind::Breadboard,
        Kind::Pot,
        Kind::Ldr,
        Kind::RgbLed,
        Kind::SevenSegE,
        Kind::Buzzer,
        Kind::Motor,
        Kind::Servo,
        Kind::NpnE,
        Kind::Power,
        Kind::Switch,
        Kind::Button,
        Kind::Lamp,
        Kind::Clock,
        Kind::Npn,
        Kind::Pnp,
        Kind::Buf,
        Kind::Not,
        Kind::And,
        Kind::Or,
        Kind::Nand,
        Kind::Nor,
        Kind::Xor,
        Kind::Xnor,
        Kind::And3,
        Kind::Or3,
        Kind::Delay,
        Kind::SrLatch,
        Kind::DFlip,
        Kind::JkFlip,
        Kind::TFlip,
        Kind::Reg4,
        Kind::Reg8,
        Kind::Counter4,
        Kind::Shift4,
        Kind::Ram,
        Kind::Rom,
        Kind::HalfAdd,
        Kind::FullAdd,
        Kind::Adder4,
        Kind::Cmp4,
        Kind::Alu4,
        Kind::Mux2,
        Kind::Mux4,
        Kind::Demux4,
        Kind::Dec2,
        Kind::Dec3,
        Kind::Enc4,
        Kind::HexIn,
        Kind::Random,
        Kind::PinIn,
        Kind::PinOut,
        Kind::Hex,
        Kind::NumDisp,
        Kind::SevenSeg,
        Kind::Z80,
        Kind::Eprom,
        Kind::Sram,
        Kind::Vdp,
        Kind::Vram,
        Kind::Psg,
        Kind::Hc138,
        Kind::Hc00,
        Kind::Hc04,
        Kind::Hc08,
        Kind::Hc11,
        Kind::Hc32,
        Kind::Hc541,
        Kind::Osc,
        Kind::Ground,
        Kind::Gamepad,
        Kind::Tv,
        Kind::Speaker,
        Kind::Custom,
    ];

    pub fn info(self) -> Info {
        use Cat::*;
        #[allow(clippy::too_many_arguments)]
        fn i(
            key: &'static str,
            aliases: &'static [&'static str],
            name: &'static str,
            desc: &'static str,
            cat: Cat,
            ins: &'static [&'static str],
            outs: &'static [&'static str],
            sym: &'static str,
        ) -> Info {
            Info { key, aliases, name, desc, cat, ins, outs, sym }
        }
        match self {
            Kind::Power => i("power", &["vcc", "source"], "Power Supply", "Always outputs 1 (power).", Basic, &[], Q, "+"),
            Kind::Switch => i("switch", &["toggle"], "Switch", "Click to turn it on or off.", Basic, &[], Q, ""),
            Kind::Button => i("button", &[], "Button", "Outputs 1 while you hold it down.", Basic, &[], Q, ""),
            Kind::Lamp => i("lamp", &["led", "light"], "Lamp", "Lights up when its input gets power.", Basic, &["A"], &[], ""),
            Kind::Clock => i("clock", &["clk"], "Clock", "Flips between 0 and 1 at a set interval.", Basic, &[], Q, "CLK"),
            Kind::Npn => i("npn", &["transistor"], "NPN Transistor", "The most basic switch: while B (base) is 1, it passes the power on C through to E. E = C AND B", Transistor, &["C", "B"], &["E"], "NPN"),
            Kind::Pnp => i("pnp", &[], "PNP Transistor", "Inverted switch: while B is 0, it passes the power on C through to E. E = C AND (NOT B)", Transistor, &["C", "B"], &["E"], "PNP"),
            Kind::Buf => i("buf", &["buffer", "repeater"], "Buffer (BUF)", "Passes its input through unchanged (with a 1-tick delay). Like a redstone repeater.", Gate, &["A"], Q, "BUF"),
            Kind::Not => i("not", &["inverter"], "NOT", "Outputs the opposite of its input.", Gate, &["A"], Q, "NOT"),
            Kind::And => i("and", &[], "AND", "1 if both inputs are 1.", Gate, AB, Q, "AND"),
            Kind::Or => i("or", &[], "OR", "1 if either input is 1.", Gate, AB, Q, "OR"),
            Kind::Nand => i("nand", &[], "NAND", "The opposite of AND. You can build anything from it!", Gate, AB, Q, "NAND"),
            Kind::Nor => i("nor", &[], "NOR", "The opposite of OR.", Gate, AB, Q, "NOR"),
            Kind::Xor => i("xor", &[], "XOR", "1 if the inputs differ.", Gate, AB, Q, "XOR"),
            Kind::Xnor => i("xnor", &[], "XNOR", "1 if the inputs are the same.", Gate, AB, Q, "XNOR"),
            Kind::And3 => i("and3", &[], "3-input AND (AND3)", "1 if all three inputs are 1.", Gate, &["A", "B", "C"], Q, "AND3"),
            Kind::Or3 => i("or3", &[], "3-input OR (OR3)", "1 if any input is 1.", Gate, &["A", "B", "C"], Q, "OR3"),
            Kind::Delay => i("delay", &[], "Delay", "Outputs its input after the set number of ticks (1-64).", Gate, &["A"], Q, "DLY"),
            Kind::SrLatch => i("sr_latch", &["sr"], "SR Latch", "S=1 sets Q to 1, R=1 resets Q to 0, and while both are 0 it remembers. The simplest 1-bit memory.", Memory, &["S", "R"], QNQ, "SR"),
            Kind::DFlip => i("d_flipflop", &["dff", "d"], "D Flip-Flop", "Stores D on the rising edge of the clock.", Memory, &["D", "CLK"], QNQ, "D-FF"),
            Kind::JkFlip => i("jk_flipflop", &["jk", "jkff"], "JK Flip-Flop", "On the clock edge: J=1 sets, K=1 resets, both 1 toggles.", Memory, &["J", "K", "CLK"], QNQ, "JK-FF"),
            Kind::TFlip => i("t_flipflop", &["t", "tff"], "T Flip-Flop", "On the clock edge, toggles the output if T=1. A frequency divider.", Memory, &["T", "CLK"], QNQ, "T-FF"),
            Kind::Reg4 => i("register4", &["reg4", "register"], "4-bit Register", "Stores D0-D3 on the clock edge if LD=1.", Memory, &["D0", "D1", "D2", "D3", "LD", "CLK"], Q4, "REG4"),
            Kind::Reg8 => i("register8", &["reg8"], "8-bit Register", "Stores D0-D7 on the clock edge if LD=1.", Memory, &["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "LD", "CLK"], &["Q0", "Q1", "Q2", "Q3", "Q4", "Q5", "Q6", "Q7"], "REG8"),
            Kind::Counter4 => i("counter4", &["counter"], "4-bit Counter", "Counts up by 1 on the clock edge if EN=1. RST=1 resets it. After 15, CO goes to 1 and it wraps to 0.", Memory, &["CLK", "EN", "RST"], &["Q0", "Q1", "Q2", "Q3", "CO"], "CNT4"),
            Kind::Shift4 => i("shift4", &["shift_register"], "4-bit Shift Register", "Shifts the bits by one on the clock edge; the IN value enters Q0.", Memory, &["IN", "CLK"], Q4, "SHR4"),
            Kind::Ram => i("ram16x4", &["ram"], "RAM 16×4", "16 addresses, 4 bits each. A0-A3 is the address. D0-D3 is written on the clock edge if WE=1. Q0-Q3 always show the value read.", Memory, &["A0", "A1", "A2", "A3", "D0", "D1", "D2", "D3", "WE", "CLK"], Q4, "RAM"),
            Kind::Rom => i("rom16x8", &["rom"], "ROM 16×8", "Program memory: 16 addresses, 8 bits each. Write its contents in the properties panel (hex bytes).", Memory, &["A0", "A1", "A2", "A3"], &["Q0", "Q1", "Q2", "Q3", "Q4", "Q5", "Q6", "Q7"], "ROM"),
            Kind::HalfAdd => i("half_adder", &["ha"], "Half Adder", "A+B. S is the sum, C the carry.", Arith, AB, &["S", "C"], "HA"),
            Kind::FullAdd => i("full_adder", &["fa"], "Full Adder", "A+B+CI. S is the sum, CO the carry.", Arith, &["A", "B", "CI"], &["S", "CO"], "FA"),
            Kind::Adder4 => i("adder4", &["add4"], "4-bit Adder", "A + B + CI. S0-S3 is the sum, CO the carry.", Arith, &["A0", "A1", "A2", "A3", "B0", "B1", "B2", "B3", "CI"], &["S0", "S1", "S2", "S3", "CO"], "ADD4"),
            Kind::Cmp4 => i("comparator4", &["cmp4", "comparator"], "4-bit Comparator", "Compares A with B: EQ equal, GT A is greater, LT A is less.", Arith, &["A0", "A1", "A2", "A3", "B0", "B1", "B2", "B3"], &["EQ", "GT", "LT"], "CMP"),
            Kind::Alu4 => i("alu4", &["alu"], "4-bit ALU", "Operation (OP1 OP0): 00 add, 01 subtract (A-B), 10 AND, 11 OR. R is the result, C the carry, Z means the result is zero.", Arith, &["A0", "A1", "A2", "A3", "B0", "B1", "B2", "B3", "OP0", "OP1"], &["R0", "R1", "R2", "R3", "C", "Z"], "ALU"),
            Kind::Mux2 => i("mux2", &["mux"], "Multiplexer MUX 2:1", "Passes A if S=0, B if S=1.", Route, &["A", "B", "S"], Q, "MUX"),
            Kind::Mux4 => i("mux4", &[], "Multiplexer MUX 4:1", "Picks one of D0-D3 using S1 S0.", Route, &["D0", "D1", "D2", "D3", "S0", "S1"], Q, "MUX4"),
            Kind::Demux4 => i("demux4", &["demux"], "Demultiplexer DEMUX 1:4", "Sends D to the Y output selected by S1 S0.", Route, &["D", "S0", "S1"], Y4, "DMX4"),
            Kind::Dec2 => i("decoder2", &["dec2", "decoder"], "Decoder 2→4", "While EN=1, the Y output matching the number A1 A0 goes to 1.", Route, &["A0", "A1", "EN"], Y4, "DEC"),
            Kind::Dec3 => i("decoder3", &["dec3"], "Decoder 3→8", "While EN=1, the Y output matching the number A2 A1 A0 goes to 1.", Route, &["A0", "A1", "A2", "EN"], &["Y0", "Y1", "Y2", "Y3", "Y4", "Y5", "Y6", "Y7"], "DEC3"),
            Kind::Enc4 => i("encoder4", &["enc4", "encoder"], "Priority Encoder 4→2", "Outputs the number of the highest input that is 1 as A1 A0. V: any input is 1.", Route, &["I0", "I1", "I2", "I3"], &["A0", "A1", "V"], "ENC"),
            Kind::HexIn => i("hex_input", &["hexin", "number_input"], "Number Input (4-bit)", "Each click picks a number from 0 to F and outputs it as 4 bits.", Io, &[], &["1", "2", "4", "8"], ""),
            Kind::Random => i("random", &["rng"], "Random", "Outputs a random 0 or 1 on every rising clock edge.", Io, &["CLK"], Q, "RND"),
            Kind::PinIn => i("pin_in", &["pinin", "input", "in"], "Input Pin", "The outside input of a custom component. In an open circuit it works like a switch.", Io, &[], Q, ""),
            Kind::PinOut => i("pin_out", &["pinout", "output", "out"], "Output Pin", "The outside output of a custom component.", Io, &["A"], &[], ""),
            Kind::Hex => i("hex", &["hex_display"], "Hex Display", "Shows a 4-bit number (1,2,4,8) as 0-F.", Io, &["1", "2", "4", "8"], &[], ""),
            Kind::NumDisp => i("number_display", &["numdisp", "decimal_display"], "Number Display (8-bit)", "Shows the number on D0-D7 in decimal (0-255).", Io, &["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7"], &[], ""),
            Kind::SevenSeg => i("seven_segment", &["7seg", "sevenseg"], "7-Segment", "You light each segment (a-g) separately.", Io, &["a", "b", "c", "d", "e", "f", "g"], &[], ""),
            Kind::Battery => i("battery", &["pil", "cell"], "Battery", "Voltage source (9 V by default). Current leaves the + terminal, goes around the circuit and returns to the - terminal. No current flows unless the circuit is closed.", Electric, &[], &[], "V"),
            Kind::ESwitch => i("e_switch", &["eswitch", "power_switch"], "Switch (electric)", "Click to close it: it joins its two terminals and current flows. When it is open, the circuit is broken.", Electric, &[], &[], ""),
            Kind::Keypad => i("keypad_4x4", &["keypad", "membrane_keypad", "tus_takimi"], "Keypad 4x4", "16-key membrane keypad: each key sits where a row wire (R1-R4) crosses a column wire (C1-C4), and pressing it connects that row to that column. Wire the 8 pins to Arduino pins and read it with the Keypad library. You can also press keys from your computer keyboard: 0-9, A-D, * and #.", Electric, &[], &[], ""),
            Kind::EButton => i("e_button", &["ebutton", "push_button"], "Button (electric)", "Closes the circuit while you hold it down.", Electric, &[], &[], ""),
            Kind::Bulb => i("bulb", &["ampul"], "Bulb", "Lights up when current flows through it. Its brightness follows the power it uses (~48 Ω).", Electric, &[], &[], ""),
            Kind::Resistor => i("resistor", &["direnc", "r"], "Resistor", "Limits current (220 Ω by default). V = I × R", Electric, &[], &[], "Ω"),
            Kind::Led => i("led_e", &["eled", "diode_led"], "LED", "Lets current flow only from A to K. Full brightness at ~20 mA; above 60 mA it burns out! Put a resistor in front of it.", Electric, &[], &[], ""),
            Kind::Diode => i("diode", &["diyot"], "Diode", "Lets current flow only from A (anode) to K (cathode). Drops ~0.7 V.", Electric, &[], &[], ""),
            Kind::Relay => i("relay", &["role"], "Relay", "Current through the coil (K1-K2) magnetizes it and connects the COM and NO contacts. A switch worked by electricity: the first computers were built from these!", Electric, &[], &[], ""),
            Kind::Voltmeter => i("voltmeter", &["volt"], "Voltmeter", "Measures the voltage (V) between its two terminals. Connect it in parallel.", Electric, &[], &[], "V"),
            Kind::Ammeter => i("ammeter", &["amper"], "Ammeter", "Measures the current (A) flowing through it. Connect it in series.", Electric, &[], &[], "A"),
            Kind::Probe => i("probe", &["voltage_sensor"], "Voltage Sensor", "Bridge from electric to logic: Q = 1 when the voltage between + and - is above 2.5 V.", Electric, &[], Q, ""),
            Kind::ESwitchLogic => i("logic_switch", &["transistor_switch", "ssr"], "Electronic Switch", "Bridge from logic to electric: while G = 1 it connects terminals 1 and 2.", Electric, &["G"], &[], ""),
            Kind::Breadboard => i("breadboard", &["protoboard", "bb", "devre_tahtasi"], "Breadboard", "Solderless prototyping board. Holes a-e in the same column are connected to each other, and so are holes f-j (the center channel separates them). The + / − rails at the top and bottom run the full length. Place a part on it with its legs in the holes: it connects without wires.", Electric, &[], &[], ""),
            Kind::Pot => i("potentiometer", &["pot", "potansiyometre", "knob"], "Potentiometer", "Adjustable resistor: fixed between 1 and 2 (10 kΩ by default), the middle terminal W slides. Connect 1 to 5V, 2 to GND and W to an analog pin: at 100% W = 5 V, and analogRead goes from 0 to 1023. Turn it with the mouse wheel.", Electric, &[], &[], "Ω"),
            Kind::Ldr => i("ldr", &["photoresistor", "light_sensor", "isik_sensoru"], "Light Sensor (LDR)", "Its resistance drops as the light increases: ~1 MΩ in the dark, ~1 kΩ in full light. Make a voltage divider with a resistor and connect it to an analog pin. Set the light with the mouse wheel.", Electric, &[], &[], ""),
            Kind::RgbLed => i("rgb_led", &["rgb", "rgbled"], "RGB LED", "Three LEDs in one body (common cathode K). Drive R, G and B separately (with PWM) to mix any color. Put a resistor on each color.", Electric, &[], &[], ""),
            Kind::SevenSegE => i("seven_segment_e", &["7seg_e", "segment_display", "display_7seg"], "7-Segment (LED)", "Real 7-segment display: 8 LEDs (a-g and the dot dp), common cathode COM. Put a resistor on each segment pin and wire them to Arduino pins, and COM to GND.", Electric, &[], &[], ""),
            Kind::Buzzer => i("buzzer", &["piezo", "speaker", "hoparlor"], "Buzzer", "Beeps when current flows from + to -. On Arduino, play any note with tone(pin, frequency); while the simulation runs you hear it from your computer's speaker.", Electric, &[], &[], ""),
            Kind::Motor => i("dc_motor", &["motor"], "DC Motor", "Spins when current flows; the direction follows the current (~20 Ω, draws a lot of current). An Arduino pin can't drive a motor: put a transistor in between.", Electric, &[], &[], ""),
            Kind::Servo => i("servo", &["servo_motor"], "Servo Motor", "Turns its arm to any angle from 0 to 180°. V+ to 5V, GND to GND, SIG to an Arduino pin. With the Servo library: myservo.write(90).", Electric, &[], &[], ""),
            Kind::NpnE => i("npn_e", &["bjt", "transistor_e", "npn_transistor"], "Transistor (NPN)", "Current-driven switch/amplifier: a small current from B to E (through a ~1 kΩ resistor) lets a 100 times larger current flow from C to E. For driving motors, relays and many LEDs.", Electric, &[], &[], ""),
            Kind::LcdPar => i("lcd_16x2", &["lcd", "lcd1602", "hd44780"], "LCD 16x2", "2-line, 16-character HD44780 LCD (16 pins, like the real module). Wire: VSS to GND, VDD to 5V, RS/E/D4-D7 to Arduino pins, RW to GND, A to 5V, K to GND (backlight). V0 sets the contrast and can be left unconnected. Code: #include <LiquidCrystal.h>, LiquidCrystal lcd(rs, e, d4, d5, d6, d7); lcd.begin(16, 2); lcd.print(...).", Mcu, &[], &[], ""),
            Kind::LcdI2c => i("lcd_i2c", &["lcd_i2c_16x2", "i2c_lcd", "pcf8574"], "LCD 16x2 (I2C)", "16x2 LCD with a PCF8574 I2C board on the back: only 4 wires. GND, VCC to 5V, SDA to A4, SCL to A5. Address 0x27 (0x3F on some boards). Code: #include <LiquidCrystal_I2C.h>, LiquidCrystal_I2C lcd(0x27, 16, 2); lcd.init(); lcd.backlight();", Mcu, &[], &[], ""),
            Kind::Oled => i("oled_ssd1306", &["oled", "ssd1306", "oled_128x64"], "OLED 128x64", "0.96 inch SSD1306 I2C OLED, 128x64 pixels. GND, VCC to 5V, SCL to A5, SDA to A4. Address 0x3C. Code: #include <Adafruit_SSD1306.h>, Adafruit_SSD1306 display(128, 64, &Wire); display.begin(SSD1306_SWITCHCAPVCC, 0x3C); display.println(...); display.display();", Mcu, &[], &[], ""),
            Kind::Arduino => i("arduino_uno", &["arduino", "uno", "atmega328p"], "Arduino Uno", "Works like a real ATmega328P: write Arduino C++ or AVR assembly, compile it and run it. D0-D13 are digital pins and A0-A5 analog pins; 5V and GND supply power. An output pin can supply at most 40 mA.", Mcu, &[], &[], ""),
            Kind::Z80 => i("z80", &["z80a", "cpu_z80", "zilog_z80"], "Z80 CPU", "Zilog Z80 8-bit processor (40-pin DIP, real pinout). A0-A15 address bus, D0-D7 data bus. Control outputs are active low: MREQ (memory cycle), IORQ (I/O cycle), RD, WR, M1. Inputs: CLK (needs a clock: an oscillator or the TMS9918A's CPUCLK), RESET, INT, NMI (active low; an input nothing drives counts as high). VCC to +5V, GND to ground. Address decoding (74HC138 etc.) decides which chip answers which address; the circuit is analysed and the CPU runs at full speed. One Z80 per circuit.", Retro, &[], &[], "Z80"),
            Kind::Eprom => i("eprom_27c512", &["eprom", "27c512", "rom_chip", "cartridge"], "EPROM 27C512 (64 KB)", "Program / game memory, 64 KB (28-pin DIP, real pinout). A0-A15 address, D0-D7 data, CE and OE active low (both low: it drives the data bus). Load a ROM file (.sg / .bin) into it from the inspector or with the load_rom tool. A real SG-1000 cartridge is 0000-BFFF.", Retro, &[], &[], "27C512"),
            Kind::Sram => i("sram_62256", &["sram", "62256", "ram_chip"], "SRAM 62256 (32 KB)", "Static RAM, 32 KB (28-pin DIP, real pinout). A0-A14 address, D0-D7 data, CE, OE and WE active low. Tie unused high address pins to ground to mirror a smaller RAM.", Retro, &[], &[], "62256"),
            Kind::Vdp => i("tms9918a", &["vdp", "tms9918", "video_chip"], "TMS9918A Video Chip", "TI video display processor (40-pin DIP, real pinout): 256x192 pixels, 15 colours, 32 sprites, 16 KB video RAM of its own. TI numbering: CD0 is the MOST significant bit, so wire Z80 D7 to CD0 ... D0 to CD7. CSR / CSW active-low read / write selects, MODE (usually A0) picks data (0) or control (1). INT goes low at every frame (wire it to the Z80 INT). XTAL1 needs a 10.738635 MHz oscillator; CPUCLK gives XTAL/3 for the Z80. COMVID is the video output: wire it to a TV. Needs a VRAM chip wired pin for pin.", Retro, &[], &[], "9918A"),
            Kind::Vram => i("vram_16k", &["vram", "video_ram", "4116"], "Video RAM 16 KB", "The TMS9918A's video memory (simplified: the eight 4116 DRAM chips as one part). Wire AD0-AD7, RD0-RD7, RAS, CAS and RW to the same-named pins of the TMS9918A; VCC to +5V, GND to ground.", Retro, &[], &[], "VRAM"),
            Kind::Psg => i("sn76489", &["psg", "sn76489an", "sound_chip"], "SN76489 Sound Chip", "TI sound generator (16-pin DIP, real pinout): three square-wave tones and a noise channel. TI numbering: D0 is the MOST significant bit (Z80 D7 to D0 ... D0 to D7). CE and WE active low (write only). CLOCK needs 3.579545 MHz. AUDIO goes to a speaker.", Retro, &[], &[], "76489"),
            Kind::Hc138 => i("74hc138", &["hc138", "ls138", "decoder_138"], "74HC138 Decoder", "3-to-8 line decoder (16-pin DIP): while G1 is high and G2A, G2B are low, the output Y0-Y7 picked by C B A goes LOW (the others stay high). The classic address decoder: A, B, C from high address lines, G2A from MREQ or IORQ.", Retro, &[], &[], "138"),
            Kind::Hc00 => i("74hc00", &["hc00", "quad_nand"], "74HC00 (4x NAND)", "Four 2-input NAND gates (14-pin DIP): nY = NOT(nA AND nB).", Retro, &[], &[], "00"),
            Kind::Hc04 => i("74hc04", &["hc04", "hex_inverter"], "74HC04 (6x NOT)", "Six inverters (14-pin DIP): nY = NOT nA.", Retro, &[], &[], "04"),
            Kind::Hc08 => i("74hc08", &["hc08", "quad_and"], "74HC08 (4x AND)", "Four 2-input AND gates (14-pin DIP): nY = nA AND nB. With active-low signals it works as an OR: the output is low if either input is low.", Retro, &[], &[], "08"),
            Kind::Hc11 => i("74hc11", &["hc11", "triple_and3"], "74HC11 (3x AND3)", "Three 3-input AND gates (14-pin DIP): nY = nA AND nB AND nC. With active-low chip selects: low if any input is low.", Retro, &[], &[], "11"),
            Kind::Hc32 => i("74hc32", &["hc32", "quad_or"], "74HC32 (4x OR)", "Four 2-input OR gates (14-pin DIP): nY = nA OR nB. With active-low signals it is an AND: low only if both inputs are low (e.g. chip select AND RD).", Retro, &[], &[], "32"),
            Kind::Hc541 => i("74hc541", &["hc541", "buffer_541", "octal_buffer"], "74HC541 Buffer", "Octal tri-state buffer (20-pin DIP): while OE1 and OE2 are both low, A1-A8 appear on Y1-Y8; otherwise the outputs are off. Puts switches or joystick lines onto the data bus (Y1 = bit 0).", Retro, &[], &[], "541"),
            Kind::Osc => i("oscillator", &["osc", "crystal", "xtal", "crystal_oscillator"], "Crystal Oscillator", "Clock source (a can oscillator). The frequency in MHz is set with param (3.579545 by default; 10.738635 for the TMS9918A). VCC to +5V, GND to ground, OUT to the CLK / XTAL1 / CLOCK input.", Retro, &["VCC", "GND"], &["OUT"], "OSC"),
            Kind::Ground => i("ground", &["gnd", "0v", "toprak"], "Ground", "0 V. Every chip's GND pin must be wired to a ground symbol.", Retro, &["GND"], &[], "GND"),
            Kind::Gamepad => i("gamepad", &["joystick", "controller", "xbox", "joypad"], "Gamepad", "Your Xbox controller (or the keyboard: arrows, Z = A, X = B, A = X, S = Y, Enter = START, Backspace = BACK). Each output is LOW while its button is held and high otherwise, like a real Sega/Atari joystick (switch to ground with a pull-up). Read the lines through a 74HC541 buffer; wire START to the Z80 NMI for a pause button.", Retro, &["GND"], &["UP", "DOWN", "LEFT", "RIGHT", "A", "B", "X", "Y", "START", "BACK"], ""),
            Kind::Tv => i("tv", &["television", "monitor", "screen"], "TV", "Shows the picture of a TMS9918A: wire VIDEO to its COMVID pin. Press F11 (or Play in the inspector) to play full screen.", Retro, &["VIDEO", "GND"], &[], "TV"),
            Kind::Speaker => i("loudspeaker", &["audio_out", "audio_speaker"], "Speaker", "Plays the sound of an SN76489: wire IN to its AUDIO pin.", Retro, &["IN", "GND"], &[], ""),
            Kind::Custom => i("custom", &[], "Custom Component", "A component you made yourself.", Cat::Custom, &[], &[], ""),
        }
    }

    pub fn key(self) -> &'static str {
        self.info().key
    }

    pub fn from_key(s: &str) -> Option<Kind> {
        let s = s.trim().to_ascii_lowercase();
        Kind::ALL.iter().copied().find(|k| {
            let inf = k.info();
            inf.key == s || inf.aliases.contains(&s.as_str())
        })
    }

    /// The part's name in the current language.
    pub fn name_tr(self) -> &'static str {
        t(self.info().name)
    }

    /// The part's description in the current language.
    pub fn desc_tr(self) -> &'static str {
        t(self.info().desc)
    }

    /// Fixed input/output pin names (except Custom).
    pub fn io(self) -> (&'static [&'static str], &'static [&'static str]) {
        if crate::retro::chips::dip(self).is_some() {
            return crate::retro::chips::dip_io(self);
        }
        let i = self.info();
        (i.ins, i.outs)
    }

    /// Inputs the user toggles by clicking.
    pub fn is_input_source(self) -> bool {
        matches!(self, Kind::Switch | Kind::Button | Kind::PinIn | Kind::HexIn | Kind::ESwitch | Kind::EButton)
    }

    /// Inputs that feed the simulation as logic sources (electric switches excluded).
    pub fn is_logic_source(self) -> bool {
        matches!(self, Kind::Switch | Kind::Button | Kind::PinIn | Kind::HexIn)
    }

    /// Electric terminals (carry current, no direction).
    pub fn terminals(self) -> &'static [&'static str] {
        match self {
            Kind::Battery | Kind::Voltmeter | Kind::Ammeter => &["+", "-"],
            Kind::ESwitch | Kind::EButton | Kind::Bulb | Kind::Resistor | Kind::ESwitchLogic => &["1", "2"],
            Kind::Led | Kind::Diode => &["A", "K"],
            Kind::Relay => &["K1", "K2", "COM", "NO"],
            Kind::Probe => &["+", "-"],
            Kind::Arduino => ARD_TERMS,
            Kind::Breadboard => &[],
            Kind::Keypad => &["R1", "R2", "R3", "R4", "C1", "C2", "C3", "C4"],
            Kind::LcdPar => &["VSS", "VDD", "V0", "RS", "RW", "E", "D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "A", "K"],
            Kind::LcdI2c => &["GND", "VCC", "SDA", "SCL"],
            Kind::Oled => &["GND", "VCC", "SCL", "SDA"],
            Kind::Pot => &["1", "W", "2"],
            Kind::Ldr | Kind::Motor => &["1", "2"],
            Kind::RgbLed => &["R", "G", "B", "K"],
            Kind::SevenSegE => &["a", "b", "c", "d", "e", "f", "g", "dp", "COM"],
            Kind::Buzzer => &["+", "-"],
            Kind::Servo => &["SIG", "V+", "GND"],
            Kind::NpnE => &["C", "B", "E"],
            _ => &[],
        }
    }

    pub fn is_electric(self) -> bool {
        matches!(self.info().cat, Cat::Electric | Cat::Mcu)
    }

    /// Parts that can be rotated with the R key.
    pub fn rotatable(self) -> bool {
        matches!(
            self,
            Kind::Battery | Kind::ESwitch | Kind::EButton | Kind::Bulb | Kind::Resistor | Kind::Led | Kind::Diode
                | Kind::Pot | Kind::Ldr | Kind::RgbLed | Kind::Buzzer | Kind::Motor | Kind::NpnE
                | Kind::Voltmeter | Kind::Ammeter | Kind::Buf | Kind::Not | Kind::And | Kind::Or | Kind::Nand
                | Kind::Nor | Kind::Xor | Kind::Xnor | Kind::And3 | Kind::Or3
        )
    }

    /// Parts drawn as just their symbol instead of a box.
    pub fn boxless(self) -> bool {
        self.is_electric()
            || matches!(
                self,
                Kind::Power | Kind::Switch | Kind::Button | Kind::Lamp | Kind::Clock | Kind::Npn | Kind::Pnp
                    | Kind::Buf | Kind::Not | Kind::And | Kind::Or | Kind::Nand | Kind::Nor | Kind::Xor
                    | Kind::Xnor | Kind::And3 | Kind::Or3 | Kind::Delay | Kind::Random | Kind::PinIn | Kind::PinOut
            )
    }

    /// Default of the adjustable value (battery: volts, resistor: ohms).
    pub fn default_param(self) -> f32 {
        match self {
            Kind::Battery => 9.0,
            Kind::Resistor => 220.0,
            Kind::Pot => 10_000.0,
            Kind::LcdI2c => 39.0, // 0x27
            Kind::Osc => 3.579545,
            Kind::Oled => 60.0,   // 0x3C
            _ => 0.0,
        }
    }

    /// Parts whose pin names should be written on the body.
    pub fn shows_pin_names(self) -> bool {
        matches!(self.info().cat, Cat::Memory | Cat::Arith | Cat::Route | Cat::Retro)
            || matches!(self, Kind::NumDisp | Kind::SevenSeg | Kind::Mux2)
    }
}

fn default_period() -> u32 {
    10
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Component {
    pub id: u32,
    pub kind: Kind,
    pub x: i32,
    pub y: i32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Definition name for custom components.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub def: String,
    /// State of a switch / button / input pin.
    #[serde(default)]
    pub on: bool,
    /// Half period for a clock, delay for a delay part (ticks).
    #[serde(default = "default_period")]
    pub period: u32,
    /// Value of a number input.
    #[serde(default)]
    pub value: u32,
    /// ROM contents (hex bytes).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data: String,
    /// Rotation: 0, 1, 2, 3 (clockwise in 90° steps).
    #[serde(default)]
    pub rot: u8,
    /// Battery voltage (V) or resistance (Ω). 0 = default.
    #[serde(default)]
    pub param: f32,
    /// Assembly source code for a ROM.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// The Arduino's EEPROM contents (hex; trailing empty 0xFF bytes are omitted).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub eeprom: String,
}

impl Component {
    pub fn new(id: u32, kind: Kind, x: i32, y: i32) -> Self {
        Component {
            id,
            kind,
            x,
            y,
            label: String::new(),
            def: String::new(),
            on: false,
            period: if kind == Kind::Delay { 4 } else { 10 },
            value: 0,
            data: String::new(),
            rot: 0,
            param: 0.0,
            code: String::new(),
            eeprom: String::new(),
        }
    }

    /// The adjustable value (the kind's default if 0).
    pub fn param(&self) -> f32 {
        if self.param > 0.0 { self.param } else { self.kind.default_param() }
    }
}

/// Keypad keys (row by row).
pub const KEYPAD_KEYS: [char; 16] = ['1', '2', '3', 'A', '4', '5', '6', 'B', '7', '8', '9', 'C', '*', '0', '#', 'D'];

/// Parses a list of hex bytes such as "01 A3 FF" (at most 16).
pub fn parse_rom(s: &str) -> Vec<u8> {
    s.split(|c: char| !c.is_ascii_hexdigit())
        .filter(|t| !t.is_empty())
        .filter_map(|t| u8::from_str_radix(&t[t.len().saturating_sub(2)..], 16).ok())
        .take(16)
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PinRef {
    pub comp: u32,
    pub pin: String,
}

impl PinRef {
    pub fn new(comp: u32, pin: impl Into<String>) -> Self {
        Self { comp, pin: pin.into() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wire {
    pub id: u32,
    pub a: PinRef,
    pub b: PinRef,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Circuit {
    pub components: Vec<Component>,
    pub wires: Vec<Wire>,
    pub next_id: u32,
}

impl Circuit {
    pub fn alloc_id(&mut self) -> u32 {
        let max_used = self
            .components
            .iter()
            .map(|c| c.id)
            .chain(self.wires.iter().map(|w| w.id))
            .max()
            .unwrap_or(0);
        self.next_id = self.next_id.max(max_used + 1).max(1);
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn comp(&self, id: u32) -> Option<&Component> {
        self.components.iter().find(|c| c.id == id)
    }

    pub fn comp_mut(&mut self, id: u32) -> Option<&mut Component> {
        self.components.iter_mut().find(|c| c.id == id)
    }

    /// Custom component interface: (input pins, output pins) -> (part id, pin name).
    /// Ordered top to bottom (y, then x).
    pub fn interface(&self) -> (Vec<(u32, String)>, Vec<(u32, String)>) {
        let mut ins: Vec<&Component> =
            self.components.iter().filter(|c| c.kind == Kind::PinIn).collect();
        let mut outs: Vec<&Component> =
            self.components.iter().filter(|c| c.kind == Kind::PinOut).collect();
        ins.sort_by_key(|c| (c.y, c.x, c.id));
        outs.sort_by_key(|c| (c.y, c.x, c.id));
        let name = |c: &Component, pre: &str| {
            if c.label.is_empty() {
                format!("{pre}{}", c.id)
            } else {
                c.label.clone()
            }
        };
        (
            ins.into_iter().map(|c| (c.id, name(c, "in"))).collect(),
            outs.into_iter().map(|c| (c.id, name(c, "out"))).collect(),
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComponentDef {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub circuit: Circuit,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Project {
    pub main: Circuit,
    #[serde(default)]
    pub defs: Vec<ComponentDef>,
}

impl Project {
    pub fn def(&self, name: &str) -> Option<&ComponentDef> {
        self.defs.iter().find(|d| d.name == name)
    }

    pub fn def_mut(&mut self, name: &str) -> Option<&mut ComponentDef> {
        self.defs.iter_mut().find(|d| d.name == name)
    }

    /// Does the `outer` definition contain the `target` definition (directly or indirectly)?
    pub fn def_contains(&self, outer: &str, target: &str, depth: u32) -> bool {
        if depth > 64 {
            return true;
        }
        let Some(d) = self.def(outer) else { return false };
        d.circuit.components.iter().any(|c| {
            c.kind == Kind::Custom && (c.def == target || self.def_contains(&c.def, target, depth + 1))
        })
    }
}

pub fn active_circuit<'a>(p: &'a Project, active: &Option<String>) -> &'a Circuit {
    match active {
        Some(n) => p.def(n).map(|d| &d.circuit).unwrap_or(&p.main),
        None => &p.main,
    }
}

pub fn active_circuit_mut<'a>(p: &'a mut Project, active: &Option<String>) -> &'a mut Circuit {
    if let Some(n) = active {
        if p.def(n).is_some() {
            return &mut p.def_mut(n).unwrap().circuit;
        }
    }
    &mut p.main
}

#[derive(Clone, Debug)]
pub struct PinInfo {
    pub name: String,
    pub output: bool,
    /// Is it an electric terminal (carries current, no direction)?
    pub elec: bool,
    pub dx: f32,
    pub dy: f32,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub w: f32,
    pub h: f32,
    pub pins: Vec<PinInfo>,
}

impl Layout {
    pub fn pin(&self, name: &str) -> Option<&PinInfo> {
        self.pins.iter().find(|p| p.name == name)
    }
}

pub fn layout(p: &Project, c: &Component) -> Layout {
    let (ins, outs): (Vec<String>, Vec<String>) = if c.kind == Kind::Custom {
        match p.def(&c.def) {
            Some(d) => {
                let (i, o) = d.circuit.interface();
                (i.into_iter().map(|x| x.1).collect(), o.into_iter().map(|x| x.1).collect())
            }
            None => (vec![], vec![]),
        }
    } else {
        let (i, o) = c.kind.io();
        (
            i.iter().map(|s| s.to_string()).collect(),
            o.iter().map(|s| s.to_string()).collect(),
        )
    };
    let n = ins.len().max(outs.len()).max(1) as f32;
    let (w, h) = match c.kind {
        Kind::Power | Kind::Switch | Kind::Button | Kind::Lamp | Kind::Clock | Kind::Not | Kind::Buf => (2.0, 2.0),
        Kind::PinIn | Kind::PinOut | Kind::Delay | Kind::Random => (3.0, 2.0),
        Kind::Hex | Kind::HexIn => (3.0, 5.0),
        Kind::NumDisp => (5.0, 9.0),
        Kind::Tv => (16.0, 13.0),
        Kind::Gamepad => (7.0, n + 1.0),
        Kind::Osc => (4.0, 3.0),
        Kind::Ground => (2.0, 2.0),
        Kind::Speaker => (3.0, 3.0),
        Kind::SevenSeg => (4.0, 8.0),
        Kind::Custom => {
            let name_w = (c.def.chars().count() as f32 * 0.45 + 1.5).ceil();
            let pin_w = ins.iter().chain(outs.iter()).map(|s| s.chars().count()).max().unwrap_or(0)
                as f32
                * 0.4
                * 2.0
                + 1.0;
            (name_w.max(pin_w).clamp(4.0, 12.0).ceil(), n + 1.0)
        }
        k if k.shows_pin_names() => (4.0, n + 1.0),
        _ => (3.0, n + 1.0),
    };
    if c.kind.is_electric() {
        return rotate(electric_layout(c.kind), c);
    }
    if let Some(pins) = crate::retro::chips::dip(c.kind) {
        // DIP chip: pin 1 at the top left, counting down, then up the right side
        let n = pins.len();
        let half = n / 2;
        let w = crate::retro::chips::dip_width(c.kind);
        let pins = pins
            .iter()
            .enumerate()
            .map(|(i, (name, dir))| {
                let (dx, dy) = if i < half { (0.0, i as f32 + 1.0) } else { (w, (n - i) as f32) };
                PinInfo { name: name.to_string(), output: *dir == crate::retro::chips::Dir::Out, elec: false, dx, dy }
            })
            .collect();
        return Layout { w, h: half as f32 + 1.0, pins };
    }
    if matches!(c.kind, Kind::Npn | Kind::Pnp) {
        // like the real symbol: B on the left, C on top, E at the bottom
        let pin = |name: &str, output: bool, dx: f32, dy: f32| PinInfo { name: name.into(), output, elec: false, dx, dy };
        return Layout { w: 3.0, h: 4.0, pins: vec![pin("C", false, 2.0, 0.0), pin("B", false, 0.0, 2.0), pin("E", true, 2.0, 4.0)] };
    }
    let mut pins = Vec::new();
    let ni = ins.len() as f32;
    for (i, name) in ins.into_iter().enumerate() {
        pins.push(PinInfo { name, output: false, elec: false, dx: 0.0, dy: (i as f32 + 1.0) * h / (ni + 1.0) });
    }
    let no = outs.len() as f32;
    for (i, name) in outs.into_iter().enumerate() {
        pins.push(PinInfo { name, output: true, elec: false, dx: w, dy: (i as f32 + 1.0) * h / (no + 1.0) });
    }
    rotate(Layout { w, h, pins }, c)
}

/// Unrotated layout of electric parts.
fn electric_layout(kind: Kind) -> Layout {
    let e = |name: &str, dx: f32, dy: f32| PinInfo { name: name.into(), output: false, elec: true, dx, dy };
    let t = kind.terminals();
    match kind {
        Kind::Arduino => {
            // like the real board: digital header on top, power and analog headers at the bottom
            let mut pins = vec![e("GND", 1.0, 0.0)];
            for i in 0..14 {
                let x = if i <= 7 { 16.0 - i as f32 } else { 15.0 - i as f32 };
                pins.push(e(&format!("D{i}"), x, 0.0));
            }
            pins.push(e("3V3", 3.0, 10.0));
            pins.push(e("5V", 4.0, 10.0));
            pins.push(e("GND2", 5.0, 10.0));
            for i in 0..6 {
                pins.push(e(&format!("A{i}"), 10.0 + i as f32, 10.0));
            }
            Layout { w: 17.0, h: 10.0, pins }
        }
        Kind::LcdPar => Layout { w: 18.0, h: 8.0, pins: t.iter().enumerate().map(|(i, n)| e(n, 1.0 + i as f32, 0.0)).collect() },
        Kind::LcdI2c => Layout { w: 18.0, h: 8.0, pins: t.iter().enumerate().map(|(i, n)| e(n, 0.0, 2.0 + i as f32)).collect() },
        Kind::Oled => Layout { w: 10.0, h: 7.0, pins: t.iter().enumerate().map(|(i, n)| e(n, 3.0 + i as f32, 0.0)).collect() },
        Kind::Keypad => Layout { w: 7.0, h: 11.0, pins: t.iter().enumerate().map(|(i, n)| e(n, i as f32, 11.0)).collect() },
        Kind::Breadboard => Layout {
            w: BB_W,
            h: BB_H,
            pins: bb_holes().iter().map(|h| e(&h.name, h.dx as f32, h.dy as f32)).collect(),
        },
        Kind::Pot => Layout { w: 4.0, h: 3.0, pins: vec![e("1", 0.0, 1.0), e("2", 4.0, 1.0), e("W", 2.0, 3.0)] },
        Kind::RgbLed => Layout {
            w: 4.0,
            h: 4.0,
            pins: vec![e("R", 0.0, 1.0), e("G", 0.0, 2.0), e("B", 0.0, 3.0), e("K", 4.0, 2.0)],
        },
        Kind::SevenSegE => {
            let mut pins: Vec<PinInfo> =
                t[..8].iter().enumerate().map(|(i, n)| e(n, 0.0, 1.0 + i as f32)).collect();
            pins.push(e("COM", 5.0, 8.0));
            Layout { w: 5.0, h: 9.0, pins }
        }
        Kind::Servo => Layout { w: 5.0, h: 4.0, pins: vec![e("SIG", 0.0, 1.0), e("V+", 0.0, 2.0), e("GND", 0.0, 3.0)] },
        Kind::NpnE => Layout { w: 3.0, h: 4.0, pins: vec![e("C", 2.0, 0.0), e("B", 0.0, 2.0), e("E", 2.0, 4.0)] },
        Kind::Relay => Layout {
            w: 4.0,
            h: 4.0,
            pins: vec![e("K1", 0.0, 1.0), e("K2", 0.0, 3.0), e("COM", 4.0, 1.0), e("NO", 4.0, 3.0)],
        },
        Kind::Probe => Layout {
            w: 4.0,
            h: 3.0,
            pins: vec![
                e("+", 0.0, 1.0),
                e("-", 0.0, 2.0),
                PinInfo { name: "Q".into(), output: true, elec: false, dx: 4.0, dy: 1.5 },
            ],
        },
        Kind::ESwitchLogic => Layout {
            w: 4.0,
            h: 3.0,
            pins: vec![
                e("1", 0.0, 2.0),
                e("2", 4.0, 2.0),
                PinInfo { name: "G".into(), output: false, elec: false, dx: 2.0, dy: 0.0 },
            ],
        },
        _ => Layout { w: 4.0, h: 2.0, pins: vec![e(t[0], 0.0, 1.0), e(t[1], 4.0, 1.0)] },
    }
}

/// Applies the part's rotation to the layout. rot 1: 90° clockwise.
fn rotate(mut lay: Layout, c: &Component) -> Layout {
    let r = if c.kind.rotatable() { c.rot % 4 } else { 0 };
    let (w, h) = (lay.w, lay.h);
    for p in &mut lay.pins {
        let (x, y) = (p.dx, p.dy);
        (p.dx, p.dy) = match r {
            1 => (h - y, x),
            2 => (w - x, h - y),
            3 => (y, w - x),
            _ => (x, y),
        };
    }
    if r % 2 == 1 {
        lay.w = h;
        lay.h = w;
    }
    lay
}

/// Direction the pin faces (unit vector): left (-1,0), right (1,0), up (0,-1), down (0,1).
pub fn pin_dir(lay: &Layout, p: &PinInfo) -> (f32, f32) {
    let eps = 0.01;
    if p.dx <= eps {
        (-1.0, 0.0)
    } else if p.dx >= lay.w - eps {
        (1.0, 0.0)
    } else if p.dy <= eps {
        (0.0, -1.0)
    } else {
        (0.0, 1.0)
    }
}
