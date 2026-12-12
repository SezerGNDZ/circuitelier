//! ATmega328P (Arduino Uno) emulator.
//!
//! Runs real compiled .hex files: the whole AVR instruction set, timers 0/1/2
//! (millis, delay, PWM, tone), USART0 (Serial), ADC (analogRead), GPIO, external and pin-change
//! interrupts. Clock: 16 MHz.

use std::collections::VecDeque;

pub const F_CPU: u64 = 16_000_000;
const FLASH: usize = 32 * 1024;
const DATA: usize = 0x900;

// I/O addresses (data space)
const PINB: usize = 0x23;
const DDRB: usize = 0x24;
const PORTB: usize = 0x25;
const PINC: usize = 0x26;
const DDRC: usize = 0x27;
const PORTC: usize = 0x28;
const PIND: usize = 0x29;
const DDRD: usize = 0x2A;
const PORTD: usize = 0x2B;
const TIFR0: usize = 0x35;
const TIFR1: usize = 0x36;
const TIFR2: usize = 0x37;
const PCIFR: usize = 0x3B;
const EIFR: usize = 0x3C;
const EIMSK: usize = 0x3D;
const TCCR0A: usize = 0x44;
const TCCR0B: usize = 0x45;
const TCNT0: usize = 0x46;
const OCR0A: usize = 0x47;
const OCR0B: usize = 0x48;
const SPL: usize = 0x5D;
const SPH: usize = 0x5E;
const SREG: usize = 0x5F;
const PCICR: usize = 0x68;
const EICRA: usize = 0x69;
const PCMSK0: usize = 0x6B;
const TIMSK0: usize = 0x6E;
const TIMSK1: usize = 0x6F;
const TIMSK2: usize = 0x70;
const ADCL: usize = 0x78;
const ADCH: usize = 0x79;
const ADCSRA: usize = 0x7A;
const ADMUX: usize = 0x7C;
const TCCR1A: usize = 0x80;
const TCCR1B: usize = 0x81;
const TCNT1L: usize = 0x84;
const ICR1L: usize = 0x86;
const OCR1AL: usize = 0x88;
const OCR1BL: usize = 0x8A;
const TCCR2A: usize = 0xB0;
const TCCR2B: usize = 0xB1;
const TCNT2: usize = 0xB2;
const OCR2A: usize = 0xB3;
const OCR2B: usize = 0xB4;
const TWBR: usize = 0xB8;
// EEPROM
const EECR: usize = 0x3F;
const EEDR: usize = 0x40;
const EEARL: usize = 0x41;
const EEARH: usize = 0x42;
pub const EEPROM_SIZE: usize = 1024;
/// An EEPROM write takes 3.4 ms (in cycles at 16 MHz).
const EE_WRITE_CYCLES: i64 = 54_400;
const TWSR: usize = 0xB9;
const TWDR: usize = 0xBB;
const TWCR: usize = 0xBC;
const UCSR0A: usize = 0xC0;
const UCSR0B: usize = 0xC1;
const UDR0: usize = 0xC6;

const C: u8 = 0;
const Z: u8 = 1;
const N: u8 = 2;
const V: u8 = 3;
const S: u8 = 4;
const H: u8 = 5;
const T: u8 = 6;
const I: u8 = 7;

/// An event on the I2C (TWI) bus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum I2c {
    Start,
    /// address, is it a read, did a device answer
    Addr(u8, bool, bool),
    Byte(u8),
    Stop,
}

/// How a pin behaves towards the outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drive {
    /// high-impedance input
    HiZ,
    /// internal pull-up (5 V through ~35 kΩ)
    Pullup,
    /// output: the driven voltage (average for PWM)
    Out(f32),
}

/// Arduino pin number (D0-D13, A0-A5 = 14-19) -> (port data address, bit)
pub fn pin_port(pin: usize) -> (usize, u8) {
    match pin {
        0..=7 => (PORTD, pin as u8),
        8..=13 => (PORTB, (pin - 8) as u8),
        _ => (PORTC, (pin - 14) as u8),
    }
}

#[derive(Clone)]
pub struct Mcu {
    flash: Vec<u8>,
    pub data: Vec<u8>,
    pub pc: u32,
    pub cycles: u64,
    // 16-bit timer temp byte
    temp1: u8,
    pend: u64,
    // timer prescaler counters and directions (phase-correct PWM)
    pre: [u32; 3],
    down: [bool; 3],
    adc_left: i64,
    /// voltage on the ADC channels (V)
    pub analog: [f32; 8],
    /// pin levels coming from outside (20 pins)
    pub pin_in: [bool; 20],
    /// how the pins behaved when pin_in was measured
    in_drive: [Drive; 20],
    pub serial_out: Vec<u8>,
    pub rx: VecDeque<u8>,
    rx_wait: u64,
    pub last_tx: u64,
    pub error: Option<String>,
    pub program_size: usize,
    /// Pin edge tracking: rise time, last pulse width (µs) and its time, number of rising edges.
    hi_since: [u64; 20],
    pulse_us: [f32; 20],
    pulse_at: [u64; 20],
    rising: [u32; 20],
    first_rise: [u64; 20],
    last_rise: [u64; 20],
    edge_t0: u64,
    /// Number of changes and time spent high within a short window (1 ms).
    act_start: u64,
    high_acc: [u64; 20],
    toggles: [u32; 20],
    /// Is pin event logging on (for devices that read fast signals, like an LCD).
    pub log_pins: bool,
    /// (cycle, output levels of the 20 pins) - one entry per change.
    pub pin_log: Vec<(u64, u32)>,
    /// I2C events and the addresses of devices answering on the bus.
    pub i2c_log: Vec<I2c>,
    pub i2c_devs: Vec<u8>,
    /// Pin pairs joined by the keys held on the keypad.
    pub links: Vec<(usize, usize)>,
    /// Pins whose sound is recorded (bit mask) and their edges: (clock cycle, pin, new level).
    pub watch: u32,
    pub edges: Vec<(u64, u8, bool)>,
    twi_wait: i64,
    twi_phase: u8,
    twi_status: u8,
    /// 1 KB EEPROM: not erased on reset or when a new program is uploaded.
    pub eeprom: Vec<u8>,
    /// EEPROM was written (needs saving).
    pub ee_dirty: bool,
    /// Total number of EEPROM writes (a real chip lasts ~100,000 writes per cell).
    pub ee_writes: u64,
    /// Write count of the most-written cell.
    pub ee_wear: Vec<u32>,
    /// The EEMPE bit is valid until this cycle (4 cycles).
    ee_mpe_until: u64,
    /// Write in progress: cycles left, address, data, mode.
    ee_left: i64,
    ee_job: (usize, u8, u8),
}

impl Mcu {
    pub fn new(hex: &str) -> Result<Mcu, String> {
        let flash = parse_ihex(hex)?;
        let size = flash.iter().rposition(|&b| b != 0xFF).map(|i| i + 1).unwrap_or(0);
        let mut m = Mcu {
            flash,
            data: vec![0; DATA],
            pc: 0,
            cycles: 0,
            temp1: 0,
            pend: 0,
            pre: [0; 3],
            down: [false; 3],
            adc_left: -1,
            analog: [0.0; 8],
            pin_in: [false; 20],
            in_drive: [Drive::HiZ; 20],
            serial_out: Vec::new(),
            rx: VecDeque::new(),
            rx_wait: 0,
            last_tx: 0,
            error: None,
            program_size: size,
            hi_since: [0; 20],
            pulse_us: [0.0; 20],
            pulse_at: [0; 20],
            rising: [0; 20],
            first_rise: [0; 20],
            last_rise: [0; 20],
            edge_t0: 0,
            act_start: 0,
            high_acc: [0; 20],
            toggles: [0; 20],
            log_pins: false,
            pin_log: Vec::new(),
            i2c_log: Vec::new(),
            i2c_devs: Vec::new(),
            links: Vec::new(),
            watch: 0,
            edges: Vec::new(),
            twi_wait: -1,
            twi_phase: 0,
            twi_status: 0xF8,
            eeprom: vec![0xFF; EEPROM_SIZE],
            ee_dirty: false,
            ee_writes: 0,
            ee_wear: vec![0; EEPROM_SIZE],
            ee_mpe_until: 0,
            ee_left: -1,
            ee_job: (0, 0, 0),
        };
        m.reset();
        Ok(m)
    }

