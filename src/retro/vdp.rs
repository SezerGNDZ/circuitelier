//! TI TMS9918A Video Display Processor: 16 KB of video RAM, 256x192 pixels, 15 colours,
//! Graphics I / II, Multicolor and Text modes, 32 sprites (4 per line, collision and 5th
//! sprite flags) and the vertical-blank interrupt. Rendered line by line.

/// Visible picture with an 8-pixel border on every side.
pub const W: usize = 256 + 16;
pub const H: usize = 192 + 16;
const BORDER: usize = 8;
/// Lines per frame (NTSC).
pub const LINES: u32 = 262;
/// Crystal clocks per line (342 pixels, 2 clocks each).
pub const XTAL_PER_LINE: f64 = 684.0;

/// The TMS9918A colours (RGB). Colour 0 is transparent.
pub const PALETTE: [[u8; 3]; 16] = [
    [0, 0, 0],
    [0, 0, 0],
    [33, 200, 66],
    [94, 220, 120],
    [84, 85, 237],
    [125, 118, 252],
    [212, 82, 77],
    [66, 235, 245],
    [252, 85, 84],
    [255, 121, 120],
    [212, 193, 84],
    [230, 206, 128],
    [33, 176, 59],
    [201, 91, 186],
    [204, 204, 204],
    [255, 255, 255],
];

#[derive(Clone)]
pub struct Vdp {
    pub vram: Vec<u8>,
    pub regs: [u8; 8],
    pub status: u8,
    addr: u16,
    /// First byte of a two-byte control write.
    latch: Option<u8>,
    read_buf: u8,
    /// Line being drawn (0-261).
    pub line: u32,
    /// Palette index of every pixel of the current frame.
    pub frame: Vec<u8>,
    /// Finished frames.
    pub frames: u64,
    /// The VRAM chips are wired correctly; otherwise reads return noise.
    pub vram_ok: bool,
    noise: u32,
}

impl Default for Vdp {
    fn default() -> Self {
        Vdp {
            vram: vec![0; 0x4000],
            regs: [0; 8],
            status: 0,
            addr: 0,
            latch: None,
            read_buf: 0,
            line: 0,
            frame: vec![0; W * H],
            frames: 0,
            vram_ok: true,
            noise: 0x1234_5678,
        }
    }
}

impl Vdp {
    /// The /RESET pin: registers cleared (the screen goes blank).
    pub fn reset(&mut self) {
        self.regs = [0; 8];
        self.status = 0;
        self.latch = None;
        self.addr = 0;
    }

    /// The /INT pin is pulled low.
    pub fn int_active(&self) -> bool {
        self.status & 0x80 != 0 && self.regs[1] & 0x20 != 0
    }

    fn vread(&mut self, a: u16) -> u8 {
        if self.vram_ok {
            self.vram[(a & 0x3FFF) as usize]
        } else {
            self.noise ^= self.noise << 13;
            self.noise ^= self.noise >> 17;
            self.noise ^= self.noise << 5;
            self.noise as u8
        }
    }

    /// CPU write. mode = the MODE pin (0: VRAM data, 1: control register).
    pub fn write(&mut self, mode: bool, v: u8) {
        if !mode {
            self.latch = None;
            if self.vram_ok {
                self.vram[self.addr as usize] = v;
            }
            self.read_buf = v;
            self.addr = (self.addr + 1) & 0x3FFF;
            return;
        }
        match self.latch.take() {
            None => {
                self.latch = Some(v);
                self.addr = (self.addr & 0x3F00) | v as u16;
            }
            Some(lo) => {
                if v & 0x80 != 0 {
                    self.regs[(v & 7) as usize] = lo;
                } else {
                    self.addr = (((v & 0x3F) as u16) << 8) | lo as u16;
                    if v & 0x40 == 0 {
                        // read setup: the first byte is fetched into the read buffer
                        self.read_buf = self.vread(self.addr);
                        self.addr = (self.addr + 1) & 0x3FFF;
                    }
                }
            }
        }
    }

    /// CPU read. mode 0: VRAM data, 1: status register (clears the flags).
    pub fn read(&mut self, mode: bool) -> u8 {
        self.latch = None;
        if !mode {
            let r = self.read_buf;
            self.read_buf = self.vread(self.addr);
            self.addr = (self.addr + 1) & 0x3FFF;
            r
        } else {
            let r = self.status;
            self.status &= 0x1F;
            r
        }
    }

    /// Draws the next line. Returns true when a frame has just been completed.
    pub fn run_line(&mut self) -> bool {
        let line = self.line as usize;
        // picture lines 0-191 plus the top and bottom border
        if line < 192 {
            self.draw_line(line);
        }
        let bd = self.regs[7] & 0x0F;
        if line >= 192 && line < 192 + BORDER {
            let y = BORDER + line;
            self.frame[y * W..(y + 1) * W].iter_mut().for_each(|p| *p = bd);
        }
        if line >= LINES as usize - BORDER {
            let y = line - (LINES as usize - BORDER);
            self.frame[y * W..(y + 1) * W].iter_mut().for_each(|p| *p = bd);
        }
        if line == 192 {
            self.status |= 0x80;
        }
        self.line += 1;
        if self.line >= LINES {
            self.line = 0;
            self.frames += 1;
            return true;
        }
        false
    }

