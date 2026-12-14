//! Zilog Z80 CPU core.
//!
//! Every documented instruction plus the undocumented ones games rely on (IXH/IXL, SLL,
//! DDCB register copies), the undocumented X/Y flag bits and MEMPTR (WZ), interrupt modes
//! 0/1/2, NMI, HALT and the one-instruction delay after EI. Timing is per instruction in
//! T-states (clock cycles).

/// What the CPU sees on its pins: memory and I/O cycles.
pub trait Bus {
    fn read(&mut self, addr: u16) -> u8;
    fn write(&mut self, addr: u16, v: u8);
    fn input(&mut self, port: u16) -> u8;
    fn output(&mut self, port: u16, v: u8);
}

const FC: u8 = 0x01;
const FN: u8 = 0x02;
const FP: u8 = 0x04;
const FX: u8 = 0x08;
const FH: u8 = 0x10;
const FY: u8 = 0x20;
const FZ: u8 = 0x40;
const FS: u8 = 0x80;

/// Which register replaces HL (DD / FD prefix).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Idx {
    Hl,
    Ix,
    Iy,
}

fn parity(v: u8) -> bool {
    v.count_ones() % 2 == 0
}

/// S, Z, Y, X and P/V (parity) of a result.
fn szp(v: u8) -> u8 {
    let mut f = v & (FS | FY | FX);
    if v == 0 {
        f |= FZ;
    }
    if parity(v) {
        f |= FP;
    }
    f
}

fn sz(v: u8) -> u8 {
    let mut f = v & (FS | FY | FX);
    if v == 0 {
        f |= FZ;
    }
    f
}

// T-states of the unprefixed opcodes (conditional jumps/calls/returns: the not-taken time).
const CYC: [u8; 256] = [
    4, 10, 7, 6, 4, 4, 7, 4, 4, 11, 7, 6, 4, 4, 7, 4, //
    8, 10, 7, 6, 4, 4, 7, 4, 12, 11, 7, 6, 4, 4, 7, 4, //
    7, 10, 16, 6, 4, 4, 7, 4, 7, 11, 16, 6, 4, 4, 7, 4, //
    7, 10, 13, 6, 11, 11, 10, 4, 7, 11, 13, 6, 4, 4, 7, 4, //
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, //
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, //
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, //
    7, 7, 7, 7, 7, 7, 4, 7, 4, 4, 4, 4, 4, 4, 7, 4, //
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, //
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, //
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, //
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, //
    5, 10, 10, 10, 10, 11, 7, 11, 5, 10, 10, 0, 10, 17, 7, 11, //
    5, 10, 10, 11, 10, 11, 7, 11, 5, 4, 10, 11, 10, 0, 7, 11, //
    5, 10, 10, 19, 10, 11, 7, 11, 5, 4, 10, 4, 10, 0, 7, 11, //
    5, 10, 10, 4, 10, 11, 7, 11, 5, 6, 10, 4, 10, 0, 7, 11, //
];

#[derive(Clone, Debug, Default)]
pub struct Z80 {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub a_: u8,
    pub f_: u8,
    pub b_: u8,
    pub c_: u8,
    pub d_: u8,
    pub e_: u8,
    pub h_: u8,
    pub l_: u8,
    pub ix: u16,
    pub iy: u16,
    pub sp: u16,
    pub pc: u16,
    pub i: u8,
    pub r: u8,
    pub iff1: bool,
    pub iff2: bool,
    pub im: u8,
    pub halted: bool,
    /// Interrupts are not accepted right after EI.
    ei_wait: bool,
    /// Internal MEMPTR register (shows up in the X/Y flags of BIT n,(HL)).
    pub wz: u16,
    /// Total T-states run.
    pub cycles: u64,
    /// The /INT pin is held low (level-triggered).
    pub int_line: bool,
    /// A falling edge on /NMI is waiting to be served.
    pub nmi_pending: bool,
    /// Extra T-states of the current instruction (taken branches, repeated block ops).
    extra: u32,
}

impl Z80 {
    pub fn new() -> Self {
        let mut z = Z80::default();
        z.reset();
        z
    }

    /// The /RESET pin: PC, I, R and the interrupt state are cleared.
    pub fn reset(&mut self) {
        self.pc = 0;
        self.i = 0;
        self.r = 0;
        self.iff1 = false;
        self.iff2 = false;
        self.im = 0;
        self.halted = false;
        self.ei_wait = false;
        self.sp = 0xFFFF;
        self.a = 0xFF;
        self.f = 0xFF;
        self.nmi_pending = false;
    }