    /// Restart (RESET button). The program stays.
    pub fn reset(&mut self) {
        // a pending EEPROM write completes (EEPROM contents survive a reset)
        if self.ee_left >= 0 {
            self.ee_left = 0;
            self.peripherals_ee_finish();
        }
        self.ee_mpe_until = 0;
        self.data.iter_mut().for_each(|b| *b = 0);
        self.pc = 0;
        self.cycles = 0;
        self.pre = [0; 3];
        self.down = [false; 3];
        self.adc_left = -1;
        self.data[SPL] = 0xFF;
        self.data[SPH] = 0x08;
        self.data[UCSR0A] = 0x20; // UDRE
        self.error = None;
        self.serial_out.clear();
        self.rx.clear();
        self.hi_since = [0; 20];
        self.pulse_us = [0.0; 20];
        self.pulse_at = [0; 20];
        self.rising = [0; 20];
        self.edge_t0 = 0;
        self.act_start = 0;
        self.high_acc = [0; 20];
        self.toggles = [0; 20];
        self.pin_log.clear();
        self.i2c_log.clear();
        self.twi_wait = -1;
        self.twi_phase = 0;
        self.twi_status = 0xF8;
        self.data[TWSR] = 0xF8;
    }

    /// The level the pins present to the outside (output 1 or pull-up = 1).
    pub fn out_bits(&self) -> u32 {
        let mut b = 0u32;
        for pin in 0..20 {
            let (port, bit) = pin_port(pin);
            if self.data[port] & (1 << bit) != 0 {
                b |= 1 << pin;
            }
        }
        b
    }

    fn log_now(&mut self) {
        if self.log_pins && self.pin_log.len() < 500_000 {
            let b = self.out_bits();
            if self.pin_log.last().map(|x| x.1) != Some(b) {
                self.pin_log.push((self.cycles, b));
            }
        }
    }

    /// TWCR write: writing 1 to TWINT starts the next I2C step.
    fn twi_ctrl(&mut self, v: u8) {
        let old = self.data[TWCR];
        let int = if v & 0x80 != 0 { 0 } else { old & 0x80 };
        self.data[TWCR] = (v & 0x7F) | int;
        if v & 0x80 == 0 || v & 0x04 == 0 {
            return;
        }
        let presc = [1i64, 4, 16, 64][(self.data[TWSR] & 3) as usize];
        let bit = 16 + 2 * self.data[TWBR] as i64 * presc;
        if v & 0x10 != 0 {
            if self.twi_phase != 0 {
                self.i2c_log.push(I2c::Stop);
            }
            self.twi_phase = 0;
            self.data[TWCR] &= !0x10;
            if v & 0x20 == 0 {
                return;
            }
        }
        if v & 0x20 != 0 {
            self.twi_status = if self.twi_phase != 0 { 0x10 } else { 0x08 };
            self.i2c_log.push(I2c::Start);
            self.twi_phase = 1;
            self.twi_wait = bit * 2;
            return;
        }
        let b = self.data[TWDR];
        match self.twi_phase {
            1 => {
                let (addr, read) = (b >> 1, b & 1 != 0);
                let ack = self.i2c_devs.contains(&addr);
                self.i2c_log.push(I2c::Addr(addr, read, ack));
                self.twi_status = match (read, ack) {
                    (false, true) => 0x18,
                    (false, false) => 0x20,
                    (true, true) => 0x40,
                    (true, false) => 0x48,
                };
                self.twi_phase = if read { 3 } else { 2 };
            }
            2 => {
                self.i2c_log.push(I2c::Byte(b));
                self.twi_status = 0x28;
            }
            3 => {
                self.data[TWDR] = 0xFF;
                self.twi_status = if v & 0x40 != 0 { 0x50 } else { 0x58 };
            }
            _ => return,
        }
        self.twi_wait = bit * 9;
    }

    /// Records the edges of output pins when PORTx changes.
    fn port_edges(&mut self, port: usize, old: u8, new: u8) {
        let ddr = self.data[port - 1];
        let ch = (old ^ new) & ddr;
        if ch == 0 {
            return;
        }
        let base = match port {
            PORTD => 0,
            PORTB => 8,
            _ => 14,
        };
        for b in 0..8usize {
            if ch & (1 << b) == 0 || base + b >= 20 {
                continue;
            }
            let pin = base + b;
            self.toggles[pin] += 1;
            if self.watch & (1 << pin) != 0 && self.edges.len() < 400_000 {
                self.edges.push((self.cycles, pin as u8, new & (1 << b) != 0));
            }
            if new & (1 << b) != 0 {
                self.hi_since[pin] = self.cycles;
                if self.rising[pin] == 0 {
                    self.first_rise[pin] = self.cycles;
                }
                self.last_rise[pin] = self.cycles;
                self.rising[pin] += 1;
            } else {
                self.pulse_us[pin] = (self.cycles - self.hi_since[pin]) as f32 / 16.0;
                self.pulse_at[pin] = self.cycles;
                self.high_acc[pin] += self.cycles - self.hi_since[pin].max(self.act_start);
            }
        }
    }

    fn pin_high_out(&self, pin: usize) -> bool {
        let (port, bit) = pin_port(pin);
        self.data[port - 1] & (1 << bit) != 0 && self.data[port] & (1 << bit) != 0
    }

    /// Change count and high ratio of each pin since the last call (software PWM, tone).
    pub fn take_activity(&mut self) -> [(u32, f32); 20] {
        let span = (self.cycles - self.act_start).max(1);
        let mut out = [(0u32, 0f32); 20];
        for pin in 0..20 {
            let mut hi = self.high_acc[pin];
            if self.pin_high_out(pin) {
                hi += self.cycles - self.hi_since[pin].max(self.act_start);
            }
            out[pin] = (self.toggles[pin], (hi as f32 / span as f32).clamp(0.0, 1.0));
        }
        self.act_start = self.cycles;
        self.high_acc = [0; 20];
        self.toggles = [0; 20];
        out
    }

    /// Frequency (Hz) of each pin since the last call, and the pulse width (µs) within the last 100 ms.
    pub fn take_signals(&mut self) -> (Vec<f32>, Vec<f32>) {
        let span = (self.cycles - self.edge_t0).max(1) as f32 / F_CPU as f32;
        // from the actual time between two rising edges: (n-1) periods
        let freq = (0..20)
            .map(|i| {
                let n = self.rising[i];
                let d = self.last_rise[i].saturating_sub(self.first_rise[i]);
                if n >= 3 && d > 0 { (n - 1) as f32 * F_CPU as f32 / d as f32 } else { n as f32 / span }
            })
            .collect();
        let pulse = (0..20)
            .map(|i| if self.cycles - self.pulse_at[i] < F_CPU / 10 && self.pulse_at[i] > 0 { self.pulse_us[i] } else { 0.0 })
            .collect();
        self.rising = [0; 20];
        self.edge_t0 = self.cycles;
        (freq, pulse)
    }

