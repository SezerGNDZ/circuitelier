//! Screen chips: the HD44780 character LCD controller (parallel or with a PCF8574 I2C backpack)
//! and the SSD1306 128x64 OLED. Decodes the real chips' command sets, so the result is the same
//! whichever Arduino library is used.

use crate::avr::I2c;
use crate::font::FONT;

/// HD44780: 2 lines x 40 characters of memory (16 visible), 8 custom characters.
#[derive(Clone)]
pub struct Hd44780 {
    pub ddram: [u8; 80],
    pub cgram: [u8; 64],
    /// DDRAM address (line 1: 0x00-0x27, line 2: 0x40-0x67)
    pub addr: u8,
    cg: bool,
    cg_addr: u8,
    inc: bool,
    shift_display: bool,
    pub display_on: bool,
    pub cursor_on: bool,
    pub blink_on: bool,
    eight_bit: bool,
    pending: Option<u8>,
    /// Display shift (scrollDisplayLeft = +1)
    pub offset: i32,
    /// Number of commands + data received (to see whether it's working)
    pub writes: u64,
    /// Two-line mode (N). One line at power-up: with high contrast the top line shows blocks.
    pub two_line: bool,
    /// Chip busy: commands arriving before this clock cycle are ignored.
    busy_until: u64,
    last_t: u64,
    /// When power arrived (clock cycle); the chip resets itself during the first 15 ms.
    pub born: Option<u64>,
    /// Number of writes lost because they arrived while busy.
    pub lost: u64,
}

/// Timings at 16 MHz (clock cycles).
const T_CMD: u64 = 37 * 16; // 37 µs
const T_CLEAR: u64 = 1520 * 16; // 1.52 ms
const T_BOOT: u64 = 15_000 * 16; // 15 ms

impl Default for Hd44780 {
    fn default() -> Self {
        // at power-up: 8-bit mode, display off, memory filled with spaces
        Hd44780 {
            ddram: [0x20; 80],
            cgram: [0; 64],
            addr: 0,
            cg: false,
            cg_addr: 0,
            inc: true,
            shift_display: false,
            display_on: false,
            cursor_on: false,
            blink_on: false,
            eight_bit: true,
            pending: None,
            offset: 0,
            writes: 0,
            two_line: false,
            busy_until: 0,
            last_t: 0,
            born: None,
            lost: 0,
        }
    }
}

fn ddram_index(addr: u8) -> usize {
    if addr >= 0x40 { 40 + ((addr - 0x40) as usize).min(39) } else { (addr as usize).min(39) }
}

impl Hd44780 {
    /// Falling edge of E: RS and the data lines (D7..D0) are read.
    /// `t`: clock cycle (parallel connection); a write arriving while the chip is busy is lost.
    pub fn strobe(&mut self, rs: bool, d: u8, t: Option<u64>) {
        if let Some(t) = t {
            if t < self.last_t {
                // the Arduino restarted; the LCD's power wasn't cut
                self.busy_until = 0;
                self.born = Some(0);
            }
            self.last_t = t;
            if self.born.is_some_and(|b| t < b + T_BOOT) || t < self.busy_until {
                self.lost += 1;
                return;
            }
        }
        let b = if self.eight_bit {
            Some(d)
        } else {
            let n = d >> 4;
            match self.pending.take() {
                Some(hi) => Some((hi << 4) | n),
                None => {
                    self.pending = Some(n);
                    None
                }
            }
        };
        if let Some(b) = b {
            self.exec(rs, b);
            if let Some(t) = t {
                self.busy_until = t + if !rs && b < 4 && b > 0 { T_CLEAR } else { T_CMD };
            }
        }
    }

    fn step_addr(&mut self) {
        self.addr = if self.inc {
            match self.addr {
                0x27 => 0x40,
                0x67.. => 0x00,
                a => a + 1,
            }
        } else {
            match self.addr {
                0x00 => 0x67,
                0x40 => 0x27,
                a => a - 1,
            }
        };
    }