    // ---------- register pairs ----------
    pub fn bc(&self) -> u16 {
        u16::from_le_bytes([self.c, self.b])
    }
    pub fn de(&self) -> u16 {
        u16::from_le_bytes([self.e, self.d])
    }
    pub fn hl(&self) -> u16 {
        u16::from_le_bytes([self.l, self.h])
    }
    pub fn af(&self) -> u16 {
        u16::from_le_bytes([self.f, self.a])
    }
    pub fn set_bc(&mut self, v: u16) {
        [self.c, self.b] = v.to_le_bytes();
    }
    pub fn set_de(&mut self, v: u16) {
        [self.e, self.d] = v.to_le_bytes();
    }
    pub fn set_hl(&mut self, v: u16) {
        [self.l, self.h] = v.to_le_bytes();
    }
    pub fn set_af(&mut self, v: u16) {
        [self.f, self.a] = v.to_le_bytes();
    }

    fn idx(&self, x: Idx) -> u16 {
        match x {
            Idx::Hl => self.hl(),
            Idx::Ix => self.ix,
            Idx::Iy => self.iy,
        }
    }
    fn set_idx(&mut self, x: Idx, v: u16) {
        match x {
            Idx::Hl => self.set_hl(v),
            Idx::Ix => self.ix = v,
            Idx::Iy => self.iy = v,
        }
    }