    pub fn millis(&self) -> u64 {
        self.cycles * 1000 / F_CPU
    }

    // ---------- memory ----------

    fn word(&self, pc: u32) -> u16 {
        let a = (pc as usize * 2) & (FLASH - 1);
        u16::from_le_bytes([self.flash[a], self.flash[a + 1]])
    }

    fn read(&mut self, addr: usize) -> u8 {
        if addr >= DATA {
            return 0;
        }
        match addr {
            PINB | PINC | PIND => self.read_pins(addr),
            UDR0 => {
                let v = self.data[UDR0];
                self.data[UCSR0A] &= !0x80; // RXC
                v
            }
            a if a == TCNT1L || a == ICR1L || a == OCR1AL || a == OCR1BL => {
                self.temp1 = self.data[a + 1];
                self.data[a]
            }
            a if a == TCNT1L + 1 || a == ICR1L + 1 || a == OCR1AL + 1 || a == OCR1BL + 1 => self.temp1,
            ADCL => self.data[ADCL],
            _ => self.data[addr],
        }
    }

    /// A pin's direction/output state: (is output, PORT bit, pull-up on).
    fn pin_mode(&self, pin: usize) -> (bool, bool, bool) {
        let (base, b) = match pin {
            0..=7 => (PIND, pin),
            8..=13 => (PINB, pin - 8),
            _ => (PINC, pin - 14),
        };
        let out = self.data[base + 1] & (1 << b) != 0;
        let port = self.data[base + 2] & (1 << b) != 0;
        (out, port, !out && port)
    }

    /// Instant level of the input pin among pins joined by held keys.
    /// A keypad scan takes microseconds; the circuit solver doesn't run that often, so the
    /// key contact is applied directly here: the output pin forces its level.
    fn linked_level(&self, pin: usize) -> Option<bool> {
        if self.links.is_empty() {
            return None;
        }
        // find the connected group
        let mut group = vec![pin];
        let mut i = 0;
        while i < group.len() {
            let p = group[i];
            for &(a, b) in &self.links {
                for (x, y) in [(a, b), (b, a)] {
                    if x == p && !group.contains(&y) {
                        group.push(y);
                    }
                }
            }
            i += 1;
        }
        if group.len() == 1 {
            return None;
        }
        let mut level = None;
        for &p in &group {
            let (out, port, _) = self.pin_mode(p);
            if out {
                // a pin driving LOW wins (pull-ups are weak)
                level = Some(level.unwrap_or(true) && port);
            }
        }
        level.or_else(|| group.iter().any(|&p| self.pin_mode(p).2).then_some(true))
    }

    fn read_pins(&self, pin_addr: usize) -> u8 {
        let ddr = self.data[pin_addr + 1];
        let port = self.data[pin_addr + 2];
        let mut ext = 0u8;
        for b in 0..8u8 {
            let pin = match pin_addr {
                PIND => b as usize,
                PINB => 8 + b as usize,
                _ => 14 + b as usize,
            };
            if pin < 20 {
                // if the pull-up was just turned on (circuit not solved yet) an unloaded pin reads 1
                let pullup_now = ddr & (1 << b) == 0 && self.data[pin_addr + 2] & (1 << b) != 0;
                let fresh = pullup_now && self.in_drive[pin] != Drive::Pullup;
                let level = match self.linked_level(pin) {
                    Some(l) => l,
                    None => self.pin_in[pin] || fresh,
                };
                if level {
                    ext |= 1 << b;
                }
            }
        }
        (ddr & port) | (!ddr & ext)
    }

    fn write(&mut self, addr: usize, v: u8) {
        if addr >= DATA {
            return;
        }
        match addr {
            PINB | PINC | PIND => {
                // writing 1 to PINx toggles PORTx
                let old = self.data[addr + 2];
                self.data[addr + 2] ^= v;
                let new = self.data[addr + 2];
                self.port_edges(addr + 2, old, new);
                self.log_now();
            }
            PORTB | PORTC | PORTD => {
                let old = self.data[addr];
                self.data[addr] = v;
                self.port_edges(addr, old, v);
                self.log_now();
            }
            TWCR => self.twi_ctrl(v),
            EECR => self.ee_ctrl(v),
            EEARH => self.data[EEARH] = v & 0x03,
            TWSR => self.data[TWSR] = (self.data[TWSR] & 0xF8) | (v & 3),
            TIFR0 | TIFR1 | TIFR2 | EIFR | PCIFR => self.data[addr] &= !v,
            UCSR0A => {
                // writing 1 to TXC clears it; the others are read-only (except U2X, MPCM)
                let keep = self.data[UCSR0A] & 0xE0 & !(v & 0x40);
                self.data[UCSR0A] = keep | (v & 0x03);
            }
            UDR0 => {
                if self.data[UCSR0B] & 0x08 != 0 {
                    self.serial_out.push(v);
                    if self.serial_out.len() > 65536 {
                        self.serial_out.drain(..16384);
                    }
                    self.last_tx = self.cycles;
                }
                self.data[UCSR0A] |= 0x60; // sent instantly: UDRE and TXC
            }
            ADCSRA => {
                let flags = self.data[ADCSRA] & 0x10 & !(v & 0x10);
                self.data[ADCSRA] = (v & !0x10) | flags;
                if v & 0x40 != 0 && v & 0x80 != 0 {
                    let pres = 1i64 << (v & 7).max(1);
                    self.adc_left = 13 * pres;
                }
            }
            a if a == TCNT1L + 1 || a == ICR1L + 1 || a == OCR1AL + 1 || a == OCR1BL + 1 => self.temp1 = v,
            a if a == TCNT1L || a == ICR1L || a == OCR1AL || a == OCR1BL => {
                self.data[a] = v;
                self.data[a + 1] = self.temp1;
            }
            _ => self.data[addr] = v,
        }
    }

    fn r16(&self, lo: usize) -> u16 {
        u16::from_le_bytes([self.data[lo], self.data[lo + 1]])
    }

    fn sp(&self) -> usize {
        self.r16(SPL) as usize
    }
    fn set_sp(&mut self, v: usize) {
        self.data[SPL] = v as u8;
        self.data[SPH] = (v >> 8) as u8;
    }
    fn push(&mut self, v: u8) {
        let sp = self.sp();
        if sp < DATA {
            self.data[sp] = v;
        }
        self.set_sp(sp.wrapping_sub(1) & 0xFFFF);
    }
    fn pop(&mut self) -> u8 {
        let sp = (self.sp() + 1) & 0xFFFF;
        self.set_sp(sp);
        if sp < DATA { self.data[sp] } else { 0 }
    }
    fn push_pc(&mut self, pc: u32) {
        self.push(pc as u8);
        self.push((pc >> 8) as u8);
    }
    fn pop_pc(&mut self) -> u32 {
        let hi = self.pop() as u32;
        let lo = self.pop() as u32;
        (hi << 8) | lo
    }

