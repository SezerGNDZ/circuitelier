//! Assembler for the DA-4 CPU.
//!
//! DA-4: a sample 4-bit CPU built from parts. Every instruction is 1 byte:
//! high 4 bits opcode, low 4 bits operand (n). Program in ROM (16 bytes), data in RAM (16 × 4 bits).
//!
//! | code | instr.  | meaning                        |
//! |------|---------|--------------------------------|
//! | 0    | NOP     | nothing                        |
//! | 1    | ST n    | RAM[n] ← A                     |
//! | 2    | LDI n   | A ← n                          |
//! | 3    | LD n    | A ← RAM[n]                     |
//! | 4    | ADDI n  | A ← A + n        (C, Z)        |
//! | 5    | ADD n   | A ← A + RAM[n]   (C, Z)        |
//! | 6    | SUBI n  | A ← A − n        (C=no borrow) |
//! | 7    | SUB n   | A ← A − RAM[n]                 |
//! | 8    | OUT     | OUTPUT ← A                     |
//! | 9    | JMP n   | jump to address n              |
//! | A    | JC n    | jump if C=1                    |
//! | B    | JZ n    | jump if Z=1                    |
//! | C    | HLT     | halt                           |
//! | D    | JNZ n   | jump if Z=0                    |
//! | E    | JNC n   | jump if C=0                    |

use crate::i18n::t;
use std::collections::HashMap;

pub const MAX_BYTES: usize = 16;

/// (name, opcode, takes an operand, description); descriptions are translated where shown
pub const OPS: [(&str, u8, bool, &str); 15] = [
    ("NOP", 0x0, false, "do nothing"),
    ("ST", 0x1, true, "RAM[n] ← A"),
    ("LDI", 0x2, true, "A ← n"),
    ("LD", 0x3, true, "A ← RAM[n]"),
    ("ADDI", 0x4, true, "A ← A + n  (C, Z)"),
    ("ADD", 0x5, true, "A ← A + RAM[n]  (C, Z)"),
    ("SUBI", 0x6, true, "A ← A − n  (C = no borrow, Z)"),
    ("SUB", 0x7, true, "A ← A − RAM[n]  (C, Z)"),
    ("OUT", 0x8, false, "OUTPUT ← A"),
    ("JMP", 0x9, true, "jump to address n"),
    ("JC", 0xA, true, "jump if C = 1"),
    ("JZ", 0xB, true, "jump if Z = 1"),
    ("HLT", 0xC, false, "halt"),
    ("JNZ", 0xD, true, "jump if Z = 0"),
    ("JNC", 0xE, true, "jump if C = 0"),
];

#[derive(Debug, Clone)]
pub struct AsmError {
    pub line: usize,
    pub msg: String,
}

pub struct Assembled {
    pub bytes: Vec<u8>,
    /// source line of each byte
    pub lines: Vec<usize>,
}

impl Assembled {
    /// Hex text to write into the ROM.
    pub fn hex(&self) -> String {
        self.bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
    }
}

fn strip(line: &str) -> &str {
    let mut l = line;
    for c in [";", "//", "#"] {
        if let Some(i) = l.find(c) {
            l = &l[..i];
        }
    }
    l.trim()
}

fn parse_num(s: &str) -> Option<i64> {
    let t = s.trim().to_ascii_lowercase();
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r.to_string()),
        None => (false, t),
    };
    let v = if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix('$')) {
        i64::from_str_radix(h, 16).ok()?
    } else if let Some(b) = t.strip_prefix("0b").or_else(|| t.strip_prefix('%')) {
        i64::from_str_radix(b, 2).ok()?
    } else if let Some(h) = t.strip_suffix('h') {
        i64::from_str_radix(h, 16).ok()?
    } else {
        t.parse().ok()?
    };
    Some(if neg { -v } else { v })
}

/// Splits a line into its label and instruction parts.
fn split_label(l: &str) -> (Option<&str>, &str) {
    if let Some(i) = l.find(':') {
        let name = l[..i].trim();
        if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return (Some(name), l[i + 1..].trim());
        }
    }
    (None, l)
}

