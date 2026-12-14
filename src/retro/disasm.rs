//! Z80 disassembler: the instruction at an address as text (Zilog mnemonics).

const R: [&str; 8] = ["B", "C", "D", "E", "H", "L", "(HL)", "A"];
const RP: [&str; 4] = ["BC", "DE", "HL", "SP"];
const RP2: [&str; 4] = ["BC", "DE", "HL", "AF"];
const CC: [&str; 8] = ["NZ", "Z", "NC", "C", "PO", "PE", "P", "M"];
const ALU: [&str; 8] = ["ADD A,", "ADC A,", "SUB ", "SBC A,", "AND ", "XOR ", "OR ", "CP "];
const ROT: [&str; 8] = ["RLC", "RRC", "RL", "RR", "SLA", "SRA", "SLL", "SRL"];
const BLI: [[&str; 4]; 4] = [
    ["LDI", "CPI", "INI", "OUTI"],
    ["LDD", "CPD", "IND", "OUTD"],
    ["LDIR", "CPIR", "INIR", "OTIR"],
    ["LDDR", "CPDR", "INDR", "OTDR"],
];

struct Rd<'a> {
    mem: &'a dyn Fn(u16) -> u8,
    pc: u16,
    n: u16,
}

impl Rd<'_> {
    fn b(&mut self) -> u8 {
        let v = (self.mem)(self.pc.wrapping_add(self.n));
        self.n += 1;
        v
    }
    fn w(&mut self) -> u16 {
        let lo = self.b() as u16;
        lo | (self.b() as u16) << 8
    }
    fn rel(&mut self) -> String {
        let d = self.b() as i8;
        format!("{:04X}", self.pc.wrapping_add(self.n).wrapping_add(d as u16))
    }
}

/// Text of the instruction at `pc` and its length in bytes.
pub fn disasm(mem: &dyn Fn(u16) -> u8, pc: u16) -> (String, u16) {
    let mut rd = Rd { mem, pc, n: 0 };
    let mut op = rd.b();
    let mut idx: Option<&str> = None;
    while op == 0xDD || op == 0xFD {
        idx = Some(if op == 0xDD { "IX" } else { "IY" });
        op = rd.b();
    }
    let s = match (op, idx) {
        (0xCB, Some(ix)) => {
            let d = rd.b() as i8;
            let op = rd.b();
            let (x, y) = (op >> 6, (op >> 3) & 7);
            let m = format!("({ix}{d:+})");
            match x {
                0 => format!("{} {m}", ROT[y as usize]),
                1 => format!("BIT {y},{m}"),
                2 => format!("RES {y},{m}"),
                _ => format!("SET {y},{m}"),
            }
        }
        (0xCB, None) => {
            let op = rd.b();
            let (x, y, z) = (op >> 6, (op >> 3) & 7, op & 7);
            match x {
                0 => format!("{} {}", ROT[y as usize], R[z as usize]),
                1 => format!("BIT {y},{}", R[z as usize]),
                2 => format!("RES {y},{}", R[z as usize]),
                _ => format!("SET {y},{}", R[z as usize]),
            }
        }
        (0xED, _) => ed(&mut rd),
        _ => main(&mut rd, op, idx),
    };
    (s, rd.n)
}

fn ed(rd: &mut Rd) -> String {
    let op = rd.b();
    let (x, y, z) = (op >> 6, ((op >> 3) & 7) as usize, op & 7);
    let (p, q) = (y >> 1, y & 1);
    match (x, z) {
        (1, 0) => if y == 6 { "IN (C)".into() } else { format!("IN {},(C)", R[y]) },
        (1, 1) => if y == 6 { "OUT (C),0".into() } else { format!("OUT (C),{}", R[y]) },
        (1, 2) => format!("{} HL,{}", if q == 0 { "SBC" } else { "ADC" }, RP[p]),
        (1, 3) => {
            let nn = rd.w();
            if q == 0 { format!("LD ({nn:04X}),{}", RP[p]) } else { format!("LD {},({nn:04X})", RP[p]) }
        }
        (1, 4) => "NEG".into(),
        (1, 5) => if y == 1 { "RETI".into() } else { "RETN".into() },
        (1, 6) => format!("IM {}", [0, 0, 1, 2, 0, 0, 1, 2][y]),
        (1, 7) => ["LD I,A", "LD R,A", "LD A,I", "LD A,R", "RRD", "RLD", "NOP", "NOP"][y].into(),
        (2, 0..=3) if y >= 4 => BLI[y - 4][z as usize].into(),
        _ => format!("NOP* (ED {op:02X})"),
    }
}

