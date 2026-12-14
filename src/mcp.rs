//! MCP server (Streamable HTTP, localhost only).
//!
//! While the app is open it listens on http://127.0.0.1:7878/mcp. Through it an AI builds
//! the circuit, wires it, runs the simulation and reads the results; the user sees every
//! change live on screen.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::engine::Core;
use crate::model::*;

pub const DEFAULT_PORT: u16 = 7878;

const INSTRUCTIONS: &str = "Circuitelier: a visual digital-logic circuit sandbox running on the user's screen. \
Everything you do appears live in the user's window, so lay circuits out neatly.\n\
Model: grid coordinates (x right, y down); a component's (x,y) is its top-left corner. Inputs are on the left edge, outputs on the right edge. \
Typical sizes: 1-input parts 2x2, 2-input gates 3x3, leave ~3 grid units between parts horizontally. \
Pins are referenced as \"<component id or build ref>.<pin name>\", e.g. \"12.Q\" or \"a.A\". \
Multi-bit pins are numbered from the least significant bit (D0/A0/Q0 = bit 0). \
Clocked parts (flip-flops, registers, counter, shift register, RAM, random) act on the rising edge of CLK; drive CLK from a clock, button or switch and toggle it with simulate. \
Signals are 0/1. Several outputs on one net act as wired-OR. Every primitive has 1 tick delay, so feedback loops (latches, oscillators) work; use simulate/truth_table which run until the circuit settles. \
Custom components: new_component creates an empty sub-circuit and opens it; place pin_in/pin_out parts in it (their labels become the pin names, ordered top-to-bottom by y), then open_circuit back to main and place it with type \"custom\" and def=<name>. \
In the active (opened) circuit, pin_in parts act like switches, so you can test a component on its own. \
Prefer the build tool to create many parts and wires in one call. Verify designs with truth_table before telling the user they work.\n\
LANGUAGE: name projects, blocks, labels, code comments and Serial text in the user's language (the language the user writes to you in).\n\
PROJECTS: everything is saved automatically into the user's projects (My projects) about a second after each change. Start a new design with new_project and a short name in the user's language (e.g. 'Smart Planter') instead of clear_circuit (clear_circuit also starts an unnamed new project). list_projects / open_project reopen earlier work and examples. \
BLOCKS: the user's block library (My blocks) holds reusable groups of parts. Check list_blocks for something that fits before building it again; add_block places one and rewires it to the same Arduino pins. When you build something reusable (a sensor stage, a driver, a display hookup), offer to keep it with save_block.\n\
ARDUINO PROJECT WORKFLOW (the user builds these for real, so follow it): \
0) new_project with a name. \
1) add_module for each standard block (led, button, potentiometer, ldr, buzzer, servo, rgb_led, dc_motor, seven_segment, keypad, lcd_i2c, oled, lcd_16x2): it wires the block correctly (resistors, pull-ups, transistor + diode, I2C pins, LCD contrast), picks free suitable pins and returns code snippets. Give each a distinct label. For other parts use build WITHOUT x/y so they are laid out automatically. \
2) Merge the modules' includes / globals / setup / loop into ONE sketch (use millis() instead of long delay() when several things must run at once) and upload_sketch. \
3) check_circuit, fix every error and every warning you cannot justify, and run it again. \
4) set_running and verify with readings, serial and screen contents. \
5) Tell the user which pin each part uses so they can wire it. auto_layout tidies a messy circuit at any time.\n\
ELECTRICAL LAYER (real current, the electrical category in list_component_types): battery (+,- ; volts), e_switch, e_button, bulb, resistor (ohms), led_e (A anode, K cathode; burns above 60 mA, use a resistor), diode, relay (coil K1,K2 ; contact COM-NO closes when coil current > 20 mA), voltmeter, ammeter, probe (+,- -> logic Q when > 2.5 V), logic_switch (logic G closes terminals 1-2). \
Electrical terminals are undirected; current only flows around a CLOSED loop back to the battery's - terminal. Solved with Ohm/Kirchhoff (DC). Electrical terminals cannot be wired to logic pins directly: use probe / logic_switch as bridges. \
Electrical parts are 4x2 (relay 4x4) with terminals at the left and right middle; 'rot' (0-3) rotates them 90° clockwise. Set volts/ohms with 'param'. get_circuit returns each part's 'reading' (volts, amps, brightness, burnt) and 'short_circuit'.\n\
ARDUINO UNO (type arduino_uno, 17x10, not rotatable): an emulated ATmega328P at 16 MHz that runs real compiled programs (digitalWrite/Read, analogWrite PWM on 3,5,6,9,10,11, analogRead A0-A5, millis/delay, Serial, interrupts). \
Electrical terminals: digital D0-D13 and GND on the top edge, 3V3, 5V, GND2 and A0-A5 on the bottom edge. Its pins are electrical: an OUTPUT pin is a 5 V (or 0 V) source with ~25 ohm internal resistance relative to GND, INPUT_PULLUP is 35 kohm to 5 V, inputs read the voltage (>3 V = HIGH, <1.5 V = LOW). \
Always close the loop back to the Arduino's GND (e.g. D13 -> resistor -> led_e A, led_e K -> GND). A pin delivering more than 40 mA is flagged as overload. \
Program it with upload_sketch (Arduino C++, or language 'asm' for pure AVR assembly with a global 'main' label; PORTB/DDRB/... are I/O addresses usable with sbi/cbi/out). \
The Arduino runs in real time: one tick = 1/ticks_per_second seconds (default 20 tick/s, so simulate ticks=20 is one second). Read Serial output with the serial tool.\n\
MORE ELECTRICAL PARTS: potentiometer (terminals 1, W, 2; 4x3, W wiper at the bottom middle; param = total ohms, default 10k; set_inputs value 0-100 = wiper position: 100 puts W at terminal 1, 0 at terminal 2, so with 1 on 5V and 2 on GND, W = value% of 5 V). \
ldr (light sensor, 2 terminals; set_inputs value 0-100 = light level; ~1 Mohm dark .. ~1 kohm bright, use it in a divider with a 10k resistor to an analog pin). \
rgb_led (common cathode: R, G, B anodes on the left, K on the right, 4x4; one resistor per color; reading rgb = brightness of each channel). \
seven_segment_e (real LED 7-segment, common cathode: a,b,c,d,e,f,g,dp on the left top to bottom, COM bottom right; 5x9; each segment is an LED, give each a ~220 ohm resistor; reading segments = lit segment letters). \
buzzer (+,- ; 150 ohm; sounds when current flows + to -; tone(pin, hz) from an Arduino pin wired to + directly or through a series resistor (100 ohm recommended, keeps the pin near 20 mA) gives that pitch; tone() drives only one pin at a time, for several simultaneous notes generate them in a timer interrupt (see examples/music-box.ino); reading sounding, hz). \
dc_motor (1,2 ; 20 ohm, needs ~200 mA for full speed, direction follows current; an Arduino pin cannot drive it: use npn_e; reading speed -1..1). \
servo (SIG, V+, GND on the left, 5x4; V+ to 5V, GND to GND, SIG wired directly to an Arduino pin; use the Servo library, myservo.write(deg); reading angle). \
breadboard (31x18, not rotatable): hole '<row><col>' with rows a-e and f-j, columns 1-30, sits at (x+col, y+row_y) where row_y a=4,b=5,c=6,d=7,e=8,f=10,g=11,h=12,i=13,j=14. \
Holes a-e of one column are connected, f-j of one column are connected, the middle channel separates them. Rails T+ (y+1), T- (y+2), B+ (y+16), B- (y+17) run along the whole board (holes T+1..T+30 etc). \
Any electrical terminal placed exactly on a hole is connected to it without a wire (plugging in). In build use \"at\": \"bb.a10\" to plug a part's first terminal into a hole (at_pin picks another terminal); a horizontal 4x2 part spans 4 columns, so with \"at\": \"bb.e10\" its other end lands in e14. \
Typical: put an LED across the channel or two columns, wire Arduino 5V to T+1 and GND to T-1, then jumper from rails/pins to holes with ordinary wires (e.g. 'u.D13' -> 'bb.a5'). get_circuit shows which pins share each strip ('plugged'). \
npn_e (NPN transistor: C top, B left, E bottom, 3x4, rotatable; beta 100; drive B through ~1 kohm from a pin, E to GND, load between supply and C; reading collector_amps, base_amps, state off/active/saturated). \
DISPLAYS (real chip emulation; work with the real Arduino libraries): \
lcd_16x2 (HD44780, 18x8, 16 pins along the top: VSS VDD V0 RS RW E D0-D7 A K; VSS GND, VDD 5V, RW GND (required: RW has an internal pull-up, left open the chip is in read mode and ignores writes), \
A to 5V through ~220 ohm and K GND for backlight (brightness follows the current, PWM works), V0 sets contrast: VDD-V0 should be ~4.0-4.5 V, so put V0 on a 10k potentiometer wiper (pot ends 5V/GND) or ~1k to GND; \
V0 open = nothing visible, V0 straight to GND = very dark, empty cells show as boxes; 4-bit wiring uses D4-D7 only, unconnected D/RS pins read 1 (internal pull-ups); \
#include <LiquidCrystal.h>, LiquidCrystal lcd(rs, e, d4, d5, d6, d7); lcd.begin(16, 2). The chip is emulated faithfully: before init the top row shows blocks; commands sent while it is busy (37 us, clear 1.52 ms) or in the first 15 ms after power-up are lost (garbage, nibble desync); \
wrong data wiring shows wrong characters from the real A00 character ROM (katakana, Greek); after lcd.createChar() call setCursor() or clear() before printing). \
lcd_i2c (16x2 with PCF8574 backpack, pins GND VCC SDA SCL on the left; SDA -> u.A4, SCL -> u.A5 (Uno I2C pins, required); address default 0x27, set with \"address\": \"0x3F\"; \
#include <LiquidCrystal_I2C.h>, LiquidCrystal_I2C lcd(0x27, 16, 2); lcd.init(); lcd.backlight(); contrast trimpot on the backpack: \"contrast\": 0-100, default 75). \
oled_ssd1306 (128x64 I2C OLED, 10x7, pins GND VCC SCL SDA on top; SCL -> u.A5, SDA -> u.A4; address 0x3C; \
#include <Adafruit_GFX.h> and <Adafruit_SSD1306.h>, Adafruit_SSD1306 oled(128, 64, &Wire, -1); oled.begin(SSD1306_SWITCHCAPVCC, 0x3C); clearDisplay, setTextSize, setTextColor(SSD1306_WHITE), setCursor, print/println, drawPixel/Line/Rect/fillRect/Circle/fillCircle/RoundRect/Triangle/Bitmap, then oled.display(); \
the app ships compatible versions of these two libraries and of Servo). Several I2C devices share A4/A5. \
keypad_4x4 (16-key membrane keypad, 7x11, 8 pins along the bottom: R1 R2 R3 R4 C1 C2 C3 C4 at x+0..x+7, y+11; keys 1 2 3 A / 4 5 6 B / 7 8 9 C / * 0 # D, a key joins its row wire to its column wire; \
wire the 8 pins to 8 Arduino pins, e.g. R1-R4 -> D9,D8,D7,D6 and C1-C4 -> D5,D4,D3,D2; #include <Keypad.h>, char keys[4][4] = {{'1','2','3','A'},{'4','5','6','B'},{'7','8','9','C'},{'*','0','#','D'}}; \
byte rowPins[4] = {9,8,7,6}, colPins[4] = {5,4,3,2}; Keypad kp = Keypad(makeKeymap(keys), rowPins, colPins, 4, 4); char k = kp.getKey(); (getKeys(), kp.key[i].kchar/kstate PRESSED/HOLD/RELEASED, isPressed('5') for held keys); \
press with update_component {\"id\": ..., \"keys\": \"5\"} (held until \"keys\": \"\"); the user presses with the computer keyboard (0-9, A-D, *, #) or the mouse; reading pressed). \
e_button can be bound to a computer key with \"keyboard_key\" (Space, Enter, ArrowUp/Down/Left/Right, letters) so the user can play games with the keyboard. \
The Arduino has a real 1 KB EEPROM (#include <EEPROM.h>: EEPROM.read/write/update/get/put, a write takes 3.4 ms). It survives reset, power-off and uploading new code, and it is saved in the project file automatically, like on a real chip, so use it for high scores and settings; a fresh chip reads 0xFF. get_circuit shows arduino.eeprom; update_component {erase_eeprom: true} wipes it. \
Buzzers are really heard through the computer speaker while the simulation runs (tone(pin, hz, ms), noTone; a steady current gives 2300 Hz). \
Readings (get_circuit / simulate outputs): LCDs give powered, display_on, backlight (0-1), contrast and contrast_volts, lines (2 strings of 16 chars; custom chars show as '?', ROM chars as katakana etc.), lost_commands; the OLED gives lit_pixels and image (16 rows of 64 chars, '#' = lit, each char 2x4 pixels); 'hint' appears if the screen got no commands.";