    #[inline]
    fn flag(&self, f: u8) -> bool {
        self.data[SREG] & (1 << f) != 0
    }
    #[inline]
    fn set(&mut self, f: u8, v: bool) {
        if v {
            self.data[SREG] |= 1 << f
        } else {
            self.data[SREG] &= !(1 << f)
        }
    }
    fn nzs(&mut self, r: u8) {
        self.set(N, r & 0x80 != 0);
        self.set(Z, r == 0);
        let s = self.flag(N) != self.flag(V);
        self.set(S, s);
    }
    fn logic(&mut self, r: u8) {
        self.set(V, false);
        self.nzs(r);
    }
    fn add_flags(&mut self, d: u8, r: u8, res: u8) {
        let (d7, r7, s7) = (d & 0x80 != 0, r & 0x80 != 0, res & 0x80 != 0);
        let (d3, r3, s3) = (d & 8 != 0, r & 8 != 0, res & 8 != 0);
        self.set(H, (d3 && r3) || (r3 && !s3) || (!s3 && d3));
        self.set(V, (d7 && r7 && !s7) || (!d7 && !r7 && s7));
        self.set(C, (d7 && r7) || (r7 && !s7) || (!s7 && d7));
        self.nzs(res);
    }
    fn sub_flags(&mut self, d: u8, r: u8, res: u8, keep_z: bool) {
        let (d7, r7, s7) = (d & 0x80 != 0, r & 0x80 != 0, res & 0x80 != 0);
        let (d3, r3, s3) = (d & 8 != 0, r & 8 != 0, res & 8 != 0);
        self.set(H, (!d3 && r3) || (r3 && s3) || (s3 && !d3));
        self.set(V, (d7 && !r7 && !s7) || (!d7 && r7 && s7));
        self.set(C, (!d7 && r7) || (r7 && s7) || (s7 && !d7));
        let z = if keep_z { self.flag(Z) && res == 0 } else { res == 0 };
        self.set(N, s7);
        self.set(Z, z);
        let s = self.flag(N) != self.flag(V);
        self.set(S, s);
    }

    fn two_word(op: u16) -> bool {
        (op & 0xFE0F) == 0x9000 || (op & 0xFE0F) == 0x9200 || (op & 0xFE0C) == 0x940C
    }

    fn skip(&mut self) -> u64 {
        let next = self.word(self.pc);
        let n = if Self::two_word(next) { 2 } else { 1 };
        self.pc += n;
        n as u64
    }

    fn xyz(&self, base: usize) -> usize {
        self.r16(base) as usize
    }
    fn set_xyz(&mut self, base: usize, v: usize) {
        self.data[base] = v as u8;
        self.data[base + 1] = (v >> 8) as u8;
    }

    // ---------- execution ----------

    /// Runs for the given number of clock cycles.
    pub fn run(&mut self, cycles: u64) {
        let end = self.cycles + cycles;
        while self.cycles < end && self.error.is_none() {
            let c = self.step();
            self.cycles += c;
            self.pend += c;
            if self.pend >= 16 {
                let p = self.pend;
                self.pend = 0;
                self.peripherals(p);
                if self.flag(I) {
                    self.interrupts();
                }
            }
        }
    }