    /// Register pair by index: BC, DE, HL (or IX/IY), SP.
    fn rp(&self, i: u8, x: Idx) -> u16 {
        match i & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => self.idx(x),
            _ => self.sp,
        }
    }
    fn set_rp(&mut self, i: u8, x: Idx, v: u16) {
        match i & 3 {
            0 => self.set_bc(v),
            1 => self.set_de(v),
            2 => self.set_idx(x, v),
            _ => self.sp = v,
        }
    }
    /// Pairs for PUSH / POP: BC, DE, HL (IX/IY), AF.
    fn rp2(&self, i: u8, x: Idx) -> u16 {
        if i & 3 == 3 { self.af() } else { self.rp(i, x) }
    }
    fn set_rp2(&mut self, i: u8, x: Idx, v: u16) {
        if i & 3 == 3 { self.set_af(v) } else { self.set_rp(i, x, v) }
    }

    /// 8-bit register by index (6 = (HL) is handled by the caller). With a prefix, H and L
    /// are the halves of IX / IY.
    fn reg(&self, i: u8, x: Idx) -> u8 {
        match i & 7 {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => (self.idx(x) >> 8) as u8,
            5 => self.idx(x) as u8,
            7 => self.a,
            _ => 0,
        }
    }
    fn set_reg(&mut self, i: u8, x: Idx, v: u8) {
        match i & 7 {
            0 => self.b = v,
            1 => self.c = v,
            2 => self.d = v,
            3 => self.e = v,
            4 => {
                let o = self.idx(x);
                self.set_idx(x, (o & 0x00FF) | ((v as u16) << 8));
            }
            5 => {
                let o = self.idx(x);
                self.set_idx(x, (o & 0xFF00) | v as u16);
            }
            7 => self.a = v,
            _ => {}
        }
    }

    // ---------- memory helpers ----------
    fn inc_r(&mut self) {
        self.r = (self.r & 0x80) | (self.r.wrapping_add(1) & 0x7F);
    }
    fn fetch<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let v = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }
    fn fetch16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let lo = self.fetch(bus) as u16;
        let hi = self.fetch(bus) as u16;
        lo | (hi << 8)
    }
    fn read16<B: Bus>(bus: &mut B, a: u16) -> u16 {
        let lo = bus.read(a) as u16;
        let hi = bus.read(a.wrapping_add(1)) as u16;
        lo | (hi << 8)
    }
    fn write16<B: Bus>(bus: &mut B, a: u16, v: u16) {
        bus.write(a, v as u8);
        bus.write(a.wrapping_add(1), (v >> 8) as u8);
    }
    fn push<B: Bus>(&mut self, bus: &mut B, v: u16) {
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, (v >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, v as u8);
    }
    fn pop<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let lo = bus.read(self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        let hi = bus.read(self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        lo | (hi << 8)
    }
    /// Address of the memory operand: (HL), or (IX+d) / (IY+d) with d fetched now.
    fn mem_addr<B: Bus>(&mut self, bus: &mut B, x: Idx) -> u16 {
        match x {
            Idx::Hl => self.hl(),
            _ => {
                let d = self.fetch(bus) as i8;
                let a = self.idx(x).wrapping_add(d as u16);
                self.wz = a;
                a
            }
        }
    }

    fn cond(&self, c: u8) -> bool {
        match c & 7 {
            0 => self.f & FZ == 0,
            1 => self.f & FZ != 0,
            2 => self.f & FC == 0,
            3 => self.f & FC != 0,
            4 => self.f & FP == 0,
            5 => self.f & FP != 0,
            6 => self.f & FS == 0,
            _ => self.f & FS != 0,
        }
    }

    // ---------- ALU ----------
    fn add8(&mut self, v: u8, carry: bool) {
        let a = self.a;
        let c = (carry && self.f & FC != 0) as u16;
        let r16 = a as u16 + v as u16 + c;
        let r = r16 as u8;
        let mut f = sz(r);
        if (a ^ v ^ r) & 0x10 != 0 {
            f |= FH;
        }
        if (a ^ r) & (v ^ r) & 0x80 != 0 {
            f |= FP;
        }
        if r16 > 0xFF {
            f |= FC;
        }
        self.a = r;
        self.f = f;
    }
    fn sub8(&mut self, v: u8, carry: bool, store: bool) {
        let a = self.a;
        let c = (carry && self.f & FC != 0) as u16;
        let r16 = (a as u16).wrapping_sub(v as u16).wrapping_sub(c);
        let r = r16 as u8;
        let mut f = (r & FS) | FN;
        if r == 0 {
            f |= FZ;
        }
        // CP takes X/Y from the operand, SUB/SBC from the result
        f |= if store { r & (FY | FX) } else { v & (FY | FX) };
        if (a ^ v ^ r) & 0x10 != 0 {
            f |= FH;
        }
        if (a ^ v) & (a ^ r) & 0x80 != 0 {
            f |= FP;
        }
        if r16 > 0xFF {
            f |= FC;
        }
        if store {
            self.a = r;
        }
        self.f = f;
    }
    fn alu(&mut self, op: u8, v: u8) {
        match op & 7 {
            0 => self.add8(v, false),
            1 => self.add8(v, true),
            2 => self.sub8(v, false, true),
            3 => self.sub8(v, true, true),
            4 => {
                self.a &= v;
                self.f = szp(self.a) | FH;
            }
            5 => {
                self.a ^= v;
                self.f = szp(self.a);
            }
            6 => {
                self.a |= v;
                self.f = szp(self.a);
            }
            _ => self.sub8(v, false, false),
        }
    }
    fn inc8(&mut self, v: u8) -> u8 {
        let r = v.wrapping_add(1);
        let mut f = (self.f & FC) | sz(r);
        if v & 0x0F == 0x0F {
            f |= FH;
        }
        if v == 0x7F {
            f |= FP;
        }
        self.f = f;
        r
    }
    fn dec8(&mut self, v: u8) -> u8 {
        let r = v.wrapping_sub(1);
        let mut f = (self.f & FC) | sz(r) | FN;
        if v & 0x0F == 0 {
            f |= FH;
        }
        if v == 0x80 {
            f |= FP;
        }
        self.f = f;
        r
    }
    fn add16(&mut self, a: u16, b: u16) -> u16 {
        let r32 = a as u32 + b as u32;
        let r = r32 as u16;
        let mut f = self.f & (FS | FZ | FP);
        f |= ((r >> 8) as u8) & (FY | FX);
        if (a ^ b ^ r) & 0x1000 != 0 {
            f |= FH;
        }
        if r32 > 0xFFFF {
            f |= FC;
        }
        self.f = f;
        self.wz = a.wrapping_add(1);
        r
    }
    fn adc16(&mut self, b: u16) {
        let a = self.hl();
        let c = (self.f & FC) as u32;
        let r32 = a as u32 + b as u32 + c;
        let r = r32 as u16;
        let mut f = ((r >> 8) as u8) & (FS | FY | FX);
        if r == 0 {
            f |= FZ;
        }
        if (a ^ b ^ r) & 0x1000 != 0 {
            f |= FH;
        }
        if (a ^ r) & (b ^ r) & 0x8000 != 0 {
            f |= FP;
        }
        if r32 > 0xFFFF {
            f |= FC;
        }
        self.f = f;
        self.wz = a.wrapping_add(1);
        self.set_hl(r);
    }
    fn sbc16(&mut self, b: u16) {
        let a = self.hl();
        let c = (self.f & FC) as u32;
        let r32 = (a as u32).wrapping_sub(b as u32).wrapping_sub(c);
        let r = r32 as u16;
        let mut f = (((r >> 8) as u8) & (FS | FY | FX)) | FN;
        if r == 0 {
            f |= FZ;
        }
        if (a ^ b ^ r) & 0x1000 != 0 {
            f |= FH;
        }
        if (a ^ b) & (a ^ r) & 0x8000 != 0 {
            f |= FP;
        }
        if r32 > 0xFFFF {
            f |= FC;
        }
        self.f = f;
        self.wz = a.wrapping_add(1);
        self.set_hl(r);
    }
    /// CB rotate / shift group: op 0-7 = RLC RRC RL RR SLA SRA SLL SRL.
    fn rot(&mut self, op: u8, v: u8) -> u8 {
        let cin = self.f & FC;
        let (r, c) = match op & 7 {
            0 => (v.rotate_left(1), v >> 7),
            1 => (v.rotate_right(1), v & 1),
            2 => ((v << 1) | cin, v >> 7),
            3 => ((v >> 1) | (cin << 7), v & 1),
            4 => (v << 1, v >> 7),
            5 => ((v >> 1) | (v & 0x80), v & 1),
            6 => ((v << 1) | 1, v >> 7),
            _ => (v >> 1, v & 1),
        };
        self.f = szp(r) | c;
        r
    }
    fn bit(&mut self, n: u8, v: u8, xy: u8) {
        let set = v & (1 << n) != 0;
        let mut f = (self.f & FC) | FH | (xy & (FY | FX));
        if !set {
            f |= FZ | FP;
        }
        if n == 7 && set {
            f |= FS;
        }
        self.f = f;
    }
    fn daa(&mut self) {
        let a = self.a;
        let n = self.f & FN != 0;
        let h = self.f & FH != 0;
        let mut c = self.f & FC != 0;
        let mut corr = 0u8;
        if h || a & 0x0F > 9 {
            corr |= 0x06;
        }
        if c || a > 0x99 {
            corr |= 0x60;
            c = true;
        }
        let r = if n { a.wrapping_sub(corr) } else { a.wrapping_add(corr) };
        let hf = if n { h && a & 0x0F < 6 } else { a & 0x0F > 9 };
        let mut f = szp(r) | (self.f & FN);
        if hf {
            f |= FH;
        }
        if c {
            f |= FC;
        }
        self.a = r;
        self.f = f;
    }

    // ---------- interrupts ----------
    /// Serves a pending NMI or interrupt. Returns the T-states used (0 if none).
    fn interrupt<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if self.nmi_pending {
            self.nmi_pending = false;
            self.halted = false;
            self.iff1 = false;
            self.inc_r();
            let pc = self.pc;
            self.push(bus, pc);
            self.pc = 0x0066;
            self.wz = self.pc;
            return 11;
        }
        if self.int_line && self.iff1 && !self.ei_wait {
            self.halted = false;
            self.iff1 = false;
            self.iff2 = false;
            self.inc_r();
            let pc = self.pc;
            self.push(bus, pc);
            // nothing drives the data bus during the acknowledge cycle: it reads 0xFF (RST 38h)
            match self.im {
                2 => {
                    let v = ((self.i as u16) << 8) | 0xFF;
                    self.pc = Self::read16(bus, v);
                    self.wz = self.pc;
                    return 19;
                }
                _ => {
                    self.pc = 0x0038;
                    self.wz = self.pc;
                    return 13;
                }
            }
        }
        0
    }

    /// Runs one instruction (or serves an interrupt). Returns the T-states it took.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let t = self.interrupt(bus);
        if t > 0 {
            self.cycles += t as u64;
            return t;
        }
        self.ei_wait = false;
        if self.halted {
            self.inc_r();
            self.cycles += 4;
            return 4;
        }
        self.extra = 0;
        self.inc_r();
        let op = self.fetch(bus);
        let t = match op {
            0xCB => self.exec_cb(bus, Idx::Hl),
            0xED => self.exec_ed(bus),
            0xDD | 0xFD => {
                let mut x = if op == 0xDD { Idx::Ix } else { Idx::Iy };
                let mut t = 0;
                // several prefixes in a row: only the last one counts (4 T-states each)
                loop {
                    self.inc_r();
                    let op2 = self.fetch(bus);
                    match op2 {
                        0xDD | 0xFD => {
                            t += 4;
                            x = if op2 == 0xDD { Idx::Ix } else { Idx::Iy };
                        }
                        0xCB => {
                            t += self.exec_ddcb(bus, x);
                            break;
                        }
                        0xED => {
                            // the prefix has no effect
                            t += 4 + self.exec_ed(bus);
                            break;
                        }
                        _ => {
                            t += self.exec_main(bus, op2, x);
                            break;
                        }
                    }
                }
                t
            }
            _ => self.exec_main(bus, op, Idx::Hl),
        };
        let t = t + self.extra;
        self.cycles += t as u64;
        t
    }

    /// Unprefixed opcode, or a DD/FD opcode (x = IX/IY).
    fn exec_main<B: Bus>(&mut self, bus: &mut B, op: u8, x: Idx) -> u32 {
        let pre = x != Idx::Hl;
        let mut t = CYC[op as usize] as u32 + if pre { 4 } else { 0 };
        let y = (op >> 3) & 7;
        let z = op & 7;
        match op {
            // ----- 0x00-0x3F -----
            0x00 => {}
            0x08 => {
                std::mem::swap(&mut self.a, &mut self.a_);
                std::mem::swap(&mut self.f, &mut self.f_);
            }
            0x10 => {
                let d = self.fetch(bus) as i8;
                self.b = self.b.wrapping_sub(1);
                if self.b != 0 {
                    self.pc = self.pc.wrapping_add(d as u16);
                    self.wz = self.pc;
                    t += 5;
                }
            }
            0x18 => {
                let d = self.fetch(bus) as i8;
                self.pc = self.pc.wrapping_add(d as u16);
                self.wz = self.pc;
            }
            0x20 | 0x28 | 0x30 | 0x38 => {
                let d = self.fetch(bus) as i8;
                if self.cond(y - 4) {
                    self.pc = self.pc.wrapping_add(d as u16);
                    self.wz = self.pc;
                    t += 5;
                }
            }
            0x01 | 0x11 | 0x21 | 0x31 => {
                let v = self.fetch16(bus);
                self.set_rp(y >> 1, x, v);
            }
            0x09 | 0x19 | 0x29 | 0x39 => {
                let a = self.idx(x);
                let b = self.rp(y >> 1, x);
                let r = self.add16(a, b);
                self.set_idx(x, r);
            }
            0x02 => {
                bus.write(self.bc(), self.a);
                self.wz = ((self.bc().wrapping_add(1)) & 0xFF) | ((self.a as u16) << 8);
            }
            0x12 => {
                bus.write(self.de(), self.a);
                self.wz = ((self.de().wrapping_add(1)) & 0xFF) | ((self.a as u16) << 8);
            }
            0x0A => {
                self.a = bus.read(self.bc());
                self.wz = self.bc().wrapping_add(1);
            }
            0x1A => {
                self.a = bus.read(self.de());
                self.wz = self.de().wrapping_add(1);
            }
            0x22 => {
                let a = self.fetch16(bus);
                let v = self.idx(x);
                Self::write16(bus, a, v);
                self.wz = a.wrapping_add(1);
            }
            0x2A => {
                let a = self.fetch16(bus);
                let v = Self::read16(bus, a);
                self.set_idx(x, v);
                self.wz = a.wrapping_add(1);
            }
            0x32 => {
                let a = self.fetch16(bus);
                bus.write(a, self.a);
                self.wz = (a.wrapping_add(1) & 0xFF) | ((self.a as u16) << 8);
            }
            0x3A => {
                let a = self.fetch16(bus);
                self.a = bus.read(a);
                self.wz = a.wrapping_add(1);
            }
            0x03 | 0x13 | 0x23 | 0x33 => {
                let v = self.rp(y >> 1, x).wrapping_add(1);
                self.set_rp(y >> 1, x, v);
            }
            0x0B | 0x1B | 0x2B | 0x3B => {
                let v = self.rp(y >> 1, x).wrapping_sub(1);
                self.set_rp(y >> 1, x, v);
            }
            0x34 | 0x35 => {
                let a = self.mem_addr(bus, x);
                if pre {
                    t += 8;
                }
                let v = bus.read(a);
                let r = if op == 0x34 { self.inc8(v) } else { self.dec8(v) };
                bus.write(a, r);
            }
            0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x3C => {
                let v = self.reg(y, x);
                let r = self.inc8(v);
                self.set_reg(y, x, r);
            }
            0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x3D => {
                let v = self.reg(y, x);
                let r = self.dec8(v);
                self.set_reg(y, x, r);
            }
            0x36 => {
                let a = self.mem_addr(bus, x);
                if pre {
                    t += 5;
                }
                let v = self.fetch(bus);
                bus.write(a, v);
            }
            0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x3E => {
                let v = self.fetch(bus);
                self.set_reg(y, x, v);
            }
            0x07 => {
                let c = self.a >> 7;
                self.a = self.a.rotate_left(1);
                self.f = (self.f & (FS | FZ | FP)) | (self.a & (FY | FX)) | c;
            }
            0x0F => {
                let c = self.a & 1;
                self.a = self.a.rotate_right(1);
                self.f = (self.f & (FS | FZ | FP)) | (self.a & (FY | FX)) | c;
            }
            0x17 => {
                let c = self.a >> 7;
                self.a = (self.a << 1) | (self.f & FC);
                self.f = (self.f & (FS | FZ | FP)) | (self.a & (FY | FX)) | c;
            }
            0x1F => {
                let c = self.a & 1;
                self.a = (self.a >> 1) | ((self.f & FC) << 7);
                self.f = (self.f & (FS | FZ | FP)) | (self.a & (FY | FX)) | c;
            }
            0x27 => self.daa(),
            0x2F => {
                self.a = !self.a;
                self.f = (self.f & (FS | FZ | FP | FC)) | FH | FN | (self.a & (FY | FX));
            }
            0x37 => {
                self.f = (self.f & (FS | FZ | FP)) | FC | (self.a & (FY | FX));
            }
            0x3F => {
                let c = self.f & FC;
                self.f = (self.f & (FS | FZ | FP)) | (self.a & (FY | FX)) | if c != 0 { FH } else { FC };
            }
            // ----- 0x40-0x7F: LD r,r' / HALT -----
            0x76 => {
                self.halted = true;
            }
            0x40..=0x7F => {
                if z == 6 {
                    let a = self.mem_addr(bus, x);
                    if pre {
                        t += 8;
                    }
                    let v = bus.read(a);
                    self.set_reg(y, Idx::Hl, v);
                } else if y == 6 {
                    let a = self.mem_addr(bus, x);
                    if pre {
                        t += 8;
                    }
                    let v = self.reg(z, Idx::Hl);
                    bus.write(a, v);
                } else {
                    let v = self.reg(z, x);
                    self.set_reg(y, x, v);
                }
            }
            // ----- 0x80-0xBF: ALU A,r -----
            0x80..=0xBF => {
                let v = if z == 6 {
                    let a = self.mem_addr(bus, x);
                    if pre {
                        t += 8;
                    }
                    bus.read(a)
                } else {
                    self.reg(z, x)
                };
                self.alu(y, v);
            }
            // ----- 0xC0-0xFF -----
            0xC0 | 0xC8 | 0xD0 | 0xD8 | 0xE0 | 0xE8 | 0xF0 | 0xF8 => {
                if self.cond(y) {
                    self.pc = self.pop(bus);
                    self.wz = self.pc;
                    t += 6;
                }
            }
            0xC1 | 0xD1 | 0xE1 | 0xF1 => {
                let v = self.pop(bus);
                self.set_rp2(y >> 1, x, v);
            }
            0xC5 | 0xD5 | 0xE5 | 0xF5 => {
                let v = self.rp2(y >> 1, x);
                self.push(bus, v);
            }
            0xC2 | 0xCA | 0xD2 | 0xDA | 0xE2 | 0xEA | 0xF2 | 0xFA => {
                let a = self.fetch16(bus);
                self.wz = a;
                if self.cond(y) {
                    self.pc = a;
                }
            }
            0xC3 => {
                let a = self.fetch16(bus);
                self.wz = a;
                self.pc = a;
            }
            0xC4 | 0xCC | 0xD4 | 0xDC | 0xE4 | 0xEC | 0xF4 | 0xFC => {
                let a = self.fetch16(bus);
                self.wz = a;
                if self.cond(y) {
                    let pc = self.pc;
                    self.push(bus, pc);
                    self.pc = a;
                    t += 7;
                }
            }
            0xCD => {
                let a = self.fetch16(bus);
                self.wz = a;
                let pc = self.pc;
                self.push(bus, pc);
                self.pc = a;
            }
            0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => {
                let v = self.fetch(bus);
                self.alu(y, v);
            }
            0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
                let pc = self.pc;
                self.push(bus, pc);
                self.pc = (y as u16) * 8;
                self.wz = self.pc;
            }
            0xC9 => {
                self.pc = self.pop(bus);
                self.wz = self.pc;
            }
            0xD3 => {
                let n = self.fetch(bus);
                let port = ((self.a as u16) << 8) | n as u16;
                bus.output(port, self.a);
                self.wz = ((self.a as u16) << 8) | (n.wrapping_add(1) as u16);
            }
            0xDB => {
                let n = self.fetch(bus);
                let port = ((self.a as u16) << 8) | n as u16;
                self.a = bus.input(port);
                self.wz = port.wrapping_add(1);
            }
            0xD9 => {
                std::mem::swap(&mut self.b, &mut self.b_);
                std::mem::swap(&mut self.c, &mut self.c_);
                std::mem::swap(&mut self.d, &mut self.d_);
                std::mem::swap(&mut self.e, &mut self.e_);
                std::mem::swap(&mut self.h, &mut self.h_);
                std::mem::swap(&mut self.l, &mut self.l_);
            }
            0xE3 => {
                let v = Self::read16(bus, self.sp);
                let r = self.idx(x);
                Self::write16(bus, self.sp, r);
                self.set_idx(x, v);
                self.wz = v;
            }
            0xE9 => {
                self.pc = self.idx(x);
            }
            0xEB => {
                // EX DE,HL is not affected by the prefix
                let (d, e) = (self.d, self.e);
                self.d = self.h;
                self.e = self.l;
                self.h = d;
                self.l = e;
            }
            0xF3 => {
                self.iff1 = false;
                self.iff2 = false;
            }
            0xFB => {
                self.iff1 = true;
                self.iff2 = true;
                self.ei_wait = true;
            }
            0xF9 => {
                self.sp = self.idx(x);
            }
            _ => {}
        }
        t
    }

    /// CB prefix (no index register).
    fn exec_cb<B: Bus>(&mut self, bus: &mut B, _x: Idx) -> u32 {
        self.inc_r();
        let op = self.fetch(bus);
        let y = (op >> 3) & 7;
        let z = op & 7;
        if z == 6 {
            let a = self.hl();
            let v = bus.read(a);
            match op >> 6 {
                0 => {
                    let r = self.rot(y, v);
                    bus.write(a, r);
                    15
                }
                1 => {
                    let xy = (self.wz >> 8) as u8;
                    self.bit(y, v, xy);
                    12
                }
                2 => {
                    bus.write(a, v & !(1 << y));
                    15
                }
                _ => {
                    bus.write(a, v | (1 << y));
                    15
                }
            }
        } else {
            let v = self.reg(z, Idx::Hl);
            match op >> 6 {
                0 => {
                    let r = self.rot(y, v);
                    self.set_reg(z, Idx::Hl, r);
                }
                1 => self.bit(y, v, v),
                2 => self.set_reg(z, Idx::Hl, v & !(1 << y)),
                _ => self.set_reg(z, Idx::Hl, v | (1 << y)),
            }
            8
        }
    }

    /// DD CB d op / FD CB d op: always works on (IX+d); the result is also copied to a
    /// register when z != 6 (undocumented).
    fn exec_ddcb<B: Bus>(&mut self, bus: &mut B, x: Idx) -> u32 {
        let d = self.fetch(bus) as i8;
        let op = self.fetch(bus);
        let a = self.idx(x).wrapping_add(d as u16);
        self.wz = a;
        let y = (op >> 3) & 7;
        let z = op & 7;
        let v = bus.read(a);
        let r = match op >> 6 {
            0 => self.rot(y, v),
            1 => {
                self.bit(y, v, (a >> 8) as u8);
                return 20;
            }
            2 => v & !(1 << y),
            _ => v | (1 << y),
        };
        bus.write(a, r);
        if z != 6 {
            self.set_reg(z, Idx::Hl, r);
        }
        23
    }

    /// ED prefix.
    fn exec_ed<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.inc_r();
        let op = self.fetch(bus);
        let y = (op >> 3) & 7;
        match op {
            // IN r,(C)
            0x40 | 0x48 | 0x50 | 0x58 | 0x60 | 0x68 | 0x70 | 0x78 => {
                let port = self.bc();
                let v = bus.input(port);
                self.f = (self.f & FC) | szp(v);
                if y != 6 {
                    self.set_reg(y, Idx::Hl, v);
                }
                self.wz = port.wrapping_add(1);
                12
            }
            // OUT (C),r ; OUT (C),0
            0x41 | 0x49 | 0x51 | 0x59 | 0x61 | 0x69 | 0x71 | 0x79 => {
                let v = if y == 6 { 0 } else { self.reg(y, Idx::Hl) };
                let port = self.bc();
                bus.output(port, v);
                self.wz = port.wrapping_add(1);
                12
            }
            0x42 | 0x52 | 0x62 | 0x72 => {
                let v = self.rp(y >> 1, Idx::Hl);
                self.sbc16(v);
                15
            }
            0x4A | 0x5A | 0x6A | 0x7A => {
                let v = self.rp(y >> 1, Idx::Hl);
                self.adc16(v);
                15
            }
            0x43 | 0x53 | 0x63 | 0x73 => {
                let a = self.fetch16(bus);
                let v = self.rp(y >> 1, Idx::Hl);
                Self::write16(bus, a, v);
                self.wz = a.wrapping_add(1);
                20
            }
            0x4B | 0x5B | 0x6B | 0x7B => {
                let a = self.fetch16(bus);
                let v = Self::read16(bus, a);
                self.set_rp(y >> 1, Idx::Hl, v);
                self.wz = a.wrapping_add(1);
                20
            }
            0x44 | 0x4C | 0x54 | 0x5C | 0x64 | 0x6C | 0x74 | 0x7C => {
                let v = self.a;
                self.a = 0;
                self.sub8(v, false, true);
                8
            }
            // RETN / RETI
            0x45 | 0x4D | 0x55 | 0x5D | 0x65 | 0x6D | 0x75 | 0x7D => {
                self.iff1 = self.iff2;
                self.pc = self.pop(bus);
                self.wz = self.pc;
                14
            }
            0x46 | 0x4E | 0x66 | 0x6E => {
                self.im = 0;
                8
            }
            0x56 | 0x76 => {
                self.im = 1;
                8
            }
            0x5E | 0x7E => {
                self.im = 2;
                8
            }
            0x47 => {
                self.i = self.a;
                9
            }
            0x4F => {
                self.r = self.a;
                9
            }
            0x57 | 0x5F => {
                let v = if op == 0x57 { self.i } else { self.r };
                self.a = v;
                self.f = (self.f & FC) | sz(v) | if self.iff2 { FP } else { 0 };
                9
            }
            0x67 => {
                // RRD
                let a = self.hl();
                let m = bus.read(a);
                bus.write(a, (self.a << 4) | (m >> 4));
                self.a = (self.a & 0xF0) | (m & 0x0F);
                self.f = (self.f & FC) | szp(self.a);
                self.wz = a.wrapping_add(1);
                18
            }
            0x6F => {
                // RLD
                let a = self.hl();
                let m = bus.read(a);
                bus.write(a, (m << 4) | (self.a & 0x0F));
                self.a = (self.a & 0xF0) | (m >> 4);
                self.f = (self.f & FC) | szp(self.a);
                self.wz = a.wrapping_add(1);
                18
            }
            0xA0 | 0xA8 | 0xB0 | 0xB8 => self.ld_block(bus, op),
            0xA1 | 0xA9 | 0xB1 | 0xB9 => self.cp_block(bus, op),
            0xA2 | 0xAA | 0xB2 | 0xBA => self.in_block(bus, op),
            0xA3 | 0xAB | 0xB3 | 0xBB => self.out_block(bus, op),
            _ => 8,
        }
    }

    fn ld_block<B: Bus>(&mut self, bus: &mut B, op: u8) -> u32 {
        let dec = op & 0x08 != 0;
        let rep = op & 0x10 != 0;
        let v = bus.read(self.hl());
        bus.write(self.de(), v);
        let step = if dec { 0xFFFFu16 } else { 1 };
        self.set_hl(self.hl().wrapping_add(step));
        self.set_de(self.de().wrapping_add(step));
        self.set_bc(self.bc().wrapping_sub(1));
        let n = v.wrapping_add(self.a);
        let mut f = self.f & (FS | FZ | FC);
        if n & 0x02 != 0 {
            f |= FY;
        }
        if n & 0x08 != 0 {
            f |= FX;
        }
        if self.bc() != 0 {
            f |= FP;
        }
        self.f = f;
        if rep && self.bc() != 0 {
            self.pc = self.pc.wrapping_sub(2);
            self.wz = self.pc.wrapping_add(1);
            return 21;
        }
        16
    }

    fn cp_block<B: Bus>(&mut self, bus: &mut B, op: u8) -> u32 {
        let dec = op & 0x08 != 0;
        let rep = op & 0x10 != 0;
        let v = bus.read(self.hl());
        let r = self.a.wrapping_sub(v);
        let step = if dec { 0xFFFFu16 } else { 1 };
        self.set_hl(self.hl().wrapping_add(step));
        self.set_bc(self.bc().wrapping_sub(1));
        self.wz = self.wz.wrapping_add(step);
        let h = (self.a ^ v ^ r) & 0x10 != 0;
        let mut f = (self.f & FC) | FN | (r & FS);
        if r == 0 {
            f |= FZ;
        }
        if h {
            f |= FH;
        }
        let n = r.wrapping_sub(h as u8);
        if n & 0x02 != 0 {
            f |= FY;
        }
        if n & 0x08 != 0 {
            f |= FX;
        }
        if self.bc() != 0 {
            f |= FP;
        }
        self.f = f;
        if rep && self.bc() != 0 && r != 0 {
            self.pc = self.pc.wrapping_sub(2);
            self.wz = self.pc.wrapping_add(1);
            return 21;
        }
        16
    }

    fn in_block<B: Bus>(&mut self, bus: &mut B, op: u8) -> u32 {
        let dec = op & 0x08 != 0;
        let rep = op & 0x10 != 0;
        let port = self.bc();
        let v = bus.input(port);
        bus.write(self.hl(), v);
        self.wz = if dec { port.wrapping_sub(1) } else { port.wrapping_add(1) };
        self.b = self.b.wrapping_sub(1);
        let step = if dec { 0xFFFFu16 } else { 1 };
        self.set_hl(self.hl().wrapping_add(step));
        let k = v as u16 + (if dec { self.c.wrapping_sub(1) } else { self.c.wrapping_add(1) }) as u16;
        self.block_io_flags(v, k);
        if rep && self.b != 0 {
            self.pc = self.pc.wrapping_sub(2);
            return 21;
        }
        16
    }

    fn out_block<B: Bus>(&mut self, bus: &mut B, op: u8) -> u32 {
        let dec = op & 0x08 != 0;
        let rep = op & 0x10 != 0;
        let v = bus.read(self.hl());
        self.b = self.b.wrapping_sub(1);
        let port = self.bc();
        bus.output(port, v);
        self.wz = if dec { port.wrapping_sub(1) } else { port.wrapping_add(1) };
        let step = if dec { 0xFFFFu16 } else { 1 };
        self.set_hl(self.hl().wrapping_add(step));
        let k = v as u16 + self.l as u16;
        self.block_io_flags(v, k);
        if rep && self.b != 0 {
            self.pc = self.pc.wrapping_sub(2);
            return 21;
        }
        16
    }

    fn block_io_flags(&mut self, v: u8, k: u16) {
        let mut f = sz(self.b);
        if v & 0x80 != 0 {
            f |= FN;
        }
        if k > 0xFF {
            f |= FH | FC;
        }
        if parity(((k & 7) as u8) ^ self.b) {
            f |= FP;
        }
        self.f = f;
    }
}
