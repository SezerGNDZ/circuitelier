//! Pinouts of the DIP chips (in real pin order, pin 1 first) and the logic of the 74HC glue
//! chips.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::model::Kind;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    In,
    Out,
    /// Data bus pins: both directions (not driven in the logic view).
    Bi,
}

use Dir::{Bi, In, Out};

const Z80: &[(&str, Dir)] = &[
    ("A11", Out), ("A12", Out), ("A13", Out), ("A14", Out), ("A15", Out), ("CLK", In), ("D4", Bi), ("D3", Bi),
    ("D5", Bi), ("D6", Bi), ("VCC", In), ("D2", Bi), ("D7", Bi), ("D0", Bi), ("D1", Bi), ("INT", In), ("NMI", In),
    ("HALT", Out), ("MREQ", Out), ("IORQ", Out), ("RD", Out), ("WR", Out), ("BUSAK", Out), ("WAIT", In),
    ("BUSRQ", In), ("RESET", In), ("M1", Out), ("RFSH", Out), ("GND", In), ("A0", Out), ("A1", Out), ("A2", Out),
    ("A3", Out), ("A4", Out), ("A5", Out), ("A6", Out), ("A7", Out), ("A8", Out), ("A9", Out), ("A10", Out),
];

const EPROM: &[(&str, Dir)] = &[
    ("A15", In), ("A12", In), ("A7", In), ("A6", In), ("A5", In), ("A4", In), ("A3", In), ("A2", In), ("A1", In),
    ("A0", In), ("D0", Bi), ("D1", Bi), ("D2", Bi), ("GND", In), ("D3", Bi), ("D4", Bi), ("D5", Bi), ("D6", Bi),
    ("D7", Bi), ("CE", In), ("A10", In), ("OE", In), ("A11", In), ("A9", In), ("A8", In), ("A13", In), ("A14", In),
    ("VCC", In),
];

const SRAM: &[(&str, Dir)] = &[
    ("A14", In), ("A12", In), ("A7", In), ("A6", In), ("A5", In), ("A4", In), ("A3", In), ("A2", In), ("A1", In),
    ("A0", In), ("D0", Bi), ("D1", Bi), ("D2", Bi), ("GND", In), ("D3", Bi), ("D4", Bi), ("D5", Bi), ("D6", Bi),
    ("D7", Bi), ("CE", In), ("A10", In), ("OE", In), ("A11", In), ("A9", In), ("A8", In), ("A13", In), ("WE", In),
    ("VCC", In),
];

const VDP: &[(&str, Dir)] = &[
    ("RAS", Out), ("CAS", Out), ("AD7", Out), ("AD6", Out), ("AD5", Out), ("AD4", Out), ("AD3", Out), ("AD2", Out),
    ("AD1", Out), ("AD0", Out), ("RW", Out), ("GND", In), ("MODE", In), ("CSW", In), ("CSR", In), ("INT", Out),
    ("CD7", Bi), ("CD6", Bi), ("CD5", Bi), ("CD4", Bi), ("CD3", Bi), ("CD2", Bi), ("CD1", Bi), ("CD0", Bi),
    ("RD7", In), ("RD6", In), ("RD5", In), ("RD4", In), ("RD3", In), ("RD2", In), ("RD1", In), ("RD0", In),
    ("VCC", In), ("RESET", In), ("EXTVDP", In), ("COMVID", Out), ("GROMCLK", Out), ("CPUCLK", Out), ("XTAL2", In),
    ("XTAL1", In),
];

const VRAM: &[(&str, Dir)] = &[
    ("AD0", In), ("AD1", In), ("AD2", In), ("AD3", In), ("AD4", In), ("AD5", In), ("AD6", In), ("AD7", In),
    ("RAS", In), ("CAS", In), ("GND", In), ("RD7", Out), ("RD6", Out), ("RD5", Out), ("RD4", Out), ("RD3", Out),
    ("RD2", Out), ("RD1", Out), ("RD0", Out), ("RW", In), ("NC", In), ("VCC", In),
];

const PSG: &[(&str, Dir)] = &[
    ("D5", In), ("D6", In), ("D7", In), ("READY", Out), ("WE", In), ("CE", In), ("AUDIO", Out), ("GND", In),
    ("NC", In), ("D0", In), ("D1", In), ("D2", In), ("D3", In), ("CLOCK", In), ("D4", In), ("VCC", In),
];

const HC138: &[(&str, Dir)] = &[
    ("A", In), ("B", In), ("C", In), ("G2A", In), ("G2B", In), ("G1", In), ("Y7", Out), ("GND", In), ("Y6", Out),
    ("Y5", Out), ("Y4", Out), ("Y3", Out), ("Y2", Out), ("Y1", Out), ("Y0", Out), ("VCC", In),
];

/// 74HC00 / 08 / 32: four 2-input gates.
const QUAD2: &[(&str, Dir)] = &[
    ("1A", In), ("1B", In), ("1Y", Out), ("2A", In), ("2B", In), ("2Y", Out), ("GND", In), ("3Y", Out), ("3A", In),
    ("3B", In), ("4Y", Out), ("4A", In), ("4B", In), ("VCC", In),
];