    fn step(&mut self) -> u64 {
        let op = self.word(self.pc);
        let pc0 = self.pc;
        self.pc += 1;
        let d5 = ((op >> 4) & 0x1F) as usize;
        let r5 = ((op & 0xF) | ((op >> 5) & 0x10)) as usize;
        let d4 = 16 + ((op >> 4) & 0xF) as usize;
        let k8 = (((op >> 4) & 0xF0) | (op & 0xF)) as u8;
        match CLASS.get_or_init(build_class)[op as usize] {
            0 => 1,
            1 => {
                let d = ((op >> 4) & 0xF) as usize * 2;
                let r = (op & 0xF) as usize * 2;
                self.data[d] = self.data[r];
                self.data[d + 1] = self.data[r + 1];
                1
            }
            2 => {
                let r = 16 + (op & 0xF) as usize;
                let p = (self.data[d4] as i8 as i16 as i32) * (self.data[r] as i8 as i16 as i32);
                self.mul_result(p as u16, false);
                2
            }
            3 => {
                let d = 16 + ((op >> 4) & 7) as usize;
                let r = 16 + (op & 7) as usize;
                let (a, b) = (self.data[d], self.data[r]);
                let (p, f) = match op & 0x88 {
                    0x00 => ((a as i8 as i32) * (b as i32), false),          // MULSU
                    0x08 => ((a as i32) * (b as i32), true),                // FMUL
                    0x80 => ((a as i8 as i32) * (b as i8 as i32), true),    // FMULS
                    _ => ((a as i8 as i32) * (b as i32), true),             // FMULSU
                };
                self.mul_result(p as u16, f);
                2
            }
            4 => {
                // CPC
                let (d, r) = (self.data[d5], self.data[r5]);
                let res = d.wrapping_sub(r).wrapping_sub(self.flag(C) as u8);
                self.sub_flags(d, r, res, true);
                1
            }
            5 => {
                let (d, r) = (self.data[d5], self.data[r5]);
                let res = d.wrapping_sub(r).wrapping_sub(self.flag(C) as u8);
                self.sub_flags(d, r, res, true);
                self.data[d5] = res;
                1
            }
            6 => {
                let (d, r) = (self.data[d5], self.data[r5]);
                let res = d.wrapping_add(r);
                self.add_flags(d, r, res);
                self.data[d5] = res;
                1
            }
            7 => {
                if self.data[d5] == self.data[r5] { 1 + self.skip() } else { 1 }
            }
            8 => {
                let (d, r) = (self.data[d5], self.data[r5]);
                self.sub_flags(d, r, d.wrapping_sub(r), false);
                1
            }
            9 => {
                let (d, r) = (self.data[d5], self.data[r5]);
                let res = d.wrapping_sub(r);
                self.sub_flags(d, r, res, false);
                self.data[d5] = res;
                1
            }
            10 => {
                let (d, r) = (self.data[d5], self.data[r5]);
                let res = d.wrapping_add(r).wrapping_add(self.flag(C) as u8);
                self.add_flags(d, r, res);
                self.data[d5] = res;
                1
            }
            11 => {
                let res = self.data[d5] & self.data[r5];
                self.logic(res);
                self.data[d5] = res;
                1
            }
            12 => {
                let res = self.data[d5] ^ self.data[r5];
                self.logic(res);
                self.data[d5] = res;
                1
            }
            13 => {
                let res = self.data[d5] | self.data[r5];
                self.logic(res);
                self.data[d5] = res;
                1
            }
            14 => {
                self.data[d5] = self.data[r5];
                1
            }
            15 => {
                let d = self.data[d4];
                self.sub_flags(d, k8, d.wrapping_sub(k8), false);
                1
            }
            16 => {
                let d = self.data[d4];
                let res = d.wrapping_sub(k8).wrapping_sub(self.flag(C) as u8);
                self.sub_flags(d, k8, res, true);
                self.data[d4] = res;
                1
            }
            17 => {
                let d = self.data[d4];
                let res = d.wrapping_sub(k8);
                self.sub_flags(d, k8, res, false);
                self.data[d4] = res;
                1
            }
            18 => {
                let res = self.data[d4] | k8;
                self.logic(res);
                self.data[d4] = res;
                1
            }
            19 => {
                let res = self.data[d4] & k8;
                self.logic(res);
                self.data[d4] = res;
                1
            }
            20 => {
                // LDD / STD (Y or Z + q)
                let q = (((op >> 8) & 0x20) | ((op >> 7) & 0x18) | (op & 7)) as usize;
                let base = if op & 8 != 0 { 28 } else { 30 };
                let a = self.xyz(base) + q;
                if op & 0x200 != 0 {
                    let v = self.data[d5];
                    self.write(a, v);
                } else {
                    self.data[d5] = self.read(a);
                }
                2
            }
            21 => self.ld_st(op, d5),
            22 => {
                let r = !self.data[d5];
                self.data[d5] = r;
                self.set(C, true);
                self.logic(r);
                1
            }
            23 => {
                let d = self.data[d5];
                let r = 0u8.wrapping_sub(d);
                self.data[d5] = r;
                self.set(H, (r & 8 != 0) || (d & 8 != 0));
                self.set(V, r == 0x80);
                self.set(C, r != 0);
                self.nzs(r);
                1
            }
            24 => {
                let d = self.data[d5];
                self.data[d5] = d.rotate_left(4);
                1
            }
            25 => {
                let r = self.data[d5].wrapping_add(1);
                self.data[d5] = r;
                self.set(V, r == 0x80);
                self.nzs(r);
                1
            }
            26 => {
                let r = self.data[d5].wrapping_sub(1);
                self.data[d5] = r;
                self.set(V, r == 0x7F);
                self.nzs(r);
                1
            }
            27 => {
                let d = self.data[d5];
                let r = match op & 0xF {
                    5 => (d >> 1) | (d & 0x80),
                    6 => d >> 1,
                    _ => (d >> 1) | ((self.flag(C) as u8) << 7),
                };
                self.data[d5] = r;
                self.set(C, d & 1 != 0);
                self.set(N, r & 0x80 != 0);
                let v = self.flag(N) != self.flag(C);
                self.set(V, v);
                self.set(Z, r == 0);
                let s = self.flag(N) != self.flag(V);
                self.set(S, s);
                1
            }
            28 => {
                self.set(((op >> 4) & 7) as u8, true);
                1
            }
            29 => {
                self.set(((op >> 4) & 7) as u8, false);
                1
            }
            30 => {
                self.pc = self.pop_pc();
                4
            }
            31 => {
                self.pc = self.pop_pc();
                self.set(I, true);
                4
            }
            32 => 1, // SLEEP, BREAK, WDR, SPM
            33 => {
                let z = self.xyz(30);
                self.data[0] = self.flash[z & (FLASH - 1)];
                3
            }
            34 => {
                self.pc = self.xyz(30) as u32;
                2
            }
            35 => {
                self.push_pc(self.pc);
                self.pc = self.xyz(30) as u32;
                3
            }
            36 => {
                let k = (((op & 0x1F0) as u32) << 13) | (((op & 1) as u32) << 16) | self.word(self.pc) as u32;
                self.pc += 1;
                self.pc = k;
                3
            }
            37 => {
                let k = (((op & 0x1F0) as u32) << 13) | (((op & 1) as u32) << 16) | self.word(self.pc) as u32;
                self.push_pc(self.pc + 1);
                self.pc = k;
                4
            }
            38 => {
                let d = 24 + ((op >> 4) & 3) as usize * 2;
                let k = (((op >> 2) & 0x30) | (op & 0xF)) as u16;
                let v = self.r16(d);
                let sub = op & 0x100 != 0;
                let r = if sub { v.wrapping_sub(k) } else { v.wrapping_add(k) };
                self.data[d] = r as u8;
                self.data[d + 1] = (r >> 8) as u8;
                let (h7, r15) = (v & 0x8000 != 0, r & 0x8000 != 0);
                if sub {
                    self.set(V, h7 && !r15);
                    self.set(C, r15 && !h7);
                } else {
                    self.set(V, !h7 && r15);
                    self.set(C, !r15 && h7);
                }
                self.set(N, r15);
                self.set(Z, r == 0);
                let s = self.flag(N) != self.flag(V);
                self.set(S, s);
                2
            }
            39 => {
                // CBI / SBI
                let a = 0x20 + ((op >> 3) & 0x1F) as usize;
                let b = (op & 7) as u8;
                let v = self.data[a];
                let nv = if op & 0x0200 != 0 { v | (1 << b) } else { v & !(1 << b) };
                if a == PINB || a == PINC || a == PIND {
                    if op & 0x0200 != 0 {
                        self.write(a, 1 << b);
                    }
                } else {
                    self.write(a, nv);
                }
                2
            }
            40 => {
                // SBIC / SBIS
                let a = 0x20 + ((op >> 3) & 0x1F) as usize;
                let b = (op & 7) as u8;
                let bit = self.read(a) & (1 << b) != 0;
                let set = op & 0x0200 != 0;
                if bit == set { 1 + self.skip() } else { 1 }
            }
            41 => {
                let p = (self.data[d5] as u16) * (self.data[r5] as u16);
                self.mul_result(p, false);
                2
            }
            42 => {
                let a = 0x20 + (((op >> 5) & 0x30) | (op & 0xF)) as usize;
                self.data[d5] = self.read(a);
                1
            }
            43 => {
                let a = 0x20 + (((op >> 5) & 0x30) | (op & 0xF)) as usize;
                let v = self.data[d5];
                self.write(a, v);
                1
            }
            44 => {
                let mut k = (op & 0xFFF) as i32;
                if k & 0x800 != 0 {
                    k -= 0x1000;
                }
                if op & 0x1000 != 0 {
                    self.push_pc(self.pc);
                }
                self.pc = (self.pc as i32 + k) as u32 & 0x3FFF;
                if op & 0x1000 != 0 { 3 } else { 2 }
            }
            45 => {
                self.data[d4] = k8;
                1
            }
            46 => {
                let s = (op & 7) as u8;
                let mut k = ((op >> 3) & 0x7F) as i32;
                if k & 0x40 != 0 {
                    k -= 0x80;
                }
                let want = op & 0x0400 == 0; // BRBS: branch if bit set
                if self.flag(s) == want {
                    self.pc = (self.pc as i32 + k) as u32 & 0x3FFF;
                    2
                } else {
                    1
                }
            }
            47 => {
                let b = op & 7;
                let t = self.flag(T);
                if t {
                    self.data[d5] |= 1 << b
                } else {
                    self.data[d5] &= !(1 << b)
                }
                1
            }
            48 => {
                let v = self.data[d5] & (1 << (op & 7)) != 0;
                self.set(T, v);
                1
            }
            49 => {
                let bit = self.data[d5] & (1 << (op & 7)) != 0;
                let want = op & 0x0200 != 0;
                if bit == want { 1 + self.skip() } else { 1 }
            }
            _ => {
                self.error = Some(tf!("Unknown instruction 0x{op:04X} (address 0x{addr:04X})", op, addr = pc0 * 2));
                1
            }
        }
    }

    fn mul_result(&mut self, p: u16, frac: bool) {
        let c = p & 0x8000 != 0;
        let r = if frac { p << 1 } else { p };
        self.data[0] = r as u8;
        self.data[1] = (r >> 8) as u8;
        self.set(C, c);
        self.set(Z, r == 0);
    }

    fn ld_st(&mut self, op: u16, d: usize) -> u64 {
        let store = op & 0x0200 != 0;
        let mode = op & 0xF;
        match mode {
            0x0 => {
                let a = self.word(self.pc) as usize;
                self.pc += 1;
                if store {
                    let v = self.data[d];
                    self.write(a, v);
                } else {
                    self.data[d] = self.read(a);
                }
                2
            }
            0x4 | 0x5 | 0x6 | 0x7 if !store => {
                let z = self.xyz(30);
                self.data[d] = self.flash[z & (FLASH - 1)];
                if mode & 1 == 1 {
                    self.set_xyz(30, (z + 1) & 0xFFFF);
                }
                3
            }
            0xF => {
                if store {
                    let v = self.data[d];
                    self.push(v);
                } else {
                    self.data[d] = self.pop();
                }
                2
            }
            _ => {
                let (base, post, pre) = match mode {
                    0x1 => (30, true, false),
                    0x2 => (30, false, true),
                    0x9 => (28, true, false),
                    0xA => (28, false, true),
                    0xC => (26, false, false),
                    0xD => (26, true, false),
                    0xE => (26, false, true),
                    _ => {
                        self.error = Some(tf!("Unsupported instruction 0x{op:04X}", op));
                        return 1;
                    }
                };
                let mut a = self.xyz(base);
                if pre {
                    a = a.wrapping_sub(1) & 0xFFFF;
                    self.set_xyz(base, a);
                }
                if store {
                    let v = self.data[d];
                    self.write(a, v);
                } else {
                    self.data[d] = self.read(a);
                }
                if post {
                    self.set_xyz(base, (a + 1) & 0xFFFF);
                }
                2
            }
        }
    }

