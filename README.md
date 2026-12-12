**English** · [Turkish](README.tr.md)

# Circuitelier

A circuit workshop on your desktop: build, simulate and test circuits, from a single battery and LED up to an Arduino game or your own CPU, and let an AI design them with you.

Circuitelier is a visual circuit sandbox for Windows, written in Rust with egui. You can start from the very basics (a power source and a transistor) and work your way up through gates, adders and memory to a small computer. It simulates real electric current, logic gates and an Arduino Uno that runs real compiled sketches, with breadboards, displays, keypads, motors and buzzers you can actually hear. A built-in MCP server lets an AI assistant such as Claude build the circuit on your screen while you watch; then you can build it for real.

![Claude designing a circuit in Circuitelier over MCP](docs/images/ai-build.gif)

<sub>Claude builds a mood lamp through MCP: it adds the parts, lays them out, writes and uploads the Arduino code; then you turn the knob.</sub>

<table>
<tr>
<td width="50%"><img src="docs/images/traffic-light.gif" alt="Traffic light built from logic gates"><br><sub>A traffic light made of a counter and logic gates switching real LEDs</sub></td>
<td width="50%"><img src="docs/images/da4-processor.gif" alt="DA-4 processor computing Fibonacci"><br><sub>DA-4, a 4-bit CPU built from gates, running a Fibonacci program</sub></td>
</tr>
<tr>
<td><img src="docs/images/sensors-and-motion.gif" alt="Arduino with servo, motor and sensors"><br><sub>Turn the knob: the emulated Arduino moves the servo and updates the display</sub></td>
<td><img src="docs/images/displays.gif" alt="LCD and OLED displays"><br><sub>Real LCD and OLED libraries drawing a live voltage graph</sub></td>
</tr>
</table>

## Contents

