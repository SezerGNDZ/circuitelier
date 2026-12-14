//! Retro computer chips: a Z80, a TMS9918A video chip, an SN76489 sound chip, memories and
//! 74HC glue logic, wired pin by pin like the real thing.

pub mod chips;
pub mod console;
pub mod disasm;
pub mod gamepad;
pub mod internals;
pub mod psg;
pub mod vdp;
pub mod z80;

use std::io::Write;

/// `circuitelier --zex <program.com> <output.txt>`: runs a CP/M test program (ZEXDOC / ZEXALL)
/// on the Z80 core and writes what it prints. Used to verify the CPU.
pub fn zex_main(com: &str, out: &str) {
    struct Cpm {
        mem: Vec<u8>,
    }
    impl z80::Bus for Cpm {
        fn read(&mut self, a: u16) -> u8 {
            self.mem[a as usize]
        }
        fn write(&mut self, a: u16, v: u8) {
            self.mem[a as usize] = v;
        }
        fn input(&mut self, _p: u16) -> u8 {
            0xFF
        }
        fn output(&mut self, _p: u16, _v: u8) {}
    }
    let Ok(prog) = std::fs::read(com) else { return };
    let Ok(mut f) = std::fs::File::create(out) else { return };
    let mut bus = Cpm { mem: vec![0; 0x10000] };
    bus.mem[0x100..0x100 + prog.len()].copy_from_slice(&prog);
    // BDOS entry at 5: RET; the word at 6 is the top of the program's memory
    bus.mem[5] = 0xC9;
    bus.mem[6] = 0x00;
    bus.mem[7] = 0xFE;
    let mut cpu = z80::Z80::new();
    cpu.pc = 0x100;
    cpu.sp = 0xFE00;
    let t0 = std::time::Instant::now();
    loop {
        if cpu.pc == 5 {
            match cpu.c {
                2 => {
                    let _ = f.write_all(&[cpu.e]);
                }
                9 => {
                    let mut a = cpu.de();
                    while bus.mem[a as usize] != b'$' {
                        let _ = f.write_all(&[bus.mem[a as usize]]);
                        a = a.wrapping_add(1);
                    }
                }
                _ => {}
            }
            let _ = f.flush();
        }
        if cpu.pc == 0 {
            break;
        }
        cpu.step(&mut bus);
    }
    let _ = writeln!(f, "\n[done: {} T-states, {:.1} s]", cpu.cycles, t0.elapsed().as_secs_f64());
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 (for ROM images stored in the project file).
pub fn b64_encode(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len() * 4 / 3 + 4);
    for ch in data.chunks(3) {
        let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= ch.len() {
                s.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

pub fn b64_decode(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6 | v as u32) & 0xFF_FFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// A PNG file (RGBA, uncompressed deflate blocks) of a picture, scaled up by `scale`.
pub fn png(w: usize, h: usize, rgba: &[u8], scale: usize) -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
    }
    let (sw, sh) = (w * scale, h * scale);
    let mut raw = Vec::with_capacity((sw * 4 + 1) * sh);
    for y in 0..sh {
        raw.push(0);
        for x in 0..sw {
            let i = ((y / scale) * w + x / scale) * 4;
            raw.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (k, b) in blocks.iter().enumerate() {
        z.push((k + 1 == blocks.len()) as u8);
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut bb) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        bb = (bb + a) % 65521;
    }
    z.extend_from_slice(&(bb << 16 | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(sw as u32).to_be_bytes());
    ihdr.extend_from_slice(&(sh as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}