    // ---------- peripherals ----------

    fn peripherals_ee_finish(&mut self) {
        let (a, d, mode) = self.ee_job;
        self.eeprom[a] = match mode {
            0 => d,                  // erase + write
            1 => 0xFF,               // erase only
            2 => self.eeprom[a] & d, // write only (pulls bits to 0)
            _ => self.eeprom[a],
        };
        self.ee_left = -1;
        self.ee_dirty = true;
        self.ee_writes += 1;
        self.ee_wear[a] = self.ee_wear[a].saturating_add(1);
        self.data[EECR] &= !0x02;
    }

    /// Hex text for saving the EEPROM contents (trailing empty 0xFF bytes are dropped).
    pub fn eeprom_hex(&self) -> String {
        let n = self.eeprom.iter().rposition(|&b| b != 0xFF).map(|i| i + 1).unwrap_or(0);
        self.eeprom[..n].iter().map(|b| format!("{b:02X}")).collect()
    }

    /// Loads the EEPROM from saved hex text.
    pub fn set_eeprom_hex(&mut self, hex: &str) {
        self.eeprom = vec![0xFF; EEPROM_SIZE];
        let h: Vec<u8> = hex.bytes().filter(|c| c.is_ascii_hexdigit()).collect();
        for (i, pair) in h.chunks(2).enumerate().take(EEPROM_SIZE) {
            if let Ok(b) = u8::from_str_radix(std::str::from_utf8(pair).unwrap_or("FF"), 16) {
                self.eeprom[i] = b;
            }
        }
    }

    /// EECR write: EEMPE enables EEPE for 4 cycles; EERE reads immediately.
    fn ee_ctrl(&mut self, v: u8) {
        let old = self.data[EECR];
        let busy = old & 0x02 != 0;
        // EEPM1:0 only changes when no write is running; the EEPE/EERE bits are handled separately
        let mut new = (v & 0x0C) | if busy { old & 0x30 } else { v & 0x30 } | (old & 0x02);
        if v & 0x04 != 0 && old & 0x04 == 0 {
            self.ee_mpe_until = self.cycles + 4;
        }
        if v & 0x04 == 0 {
            new &= !0x04;
        }
        let addr = (self.data[EEARL] as usize | (self.data[EEARH] as usize) << 8) % EEPROM_SIZE;
        if v & 0x02 != 0 && !busy && old & 0x04 != 0 && self.cycles <= self.ee_mpe_until {
            // the write starts: EEPE stays 1 until the hardware clears it
            self.ee_job = (addr, self.data[EEDR], (new >> 4) & 3);
            self.ee_left = EE_WRITE_CYCLES;
            new |= 0x02;
            new &= !0x04;
        }
        if v & 0x01 != 0 && !busy {
            // read: the CPU stalls for 4 cycles, the data is in EEDR right away
            self.data[EEDR] = self.eeprom[addr];
            self.cycles += 4;
        }
        self.data[EECR] = new & !0x01;
    }

    fn peripherals(&mut self, c: u64) {
        if self.data[EECR] & 0x04 != 0 && self.cycles > self.ee_mpe_until {
            self.data[EECR] &= !0x04; // EEMPE drops by itself after 4 cycles
        }
        if self.ee_left >= 0 {
            self.ee_left -= c as i64;
            if self.ee_left < 0 {
                self.peripherals_ee_finish();
            }
        }
        self.timer8(0, c);
        self.timer16(c);
        self.timer8(2, c);
        if self.adc_left >= 0 {
            self.adc_left -= c as i64;
            if self.adc_left < 0 {
                let mux = self.data[ADMUX];
                let ch = (mux & 0xF) as usize;
                let v = match ch {
                    0..=7 => self.analog[ch],
                    14 => 1.1,
                    _ => 0.0,
                };
                let refv = if mux & 0xC0 == 0xC0 { 1.1 } else { 5.0 };
                let mut val = ((v / refv) * 1023.0).round().clamp(0.0, 1023.0) as u16;
                if mux & 0x20 != 0 {
                    val <<= 6;
                }
                self.data[ADCL] = val as u8;
                self.data[ADCH] = (val >> 8) as u8;
                self.data[ADCSRA] = (self.data[ADCSRA] & !0x40) | 0x10;
            }
        }
        if self.twi_wait >= 0 {
            self.twi_wait -= c as i64;
            if self.twi_wait < 0 {
                self.data[TWSR] = self.twi_status | (self.data[TWSR] & 3);
                self.data[TWCR] |= 0x80;
            }
        }
        // serial receive: wait ~1 ms per byte (around 9600 baud)
        if !self.rx.is_empty() && self.data[UCSR0B] & 0x10 != 0 && self.data[UCSR0A] & 0x80 == 0 {
            if self.rx_wait <= c {
                let b = self.rx.pop_front().unwrap();
                self.data[UDR0] = b;
                self.data[UCSR0A] |= 0x80;
                self.rx_wait = 16_000;
            } else {
                self.rx_wait -= c;
            }
        }
    }

    fn prescale(sel: u8, t2: bool) -> u32 {
        if t2 {
            [0, 1, 8, 32, 64, 128, 256, 1024][sel as usize & 7]
        } else {
            [0, 1, 8, 64, 256, 1024, 0, 0][sel as usize & 7]
        }
    }

    fn timer8(&mut self, n: usize, c: u64) {
        let (ca, cb, cnt, oa, ob, tifr) = if n == 0 {
            (TCCR0A, TCCR0B, TCNT0, OCR0A, OCR0B, TIFR0)
        } else {
            (TCCR2A, TCCR2B, TCNT2, OCR2A, OCR2B, TIFR2)
        };
        let p = Self::prescale(self.data[cb] & 7, n == 2);
        if p == 0 {
            return;
        }
        let idx = if n == 0 { 0 } else { 2 };
        self.pre[idx] += c as u32;
        let wgm = (self.data[ca] & 3) | ((self.data[cb] >> 1) & 4);
        let top = match wgm {
            2 | 5 | 7 => self.data[oa],
            _ => 0xFF,
        };
        let phase = matches!(wgm, 1 | 5);
        while self.pre[idx] >= p {
            self.pre[idx] -= p;
            let mut t = self.data[cnt];
            if phase {
                if self.down[idx] {
                    if t == 0 {
                        self.down[idx] = false;
                        t = 1;
                    } else {
                        t -= 1;
                        if t == 0 {
                            self.data[tifr] |= 1;
                        }
                    }
                } else if t >= top {
                    self.down[idx] = true;
                    t = top.saturating_sub(1);
                } else {
                    t += 1;
                }
            } else if t == top {
                t = 0;
                if wgm != 2 || top == 0xFF {
                    self.data[tifr] |= 1;
                }
            } else {
                t = t.wrapping_add(1);
                if t == 0 {
                    self.data[tifr] |= 1;
                }
            }
            self.data[cnt] = t;
            if t == self.data[oa] {
                self.data[tifr] |= 2;
            }
            if t == self.data[ob] {
                self.data[tifr] |= 4;
            }
        }
    }

