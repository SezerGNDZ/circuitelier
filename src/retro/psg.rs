//! TI SN76489 sound chip: three square-wave tone channels and a noise channel, each with a
//! 4-bit attenuator (2 dB steps). Internally the input clock is divided by 16.

#[derive(Clone)]
pub struct Psg {
    /// Tone periods (10 bits) of channels 0-2.
    pub tone: [u16; 3],
    /// Attenuation of channels 0-3 (0 = loudest, 15 = off).
    pub vol: [u8; 4],
    /// Noise control: bits 0-1 rate, bit 2 white (1) / periodic (0).
    pub noise: u8,
    latch: u8,
    count: [u16; 4],
    out: [bool; 4],
    lfsr: u16,
    /// Fractional internal ticks left over from the last sample.
    frac: f64,
}

impl Default for Psg {
    fn default() -> Self {
        Psg { tone: [0; 3], vol: [15; 4], noise: 0, latch: 0, count: [1; 4], out: [false; 4], lfsr: 0x4000, frac: 0.0 }
    }
}

fn level(att: u8) -> f32 {
    if att >= 15 { 0.0 } else { 10f32.powf(-(att as f32) * 2.0 / 20.0) }
}

impl Psg {
    /// A byte written by the CPU (D7 of the byte = the chip's D0 pin, TI numbering).
    pub fn write(&mut self, v: u8) {
        if v & 0x80 != 0 {
            self.latch = (v >> 4) & 7;
            let d = v & 0x0F;
            match self.latch {
                0 | 2 | 4 => {
                    let ch = (self.latch / 2) as usize;
                    self.tone[ch] = (self.tone[ch] & 0x3F0) | d as u16;
                }
                6 => {
                    self.noise = d & 7;
                    self.lfsr = 0x4000;
                }
                n => self.vol[(n / 2) as usize] = d,
            }
        } else {
            match self.latch {
                0 | 2 | 4 => {
                    let ch = (self.latch / 2) as usize;
                    self.tone[ch] = (self.tone[ch] & 0x0F) | (((v & 0x3F) as u16) << 4);
                }
                6 => {
                    self.noise = v & 7;
                    self.lfsr = 0x4000;
                }
                n => self.vol[(n / 2) as usize] = v & 0x0F,
            }
        }
    }

    fn period(&self, ch: usize) -> u16 {
        if ch < 3 {
            let t = self.tone[ch];
            if t == 0 { 0x400 } else { t }
        } else {
            match self.noise & 3 {
                0 => 0x10,
                1 => 0x20,
                2 => 0x40,
                _ => self.period(2),
            }
        }
    }

    /// One internal tick (clock / 16).
    fn tick(&mut self) {
        for ch in 0..4 {
            self.count[ch] = self.count[ch].saturating_sub(1);
            if self.count[ch] == 0 {
                self.count[ch] = self.period(ch);
                if ch < 3 {
                    self.out[ch] = !self.out[ch];
                } else {
                    // the noise shift register moves on every second toggle
                    self.out[3] = !self.out[3];
                    if self.out[3] {
                        let fb = if self.noise & 4 != 0 { (self.lfsr ^ (self.lfsr >> 1)) & 1 } else { self.lfsr & 1 };
                        self.lfsr = (self.lfsr >> 1) | (fb << 14);
                    }
                }
            }
        }
    }

    /// Appends `n` samples at `rate` Hz for a chip clocked at `clock` Hz.
    pub fn render(&mut self, clock: f64, rate: f64, n: usize, out: &mut Vec<f32>) {
        let per = clock / 16.0 / rate;
        for _ in 0..n {
            self.frac += per;
            let k = self.frac.floor() as u32;
            self.frac -= k as f64;
            let mut acc = 0.0f32;
            for _ in 0..k.max(1) {
                if k > 0 {
                    self.tick();
                }
                let mut s = 0.0;
                for ch in 0..3 {
                    // a period of 1 is a steady level (used for sampled sound)
                    let on = self.out[ch] || self.tone[ch] == 1;
                    if on {
                        s += level(self.vol[ch]);
                    }
                }
                if self.lfsr & 1 != 0 {
                    s += level(self.vol[3]);
                }
                acc += s;
            }
            // 0..1 like a pin waveform; the audio output removes the DC offset
            out.push(acc / k.max(1) as f32 / 4.0 * 1.6);
        }
    }
}