fn main(rd: &mut Rd, op: u8, idx: Option<&str>) -> String {
    let (x, y, z) = (op >> 6, ((op >> 3) & 7) as usize, (op & 7) as usize);
    let (p, q) = (y >> 1, y & 1);
    let hl = idx.unwrap_or("HL");
    // an (HL) operand with IX / IY reads its displacement right after the opcode
    let mut mem_operand = |rd: &mut Rd| -> String {
        match idx {
            Some(ix) => format!("({ix}{:+})", rd.b() as i8),
            None => "(HL)".into(),
        }
    };
    // register names: with IX/IY, H and L become IXH / IXL unless the instruction also uses (HL)
    let reg = |i: usize, uses_mem: bool| -> String {
        match (i, idx) {
            (4, Some(ix)) if !uses_mem => format!("{ix}H"),
            (5, Some(ix)) if !uses_mem => format!("{ix}L"),
            _ => R[i].into(),
        }
    };
    let rp = |i: usize| if i == 2 { hl.to_string() } else { RP[i].to_string() };
    let rp2 = |i: usize| if i == 2 { hl.to_string() } else { RP2[i].to_string() };
    match x {
        0 => match z {
            0 => match y {
                0 => "NOP".into(),
                1 => "EX AF,AF'".into(),
                2 => format!("DJNZ {}", rd.rel()),
                3 => format!("JR {}", rd.rel()),
                _ => format!("JR {},{}", CC[y - 4], rd.rel()),
            },
            1 => if q == 0 { format!("LD {},{:04X}", rp(p), rd.w()) } else { format!("ADD {hl},{}", rp(p)) },
            2 => match (q, p) {
                (0, 0) => "LD (BC),A".into(),
                (0, 1) => "LD (DE),A".into(),
                (0, 2) => format!("LD ({:04X}),{hl}", rd.w()),
                (0, _) => format!("LD ({:04X}),A", rd.w()),
                (_, 0) => "LD A,(BC)".into(),
                (_, 1) => "LD A,(DE)".into(),
                (_, 2) => format!("LD {hl},({:04X})", rd.w()),
                _ => format!("LD A,({:04X})", rd.w()),
            },
            3 => format!("{} {}", if q == 0 { "INC" } else { "DEC" }, rp(p)),
            4 | 5 => {
                let o = if y == 6 { mem_operand(rd) } else { reg(y, false) };
                format!("{} {o}", if z == 4 { "INC" } else { "DEC" })
            }
            6 => {
                let o = if y == 6 { mem_operand(rd) } else { reg(y, false) };
                format!("LD {o},{:02X}", rd.b())
            }
            _ => ["RLCA", "RRCA", "RLA", "RRA", "DAA", "CPL", "SCF", "CCF"][y].into(),
        },
        1 => {
            if y == 6 && z == 6 {
                "HALT".into()
            } else if y == 6 || z == 6 {
                let m = mem_operand(rd);
                if y == 6 { format!("LD {m},{}", R[z]) } else { format!("LD {},{m}", R[y]) }
            } else {
                format!("LD {},{}", reg(y, false), reg(z, false))
            }
        }
        2 => {
            let o = if z == 6 { mem_operand(rd) } else { reg(z, false) };
            format!("{}{o}", ALU[y])
        }
        _ => match z {
            0 => format!("RET {}", CC[y]),
            1 => match (q, p) {
                (0, _) => format!("POP {}", rp2(p)),
                (_, 0) => "RET".into(),
                (_, 1) => "EXX".into(),
                (_, 2) => format!("JP ({hl})"),
                _ => format!("LD SP,{hl}"),
            },
            2 => format!("JP {},{:04X}", CC[y], rd.w()),
            3 => match y {
                0 => format!("JP {:04X}", rd.w()),
                2 => format!("OUT ({:02X}),A", rd.b()),
                3 => format!("IN A,({:02X})", rd.b()),
                4 => format!("EX (SP),{hl}"),
                5 => "EX DE,HL".into(),
                6 => "DI".into(),
                7 => "EI".into(),
                _ => "CB".into(),
            },
            4 => format!("CALL {},{:04X}", CC[y], rd.w()),
            5 => match (q, p) {
                (0, _) => format!("PUSH {}", rp2(p)),
                (_, 0) => format!("CALL {:04X}", rd.w()),
                _ => "?".into(),
            },
            6 => format!("{}{:02X}", ALU[y], rd.b()),
            _ => format!("RST {:02X}", y * 8),
        },
    }
}