pub fn start(core: Arc<Mutex<Core>>) {
    // CIRCUITELIER_MCP_PORT first, the old DEVRE_MCP_PORT as a fallback.
    let port = ["CIRCUITELIER_MCP_PORT", "DEVRE_MCP_PORT"]
        .iter()
        .find_map(|k| std::env::var(k).ok().and_then(|s| s.parse::<u16>().ok()))
        .unwrap_or(DEFAULT_PORT);
    let addr = format!("127.0.0.1:{port}");
    match tiny_http::Server::http(&addr) {
        Ok(server) => {
            core.lock().unwrap().mcp_status = tf!("MCP ready: http://{addr}/mcp", addr);
            std::thread::spawn(move || {
                // Shared code called from MCP answers the AI in English.
                crate::i18n::force_english();
                for req in server.incoming_requests() {
                    handle_http(&core, req);
                }
            });
        }
        Err(e) => {
            core.lock().unwrap().mcp_status = tf!("Could not start MCP ({addr}): {e}", addr, e = e.to_string());
        }
    }
}

fn header(k: &str, v: &str) -> tiny_http::Header {
    tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

fn handle_http(core: &Arc<Mutex<Core>>, mut req: tiny_http::Request) {
    use tiny_http::{Method, Response};
    // DNS rebinding protection: allow local origins only.
    if let Some(o) = req.headers().iter().find(|h| h.field.equiv("Origin")) {
        let v = o.value.as_str();
        let ok = v == "null"
            || v.starts_with("http://localhost")
            || v.starts_with("http://127.0.0.1")
            || v.starts_with("http://[::1]");
        if !ok {
            let _ = req.respond(Response::from_string("forbidden origin").with_status_code(403));
            return;
        }
    }
    let path = req.url().split('?').next().unwrap_or("").to_string();
    if path != "/mcp" && path != "/" {
        let _ = req.respond(Response::from_string("not found").with_status_code(404));
        return;
    }
    match req.method() {
        Method::Post => {
            let mut body = String::new();
            if req.as_reader().read_to_string(&mut body).is_err() {
                let _ = req.respond(Response::from_string("bad body").with_status_code(400));
                return;
            }
            let out = match serde_json::from_str::<Value>(&body) {
                Ok(Value::Array(arr)) => {
                    let rs: Vec<Value> = arr.into_iter().filter_map(|m| handle_rpc(core, m)).collect();
                    if rs.is_empty() { None } else { Some(Value::Array(rs)) }
                }
                Ok(m) => handle_rpc(core, m),
                Err(e) => Some(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":format!("Parse error: {e}")}})),
            };
            let _ = match out {
                Some(v) => req.respond(
                    Response::from_string(v.to_string())
                        .with_header(header("Content-Type", "application/json")),
                ),
                None => req.respond(Response::empty(202)),
            };
        }
        Method::Delete => {
            let _ = req.respond(Response::empty(200));
        }
        _ => {
            let _ = req.respond(
                Response::from_string("method not allowed")
                    .with_status_code(405)
                    .with_header(header("Allow", "POST")),
            );
        }
    }
}

fn handle_rpc(core: &Arc<Mutex<Core>>, msg: Value) -> Option<Value> {
    let method = msg.get("method").and_then(|m| m.as_str())?.to_string();
    let id = msg.get("id").cloned()?; // notifications get no response
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let result: Result<Value, (i64, String)> = match method.as_str() {
        "initialize" => Ok(json!({
            "protocolVersion": params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("2025-06-18"),
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": "circuitelier", "version": env!("CARGO_PKG_VERSION")},
            "instructions": INSTRUCTIONS
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools_list() })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let r = call_tool(core, &name, &args);
            Ok(match r {
                Ok(text) => json!({"content": [{"type": "text", "text": text}], "isError": false}),
                Err(e) => json!({"content": [{"type": "text", "text": format!("Error: {e}")}], "isError": true}),
            })
        }
        "resources/list" => Ok(json!({"resources": []})),
        "prompts/list" => Ok(json!({"prompts": []})),
        _ => Err((-32601, format!("Method not found: {method}"))),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((code, m)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": m}}),
    })
}

fn tool(name: &str, desc: &str, props: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": desc,
        "inputSchema": {"type": "object", "properties": props, "required": required}
    })
}