- [Quick start (Windows)](#quick-start-windows)
- [Connect an AI](#connect-an-ai)
- [Where your files are](#where-your-files-are)
- [Languages](#languages)
- [Build from source](#build-from-source)
- [Features](#features)
- [Interface](#interface)
- [Projects and blocks](#projects-and-blocks)
- [Your own processor: DA-4 and assembly](#your-own-processor-da-4-and-assembly)
- [Arduino Uno](#arduino-uno)
- [Breadboard](#breadboard)
- [Sensors and motion](#sensors-and-motion)
- [Displays (LCD and OLED)](#displays-lcd-and-oled)
- [Keypad and keyboard](#keypad-and-keyboard)
- [Real sound](#real-sound)
- [Game: Meteor Hunter](#game-meteor-hunter)
- [Controls](#controls)
- [Designing Arduino projects with AI](#designing-arduino-projects-with-ai)
- [Circuit checker](#circuit-checker)
- [Code structure](#code-structure)
- [Contributing](#contributing)
- [License](#license)

## Quick start (Windows)

1. Download the latest `circuitelier-windows-x64.zip` from the [Releases page](https://github.com/SezerGNDZ/circuitelier/releases/latest).
2. Unzip it anywhere (your Desktop, a USB stick, ...).
3. Run `circuitelier.exe`.

There is no installer and you do not need admin rights.

Windows SmartScreen may warn you the first time, because the exe is not code-signed. Click **More info → Run anyway**.

**Optional:** to compile your own Arduino code, install [Arduino IDE 2](https://www.arduino.cc/en/software) (or `arduino-cli` with the `arduino:avr` core). The simulator works without it, and the examples come precompiled.

## Connect an AI

Circuitelier has a built-in [MCP](https://modelcontextprotocol.io) server. An AI assistant connected to it can place parts, draw wires, write and upload Arduino code and test the circuit, all in the window you are looking at.

### The easy way: the Connect AI window

Click **Connect AI** (the plug icon) in the toolbar.

![The Connect AI window](docs/images/connect.png)

The window has:

- **Connect Claude Code**: one click. If [Claude Code](https://claude.com/claude-code) is installed, it runs `claude mcp add` for you (for all your projects).
- **Add to Claude Desktop**: writes Circuitelier into Claude Desktop's settings file and keeps a `.bak` backup of the old one. Then **fully quit Claude Desktop** (right-click its tray icon → Quit) and start it again.

The window also shows the commands and settings below, ready to copy.

### Claude Code, by hand

Keep Circuitelier open and run once in a terminal:

```
claude mcp add --transport http circuitelier http://127.0.0.1:7878/mcp
```

Add `--scope user` to use it in every project, not just the current folder.

### Claude Desktop, by hand

In Claude Desktop open **Settings → Developer → Edit Config** and add Circuitelier to `mcpServers` (use the real path to your exe, with doubled backslashes):

```json
{
  "mcpServers": {
    "circuitelier": {
      "command": "C:\\path\\to\\circuitelier.exe",
      "args": ["--mcp"]
    }
  }
}
```

Save, then fully quit and restart Claude Desktop.

With `--mcp` the exe acts as a stdio MCP server: it opens the Circuitelier window if it is not running yet and forwards everything to it, so you and Claude always see the same circuit.

### Other clients (Cursor, VS Code, Windsurf, ...)

| Client supports | Use |
|---|---|
| HTTP servers (Streamable HTTP) | URL `http://127.0.0.1:7878/mcp` (Circuitelier must be running) |
| Servers started as a command (stdio) | command `C:\path\to\circuitelier.exe`, arguments `--mcp` |

The server listens only on `127.0.0.1`, so it can be reached from this computer only. To use another port, set the environment variable `CIRCUITELIER_MCP_PORT` (the old `DEVRE_MCP_PORT` still works).

### Things to try

- "Build a 4-bit counter and test it with a truth table."
- "Design a traffic light on a breadboard with an Arduino and check the circuit before I build it."
- "Make a fan that a button turns on and off; a potentiometer sets the speed and an LCD shows the state."

Claude places the parts, wires them up and tests the result. You watch all of it on screen.

### Troubleshooting

| Problem | Fix |
|---|---|
| "Server not found" / cannot connect (HTTP) | Circuitelier must be running when you use the HTTP URL. Start it, then retry. |
| Claude Desktop does not show Circuitelier | Quit Claude Desktop completely from the tray icon (closing the window is not enough) and start it again. Check that the exe path in the config is correct. |
| Port 7878 is already in use | Set `CIRCUITELIER_MCP_PORT` to another port, and use the same port in the client URL (`http://127.0.0.1:<port>/mcp`). |

## Where your files are

Everything is kept in `Documents\Circuitelier\`:

| Path | Contents |
|---|---|
| `Projects\` | your projects (saved automatically) |
| `Blocks\` | your reusable blocks |
| `Trash\` | deleted projects and blocks (move them back from here to restore) |
| `settings.json` | theme, language and other preferences |

If you used an earlier version, its project library is copied over automatically on first start. The old folder is left untouched.

To keep the library somewhere else, set the environment variable `CIRCUITELIER_LIBRARY` to a folder.

## Languages

The interface is available in English, Turkish, German, Spanish, French and Portuguese. Circuitelier starts in your system language (English if it is not one of these). To switch, click the **globe** button in the toolbar; the choice is remembered.

### Help translate

Translations live in `i18n/<lang>.json` (for example `i18n/de.json`). The key of each entry is the English text exactly as it appears in the source code, the value is the translation:

```json
{ "Connect AI": "KI verbinden" }
```

A helper script finds what is missing:

```
python tools/i18n.py check          # missing / unused strings for every language
python tools/i18n.py check de       # only German
python tools/i18n.py template de    # writes i18n/de.missing.json with the missing strings
python tools/i18n.py merge de       # merges the filled-in i18n/de.missing.json into i18n/de.json
```

Keep placeholders such as `{name}` unchanged in the translation. Strings that are not translated show up in English.

## Build from source

1. Install Rust with [rustup](https://rustup.rs).
2. In the repository folder run:

   ```
   cargo build --release
   ```

3. The exe is at `target/release/circuitelier.exe`.

Run it from the repository root (for example with `cargo run --release`), or copy the `examples/` folder next to the exe, so the examples are found.

## Features

- **Real electric (current) layer:** battery, switch, push button, bulb, resistor, LED, diode, relay, voltmeter, ammeter.
  Current flows only through a closed loop (out of the battery's + terminal and back into its −). Voltages and currents are
  computed with Ohm's and Kirchhoff's laws: a bulb glows according to its power, an LED without a resistor burns out, a short
  circuit gives a warning. Moving dots on the wires show the current flowing. Bridges between electricity and logic: the
  *voltage sensor* (electricity → 0/1) and the *electronic switch* (0/1 → electricity).
- **Automatic wire routing:** wires never pass through parts and different signals never share a track (they only cross at
  right angles). Branches of the same signal split off a common trunk, and a ● junction dot marks where they join.
  No dot means the wires are not connected, they only cross.
- **Schematic symbols:** gates, transistors, battery, resistor, bulb and similar parts are drawn with the standard symbols of
  real schematics, without boxes. Only integrated circuits (RAM, ALU, counter, ...) are drawn as boxes.
- **Parts (72 ready-made components):**
  - *Electrical:* battery, switch, push button, bulb, resistor, LED (4 colors), diode, relay, voltmeter, ammeter, voltage sensor,
    electronic switch, breadboard, potentiometer, light sensor (LDR), RGB LED, 7-segment display, buzzer, DC motor, servo motor,
    NPN transistor, 4x4 keypad
  - *Microcontroller and displays:* Arduino Uno, LCD 16x2, LCD 16x2 (I2C), OLED 128x64
  - *Logic basics:* power source (1), switch, button, lamp, clock
  - *Transistors:* NPN, PNP
  - *Logic gates:* BUF, NOT, AND, OR, NAND, NOR, XOR, XNOR, AND3, OR3, delay
  - *Memory:* SR latch, D / JK / T flip-flop, 4- and 8-bit register, 4-bit counter, shift register, RAM 16×4, ROM 16×8
  - *Arithmetic:* half/full adder, 4-bit adder, comparator, 4-bit ALU (add, subtract, AND, OR)
  - *Routing:* MUX 2:1 and 4:1, DEMUX 1:4, decoder 2→4 and 3→8, priority encoder
  - *Input/output:* number input (0–F), random, input/output pin, hex display, number display (0–255), 7-segment
  - On multi-bit pins, bit 0 (D0, A0, Q0) is the least significant bit. Clocked parts act on the rising edge of CLK.
- **Simulation:** every basic element has a 1-tick delay, so latches, flip-flops and oscillators work. The speed is adjustable and
  you can also step tick by tick.
- **Your own components:** with "+ New component" you place input/output pins inside, then use it in the main circuit as a single
  part. Components can be nested.
- **Projects:** projects save themselves and open from the gallery (see below). Undo/redo is available.
- **MCP server:** while the app is open it runs at `http://127.0.0.1:7878/mcp` (reachable from this computer only). See
  [Connect an AI](#connect-an-ai).

### Examples

The examples are in `examples/` and appear at the bottom of the project gallery.

| Example | File | What it shows |
|---|---|---|
| Arduino Demo | `arduino-demo.json` | blinking LED, PWM "breathing" LED, mode button, analog reading on the serial monitor |
| Breadboard: First Circuit | `breadboard-first-circuit.json` | an LED blinking on a breadboard, speed from a potentiometer |
| DA-4 Processor | `da4-processor.json` | a 4-bit CPU built from the app's own parts |
| Displays | `displays.json` | LCD and OLED showing a potentiometer voltage |
| Meteor Hunter | `meteor-hunter.json`, `meteor-hunter.ino` | a small space game |
| Music Box | `music-box.json`, `music-box.ino` | three buzzers playing three voices at once |
| Sensors and Motion | `sensors-and-motion.json` | potentiometer, LDR, servo, RGB LED, motor, 7-segment, buzzer |
| Traffic Light | `traffic-light.json` | a clock and counter drive logic gates that switch red, yellow and green LEDs |

## Interface

![Dark theme: a breadboard circuit with real wire colors](docs/images/ui-dark.png)

- **Toolbar:** grouped buttons with icons. Simulation (run, step, reset, speed), editing (undo, redo, clear), view (fit, check, sound),
  plus **Connect AI**, the language (globe) button and help. Hover over any button to see what it does.
- **Dark / light theme:** the sun/moon button at the top right. The choice is remembered.
- **Left panel:**
  - A search box at the top (Ctrl+F). It matches both the English names and the names in your interface language, and ignores
    case and accents. Enter picks the first result.
  - The 8 most recently used parts are shown as icons.
  - Hovering over a part opens a preview card: a large icon, its pins and a description.
  - Click a part and then click on the canvas, or simply **drag it onto the canvas**. Blocks can be dragged too.
- **Right panel:**
  - The selected part's icon and name, its label, settings and measurements, in a two-column layout.
  - Arduino code is **syntax highlighted**: keywords, types, functions, constants, numbers, strings and comments each have their
    own color. Lines are numbered. If compilation fails, the faulty line is marked in red. DA-4 assembly is highlighted too.
- **Canvas:**
  - **Real wire colors:** ground (GND) is black, supply (5V, +) red, signals yellow, green, blue, orange... Wires going to the same
    Arduino pin share a color. Use the same colors when you build it for real and nothing gets mixed up. Turn this off (in the
    right-click menu) to get the old style, where wires turn blue when current flows.
  - Hover over a wire to see where it goes from and to, its voltage and its current.
  - **Right-click menu:** on a part: rotate, copy, duplicate, save as block, delete; on a wire: delete; on empty space: paste,
    select all, fit.
  - **Copy / paste:** Ctrl+C, Ctrl+X, Ctrl+V (pastes at the mouse position), Ctrl+D duplicate, Ctrl+A select all. Selected parts
    are copied together with the wires between them.
  - Zoom buttons at the bottom right (−, %, +, fit) and a **minimap** when the circuit does not fit on screen (click or drag it).

![Light theme: syntax-highlighted Arduino code](docs/images/ui-light.png)

## Projects and blocks

Everything is kept in `Documents\Circuitelier` (see [Where your files are](#where-your-files-are)).

### Project gallery

The gallery appears when the app starts (and from the **My projects** button in the toolbar).

- **Cards:** each project shows a small picture of the circuit, its name, when it was last edited and how many parts it has.
  Click to open it.
- **Right-click:** rename, make a copy, delete.
  - A deleted project is moved to the `Trash` folder and can be restored from there.
- **Autosave:** a project saves itself about a second after every change. The right end of the status bar shows the
  project's name and "✔ saved".
- **New project:** a circuit started without a name is saved as "New project" on its first change. **Clear** starts a new
  project; the old project stays as it is in its file.
- **Examples:** at the bottom of the gallery. An opened example is copied into your projects as soon as you change it; the
  original example is never modified.
- **File menu:**
  - **Save as…** saves the project as a `.json` file anywhere on your computer.
  - **Open from file…** opens such a file. These files are not saved automatically; save them with Ctrl+S.

### Blocks (My blocks)

A block is a group of parts you can reuse in any project: an LED with its resistor, a sound block with 3 buzzers, a motor driver...

- **Saving:**
  1. Select parts on the canvas (drag a box around them).
  2. In the left panel press **+ Save selection as block**, and give it a name and a description.
  3. If the selection is connected to an Arduino, you can tick **Keep the Arduino code too**.
- **Using:**
  1. In the left panel pick the block under **My blocks**.
  2. Click somewhere on the canvas. A semi-transparent preview of the block is shown before you place it.
- **External connections:**
  - Wires that leave the selection (for example to the Arduino's D10 or GND pin) are remembered with the block.
  - When the block is placed in a project with exactly one Arduino, it connects to the same pins by itself.
  - If a pin is already in use, or there is no Arduino in the circuit, the status bar lists what could not be connected.
- **Code:** if the block has code, it is shown in a window when you place it. From there you can copy it to the clipboard or
  upload it to the Arduino with one click.
- **Deleting:** right-click the block, **Delete**. The block is moved to the `Trash` folder.

"This project's components" (**My components**) are sub-circuits with pins built from logic parts. They belong to that project only; to use one in
another project, select it and save it as a block.

### With AI

Claude uses the same features:

| Tool | What it does |
|---|---|
| `new_project` | Starts a new design with a name. |
| `list_projects` / `open_project` | Lists and opens earlier work and the examples. |
| `save_project` | With `name`, saves it under that name in your projects; with `path`, exports it. |
| `list_blocks` / `add_block` | Lists the blocks in the library and places one. |
| `save_block` | Saves parts it built as a block. |

![Project gallery](docs/images/gallery.png)

## Your own processor: DA-4 and assembly

`examples/da4-processor.json` is a 4-bit processor built entirely from the app's own parts: program counter (PC), ROM,
instruction decoder (control), ALU, A register, RAM, flags (C, Z) and output. Every part is a custom component, so you can
"edit" it to step inside and see how it works.

Select the ROM, type your code into the **Assembly** box in the right panel and press **Assemble → ROM**. While it runs, the
instruction being executed is shown above the ROM (for example `► ADD 1`).

| Code | Instruction | Meaning |
|---|---|---|
| 0 | `NOP` | nothing |
| 1 | `ST n` | RAM[n] ← A |
| 2 | `LDI n` | A ← n |
| 3 | `LD n` | A ← RAM[n] |
| 4 | `ADDI n` | A ← A + n (C, Z) |
| 5 | `ADD n` | A ← A + RAM[n] (C, Z) |
| 6 | `SUBI n` | A ← A − n (C = no borrow, Z) |
| 7 | `SUB n` | A ← A − RAM[n] |
| 8 | `OUT` | OUTPUT ← A |
| 9 | `JMP n` | jump to address n |
| A / B | `JC n` / `JZ n` | jump if C=1 / Z=1 |
| C | `HLT` | halt |
| D / E | `JNZ n` / `JNC n` | jump if Z=0 / C=0 |

Labels (`loop:`), `;` comments, `0x0C` / `0b1100` numbers and `.db` raw bytes are supported. A program is at most 16 bytes,
data is 16 × 4 bits. Example: Fibonacci (1 2 3 5 8 13, stops when it overflows).

![DA-4 Processor](docs/images/da4-processor.gif)

## Arduino Uno

The **Arduino Uno** in the "Microcontroller" category works like a real ATmega328P. It runs a program compiled with the real
compiler instruction by instruction, at 16 MHz and in real time:

- `digitalWrite` / `digitalRead`, `INPUT_PULLUP`
- `analogWrite` (PWM: 3, 5, 6, 9, 10, 11)
- `analogRead` (A0–A5, 10 bit)
- `millis` / `delay` / `micros`
- `Serial` (serial monitor)
- interrupts (`attachInterrupt`, timers)

The pins are connected to the electric layer and behave physically like a real board:

- **Output pin:** a 5 V source with ~25 Ω internal resistance, relative to GND.
- **Current limit:** you get a warning if more than 40 mA is drawn from a pin. Do not forget the resistor.
- **LED on PWM:** its brightness is proportional to the duty cycle. The solver splits the PWM period into phases and averages them.
- **Board boundary:** the current loop has to close through the board's GND.

Click the board. The right panel has:

- **Code editor:** choose **Arduino C++** or **AVR Assembly** as the language.
- **▶ Compile & Upload:** compiling takes a few seconds.
- A **RESET** button.
- **Serial monitor:** shows what the board prints; you can also send text to the board.
- **Pin table:** shows each pin's voltage and current.

To compile, **Arduino IDE 2** must be installed on the computer. The `arduino-cli` inside it is found automatically; if it is
somewhere else, put its path in the `CIRCUITELIER_ARDUINO_CLI` environment variable. The compiled program is saved in the project file,
so opening the project again does not need a recompile.

Example: `examples/arduino-demo.json`. The red LED blinks, the green LED "breathes" with PWM, the MODE button switches modes, and
A0 reads a voltage divider and prints it to the serial monitor.

![Arduino Demo](docs/images/arduino-demo.png)

The AI can also write and upload code over MCP:

- `upload_sketch`: compiles the code and uploads it to the board.
- `serial`: reads from and writes to the serial port.
- `select`: shows the user a part on screen.
- `get_circuit`: also returns the pin states.

### EEPROM (persistent memory)

The board's 1 KB EEPROM works like the real one. High scores, settings, counters and anything else that must survive a power-off
go here.

```cpp
#include <EEPROM.h>
int highScore;
EEPROM.get(0, highScore);   // read (every byte of a new chip is 0xFF)
EEPROM.put(0, highScore);   // write (only writes the bytes that changed)
```

- **Persistent:** it is not erased by RESET, by uploading new code, or by closing and reopening the program.
  - It is written to the project file automatically. In a new circuit, save the project once first.
- **Real timing:** writing a byte takes 3.4 ms. With back-to-back writes the CPU waits for the previous write to finish.
- **Wear:** the right panel shows the total number of writes and the most-written cell.
  - A real cell lasts about 100,000 writes.
  - So write only when the value changes, not on every loop (`EEPROM.put` / `update`).
- **Erase:** the button in the right panel sets every byte to 0xFF, like a new chip.
- **MCP:**
  - `get_circuit` returns the used part of the EEPROM and the write counts.
  - `update_component {erase_eeprom: true}` erases the EEPROM.

## Breadboard

Works like a real solderless breadboard:

- **Strips:** holes a–e in the same column are connected, and so are holes f–j. The center channel separates the two.
- **Rails:** the + / − rails at the top and bottom run the full length.
- **Plugging in:** place a part on the board so its legs land in the holes. It connects without any wires.
- **Jumper wire:** draw a normal wire from an Arduino pin to a hole.
- **Visual hints:** strips with something plugged in light up green. Hovering over a hole highlights its strip in yellow and shows its
  name and voltage.
- **Moving:** when you move the board, the parts on it move along.

Example: `examples/breadboard-first-circuit.json`. D13 → 220 Ω → LED blinks. A potentiometer sets the speed, a button stops and
starts it.

![Breadboard: First Circuit](docs/images/breadboard-first-circuit.png)

The AI can plug a part straight into a hole: `"at": "bb.a5"` in `build`.

## Sensors and motion

Real parts you can connect to the Arduino:

| Part | Pins | How it works |
|---|---|---|
| Potentiometer | 1, W, 2 | Adjustable resistor. 1 → 5V, 2 → GND, W → analog pin. Turn the mouse wheel over it. |
| Light sensor (LDR) | 1, 2 | ~1 MΩ in the dark, ~1 kΩ in bright light. Build a divider with 10 kΩ. Set the light with the mouse wheel. |
| RGB LED | R, G, B, K | Common cathode. A separate resistor for each color. The colors mix. |
| 7-segment | a–g, dp, COM | A real LED display (common cathode). 220 Ω per segment. |
| Buzzer | +, − | Beeps when current flows. Shows the note played with `tone(pin, Hz)`. |
| DC motor | 1, 2 | ~20 Ω, draws 200 mA. Drive it through a transistor, not straight from a pin. Speed and direction follow the current. |
| Servo | SIG, V+, GND | A 544–2400 µs pulse every 20 ms → 0–180°. The pulse width is really measured. |
| NPN transistor | C, B, E | β = 100. Cut off when the base current is small, saturated when it is large. |

Example: `examples/sensors-and-motion.json`.

- The potentiometer turns the servo and shows 0–9 on the 7-segment display.
- The light sensor sets the color of the RGB LED and the speed of the motor.
- The buzzer plays a note matching the setting every two seconds.
- The motor is driven through a transistor and has a protection diode.

![Sensors and Motion](docs/images/sensors-and-motion.gif)

## Displays (LCD and OLED)

The "Microcontroller" category has three displays. They decode the commands of the real chips, so code written with the real
Arduino libraries works as is. The same code runs on a real board too.

| Display | Pins | Code |
|---|---|---|
| LCD 16x2 | VSS VDD V0 RS RW E D0–D7 A K (16 pins) | `LiquidCrystal lcd(rs, e, d4, d5, d6, d7);` |
| LCD 16x2 (I2C) | GND VCC SDA SCL | `LiquidCrystal_I2C lcd(0x27, 16, 2);` |
| OLED 128x64 | GND VCC SCL SDA | `Adafruit_SSD1306 oled(128, 64, &Wire, -1);` |

- **LCD 16x2:** works like the HD44780 chip.
  - 4-bit and 8-bit mode, cursor, blink and scrolling are supported.
  - Up to 8 custom characters can be defined with `createChar`.
  - The backlight is powered through the A–K pins.
  - As on the real chip, after `createChar` you need `setCursor` or `clear` before writing.
  - It has the same problems as a real LCD, for the same reasons (see the table below).
- **I2C displays:** connect SDA → A4 and SCL → A5 (the Uno's I2C pins).
  - Two displays can share the same bus.
  - Addresses: LCD 0x27 (or 0x3F), OLED 0x3C (or 0x3D). Change them in the right panel.
  - With the wrong address in the code the display does not respond, just like on a real board.
- **OLED:** works like the SSD1306 chip. The color can be white, blue or yellow-blue.
- **Libraries:**
  - `LiquidCrystal` and `LiquidCrystal_I2C` are the ones installed on your computer.
  - **The real libraries are used:** if Adafruit SSD1306 + GFX, Keypad and Servo are installed, the compiler uses them.
    - To install them use the Library Manager in the Arduino IDE, or: `arduino-cli lib install "Adafruit SSD1306" "Keypad"`.
    - Servo comes with the Arduino IDE; the program also points the compiler to the IDE's library folder.
  - **Fallbacks:** for libraries that are not installed, small versions shipped with the program are used (the `libs/` folder).
    - They have the same interface, so your code compiles unchanged.
  - **Compiler message:** says which library was used, with "(fallback)" when a fallback was used.
  - All the real libraries have been tested in the emulator; the Displays example and Meteor Hunter run with them.
- **MCP readings:**
  - LCD: returns the two lines of text (`lines`).
  - OLED: returns the number of lit pixels and a rough picture (`image`).
  - This is how the AI can read what is on the display.

Example: `examples/displays.json`. The potentiometer's voltage appears on both displays:

- On the LCD as a number and a filling bar.
- On the OLED as a big number and a scrolling graph.

![Displays](docs/images/displays.gif)

### Why does my LCD show garbage?

The HD44780 chip inside the LCD and the display glass behave like the real thing. Every odd picture you see on a real LCD
appears here for the same reason:

| What you see | Cause | Fix |
|---|---|---|
| Nothing at all (backlight is on) | V0 floating: contrast voltage (VDD − V0) too low | Connect V0 to the middle pin of a 10 kΩ pot and turn it |
| Text is there but empty cells are dark boxes | V0 straight to GND: contrast too high | A pot, or ~1 kΩ to GND |
| 16 filled boxes on the top line, bottom line empty | The chip was never initialized (it starts in one-line mode) | Check the E/RS wires, `lcd.begin(16, 2)` |
| No text ever appears | RW floating: the internal pull-up puts the chip in read mode | Connect RW to GND |
| Wrong letters, katakana, ¥, → | Data wires in the wrong order or one broken (a floating pin reads as 1) | Check the D4–D7 order |
| Half the text shifted / corrupted | A command arrived while the chip was busy (37 µs, clear 1.52 ms) or in the first 15 ms after power-up | Wait between commands; the right panel counts lost commands |
| Dim backlight | Too little current on pin A (resistor too large or PWM too low) | ~220 Ω, adjust with `analogWrite` |

- **Contrast:** the I2C backpack has a contrast trimpot. Set it in the right panel.
- **Character ROM:** like the real chip, it has Japanese katakana, Greek letters and symbols in addition to ASCII.
  - For example `lcd.write(0xE4)` → µ, `lcd.write(223)` → degree sign.

## Keypad and keyboard

The **4x4 keypad** is a 16-key membrane keypad. Pressing a key connects that key's row wire (R1–R4) to its column wire (C1–C4).
The Arduino finds the pressed key by pulling the columns LOW one after another and reading the rows. This scan takes
microseconds, and it really happens here too.

```cpp
#include <Keypad.h>
char keys[4][4] = {{'1','2','3','A'}, {'4','5','6','B'}, {'7','8','9','C'}, {'*','0','#','D'}};
byte rowPins[4] = {9, 8, 7, 6}, colPins[4] = {5, 4, 3, 2};
Keypad pad = Keypad(makeKeymap(keys), rowPins, colPins, 4, 4);
char k = pad.getKey();   // newly pressed key (0 if none)
```

- **Pressing keys:**
  - Click a key with the mouse.
  - Or press **0–9, A–D, \* and #** on your computer keyboard; keys can be held down.
  - Held keys are read with `getKeys()` (states: PRESSED, HOLD).
- **Assigning a keyboard key to a button:**
  - In the right panel click the "Keyboard key:" button, then press a key (arrow keys, Space, letters).
  - While the simulation runs, that key presses the button. Handy for games.

## Real sound

Buzzers are **really heard** through your computer's speakers.

- **Buzzer wired straight to an Arduino pin:** every moment the pin switches on or off is recorded and played back exactly.
  - `tone()` melodies, sliding sounds, very short beeps and sounds made by hand with `digitalWrite` sound just as they would on a
    real board.
  - A constant HIGH beeps at 2300 Hz (like an active buzzer).
- **Buzzer driven some other way** (through a transistor, for example): plays at the measured frequency.
- **When it plays:** sound is produced only while the simulation is running.
- **Sound button (toolbar):** click to turn sound on/off. Turn the mouse wheel over it to set the volume.

## Game: Meteor Hunter

`examples/meteor-hunter.json` (the code is also in `examples/meteor-hunter.ino`):

- **Parts:** a small space game written with an Arduino, an OLED, an I2C LCD, a keypad and a buzzer.
- **Gameplay:** shoot the meteors with your ship. Small meteors are worth more points. Every 150 points you level up and the
  meteors get faster. You have 3 lives.
- **Controls:** **2** up, **8** down, **5** fire (hold it), **\*** start / pause. All of them work from the computer keyboard.
- **High score:** written to the EEPROM when the game ends. It survives closing and reopening the program.
  - Holding **D** for 2 seconds on the title screen clears the high score.
- **OLED:** the playfield. The yellow strip at the top shows the score and lives.
- **LCD:** score, level, high score and hearts drawn with custom characters.
- **Buzzer:** sounds for shooting, explosions, getting hit, leveling up and game over. The sounds play in the background
  without pausing the game.

![Meteor Hunter](docs/images/meteor-hunter.png)

### Example: Music Box (3 buzzers, 3 voices)

`examples/music-box.json` (the code is also in `examples/music-box.ino`). Three buzzers play melody, harmony and bass at the
same time.

- **Why not `tone()`:** `tone()` makes sound on only one pin at a time. Here the sound is generated in a Timer2 interrupt, 16,000
  times a second: each buzzer has its own phase counter, and the counter's top bit is written to the pin. It works exactly the
  same on a real board.
- **Wiring:**
  - The buzzers are on D10 (melody), D11 (harmony) and D12 (bass), each with a 100 Ω resistor.
  - The keypad is on D2–D9, the I2C LCD on A4/A5.
  - The LED on D13 lights up on the beat.
- **Piano:**
  - Keys 1–0 play from C up to the E of the next octave. `*` moves one octave down, `#` one octave up.
  - Pressing three keys at once plays a chord, and the LCD shows its name (e.g. "Chord: A minor").
- **Songs:**
  - A: Canon in D (Pachelbel; the second voice comes in two bars later)
  - B: Ode to Joy
  - C: Minuet in G
  - D: Plevne March
  - Pressing the same letter again stops the song. The LCD shows the song's name, its progress and the note each voice is playing.
- **Keypad ghosting:** on a matrix keypad without diodes, pressing three corners of a rectangle (for example 1, 4, 6) makes the
  fourth corner (3) read as pressed too. The emulator reproduces this like the real thing; for A minor (A C E) use keys such as
  6, 8, 0 that do not form a row/column rectangle.
- **LCD:** the ♪ sign is a custom character drawn with `createChar`.

![Music Box](docs/images/music-box.png)

## Controls

| Action | How |
|---|---|
| Place a part | Pick it on the left, click the canvas, or drag it onto the canvas (Esc / right-click: cancel) |
| Search parts | Ctrl+F |
| Draw a wire | Drag from one pin to another |
| Move / select | Drag a part / draw a box on empty space |
| Toggle a switch | Click (hold for a push button) |
| Rotate | R (the selected part, or before placing) |
| See measurements | Hover over an electrical part (voltage, current, power) |
| Delete | Delete, or right-click → Delete |
| Right-click menu | Right-click a part, a wire or empty space |
| Pan / zoom | Drag with the right or middle button / mouse wheel / buttons at the bottom right; F: fit the whole circuit |
| Check the circuit | **Check** in the toolbar |
| Potentiometer / LDR | Hover over it and turn the mouse wheel |
| Keypad | Click a key, or press 0–9, A–D, \*, # on the keyboard |
| Sound | Sound button: on/off; mouse wheel over it: volume |
| Step into a component | Double-click |
| Shortcuts | Ctrl+Z/Y undo/redo, Ctrl+C/X/V copy/cut/paste, Ctrl+D duplicate, Ctrl+A select all, Space run/pause, Ctrl+S save |
| Theme | The sun/moon button at the top right |
| Language | The globe button in the toolbar |

## Designing Arduino projects with AI

Once an AI is connected (see [Connect an AI](#connect-an-ai)), ask for something like "Make a fan that a button turns on and
off; a potentiometer sets the speed and an LCD shows the state." Claude works with these tools:

| Tool | What it does |
|---|---|
| `add_module` | Adds a ready-made building block with the right connections and gives its code. If no pin is given, it picks a suitable free one. |
| `build` (without x/y) | Adds the other parts; they are placed automatically. |
| `check_circuit` | Checks the circuit before you build it for real (see below). |
| `auto_layout` | Tidies up a messy circuit. |

- **Ready-made modules:**
  - LED (with its resistor), button (INPUT_PULLUP), potentiometer, LDR (with its divider), buzzer, servo.
  - RGB LED, DC motor (transistor + diode), 7-segment, keypad.
  - I2C LCD, OLED, parallel LCD (with contrast pot and RW).
- **Pin choice:** a PWM pin is chosen for motors and RGB LEDs, an analog pin for pots and LDRs.
  - If there is a servo, D9/D10 are not used for PWM: the Servo library takes Timer1, and `analogWrite` does not work there on a
    real board.
- **Automatic layout:**
  - Parts are lined up with the Arduino pin they connect to: those on digital pins above the board, those on analog/I2C pins below.
  - Parts such as an LED behind a resistor move to an outer row. This keeps wires short and free of crossings.

## Circuit checker

The **Check** button in the toolbar (and `check_circuit` for the AI) looks over the circuit the way an experienced person would.
Every problem found comes with how to fix it. Click a line to select the part involved.

- **Error** (the circuit will not work or something will burn):
  - LED without a resistor or drawing too much current, a pin over 40 mA
  - motor wired straight to a pin, servo power taken from a pin, transistor base without a resistor
  - no common ground between the battery's − terminal and the Arduino's GND
  - I2C display not on A4/A5 or wired the wrong way round, two devices on the same I2C address
  - LCD with RW left floating
  - two output pins connected together, short circuit
- **Warning:**
  - floating button input without a pull-up
  - a pin over 20 mA
  - motor without a protection diode
  - LDR without a divider resistor
  - LCD with V0 left floating
  - the 500 mA USB limit, more than one servo powered from 5V
- **Info:** unconnected parts, a board with no program uploaded.

Currents and pin modes are measured from the simulation, so uploading the code first gives the most accurate result.

## Code structure

- `src/main.rs`: entry point (window, or the `--mcp` stdio bridge)
- `src/model.rs`: part kinds, circuit and project data structures, pin layout
- `src/sim.rs`: simulation (flattens the circuit into a netlist and runs it tick by tick)
- `src/elec.rs`: electrical solver (nodal analysis, Gaussian elimination, diode/LED model, relay)
- `src/icons.rs`: vector icons and schematic symbols drawn in code
- `src/asm.rs`: DA-4 assembler and disassembler
- `src/avr.rs`: ATmega328P emulator (AVR instruction set, timers, PWM, ADC, USART, I2C (TWI), EEPROM, interrupts)
- `src/screen.rs`: display chips (HD44780 LCD, PCF8574 I2C backpack, SSD1306 OLED), contrast model
- `src/font.rs`: the LCD's 5x7 character ROM (ASCII, katakana, symbols)
- `src/audio.rs`: sound output (Windows waveOut; the buzzer's waveform)
- `src/arduino.rs`: C++ / assembly compilation with arduino-cli
- `src/router.rs`: automatic wire router (A*: avoids parts, different signals never overlap)
- `src/engine.rs`: editing operations, undo, saving (shared by the UI and MCP)
- `src/mcp.rs`: MCP server and its tools
- `src/bridge.rs`: the `--mcp` stdio bridge (starts the app if needed and forwards to its HTTP endpoint)
- `src/check.rs`: circuit checker (design rules)
- `src/autolayout.rs`: automatic layout
- `src/modules.rs`: ready-made modules (connections and code snippets)
- `src/library.rs`: My projects and My blocks (files, autosave location, block placement, migration from the old library)
- `src/i18n.rs`: translations, `t()` / `tf!`, language setting
- `src/ui.rs`: the visual editor (egui)
- `src/ui/gallery.rs`: project gallery and block panel
- `src/ui/theme.rs`: dark and light theme, settings file (`settings.json`)
- `src/ui/toolbar.rs`: the toolbar and its drawn icons
- `src/ui/palette.rs`: left panel (search, recent parts, preview, drag and drop)
- `src/ui/code.rs`: syntax-highlighting code editor, line numbers, error line
- `src/ui/canvas_tools.rs`: wire colors, right-click menu, copy/paste, zoom, minimap
- `src/ui/connect.rs`: the Connect AI window
- `src/blink.hex`: the precompiled default program (Blink) a new Arduino starts with
- `libs/`: compatible Arduino libraries shipped with the program (graphics, OLED, Keypad, Servo)
- `i18n/*.json`: translations, keyed by the English text
- `tools/i18n.py`: translation helper (`check`, `template`, `merge`)
- `examples/`: example projects
- `docs/images/`: screenshots

## Contributing

Bug reports, ideas and pull requests are welcome. Please open an issue first for larger changes.

- Build and run with `cargo run --release` from the repository root.
- Translations are an easy way to start: see [Help translate](#help-translate).
- User-facing text in the code is written in English inside `t("...")` / `tf!("...")`, so it can be translated.

## License

Circuitelier is free software, licensed under the GNU General Public License v3.0 or later (GPL-3.0-or-later). See [LICENSE](LICENSE).