    fn timer16(&mut self, c: u64) {
        let p = Self::prescale(self.data[TCCR1B] & 7, false);
        if p == 0 {
            return;
        }
        self.pre[1] += c as u32;
        let wgm = (self.data[TCCR1A] & 3) | ((self.data[TCCR1B] >> 1) & 0xC);
        let icr = self.r16(ICR1L);
        let oca = self.r16(OCR1AL);
        let top: u16 = match wgm {
            1 | 5 => 0xFF,
            2 | 6 => 0x1FF,
            3 | 7 => 0x3FF,
            4 | 9 | 11 | 15 => oca,
            8 | 10 | 12 | 14 => icr,
            _ => 0xFFFF,
        };
        let phase = matches!(wgm, 1 | 2 | 3 | 8 | 9 | 10 | 11);
        let ocb = self.r16(OCR1BL);
        while self.pre[1] >= p {
            self.pre[1] -= p;
            let mut t = self.r16(TCNT1L);
            if phase {
                if self.down[1] {
                    if t == 0 {
                        self.down[1] = false;
                        t = 1;
                    } else {
                        t -= 1;
                        if t == 0 {
                            self.data[TIFR1] |= 1;
                        }
                    }
                } else if t >= top {
                    self.down[1] = true;
                    t = top.saturating_sub(1);
                } else {
                    t += 1;
                }
            } else if t == top {
                t = 0;
                if !matches!(wgm, 4 | 12) || top == 0xFFFF {
                    self.data[TIFR1] |= 1;
                }
            } else {
                t = t.wrapping_add(1);
                if t == 0 {
                    self.data[TIFR1] |= 1;
                }
            }
            self.data[TCNT1L] = t as u8;
            self.data[TCNT1L + 1] = (t >> 8) as u8;
            if t == oca {
                self.data[TIFR1] |= 2;
            }
            if t == ocb {
                self.data[TIFR1] |= 4;
            }
            if matches!(wgm, 12) && t == 0 {
                self.data[TIFR1] |= 0x20;
            }
        }
    }

    fn interrupts(&mut self) {
        // (vector, flag address, flag bit, mask address, mask bit, is the flag cleared by hardware)
        let d = &self.data;
        let candidates: [(u32, usize, u8, usize, u8, bool); 16] = [
            (1, EIFR, 0, EIMSK, 0, true),
            (2, EIFR, 1, EIMSK, 1, true),
            (3, PCIFR, 0, PCICR, 0, true),
            (4, PCIFR, 1, PCICR, 1, true),
            (5, PCIFR, 2, PCICR, 2, true),
            (7, TIFR2, 1, TIMSK2, 1, true),
            (8, TIFR2, 2, TIMSK2, 2, true),
            (9, TIFR2, 0, TIMSK2, 0, true),
            (11, TIFR1, 1, TIMSK1, 1, true),
            (12, TIFR1, 2, TIMSK1, 2, true),
            (13, TIFR1, 0, TIMSK1, 0, true),
            (14, TIFR0, 1, TIMSK0, 1, true),
            (15, TIFR0, 2, TIMSK0, 2, true),
            (16, TIFR0, 0, TIMSK0, 0, true),
            (18, UCSR0A, 7, UCSR0B, 7, false),
            (19, UCSR0A, 5, UCSR0B, 5, false),
        ];
        let mut hit = None;
        for (vec, fa, fb, ma, mb, clr) in candidates {
            if d[fa] & (1 << fb) != 0 && d[ma] & (1 << mb) != 0 {
                hit = Some((vec, fa, fb, clr));
                break;
            }
        }
        if hit.is_none() {
            if d[UCSR0A] & 0x40 != 0 && d[UCSR0B] & 0x40 != 0 {
                hit = Some((20, UCSR0A, 6, true));
            } else if d[ADCSRA] & 0x10 != 0 && d[ADCSRA] & 0x08 != 0 {
                hit = Some((21, ADCSRA, 4, true));
            } else if d[EECR] & 0x08 != 0 && d[EECR] & 0x02 == 0 {
                // EEPROM ready (level-triggered)
                hit = Some((22, EECR, 7, false));
            } else if d[TWCR] & 0x81 == 0x81 {
                // TWI: the flag is cleared by software
                hit = Some((24, TWCR, 7, false));
            }
        }
        if let Some((vec, fa, fb, clr)) = hit {
            if clr {
                self.data[fa] &= !(1 << fb);
            }
            self.push_pc(self.pc);
            self.set(I, false);
            self.pc = vec * 2;
            self.cycles += 4;
        }
    }

    // ---------- outside world ----------

    /// Feeds in pin levels and voltages from outside; handles edge interrupts.
    pub fn set_inputs(&mut self, levels: [bool; 20], volts: [f32; 20], drives: &[Drive]) {
        for (i, d) in drives.iter().take(20).enumerate() {
            self.in_drive[i] = *d;
        }
        let old = self.pin_in;
        self.pin_in = levels;
        for ch in 0..6 {
            self.analog[ch] = volts[14 + ch];
        }
        // INT0 (D2), INT1 (D3)
        let eicra = self.data[EICRA];
        for (k, pin) in [(0usize, 2usize), (1, 3)] {
            let mode = (eicra >> (k * 2)) & 3;
            let (o, n) = (old[pin], levels[pin]);
            let fire = match mode {
                0 => !n,
                1 => o != n,
                2 => o && !n,
                _ => !o && n,
            };
            if fire {
                self.data[EIFR] |= 1 << k;
            }
        }
        // pin-change interrupts
        for pin in 0..20 {
            if old[pin] != levels[pin] {
                let (grp, bit) = match pin {
                    0..=7 => (2, pin),
                    8..=13 => (0, pin - 8),
                    _ => (1, pin - 14),
                };
                if self.data[PCMSK0 + grp] & (1 << bit) != 0 {
                    self.data[PCIFR] |= 1 << grp;
                }
            }
        }
    }

    /// PWM duty cycle (None if there is none).
    fn pwm(&self, pin: usize) -> Option<f32> {
        let (ca, cb, ocr, com_shift, top, phase): (usize, usize, f32, u8, f32, bool) = match pin {
            6 | 5 | 11 | 3 => {
                let (ca, cb, oa, ob) =
                    if pin == 6 || pin == 5 { (TCCR0A, TCCR0B, OCR0A, OCR0B) } else { (TCCR2A, TCCR2B, OCR2A, OCR2B) };
                let a_chan = pin == 6 || pin == 11;
                let wgm = (self.data[ca] & 3) | ((self.data[cb] >> 1) & 4);
                if !matches!(wgm, 1 | 3 | 5 | 7) {
                    return None;
                }
                let top = if matches!(wgm, 5 | 7) { self.data[oa] as f32 } else { 255.0 };
                let ocr = if a_chan { self.data[oa] } else { self.data[ob] } as f32;
                (ca, cb, ocr, if a_chan { 6 } else { 4 }, top, matches!(wgm, 1 | 5))
            }
            9 | 10 => {
                let wgm = (self.data[TCCR1A] & 3) | ((self.data[TCCR1B] >> 1) & 0xC);
                let top = match wgm {
                    1 | 5 => 255.0,
                    2 | 6 => 511.0,
                    3 | 7 => 1023.0,
                    8 | 10 | 14 => self.r16(ICR1L) as f32,
                    9 | 11 | 15 => self.r16(OCR1AL) as f32,
                    _ => return None,
                };
                let ocr = if pin == 9 { self.r16(OCR1AL) } else { self.r16(OCR1BL) } as f32;
                (TCCR1A, TCCR1B, ocr, if pin == 9 { 6 } else { 4 }, top, matches!(wgm, 1 | 2 | 3 | 8 | 9 | 10 | 11))
            }
            _ => return None,
        };
        let _ = cb;
        let com = (self.data[ca] >> com_shift) & 3;
        if com < 2 || top <= 0.0 {
            return None;
        }
        let mut duty = if phase { ocr / top } else { (ocr + 1.0) / (top + 1.0) };
        duty = duty.clamp(0.0, 1.0);
        Some(if com == 3 { 1.0 - duty } else { duty })
    }

