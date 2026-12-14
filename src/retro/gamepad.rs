//! The Gamepad part's buttons: an Xbox controller (XInput, built into Windows), the keyboard
//! while playing, and buttons pressed by the AI over MCP.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;

pub const UP: u32 = 1 << 0;
pub const DOWN: u32 = 1 << 1;
pub const LEFT: u32 = 1 << 2;
pub const RIGHT: u32 = 1 << 3;
pub const A: u32 = 1 << 4;
pub const B: u32 = 1 << 5;
pub const X: u32 = 1 << 6;
pub const Y: u32 = 1 << 7;
pub const START: u32 = 1 << 8;
pub const BACK: u32 = 1 << 9;

/// Button names in output-pin order.
pub const NAMES: [&str; 10] = ["UP", "DOWN", "LEFT", "RIGHT", "A", "B", "X", "Y", "START", "BACK"];

static PAD: AtomicU32 = AtomicU32::new(0);
static KEYS: AtomicU32 = AtomicU32::new(0);
static AI: AtomicU32 = AtomicU32::new(0);
static CONNECTED: AtomicBool = AtomicBool::new(false);

/// Buttons held right now (bit mask).
pub fn buttons() -> u32 {
    start();
    PAD.load(Ordering::Relaxed) | KEYS.load(Ordering::Relaxed) | AI.load(Ordering::Relaxed)
}

/// Is an Xbox controller connected?
pub fn connected() -> bool {
    start();
    CONNECTED.load(Ordering::Relaxed)
}

pub fn set_keyboard(mask: u32) {
    KEYS.store(mask, Ordering::Relaxed);
}

/// Buttons held by the AI (set_inputs), until changed.
pub fn set_ai(mask: u32) {
    AI.store(mask, Ordering::Relaxed);
}

/// "RIGHT,A" -> mask.
pub fn parse(s: &str) -> Result<u32, String> {
    let mut m = 0;
    for w in s.split(|c: char| c == ',' || c == '+' || c.is_whitespace()).filter(|w| !w.is_empty()) {
        let w = w.to_ascii_uppercase();
        match NAMES.iter().position(|n| *n == w) {
            Some(i) => m |= 1 << i,
            None => return Err(format!("unknown gamepad button '{w}' (use {})", NAMES.join(", "))),
        }
    }
    Ok(m)
}

#[repr(C)]
#[derive(Default)]
struct XState {
    packet: u32,
    buttons: u16,
    lt: u8,
    rt: u8,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
}

type GetState = unsafe extern "system" fn(u32, *mut XState) -> u32;

unsafe extern "system" {
    fn LoadLibraryA(name: *const u8) -> *mut std::ffi::c_void;
    fn GetProcAddress(module: *mut std::ffi::c_void, name: *const u8) -> *mut std::ffi::c_void;
}

fn load() -> Option<GetState> {
    for dll in [&b"xinput1_4.dll\0"[..], b"xinput1_3.dll\0", b"xinput9_1_0.dll\0"] {
        // SAFETY: plain Win32 calls with NUL-terminated names; the function pointer has the
        // documented XInputGetState signature.
        unsafe {
            let h = LoadLibraryA(dll.as_ptr());
            if h.is_null() {
                continue;
            }
            let f = GetProcAddress(h, b"XInputGetState\0".as_ptr());
            if !f.is_null() {
                return Some(std::mem::transmute::<*mut std::ffi::c_void, GetState>(f));
            }
        }
    }
    None
}

/// Starts the polling thread (once).
fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new().name("gamepad".into()).spawn(|| {
            let Some(get) = load() else { return };
            let mut idle = 0u32;
            loop {
                let mut found = false;
                for user in 0..4 {
                    let mut st = XState::default();
                    // SAFETY: `st` is a valid XINPUT_STATE-sized buffer.
                    if unsafe { get(user, &mut st) } != 0 {
                        continue;
                    }
                    found = true;
                    let b = st.buttons;
                    let dead = 9000;
                    let mut m = 0;
                    if b & 0x0001 != 0 || st.ly > dead {
                        m |= UP;
                    }
                    if b & 0x0002 != 0 || st.ly < -dead {
                        m |= DOWN;
                    }
                    if b & 0x0004 != 0 || st.lx < -dead {
                        m |= LEFT;
                    }
                    if b & 0x0008 != 0 || st.lx > dead {
                        m |= RIGHT;
                    }
                    if b & 0x0010 != 0 {
                        m |= START;
                    }
                    if b & 0x0020 != 0 {
                        m |= BACK;
                    }
                    if b & 0x1000 != 0 {
                        m |= A;
                    }
                    if b & 0x2000 != 0 {
                        m |= B;
                    }
                    if b & 0x4000 != 0 {
                        m |= X;
                    }
                    if b & 0x8000 != 0 {
                        m |= Y;
                    }
                    PAD.store(m, Ordering::Relaxed);
                    break;
                }
                CONNECTED.store(found, Ordering::Relaxed);
                if !found {
                    PAD.store(0, Ordering::Relaxed);
                    idle += 1;
                } else {
                    idle = 0;
                }
                // look for a newly plugged-in controller less often
                std::thread::sleep(std::time::Duration::from_millis(if idle > 10 { 500 } else { 4 }));
            }
        });
    });
}