const HC11: &[(&str, Dir)] = &[
    ("1A", In), ("1B", In), ("2A", In), ("2B", In), ("2C", In), ("2Y", Out), ("GND", In), ("3Y", Out), ("3A", In),
    ("3B", In), ("3C", In), ("1Y", Out), ("1C", In), ("VCC", In),
];

const HC04: &[(&str, Dir)] = &[
    ("1A", In), ("1Y", Out), ("2A", In), ("2Y", Out), ("3A", In), ("3Y", Out), ("GND", In), ("4Y", Out), ("4A", In),
    ("5Y", Out), ("5A", In), ("6Y", Out), ("6A", In), ("VCC", In),
];

const HC541: &[(&str, Dir)] = &[
    ("OE1", In), ("A1", In), ("A2", In), ("A3", In), ("A4", In), ("A5", In), ("A6", In), ("A7", In), ("A8", In),
    ("GND", In), ("Y8", Out), ("Y7", Out), ("Y6", Out), ("Y5", Out), ("Y4", Out), ("Y3", Out), ("Y2", Out),
    ("Y1", Out), ("OE2", In), ("VCC", In),
];

/// Pins of a DIP chip in pin order (pin 1 first), or None if the kind isn't a DIP chip.
pub fn dip(kind: Kind) -> Option<&'static [(&'static str, Dir)]> {
    Some(match kind {
        Kind::Z80 => Z80,
        Kind::Eprom => EPROM,
        Kind::Sram => SRAM,
        Kind::Vdp => VDP,
        Kind::Vram => VRAM,
        Kind::Psg => PSG,
        Kind::Hc138 => HC138,
        Kind::Hc00 | Kind::Hc08 | Kind::Hc32 => QUAD2,
        Kind::Hc11 => HC11,
        Kind::Hc04 => HC04,
        Kind::Hc541 => HC541,
        _ => return None,
    })
}

/// Body width of a DIP chip in grid units.
pub fn dip_width(kind: Kind) -> f32 {
    match dip(kind).map(|p| p.len()).unwrap_or(0) {
        40 => 9.0,
        28 => 7.0,
        22 | 20 => 6.0,
        _ => 5.0,
    }
}

/// (input pin names, output pin names) of a DIP chip, in pin order. Data bus pins count as inputs.
pub fn dip_io(kind: Kind) -> (&'static [&'static str], &'static [&'static str]) {
    static CACHE: OnceLock<HashMap<Kind, (Vec<&'static str>, Vec<&'static str>)>> = OnceLock::new();
    let m = CACHE.get_or_init(|| {
        let mut m = HashMap::new();
        for k in [
            Kind::Z80, Kind::Eprom, Kind::Sram, Kind::Vdp, Kind::Vram, Kind::Psg, Kind::Hc138, Kind::Hc00, Kind::Hc08,
            Kind::Hc32, Kind::Hc11, Kind::Hc04, Kind::Hc541,
        ] {
            let p = dip(k).unwrap();
            let ins = p.iter().filter(|x| x.1 != Out).map(|x| x.0).collect();
            let outs = p.iter().filter(|x| x.1 == Out).map(|x| x.0).collect();
            m.insert(k, (ins, outs));
        }
        m
    });
    match m.get(&kind) {
        Some((i, o)) => (i.as_slice(), o.as_slice()),
        None => (&[], &[]),
    }
}

/// Is it a 74HC glue chip with logic of its own?
pub fn is_glue(kind: Kind) -> bool {
    matches!(kind, Kind::Hc00 | Kind::Hc08 | Kind::Hc32 | Kind::Hc11 | Kind::Hc04 | Kind::Hc138 | Kind::Hc541)
}

/// Outputs of a 74HC chip from its inputs (both in pin order). Without power every output is 0.
pub fn glue_eval(kind: Kind, x: &[bool], out: &mut Vec<bool>) {
    let Some(int) = super::internals::internal(kind) else { return };
    let mut nodes = Vec::with_capacity(int.gates.len());
    int.eval(x, &mut nodes);
    out.clear();
    out.resize(dip_io(kind).1.len(), false);
    for &(o, g) in &int.outs {
        out[o] = nodes[g];
    }
}

/// Bit of the data byte a chip's data pin carries. TI parts (TMS9918A, SN76489) number
/// their pins from the most significant bit: CD0 / D0 is bit 7.
pub fn data_bit(kind: Kind, pin: &str) -> Option<u8> {
    let (pre, ti) = match kind {
        Kind::Vdp => ("CD", true),
        Kind::Psg => ("D", true),
        Kind::Hc541 => ("Y", false),
        _ => ("D", false),
    };
    let n: u8 = pin.strip_prefix(pre)?.parse().ok()?;
    if kind == Kind::Hc541 {
        return (1..=8).contains(&n).then(|| n - 1);
    }
    (n < 8).then(|| if ti { 7 - n } else { n })
}
