//! "Connect an AI" window: step-by-step MCP setup for Claude Code, Claude Desktop and other
//! clients, plus a check of the Arduino compiler.

use super::*;
use crate::i18n::t;
use std::path::PathBuf;

#[derive(Default)]
pub struct ConnectState {
    pub open: bool,
    /// Result of the last automatic setup: (ok, message)
    pub msg: Option<(bool, String)>,
    /// Arduino compiler path (looked up once per opening)
    pub cli: Option<Option<PathBuf>>,
    pub claude_cli: Option<Option<PathBuf>>,
}

fn mcp_url() -> String {
    format!("http://127.0.0.1:{}/mcp", crate::bridge::port())
}

fn exe_path() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "circuitelier.exe".into())
}

pub fn claude_code_cmd() -> String {
    format!("claude mcp add --transport http circuitelier {}", mcp_url())
}

/// Finds the `claude` command (Claude Code CLI) on PATH.
fn find_claude() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in ["claude.exe", "claude.cmd", "claude"] {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Claude Desktop's config file (the classic installer and the Microsoft Store version).
fn desktop_config_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(app) = std::env::var_os("APPDATA") {
        v.push(PathBuf::from(app).join("Claude").join("claude_desktop_config.json"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        if let Ok(rd) = std::fs::read_dir(PathBuf::from(local).join("Packages")) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with("Claude_") {
                    v.push(e.path().join("LocalCache").join("Roaming").join("Claude").join("claude_desktop_config.json"));
                }
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        v.push(PathBuf::from(&home).join("Library/Application Support/Claude/claude_desktop_config.json"));
        v.push(PathBuf::from(home).join(".config/Claude/claude_desktop_config.json"));
    }
    v
}

pub fn desktop_snippet() -> String {
    let entry = serde_json::json!({"mcpServers": {"circuitelier": {"command": exe_path(), "args": ["--mcp"]}}});
    serde_json::to_string_pretty(&entry).unwrap_or_default()
}

/// Adds Circuitelier to Claude Desktop's config, keeping everything else (a backup is written first).
fn add_to_desktop() -> Result<PathBuf, String> {
    let paths = desktop_config_paths();
    // prefer a config that exists, else the folder of an installed Claude Desktop
    let path = paths
        .iter()
        .find(|p| p.is_file())
        .or_else(|| paths.iter().find(|p| p.parent().is_some_and(|d| d.is_dir())))
        .cloned()
        .ok_or_else(|| t("Claude Desktop does not seem to be installed (no settings folder found).").to_string())?;
    let mut cfg: serde_json::Value = match std::fs::read_to_string(&path) {
        Ok(s) if !s.trim().is_empty() => serde_json::from_str(&s).map_err(|e| tf!("Could not read {file}: {e}", file = path.display().to_string(), e = e.to_string()))?,
        _ => serde_json::json!({}),
    };
    if !cfg.is_object() {
        return Err(tf!("Could not read {file}: {e}", file = path.display().to_string(), e = "not a JSON object"));
    }
    if path.is_file() {
        let _ = std::fs::copy(&path, path.with_extension("json.bak"));
    }
    let servers = cfg.as_object_mut().unwrap().entry("mcpServers").or_insert_with(|| serde_json::json!({}));
    if !servers.is_object() {
        *servers = serde_json::json!({});
    }
    servers.as_object_mut().unwrap().insert("circuitelier".into(), serde_json::json!({"command": exe_path(), "args": ["--mcp"]}));
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&cfg).unwrap_or_default()).map_err(|e| e.to_string())?;
    Ok(path)
}

fn run_claude_add(claude: &std::path::Path) -> Result<String, String> {
    let mut cmd = std::process::Command::new(claude);
    cmd.args(["mcp", "add", "--transport", "http", "--scope", "user", "circuitelier", &mcp_url()]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)).trim().to_string();
    if out.status.success() || text.contains("already exists") {
        Ok(text)
    } else {
        Err(text)
    }
}

fn step(ui: &mut egui::Ui, n: &str, text: &str) {
    ui.horizontal_wrapped(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 9.0, theme::accent());
        ui.painter().text(r.center(), Align2::CENTER_CENTER, n, FontId::proportional(12.0), Color32::WHITE);
        ui.label(text);
    });
}

fn code_line(ui: &mut egui::Ui, text: &str) -> bool {
    let mut copied = false;
    ui.horizontal(|ui| {
        egui::Frame::none().fill(ui.visuals().code_bg_color).rounding(6.0).inner_margin(egui::Margin::symmetric(8.0, 5.0)).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 80.0);
            ui.add(egui::Label::new(RichText::new(text).monospace()).wrap());
        });
        if ui.button(t("Copy")).clicked() {
            ui.ctx().copy_text(text.to_string());
            copied = true;
        }
    });
    copied
}

