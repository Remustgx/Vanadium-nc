# VANADIUM NC — industrial-style CNC control (Rust)

![VANADIUM NC](assets/vanadium-bandeau-sombre.png)

🇫🇷 [Version française](README.fr.md)

> [!WARNING]
> **VANADIUM NC moves a real cutting machine.** Software in development (version 0.x), provided **without any warranty** (GPL-3.0 license). Always test **dry** first (tool up, no part), keep a **hardware emergency stop** within reach and never leave the machine unattended. See [Safety](#safety).

![VANADIUM NC: all pages from POWER UP to MACHINE › CALIBRATION](docs/screenshots/tour.gif)

<details>
<summary><b>Screenshots in full size</b> (all pages, in the order of the mode keys)</summary>

**POWER UP (homing)**
![POWER UP (homing)](docs/screenshots/01-powerup.png)

**EDIT**
![EDIT](docs/screenshots/02-edit.png)

**MEMORY · PROGRAM**
![MEMORY · PROGRAM](docs/screenshots/03-mem-prog.png)

**MEMORY · GRAPHICS**
![MEMORY · GRAPHICS](docs/screenshots/04-mem-gfx.png)

**MEMORY · PROGRAM CHECK**
![MEMORY · PROGRAM CHECK](docs/screenshots/05-mem-check.png)

**MDI**
![MDI](docs/screenshots/06-mdi.png)

**JOG**
![JOG](docs/screenshots/07-jog.png)

**JOG · 5 axes (X Y Z A C)** — A and C in degrees, continuous rotation shown modulo 360°
![JOG 5 axes](docs/screenshots/07b-jog-5-axes.png)

**OFFSET**
![OFFSET](docs/screenshots/08-offset.png)

**OFFSET · 6 axes** — axis selector for the zero, A B C on the row of each offset
![OFFSET 6 axes](docs/screenshots/08b-offset-6-axes.png)

**TOOL**
![TOOL](docs/screenshots/09-tool.png)

**VPS · PROBING**
![VPS · PROBING](docs/screenshots/10-vps-probe.png)

**VPS · TOOLPATHS**
![VPS · TOOLPATHS](docs/screenshots/11-vps-paths.png)

**LIST PROG**
![LIST PROG](docs/screenshots/12-listprog.png)

**MACHINE · CALIBRATION**
![MACHINE · CALIBRATION](docs/screenshots/13-m-calib.png)
</details>

### ⬇ Download (latest version)
| System | Installer (menu shortcut, uninstall) | Without installation |
|---|---|---|
| 🪟 Windows 10 / 11 | [vanadium-nc-windows-x86_64-setup.exe](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-windows-x86_64-setup.exe) | [.zip](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-windows-x86_64.zip) |
| 🐧 Linux PC (Ubuntu, Debian) | [vanadium-nc_amd64.deb](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_amd64.deb) · [AppImage](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-x86_64.AppImage) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-linux-x86_64.tar.gz) |
| 🍓 Raspberry Pi 4 / 5 (64-bit OS) | [vanadium-nc_arm64.deb](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_arm64.deb) · [AppImage](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-aarch64.AppImage) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-linux-arm64-raspberry-pi.tar.gz) |
| 🍎 macOS (Apple Silicon and Intel) | [vanadium-nc-macos-universal.dmg](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-macos-universal.dmg) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-macos-universal.tar.gz) |
| 🌐 Web test version (simulators only) | [▶ open in the browser](https://remustgx.github.io/Vanadium-nc/) | [vanadium-nc-web.zip](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-web.zip) |

All versions: [Releases](https://github.com/Remustgx/Vanadium-nc/releases). Once installed, the app updates itself (**UPDATE** button).

### 🧪 Test your board and tell us if it works!
VANADIUM NC talks to many boards (GRBL 1.1, grblHAL, grbl-Mega-5X, Grbl_ESP32, FluidNC, Smoothieware), but only one real machine has tried it so far. **Your test helps everyone**: even a plain "it works" is valuable.

1. Plug in your board, CONNECT then POWER UP (homing), try the jog and a small program **dry** (tool up, no part).
2. Tell us the result: **[✍️ send a board report](https://github.com/Remustgx/Vanadium-nc/issues/new?title=%5BBoard%5D%20&body=%2A%2ABoard%2A%2A%20%28e.g.%20Arduino%20Mega%202560%2C%20BTT%20SKR%2C%20ESP32%E2%80%A6%29%3A%0A%0A%2A%2AFirmware%20and%20version%2A%2A%20%28the%20%22%5BController%3A%20%E2%80%A6%5D%22%20line%20of%20the%20console%20on%20connection%29%3A%0A%0A%2A%2AMachine%2A%2A%20%28e.g.%20MPCNC%2C%203018%2C%20home-made%20mill%29%20and%20number%20of%20axes%3A%0A%0A%2A%2ASystem%2A%2A%20%28Windows%2C%20Ubuntu%2C%20Raspberry%20Pi%2C%20macOS%29%3A%0A%0A%2A%2AWhat%20was%20tried%2A%2A%20%28tick%29%3A%0A-%20%5B%20%5D%20Connection%20and%20POWER%20UP%20%28homing%29%0A-%20%5B%20%5D%20Jog%20%28pad%2C%20handwheel%29%0A-%20%5B%20%5D%20Program%20in%20MEMORY%20up%20to%20M30%0A-%20%5B%20%5D%20Probing%0A-%20%5B%20%5D%20Tool%20change%20%28M6%29%0A-%20%5B%20%5D%20A%20/%20B%20/%20C%20axes%0A%0A%2A%2AResult%2A%2A%3A%20%E2%9C%85%20everything%20works%20/%20%E2%9A%A0%EF%B8%8F%20works%20with%20remarks%20/%20%E2%9D%8C%20does%20not%20work%0A%0A%2A%2ARemarks%2A%2A%3A%0A)** (pre-filled form), or in the app **🐞 REPORT → REQUEST** (version, firmware and system are added automatically).
3. It does not work? **🐞 REPORT → BUG**, with the last 40 console lines.

| Board · firmware | Machine | Result |
|---|---|---|
| Arduino Mega 2560 · grbl-Mega-5X (XYZXY) | the author's MPCNC | ✅ used every day |
| Arduino Uno / Nano · GRBL 1.1 | — | 🧪 for you to test, waiting for your feedback |
| grblHAL (Teensy, STM32, ESP32…), 3 to 6 axes | — | 🧪 for you to test, waiting for your feedback |
| Grbl_ESP32 · FluidNC | — | 🧪 for you to test, waiting for your feedback |
| Smoothieboard · Smoothieware CNC | — | 🧪 for you to test, waiting for your feedback |

Each "it works" report adds a row to this table.

**Highlights**
- GRBL 1.1, grblHAL and Smoothieware (USB, network, built-in simulators), boards detected and named automatically.
- Program check against what the controller can run; drilling cycles G73/G81–G89 emulated on GRBL 1.1.
- POWER UP homing window, JOG page with OPERATOR / WORK / MACHINE positions, handwheel and GO TO corners.
- VPS: probing cycles and toolpath templates (pockets, contours, facing, drilling) with sketch and 3D preview.
- Tool table, M6 and probing macros, steps/mm and squaring calibration, editable shortcuts.
- REPORT window: bugs and feature requests sent straight to GitHub with screenshots.

Software to drive a GRBL 1.1 / grblHAL / Smoothieware CNC milling machine from Linux, with an interface inspired by industrial machining-center controls, designed for a **touch screen** (40 px and larger targets, on-screen numeric keypad, no F keys).

## Download
Installers on the [Releases](https://github.com/Remustgx/Vanadium-nc/releases) page, with a menu shortcut and uninstall:
| System | Installer | Install |
|---|---|---|
| **Windows** 10 / 11 | [`vanadium-nc-windows-x86_64-setup.exe`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-windows-x86_64-setup.exe) | double-click; no administrator rights; Start menu and desktop shortcuts; uninstall in Settings › Apps |
| **Ubuntu / Debian** (PC) | [`vanadium-nc_amd64.deb`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_amd64.deb) | `sudo apt install ./vanadium-nc_amd64.deb` (or double-click); applications menu |
| **Raspberry Pi** 4 / 5 (64-bit) | [`vanadium-nc_arm64.deb`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_arm64.deb) | `sudo apt install ./vanadium-nc_arm64.deb` |
| **Linux**, any distribution | [`VANADIUM_NC-x86_64.AppImage`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-x86_64.AppImage) / [`aarch64`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-aarch64.AppImage) | one file: `chmod +x`, then run it |
| **macOS** 11+ | [`vanadium-nc-macos-universal.dmg`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-macos-universal.dmg) | drag VANADIUM NC onto Applications; first time: right-click › Open |

The archives without installation (`.tar.gz`, `.zip`) are still there, each with an `INSTALL.txt`. The program is not signed: Windows SmartScreen and macOS ask for a confirmation the first time. **Web test version** (simulators only, nothing to install): `vanadium-nc-…-web.zip` in the release, or directly online: [https://remustgx.github.io/Vanadium-nc/](https://remustgx.github.io/Vanadium-nc/).

**Updates**: at start-up the app checks the latest release; **UPDATE x.y.z** in the top bar (or MACHINE > SETTING > UPDATES) downloads the package of your system, replaces the program and restarts (installed from the `.deb`: installs the new `.deb` after the password; AppImage: replaces the AppImage file). Uses `gh` when it is logged in, otherwise `curl`.

## Installation (Ubuntu)
```bash
sudo apt install libudev-dev pkg-config      # required by the serialport crate
sudo usermod -aG dialout $USER               # serial port access (log in again afterwards)
cargo run --release
./install-desktop.sh                         # "VANADIUM NC" icon and name in the Ubuntu menu and dock
```
At launch, the startup screen shows the logo, the version and the port choice; **CONTINUE OFFLINE** opens the interface without a machine. After CONNECT, the **POWER UP — ZERO RETURN** window (over the darkened interface, which can't be touched until it closes) asks for machine homing (**HOME ALL**, `$H`) before any motion; without limit switches (`$22=0`), **UNLOCK ($X)** lets you continue. The port list shows only the boards plugged in over USB, with their name ("Arduino Mega – GRBL · ttyACM0", "Smoothieboard · ttyACM0"…), refreshed every 2 s; a single board is selected automatically (CONNECT stays a manual step). **MORE…** also shows the network and the simulators (always shown when no board is plugged in). To try it without a machine, pick **SIMULATION** under MORE…, then **CONNECT**. Networked grblHAL board: **NETWORK (TCP)** port and its address (e.g. `192.168.5.1:23`). The simulator starts in alarm like a real GRBL: do ZERO RETURN ($H) or $X.

## Structure
```
src/
├── main.rs      startup (title, icon, image loaders)
├── theme.rs     VANADIUM NC theme: colors, state colors
├── core/        no egui: caps.rs (capabilities read with $I), axes.rs (X Y Z + A B C), transport.rs (serial, TCP),
│                translate.rs (translator, extended feature registry, checking),
│                cycles.rs (modal state, drilling cycle emulation),
│                window.rs (receive buffer sized from the capabilities)
├── ui.rs        interface (pages, panel, JOG page with handwheel and GO TO)
├── ui/vps_page.rs  VPS "Toolpaths" page: form, dimensioned sketch, preview
├── ui/listprog.rs  LIST PROG page
├── i18n.rs      description language (FR → EN table)
├── keys.rs      editable keyboard shortcuts
├── vps.rs       VPS toolpath generators (no egui, tested)
├── touch.rs     touch components: numeric keypad, buttons, cards, G-code coloring
├── link.rs      serial thread: GRBL buffer, program streaming, SB / M01 / / / M6
├── sim.rs       GRBL simulator (3 to 6 axes)
├── capture.rs   capture mode: a frame drawn off-screen into a PNG
├── backup.rs    export / import of the software parameters (.vanadium)
├── gcode.rs     G-code analysis: graphic, extent, time, restart, GRBL checking
├── routines.rs  tool change and 2-pass probing
├── report.rs    GitHub issues: bug / request, file upload (gh or pre-filled form)
├── protocol.rs  GRBL messages, alarm and error texts
└── config.rs    settings and tool table (~/.config/grbl-sender/)
assets/          VANADIUM NC logos, icons and banners (dark, light, mono)
```

## Pages
**🐞 REPORT** button in the top bar: a **BUG** or a feature **REQUEST** goes straight to GitHub as an issue (no local list). Title, large text area, attached files (screenshots and photos with a preview, any file up to 25 MB), optional last 40 console lines; the version, the firmware seen on connection and the OS are added automatically. **SEND** uses `gh` (GitHub CLI, logged in): files are uploaded to the repository's `attachments` branch under the account's noreply address and shown in the issue. Without write access to the repository, the text is still sent and the issue opens in the browser to drop the files in. **BROWSER FORM** opens the pre-filled form (`.github/ISSUE_TEMPLATE/bug_report.yml` or `feature_request.yml`) without `gh`. The **estimated time** follows the GRBL planner: max speeds ($110-$112), accelerations ($120-$122) and junctions ($11) read from the board (the slower motor of a doubled axis limits the axis). The **machine travel** comes from $130-$132 and the **spindle range** from $30-$31 (SETTING: AUTO / MANUAL for each); the graphic draws the travel dashed and shows in red what goes outside it. **MM / INCH** changes the display and also sends `G21` / `G20` to the machine as soon as it is idle (and on every connection), never during a program. Mode keys in a column on the left (or on the right: MACHINE > SETTING > Mode keys), like the mode keys of an industrial control (active page in steel, vanadium border). The top bar shows the logo, the active page in the middle, the machine state (colored by Idle / Run / Hold / Alarm) and the unit. Buttons are in English; descriptions in English (default) or French (SETTING).

| Page | Default shortcut | Content |
|---|---|---|
| EDIT | Ctrl+1 | Editor for the MEMORY program: line numbers, colors, SAVE, SAVE AS, UNDO / REDO, FIND / REPLACE, go to line N, **CHECK** (what GRBL doesn't support). SAVE reloads the program into MEMORY. Read-only while a program runs. |
| MEMORY | Ctrl+2 | PROGRAM, GRAPHICS and PROGRAM CHECK views (program + graphic + distance to go), progress, remaining time, restart at line N |
| MDI | Ctrl+3 | Small program run by CYCLE START, history, $$ $# $G $I $C, console, GRAPHICS option |
| JOG | Ctrl+4 | **POSITIONS** X / Y / Z: **OPERATOR** (free display position: ZERO or SET a typed value, nothing changes in the machine), **WORK** (active work offset, set on the OFFSET page), **MACHINE**; ZERO RET ($H), UNLOCK ($X), NEXT TOOL; handwheel and jog pad (steps, axis, CONTINUOUS); **GO TO** the 4 machine corners (BACK / FRONT, LEFT / RIGHT) or one axis limit (X−, X+, Y−, Y+, Z−, Z+) in G53 G0, Z up first, stopping a margin inside the travel (2 mm, SETTING); needs homing since the connection; Z− asks for confirmation |
| OFFSET | Ctrl+5 | POSITIONS (OPERATOR ZERO / SET, WORK ZERO / SET with G10 L20, MACHINE); G54 to G59 (G10 L2), PART ZERO SET (G10 L20), G28, G30, G92 |
| TOOL | Ctrl+6 | Tool table (diameter, teeth, material, H) and TOOL OFFSET MEASURE |
| VPS | Ctrl+7 | a) Probing (2-pass probing cycles). b) Toolpaths: templates that generate G-code for GRBL (GENERATE TO MDI; TO LIST PROG, which saves it in the machine folder; INSERT AT Ln (cursor line) / INSERT BEFORE M30, which adds it to the MEMORY program in EDIT, without its M30, then SAVE) |
| LIST PROG | Ctrl+8 | **The only way programs come in.** Machine folder (`~/grbl-programmes`): NEW, COPY IN / COPY OUT (USB stick), LOAD MEMORY, OPEN EDIT, RENAME, DELETE |
| MACHINE | Ctrl+9 | **CALIBRATION**: steps per mm motor by motor (axes with 1 or 2 motors, like gSender) and 3-point X/Y squaring (offset to correct over the gantry width). **MACROS**: editable M6, PROBE START and PROBE END; editable M6 macro (variables {T} {H} {DESC} {TC_X} {TC_Y} {TC_Z} {SAFE_Z}, SYNC / PROMPT / MSG lines, saved in `macros/m6.nc`) and probing previews. **PARAMETERS**: every `$` of the board (axes 4-5 named from `$I`, grblHAL settings) and value checks (2 motors of one axis that differ, $30...). **SETTING** (software settings, language, shortcuts), **ALARMS**, **CURRENT COMMANDS** |

## VPS: toolpaths
Templates: facing (zigzag), rectangular pocket (corner or center, corner radius), circular pocket (helical entry), rectangle and circle contour (inside / outside), slot A → B, grid drilling and bolt circle (simple or peck).

- Shared parameters: tool chosen in TOOL (diameter taken automatically), spindle, feed, plunge, total depth, Z step-down, safe Z, work offset G54 to G59, climb / conventional, mm / in.
- GRBL has neither G41/G42 nor G81-G83 cycles: everything is expanded into G0/G1/G2/G3 and the radius compensation is computed by the software.
- Program: commented header, `T M6`, `S M3`, toolpath, `M5`, `M30`. Z0 = top of the part.
- Each template shows a dimensioned sketch and a toolpath preview; "GENERATE TO MDI" (small program ready for CYCLE START in MDI) or "GENERATE + LOAD MEMORY".

## Smoothieware
A Smoothieboard (Smoothieware **CNC build**) connects over **USB** (recognized by its USB identifier 1d50:6015: no 6 s wait) or **Ethernet** (**NETWORK (TCP)** port, address `IP:23`; recognized by its reply to `version`). The **SIMULATION Smoothie** port simulates one.

- Lines are sent one at a time (`ok` before the next), the status is read in both formats (`<Idle|MPos:…|WPos:…|F:…>` and the old `<Idle,MPos:…,WPos:…>`), `!!` (halted) stops the program like an alarm; `$X` / `$H` / `$G` / `$#` / `G38.2` as on GRBL.
- **FEED override** is sent as `M220 S…` (not instantaneous); SPINDLE and RAPIDS overrides are grayed out (no realtime overrides on Smoothieware).
- **Jog**: Smoothieware has no `$J=`; the jog is sent as small `G1` moves (0.12 s of motion each), so the "dead man" CONTINUOUS jog stops within a few millimeters when released; G90, units and F are restored afterwards.
- **MACHINE > PARAMETERS**: config.txt values (`config-get`): steps/mm, max speeds, acceleration, junction deviation, travel (min / max), spindle, probe… each editable with **SET** (`config-set`, written to config.txt, applies at the next **RESET BOARD**); **Other key** reads any key. These values also feed the estimated time, the AUTO machine travel and spindle range, and CALIBRATION (APPLY writes `alpha_steps_per_mm`…).
- **config.txt FILE**: the whole file in an editor, on the Smoothieboard SD card mounted by the computer over USB (SAVE keeps the old file in `config.txt.bak`); if the card isn't mounted, a read-only copy is read through the port (`cat`).
- To check on a real board: tool length (`G43.1`) and drilling cycles are sent as on GRBL 1.1 (cycles emulated).

## GRBL 1.1 and grblHAL
On connection, `$I` fills in the controller **capabilities**: firmware, number of axes, receive buffer size (128 on GRBL 1.1, often 1024 on grblHAL), native M6, tool table, drilling cycles, spindle sync. Decisions are made on these capabilities, never on the version. The **SIMULATION grblHAL** port simulates a grblHAL (1024 buffer, native M6).

Each program line is **translated when it is sent**: it goes as is (native) or becomes several lines (emulated). Emulations are added in the `FEATURES` registry of `core/translate.rs`.

- **Check on load** (and on every connection): lines that are impossible with this controller (e.g. "G76: requires grblHAL with spindle sync") block CYCLE START and RESTART. A red banner lists them; touching a line opens it in EDIT, highlighted in red. EDIT re-checks itself after every change.
- **COMMENT LINE** (EDIT): `G76 …` becomes `(G76 … — disabled)`. **VIEW EMULATION** shows the lines that would be sent for the line under the cursor, without sending anything.
- **Safety net**: if an impossible line shows up while machining (from MDI for example), FEED HOLD and an alarm before it is sent.
- **Drilling cycles**: on GRBL 1.1, G73, G81, G82, G83, G85, G86 and G89 (G17 plane) are emulated as G0/G1/G4, one hole = one expansion visible in SUB-PROGRAM. Modal cycle ("X20" lines until G80 or G0/G1/G2/G3), G98 (initial Z) / G99 (R), G91 with L, G73/G83 clearance of 0.25 mm (G21) or 0.010 in (G20). Checked on load: Z below R, Q > 0 (G73/G83), F defined, G17 plane. G84 (tapping), G87 and G88 stay blocked. On grblHAL with native cycles, the lines go as is. Restarting on a hole line rebuilds the cycle and drills the whole hole again.
- **SUB-PROGRAM** (MEMORY): panel to the right of the program when the current line is emulated (current line highlighted, progress 5/40), extended native ("run by the controller") or during a tool change / probing. SINGLE BLOCK: one CYCLE START = one emulated line. A restart always begins at the start of a program line.

## Rotary axes A, B, C
Up to 6 axes: X, Y, Z (linear) and A, B, C (rotary around X, Y, Z). The axes come from the capabilities (`[AXS:n:letters]`, `[OPT:…,n,…]`), never hard-coded; a second motor of an axis (grbl-Mega-5X `XYZXY`, MPCNC) is not an axis. A 3-axis machine works exactly as before.
- **Positions** (JOG, OFFSET): only the axes present; A B C in **degrees**, never converted with G20. At 5-6 axes, two columns (X Y Z | A B C) when one column would not fit; row height and digits follow the room left.
- **Jog**: handwheel axis buttons in a grid (3 axes = 1 column, 6 axes = 2), jog pad with A in a 5th column (4 axes) or one row [A][B][C] [−][+] (5-6 axes). Rotary steps 0.1 / 1 / 10 / 45 / 90°. Axis and jog buttons are at least **15 mm**, 3 mm apart (screen density in SETTING, 3.87 px/mm by default: rows are added rather than buttons shrunk).
- **Offsets**: G54 to G59 (and G59.1-3 on grblHAL) with every axis on the same row; an axis selector at the top (X, Y, Z, A, B, C, XYZ, ALL) and one ZERO button per row (G10 L20) instead of a button per axis; ZERO / SET of WORK for each axis, G28 / G30 / G92 with A B C.
- **SETTING**: per rotary axis, **CONTINUOUS** (shown modulo 360°) or **LIMITED** by software stops (min / max, machine degrees): a jog or handwheel move beyond them is refused, with the reason.
- **Checking**: a program that uses A, B or C while the axis is absent is **BLOCKED** with the line and the reason (“Axe B absent sur ce contrôleur”); the same check stops the line before it is sent. **G93** (inverse time) is sent as is when supported, blocked with a reason otherwise (Smoothieware).
- **Restart** at line N rebuilds A B C too (positioned at the safe Z, in G21, before the XY approach); the **pause return** puts A B C back to their angle at the pause.
- **Preview**: no real 5-axis kinematics yet: the 3D view shows the A B C values of the line and the warning “3D preview without rotation”.
- **Simulators**: SIMULATION grblHAL 4 axes (XYZA), 5 axes (XYZAC) and 6 axes (XYZABC), with realistic `$I`, reports and `$#`.

## Export / import the parameters
MACHINE › SETTING › **EXPORT** writes all the software parameters into one text file `vanadium-parametres-<date>.vanadium` (settings folder), then offers to copy it elsewhere (USB key): settings and preferences (probing, keyboard, rotary axes, screen density), tool table, edited macros, shop data (counters, wear, maintenance) and the G54 to G59.3 work offsets read from the controller. **IMPORT** opens a `.vanadium` file, shows what it holds with a box per part, then applies. Before applying, the current parameters are copied to `avant-import-<date>.vanadium` (you can go back). The serial port, the last folder and the folders that do not exist on this computer are kept. The work offsets are written to the controller (G10 L2) only when their box is ticked and the machine is connected and stopped.

## Capture mode
`vanadium-nc --capture <folder>` draws every screen (JOG, OFFSET, CURRENT COMMANDS, MEMORY) for 3, 4, 5 and 6 axes at 800x480, 1024x600, 1280x800 and 1920x1080 into PNG files, off-screen (no window, no GPU), against the simulators. `rapport.txt` lists, for each image, the layout check (inside the page, no touch button under 15 mm, 3 mm apart, no overlap) and the frame time. Nothing is written to the settings or the shop data. The interface needs at least 1260x740: 800x480 and 1024x600 are reported, not yet laid out (separate ticket).

## Industrial control features
| Feature | Here |
|---|---|
| SINGLE BLOCK | One line at a time; CYCLE START for the next one (waits for the end of the move) |
| OPTION STOP | M01 becomes M0 when active; otherwise it is ignored |
| BLOCK DELETE | Lines starting with `/` are skipped when active |
| NEXT TOOL / M6 | Stops the spindle, goes to the change position, waits for CYCLE START, applies H |
| PROBING | Z surface, X±/Y± edge, outside corner, bore center, boss center (2 touches: fast then slow) |
| HANDLE JOG | Handwheel (turn with a finger or the mouse wheel), steps .001 to 10 mm or .0001 to 1 in; "dead man" CONTINUOUS jog: moves as long as the button is held |
| SPINDLE / COOLANT | FWD (M3), REV (M4), STOP (M5), M8, M7, M9 |
| UNITS | Display in mm or inches |

## Overrides
FEED and SPINDLE: −10 / 100 / +10 % (10 to 200 %, the limits of the board, instantaneous). RAPIDS: 100 / 50 / 25 % by the board, plus **5 %** done by the software: from the lines not sent yet, every rapid move (G0, program or sent directly like GO TO) is sent as a G1 at 5 % of the slowest axis max speed, then `G0 F<program feed>` puts the program state back; the rapids already in the board drop at once to 25 % (its minimum); 25 / 50 / 100 turn it off.

## Touch screen
- Touching a numeric field opens a **keypad** (OK, CANCEL, + ADD to add to the current value). A value never changes from an accidental drag.
- MDI: on-screen G-code keyboard (letters, digits, new line, delete).
- GRAPHIC: one finger rotates, two fingers zoom and pan, double-tap re-frames. The 3D views (MEMORY, PROGRAM CHECK, MDI, LIST PROG, VPS) show the whole machine travel (dashed box) with the toolpath at its real place; **PART** zooms on the toolpath, **MACHINE** goes back to the whole machine.
- The whole display can be scaled up or down with Ctrl + / Ctrl − on a small screen.

## Keyboard (optional)
No F keys. All shortcuts are edited in MACHINE → SETTING (2 combinations per action, conflicts flagged, DEFAULTS to go back to the starting values); the SHOW / HIDE option writes the shortcut on the buttons or not.

| Default | Action |
|---|---|
| Ctrl + 1 to 9 | Tabs EDIT to MACHINE |
| Space | FEED HOLD |
| Escape | RESET |
| Arrows, Page Up / Down | Jog X Y, jog Z (by step, or continuous if CONTINUOUS is on) |
| + / − | Jog step |
| X / Y / Z | Handwheel axis |
| C | CYCLE START |

<a id="safety"></a>
## ⚠️ Safety
- **A hardware emergency stop is required**: a real button that cuts the power to the motors and the spindle, independent of the computer. RESET and FEED HOLD on the screen do not replace it (an unplugged USB cable, a frozen computer or a crashed board no longer hear them).
- **Every new program, macro or setting is tested dry**: tool up, no part, reduced feed (FEED override), hand near the emergency stop. The load check and the simulator do not see everything (clamps, vise, wrong tool length).
- **Limit switches and homing**: with `$20` / `$21` (soft and hard limits) set, a program error stops at the edge of the travel instead of running into the stop.
- **Never leave the machine running unattended.** Safety glasses, hearing protection, an enclosure or a shield; nothing loose near the spindle.
- The software is provided "as is", **without warranty**, as the GPL-3.0 license says: you remain responsible for your machine and what it does.

## Important notes
- **GRBL has no tool table.** The software keeps the table and sends `G43.1 Z<H>`. After a reset, GRBL clears the offset; the software reapplies it as soon as the machine is idle.
- **Tool lengths without a tool setter:** bring each tool down onto the same surface (gauge block or paper), then MEASURE. The first measured tool is the reference (H = 0). Set the part Z0 with a tool that is already measured.
- **Probing:** a probe must be wired to the GRBL "probe" input. First check by hand that the PROBING screen shows "TRIGGERED" when you touch the ball.
- **Travel check:** before CYCLE START, the program extent is compared with the travel set in SETTING (or read from $130-$132 in AUTO).
- **Current block and distance to go:** GRBL doesn't say which line it is running (it is about fifteen blocks ahead). The software finds it from the tool position on the toolpath; the distance to go is computed to the end of that block.
- **End of program:** it is detected when the machine has really stopped moving, not just when the last line is sent.
- Moves are sent in mm (G21) for internal commands, then G20 is restored if the program is in inches.

## License
GPL-3.0-or-later: see [LICENSE](LICENSE).