fn tools_list() -> Vec<Value> {
    let comp_props = json!({
        "type": {"type": "string", "description": "Component type, see list_component_types (e.g. switch, lamp, and, nand, npn, clock, pin_in, pin_out, hex, custom)"},
        "x": {"type": "integer"},
        "y": {"type": "integer"},
        "def": {"type": "string", "description": "For type=custom: the custom component name"},
        "label": {"type": "string"},
        "period": {"type": "integer", "description": "For clock: ticks per half period"},
        "on": {"type": "boolean", "description": "Initial state for switch / pin_in"},
        "value": {"type": "integer", "description": "For hex_input: 0-15"},
        "delay": {"type": "integer", "description": "For delay: ticks 1-64"},
        "data": {"type": "string", "description": "For rom16x8: up to 16 hex bytes, address 0 first, e.g. \"1F 02 A3\""},
        "param": {"type": "number", "description": "Battery volts (default 9) or resistor ohms (default 220)"},
        "address": {"type": "string", "description": "I2C address of lcd_i2c (default \"0x27\") or oled_ssd1306 (default \"0x3C\")"},
        "keys": {"type": "string", "description": "keypad_4x4: keys held down, e.g. \"5\" or \"2A\"; \"\" releases all"},
        "keyboard_key": {"type": "string", "description": "e_button: computer key that presses it (Space, Enter, ArrowUp, A, Num1...); \"\" removes"},
        "contrast": {"type": "number", "description": "lcd_i2c: contrast trimpot position 0-100 (default 75)"},
        "erase_eeprom": {"type": "boolean", "description": "arduino_uno: erase its 1 KB EEPROM (all bytes 0xFF, like a new chip)"},
        "rot": {"type": "integer", "description": "Rotation 0-3 (90° clockwise steps) for electrical parts and gates"}
    });
    vec![
        tool("list_component_types", "List available primitive parts and the user's custom components, with their pin names.", json!({}), &[]),
        tool("get_circuit", "Get the currently opened circuit: components (with pin values), wires and simulation state.", json!({}), &[]),
        tool("add_component", "Place one component in the opened circuit (omit x/y to place it automatically). Returns its id and pins.", comp_props.clone(), &["type"]),
        tool("add_module", &format!("Add a ready-made, correctly wired Arduino building block and get its code. The parts are wired to the Arduino and placed automatically; pins are chosen automatically (free and suitable: PWM for servo/motor/RGB, A0-A3 for analog) unless given. Returns created ids, the pins used, notes (warnings) and code: includes / globals / setup / loop snippets and a complete example_sketch. Combine the snippets of several modules into one sketch, then upload_sketch. Use a distinct label per module (it also names the code variables). Modules:\n{}", crate::modules::MODULES.iter().map(|m| format!("- {}: {}{}", m.0, m.1, if m.2.is_empty() { String::new() } else { format!(" (pins: {})", m.2.join(", ")) })).collect::<Vec<_>>().join("\n")),
            json!({"module": {"type": "string"}, "arduino": {"description": "Arduino id or label (default: the only Arduino; one is created if there is none)"},
                   "pins": {"description": "Pin for one-pin modules (9, \"D9\", \"A0\") or an object by pin name, e.g. {\"r\": 9, \"g\": 10, \"b\": 11}; omit for automatic"},
                   "label": {"type": "string"}, "color": {"type": "string", "description": "led: red/green/blue/yellow"}, "address": {"type": "string", "description": "lcd_i2c / oled I2C address"}}), &["module"]),
        tool("auto_layout", "Re-arrange the opened circuit neatly: parts line up above/below the Arduino pins they are wired to (parts behind a resistor one row further out), parts with only power wires go beside the board, so wires stay short and do not cross. Parts plugged into a breadboard, the Arduino and breadboards stay where they are. Pass component_ids to arrange only those.",
            json!({"component_ids": {"type": "array", "items": {"type": "integer"}}}), &[]),
        tool("connect", "Connect two pins with a wire. Pins are \"<id>.<pin>\", e.g. \"3.Q\" -> \"7.A\".",
            json!({"from": {"type": "string"}, "to": {"type": "string"}}), &["from", "to"]),
        tool("build", "Create many components and wires in one call (atomic: nothing changes on error). Each component has a 'ref' name you can use in wires as \"<ref>.<pin>\"; existing component ids also work. Omit x/y and the parts are laid out automatically after wiring (recommended): aligned with the Arduino pins they connect to.",
            json!({
                "components": {"type": "array", "items": {"type": "object", "properties": {
                    "ref": {"type": "string"}, "type": {"type": "string"}, "x": {"type": "integer"}, "y": {"type": "integer"},
                    "def": {"type": "string"}, "label": {"type": "string"}, "period": {"type": "integer"}, "on": {"type": "boolean"},
                    "value": {"type": "integer"}, "delay": {"type": "integer"}, "data": {"type": "string"},
                    "param": {"type": "number"}, "address": {"type": "string"}, "keys": {"type": "string"}, "keyboard_key": {"type": "string"}, "contrast": {"type": "number"}, "erase_eeprom": {"type": "boolean"}, "rot": {"type": "integer"},
                    "at": {"type": "string", "description": "Plug into a breadboard: '<breadboard ref>.<hole>' e.g. 'bb.a10'. The part is placed so its first terminal (or at_pin) sits in that hole; x/y are then ignored."},
                    "at_pin": {"type": "string"}
                }, "required": ["type"]}},
                "wires": {"type": "array", "description": "List of {\"from\": \"a.Q\", \"to\": \"b.A\"} objects", "items": {"type": "object", "properties": {"from": {"type": "string"}, "to": {"type": "string"}}, "required": ["from", "to"]}}
            }), &[]),
        tool("remove", "Remove components (and their wires) and/or wires by id.",
            json!({"component_ids": {"type": "array", "items": {"type": "integer"}}, "wire_ids": {"type": "array", "items": {"type": "integer"}}}), &[]),
        tool("update_component", "Change a component's label, position, rotation, clock period, delay, hex_input value, LED color (value 0 red,1 green,2 blue,3 yellow), battery volts / resistor ohms (param) or ROM data.",
            json!({"id": {"type": "integer"}, "label": {"type": "string"}, "x": {"type": "integer"}, "y": {"type": "integer"}, "period": {"type": "integer"},
                   "delay": {"type": "integer"}, "value": {"type": "integer"}, "data": {"type": "string"}, "param": {"type": "number"}, "rot": {"type": "integer"}}), &["id"]),
        tool("set_inputs", "Set switches / buttons / pin_in / e_switch / e_button parts (0/1) and hex_input parts (0-15). Keys are component ids or labels. Does not advance time.",
            json!({"values": {"type": "object", "additionalProperties": {}}}), &["values"]),
        tool("simulate", "Advance the simulation. With 'ticks' runs exactly that many ticks; otherwise runs until the circuit settles (max_ticks, default 1000). Returns all outputs.",
            json!({"ticks": {"type": "integer"}, "max_ticks": {"type": "integer"}}), &[]),
        tool("truth_table", "Try every combination of the given inputs (ids or labels, max 12), let the circuit settle each time, and report the outputs. Inputs are restored afterwards. Outputs default to all lamps/pin_outs/hex displays.",
            json!({"inputs": {"type": "array", "items": {}}, "outputs": {"type": "array", "items": {}}, "max_ticks": {"type": "integer"}}), &["inputs"]),
        tool("set_running", "Start/pause the live simulation shown to the user and optionally set its speed.",
            json!({"running": {"type": "boolean"}, "ticks_per_second": {"type": "number"}}), &["running"]),
        tool("reset_simulation", "Reset all memory (latches, clocks) in the opened circuit to 0.", json!({}), &[]),
        tool("new_component", "Create a new custom component (an empty sub-circuit) and open it for editing.",
            json!({"name": {"type": "string"}, "description": {"type": "string"}}), &["name"]),
        tool("open_circuit", "Open a circuit for editing: a custom component name, or omit/\"main\" for the main circuit.",
            json!({"name": {"type": "string"}}), &[]),
        tool("list_circuits", "List the main circuit and all custom components with their interfaces.", json!({}), &[]),
        tool("delete_component_def", "Delete a custom component definition (must be unused).",
            json!({"name": {"type": "string"}}), &["name"]),
        tool("clear_circuit", "Remove everything from the opened circuit.", json!({}), &[]),
        tool("undo", "Undo the last edit.", json!({}), &[]),
        tool("check_circuit", "Design rule check of the main circuit, like an experienced maker reviewing it before it is built for real: LEDs without resistors, pins over 20/40 mA, floating button inputs (no INPUT_PULLUP), motors or servos powered from a pin, missing common ground with a battery, I2C on wrong pins or duplicate addresses, LCD V0/RW mistakes, unconnected pins, shorts. Runs one simulation tick first so currents are real (upload the sketch first for pin-mode checks). Returns issues with severity (error/warning/info), message and fix. Relay them to the user in the user's language. Run it after every build and fix all errors before telling the user the circuit is ready.", json!({}), &[]),
        tool("assemble", &("Assemble DA-4 assembly source and write it into a ROM (rom16x8) part. Returns the listing. The DA-4 CPU must be built from parts (or exist in the project) to run it. ISA:\n".to_string() + &crate::asm::isa_text()),
            json!({"rom": {"description": "ROM component id or label"}, "source": {"type": "string"}}), &["rom", "source"]),
        tool("upload_sketch", "Compile code for an Arduino Uno part with the user's installed arduino-cli and load it (the board restarts). language: 'cpp' (Arduino sketch with setup/loop, default) or 'asm' (pure AVR assembly, must define .global main). Returns the program size or compiler errors with line numbers. Takes a few seconds.",
            json!({"component": {"description": "Arduino component id or label"}, "code": {"type": "string"}, "language": {"type": "string", "enum": ["cpp", "asm"]}}), &["component", "code"]),
        tool("serial", "Arduino serial monitor: returns everything the board printed with Serial (and its uptime). Optionally send text to the board first (Serial.read), clear the log, or press the board's RESET button.",
            json!({"component": {"description": "Arduino component id or label"}, "send": {"type": "string"}, "reset": {"type": "boolean"}}), &["component"]),
        tool("load_rom", "Load a ROM image file (.sg / .bin / .rom, at most 64 KB) into an EPROM 27C512 part, like burning a chip. The file is stored in the project.",
            json!({"component": {"description": "EPROM component id or label"}, "path": {"type": "string"}}), &["component", "path"]),
        tool("console", "State of the Z80 computer built from the circuit (a circuit with a z80 part): the memory / I/O map the wiring produces (which chip answers which address), wiring problems, CPU registers, clock speeds, frames drawn by the video chip. Optionally hold gamepad buttons (e.g. \"RIGHT,A\"; \"\" releases), run some video frames first, and save the TV picture as a PNG file.",
            json!({"buttons": {"type": "string"}, "run_frames": {"type": "integer", "description": "advance this many video frames (1/60 s each) first"},
                   "snapshot": {"type": "string", "description": "path of a PNG file to write the TV picture to"}}), &[]),
        tool("select", "Select (highlight) components on the user's screen, e.g. to point something out. The inspector panel of a single selected part opens (for an Arduino: its code editor and serial monitor). Empty list clears the selection.",
            json!({"components": {"type": "array", "description": "component ids or labels"}}), &["components"]),
        tool("list_projects", "The user's saved projects (My projects, in the folder given as 'folder', newest first) and the built-in examples, plus which project is open. Projects save themselves automatically about a second after every change.", json!({}), &[]),
        tool("open_project", "Open a saved project or an example by name (the current project is saved first). An example opens as a copy: the first change saves it into the user's projects.", json!({"name": {"type": "string"}}), &["name"]),
        tool("new_project", "Start a new, empty project with a name; it is saved into the user's projects right away (the current one is saved first). Use this instead of clear_circuit when starting a new design, with a short name in the user's language (the language the user writes to you in), e.g. 'Smart Planter'.", json!({"name": {"type": "string"}}), &["name"]),
        tool("save_project", "Save the project. With 'name': save into the user's projects under that name (renames the open project if it is already there). With 'path': export to a JSON file anywhere.", json!({"name": {"type": "string"}, "path": {"type": "string"}}), &[]),
        tool("load_project", "Load a project JSON file from a path (replaces the current project; that file is then saved only with save_project). Prefer open_project for the user's projects.", json!({"path": {"type": "string"}}), &["path"]),
        tool("list_blocks", "The user's block library (My blocks): saved groups of parts that can be added to any project, with what they contain, which outside pins they connect to (e.g. Arduino D10, GND) and whether they carry Arduino code.", json!({}), &[]),
        tool("add_block", "Add a block from the library to the opened circuit. Its outside connections are wired automatically to the same pins when the circuit has exactly one part of that type (e.g. one Arduino) and the pin is free; otherwise they are reported in not_connected. Without x/y it is placed beside the existing circuit. Returns the new ids and the block's Arduino code, if any (merge it into the sketch and upload_sketch).",
            json!({"name": {"type": "string"}, "x": {"type": "integer"}, "y": {"type": "integer"}, "connect": {"type": "boolean", "description": "default true"}}), &["name"]),
        tool("save_block", "Save parts of the opened circuit as a reusable block in the user's library (they appear in the left panel under My blocks). Wires between the given parts are kept; wires to other parts (e.g. the Arduino) are remembered as outside connections. Give a short name and description in the user's language.",
            json!({"name": {"type": "string"}, "components": {"type": "array", "description": "component ids or labels"}, "description": {"type": "string"},
                   "code": {"type": "string", "description": "Arduino code to store with the block"}, "include_arduino_code": {"type": "boolean", "description": "store the code of the Arduino inside or wired to the block"},
                   "replace": {"type": "boolean", "description": "overwrite a block with the same name"}}), &["name", "components"]),
    ]
}

