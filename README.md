<p align="center"><img src="assets/vanadium-bandeau-sombre.png" alt="VANADIUM NC"></p>

<p align="center"><b>The control of an industrial machining center, for your GRBL machine.</b><br>
Touch screen · Windows, Linux, Raspberry Pi, macOS · free and open source</p>

<p align="center">
<a href="https://github.com/Remustgx/Vanadium-nc/releases/latest"><img src="https://img.shields.io/github/v/release/Remustgx/Vanadium-nc?label=version&color=2f7fb8" alt="Latest version"></a>
<a href="https://github.com/Remustgx/Vanadium-nc/actions/workflows/tests.yml"><img src="https://github.com/Remustgx/Vanadium-nc/actions/workflows/tests.yml/badge.svg?branch=main" alt="Tests"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-4c566a" alt="GPL-3.0 license"></a>
</p>

<p align="center"><a href="#download"><b>Download</b></a> · <a href="#boards">Boards</a> · <a href="docs/GUIDE.md">Guide</a> · <a href="#safety">Safety</a> · <a href="README.fr.md">🇫🇷 Version française</a></p>

![VANADIUM NC: start, jog, editor, toolpaths, a program running, tools, motors and diagnostic](docs/screenshots/tour.gif)

> [!WARNING]
> **BETA. VANADIUM NC moves a real cutting machine.** It has not been tested on every machine yet and comes **without any warranty**. Try every program **dry** first (tool up, no part), keep a **hardware emergency stop** within reach and never leave the machine unattended. See [Safety](#safety).

## Why VANADIUM NC
- **See the state of the machine from across the shop.** Blue ready, green running, yellow on hold, violet jog and homing, red alarm.
- **Made for fingers.** Large keys, on-screen keypad, handwheel you turn on the screen, no F keys.
- **Programs are checked before they cut.** Lines the board cannot run are listed and block CYCLE START.
- **Drilling cycles on plain GRBL.** G73 and G81 to G89 are translated for boards that do not have them (tapping and G87 / G88 excepted).
- **Try it without a machine.** Simulators are built in: start the program, pick SIMULATION, CONNECT.

## What it looks like
| Run a program | Prepare a toolpath |
|---|---|
| ![MEMORY page while a program runs](docs/screenshots/run.png) | ![VPS page with a pocket](docs/screenshots/vps.png) |
| Toolpath followed live, distance to go, remaining time, restart at a line | Pockets, contours, facing, drilling, engraving, DXF / SVG import, probing cycles |
| **See the part before cutting it** | **Give the lengths of the tools** |
| ![Work plan with the 3D simulation and the tool holder](docs/screenshots/plan.png) | ![TOOL page](docs/screenshots/tool.png) |
| Several operations and tools, one program, 3D simulation with an ER holder and collision warning | Flute length and stick-out of the tool, to check the holder |
| **Set up the motors** | **Find a wiring problem** |
| ![Motors page with its curves](docs/screenshots/motors.png) | ![Diagnostic page](docs/screenshots/diagnostic.png) |
| Steps/mm, speed, acceleration, with the curves and the limit of the board when it is known | Inputs live, outputs switched by hand, state of the board |

<details>
<summary><b>More pages</b>: start, JOG, EDIT, MDI, OFFSET, PROGRAM CHECK</summary>

![Start](docs/screenshots/start.png)
![JOG](docs/screenshots/jog.png)
![EDIT](docs/screenshots/edit.png)
![MDI](docs/screenshots/mdi.png)
![OFFSET](docs/screenshots/offset.png)
![PROGRAM CHECK](docs/screenshots/check.png)
</details>

Also inside: tool table and M6 macro, tool life, up to 6 axes (A, B, C), work offsets G54 to G59, machine warm-up, steps/mm and squaring calibration, **HELP** on every G / M code and alarm, French and English.

**Experimental, never tried on a real machine:** plasma table, lathe with threading, RapidChange tool changer (FluidNC), Mach3 USB boards.

<a id="download"></a>
## ⬇ Download (latest version)
| System | Installer (menu shortcut, uninstall) | Without installation |
|---|---|---|
| 🪟 Windows 10 / 11 | [vanadium-nc-windows-x86_64-setup.exe](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-windows-x86_64-setup.exe) | [.zip](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-windows-x86_64.zip) |
| 🐧 Linux PC (Ubuntu, Debian) | [vanadium-nc_amd64.deb](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_amd64.deb) · [AppImage](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-x86_64.AppImage) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-linux-x86_64.tar.gz) |
| 🍓 Raspberry Pi 4 / 5 (64-bit OS) | [vanadium-nc_arm64.deb](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_arm64.deb) · [AppImage](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-aarch64.AppImage) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-linux-arm64-raspberry-pi.tar.gz) |
| 🍎 macOS **11 (Big Sur) or newer** (Apple Silicon and Intel) | [vanadium-nc-macos-universal.dmg](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-macos-universal.dmg) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-macos-universal.tar.gz) |
| 🌐 Web preview (simulators only, no files) | [▶ open in the browser](https://remustgx.github.io/Vanadium-nc/) | — |

All versions: [Releases](https://github.com/Remustgx/Vanadium-nc/releases). The program is not signed: Windows and macOS ask for a confirmation the first time. Installation details and building from source: [guide](docs/GUIDE.md#download).

<a id="boards"></a>
## 🧪 Test your board and tell us if it works!
VANADIUM NC talks to many boards (GRBL 1.1, grblHAL, grbl-Mega-5X, Grbl_ESP32, FluidNC), but only one real machine has tried it so far. **Your test helps everyone**: even a plain "it works" is valuable. Checklist of tests to do: [docs/ESSAIS.md](docs/ESSAIS.md).

1. Plug in your board, CONNECT then ZERO RET (homing, the button flashing next to the logo), try the jog and a small program **dry** (tool up, no part).
2. Tell us the result: **[✍️ send a board report](https://github.com/Remustgx/Vanadium-nc/issues/new?title=%5BBoard%5D%20&body=%2A%2ABoard%2A%2A%20%28e.g.%20Arduino%20Mega%202560%2C%20BTT%20SKR%2C%20ESP32%E2%80%A6%29%3A%0A%0A%2A%2AFirmware%20and%20version%2A%2A%20%28the%20%22%5BController%3A%20%E2%80%A6%5D%22%20line%20of%20the%20console%20on%20connection%29%3A%0A%0A%2A%2AMachine%2A%2A%20%28e.g.%20MPCNC%2C%203018%2C%20home-made%20mill%29%20and%20number%20of%20axes%3A%0A%0A%2A%2ASystem%2A%2A%20%28Windows%2C%20Ubuntu%2C%20Raspberry%20Pi%2C%20macOS%29%3A%0A%0A%2A%2AWhat%20was%20tried%2A%2A%20%28tick%29%3A%0A-%20%5B%20%5D%20Connection%20and%20POWER%20UP%20%28homing%29%0A-%20%5B%20%5D%20Jog%20%28pad%2C%20handwheel%29%0A-%20%5B%20%5D%20Program%20in%20MEMORY%20up%20to%20M30%0A-%20%5B%20%5D%20Probing%0A-%20%5B%20%5D%20Tool%20change%20%28M6%29%0A-%20%5B%20%5D%20A%20/%20B%20/%20C%20axes%0A%0A%2A%2AResult%2A%2A%3A%20%E2%9C%85%20everything%20works%20/%20%E2%9A%A0%EF%B8%8F%20works%20with%20remarks%20/%20%E2%9D%8C%20does%20not%20work%0A%0A%2A%2ARemarks%2A%2A%3A%0A)** (pre-filled form), or in the app **🐞 REPORT → REQUEST** (version, firmware and system are added automatically).
3. It does not work? **🐞 REPORT → BUG**, with the last 40 console lines.

| Board · firmware | Machine | Result |
|---|---|---|
| Arduino Mega 2560 · grbl-Mega-5X (XYZXY) | the author's MPCNC | ✅ used every day |
| Arduino Uno / Nano · GRBL 1.1 | — | 🧪 for you to test, waiting for your feedback |
| grblHAL (Teensy, STM32, ESP32…), 3 to 6 axes | — | 🧪 for you to test, waiting for your feedback |
| Grbl_ESP32 · FluidNC | — | 🧪 for you to test, waiting for your feedback |
| Mach3 USB board (RNR, `a720:f803`), **beta** | — | 🧪 simulator only so far, waiting for your feedback |

Each "it works" report adds a row to this table.

<a id="safety"></a>
## ⚠️ Safety
- **A hardware emergency stop is required**: a real button that cuts the power to the motors and the spindle, independent of the computer. RESET and FEED HOLD on the screen do not replace it (an unplugged USB cable, a frozen computer or a crashed board no longer hear them).
- **Every new program, macro or setting is tested dry**: tool up, no part, reduced feed (FEED override), hand near the emergency stop. The load check and the simulator do not see everything (clamps, vise, wrong tool length).
- **Limit switches and homing**: with `$20` / `$21` (soft and hard limits) set, a program error stops at the edge of the travel instead of running into the stop.
- **Never leave the machine running unattended.** Safety glasses, hearing protection, an enclosure or a shield; nothing loose near the spindle.
- The software is provided "as is", **without warranty**, as the GPL-3.0 license says: you remain responsible for your machine and what it does.


## More
- [Reference guide](docs/GUIDE.md): every page, settings, keyboard, code layout.
- [Test checklist](docs/ESSAIS.md) (in French).
- A bug or an idea: **REPORT** button in the program, or [Issues](https://github.com/Remustgx/Vanadium-nc/issues).

GPL-3.0-or-later, see [LICENSE](LICENSE).

The support of the Mach3 USB board is inspired by two free projects, thank you to their authors:

- [GRBL2MACH](https://github.com/manuprendlair/GRBL2MACH) (GPL-3.0-or-later): the USB protocol and the way to drive the board come from it, rewritten in Rust.
- [BreakoutCNC](https://github.com/rolanddd-hu/BreakoutCNC) (GPL-3.0): its notes and bench measurements on the same board, used to cross-check. No code was copied.
