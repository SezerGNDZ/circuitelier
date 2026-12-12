//! Real sound from the speakers. A buzzer wired to an Arduino pin plays the pin's real waveform
//! (every on/off moment in the simulation); a buzzer driven any other way plays the measured frequency.
//! Uses Windows' built-in audio API (winmm, waveOut); no extra library needed.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

const RATE: u32 = 44_100;
const MAX_VOICES: usize = 8;

#[derive(Default)]
struct Shared {
    /// Sounds playing: (frequency Hz, loudness 0..1)
    tones: Vec<(f32, f32)>,
    /// Waveform from the simulation (0..1), played in order.
    pcm: VecDeque<f32>,
    /// Some is buffered first so playback doesn't stutter.
    playing: bool,
    muted: bool,
    volume: f32,
}

/// Samples buffered before playback starts (~70 ms): the sound doesn't break up even if simulation steps arrive unevenly.
const PREBUF: usize = 3_100;
/// If more delay than this builds up, the oldest is dropped (~0.4 s).
const MAXBUF: usize = 17_600;

pub struct Audio {
    shared: Arc<Mutex<Shared>>,
    pub available: bool,
}

impl Audio {
    pub fn start() -> Audio {
        let shared = Arc::new(Mutex::new(Shared { volume: 0.6, ..Default::default() }));
        let available = backend::spawn(shared.clone());
        Audio { shared, available }
    }

    pub fn set_tones(&self, tones: Vec<(f32, f32)>) {
        if let Ok(mut s) = self.shared.lock() {
            s.tones = tones;
        }
    }

    /// Queues the sound samples produced by the simulation.
    pub fn push_pcm(&self, samples: &[f32]) {
        if let Ok(mut s) = self.shared.lock() {
            s.pcm.extend(samples.iter().copied());
            if s.pcm.len() > MAXBUF {
                let d = s.pcm.len() - PREBUF;
                s.pcm.drain(..d);
            }
        }
    }

    pub fn muted(&self) -> bool {
        self.shared.lock().map(|s| s.muted).unwrap_or(true)
    }

    pub fn set_muted(&self, m: bool) {
        if let Ok(mut s) = self.shared.lock() {
            s.muted = m;
        }
    }

    pub fn volume(&self) -> f32 {
        self.shared.lock().map(|s| s.volume).unwrap_or(0.5)
    }

    pub fn set_volume(&self, v: f32) {
        if let Ok(mut s) = self.shared.lock() {
            s.volume = v.clamp(0.0, 1.0);
        }
    }
}

/// Sound generator: a square wave per sound (the way a piezo buzzer is driven), faded in and out
/// softly to avoid clicks, then passed through a gentle low-pass filter.
struct Synth {
    phase: [f32; MAX_VOICES],
    freq: [f32; MAX_VOICES],
    amp: [f32; MAX_VOICES],
    lp: f32,
    dc_x: f32,
    dc_y: f32,
}

impl Synth {
    fn new() -> Synth {
        Synth { phase: [0.0; MAX_VOICES], freq: [0.0; MAX_VOICES], amp: [0.0; MAX_VOICES], lp: 0.0, dc_x: 0.0, dc_y: 0.0 }
    }

    fn fill(&mut self, out: &mut [i16], shared: &Mutex<Shared>) {
        let (tones, gain, wave) = match shared.lock() {
            Ok(mut s) => {
                if !s.playing && s.pcm.len() >= PREBUF {
                    s.playing = true;
                }
                let mut w: Vec<f32> = Vec::new();
                if s.playing {
                    let n = out.len().min(s.pcm.len());
                    w.extend(s.pcm.drain(..n));
                    if s.pcm.is_empty() {
                        s.playing = false;
                    }
                }
                (s.tones.clone(), if s.muted { 0.0 } else { s.volume * s.volume * 0.6 }, w)
            }
            Err(_) => (Vec::new(), 0.0, Vec::new()),
        };
        let mut target = [0.0f32; MAX_VOICES];
        for (i, &(f, a)) in tones.iter().take(MAX_VOICES).enumerate() {
            if f > 20.0 {
                self.freq[i] = f.min(15_000.0);
                target[i] = a.clamp(0.0, 1.0);
            }
        }
        let ramp = 1.0 / (RATE as f32 * 0.004); // 4 ms
        let k = 0.45; // low-pass (~6 kHz)
        for (idx, s) in out.iter_mut().enumerate() {
            // the pin's waveform: a high-pass that removes DC (a piezo is silent at a steady voltage)
            let w = wave.get(idx).copied().unwrap_or(self.dc_x);
            self.dc_y = w - self.dc_x + 0.995 * self.dc_y;
            self.dc_x = w;
            let mut x = self.dc_y * 2.0;
            for v in 0..MAX_VOICES {
                let d = target[v] - self.amp[v];
                self.amp[v] += d.clamp(-ramp, ramp);
                if self.amp[v] <= 0.0 && target[v] == 0.0 {
                    continue;
                }
                let dt = self.freq[v] / RATE as f32;
                self.phase[v] = (self.phase[v] + dt).fract();
                let p = self.phase[v];
                // band-limited square wave (PolyBLEP): no harshness on high notes
                let mut sq = if p < 0.5 { 1.0 } else { -1.0 };
                sq += blep(p, dt);
                sq -= blep((p + 0.5).fract(), dt);
                x += sq * self.amp[v];
            }
            self.lp += (x - self.lp) * k;
            // soft limiter: avoid hard clipping when several buzzers overlap
            *s = ((self.lp * gain).tanh() * 32767.0) as i16;
        }
    }
}