// ---------------- helpers ----------------

fn s<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a.get(k).and_then(|v| v.as_str())
}
fn i(a: &Value, k: &str) -> Option<i64> {
    a.get(k).and_then(|v| v.as_i64())
}
fn b(a: &Value, k: &str) -> Option<bool> {
    a.get(k).and_then(|v| v.as_bool().or_else(|| v.as_i64().map(|n| n != 0)))
}

fn type_name(c: &Component) -> String {
    c.kind.key().to_string()
}

fn comp_json(core: &Core, c: &Component) -> Value {
    let lay = core.layout_of(c);
    let pins: Vec<Value> = lay
        .pins
        .iter()
        .map(|p| {
            if p.elec {
                json!({"name": p.name, "dir": "electric"})
            } else {
                json!({"name": p.name, "dir": if p.output {"out"} else {"in"}, "value": core.pin_value(c.id, &p.name) as u8})
            }
        })
        .collect();
    let mut v = json!({"id": c.id, "type": type_name(c), "x": c.x, "y": c.y, "w": lay.w, "h": lay.h, "pins": pins});
    if c.kind == Kind::Breadboard {
        v["pins"] = json!("holes a1..j30 and rails T+1..T+30, T-1..T-30, B+1..B+30, B-1..B-30 (see instructions)");
        v["plugged"] = breadboard_json(core, c);
    }
    if c.kind == Kind::Custom {
        v["def"] = json!(c.def);
    }
    if !c.label.is_empty() {
        v["label"] = json!(c.label);
    }
    if c.kind.is_input_source() {
        v["on"] = json!(c.on);
    }
    if c.kind == Kind::Clock {
        v["period"] = json!(c.period);
    }
    if c.kind == Kind::Hex || c.kind == Kind::NumDisp {
        v["value"] = json!(output_value(core, c));
    }
    if c.kind == Kind::HexIn {
        v["value"] = json!(c.value);
    }
    if c.kind == Kind::Delay {
        v["delay"] = json!(c.period);
    }
    if c.kind == Kind::Rom {
        v["data"] = json!(c.data);
    }
    if c.rot != 0 {
        v["rot"] = json!(c.rot);
    }
    if matches!(c.kind, Kind::Battery) {
        v["volts"] = json!(c.param());
    }
    if matches!(c.kind, Kind::Resistor) {
        v["ohms"] = json!(c.param());
    }
    if c.kind == Kind::Led {
        v["color"] = json!(["red", "green", "blue", "yellow"][(c.value % 4) as usize]);
    }
    if c.kind == Kind::Arduino {
        v["language"] = json!(if c.value == 1 { "asm" } else { "cpp" });
        v["arduino"] = arduino_json(core, c.id);
    }
    if let Some(r) = core.reading(c.id) {
        let r3 = |x: f32| (x as f64 * 1e4).round() / 1e4;
        let mut m = json!({"volts": r3(r.v), "amps": r3(r.i)});
        match c.kind {
            Kind::Bulb | Kind::Led => {
                m["brightness"] = json!(r3(r.bright));
                if r.burnt {
                    m["burnt"] = json!(true);
                }
            }
            Kind::Relay => {
                m["energized"] = json!(r.on);
                m["contact_amps"] = json!(r3(r.i2));
            }
            Kind::ESwitch | Kind::EButton | Kind::ESwitchLogic => {
                m["closed"] = json!(r.closed);
                if c.kind == Kind::EButton && !c.data.is_empty() {
                    m["keyboard_key"] = json!(c.data);
                }
            }
            Kind::Pot | Kind::Ldr | Kind::RgbLed | Kind::SevenSegE | Kind::Buzzer | Kind::Motor | Kind::Servo | Kind::NpnE => {
                extra_reading(c.kind, &r, &mut m);
            }
            Kind::LcdPar | Kind::LcdI2c | Kind::Oled => screen_json(core, c, &r, &mut m),
            Kind::Keypad => m["pressed"] = json!(keypad_pressed(r.state)),
            Kind::Battery => {
                if r.short {
                    m["short_circuit"] = json!(true);
                }
            }
            _ => {}
        }
        v["reading"] = m;
    }
    if let Some(mem) = core.sim.memory(c.id) {
        match c.kind {
            Kind::Ram => v["memory"] = json!(mem),
            Kind::Reg4 | Kind::Reg8 | Kind::Counter4 | Kind::Shift4 | Kind::SrLatch | Kind::DFlip | Kind::JkFlip | Kind::TFlip => {
                v["stored"] = json!(mem[0])
            }
            _ => {}
        }
    }
    v
}

fn circuit_json(core: &Core) -> Value {
    let circ = core.circuit();
    let comps: Vec<Value> = circ.components.iter().map(|c| comp_json(core, c)).collect();
    let wires: Vec<Value> = circ
        .wires
        .iter()
        .map(|w| {
            let mut j = json!({"id": w.id, "from": format!("{}.{}", w.a.comp, w.a.pin), "to": format!("{}.{}", w.b.comp, w.b.pin)});
            match core.wire_current(w.id) {
                Some(i) => j["amps"] = json!((i as f64 * 1e4).round() / 1e4),
                None => j["value"] = json!(core.pin_value(w.a.comp, &w.a.pin) as u8),
            }
            j
        })
        .collect();
    json!({
        "circuit": core.active.clone().unwrap_or_else(|| "main".into()),
        "tick": core.sim.ticks,
        "running": core.running,
        "error": core.sim.error,
        "short_circuit": core.sim.elec.short,
        "components": comps,
        "wires": wires
    })
}

fn output_value(core: &Core, c: &Component) -> u8 {
    match c.kind {
        Kind::Lamp | Kind::PinOut => core.pin_value(c.id, "A") as u8,
        Kind::Hex => core.hex_value(c.id),
        Kind::NumDisp => core.bus_value(c.id, &["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7"]) as u8,
        Kind::SevenSeg => core.bus_value(c.id, &["a", "b", "c", "d", "e", "f", "g"]) as u8,
        _ => {
            let lay = core.layout_of(c);
            lay.pins.iter().find(|p| p.output).map(|p| core.pin_value(c.id, &p.name) as u8).unwrap_or(0)
        }
    }
}

fn display_name(c: &Component) -> String {
    if c.label.is_empty() { format!("{}#{}", c.kind.key(), c.id) } else { c.label.clone() }
}

fn arduino_json(core: &Core, id: u32) -> Value {
    let Some(m) = core.sim.mcu(id) else { return json!({"program_loaded": false}) };
    let mut pins = serde_json::Map::new();
    if let Some((v, i, d)) = core.sim.ard_pins(id) {
        for k in 0..20usize {
            let name = if k < 14 { format!("D{k}") } else { format!("A{}", k - 14) };
            let mode = match d.get(k) {
                Some(crate::avr::Drive::Out(_)) => "out",
                Some(crate::avr::Drive::Pullup) => "in_pullup",
                _ => "in",
            };
            let volts = v.get(k).copied().unwrap_or(0.0);
            let ma = i.get(k).copied().unwrap_or(0.0) * 1000.0;
            if mode == "in" && volts.abs() < 0.01 {
                continue;
            }
            pins.insert(name, json!(format!("{mode} {volts:.2}V {ma:.1}mA")));
        }
    }
    let text = m.serial_text();
    let tail: String = text.chars().rev().take(400).collect::<Vec<_>>().into_iter().rev().collect();
    let used = m.eeprom.iter().rposition(|&b| b != 0xFF).map(|i| i + 1).unwrap_or(0);
    let head: Vec<String> = m.eeprom[..used.min(32)].iter().map(|b| format!("{b:02X}")).collect();
    json!({"program_loaded": true, "uptime_ms": m.millis(), "error": m.error, "active_pins": pins, "serial_tail": tail,
        "eeprom": {"used_bytes": used, "first_bytes": head.join(" "), "writes": m.ee_writes,
                   "max_cell_writes": m.ee_wear.iter().max().copied().unwrap_or(0)}})
}

fn extra_reading(kind: Kind, r: &crate::elec::EReading, m: &mut Value) {
    let r2 = |x: f32| (x as f64 * 100.0).round() / 100.0;
    match kind {
        Kind::Pot => m["wiper_volts"] = json!(r2(r.aux)),
        Kind::Ldr => m["ohms"] = json!(r.aux.round()),
        Kind::RgbLed => m["rgb"] = json!([r2(r.rgb[0]), r2(r.rgb[1]), r2(r.rgb[2])]),
        Kind::SevenSegE => {
            let s: String = "abcdefg.".chars().enumerate().filter(|(i, _)| r.segs & (1 << i) != 0).map(|(_, c)| c).collect();
            m["segments"] = json!(s);
            if let Some(d) = (0..16).find(|&d| crate::ui::SEG[d] == r.segs & 0x7F) {
                m["shows"] = json!(format!("{:X}", d));
            }
        }
        Kind::Buzzer => {
            m["sounding"] = json!(r.state > 0.0);
            m["hz"] = json!(r.state.round());
        }
        Kind::Motor => m["speed"] = json!(r2(r.aux)),
        Kind::Servo => m["angle"] = json!(r.state.round()),
        Kind::NpnE => {
            m["collector_amps"] = json!((r.i as f64 * 1e4).round() / 1e4);
            m["base_amps"] = json!((r.i2 as f64 * 1e5).round() / 1e5);
            m["state"] = json!(if !r.on { "off" } else if r.v < 0.3 { "saturated" } else { "active" });
        }
        _ => {}
    }
}