    /// Current behaviour of the 20 pins (D0-D13, A0-A5).
    pub fn drives(&self) -> [Drive; 20] {
        let mut out = [Drive::HiZ; 20];
        for (pin, o) in out.iter_mut().enumerate() {
            let (port, bit) = pin_port(pin);
            let ddr = self.data[port - 1] & (1 << bit) != 0;
            let hi = self.data[port] & (1 << bit) != 0;
            *o = if pin == 1 && self.data[UCSR0B] & 0x08 != 0 {
                Drive::Out(5.0)
            } else if ddr {
                match self.pwm(pin) {
                    Some(d) => Drive::Out(5.0 * d),
                    None => Drive::Out(if hi { 5.0 } else { 0.0 }),
                }
            } else if hi {
                Drive::Pullup
            } else {
                Drive::HiZ
            };
        }
        out
    }

    pub fn serial_text(&self) -> String {
        String::from_utf8_lossy(&self.serial_out).into_owned()
    }
}

fn build_class() -> Vec<u8> {
    (0..=0xFFFFu32).map(|o| classify(o as u16)).collect()
}

fn classify(op: u16) -> u8 {
    if op == 0x0000 {
        return 0;
    }
    if op & 0xFF00 == 0x0100 {
        return 1;
    }
    if op & 0xFF00 == 0x0200 {
        return 2;
    }
    if op & 0xFF00 == 0x0300 {
        return 3;
    }
    if op & 0xFC00 == 0x0400 {
        return 4;
    }
    if op & 0xFC00 == 0x0800 {
        return 5;
    }
    if op & 0xFC00 == 0x0C00 {
        return 6;
    }
    if op & 0xFC00 == 0x1000 {
        return 7;
    }
    if op & 0xFC00 == 0x1400 {
        return 8;
    }
    if op & 0xFC00 == 0x1800 {
        return 9;
    }
    if op & 0xFC00 == 0x1C00 {
        return 10;
    }
    if op & 0xFC00 == 0x2000 {
        return 11;
    }
    if op & 0xFC00 == 0x2400 {
        return 12;
    }
    if op & 0xFC00 == 0x2800 {
        return 13;
    }
    if op & 0xFC00 == 0x2C00 {
        return 14;
    }
    if op & 0xF000 == 0x3000 {
        return 15;
    }
    if op & 0xF000 == 0x4000 {
        return 16;
    }
    if op & 0xF000 == 0x5000 {
        return 17;
    }
    if op & 0xF000 == 0x6000 {
        return 18;
    }
    if op & 0xF000 == 0x7000 {
        return 19;
    }
    if op & 0xD000 == 0x8000 {
        return 20;
    }
    if op & 0xFE00 == 0x9000 || op & 0xFE00 == 0x9200 {
        return 21;
    }
    if op & 0xFE0F == 0x9400 {
        return 22;
    }
    if op & 0xFE0F == 0x9401 {
        return 23;
    }
    if op & 0xFE0F == 0x9402 {
        return 24;
    }
    if op & 0xFE0F == 0x9403 {
        return 25;
    }
    if op & 0xFE0F == 0x940A {
        return 26;
    }
    if op & 0xFE0F == 0x9405 || op & 0xFE0F == 0x9406 || op & 0xFE0F == 0x9407 {
        return 27;
    }
    if op & 0xFF8F == 0x9408 {
        return 28;
    }
    if op & 0xFF8F == 0x9488 {
        return 29;
    }
    if op == 0x9508 {
        return 30;
    }
    if op == 0x9518 {
        return 31;
    }
    if op == 0x9588 || op == 0x9598 || op == 0x95A8 || op == 0x95E8 {
        return 32;
    }
    if op == 0x95C8 || op == 0x95D8 {
        return 33;
    }
    if op == 0x9409 || op == 0x9419 {
        return 34;
    }
    if op == 0x9509 || op == 0x9519 {
        return 35;
    }
    if op & 0xFE0E == 0x940C {
        return 36;
    }
    if op & 0xFE0E == 0x940E {
        return 37;
    }
    if op & 0xFE00 == 0x9600 {
        return 38;
    }
    if op & 0xFC00 == 0x9800 && op & 0x0100 == 0 {
        return 39;
    }
    if op & 0xFC00 == 0x9800 {
        return 40;
    }
    if op & 0xFC00 == 0x9C00 {
        return 41;
    }
    if op & 0xF800 == 0xB000 {
        return 42;
    }
    if op & 0xF800 == 0xB800 {
        return 43;
    }
    if op & 0xE000 == 0xC000 {
        return 44;
    }
    if op & 0xF000 == 0xE000 {
        return 45;
    }
    if op & 0xF800 == 0xF000 {
        return 46;
    }
    if op & 0xFE08 == 0xF800 {
        return 47;
    }
    if op & 0xFE08 == 0xFA00 {
        return 48;
    }
    if op & 0xFC08 == 0xFC00 {
        return 49;
    }
    255
}

static CLASS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();

/// Intel HEX -> 32 KB flash
pub fn parse_ihex(hex: &str) -> Result<Vec<u8>, String> {
    let mut flash = vec![0xFFu8; FLASH];
    let mut base: usize = 0;
    let mut any = false;
    for (ln, line) in hex.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let l = l.strip_prefix(':').ok_or(tf!("HEX line {n}: doesn't start with ':'", n = ln + 1))?;
        let bytes: Vec<u8> = (0..l.len() / 2)
            .map(|i| u8::from_str_radix(&l[i * 2..i * 2 + 2], 16))
            .collect::<Result<_, _>>()
            .map_err(|_| tf!("HEX line {n}: invalid character", n = ln + 1))?;
        if bytes.len() < 5 {
            return Err(tf!("HEX line {n}: too short", n = ln + 1));
        }
        let n = bytes[0] as usize;
        let addr = ((bytes[1] as usize) << 8) | bytes[2] as usize;
        let typ = bytes[3];
        match typ {
            0 => {
                for i in 0..n {
                    let a = base + addr + i;
                    if a < FLASH {
                        flash[a] = bytes[4 + i];
                    }
                }
                any = true;
            }
            1 => break,
            2 => base = (((bytes[4] as usize) << 8) | bytes[5] as usize) << 4,
            4 => base = (((bytes[4] as usize) << 8) | bytes[5] as usize) << 16,
            _ => {}
        }
    }
    if !any {
        return Err(crate::i18n::t("The HEX file contains no program").into());
    }
    Ok(flash)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blink_runs() {
        let Ok(p) = std::env::var("AVR_HEX") else { return };
        let hex = std::fs::read_to_string(p).unwrap();
        let mut m = Mcu::new(&hex).unwrap();
        let mut levels = [0.0f32; 20];
        levels[14] = 2.5;
        m.set_inputs([false; 20], levels, &[]);
        let mut changes = vec![];
        let mut last = None;
        for i in 0..2500 {
            m.run(16_000);
            let d = m.drives()[13];
            if Some(d) != last {
                changes.push((i, d));
                last = Some(d);
            }
        }
        println!("err={:?} ms={} changes={:?}", m.error, m.millis(), changes);
        println!("pin9={:?}", m.drives()[9]);
        println!("serial={:?}", m.serial_text());
        assert!(m.error.is_none());
    }
}