    fn draw_line(&mut self, y: usize) {
        let r = self.regs;
        let bd = r[7] & 0x0F;
        let mut px = [bd; 256];
        let m1 = r[1] & 0x10 != 0; // text
        let m2 = r[1] & 0x08 != 0; // multicolor
        let m3 = r[0] & 0x02 != 0; // graphics II
        let blank = r[1] & 0x40 == 0;
        let row = y / 8;
        let fine = y % 8;
        let nt = ((r[2] & 0x0F) as u16) << 10;
        let col = |c: u8| if c == 0 { bd } else { c };
        if !blank {
            if m1 {
                // Text: 40 columns of 6 pixels, 8-pixel border on both sides
                let pg = ((r[4] & 7) as u16) << 11;
                let fg = col(r[7] >> 4);
                for cx in 0..40 {
                    let name = self.vread(nt + (row * 40 + cx) as u16);
                    let pat = self.vread(pg + name as u16 * 8 + fine as u16);
                    for b in 0..6 {
                        px[8 + cx * 6 + b] = if pat & (0x80 >> b) != 0 { fg } else { bd };
                    }
                }
            } else if m2 {
                // Multicolor: 4x4-pixel blocks
                let pg = ((r[4] & 7) as u16) << 11;
                for cx in 0..32 {
                    let name = self.vread(nt + (row * 32 + cx) as u16);
                    let c = self.vread(pg + name as u16 * 8 + ((row & 3) * 2 + fine / 4) as u16);
                    for b in 0..8 {
                        px[cx * 8 + b] = col(if b < 4 { c >> 4 } else { c & 0x0F });
                    }
                }
            } else {
                for cx in 0..32 {
                    let name = self.vread(nt + (row * 32 + cx) as u16) as u16;
                    let (pat, c) = if m3 {
                        // Graphics II: three 256-pattern banks, the R3/R4 bits mask the tables
                        let tile = name + (row as u16 / 8) * 256;
                        let pa = (((r[4] & 4) as u16) << 11) | (((tile << 3) | fine as u16) & ((((r[4] & 3) as u16) << 11) | 0x7FF));
                        let ca = (((r[3] & 0x80) as u16) << 6) | (((tile << 3) | fine as u16) & ((((r[3] & 0x7F) as u16) << 6) | 0x3F));
                        (self.vread(pa), self.vread(ca))
                    } else {
                        // Graphics I: one colour byte per 8 patterns
                        let pg = ((r[4] & 7) as u16) << 11;
                        let ct = (r[3] as u16) << 6;
                        (self.vread(pg + name * 8 + fine as u16), self.vread(ct + name / 8))
                    };
                    let (fg, bg) = (col(c >> 4), col(c & 0x0F));
                    for b in 0..8 {
                        px[cx * 8 + b] = if pat & (0x80 >> b) != 0 { fg } else { bg };
                    }
                }
            }
            if !m1 {
                self.draw_sprites(y, &mut px);
            }
        }
        let fy = BORDER + y;
        let rowbuf = &mut self.frame[fy * W..(fy + 1) * W];
        rowbuf[..BORDER].iter_mut().for_each(|p| *p = bd);
        rowbuf[W - BORDER..].iter_mut().for_each(|p| *p = bd);
        rowbuf[BORDER..BORDER + 256].copy_from_slice(&px);
    }

    fn draw_sprites(&mut self, y: usize, px: &mut [u8; 256]) {
        let r = self.regs;
        let sat = ((r[5] & 0x7F) as u16) << 7;
        let spg = ((r[6] & 7) as u16) << 11;
        let big = r[1] & 0x02 != 0;
        let mag = r[1] & 0x01 != 0;
        let size: i32 = (if big { 16 } else { 8 }) * if mag { 2 } else { 1 };
        let mut shown = 0;
        let mut drawn = [false; 256];
        let mut last = 31u8;
        for s in 0..32u16 {
            let sy = self.vread(sat + s * 4);
            if sy == 0xD0 {
                last = s as u8;
                break;
            }
            // the sprite starts on line Y+1; values above 0xE0 are just above the top edge
            let top = if sy > 0xE0 { sy as i32 - 256 } else { sy as i32 } + 1;
            let dy = y as i32 - top;
            if dy < 0 || dy >= size {
                continue;
            }
            if shown == 4 {
                // a 5th sprite on this line: it is not drawn, its number goes to the status
                if self.status & 0x40 == 0 {
                    self.status = (self.status & 0xE0) | 0x40 | s as u8;
                }
                break;
            }
            shown += 1;
            let sx = self.vread(sat + s * 4 + 1) as i32;
            let mut name = self.vread(sat + s * 4 + 2) as u16;
            let attr = self.vread(sat + s * 4 + 3);
            let x0 = if attr & 0x80 != 0 { sx - 32 } else { sx };
            let color = attr & 0x0F;
            if big {
                name &= 0xFC;
            }
            let py = if mag { dy / 2 } else { dy } as u16;
            for i in 0..size {
                let x = x0 + i;
                if !(0..256).contains(&x) {
                    continue;
                }
                let pxi = if mag { i / 2 } else { i } as u16;
                // 16x16 sprites: four 8x8 quarters, columns left then right
                let (pat_n, bitx) = if big { (name + (pxi / 8) * 2 + py / 8, pxi % 8) } else { (name, pxi) };
                let row = self.vread(spg + pat_n * 8 + py % 8);
                if row & (0x80 >> bitx) == 0 {
                    continue;
                }
                let x = x as usize;
                if drawn[x] {
                    self.status |= 0x20; // collision
                } else {
                    drawn[x] = true;
                    if color != 0 {
                        px[x] = color;
                    }
                }
            }
        }
        if self.status & 0x40 == 0 {
            self.status = (self.status & 0xE0) | (last & 0x1F);
        }
    }

    /// The frame as RGBA bytes.
    pub fn rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(W * H * 4);
        for &c in &self.frame {
            let p = PALETTE[(c & 15) as usize];
            out.extend_from_slice(&[p[0], p[1], p[2], 255]);
        }
        out
    }
}