/// "keys" on a keypad (keys held down, "" releases), "keyboard_key" on a button,
/// "contrast" on an I2C LCD (trimpot %).
fn extras(core: &mut Core, id: u32, a: &Value) -> Result<(), String> {
    let kind = core.circuit().comp(id).map(|c| c.kind);
    if let Some(k) = a.get("keys").and_then(|v| v.as_str()) {
        if kind != Some(Kind::Keypad) {
            return Err("'keys' is only for keypad_4x4".into());
        }
        let mut mask = 0u16;
        for ch in k.chars().filter(|c| !c.is_whitespace() && *c != ',') {
            let ch = ch.to_ascii_uppercase();
            let i = crate::model::KEYPAD_KEYS.iter().position(|&x| x == ch).ok_or(format!("The keypad has no '{ch}' key (0-9, A-D, *, #)"))?;
            mask |= 1 << i;
        }
        core.set_keys(id, mask);
    }
    if let Some(k) = a.get("keyboard_key").and_then(|v| v.as_str()) {
        if kind != Some(Kind::EButton) {
            return Err("'keyboard_key' is only for e_button".into());
        }
        if !k.is_empty() && eframe::egui::Key::from_name(k).is_none() {
            return Err(format!("Unknown key '{k}'. Examples: Space, Enter, ArrowUp, ArrowLeft, A, Num1"));
        }
        core.set_data(id, k);
    }
    if let Some(v) = a.get("contrast").and_then(|v| v.as_f64()) {
        if kind != Some(Kind::LcdI2c) {
            return Err("'contrast' is only for lcd_i2c (on a parallel LCD, wire a potentiometer to V0)".into());
        }
        core.set_data(id, &format!("{:.0}", v.clamp(0.0, 100.0)));
    }
    if a.get("erase_eeprom").and_then(|v| v.as_bool()) == Some(true) {
        if kind != Some(Kind::Arduino) {
            return Err("'erase_eeprom' is only for arduino_uno".into());
        }
        core.erase_eeprom(id);
    }
    Ok(())
}

/// "address": "0x27" or 39.
fn address_arg(a: &Value) -> Option<u8> {
    match a.get("address")? {
        Value::Number(n) => n.as_u64().map(|v| v as u8),
        Value::String(s) => {
            let t = s.trim();
            match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                Some(h) => u8::from_str_radix(h, 16).ok(),
                None => t.parse().ok(),
            }
        }
        _ => None,
    }
}

fn keypad_pressed(state: f32) -> String {
    crate::model::KEYPAD_KEYS.iter().enumerate().filter(|(i, _)| (state as u32) & (1 << i) != 0).map(|(_, c)| *c).collect()
}

/// Screen contents: two lines of text on an LCD, the lit pixel count and a rough image on an OLED.
fn screen_json(core: &Core, c: &crate::model::Component, r: &crate::elec::EReading, m: &mut Value) {
    use crate::screen::Screen;
    let need = if c.kind == Kind::Oled { 2.8 } else { 4.0 };
    m["powered"] = json!(r.v > need);
    m["address"] = json!(match c.kind {
        Kind::LcdPar => Value::Null,
        _ => json!(format!("0x{:02X}", c.param() as u8)),
    });
    if c.kind != Kind::Oled && r.v > need {
        let v = crate::screen::lcd_vlcd(c, r);
        m["contrast_volts"] = json!((v as f64 * 100.0).round() / 100.0);
        m["contrast"] = json!(crate::screen::lcd_contrast_word(v));
    }
    match core.sim.screen(c.id) {
        Some(Screen::Lcd { chip, .. }) => {
            if chip.lost > 0 {
                m["lost_commands"] = json!(chip.lost);
            }
            if !chip.two_line {
                m["mode"] = json!("1-line (not initialized: top row shows blocks)");
            }
            m["display_on"] = json!(chip.display_on && r.v > need);
            m["lines"] = json!(chip.lines());
            m["backlight"] = json!(if c.kind == Kind::LcdI2c {
                if core.sim.screen(c.id).map(|s| s.pcf_backlight()).unwrap_or(false) { 1.0 } else { 0.0 }
            } else {
                (r.bright * 100.0).round() / 100.0
            });
            if chip.writes == 0 && r.v > need {
                m["hint"] = json!("The display has received no commands: check the wiring (for I2C: SDA=A4, SCL=A5) and the address.");
            }
        }
        Some(Screen::Oled(o)) => {
            m["display_on"] = json!(o.on && r.v > need);
            m["lit_pixels"] = json!(o.lit_count());
            if o.on && o.lit_count() > 0 {
                m["image"] = json!(o.ascii());
            }
            if o.rev == 0 && r.v > need {
                m["hint"] = json!("The display has received no commands: SDA must be on A4, SCL on A5 and the address 0x3C.");
            }
        }
        None => {}
    }
}

/// Legs plugged into the breadboard: strip -> ["R1.1 @a5", ...] and the strip voltage.
fn breadboard_json(core: &Core, bb: &crate::model::Component) -> Value {
    let mut strips: std::collections::BTreeMap<usize, Vec<String>> = Default::default();
    for o in core.circuit().components.iter().filter(|o| o.kind != Kind::Breadboard) {
        for p in core.layout_of(o).pins.iter().filter(|p| p.elec) {
            let (x, y) = ((o.x as f32 + p.dx) as i32, (o.y as f32 + p.dy) as i32);
            if let Some(h) = crate::model::bb_holes().iter().find(|h| bb.x + h.dx == x && bb.y + h.dy == y) {
                strips.entry(h.strip).or_default().push(format!("{}.{} @{}", display_name(o), p.name, h.name));
            }
        }
    }
    let m: serde_json::Map<String, Value> = strips
        .into_iter()
        .map(|(s, list)| {
            let mut j = json!({"pins": list});
            if let Some(v) = core.sim.elec.strip_v(bb.id, s) {
                j["volts"] = json!((v as f64 * 100.0).round() / 100.0);
            }
            (crate::model::bb_strip_name(s), j)
        })
        .collect();
    json!(m)
}

fn outputs_json(core: &Core) -> Value {
    let v: Vec<Value> = core
        .circuit()
        .components
        .iter()
        .filter(|c| matches!(c.kind, Kind::Lamp | Kind::PinOut | Kind::Hex | Kind::NumDisp | Kind::SevenSeg | Kind::Bulb | Kind::Led | Kind::Voltmeter | Kind::Ammeter | Kind::Relay | Kind::RgbLed | Kind::SevenSegE | Kind::Buzzer | Kind::Motor | Kind::Servo | Kind::LcdPar | Kind::LcdI2c | Kind::Oled))
        .map(|c| {
            let mut j = json!({"id": c.id, "name": display_name(c), "type": c.kind.key()});
            match (c.kind, core.reading(c.id)) {
                (Kind::Bulb | Kind::Led, Some(r)) => {
                    j["lit"] = json!(r.bright > 0.05);
                    j["brightness"] = json!((r.bright * 100.0).round() / 100.0);
                    j["amps"] = json!((r.i as f64 * 1e4).round() / 1e4);
                    if r.burnt {
                        j["burnt"] = json!(true);
                    }
                }
                (Kind::Voltmeter, Some(r)) => j["volts"] = json!((r.v as f64 * 1e3).round() / 1e3),
                (Kind::Ammeter, Some(r)) => j["amps"] = json!((r.i as f64 * 1e5).round() / 1e5),
                (Kind::Relay, Some(r)) => j["energized"] = json!(r.on),
                (Kind::RgbLed | Kind::SevenSegE | Kind::Buzzer | Kind::Motor | Kind::Servo, Some(r)) => {
                    extra_reading(c.kind, &r, &mut j)
                }
                (Kind::LcdPar | Kind::LcdI2c | Kind::Oled, Some(r)) => screen_json(core, c, &r, &mut j),
                _ => j["value"] = json!(output_value(core, c)),
            }
            j
        })
        .collect();
    json!(v)
}

fn resolve(core: &Core, v: &Value) -> Result<u32, String> {
    if let Some(n) = v.as_u64() {
        return core.circuit().comp(n as u32).map(|c| c.id).ok_or(format!("No component with id {n}"));
    }
    let s = v.as_str().ok_or("Expected a component id or label")?;
    if let Ok(n) = s.parse::<u32>() {
        if core.circuit().comp(n).is_some() {
            return Ok(n);
        }
    }
    let found: Vec<u32> = core.circuit().components.iter().filter(|c| c.label == s).map(|c| c.id).collect();
    match found.len() {
        1 => Ok(found[0]),
        0 => Err(format!("No component with label '{s}'")),
        _ => Err(format!("Label '{s}' is not unique, use the id")),
    }
}

/// Moves a part so the chosen leg sits in a breadboard hole.
fn plug(c: &mut Core, id: u32, at: &str, at_pin: Option<&str>, refs: &HashMap<String, u32>) -> Result<(), String> {
    let hole = parse_pin(c, at, refs)?;
    let bb = c.circuit().comp(hole.comp).cloned().ok_or("no such breadboard")?;
    if bb.kind != Kind::Breadboard {
        return Err("'at' must name a breadboard hole".into());
    }
    let h = crate::model::bb_holes().iter().find(|h| h.name == hole.pin).ok_or(format!("no hole '{}'", hole.pin))?;
    let comp = c.circuit().comp(id).cloned().ok_or("component missing")?;
    let lay = c.layout_of(&comp);
    let pin = match at_pin {
        Some(n) => lay.pin(n).ok_or(format!("no pin '{n}'"))?,
        None => lay.pins.iter().find(|p| p.elec).ok_or("component has no electrical terminal")?,
    };
    c.move_component(id, bb.x + h.dx - pin.dx.round() as i32, bb.y + h.dy - pin.dy.round() as i32);
    Ok(())
}

fn parse_pin(core: &Core, s: &str, refs: &HashMap<String, u32>) -> Result<PinRef, String> {
    let (r, pin) = s
        .split_once('.')
        .ok_or(format!("Pin '{s}' must look like '<id>.<pin>', e.g. '3.Q'"))?;
    let id = if let Some(id) = refs.get(r) {
        *id
    } else if let Ok(n) = r.parse::<u32>() {
        n
    } else {
        resolve(core, &json!(r))?
    };
    Ok(PinRef::new(id, pin))
}