pub fn assemble(src: &str) -> Result<Assembled, Vec<AsmError>> {
    let mut errs = Vec::new();
    // pass 1: labels
    let mut labels: HashMap<String, i64> = HashMap::new();
    let mut addr: i64 = 0;
    for (ln, raw) in src.lines().enumerate() {
        let (label, rest) = split_label(strip(raw));
        if let Some(name) = label {
            let key = name.to_ascii_lowercase();
            if labels.contains_key(&key) {
                errs.push(AsmError { line: ln + 1, msg: tf!("label '{name}' is defined twice", name) });
            }
            labels.insert(key, addr);
        }
        if !rest.is_empty() {
            let first = rest.split_whitespace().next().unwrap().to_ascii_uppercase();
            if first == ".DB" || first == "DB" {
                addr += rest.split_whitespace().skip(1).flat_map(|t| t.split(',')).filter(|t| !t.trim().is_empty()).count() as i64;
            } else {
                addr += 1;
            }
        }
    }
    // pass 2: encoding
    let mut bytes = Vec::new();
    let mut lines = Vec::new();
    let value = |tok: &str, ln: usize, errs: &mut Vec<AsmError>| -> u8 {
        let v = parse_num(tok).or_else(|| labels.get(&tok.to_ascii_lowercase()).copied());
        match v {
            Some(v) if (0..=15).contains(&v) => v as u8,
            Some(v) => {
                errs.push(AsmError { line: ln, msg: tf!("{v} doesn't fit in 4 bits (must be 0-15)", v) });
                0
            }
            None => {
                errs.push(AsmError { line: ln, msg: tf!("'{tok}' isn't a number or a known label", tok) });
                0
            }
        }
    };
    for (ln, raw) in src.lines().enumerate() {
        let ln = ln + 1;
        let (_, rest) = split_label(strip(raw));
        if rest.is_empty() {
            continue;
        }
        let mut it = rest.split_whitespace();
        let mn = it.next().unwrap().to_ascii_uppercase();
        let args: Vec<&str> = it.flat_map(|t| t.split(',')).map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
        if mn == ".DB" || mn == "DB" {
            for a in args {
                match parse_num(a) {
                    Some(v) if (0..=255).contains(&v) => {
                        bytes.push(v as u8);
                        lines.push(ln);
                    }
                    _ => errs.push(AsmError { line: ln, msg: tf!("'{a}' isn't a byte (0-255)", a) }),
                }
            }
            continue;
        }
        let Some(&(_, code, takes, _)) = OPS.iter().find(|o| o.0 == mn) else {
            let names: Vec<&str> = OPS.iter().map(|o| o.0).collect();
            errs.push(AsmError { line: ln, msg: tf!("unknown instruction '{mn}' (instructions: {list})", mn, list = names.join(", ")) });
            continue;
        };
        let n = if takes {
            match args.as_slice() {
                [a] => value(a, ln, &mut errs),
                [] => {
                    errs.push(AsmError { line: ln, msg: tf!("{mn} needs an operand, e.g. {mn} 3", mn) });
                    0
                }
                _ => {
                    errs.push(AsmError { line: ln, msg: tf!("{mn} takes a single operand", mn) });
                    0
                }
            }
        } else {
            if !args.is_empty() {
                errs.push(AsmError { line: ln, msg: tf!("{mn} takes no operand", mn) });
            }
            0
        };
        bytes.push((code << 4) | n);
        lines.push(ln);
    }
    if bytes.len() > MAX_BYTES {
        errs.push(AsmError { line: *lines.get(MAX_BYTES).unwrap_or(&0), msg: tf!("the program is {n} bytes, the ROM holds at most {max} bytes", n = bytes.len(), max = MAX_BYTES) });
    }
    if errs.is_empty() { Ok(Assembled { bytes, lines }) } else { Err(errs) }
}

/// Turns a byte into a readable instruction.
pub fn disasm(b: u8) -> String {
    let (op, n) = (b >> 4, b & 15);
    match OPS.iter().find(|o| o.1 == op) {
        Some(&(name, _, true, _)) => format!("{name} {n}"),
        Some(&(name, _, false, _)) => name.to_string(),
        None => format!(".db {b}"),
    }
}

/// Instruction set summary for the AI and for help.
pub fn isa_text() -> String {
    let mut s = String::from(t(
        "DA-4 ISA: 1 byte per instruction = opcode (high nibble) + operand n (low nibble, 0-15). Program in rom16x8 (16 bytes), data in ram16x4. A is the 4-bit accumulator; flags C (carry / no-borrow) and Z (zero) are set only by ADDI/ADD/SUBI/SUB.\n",
    ));
    for (name, code, takes, desc) in OPS {
        s += &format!("  {code:X}  {name}{}  {}\n", if takes { " n" } else { "" }, t(desc));
    }
    s += t("Syntax: 'label:' then instruction; ';' comments; numbers 12, 0xC, 0b1100; '.db 1, 2' raw bytes.");
    s
}