    fn exec(&mut self, rs: bool, b: u8) {
        self.writes += 1;
        if rs {
            if self.cg {
                self.cgram[(self.cg_addr & 63) as usize] = b & 0x1F;
                self.cg_addr = (self.cg_addr + 1) & 63;
            } else {
                self.ddram[ddram_index(self.addr)] = b;
                self.step_addr();
                if self.shift_display {
                    self.offset += if self.inc { 1 } else { -1 };
                }
            }
            return;
        }
        if b & 0x80 != 0 {
            self.cg = false;
            self.addr = b & 0x7F;
        } else if b & 0x40 != 0 {
            self.cg = true;
            self.cg_addr = b & 0x3F;
        } else if b & 0x20 != 0 {
            let eight = b & 0x10 != 0;
            if eight != self.eight_bit {
                self.pending = None;
            }
            self.eight_bit = eight;
            self.two_line = b & 0x08 != 0;
        } else if b & 0x10 != 0 {
            let right = b & 0x04 != 0;
            if b & 0x08 != 0 {
                self.offset += if right { -1 } else { 1 };
            } else {
                let keep = self.inc;
                self.inc = right;
                self.step_addr();
                self.inc = keep;
            }
        } else if b & 0x08 != 0 {
            self.display_on = b & 0x04 != 0;
            self.cursor_on = b & 0x02 != 0;
            self.blink_on = b & 0x01 != 0;
        } else if b & 0x04 != 0 {
            self.inc = b & 0x02 != 0;
            self.shift_display = b & 0x01 != 0;
        } else if b & 0x02 != 0 {
            self.addr = 0;
            self.offset = 0;
            self.cg = false;
        } else if b & 0x01 != 0 {
            self.ddram = [0x20; 80];
            self.addr = 0;
            self.offset = 0;
            self.inc = true;
            self.cg = false;
        }
    }

    /// Visible character code (row 0-1, column 0-15).
    pub fn char_at(&self, row: usize, col: usize) -> u8 {
        let c = (col as i32 + self.offset).rem_euclid(40) as usize;
        self.ddram[row.min(1) * 40 + c]
    }

    /// The 8-row dot pattern of a character (bit 4 = left).
    pub fn glyph(&self, code: u8) -> [u8; 8] {
        let mut g = [0u8; 8];
        if code < 16 {
            let k = (code & 7) as usize * 8;
            g.copy_from_slice(&self.cgram[k..k + 8]);
        } else {
            g[..7].copy_from_slice(&FONT[code as usize]);
        }
        g
    }

    /// The cell where the cursor shows.
    pub fn cursor_cell(&self) -> Option<(usize, usize)> {
        if self.cg {
            return None;
        }
        let i = ddram_index(self.addr);
        let (row, c) = (i / 40, i % 40);
        let col = (c as i32 - self.offset).rem_euclid(40) as usize;
        (col < 16).then_some((row, col))
    }

    /// The text on screen (custom characters as '?').
    pub fn lines(&self) -> [String; 2] {
        let line = |r: usize| -> String {
            (0..16)
                .map(|c| rom_char(self.char_at(r, c)))
                .collect()
        };
        [line(0), line(1)]
    }
}

/// Unicode equivalent of a code in the LCD character ROM (A00) (for MCP reads).
pub fn rom_char(c: u8) -> char {
    const HI: &str = "αäβεμσρg√¹jˣ¢£ñöpqθ∞ΩüΣπx";
    match c {
        0x00..=0x0F => '?', // custom character (CGRAM)
        0x5C => '¥',
        0x7E => '→',
        0x7F => '←',
        0x20..=0x7D => c as char,
        0xA1..=0xDE => char::from_u32(0xFF61 + (c - 0xA1) as u32).unwrap_or('?'),
        0xDF => '°',
        0xE0..=0xF8 => HI.chars().nth((c - 0xE0) as usize).unwrap_or('?'),
        0xF9 => 'y',
        0xFA => '千',
        0xFB => '万',
        0xFC => '円',
        0xFD => '÷',
        0xFF => '█',
        _ => ' ',
    }
}