/// Builds many parts and wires in one go; on error nothing changes.
fn build_json(c: &mut Core, a: &Value) -> Result<Value, String> {
    let backup = c.project.clone();
    let res = (|| -> Result<Value, String> {
        let mut refs: HashMap<String, u32> = HashMap::new();
        let mut created = serde_json::Map::new();
        let mut auto: Vec<u32> = Vec::new();
        if let Some(list) = a.get("components").and_then(|v| v.as_array()) {
            for (n, item) in list.iter().enumerate() {
                let id = add_from_json(c, item).map_err(|e| format!("components[{n}]: {e}"))?;
                if item.get("x").is_none() && item.get("y").is_none() && item.get("at").is_none() {
                    auto.push(id);
                }
                if let Some(at) = s(item, "at") {
                    plug(c, id, at, s(item, "at_pin"), &refs).map_err(|e| format!("components[{n}] at '{at}': {e}"))?;
                }
                let r = s(item, "ref").map(|x| x.to_string()).unwrap_or_else(|| id.to_string());
                refs.insert(r.clone(), id);
                created.insert(r, json!(id));
            }
        }
        let mut wires = 0;
        if let Some(list) = a.get("wires").and_then(|v| v.as_array()) {
            for (n, w) in list.iter().enumerate() {
                let (f, t) = if let Some(arr) = w.as_array() {
                    (arr.first().and_then(|v| v.as_str()), arr.get(1).and_then(|v| v.as_str()))
                } else {
                    (s(w, "from"), s(w, "to"))
                };
                let (f, t) = (f.ok_or(format!("wires[{n}]: missing from"))?, t.ok_or(format!("wires[{n}]: missing to"))?);
                let from = parse_pin(c, f, &refs).map_err(|e| format!("wires[{n}]: {e}"))?;
                let to = parse_pin(c, t, &refs).map_err(|e| format!("wires[{n}]: {e}"))?;
                c.add_wire(from, to).map_err(|e| format!("wires[{n}] {f} -> {t}: {e}"))?;
                wires += 1;
            }
        }
        if !auto.is_empty() {
            crate::autolayout::arrange(c, Some(&auto));
        }
        c.fit_req = true;
        Ok(json!({"created": created, "wires_added": wires}))
    })();
    if res.is_err() {
        c.project = backup;
        c.touch();
    }
    res
}

fn add_from_json(core: &mut Core, a: &Value) -> Result<u32, String> {
    let t = s(a, "type").ok_or("Missing 'type'")?;
    let kind = Kind::from_key(t).ok_or(format!(
        "Unknown type '{t}'. Known: {}, custom",
        Kind::ALL.iter().filter(|k| **k != Kind::Custom).map(|k| k.key()).collect::<Vec<_>>().join(", ")
    ))?;
    let def = s(a, "def").unwrap_or("");
    if kind == Kind::Custom && def.is_empty() {
        return Err("type=custom needs 'def' (custom component name)".into());
    }
    let plugged = a.get("at").is_some();
    // without x/y use 0 (the caller lays it out automatically)
    let _ = plugged;
    let x = i(a, "x").unwrap_or(0) as i32;
    let y = i(a, "y").unwrap_or(0) as i32;
    let id = core.add_component(kind, def, x, y)?;
    if let Some(l) = s(a, "label") {
        core.set_label(id, l);
    }
    if let Some(p) = i(a, "period") {
        core.set_period(id, p.max(1) as u32);
    }
    if let Some(d) = i(a, "delay") {
        core.set_period(id, d.clamp(1, 64) as u32);
    }
    if let Some(on) = b(a, "on") {
        let _ = core.set_on(id, on);
    }
    if let Some(v) = i(a, "value") {
        let _ = core.set_value(id, v.max(0) as u32);
    }
    if let Some(d) = s(a, "data") {
        core.set_data(id, d);
    }
    if let Some(pv) = a.get("param").and_then(|v| v.as_f64()) {
        core.set_param(id, pv as f32)?;
    }
    if let Some(ad) = address_arg(a) {
        core.set_param(id, ad as f32)?;
    }
    extras(core, id, a)?;
    if let Some(r) = i(a, "rot") {
        core.set_rot(id, r.rem_euclid(4) as u8);
    }
    Ok(id)
}

fn settle_default(core: &mut Core, max: u64) -> (u64, bool) {
    core.settle(max)
}

fn pretty(v: Value) -> String {
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

fn call_tool(core: &Arc<Mutex<Core>>, name: &str, a: &Value) -> Result<String, String> {
    // compiling takes seconds: do it without locking the app
    let built = if name == "upload_sketch" {
        let code = s(a, "code").unwrap_or("");
        let asm = s(a, "language") == Some("asm");
        Some(crate::arduino::compile(code, asm).map(|b| (b, asm)))
    } else {
        None
    };
    let mut guard = core.lock().unwrap();
    let c: &mut Core = &mut guard;
    let r = match built {
        Some(res) => (|| {
            let id = resolve(c, a.get("component").ok_or("Missing 'component'")?)?;
            let (b, asm) = res.map_err(|e| format!("Compile failed:\n{e}"))?;
            c.load_program(id, s(a, "code").unwrap_or(""), asm, &b.hex)?;
            Ok(format!("{} - loaded into Arduino {id}, board restarted.", b.info))
        })(),
        None => run_tool(c, name, a),
    };
    let short = match &r {
        Ok(_) => name.to_string(),
        Err(e) => format!("{name} (error: {e})"),
    };
    // if something changed, save the project right away (My projects)
    if r.is_ok() {
        if let Some(Err(e)) = c.autosave(true) {
            c.mcp_log.push(format!("autosave failed: {e}"));
        }
    }
    c.mcp_log.push(short);
    if c.mcp_log.len() > 50 {
        c.mcp_log.remove(0);
    }
    c.request_repaint();
    r
}

/// Runs a JSON list of [tool name, arguments] pairs on a fresh, unsaved project.
pub fn run_script(path: &str) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let calls: Vec<(String, Value)> = serde_json::from_str(&text).unwrap_or_else(|e| {
        eprintln!("bad script: {e}");
        Vec::new()
    });
    let mut c = Core::new();
    for (name, a) in calls {
        let t0 = std::time::Instant::now();
        let r = run_tool(&mut c, &name, &a);
        println!("== {name} ({:.2} s)", t0.elapsed().as_secs_f64());
        match r {
            Ok(s) => println!("{}", if s.len() > 6000 { format!("{}...", &s[..6000]) } else { s }),
            Err(e) => println!("ERROR: {e}"),
        }
    }
}