impl App {
    pub(super) fn connect_ui(&mut self, ctx: &egui::Context, core: &Core) {
        if !self.connect.open {
            return;
        }
        if self.connect.cli.is_none() {
            self.connect.cli = Some(crate::arduino::find_cli());
            self.connect.claude_cli = Some(find_claude());
        }
        let mut open = true;
        egui::Window::new(t("Connect an AI"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(620.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() - 160.0).show(ui, |ui| {
                    ui.label(t("Circuitelier has a built-in MCP server. An AI assistant connected to it can place parts, wire them, write and upload Arduino code and test the circuit while you watch."));
                    ui.add_space(4.0);
                    let running = core.mcp_status.contains("http");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(if running { "●" } else { "●" }).color(if running { theme::ok() } else { theme::err() }));
                        ui.label(RichText::new(&core.mcp_status).monospace().small());
                    });

                    section(ui, t("CLAUDE CODE"));
                    let claude = self.connect.claude_cli.clone().flatten();
                    match &claude {
                        Some(p) => {
                            ui.label(tf!("Claude Code was found: {path}", path = p.display().to_string()));
                            if ui.button(t("Connect Claude Code")).on_hover_text(t("Runs the command below for you (for all your projects)")).clicked() {
                                self.connect.msg = Some(match run_claude_add(p) {
                                    Ok(out) => (true, tf!("Done. Start a new Claude Code session and ask it to build something. {out}", out)),
                                    Err(e) => (false, tf!("The command failed: {e}", e)),
                                });
                            }
                            ui.label(RichText::new(t("Or run it yourself in a terminal:")).small().color(theme::weak()));
                        }
                        None => {
                            step(ui, "1", t("Install Claude Code (claude.com/claude-code)."));
                            step(ui, "2", t("Keep Circuitelier open and run this once in a terminal:"));
                        }
                    }
                    code_line(ui, &claude_code_cmd());

                    section(ui, t("CLAUDE DESKTOP"));
                    step(ui, "1", t("Click the button: Circuitelier is added to Claude Desktop's settings (a backup is kept)."));
                    if ui.button(t("Add to Claude Desktop")).clicked() {
                        self.connect.msg = Some(match add_to_desktop() {
                            Ok(p) => (true, tf!("Added to {file}. Quit Claude Desktop completely (also from the tray) and open it again.", file = p.display().to_string())),
                            Err(e) => (false, e),
                        });
                    }
                    step(ui, "2", t("Restart Claude Desktop. Circuitelier opens by itself when Claude needs it."));
                    egui::CollapsingHeader::new(t("Edit the settings by hand")).id_salt("desk_manual").show(ui, |ui| {
                        ui.label(RichText::new(t("Settings > Developer > Edit Config, then add:")).small());
                        code_line(ui, &desktop_snippet());
                    });

                    section(ui, t("OTHER APPS (CURSOR, VS CODE, ...)"));
                    ui.label(t("Apps that support HTTP (Streamable HTTP) servers:"));
                    code_line(ui, &mcp_url());
                    ui.label(t("Apps that start servers as a command:"));
                    code_line(ui, &format!("\"{}\" --mcp", exe_path()));

                    if let Some((ok, m)) = &self.connect.msg {
                        ui.add_space(6.0);
                        let col = if *ok { theme::ok() } else { theme::err() };
                        egui::Frame::none().fill(col.gamma_multiply(0.12)).rounding(6.0).inner_margin(8.0).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(RichText::new(m).color(col));
                        });
                    }

                    section(ui, t("TRY ASKING"));
                    for p in [
                        t("Build a 4-bit counter and test it with a truth table."),
                        t("Make a fan that a button turns on and off; a potentiometer sets the speed and an LCD shows the state."),
                        t("Design a traffic light on a breadboard with an Arduino and check the circuit before I build it."),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label("›");
                            ui.label(RichText::new(p).italics());
                        });
                    }

                    section(ui, t("ARDUINO COMPILER"));
                    match self.connect.cli.clone().flatten() {
                        Some(p) => {
                            ui.label(RichText::new(tf!("Found: {path}", path = p.display().to_string())).color(theme::ok()));
                        }
                        None => {
                            ui.label(RichText::new(t("Not found. The simulator works without it, but to compile your own Arduino code install the Arduino IDE 2 (arduino.cc/en/software) or arduino-cli with the 'arduino:avr' core.")).color(theme::warn()));
                            if ui.button(t("Check again")).clicked() {
                                self.connect.cli = None;
                            }
                        }
                    }
                });
            });
        if !open {
            self.connect.open = false;
            self.connect.cli = None;
        }
    }
}
