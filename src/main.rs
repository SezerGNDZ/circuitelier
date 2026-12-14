#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod appicon;
mod arduino;
mod bridge;
mod asm;
mod audio;
mod autolayout;
mod avr;
mod check;
mod elec;
mod engine;
mod font;
mod icons;
mod mcp;
mod router;
mod screen;
mod library;
mod model;
mod modules;
mod retro;
mod sim;
mod ui;

use std::sync::{Arc, Mutex};

fn main() -> eframe::Result<()> {
    // `circuitelier --mcp`: stdio MCP server for Claude Desktop and similar clients.
    if std::env::args().skip(1).any(|a| a == "--mcp" || a == "--stdio") {
        bridge::run();
        return Ok(());
    }
    // `circuitelier --zex <program.com> <output.txt>`: Z80 instruction set test (developer tool)
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 4 && args[1] == "--zex" {
        retro::zex_main(&args[2], &args[3]);
        return Ok(());
    }
    // `circuitelier --script <calls.json>`: runs MCP tool calls on an empty project without the
    // window (nothing is saved) and prints the results (developer tool)
    if args.len() >= 3 && args[1] == "--script" {
        mcp::run_script(&args[2]);
        return Ok(());
    }
    i18n::init();
    let core = Arc::new(Mutex::new(engine::Core::new()));
    mcp::start(core.clone());
    let (icon, w, h) = appicon::rgba();

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([800.0, 500.0])
            .with_title("Circuitelier")
            .with_icon(eframe::egui::IconData { rgba: icon, width: w, height: h }),
        ..Default::default()
    };
    eframe::run_native(
        "Circuitelier",
        options,
        Box::new(move |_cc| Ok(Box::new(ui::App::new(core)))),
    )
}