/// SSD1306 128x64 OLED controller.
#[derive(Clone)]
pub struct Ssd1306 {
    /// 8 pages x 128 columns; each byte is 8 vertical pixels (bit 0 on top)
    pub fb: [u8; 1024],
    pub on: bool,
    pub invert: bool,
    pub contrast: u8,
    seg_remap: bool,
    com_rev: bool,
    mode: u8,
    col: u8,
    page: u8,
    c0: u8,
    c1: u8,
    p0: u8,
    p1: u8,
    args: Vec<u8>,
    need: usize,
    in_tx: bool,
    expect_ctrl: bool,
    data_mode: bool,
    co: bool,
    /// Increases every time the image changes.
    pub rev: u64,
}

impl Default for Ssd1306 {
    fn default() -> Self {
        Ssd1306 {
            fb: [0; 1024],
            on: false,
            invert: false,
            contrast: 0x7F,
            seg_remap: false,
            com_rev: false,
            mode: 2,
            col: 0,
            page: 0,
            c0: 0,
            c1: 127,
            p0: 0,
            p1: 7,
            args: Vec::new(),
            need: 0,
            in_tx: false,
            expect_ctrl: false,
            data_mode: false,
            co: false,
            rev: 0,
        }
    }
}

impl Ssd1306 {
    pub fn i2c(&mut self, ev: I2c, my_addr: u8) {
        match ev {
            I2c::Start | I2c::Stop => self.in_tx = false,
            I2c::Addr(a, read, _) => {
                self.in_tx = a == my_addr && !read;
                self.expect_ctrl = true;
            }
            I2c::Byte(b) if self.in_tx => {
                if self.expect_ctrl {
                    self.co = b & 0x80 != 0;
                    self.data_mode = b & 0x40 != 0;
                    self.expect_ctrl = false;
                } else {
                    if self.data_mode { self.data(b) } else { self.command(b) }
                    if self.co {
                        self.expect_ctrl = true;
                    }
                }
            }
            _ => {}
        }
    }

    fn data(&mut self, b: u8) {
        self.fb[(self.page as usize & 7) * 128 + (self.col as usize & 127)] = b;
        self.rev += 1;
        match self.mode {
            0 => {
                if self.col >= self.c1 {
                    self.col = self.c0;
                    self.page = if self.page >= self.p1 { self.p0 } else { self.page + 1 };
                } else {
                    self.col += 1;
                }
            }
            1 => {
                if self.page >= self.p1 {
                    self.page = self.p0;
                    self.col = if self.col >= self.c1 { self.c0 } else { self.col + 1 };
                } else {
                    self.page += 1;
                }
            }
            _ => self.col = (self.col + 1) & 127,
        }
    }

    fn command(&mut self, b: u8) {
        if self.need > 0 {
            self.args.push(b);
            self.need -= 1;
            if self.need == 0 {
                let a = std::mem::take(&mut self.args);
                match a[0] {
                    0x20 => self.mode = a[1] & 3,
                    0x21 => {
                        self.c0 = a[1] & 127;
                        self.c1 = a[2] & 127;
                        self.col = self.c0;
                    }
                    0x22 => {
                        self.p0 = a[1] & 7;
                        self.p1 = a[2] & 7;
                        self.page = self.p0;
                    }
                    0x81 => self.contrast = a[1],
                    _ => {}
                }
                self.rev += 1;
            }
            return;
        }
        let nargs = match b {
            0x20 | 0x81 | 0x8D | 0xD5 | 0xA8 | 0xD3 | 0xDA | 0xD9 | 0xDB | 0xD6 => 1,
            0x21 | 0x22 | 0xA3 => 2,
            0x29 | 0x2A => 5,
            0x26 | 0x27 => 6,
            _ => 0,
        };
        if nargs > 0 {
            self.args = vec![b];
            self.need = nargs;
            return;
        }
        match b {
            0xAE => self.on = false,
            0xAF => self.on = true,
            0xA6 => self.invert = false,
            0xA7 => self.invert = true,
            0xA0 => self.seg_remap = false,
            0xA1 => self.seg_remap = true,
            0xC0 => self.com_rev = false,
            0xC8 => self.com_rev = true,
            0xB0..=0xB7 => self.page = b & 7,
            0x00..=0x0F => self.col = (self.col & 0xF0) | (b & 0x0F),
            0x10..=0x1F => self.col = (self.col & 0x0F) | ((b & 0x07) << 4),
            _ => {}
        }
        self.rev += 1;
    }