fn blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        0.0
    } else if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

#[cfg(windows)]
mod backend {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    struct WaveFormatEx {
        format_tag: u16,
        channels: u16,
        samples_per_sec: u32,
        avg_bytes_per_sec: u32,
        block_align: u16,
        bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        data: *mut i8,
        buffer_length: u32,
        bytes_recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut WaveHdr,
        reserved: usize,
    }

    const WHDR_DONE: u32 = 1;
    const WAVE_MAPPER: u32 = u32::MAX;

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveOutOpen(h: *mut *mut c_void, dev: u32, fmt: *const WaveFormatEx, cb: usize, inst: usize, flags: u32) -> u32;
        fn waveOutPrepareHeader(h: *mut c_void, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutWrite(h: *mut c_void, hdr: *mut WaveHdr, size: u32) -> u32;
    }

    const BUFS: usize = 4;
    const LEN: usize = 512; // 11.6 ms: total latency ~45 ms

    pub fn spawn(shared: Arc<Mutex<Shared>>) -> bool {
        let fmt = WaveFormatEx {
            format_tag: 1,
            channels: 1,
            samples_per_sec: RATE,
            avg_bytes_per_sec: RATE * 2,
            block_align: 2,
            bits_per_sample: 16,
            cb_size: 0,
        };
        let mut h: *mut c_void = std::ptr::null_mut();
        // SAFETY: fmt and h are valid for the duration of this call; no callback is used.
        let r = unsafe { waveOutOpen(&mut h, WAVE_MAPPER, &fmt, 0, 0, 0) };
        if r != 0 || h.is_null() {
            return false;
        }
        let h = h as usize;
        std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let h = h as *mut c_void;
                let mut synth = Synth::new();
                let mut data: Vec<Box<[i16; LEN]>> = (0..BUFS).map(|_| Box::new([0i16; LEN])).collect();
                let mut hdrs: Vec<Box<WaveHdr>> = data
                    .iter_mut()
                    .map(|d| {
                        Box::new(WaveHdr {
                            data: d.as_mut_ptr() as *mut i8,
                            buffer_length: (LEN * 2) as u32,
                            bytes_recorded: 0,
                            user: 0,
                            flags: 0,
                            loops: 0,
                            next: std::ptr::null_mut(),
                            reserved: 0,
                        })
                    })
                    .collect();
                let size = std::mem::size_of::<WaveHdr>() as u32;
                for i in 0..BUFS {
                    synth.fill(&mut data[i][..], &shared);
                    // SAFETY: the header and data boxes live for the whole thread and never move.
                    unsafe {
                        waveOutPrepareHeader(h, &mut *hdrs[i], size);
                        waveOutWrite(h, &mut *hdrs[i], size);
                    }
                }
                // for testing: if DEVRE_AUDIO_DUMP=file, the played sound is also written there as raw 16-bit
                let mut dump = std::env::var_os("DEVRE_AUDIO_DUMP").and_then(|p| std::fs::File::create(p).ok());
                let mut i = 0;
                loop {
                    // SAFETY: the audio driver changes the flags field; it is read as volatile.
                    let done = unsafe { std::ptr::read_volatile(&hdrs[i].flags) } & WHDR_DONE != 0;
                    if !done {
                        std::thread::sleep(std::time::Duration::from_millis(2));
                        continue;
                    }
                    synth.fill(&mut data[i][..], &shared);
                    if let Some(f) = dump.as_mut() {
                        use std::io::Write;
                        let bytes: Vec<u8> = data[i].iter().flat_map(|x| x.to_le_bytes()).collect();
                        let _ = f.write_all(&bytes);
                    }
                    // SAFETY: the buffer came back from the driver (WHDR_DONE) and can be sent again.
                    unsafe {
                        waveOutWrite(h, &mut *hdrs[i], size);
                    }
                    i = (i + 1) % BUFS;
                }
            })
            .is_ok()
    }
}

#[cfg(not(windows))]
mod backend {
    use super::*;
    pub fn spawn(_shared: Arc<Mutex<Shared>>) -> bool {
        false
    }
}