fn run_tool(c: &mut Core, name: &str, a: &Value) -> Result<String, String> {
    c.ensure_compiled();
    match name {
        "list_component_types" => {
            let prims: Vec<Value> = Kind::ALL
                .iter()
                .filter(|k| **k != Kind::Custom)
                .map(|k| {
                    let (ins, outs) = k.io();
                    let mut j = json!({"type": k.key(), "category": k.info().cat.title(), "name": k.name_tr(), "description": k.desc_tr(), "inputs": ins, "outputs": outs});
                    if k.is_electric() {
                        j["electric_terminals"] = json!(k.terminals());
                    }
                    j
                })
                .collect();
            let customs: Vec<Value> = c
                .project
                .defs
                .iter()
                .map(|d| {
                    let (ins, outs) = d.circuit.interface();
                    json!({"type": "custom", "def": d.name, "description": d.description,
                           "inputs": ins.into_iter().map(|x| x.1).collect::<Vec<_>>(),
                           "outputs": outs.into_iter().map(|x| x.1).collect::<Vec<_>>()})
                })
                .collect();
            Ok(pretty(json!({"primitives": prims, "custom": customs})))
        }
        "get_circuit" => Ok(pretty(circuit_json(c))),
        "load_rom" => {
            let id = resolve(c, a.get("component").ok_or("Missing 'component'")?)?;
            if c.circuit().comp(id).map(|x| x.kind) != Some(Kind::Eprom) {
                return Err(format!("Component {id} is not an eprom_27c512"));
            }
            let path = s(a, "path").ok_or("Missing 'path'")?;
            let bytes = std::fs::read(path).map_err(|e| format!("Can't read {path}: {e}"))?;
            if bytes.is_empty() || bytes.len() > 0x10000 {
                return Err(format!("The file is {} bytes; an EPROM 27C512 holds 1 to 65536", bytes.len()));
            }
            c.snapshot();
            c.set_data(id, &format!("b64:{}", crate::retro::b64_encode(&bytes)));
            c.ensure_compiled();
            Ok(format!("Burned {} bytes into EPROM {id}.", bytes.len()))
        }
        "console" => {
            if let Some(bt) = s(a, "buttons") {
                crate::retro::gamepad::set_ai(crate::retro::gamepad::parse(bt)?);
            }
            if let Some(n) = i(a, "run_frames") {
                let n = n.clamp(0, 36_000) as u64;
                let tps = c.tps;
                c.tps = 60.0;
                c.step(n);
                c.tps = tps;
            }
            let con = c.sim.console.as_ref().ok_or("The circuit has no Z80 (z80 part)")?;
            let cpu = &con.cpu;
            let mut v = json!({
                "memory_map": con.map,
                "problems": con.notes.iter().map(|n| json!({"severity": if n.error {"error"} else {"warning"}, "component": n.comp, "message": n.msg, "fix": n.fix})).collect::<Vec<_>>(),
                "working_chips": con.alive,
                "cpu_mhz": con.cpu_hz / 1e6, "video_mhz": con.vdp_hz / 1e6, "sound_mhz": con.psg_hz / 1e6,
                "cpu": {"pc": format!("{:04X}", cpu.pc), "sp": format!("{:04X}", cpu.sp), "af": format!("{:04X}", cpu.af()), "bc": format!("{:04X}", cpu.bc()),
                        "de": format!("{:04X}", cpu.de()), "hl": format!("{:04X}", cpu.hl()), "ix": format!("{:04X}", cpu.ix), "iy": format!("{:04X}", cpu.iy),
                        "interrupts_enabled": cpu.iff1, "im": cpu.im, "halted": cpu.halted, "t_states": cpu.cycles},
                "tvs": con.tvs, "speaker": con.speaker,
                "gamepad": {"xbox_connected": crate::retro::gamepad::connected(), "held": crate::retro::gamepad::NAMES.iter().enumerate().filter(|(k, _)| crate::retro::gamepad::buttons() >> k & 1 == 1).map(|x| *x.1).collect::<Vec<_>>()},
            });
            if let Some(vd) = con.vdp() {
                let mut hist = [0usize; 16];
                for &p in &vd.frame {
                    hist[(p & 15) as usize] += 1;
                }
                v["video"] = json!({"frames": vd.frames, "registers": vd.regs.iter().map(|r| format!("{r:02X}")).collect::<Vec<_>>(), "status": format!("{:02X}", vd.status), "display_on": vd.regs[1] & 0x40 != 0,
                    "vram_bytes_used": vd.vram.iter().filter(|b| **b != 0).count(), "vram_wired": vd.vram_ok,
                    "colors_on_screen": hist});
                if let Some(path) = s(a, "snapshot") {
                    let png = crate::retro::png(crate::retro::vdp::W, crate::retro::vdp::H, &vd.rgba(), 2);
                    std::fs::write(path, png).map_err(|e| format!("Can't write {path}: {e}"))?;
                    v["snapshot"] = json!(path);
                }
            }
            Ok(pretty(v))
        }
        "add_component" => {
            let id = add_from_json(c, a)?;
            if a.get("x").is_none() && a.get("y").is_none() && a.get("at").is_none() {
                crate::autolayout::arrange(c, Some(&[id]));
            }
            c.ensure_compiled();
            let comp = c.circuit().comp(id).cloned().unwrap();
            Ok(pretty(comp_json(c, &comp)))
        }
        "connect" => {
            let refs = HashMap::new();
            let from = parse_pin(c, s(a, "from").ok_or("Missing 'from'")?, &refs)?;
            let to = parse_pin(c, s(a, "to").ok_or("Missing 'to'")?, &refs)?;
            let id = c.add_wire(from, to)?;
            Ok(format!("Wire {id} created"))
        }
        "build" => build_json(c, a).map(pretty).map_err(|e| format!("{e} (nothing was changed)")),
        "remove" => {
            let ids: Vec<u32> = a
                .get("component_ids")
                .and_then(|v| v.as_array())
                .map(|v| v.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect())
                .unwrap_or_default();
            let wids: Vec<u32> = a
                .get("wire_ids")
                .and_then(|v| v.as_array())
                .map(|v| v.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect())
                .unwrap_or_default();
            c.remove_components(&ids);
            let mut nw = 0;
            for w in wids {
                if c.remove_wire(w) {
                    nw += 1;
                }
            }
            Ok(format!("Removed {} component(s) and {nw} wire(s)", ids.len()))
        }
        "update_component" => {
            let id = resolve(c, a.get("id").ok_or("Missing 'id'")?)?;
            if let Some(l) = s(a, "label") {
                c.set_label(id, l);
            }
            if let Some(p) = i(a, "period").or(i(a, "delay")) {
                c.set_period(id, p.max(1) as u32);
            }
            if let Some(v) = i(a, "value") {
                c.set_value(id, v.max(0) as u32)?;
            }
            if let Some(d) = s(a, "data") {
                c.set_data(id, d);
            }
            if let Some(pv) = a.get("param").and_then(|v| v.as_f64()) {
                c.set_param(id, pv as f32)?;
            }
            if let Some(ad) = address_arg(a) {
                c.set_param(id, ad as f32)?;
            }
            extras(c, id, a)?;
            if let Some(r) = i(a, "rot") {
                c.snapshot();
                c.set_rot(id, r.rem_euclid(4) as u8);
            }
            let comp = c.circuit().comp(id).cloned().unwrap();
            let (x, y) = (i(a, "x").map(|v| v as i32).unwrap_or(comp.x), i(a, "y").map(|v| v as i32).unwrap_or(comp.y));
            if (x, y) != (comp.x, comp.y) {
                c.snapshot();
                if comp.kind == Kind::Breadboard {
                    // parts plugged into it move along with it
                    let lay = c.layout_of(&comp);
                    let inside = |o: &crate::model::Component, ol: &crate::model::Layout| {
                        o.x >= comp.x && o.y >= comp.y && o.x as f32 + ol.w <= comp.x as f32 + lay.w && o.y as f32 + ol.h <= comp.y as f32 + lay.h
                    };
                    let riders: Vec<(u32, i32, i32)> = c
                        .circuit()
                        .components
                        .iter()
                        .filter(|o| o.id != id && o.kind != Kind::Breadboard && inside(o, &c.layout_of(o)))
                        .map(|o| (o.id, o.x, o.y))
                        .collect();
                    for (rid, rx, ry) in riders {
                        c.move_component(rid, rx + x - comp.x, ry + y - comp.y);
                    }
                }
                c.move_component(id, x, y);
                c.touch();
            }
            c.ensure_compiled();
            let comp = c.circuit().comp(id).cloned().unwrap();
            Ok(pretty(comp_json(c, &comp)))
        }
        "set_inputs" => {
            let vals = a.get("values").and_then(|v| v.as_object()).ok_or("Missing 'values' object")?;
            let mut done = Vec::new();
            for (k, v) in vals {
                let id = resolve(c, &json!(k))?;
                let n = v.as_bool().map(|b| b as i64).or_else(|| v.as_i64()).ok_or(format!("Value for '{k}' must be a number or boolean"))?;
                c.set_value(id, n.max(0) as u32)?;
                done.push(format!("{k}={n}"));
            }
            Ok(format!("Set {}", done.join(", ")))
        }
        "simulate" => {
            let (ran, stable) = if let Some(t) = i(a, "ticks") {
                c.step(t.clamp(0, 1_000_000) as u64);
                (t, None)
            } else {
                let max = i(a, "max_ticks").unwrap_or(1000).clamp(1, 1_000_000) as u64;
                let (n, st) = settle_default(c, max);
                (n as i64, Some(st))
            };
            Ok(pretty(json!({"ticks_run": ran, "settled": stable, "tick": c.sim.ticks, "outputs": outputs_json(c), "error": c.sim.error})))
        }
        "truth_table" => {
            let ins: Vec<u32> = a
                .get("inputs")
                .and_then(|v| v.as_array())
                .ok_or("Missing 'inputs' array")?
                .iter()
                .map(|v| resolve(c, v))
                .collect::<Result<_, _>>()?;
            if ins.is_empty() || ins.len() > 12 {
                return Err("Give 1 to 12 inputs".into());
            }
            for id in &ins {
                if !c.circuit().comp(*id).unwrap().kind.is_input_source() {
                    return Err(format!("Component {id} is not a switch/button/pin_in"));
                }
            }
            let outs: Vec<u32> = match a.get("outputs").and_then(|v| v.as_array()) {
                Some(list) => list.iter().map(|v| resolve(c, v)).collect::<Result<_, _>>()?,
                None => c
                    .circuit()
                    .components
                    .iter()
                    .filter(|x| matches!(x.kind, Kind::Lamp | Kind::PinOut | Kind::Hex | Kind::NumDisp | Kind::SevenSeg))
                    .map(|x| x.id)
                    .collect(),
            };
            if outs.is_empty() {
                return Err("No outputs (lamp / pin_out / hex) found".into());
            }
            let max = i(a, "max_ticks").unwrap_or(500).clamp(1, 100_000) as u64;
            let name_of = |c: &Core, id: u32| display_name(c.circuit().comp(id).unwrap());
            let orig: Vec<bool> = ins.iter().map(|id| c.circuit().comp(*id).unwrap().on).collect();
            let mut lines = vec![format!(
                "{} | {}",
                ins.iter().map(|id| name_of(c, *id)).collect::<Vec<_>>().join(" "),
                outs.iter().map(|id| name_of(c, *id)).collect::<Vec<_>>().join(" ")
            )];
            let mut rows = Vec::new();
            let mut unstable = 0;
            let n = ins.len();
            for mask in 0..(1u32 << n) {
                // the leftmost input is the most significant bit
                let bits: Vec<bool> = (0..n).map(|k| (mask >> (n - 1 - k)) & 1 == 1).collect();
                for (id, v) in ins.iter().zip(&bits) {
                    c.set_on(*id, *v)?;
                }
                let (_, st) = c.settle(max);
                if !st {
                    unstable += 1;
                }
                let ov: Vec<u8> = outs
                    .iter()
                    .map(|id| {
                        let comp = c.circuit().comp(*id).unwrap().clone();
                        output_value(c, &comp)
                    })
                    .collect();
                lines.push(format!(
                    "{} | {}{}",
                    bits.iter().map(|b| (*b as u8).to_string()).collect::<Vec<_>>().join(" "),
                    ov.iter().map(|v| format!("{v:X}")).collect::<Vec<_>>().join(" "),
                    if st { "" } else { "  (did not settle)" }
                ));
                rows.push(json!({"in": bits.iter().map(|b| *b as u8).collect::<Vec<_>>(), "out": ov, "settled": st}));
            }
            for (id, v) in ins.iter().zip(orig) {
                c.set_on(*id, v)?;
            }
            c.settle(max);
            let mut text = lines.join("\n");
            if unstable > 0 {
                text.push_str(&format!("\n\n{unstable} row(s) did not settle within {max} ticks (oscillation or clock)."));
            }
            Ok(text)
        }
        "set_running" => {
            c.running = b(a, "running").ok_or("Missing 'running'")?;
            c.flush_eeprom();
            if let Some(t) = a.get("ticks_per_second").and_then(|v| v.as_f64()) {
                c.tps = (t as f32).clamp(1.0, 2000.0);
            }
            Ok(format!("running={}, ticks_per_second={}", c.running, c.tps))
        }
        "reset_simulation" => {
            c.reset_sim();
            Ok("Simulation reset".into())
        }
        "new_component" => {
            let n = s(a, "name").ok_or("Missing 'name'")?;
            c.create_def(n, s(a, "description").unwrap_or(""))?;
            Ok(format!("Created and opened custom component '{n}'. Add pin_in / pin_out parts, build the logic, then open_circuit main."))
        }
        "open_circuit" => {
            let n = s(a, "name").filter(|n| !n.is_empty() && *n != "main");
            c.set_active(n.map(|x| x.to_string()))?;
            c.fit_req = true;
            c.ensure_compiled();
            Ok(pretty(circuit_json(c)))
        }
        "list_circuits" => {
            let defs: Vec<Value> = c
                .project
                .defs
                .iter()
                .map(|d| {
                    let (ins, outs) = d.circuit.interface();
                    json!({"name": d.name, "description": d.description, "parts": d.circuit.components.len(),
                           "inputs": ins.into_iter().map(|x| x.1).collect::<Vec<_>>(),
                           "outputs": outs.into_iter().map(|x| x.1).collect::<Vec<_>>()})
                })
                .collect();
            Ok(pretty(json!({"active": c.active.clone().unwrap_or_else(|| "main".into()),
                             "main_parts": c.project.main.components.len(), "custom": defs})))
        }
        "delete_component_def" => {
            let n = s(a, "name").ok_or("Missing 'name'")?;
            c.delete_def(n)?;
            Ok(format!("Deleted '{n}'"))
        }
        "clear_circuit" => {
            c.clear();
            Ok("Cleared".into())
        }
        "add_module" => {
            let module = s(a, "module").ok_or("Missing 'module'")?.to_string();
            let ard = match a.get("arduino") {
                Some(v) => resolve(c, v)?,
                None => {
                    let list: Vec<u32> = c.circuit().components.iter().filter(|x| x.kind == Kind::Arduino).map(|x| x.id).collect();
                    match list.as_slice() {
                        [one] => *one,
                        [] => {
                            let id = c.add_component(Kind::Arduino, "", 0, 20)?;
                            c.set_label(id, "Arduino");
                            id
                        }
                        _ => return Err("There is more than one Arduino: say which one with 'arduino'.".into()),
                    }
                }
            };
            if c.circuit().comp(ard).map(|x| x.kind) != Some(Kind::Arduino) {
                return Err("'arduino' must be an arduino_uno".into());
            }
            let mut used: Vec<usize> = c
                .circuit()
                .wires
                .iter()
                .flat_map(|w| [&w.a, &w.b])
                .filter(|p| p.comp == ard)
                .filter_map(|p| crate::modules::parse_pin(&json!(p.pin)))  // GND/5V/3V3 do not count
                .collect();
            used.sort();
            used.dedup();
            let pins = a.get("pins").cloned().unwrap_or(Value::Null);
            let circ = c.circuit();
            let servo = circ.components.iter().any(|x| x.kind == Kind::Servo);
            // PWM-driven pins: through a transistor base resistor or an RGB resistor; approximation: in a circuit with a motor/RGB LED, pins wired to a resistor
            let pwm_kinds = circ.components.iter().any(|x| matches!(x.kind, Kind::Motor | Kind::RgbLed));
            let pwm_used: Vec<usize> = if pwm_kinds {
                circ.wires
                    .iter()
                    .filter_map(|w| {
                        let (ap, other) = if w.a.comp == ard { (&w.a, &w.b) } else if w.b.comp == ard { (&w.b, &w.a) } else { return None };
                        let k = crate::modules::parse_pin(&json!(ap.pin))?;
                        let ok = circ.comp(other.comp).is_some_and(|o| matches!(o.kind, Kind::Resistor | Kind::NpnE | Kind::Motor | Kind::RgbLed));
                        ok.then_some(k)
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let plan = crate::modules::plan(&module, ard, &pins, s(a, "label"), a, &mut used, servo, &pwm_used)?;
            c.snapshot();
            let built = build_json(c, &plan.build)?;
            let pins: serde_json::Map<String, Value> = plan.pins.into_iter().map(|(k, v)| (k, json!(v))).collect();
            Ok(pretty(json!({"module": module, "arduino": ard, "created": built["created"], "pins": pins, "notes": plan.notes, "code": plan.code})))
        }
        "auto_layout" => {
            let ids: Option<Vec<u32>> = a.get("component_ids").and_then(|v| v.as_array()).map(|v| v.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect());
            c.snapshot();
            let n = crate::autolayout::arrange(c, ids.as_deref());
            Ok(format!("Arranged {n} component(s)"))
        }
        "check_circuit" => {
            let list = crate::check::check(c);
            let v = crate::check::to_json(c, &list);
            c.check_show = Some(list); // show it to the user too
            Ok(pretty(v))
        }
        "undo" => Ok(if c.undo() { "Undone".into() } else { "Nothing to undo".into() }),
        "assemble" => {
            let id = resolve(c, a.get("rom").ok_or("Missing 'rom'")?)?;
            let src = s(a, "source").ok_or("Missing 'source'")?;
            let out = c.assemble_into(id, src)?;
            let listing: Vec<String> = out
                .bytes
                .iter()
                .enumerate()
                .map(|(i, b)| format!("{i:X}: {b:02X}  {:<8} (line {})", crate::asm::disasm(*b), out.lines[i]))
                .collect();
            Ok(format!("Wrote {} bytes to ROM {id}:\n{}", out.bytes.len(), listing.join("\n")))
        }
        "select" => {
            let ids: Vec<u32> = a
                .get("components")
                .and_then(|v| v.as_array())
                .ok_or("Missing 'components' array")?
                .iter()
                .map(|v| resolve(c, v))
                .collect::<Result<_, _>>()?;
            let n = ids.len();
            c.select_req = Some(ids);
            Ok(format!("Selected {n} component(s)"))
        }
        "serial" => {
            let id = resolve(c, a.get("component").ok_or("Missing 'component'")?)?;
            if b(a, "reset") == Some(true) {
                c.arduino_reset(id);
            }
            if let Some(t) = s(a, "send") {
                c.serial_send(id, t)?;
            }
            let m = c.sim.mcu(id).ok_or("This Arduino has no program")?;
            let text = m.serial_text();
            let tail: String = text.chars().rev().take(4000).collect::<Vec<_>>().into_iter().rev().collect();
            Ok(pretty(json!({"uptime_ms": m.millis(), "error": m.error, "output": tail})))
        }
        "save_project" => {
            if let Some(p) = s(a, "path") {
                c.save(std::path::Path::new(p))?;
                return Ok(format!("Saved to {p}"));
            }
            let name = s(a, "name").ok_or("Give 'name' (save into the user's projects) or 'path'")?;
            let target = crate::library::project_path(name);
            if let Some(cur) = c.file.clone().filter(|f| crate::library::in_library(f) && *f != target) {
                let to = crate::library::rename_project(&cur, name)?;
                c.file = Some(to);
            }
            if target.exists() && c.file.as_ref() != Some(&target) {
                return Err(format!("A project named '{}' already exists", crate::library::safe_name(name)));
            }
            c.save(&target)?;
            Ok(format!("Saved as '{}' in the user's projects ({})", c.title, target.display()))
        }
        "list_projects" => {
            let projects: Vec<Value> = crate::library::list_projects()
                .iter()
                .map(|e| {
                    let parts = crate::library::read_project(&e.path).map(|p| p.main.components.len()).unwrap_or(0);
                    json!({"name": e.name, "modified": crate::library::ago(e.modified), "parts": parts})
                })
                .collect();
            let examples: Vec<Value> = crate::library::list_examples().iter().map(|e| json!(e.name)).collect();
            Ok(pretty(json!({
                "open": {"name": if c.title.is_empty() { "(untitled)".to_string() } else { c.title.clone() },
                         "file": c.file.as_ref().map(|f| f.display().to_string()), "unsaved_changes": c.dirty()},
                "projects": projects, "examples": examples,
                "folder": crate::library::projects_dir().display().to_string()
            })))
        }
        "open_project" => {
            let name = s(a, "name").ok_or("Missing 'name'")?;
            let e = crate::library::find_project(name).ok_or_else(|| format!("No project or example named '{name}' (see list_projects)"))?;
            c.flush()?;
            if e.example { c.open_example(&e.path, &e.name)? } else { c.load(&e.path)? }
            Ok(format!("Opened {} '{}' ({} parts)", if e.example { "example" } else { "project" }, e.name, c.project.main.components.len()))
        }
        "new_project" => {
            let name = s(a, "name").ok_or("Missing 'name'")?;
            c.flush()?;
            c.new_project(name);
            let path = crate::library::project_path(&crate::library::unique_name(name));
            c.save(&path)?;
            Ok(format!("New empty project '{}' created and saved in the user's projects", c.title))
        }
        "list_blocks" => {
            let v: Vec<Value> = crate::library::list_blocks()
                .iter()
                .map(|b| json!({"name": b.name, "description": b.description, "parts": b.summary(), "connects_to": b.ext_summary(), "has_code": !b.code.is_empty()}))
                .collect();
            Ok(pretty(json!({"blocks": v, "folder": crate::library::blocks_dir().display().to_string()})))
        }
        "add_block" => {
            let name = s(a, "name").ok_or("Missing 'name'")?;
            let blk = crate::library::find_block(name).ok_or_else(|| format!("No block named '{name}' (see list_blocks)"))?;
            let (x, y) = match (i(a, "x"), i(a, "y")) {
                (Some(x), Some(y)) => (x as i32, y as i32),
                _ => {
                    // to the right of the existing circuit
                    let circ = c.circuit();
                    let right = circ.components.iter().map(|k| k.x + c.layout_of(k).w.ceil() as i32).max();
                    let top = circ.components.iter().map(|k| k.y).min().unwrap_or(0);
                    (right.map(|r| r + 4).unwrap_or(0), top)
                }
            };
            let p = crate::library::place_block(c, &blk, x, y, b(a, "connect").unwrap_or(true))?;
            c.fit_req = true;
            let created: Vec<Value> = p
                .ids
                .iter()
                .filter_map(|(_, id)| c.circuit().comp(*id).map(|k| json!({"id": id, "type": type_name(k), "label": k.label})))
                .collect();
            Ok(pretty(json!({"block": blk.name, "created": created, "connected": p.connected, "not_connected": p.skipped, "code": blk.code})))
        }
        "save_block" => {
            let name = s(a, "name").ok_or("Missing 'name'")?;
            let list = a.get("components").and_then(|v| v.as_array()).ok_or("Missing 'components'")?;
            let ids = list.iter().map(|v| resolve(c, v)).collect::<Result<Vec<u32>, String>>()?;
            let mut code = s(a, "code").unwrap_or("").to_string();
            if code.is_empty() && b(a, "include_arduino_code") == Some(true) {
                let circ = c.circuit();
                let ard = ids.iter().copied().find(|id| circ.comp(*id).is_some_and(|k| k.kind == Kind::Arduino)).or_else(|| {
                    circ.wires.iter().find_map(|w| {
                        let other = if ids.contains(&w.a.comp) && !ids.contains(&w.b.comp) { w.b.comp } else if ids.contains(&w.b.comp) && !ids.contains(&w.a.comp) { w.a.comp } else { return None };
                        circ.comp(other).filter(|k| k.kind == Kind::Arduino).map(|k| k.id)
                    })
                });
                code = ard.and_then(|id| circ.comp(id)).map(|k| k.code.clone()).ok_or("No Arduino inside or wired to these parts")?;
            }
            let blk = crate::library::block_from(c, &ids, name, s(a, "description").unwrap_or(""), &code)?;
            let path = crate::library::save_block(&blk, b(a, "replace") == Some(true))?;
            Ok(pretty(json!({"saved": blk.name, "parts": blk.summary(), "connects_to": blk.ext_summary(), "has_code": !blk.code.is_empty(), "file": path.display().to_string()})))
        }
        "load_project" => {
            let p = s(a, "path").ok_or("Missing 'path'")?;
            c.load(std::path::Path::new(p))?;
            Ok(format!("Loaded {p}"))
        }
        _ => Err(format!("Unknown tool '{name}'")),
    }
}
