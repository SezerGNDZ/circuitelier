//! `circuitelier --mcp`: a stdio MCP server for clients that start their servers as a
//! command (Claude Desktop, Cursor, ...).
//!
//! It does not simulate anything itself: it starts the Circuitelier window if it is not
//! running yet, then forwards each JSON-RPC message from stdin to the app's HTTP endpoint
//! (`http://127.0.0.1:<port>/mcp`) and writes the answer to stdout. That way the AI and the
//! user always look at the same circuit.

use std::io::{BufRead, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

pub fn port() -> u16 {
    ["CIRCUITELIER_MCP_PORT", "DEVRE_MCP_PORT"]
        .iter()
        .find_map(|k| std::env::var(k).ok().and_then(|v| v.trim().parse().ok()))
        .unwrap_or(7878)
}

fn addr() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port()))
}

fn app_up() -> bool {
    TcpStream::connect_timeout(&addr(), Duration::from_millis(300)).is_ok()
}

/// Starts the app window (without `--mcp`) and waits until its MCP endpoint answers.
fn ensure_app() -> Result<(), String> {
    if app_up() {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(exe);
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Our stdin/stdout are the MCP client's pipes. Windows would hand them down to the
        // window process, which would then keep them open after this bridge exits and the
        // client would wait forever. Make them non-inheritable first.
        unsafe extern "system" {
            fn GetStdHandle(n: u32) -> *mut core::ffi::c_void;
            fn SetHandleInformation(h: *mut core::ffi::c_void, mask: u32, flags: u32) -> i32;
        }
        for n in [-10i32 as u32, -11i32 as u32, -12i32 as u32] {
            unsafe {
                let h = GetStdHandle(n);
                if !h.is_null() && h as isize != -1 {
                    SetHandleInformation(h, 1, 0); // HANDLE_FLAG_INHERIT off
                }
            }
        }
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: the window outlives the bridge.
        cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    cmd.spawn().map_err(|e| format!("could not start Circuitelier: {e}"))?;
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(30) {
        if app_up() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(format!("Circuitelier did not open its MCP port {} in 30 s", port()))
}

/// One HTTP POST to the app. Returns the response body (empty for notifications).
fn post(body: &str) -> Result<String, String> {
    let mut s = TcpStream::connect_timeout(&addr(), Duration::from_secs(3)).map_err(|e| e.to_string())?;
    // Long tool calls (compiling an Arduino sketch) can take a while.
    s.set_read_timeout(Some(Duration::from_secs(600))).ok();
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        port(),
        body.len(),
        body
    );
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&raw);
    let (head, rest) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}: {}", rest.trim()));
    }
    let len = head
        .lines()
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("content-length")).map(|(_, v)| v.trim().parse::<usize>().unwrap_or(0)));
    Ok(match len {
        Some(n) => rest.as_bytes().get(..n).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_else(|| rest.to_string()),
        None => rest.to_string(),
    })
}

fn error_reply(line: &str, msg: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let id = v.get("id")?.clone();
    Some(serde_json::json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": msg}}).to_string())
}

/// Runs the stdio bridge until stdin closes.
pub fn run() {
    let started = ensure_app();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        // The window may have been closed in the meantime: open it again.
        let res = match (&started, app_up()) {
            (_, true) => post(&line),
            _ => ensure_app().and_then(|_| post(&line)),
        };
        let reply = match res {
            Ok(body) if body.trim().is_empty() => None,
            Ok(body) => Some(body.trim().to_string()),
            Err(e) => error_reply(&line, &format!("Circuitelier is not reachable: {e}")),
        };
        if let Some(r) = reply {
            if writeln!(out, "{r}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}