    /// Is pixel (x, y) on screen lit (inversion included).
    pub fn pixel(&self, x: usize, y: usize) -> bool {
        let col = if self.seg_remap { x } else { 127 - x };
        let row = if self.com_rev { y } else { 63 - y };
        let on = self.fb[(row / 8) * 128 + col] >> (row % 8) & 1 != 0;
        on != self.invert
    }

    pub fn lit_count(&self) -> usize {
        if !self.on {
            return 0;
        }
        (0..64).map(|y| (0..128).filter(|&x| self.pixel(x, y)).count()).sum()
    }

    /// Rough ASCII image (each character is 2x4 pixels).
    pub fn ascii(&self) -> Vec<String> {
        (0..16)
            .map(|r| {
                (0..64)
                    .map(|c| {
                        let any = (0..4).any(|dy| (0..2).any(|dx| self.on && self.pixel(c * 2 + dx, r * 4 + dy)));
                        if any { '#' } else { '.' }
                    })
                    .collect()
            })
            .collect()
    }
}

/// A screen in the simulation.
#[derive(Clone)]
pub enum Screen {
    /// Character LCD: chip, last PCF8574 byte, last level of E, inside an I2C transaction
    Lcd { chip: Hd44780, pcf: u8, e_prev: bool, in_tx: bool },
    Oled(Ssd1306),
}

impl Screen {
    pub fn lcd() -> Screen {
        Screen::Lcd { chip: Hd44780::default(), pcf: 0, e_prev: false, in_tx: false }
    }

    /// PCF8574 backpack: P0 RS, P1 RW, P2 E, P3 backlight, P4-P7 = D4-D7.
    pub fn pcf_i2c(&mut self, ev: I2c, my_addr: u8) {
        if let Screen::Lcd { chip, pcf, e_prev, in_tx } = self {
            match ev {
                I2c::Start | I2c::Stop => *in_tx = false,
                I2c::Addr(a, read, _) => *in_tx = a == my_addr && !read,
                I2c::Byte(b) if *in_tx => {
                    let e = b & 0x04 != 0;
                    if *e_prev && !e && b & 0x02 == 0 {
                        chip.strobe(b & 1 != 0, b & 0xF0, None);
                    }
                    *e_prev = e;
                    *pcf = b;
                }
                _ => {}
            }
        }
    }

    /// Is the I2C LCD's backlight on (PCF8574 P3).
    pub fn pcf_backlight(&self) -> bool {
        matches!(self, Screen::Lcd { pcf, .. } if pcf & 0x08 != 0)
    }
}

/// Position of the contrast trimpot on the I2C LCD board (0-100 %, default 75).
pub fn lcd_trim(c: &crate::model::Component) -> f32 {
    c.data.trim().parse::<f32>().unwrap_or(75.0).clamp(0.0, 100.0)
}

/// LCD drive voltage (VDD - V0). Measured at the V0 pin when parallel; comes from the trimpot on the I2C board.
pub fn lcd_vlcd(c: &crate::model::Component, r: &crate::elec::EReading) -> f32 {
    match c.kind {
        crate::model::Kind::LcdPar => r.tv[1] - r.tv[2],
        _ => r.v * (0.55 + 0.45 * lcd_trim(c) / 100.0),
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// From the drive voltage: (text visibility, darkness of empty cells), 0..1.
/// ~4.3 V is good; below 3 V the text disappears, above 4.6 V empty cells darken too.
pub fn lcd_visibility(vlcd: f32) -> (f32, f32) {
    (smooth(2.9, 4.1, vlcd), smooth(4.5, 5.3, vlcd) * 0.55)
}

/// Contrast described in words (for MCP and the checker; the UI translates it with `t`).
pub fn lcd_contrast_word(vlcd: f32) -> &'static str {
    match vlcd {
        v if v < 2.9 => "invisible (V0 too high or not connected)",
        v if v < 3.7 => "faint",
        v if v < 4.6 => "good",
        _ => "too dark (empty cells look like blocks)",
    }
}
