//! Communication thread: serial port or simulator.
//! Manages the controller receive buffer ("character counting", size read
//! from the Capabilities: 128 on GRBL 1.1), detection with `$I`, program
//! streaming with SINGLE BLOCK, OPTION STOP (M01), BLOCK DELETE (/)
//! and the stop at M6 for tool changes.

use crate::core::translate::{Pos, Problem, Translator};
#[cfg(not(target_arch = "wasm32"))]
use crate::core::transport::SerialT;
use crate::core::transport::TcpT;
pub use crate::core::transport::Transport;
use crate::core::window::RxWindow;
use crate::core::{Capabilities, Firmware};
use crate::gcode::{self, SYNC};
use crate::protocol::{self, Msg, Status, StatusParser};
use crate::sim::Sim;
use eframe::egui;
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
use std::time::Duration;
use web_time::Instant;

pub const SIM_PORT: &str = "SIMULATION";
/// Simulator that presents itself as grblHAL (1024 buffer, native M6).
pub const SIM_HAL_PORT: &str = "SIMULATION grblHAL";
/// Simulators of the other members of the GRBL family (port name, kind).
pub const SIM_FAMILY: [(&str, crate::sim::SimKind); 7] = [
    ("SIMULATION grbl-Mega-5X", crate::sim::SimKind::Mega5x),
    ("SIMULATION Grbl_ESP32", crate::sim::SimKind::Esp32),
    ("SIMULATION FluidNC", crate::sim::SimKind::Fluid),
    ("SIMULATION grblHAL 4 axes", crate::sim::SimKind::HalAxes(4)),
    ("SIMULATION grblHAL 5 axes", crate::sim::SimKind::HalAxes(5)),
    ("SIMULATION grblHAL 6 axes", crate::sim::SimKind::HalAxes(6)),
    ("SIMULATION grblHAL lathe", crate::sim::SimKind::HalLathe),
];
/// Mach3 USB board (RNR), driven by VANADIUM itself (see `mach3`), and its simulator.
pub const MACH3_PORT: &str = "MACH3 USB (RNR)";
pub const MACH3_SIM: &str = "SIMULATION Mach3 USB";
/// Port list entry: grblHAL board over the network (address in SETTING / next to it).
pub const TCP_PORT: &str = "NETWORK (TCP)";
/// In a FileEnd message: the program was stopped with a FEED HOLD, lines are still in
/// the controller buffer (CYCLE START must not run them: RESET first).
pub const HELD: &str = "(FEED HOLD)";
const POLL: Duration = Duration::from_millis(150);
/// The board answers nothing for this long: the state shown is old.
const SILENCE: Duration = Duration::from_secs(2);
/// Silence after opening the port, while the board restarts: the bootloader
/// of an Arduino Mega hangs if anything is sent to it ("?" included).
/// We wait for the "Grbl ..." greeting; with no greeting after this delay (board that
/// doesn't restart when the port opens), we start anyway.
const BOOT_WAIT: Duration = Duration::from_millis(6000);

/// Smoothieware isn't supported: it is recognized and the connection is closed.
pub fn smoothie_refused() -> String {
    crate::t!(
        "Smoothieware n'est pas supporté par VANADIUM NC : connexion fermée. Cartes supportées : GRBL, grblHAL, grbl-Mega-5X, Grbl_ESP32, FluidNC.",
        "Smoothieware is not supported by VANADIUM NC: connection closed. Supported boards: GRBL, grblHAL, grbl-Mega-5X, Grbl_ESP32, FluidNC."
    )
}
/// Name of a CNC board from its USB identifier (None: not a known board / USB-serial chip).
/// The "?" marks a guess: the chip is common on these boards but proves nothing.
pub fn board_label(vid: u16, pid: u16, product: Option<&str>) -> Option<String> {
    let prod = product.unwrap_or("").trim();
    let low = prod.to_lowercase();
    Some(match (vid, pid) {
        (0x1d50, 0x6015) => crate::t!(
            "Smoothieboard (non supportée)",
            "Smoothieboard (not supported)"
        ),
        _ if low.contains("smoothie") => crate::t!(
            "Smoothieboard (non supportée)",
            "Smoothieboard (not supported)"
        ),
        _ if low.contains("grblhal") => "grblHAL".into(),
        (0x2341 | 0x2a03, 0x0042 | 0x0010 | 0x0242) => "Arduino Mega – GRBL".into(),
        (0x2341 | 0x2a03, 0x0043 | 0x0001 | 0x0243) => "Arduino Uno – GRBL".into(),
        (0x2341 | 0x2a03, _) => format!("Arduino {}", if prod.is_empty() { "" } else { prod })
            .trim()
            .to_string(),
        (0x1a86, 0x7523 | 0x5523) => "CH340 – GRBL ?".into(),
        (0x0403, _) => "FTDI – GRBL ?".into(),
        (0x10c4, 0xea60) => "CP210x – GRBL ?".into(),
        (0x0483, 0x5740) => "STM32 – grblHAL ?".into(),
        (0x16c0, 0x0483) => "Teensy – grblHAL ?".into(),
        (0x2e8a, _) => "RP2040 – grblHAL ?".into(),
        (0x303a, _) => "ESP32 – grblHAL ?".into(),
        _ if !prod.is_empty() => prod.to_string(),
        _ => return None,
    })
}

/// Serial ports that look like a CNC board, with a readable name: "Arduino Mega – GRBL · ttyACM0".
/// Built-in serial ports (ttyS*) and other non-USB ports are left out.
#[cfg(target_arch = "wasm32")]
pub fn board_ports() -> Vec<(String, String)> {
    Vec::new() // no serial ports in the web version
}

#[cfg(not(target_arch = "wasm32"))]
pub fn board_ports() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| {
            let short = p
                .port_name
                .rsplit('/')
                .next()
                .unwrap_or(&p.port_name)
                .to_string();
            match &p.port_type {
                serialport::SerialPortType::UsbPort(u) => {
                    let name = board_label(u.vid, u.pid, u.product.as_deref())
                        .unwrap_or_else(|| format!("USB {:04x}:{:04x}", u.vid, u.pid));
                    Some((p.port_name.clone(), format!("{name} · {short}")))
                }
                // no USB details (udev missing): keep the usual USB serial names
                _ if short.starts_with("ttyACM") || short.starts_with("ttyUSB") => {
                    Some((p.port_name.clone(), short))
                }
                _ => None,
            }
        })
        .collect();
    v.sort();
    if crate::mach3::present() {
        v.push((MACH3_PORT.into(), MACH3_PORT.into()));
    }
    v
}

/// Identity of a USB board that stays the same on another port. None: no serial number
/// (many CH340), two boards could not be told apart.
#[cfg(target_arch = "wasm32")]
pub fn usb_id(_port: &str) -> Option<String> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub fn usb_id(port: &str) -> Option<String> {
    let ps = serialport::available_ports().ok()?;
    let p = ps.into_iter().find(|p| p.port_name == port)?;
    let serialport::SerialPortType::UsbPort(u) = p.port_type else {
        return None;
    };
    let sn = u.serial_number.filter(|s| !s.trim().is_empty())?;
    Some(format!("usb {:04x}:{:04x} {}", u.vid, u.pid, sn.trim()))
}

/// Smoothieboard USB identifier (1d50:6015), also used by Re-ARM / MKS SBase with Smoothieware:
/// refused before anything is sent to it.
#[cfg(target_arch = "wasm32")]
pub fn is_smoothie_usb(_port: &str) -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub fn is_smoothie_usb(port: &str) -> bool {
    serialport::available_ports().is_ok_and(|ps| {
        ps.iter().any(|p| {
            p.port_name == port
                && matches!(&p.port_type, serialport::SerialPortType::UsbPort(u)
                    if (u.vid == 0x1d50 && u.pid == 0x6015) || u.product.as_deref().is_some_and(|n| n.to_lowercase().contains("smoothie")))
        })
    })
}
pub enum Target {
    Serial(String, u32),
    Sim,
    SimHal,
    /// Answers like Smoothieware (tests: it must be refused).
    #[cfg(test)]
    SimSmoothie,
    /// Tests: a torch that ignores the spindle stop.
    #[cfg(test)]
    SimTorchStuck,
    /// grbl-Mega-5X, Grbl_ESP32 or FluidNC simulator.
    SimKind(crate::sim::SimKind),
    /// grblHAL Ethernet / WiFi: "192.168.5.1:23".
    Tcp(String),
    /// Mach3 USB board; true: the simulated one.
    Mach3(bool),
}

pub enum Cmd {
    Line(String),
    /// Line sent without echo in the console ($G, $#, $$).
    Hidden(String),
    Realtime(u8),
    /// Handwheel turned by `dist` mm (see `core::wheel`): no stacking, stop when it stops.
    Wheel {
        axis: char,
        dist: f64,
        max_feed: f64,
        precise: bool,
        idle_ms: u64,
    },
    /// Handwheel released (`hard` = false) or page / axis / focus changed (`hard` = true).
    WheelStop {
        hard: bool,
    },
    /// Synchronization: `Event::Synced(id)` when all moves are finished.
    Sync(u64),
    /// `z_shift`: DRY RUN, absolute Z raised by this (mm, 0 = normal run) (#31).
    /// `serial`: next serial number of `G47 P1` (#26).
    /// `tools`: TOOL table diameters for G41 / G42 (#32).
    StartFile {
        lines: Vec<String>,
        start: usize,
        preamble: Vec<String>,
        tool: u32,
        z_shift: f64,
        serial: u32,
        tools: crate::core::comp::ToolRadii,
    },
    ResumeFile,
    /// Pause at the end of the current block: no more lines sent, the controller
    /// buffer empties, then `Event::Paused(Pause::Operator)`. An arc or an emulated
    /// cycle (G81-G89) is finished first.
    PauseFile,
    AbortFile,
    /// SINGLE BLOCK, OPTION STOP, BLOCK DELETE; M6 left to the controller if it can.
    SetOpts {
        sb: bool,
        opt: bool,
        bd: bool,
        m6_native: bool,
        /// Plasma (#40): the spindle output is a torch, never left on while stopped.
        torch: bool,
        /// Lathe (#16): Haas threading.
        turning: bool,
    },
    /// RAPIDS 5 %: G0 moves sent as G1 at this feed (mm/min); None = normal rapids.
    SlowRapid(Option<f64>),
    /// FluidNC: `$CD`, the running config as YAML (`Event::Yaml`).
    YamlRead,
    SoftReset,
    /// Jog cancel of the remote screen (#115): also the jogs not sent yet.
    #[cfg(not(target_arch = "wasm32"))]
    JogStop,
    /// Where to write the machine state for the remote screen (#115).
    #[cfg(not(target_arch = "wasm32"))]
    Watch(std::sync::Arc<crate::remote::Board>),
    Disconnect,
}

#[derive(Clone, Debug)]
pub enum Pause {
    SingleBlock,
    ToolChange {
        tool: u32,
        line: usize,
    },
    /// Operator pause at the end of a block (`Cmd::PauseFile`): everything sent is
    /// finished, `next` is the first source line not sent yet.
    Operator {
        next: usize,
    },
}

pub enum Event {
    Connected(String),
    /// Reply to `$I`: what the controller can do.
    Caps(Capabilities),
    Rx(String),
    Tx(String),
    Status(Status),
    /// true: the board stopped answering; false: it answers again.
    Silent(bool),
    Msg(Msg),
    Setting(u32, f64),
    /// FluidNC running config (`$CD`), as printed by the board.
    Yaml(String),
    Synced(u64),
    /// `at`: position (source line, sub-line) of the last finished line.
    Progress {
        sent: usize,
        acked: usize,
        at: Pos,
    },
    /// Impossible line met while machining: feed hold sent, nothing of it was sent.
    Fault {
        line: usize,
        msg: String,
    },
    Paused(Pause),
    /// Plasma: torch switched off by the FEED HOLD; CYCLE START lights it again.
    TorchCut,
    /// A `G47 P1` used the serial number: this is the next one (to save at once).
    Serial(u32),
    FileEnd {
        ok: bool,
        msg: String,
    },
    Alarm(u32),
    GrblError {
        code: u32,
        line: Option<usize>,
        cmd: String,
    },
    Reset,
    Error(String),
    Disconnected,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Manual,
    Hidden,
    /// Reply to `$I` being read.
    Caps,
    /// Reply to `version` being read: no version in `$I`, a Smoothieware board
    /// is recognized this way (to be refused).
    CapsVersion,
    /// `$CD` (FluidNC): lines collected until "ok".
    ConfDump,
    /// `$J` of the handwheel.
    Wheel,
    File(Pos),
    Preamble,
    Sync(u64),
    StreamSync,
    EndSync,
}

/// A torch still reported on this long after the order to go out: RESET.
const TORCH_OFF: Duration = Duration::from_millis(1500);

/// M3 / M4: on, M5 / M2 / M30: off.
fn torch_word(l: &str) -> Option<bool> {
    gcode::words(l).iter().rev().find_map(|&(c, v)| match v {
        _ if c != 'M' => None,
        3.0 | 4.0 => Some(true),
        2.0 | 5.0 | 30.0 => Some(false),
        _ => None,
    })
}

struct Stream {
    lines: Vec<String>,
    next: usize,
    preamble: VecDeque<String>,
    pending: VecDeque<(Kind, String)>,
    paused: bool,
    waiting: Option<Pause>,
    ending: bool,
    last_t: u32,
    sent: usize,
    /// Expansions of the current source line.
    tr: Translator,
    /// M6 of the current source line: pause once all its lines are sent.
    m6_after: Option<Pause>,
    /// Operator pause asked (`Cmd::PauseFile`), taken at the end of the current block.
    pause_req: bool,
    /// M6 sent to the controller as is (its own tool change), no pause.
    native_m6: bool,
    /// RAPIDS 5 % (done by the software, below what GRBL offers): G0 → G1 at this feed (mm/min).
    slow_rapid: Option<f64>,
    /// Modal state of the lines sent so far (motion code × 10, G20, F in program units).
    sent_motion: i32,
    sent_inch: bool,
    sent_f: f64,
    /// DRY RUN (#31): absolute Z of the program lines raised by this (mm, 0 = normal).
    z_shift: f64,
    z_state: ZShift,
    /// Plasma: torch on in the lines sent so far. The program then stops nowhere (SINGLE
    /// BLOCK, pause): the arc would burn on the spot.
    torch: bool,
    lit: bool,
}

/// RAPIDS 5 %: a rapid move (modal G0 with axis words) becomes `G1 … F<slow>`, followed by
/// `G0 F<program feed>` so that GRBL is back in G0 with the program feed afterwards.
/// Other lines are returned unchanged. Tracks the modal state of every line sent.
fn slow_rapid_line(
    l: String,
    slow: Option<f64>,
    motion: &mut i32,
    inch: &mut bool,
    f: &mut f64,
) -> Vec<String> {
    let toks = gcode::tokens(&l);
    let (mut axis, mut non_modal) = (false, false);
    for (c, v, _, _) in &toks {
        match c {
            'G' => match (v * 10.0).round() as i32 {
                m @ (0 | 10 | 20 | 30 | 382 | 383 | 384 | 385 | 730 | 800 | 810..=890) => {
                    *motion = m
                }
                200 => *inch = true,
                210 => *inch = false,
                // axis words of these codes are not a motion of the modal mode
                100 | 280 | 281 | 300 | 301 | 431 | 920 | 921 | 922 | 923 => non_modal = true,
                _ => {}
            },
            'F' => *f = *v,
            'X' | 'Y' | 'Z' | 'A' | 'B' | 'C' => axis = true,
            _ => {}
        }
    }
    let Some(slow) = slow.filter(|_| *motion == 0 && axis && !non_modal) else {
        return vec![l];
    };
    let feed = if *inch { slow / 25.4 } else { slow };
    let mut rest = String::new();
    let mut last = 0;
    for (c, v, a, b) in &toks {
        if (*c == 'G' && (v * 10.0).round() as i32 == 0) || *c == 'F' {
            rest += &l[last..*a];
            last = *b;
        }
    }
    rest += &l[last..];
    let mut back = String::from("G0");
    if *f > 0.0 {
        back += &format!("F{}", trim_num(*f));
    }
    vec![format!("G1{rest}F{}", trim_num(feed)), back]
}

/// Modal state followed by the DRY RUN Z shift (#31).
#[derive(Clone, Copy, Debug)]
struct ZShift {
    abs: bool,
    inch: bool,
    /// Modal motion ×10 (0, 10, 20, 30, 730, 810...).
    motion: i32,
}

impl Default for ZShift {
    fn default() -> Self {
        Self {
            abs: true,
            inch: false,
            motion: 0,
        }
    }
}

/// DRY RUN (#31): the absolute Z of the line (and the R of a drilling cycle) raised by
/// `dz_mm`, converted to the unit of the line. Unchanged: G53 lines, G91, `$` lines.
fn z_shift_line(l: String, dz_mm: f64, st: &mut ZShift) -> String {
    if l.starts_with('$') {
        return l;
    }
    let toks = gcode::tokens(&l);
    let mut g53 = false;
    for (c, v, _, _) in &toks {
        if *c == 'G' {
            match (v * 10.0).round() as i32 {
                900 => st.abs = true,
                910 => st.abs = false,
                200 => st.inch = true,
                210 => st.inch = false,
                // G43.1: its Z is a tool length offset, not a position
                530 | 431 => g53 = true,
                m @ (0 | 10 | 20 | 30 | 382 | 383 | 384 | 385 | 730 | 800 | 810..=890) => {
                    st.motion = m
                }
                _ => {}
            }
        }
    }
    if dz_mm == 0.0 || g53 || !st.abs {
        return l;
    }
    let dz = if st.inch { dz_mm / 25.4 } else { dz_mm };
    let cycle = st.motion == 730 || (810..=890).contains(&st.motion);
    let mut out = String::with_capacity(l.len() + 8);
    let mut last = 0;
    for (c, v, a, b) in &toks {
        if *c == 'Z' || (*c == 'R' && cycle) {
            out += &l[last..*a + 1];
            out += &trim_num(v + dz);
            last = *b;
        }
    }
    out += &l[last..];
    out
}

fn trim_num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl Stream {
    /// `start` is always a source line: a restart begins at the start of the line,
    /// never in the middle of an expansion. The modal state (active drilling cycle, R, Q,
    /// Z, G98/G99, F) is rebuilt by replaying the previous lines; `pos` is the
    /// machine position (last status report), tracked through the preamble.
    fn new(
        lines: Vec<String>,
        start: usize,
        preamble: Vec<String>,
        tool: u32,
        mut tr: Translator,
        pos: Option<[f64; 3]>,
    ) -> Self {
        // G41 / G42 need the whole program (#32)
        tr.prepare(&lines);
        tr.replay(&lines[..start.min(lines.len())]);
        if let Some(p) = pos {
            tr.set_pos(p);
        }
        tr.replay_extra(&preamble);
        Self {
            lines,
            next: start,
            preamble: preamble.into(),
            pending: VecDeque::new(),
            paused: false,
            waiting: None,
            ending: false,
            last_t: tool,
            sent: start,
            tr,
            m6_after: None,
            pause_req: false,
            native_m6: false,
            slow_rapid: None,
            sent_motion: 0,
            sent_inch: false,
            sent_f: 0.0,
            z_shift: 0.0,
            z_state: ZShift::default(),
            torch: false,
            lit: false,
        }
    }

    /// Serial number of the next `G47 P1`, given after the replay (a restart does not count).
    fn set_serial(&mut self, n: u32) {
        self.tr.set_serial(n);
    }

    /// DRY RUN of a plasma: the lines without their M3 / M4, the torch never lights.
    fn no_torch(&self, l: String) -> String {
        if !self.torch || self.z_shift == 0.0 || torch_word(&l) != Some(true) {
            return l;
        }
        gcode::remove_m(&gcode::remove_m(&l, 3.0), 4.0)
    }

    /// Fills `pending` with the next line(s) to send.
    /// Error: the next source line is impossible (nothing of it is sent).
    fn prepare(&mut self, sb: bool, opt: bool, bd: bool) -> Result<(), Problem> {
        if !self.pending.is_empty() || self.paused || self.waiting.is_some() {
            return Ok(());
        }
        // operator pause: once the current source line is completely sent
        // (whole emulated cycle, whole preamble), never in the middle of it
        if self.pause_req
            && !(self.torch && self.lit)
            && self.preamble.is_empty()
            && self.tr.is_idle()
            && self.m6_after.is_none()
        {
            self.pause_req = false;
            self.pending.push_back((Kind::StreamSync, SYNC.to_string()));
            self.waiting = Some(Pause::Operator { next: self.next });
            return Ok(());
        }
        if let Some(p) = self.preamble.pop_front() {
            // its Z are final (0 = not raised), but its G20 / G91 / G1 count for the program
            let p = z_shift_line(self.no_torch(p), 0.0, &mut self.z_state);
            for x in slow_rapid_line(
                p,
                self.slow_rapid,
                &mut self.sent_motion,
                &mut self.sent_inch,
                &mut self.sent_f,
            ) {
                self.pending.push_back((Kind::Preamble, x));
            }
            return Ok(());
        }
        while self.pending.is_empty() {
            // a) lines of the current expansion
            if let Some((pos, l)) = self.tr.next_line() {
                let l = z_shift_line(self.no_torch(l), self.z_shift, &mut self.z_state);
                for x in slow_rapid_line(
                    l,
                    self.slow_rapid,
                    &mut self.sent_motion,
                    &mut self.sent_inch,
                    &mut self.sent_f,
                ) {
                    if let Some(on) = torch_word(&x) {
                        self.lit = on;
                    }
                    self.pending.push_back((Kind::File(pos), x));
                }
                if self.tr.is_idle() && self.m6_after.is_some() {
                    self.pending.push_back((Kind::StreamSync, SYNC.to_string()));
                    self.waiting = self.m6_after.take();
                    self.pause_req = false; // the tool change already stops the program
                } else if sb && pos.stop && !(self.torch && self.lit) {
                    // SINGLE BLOCK: one line sent (native or emulated) per CYCLE START,
                    // one stroke for a G47
                    self.pending.push_back((Kind::StreamSync, SYNC.to_string()));
                    self.waiting = Some(Pause::SingleBlock);
                }
                continue;
            }
            // b) source line reduced to nothing ("M6" alone): pause right away
            if let Some(p) = self.m6_after.take() {
                self.pending.push_back((Kind::StreamSync, SYNC.to_string()));
                self.waiting = Some(p);
                self.pause_req = false;
                break;
            }
            // c) next source line, translated now
            if self.next >= self.lines.len() {
                break;
            }
            let idx = self.next;
            let mut l = self.lines[idx].clone();
            if l.starts_with('/') {
                if bd {
                    self.next += 1;
                    continue; // BLOCK DELETE active: the line is skipped
                }
                l = l[1..].to_string();
            }
            if l.is_empty() {
                self.next += 1;
                continue;
            }
            let m6 = !self.native_m6 && gcode::has_m(&l, 6.0);
            if m6 {
                l = gcode::remove_m(&l, 6.0);
            }
            if gcode::has_m(&l, 1.0) {
                // GRBL ignores M1: replaced by M0 if OPTION STOP is active
                l = gcode::remove_m(&l, 1.0);
                if opt {
                    l.push_str("M0");
                }
            }
            let e = self.tr.translate(idx, &l)?;
            self.next += 1;
            let cl = gcode::clean_line(&l);
            if gcode::has_m(&cl, 30.0) || gcode::has_m(&cl, 2.0) {
                self.next = self.lines.len(); // end of program: what follows is not sent
            }
            if let Some(t) = gcode::t_word(&l) {
                self.last_t = t;
            }
            if m6 {
                self.m6_after = Some(Pause::ToolChange {
                    tool: self.last_t,
                    line: idx,
                });
            }
            self.tr.push(e);
        }
        if self.pending.is_empty()
            && self.next >= self.lines.len()
            && self.tr.is_idle()
            && self.waiting.is_none()
            && !self.ending
        {
            // Last sync: the end is reported when the machine has really finished.
            self.pending.push_back((Kind::EndSync, SYNC.to_string()));
            self.ending = true;
        }
        Ok(())
    }
}

pub fn spawn(target: Target, ctx: egui::Context) -> (Sender<Cmd>, Receiver<Event>) {
    let (tc, rc) = mpsc::channel();
    let (te, re) = mpsc::channel();
    // desktop: its own thread; web: an async task of the page (no threads in the browser)
    #[cfg(not(target_arch = "wasm32"))]
    thread::spawn(move || pollster::block_on(run(target, rc, te, ctx)));
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(run(target, rc, te, ctx));
    (tc, re)
}

/// Gives the hand back between two turns of the loop: nothing on the desktop (the port
/// reads already wait a little), a short timer in the browser so the page keeps running.
#[cfg(not(target_arch = "wasm32"))]
async fn pace() {}

#[cfg(target_arch = "wasm32")]
async fn pace() {
    gloo_timers::future::TimeoutFuture::new(4).await;
}

async fn run(target: Target, cmds: Receiver<Cmd>, tx: Sender<Event>, ctx: egui::Context) {
    let emit = |e: Event| {
        let _ = tx.send(e);
        ctx.request_repaint();
    };

    // Smoothieboard (USB identifier): not supported, nothing is sent to it
    if let Target::Serial(n, _) = &target {
        if is_smoothie_usb(n) {
            emit(Event::Error(smoothie_refused()));
            emit(Event::Disconnected);
            return;
        }
    }
    // network: no board restart when opening, no need to wait long
    let boot_wait = if matches!(target, Target::Tcp(_) | Target::Mach3(_)) {
        Duration::from_millis(500)
    } else {
        BOOT_WAIT
    };
    let opened: Result<(Box<dyn Transport>, String), String> = match target {
        Target::Sim => Ok((
            Box::new(Sim::new()) as Box<dyn Transport>,
            SIM_PORT.to_string(),
        )),
        Target::SimHal => Ok((
            Box::new(Sim::new_hal()) as Box<dyn Transport>,
            SIM_HAL_PORT.to_string(),
        )),
        #[cfg(test)]
        Target::SimSmoothie => Ok((
            Box::new(Sim::new_smoothie()) as Box<dyn Transport>,
            "SIMULATION Smoothie".to_string(),
        )),
        #[cfg(test)]
        Target::SimTorchStuck => Ok((
            Box::new(Sim::new_torch_stuck()) as Box<dyn Transport>,
            "SIMULATION Smoothie".to_string(),
        )),
        Target::SimKind(k) => {
            let name = SIM_FAMILY
                .iter()
                .find(|(_, x)| *x == k)
                .map_or(SIM_PORT, |(n, _)| n);
            Ok((
                Box::new(Sim::new_kind(k)) as Box<dyn Transport>,
                name.to_string(),
            ))
        }
        #[cfg(target_arch = "wasm32")]
        Target::Serial(n, _) => Err(format!("{n} : pas de port série dans la version web")),
        #[cfg(not(target_arch = "wasm32"))]
        Target::Serial(n, b) => serialport::new(&n, b)
            .timeout(Duration::from_millis(10))
            .open()
            .map(|p| {
                (
                    Box::new(SerialT(p)) as Box<dyn Transport>,
                    format!("{n} @ {b}"),
                )
            })
            .map_err(|e| format!("Impossible d'ouvrir {n} : {e}")),
        #[cfg(target_arch = "wasm32")]
        Target::Mach3(_) => Err("Mach3 USB".into()),
        #[cfg(not(target_arch = "wasm32"))]
        Target::Mach3(sim) => {
            let file = crate::config::dir().join(crate::config::MACHINE_FILE);
            if sim {
                // the tests must not depend on the settings of the user
                let file = (!cfg!(test)).then_some(file);
                crate::mach3::open_sim(file).map(|t| (t, MACH3_SIM.to_string()))
            } else {
                crate::mach3::open(file).map(|t| (t, MACH3_PORT.to_string()))
            }
        }
        Target::Tcp(a) => TcpT::open(&a)
            .map(|t| (Box::new(t) as Box<dyn Transport>, format!("tcp://{a}")))
            .map_err(|e| format!("Impossible de joindre {a} : {e}")),
    };
    let (mut port, name) = match opened {
        Ok(v) => v,
        Err(e) => {
            emit(Event::Error(e));
            emit(Event::Disconnected);
            return;
        }
    };
    emit(Event::Connected(name));

    let mut manual: VecDeque<(Kind, String)> = VecDeque::new();
    let mut caps = Capabilities::default();
    // work position from the last status report (mm): starting point for cycle tracking
    let mut last_wpos: Option<[f64; 3]> = None;
    // $13=1: the board reports in inches; everything is turned into mm on arrival
    let mut rep_inch = false;
    let mut caps_rx = Capabilities::default();
    let mut in_flight: RxWindow<Kind> = RxWindow::new(caps.rx_buffer);
    let mut stream: Option<Stream> = None;
    let (mut sb, mut opt, mut bd) = (false, false, false);
    // plasma: when the torch was switched off in this hold, and the last report says it is on
    let (mut torch, mut lit) = (false, false);
    // M6 of the board waited for; board busy: nothing sent before this time
    let (mut m6_wait, mut busy) = (false, None::<Instant>);
    let mut torch_cut: Option<Instant> = None;
    let mut rxb: Vec<u8> = Vec::new();
    let mut buf = [0u8; 1024];
    let mut parser = StatusParser::new();
    let t0 = Instant::now();
    let mut greeted = false;
    let mut last_poll = Instant::now();
    // silent board: `?` without any reply since `last_rx` (polls counted too: a loop
    // that was itself asleep is not a silent board)
    let mut last_rx = Instant::now();
    let mut unanswered = 0;
    let mut silent = false;
    // $H sent, not finished: GRBL answers nothing while homing
    let mut homing = false;
    let mut last_gc = Instant::now();
    // `$I` got no version: `version` is tried once (a Smoothieware board answers it)
    let mut tried_version = false;
    // last line sent or received (status reports excluded): end of replies without "ok"
    let mut quiet = Instant::now();
    let mut dump_buf: Vec<String> = Vec::new();
    let mut wheel = crate::core::wheel::Wheel::new();
    // Jog cancel of the handwheel waiting for the "ok" of the lines sent (#21):
    // grbl-Mega-5X empties its serial buffer on 0x85, a line not read yet would be
    // lost with its "ok" and the handwheel would wait for it forever.
    let mut cancel_wait: Option<Instant> = None;
    let mut m6_native = false;
    #[cfg(not(target_arch = "wasm32"))]
    let mut board: Option<std::sync::Arc<crate::remote::Board>> = None;
    // modal state seen in $G
    let mut modal_inch = false;
    let mut modal_f: Option<f64> = None;
    let mut slow_rapid: Option<f64> = None;
    // units of the lines sent directly (G20 / G21 seen in $G or in those lines)
    let mut man_inch = false;

    macro_rules! out {
        ($d:expr) => {{
            if let Err(e) = port.send($d) {
                emit(Event::Error(format!("Port série : {e}")));
                emit(Event::Disconnected);
                return;
            }
        }};
    }

    let queries = |m: &mut VecDeque<(Kind, String)>| m.push_back((Kind::Caps, "$I".to_string()));

    // End of the capability reply: settings, offsets and modal state follow.
    macro_rules! finish_caps {
        () => {{
            let mut c = std::mem::take(&mut caps_rx);
            c.finish();
            if c.firmware == Firmware::Grbl && c.version.is_empty() && !tried_version {
                tried_version = true;
                manual.push_front((Kind::CapsVersion, "version".to_string()));
            } else if c.firmware == Firmware::Smoothie {
                emit(Event::Rx(c.summary()));
                emit(Event::Error(smoothie_refused()));
                emit(Event::Disconnected);
                return;
            } else {
                caps = c;
                parser.map = caps.axis_map();
                in_flight.set_size(caps.rx_buffer);
                emit(Event::Caps(caps.clone()));
                if caps.dollar_settings {
                    manual.push_back((Kind::Hidden, "$$".to_string()));
                }
                if caps.settings == crate::core::SettingsStyle::Yaml {
                    manual.push_back((Kind::ConfDump, "$CD".to_string()));
                    manual.push_back((Kind::Hidden, "$Config/Filename".to_string()));
                }
                for q in ["$#", "$G"] {
                    manual.push_back((Kind::Hidden, q.to_string()));
                }
            }
        }};
    }

    // What the handwheel asks: a $J line (ahead of the queue) or the jog cancel byte
    macro_rules! wheel_out {
        ($o:expr) => {{
            match $o {
                crate::core::wheel::Out::Jog(l) => manual.push_back((Kind::Wheel, l)),
                crate::core::wheel::Out::Cancel => {
                    if greeted {
                        if in_flight.is_empty() {
                            out!(&[protocol::rt::JOG_CANCEL]);
                        } else {
                            // sent once the controller has read everything (see below)
                            cancel_wait.get_or_insert_with(Instant::now);
                        }
                    }
                    let before = manual.len();
                    manual.retain(|(k, _)| *k != Kind::Wheel);
                    wheel.dropped(before - manual.len());
                }
            }
        }};
    }

    loop {
        pace().await;
        // 1) Commands from the interface
        loop {
            match cmds.try_recv() {
                Ok(Cmd::Line(l)) => {
                    // RAPIDS 5 % also for the moves sent directly (GO TO, console):
                    // only an explicit G0 is converted (the modal motion of the board isn't known here)
                    if l.contains(['G', 'g'])
                        && gcode::tokens(&gcode::clean_line(&l))
                            .iter()
                            .any(|(c, v, _, _)| *c == 'G' && *v == 20.0)
                    {
                        man_inch = true;
                    }
                    if gcode::tokens(&gcode::clean_line(&l))
                        .iter()
                        .any(|(c, v, _, _)| *c == 'G' && *v == 21.0)
                    {
                        man_inch = false;
                    }
                    let explicit_g0 = gcode::tokens(&gcode::clean_line(&l))
                        .iter()
                        .any(|(c, v, _, _)| *c == 'G' && *v == 0.0);
                    if slow_rapid.is_some() && explicit_g0 {
                        let (mut m, mut inch, mut f) = (0, man_inch, modal_f.unwrap_or(0.0));
                        for (i, x) in slow_rapid_line(
                            gcode::clean_line(&l),
                            slow_rapid,
                            &mut m,
                            &mut inch,
                            &mut f,
                        )
                        .into_iter()
                        .enumerate()
                        {
                            manual.push_back((if i == 0 { Kind::Manual } else { Kind::Hidden }, x));
                        }
                    } else {
                        let unit = l.trim().starts_with("$13=");
                        manual.push_back((Kind::Manual, l));
                        // report unit changed: read it again
                        if unit {
                            manual.push_back((Kind::Hidden, "$$".to_string()));
                        }
                    }
                }
                Ok(Cmd::Wheel {
                    axis,
                    dist,
                    max_feed,
                    precise,
                    idle_ms,
                }) => {
                    wheel.set_idle_ms(idle_ms);
                    for o in wheel.click(Instant::now(), axis, dist, max_feed, precise) {
                        wheel_out!(o);
                    }
                }
                Ok(Cmd::WheelStop { hard }) => {
                    for o in wheel.stop(Instant::now(), hard) {
                        wheel_out!(o);
                    }
                }
                Ok(Cmd::YamlRead) => manual.push_back((Kind::ConfDump, "$CD".to_string())),
                Ok(Cmd::Hidden(l)) => manual.push_back((Kind::Hidden, l)),
                Ok(Cmd::Sync(id)) => manual.push_back((Kind::Sync(id), SYNC.to_string())),
                Ok(Cmd::Realtime(b)) => {
                    if !greeted {
                        // while the board is starting: nothing is sent
                    } else {
                        out!(&[b]);
                    }
                }
                Ok(Cmd::SetOpts {
                    sb: a,
                    opt: b,
                    bd: c,
                    m6_native: m,
                    torch: t,
                    turning,
                }) => {
                    torch = t;
                    caps.turning = turning;
                    sb = a;
                    opt = b;
                    bd = c;
                    m6_native = m;
                }
                Ok(Cmd::StartFile {
                    lines,
                    start,
                    preamble,
                    tool,
                    z_shift,
                    serial,
                    tools,
                }) => {
                    let mut s = Stream::new(
                        lines,
                        start,
                        preamble,
                        tool,
                        Translator::new(caps.clone()).with_tools(tools),
                        last_wpos,
                    );
                    s.set_serial(serial);
                    s.z_shift = z_shift;
                    s.z_state.inch = modal_inch;
                    s.slow_rapid = slow_rapid;
                    // native M6 only if the controller has it (Capabilities) and the operator wants it
                    s.native_m6 = m6_native && caps.native_m6;
                    s.sent_inch = modal_inch;
                    s.sent_f = modal_f.unwrap_or(0.0);
                    stream = Some(s);
                }
                Ok(Cmd::SlowRapid(v)) => {
                    // applies to the lines not sent yet
                    slow_rapid = v;
                    if let Some(s) = stream.as_mut() {
                        s.slow_rapid = v;
                    }
                }
                Ok(Cmd::ResumeFile) => {
                    if let Some(s) = stream.as_mut() {
                        s.paused = false;
                    }
                }
                Ok(Cmd::PauseFile) => {
                    if let Some(s) = stream.as_mut() {
                        if !s.paused && s.waiting.is_none() {
                            s.pause_req = true;
                        }
                    }
                }
                Ok(Cmd::AbortFile) => {
                    if stream.take().is_some() {
                        emit(Event::FileEnd {
                            ok: false,
                            msg: "Programme annulé.".into(),
                        });
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                Ok(Cmd::JogStop) => {
                    manual.retain(|(k, l)| *k != Kind::Manual || !l.starts_with("$J"));
                    if greeted {
                        // once the board has read the jog (see below), 300 ms at most
                        cancel_wait.get_or_insert_with(Instant::now);
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                Ok(Cmd::Watch(b)) => board = Some(b),
                Ok(Cmd::SoftReset) => {
                    out!(&[protocol::rt::SOFT_RESET]);
                    wheel.reset();
                    cancel_wait = None;
                    (m6_wait, busy) = (false, None);
                    manual.clear();
                    in_flight.clear();
                    if stream.take().is_some() {
                        emit(Event::FileEnd {
                            ok: false,
                            msg: "Programme arrêté (RESET).".into(),
                        });
                    }
                }
                Ok(Cmd::Disconnect) | Err(TryRecvError::Disconnected) => {
                    if lit {
                        // nobody left to switch it off
                        out!(&[protocol::rt::SOFT_RESET]);
                    }
                    emit(Event::Disconnected);
                    return;
                }
                Err(TryRecvError::Empty) => break,
            }
        }

        // Handwheel: next segment, or cancel when it stopped turning
        for o in wheel.tick(Instant::now()) {
            wheel_out!(o);
        }

        // 2) Prepare the program lines (translated when they are sent)
        if let Some(s) = stream.as_mut() {
            s.torch = torch;
            if let Err(p) = s.prepare(sb, opt, bd) {
                // Safety net: impossible line while machining → stop BEFORE sending it
                out!(&[protocol::rt::FEED_HOLD]);
                emit(Event::Fault {
                    line: p.line,
                    msg: p.reason.clone(),
                });
                stream = None;
                emit(Event::FileEnd {
                    ok: false,
                    msg: format!(
                        "Programme arrêté {HELD} avant la ligne {} : {}",
                        p.line + 1,
                        p.reason
                    ),
                });
            }
        }

        // Deferred handwheel cancel: everything acknowledged (a few ms), or 300 ms at most
        if let Some(t) = cancel_wait {
            if in_flight.is_empty() || t.elapsed() > Duration::from_millis(300) {
                cancel_wait = None;
                out!(&[protocol::rt::JOG_CANCEL]);
            }
        }

        // 3) Fill the GRBL buffer (not while the board is starting, nor before a
        // deferred jog cancel: a line sent now could be lost by the cancel)
        while greeted && cancel_wait.is_none() {
            // M6 done by the board (FluidNC macro): what follows it would be refused
            // (error:120) or run in the middle of the change
            if m6_wait && !in_flight.is_empty() || busy.is_some_and(|t| Instant::now() < t) {
                break;
            }
            m6_wait = false;
            let from_manual = !manual.is_empty();
            let front = if from_manual {
                manual.front().cloned()
            } else {
                stream.as_ref().and_then(|s| s.pending.front().cloned())
            };
            let Some((kind, line)) = front else { break };
            let n = line.len() + 1;
            if in_flight.too_long(n) {
                if from_manual {
                    emit(Event::Error(format!("Ligne trop longue ignorée : {line}")));
                    manual.pop_front();
                    continue;
                }
                // a program line can't be skipped (the next moves would start from the
                // wrong point): the program stops, the lines already sent are held
                stream = None;
                out!(&[protocol::rt::FEED_HOLD]);
                emit(Event::FileEnd {
                    ok: false,
                    msg: format!(
                        "Programme arrêté {HELD} : ligne trop longue pour la carte ({} caractères) : {line}",
                        line.len()
                    ),
                });
                break;
            }
            if !in_flight.fits(n) {
                break;
            }
            if from_manual {
                manual.pop_front();
            } else if let Some(s) = stream.as_mut() {
                s.pending.pop_front();
                if let Kind::File(p) = kind {
                    s.sent = p.source;
                }
            }
            out!(format!("{line}\n").as_bytes());
            in_flight.push(kind, n);
            m6_wait = kind == Kind::Manual && gcode::has_m(&line, 6.0);
            homing |= line.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("$H"));
            quiet = Instant::now();
            if kind == Kind::Manual {
                emit(Event::Tx(line));
            }
        }

        // 4) Read the replies
        match port.recv(&mut buf) {
            Ok(0) => {}
            Ok(n) => {
                rxb.extend_from_slice(&buf[..n]);
                last_rx = Instant::now();
                unanswered = 0;
                if std::mem::take(&mut silent) {
                    emit(Event::Silent(false));
                }
            }
            Err(e) => {
                emit(Event::Error(format!("Port série : {e}")));
                emit(Event::Disconnected);
                return;
            }
        }

        while let Some(pos) = rxb.iter().position(|&b| b == b'\n') {
            let raw: Vec<u8> = rxb.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&raw).trim().to_string();
            // indentation kept for the FluidNC YAML ($CD)
            let untrimmed = String::from_utf8_lossy(&raw).trim_end().to_string();
            if line.is_empty() {
                continue;
            }
            let front_hidden = matches!(
                in_flight.front(),
                Some(Kind::Hidden | Kind::Caps | Kind::Wheel | Kind::ConfDump)
            );
            let is_ok = line == "ok" || line.starts_with("ok ");
            let is_err = line.starts_with("error:");
            if !line.starts_with('<') {
                quiet = Instant::now();
            }

            if line.starts_with('<') {
                if let Some(mut st) = parser.parse(&line) {
                    if rep_inch {
                        st.scale(protocol::INCH);
                    }
                    last_wpos = Some(st.wpos);
                    wheel.state(&st.state);
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(b) = &board {
                        b.set(&st.state);
                    }
                    lit = torch && st.acc.contains(['S', 'C']);
                    // here and not in the interface: it must work with a frozen window
                    if st.state != "Hold" {
                        torch_cut = None;
                    } else if lit {
                        match torch_cut {
                            None => {
                                out!(&[protocol::rt::SPINDLE_STOP]);
                                torch_cut = Some(Instant::now());
                                emit(Event::TorchCut);
                            }
                            // stopped and still burning: RESET is the only thing left
                            Some(t) if st.sub != "1" && t.elapsed() > TORCH_OFF => {
                                out!(&[protocol::rt::SOFT_RESET]);
                                torch_cut = Some(Instant::now());
                                stream = None;
                                emit(Event::Error(crate::t!(
                                    "La torche ne s'éteint pas pendant le FEED HOLD : RESET envoyé. Si elle brûle encore : arrêt d'urgence.",
                                    "The torch does not go out in FEED HOLD: RESET sent. If it still burns: E-stop."
                                )));
                            }
                            _ => {}
                        }
                    }
                    emit(Event::Status(st));
                }
            } else if matches!(in_flight.front(), Some(Kind::ConfDump))
                && !is_ok
                && !is_err
                && !line.starts_with('[')
            {
                dump_buf.push(untrimmed);
            } else if is_ok || is_err {
                // "error:" without a number: the text is shown as is
                let code = line
                    .strip_prefix("error:")
                    .map(|c| c.trim().parse::<u32>().unwrap_or(0));
                if code == Some(0) {
                    emit(Event::Rx(line.clone()));
                }
                match in_flight.pop() {
                    Some(Kind::Caps) | Some(Kind::CapsVersion) => {
                        // end of $I / version (or "error" from a board that doesn't know it: safe defaults)
                        finish_caps!();
                    }
                    Some(Kind::ConfDump) => {
                        let text = std::mem::take(&mut dump_buf).join("\n");
                        match code {
                            None => emit(Event::Yaml(text)),
                            Some(c) => emit(Event::GrblError {
                                code: c,
                                line: None,
                                cmd: "$CD".into(),
                            }),
                        }
                    }
                    Some(Kind::Wheel) => {
                        for o in wheel.acked(code.is_some()) {
                            wheel_out!(o);
                        }
                        if let Some(c) = code {
                            emit(Event::GrblError {
                                code: c,
                                line: None,
                                cmd: String::new(),
                            });
                        }
                    }
                    Some(Kind::File(p)) => {
                        let i = p.source;
                        let mut cmd = String::new();
                        if let Some(s) = stream.as_ref() {
                            cmd = s.lines.get(i).cloned().unwrap_or_default();
                            emit(Event::Progress {
                                sent: s.sent,
                                acked: i,
                                at: p,
                            });
                        }
                        // last line of a G47 P1 done: the number is used (a RESET before gives it back)
                        if let Some(n) = p.serial.filter(|_| code.is_none()) {
                            emit(Event::Serial(n));
                        }
                        if let Some(c) = code {
                            emit(Event::GrblError {
                                code: c,
                                line: Some(i),
                                cmd,
                            });
                            if stream.take().is_some() {
                                // the lines already in the controller buffer would still run
                                // (GRBL only drops the refused line): stop them
                                out!(&[protocol::rt::FEED_HOLD]);
                                emit(Event::FileEnd {
                                    ok: false,
                                    msg: format!(
                                        "Programme arrêté {HELD} : error:{c} à la ligne {}. RESET vide la carte.",
                                        i + 1
                                    ),
                                });
                            }
                        }
                    }
                    // FluidNC, macro still running: asked again
                    Some(Kind::Sync(id)) if code == Some(120) => {
                        busy = Some(Instant::now() + Duration::from_millis(200));
                        manual.push_front((Kind::Sync(id), SYNC.to_string()));
                    }
                    Some(Kind::Sync(id)) => emit(Event::Synced(id)),
                    Some(Kind::StreamSync) => {
                        if let Some(s) = stream.as_mut() {
                            if let Some(p) = s.waiting.take() {
                                s.paused = true;
                                emit(Event::Paused(p));
                            }
                        }
                    }
                    Some(Kind::EndSync) => {
                        if stream.take().is_some() {
                            emit(Event::FileEnd {
                                ok: true,
                                msg: "Fin du programme.".into(),
                            });
                        }
                    }
                    Some(Kind::Hidden) => {}
                    Some(Kind::Manual) => match code {
                        Some(c) => emit(Event::GrblError {
                            code: c,
                            line: None,
                            cmd: String::new(),
                        }),
                        None => emit(Event::Rx(line.clone())),
                    },
                    Some(Kind::Preamble) | None => {
                        if let Some(c) = code {
                            emit(Event::GrblError {
                                code: c,
                                line: None,
                                cmd: String::new(),
                            });
                            if stream.take().is_some() {
                                out!(&[protocol::rt::FEED_HOLD]);
                                emit(Event::FileEnd {
                                    ok: false,
                                    msg: format!("Reprise arrêtée {HELD} : error:{c} dans le préambule. RESET vide la carte."),
                                });
                            }
                        }
                    }
                }
            } else if matches!(in_flight.front(), Some(Kind::CapsVersion)) {
                caps_rx.feed(&line);
                emit(Event::Rx(line));
            } else if line.starts_with('[') {
                if matches!(in_flight.front(), Some(Kind::Caps)) {
                    caps_rx.feed(&line);
                }
                if let Some(m) = protocol::parse_bracket_axes(&line, &parser.map) {
                    let m = if rep_inch { m.scale(protocol::INCH) } else { m };
                    if let protocol::Msg::Gc(w) = &m {
                        modal_inch = w.iter().any(|x| x == "G20");
                        man_inch = modal_inch;
                        modal_f = w
                            .iter()
                            .find_map(|x| x.strip_prefix('F').and_then(|f| f.parse().ok()));
                    }
                    emit(Event::Msg(m));
                }
                if !front_hidden {
                    emit(Event::Rx(line));
                }
            } else if line.starts_with('$') && line.contains('=') {
                if let Some((k, v)) = line[1..].split_once('=') {
                    if let (Ok(k), Ok(v)) = (k.parse::<u32>(), v.trim().parse::<f64>()) {
                        if k == 13 {
                            rep_inch = v == 1.0;
                        }
                        emit(Event::Setting(k, v));
                    }
                }
                if !front_hidden {
                    emit(Event::Rx(line));
                }
            } else if let Some(code) = line.strip_prefix("ALARM:") {
                let n = code.trim().parse().unwrap_or(0);
                emit(Event::Alarm(n));
                // the macro of the M6 is dropped too: UNLOCK must go through
                m6_wait = false;
                emit(Event::Rx(line.clone()));
                if stream.take().is_some() {
                    emit(Event::FileEnd {
                        ok: false,
                        msg: format!("Programme arrêté : {line}"),
                    });
                }
            } else if line == "Smoothie" {
                // Smoothieware greeting: not supported
                emit(Event::Rx(line));
                emit(Event::Error(smoothie_refused()));
                emit(Event::Disconnected);
                return;
            } else if line.starts_with("Grbl") {
                // Startup or reset: the GRBL buffer is empty.
                in_flight.clear();
                manual.clear();
                // the handwheel's lines are gone with the buffer: it doesn't wait for them
                wheel.reset();
                cancel_wait = None;
                caps_rx = Capabilities::default();
                tried_version = false;
                greeted = true;
                if stream.take().is_some() {
                    emit(Event::FileEnd {
                        ok: false,
                        msg: "Programme arrêté : GRBL a redémarré.".into(),
                    });
                }
                emit(Event::Reset);
                emit(Event::Rx(line));
                queries(&mut manual);
            } else {
                emit(Event::Rx(line));
            }
        }

        // 5) Periodic queries
        if greeted && last_poll.elapsed() >= POLL {
            out!(b"?");
            last_poll = Instant::now();
            homing &= !in_flight.is_empty();
            unanswered += 1;
            if !silent && !homing && unanswered >= 10 && last_rx.elapsed() >= SILENCE {
                silent = true;
                emit(Event::Silent(true));
            }
        }
        if !greeted && t0.elapsed() > boot_wait {
            greeted = true; // board that doesn't restart when the port opens
            queries(&mut manual);
        }
        // `version` may not answer "ok": the reply ends after a short silence.
        // `$I` gets 2 s before safe defaults.
        let limit = match in_flight.front() {
            Some(Kind::CapsVersion) => Some(Duration::from_millis(400)),
            Some(Kind::Caps) => Some(Duration::from_millis(2000)),
            _ => None,
        };
        if limit.is_some_and(|l| quiet.elapsed() > l) {
            if let Some(Kind::Caps | Kind::CapsVersion) = in_flight.pop() {
                finish_caps!()
            }
            quiet = Instant::now();
        }
        let busy = |k: &Kind| {
            matches!(
                k,
                Kind::Hidden | Kind::Caps | Kind::CapsVersion | Kind::Wheel | Kind::ConfDump
            )
        };
        let hidden_busy =
            in_flight.kinds().any(busy) || manual.iter().any(|(k, _)| busy(k)) || !wheel.is_quiet();
        if greeted && !hidden_busy && last_gc.elapsed() >= Duration::from_secs(1) {
            manual.push_back((Kind::Hidden, "$G".to_string()));
            last_gc = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::translate::{Emu, Feature, Mode, FEATURES};

    /// Test emulation: M300 → 3 lines (outside the custom macros M100-M199, #19).
    static TEST_FEATURES: &[Feature] = &[Feature {
        code: "M300",
        description: ("test", "test"),
        matches: |w| w.iter().any(|(c, v)| *c == 'M' && *v == 300.0),
        consumes: |c, v| c == 'M' && v == 3000,
        native: |_| false,
        requires: ("", ""),
        emulate: Emu::Lines(|_| vec!["G0Z5".into(), "G1X1F100".into(), "G1X2".into()]),
    }];

    /// A board that stops answering is reported, then its return too; not during $H
    /// (GRBL is silent while homing).
    #[test]
    fn carte_muette() {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        use std::sync::Arc;
        let srv = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = srv.local_addr().unwrap().to_string();
        let mute = Arc::new(AtomicBool::new(false));
        let m = mute.clone();
        std::thread::spawn(move || {
            let (mut s, _) = srv.accept().unwrap();
            s.write_all(b"Grbl 1.1h ['$' for help]\r\n").unwrap();
            let mut b = [0u8; 256];
            let mut homing = false;
            let mut line = String::new();
            while let Ok(n @ 1..) = s.read(&mut b) {
                let mut out = String::new();
                for c in b[..n].iter().map(|c| *c as char) {
                    match c {
                        '?' if !homing => out += "<Idle|MPos:0.000,0.000,0.000|FS:0,0>\r\n",
                        '?' => {}
                        '\n' => {
                            homing |= line == "$H";
                            if !homing {
                                out += "ok\r\n";
                            }
                            line.clear();
                        }
                        c => line.push(c),
                    }
                }
                if !m.load(SeqCst) && s.write_all(out.as_bytes()).is_err() {
                    break;
                }
            }
        });
        let (tc, re) = spawn(Target::Tcp(addr), egui::Context::default());
        let silent = |secs| {
            wait(&re, secs, |e| match e {
                Event::Silent(s) => Some(*s),
                _ => None,
            })
        };
        assert_eq!(silent(3), None, "it answers");
        mute.store(true, SeqCst);
        assert_eq!(silent(5), Some(true));
        mute.store(false, SeqCst);
        assert_eq!(silent(5), Some(false));
        tc.send(Cmd::Line("$H".into())).unwrap();
        assert_eq!(silent(4), None, "homing: silence expected");
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// RAPIDS 5 %: a program rapid and a direct G0 (GO TO, console) both run at the slow feed,
    /// and the program ends normally.
    #[test]
    fn rapides_5_pourcent_session() {
        let (tc, re) = spawn(Target::Sim, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(()));
        tc.send(Cmd::Line("$X".into())).unwrap();
        tc.send(Cmd::SlowRapid(Some(120.0))).unwrap();
        tc.send(Cmd::StartFile {
            lines: vec!["G21G91".into(), "G0X2".into(), "G90".into()],
            start: 0,
            preamble: vec![],
            tool: 0,
            z_shift: 0.0,
            serial: 0,
            tools: Default::default(),
        })
        .unwrap();
        let f = wait(&re, 10, |e| match e {
            Event::Status(st) if st.state == "Run" && st.feed > 0.0 => Some(st.feed),
            _ => None,
        });
        assert_eq!(f, Some(120.0));
        let end = wait(&re, 15, |e| match e {
            Event::FileEnd { ok, .. } => Some(*ok),
            _ => None,
        });
        assert_eq!(end, Some(true), "the slow rapid program must end normally");
        // a move sent directly: G0 converted too
        tc.send(Cmd::Line("G21".into())).unwrap();
        tc.send(Cmd::Line("G91G0X-2".into())).unwrap();
        tc.send(Cmd::Line("G90".into())).unwrap();
        let g = wait(&re, 10, |e| match e {
            Event::Status(st) if st.state == "Run" && st.feed > 0.0 => Some(st.feed),
            _ => None,
        });
        assert_eq!(g, Some(120.0));
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// Audit 2026-12-03: a line refused by the controller (error:X) stops the program AND
    /// the lines already in the controller buffer (FEED HOLD): they would still run.
    #[test]
    fn erreur_arrete_le_tampon() {
        let (tc, re) = spawn(Target::Sim, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(()));
        tc.send(Cmd::Line("$X".into())).unwrap();
        tc.send(Cmd::StartFile {
            lines: vec![
                "G21G90G94".into(),
                "G0X0Y0".into(),
                "G1X5".into(), // no F: error:22
                "G0X50".into(),
                "G0X60".into(),
            ],
            start: 0,
            preamble: vec![],
            tool: 0,
            z_shift: 0.0,
            serial: 0,
            tools: Default::default(),
        })
        .unwrap();
        let end = wait(&re, 10, |e| match e {
            Event::FileEnd { ok, msg } => Some((*ok, msg.clone())),
            _ => None,
        });
        let (ok, msg) = end.expect("program end");
        assert!(!ok && msg.contains("error:22"), "{msg}");
        let st = wait(&re, 10, |e| match e {
            Event::Status(st) if st.state == "Hold" => Some(st.clone()),
            _ => None,
        });
        assert!(st.is_some(), "controller in FEED HOLD");
        // the next status reports: still held, the buffered G0 X50 / X60 don't run
        let moved = wait(&re, 2, |e| match e {
            Event::Status(s) if s.state != "Hold" => Some(s.state.clone()),
            _ => None,
        });
        assert_eq!(moved, None, "buffered lines ran");
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// Audit 2026-12-03 (2): a program line longer than the controller buffer is never
    /// skipped (the next moves would start from the wrong point): the program stops.
    #[test]
    fn ligne_trop_longue_arrete() {
        let (tc, re) = spawn(Target::Sim, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(()));
        tc.send(Cmd::Line("$X".into())).unwrap();
        let long = format!("G1X1F100{}", "M8".repeat(70));
        tc.send(Cmd::StartFile {
            lines: vec!["G21G90".into(), "G0X5".into()],
            start: 0,
            preamble: vec![long],
            tool: 0,
            z_shift: 0.0,
            serial: 0,
            tools: Default::default(),
        })
        .unwrap();
        let end = wait(&re, 10, |e| match e {
            Event::FileEnd { ok, msg } => Some((*ok, msg.clone())),
            _ => None,
        });
        let (ok, msg) = end.expect("program end");
        assert!(
            !ok && msg.contains(HELD) && msg.contains("trop longue"),
            "{msg}"
        );
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// G47 P1 completed: the next number comes back once the engraving is done (review #4).
    #[test]
    fn g47_numero_compte_a_la_fin() {
        let (tc, re) = spawn(Target::Sim, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(()));
        tc.send(Cmd::Line("$X".into())).unwrap();
        let lines = vec![
            "G21G90G0X0Y0Z5".to_string(),
            crate::gcode::clean_line("G47 P1 (#) X0 Y0 J2 R1 Z-0.1 F3000"),
            "M30".into(),
        ];
        tc.send(Cmd::StartFile {
            lines,
            start: 0,
            preamble: vec![],
            tool: 0,
            z_shift: 0.0,
            serial: 5,
            tools: Default::default(),
        })
        .unwrap();
        let mut serial = None;
        let end = wait(&re, 30, |e| match e {
            Event::Serial(n) => {
                serial = Some(*n);
                None
            }
            Event::FileEnd { ok, .. } => Some(*ok),
            _ => None,
        });
        assert_eq!(end, Some(true));
        assert_eq!(serial, Some(6));
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// RESET in the middle of a G47 P1: the number is not used, a restart engraves it again.
    #[test]
    fn g47_reset_rend_le_numero() {
        let (tc, re) = spawn(Target::Sim, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(()));
        tc.send(Cmd::Line("$X".into())).unwrap();
        let lines = vec![
            "G21G90G0X0Y0Z5".to_string(),
            crate::gcode::clean_line("G47 P1 (########) X0 Y0 J5 R1 Z-0.1 F60"),
            "M30".into(),
        ];
        tc.send(Cmd::StartFile {
            lines,
            start: 0,
            preamble: vec![],
            tool: 0,
            z_shift: 0.0,
            serial: 5,
            tools: Default::default(),
        })
        .unwrap();
        let mid = wait(&re, 20, |e| match e {
            Event::Serial(n) => panic!("number used before the end: {n}"),
            Event::Progress { at, .. } if at.source == 1 && at.sub >= 3 => Some(()),
            _ => None,
        });
        assert!(mid.is_some(), "engraving never started");
        tc.send(Cmd::SoftReset).unwrap();
        let used = wait(&re, 2, |e| match e {
            Event::Serial(n) => Some(*n),
            _ => None,
        });
        assert_eq!(used, None, "RESET mid-engraving: number given back");
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// RAPIDS 5 % switched on while a program is running: the following rapids slow down.
    #[test]
    fn rapides_5_pourcent_en_cours() {
        let (tc, re) = spawn(Target::Sim, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(()));
        tc.send(Cmd::Line("$X".into())).unwrap();
        let mut lines = vec!["G21G91".to_string()];
        for _ in 0..80 {
            lines.push("G0X5".into());
            lines.push("G0X-5".into());
        }
        lines.push("G90".into());
        tc.send(Cmd::StartFile {
            lines,
            start: 0,
            preamble: vec![],
            tool: 0,
            z_shift: 0.0,
            serial: 0,
            tools: Default::default(),
        })
        .unwrap();
        wait(&re, 5, |e| {
            matches!(e, Event::Status(st) if st.state == "Run").then_some(())
        });
        tc.send(Cmd::SlowRapid(Some(300.0))).unwrap();
        let f = wait(&re, 20, |e| match e {
            Event::Status(st) if st.state == "Run" && (st.feed - 300.0).abs() < 1e-6 => {
                Some(st.feed)
            }
            _ => None,
        });
        eprintln!("slow feed seen: {f:?}");
        assert!(f.is_some(), "the rapids never slowed down");
        tc.send(Cmd::Disconnect).unwrap();
    }

    #[test]
    fn rapides_5_pourcent() {
        let (mut m, mut inch, mut f) = (0, false, 0.0);
        let mut go = |l: &str, slow: Option<f64>| {
            slow_rapid_line(l.to_string(), slow, &mut m, &mut inch, &mut f)
        };
        // feed move: unchanged, the program feed is remembered
        assert_eq!(go("G1X10F500", Some(200.0)), vec!["G1X10F500"]);
        // explicit G0 → G1 at the slow feed, then back to G0 with F500
        assert_eq!(go("G0X0Y0", Some(200.0)), vec!["G1X0Y0F200", "G0F500"]);
        // modal G0 (no G word) is a rapid too
        assert_eq!(go("Z5", Some(200.0)), vec!["G1Z5F200", "G0F500"]);
        // inches: feed converted
        assert_eq!(go("G20G0X1", Some(254.0)), vec!["G1G20X1F10", "G0F500"]);
        // off: unchanged; G28 / G53 lines with no slow rapid stay as is
        assert_eq!(go("G0X2", None), vec!["G0X2"]);
        assert_eq!(go("G28X0", Some(200.0)), vec!["G28X0"]);
        // G0 without axis words (mode change only): unchanged
        assert_eq!(go("G0", Some(200.0)), vec!["G0"]);
    }

    #[test]
    fn noms_des_cartes() {
        assert!(board_label(0x1d50, 0x6015, None).is_some_and(|l| l.starts_with("Smoothieboard (")));
        assert_eq!(
            board_label(0x2341, 0x0042, Some("Arduino Mega 2560")).as_deref(),
            Some("Arduino Mega – GRBL")
        );
        assert_eq!(
            board_label(0x1a86, 0x7523, None).as_deref(),
            Some("CH340 – GRBL ?")
        );
        assert_eq!(
            board_label(0x1234, 0x0001, Some("grblHAL")).as_deref(),
            Some("grblHAL")
        );
        assert_eq!(
            board_label(0x1234, 0x0001, Some("My board")).as_deref(),
            Some("My board")
        );
        assert_eq!(board_label(0x1234, 0x0001, None), None);
    }

    /// Handwheel against the simulator: fast rotation then stop → the position
    /// stops moving quickly, never more than what was turned, never 2+ $J waiting.
    #[test]
    fn manivelle_sans_retard() {
        let (tc, re) = spawn(Target::Sim, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(())).expect("caps");
        tc.send(Cmd::Line("$X".into())).unwrap();
        let x0 = wait(&re, 5, |e| match e {
            Event::Status(st) if st.state == "Idle" => Some(st.mpos[0]),
            _ => None,
        })
        .expect("Idle");
        // 0.1 mm every 5 ms for 400 ms (1200 mm/min turned), capped at 300 mm/min:
        // stacked jogs would keep moving 1.6 s for the 8 mm turned
        let turned = 80.0 * 0.1;
        for _ in 0..80 {
            tc.send(Cmd::Wheel {
                axis: 'X',
                dist: 0.1,
                max_feed: 300.0,
                precise: false,
                idle_ms: 100,
            })
            .unwrap();
            std::thread::sleep(Duration::from_millis(5));
            while re.try_recv().is_ok() {}
        }
        let stop = Instant::now();
        let mut last_move = Duration::ZERO;
        let mut x_prev = f64::NAN;
        let mut x_end = x0;
        while stop.elapsed() < Duration::from_millis(800) {
            if let Ok(Event::Status(st)) = re.recv_timeout(Duration::from_millis(20)) {
                if (st.mpos[0] - x_prev).abs() > 1e-6 {
                    last_move = stop.elapsed();
                }
                x_prev = st.mpos[0];
                x_end = st.mpos[0];
            }
        }
        eprintln!(
            "moved {:.3} of {turned:.3} mm, last move {} ms after the stop",
            x_end - x0,
            last_move.as_millis()
        );
        assert!(x_end - x0 > 0.5, "the wheel did not move the machine");
        assert!(x_end - x0 < turned / 2.0, "the turned clicks were stacked");
        // 100 ms of timeout + one status period (150 ms, simulated deceleration is immediate)
        assert!(
            last_move <= Duration::from_millis(280),
            "still moving {} ms after the stop",
            last_move.as_millis()
        );
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// #31 DRY RUN: absolute Z (and R of the cycles) raised by the offset.
    fn shift(lines: &[&str], dz: f64) -> Vec<String> {
        let mut st = ZShift::default();
        lines
            .iter()
            .map(|l| z_shift_line(l.to_string(), dz, &mut st))
            .collect()
    }

    #[test]
    fn z_shift_absolu() {
        assert_eq!(shift(&["G1 Z-1 F100"], 10.0), vec!["G1 Z9 F100"]);
        assert_eq!(shift(&["G0 X1 Y2"], 10.0), vec!["G0 X1 Y2"]);
        assert_eq!(
            shift(&["G81 X5 Y5 Z-3 R1 F100"], 10.0),
            vec!["G81 X5 Y5 Z7 R11 F100"]
        );
        assert_eq!(shift(&["G1 Z-1 F100"], 0.0), vec!["G1 Z-1 F100"]);
        // R of an arc is a radius: never shifted; R of a modal cycle is
        assert_eq!(
            shift(&["G2 X10 Y0 Z-1 R5 F200"], 10.0),
            vec!["G2 X10 Y0 Z9 R5 F200"]
        );
        assert_eq!(
            shift(&["G81 X0 Y0 Z-3 R1 F100", "X5 R2"], 10.0),
            vec!["G81 X0 Y0 Z7 R11 F100", "X5 R12"]
        );
    }

    #[test]
    fn z_shift_relatif() {
        assert_eq!(
            shift(&["G91", "G0 Z-1", "G90", "G0 Z-1"], 10.0),
            vec!["G91", "G0 Z-1", "G90", "G0 Z9"]
        );
        assert_eq!(shift(&["G91 G0 Z-1"], 10.0), vec!["G91 G0 Z-1"]);
    }

    #[test]
    fn z_shift_pouces() {
        assert_eq!(shift(&["G20", "G1 Z0"], 12.7), vec!["G20", "G1 Z0.5"]);
        assert_eq!(
            shift(&["G20 G1 Z0", "G21 G1 Z0"], 12.7),
            vec!["G20 G1 Z0.5", "G21 G1 Z12.7"]
        );
    }

    #[test]
    fn z_shift_g53() {
        assert_eq!(shift(&["G53 G0 Z-1"], 10.0), vec!["G53 G0 Z-1"]);
        assert_eq!(shift(&["G53G0Z-1"], 10.0), vec!["G53G0Z-1"]);
        // the Z of G43.1 is a tool length offset, not a position: shifting it would leave
        // a wrong offset in the board after the dry run
        assert_eq!(shift(&["G43.1 Z-2"], 10.0), vec!["G43.1 Z-2"]);
    }

    /// #31 DRY RUN against the simulator: Z0 of the program = 10 mm above the work zero.
    #[test]
    fn dry_run_simulateur() {
        let (tc, re) = spawn(Target::Sim, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(())).expect("caps");
        tc.send(Cmd::Line("$X".into())).unwrap();
        wait(&re, 5, |e| {
            matches!(e, Event::Status(st) if st.state == "Idle").then_some(())
        })
        .expect("Idle");
        let lines = ["G21 G90", "G0 Z5", "G1 Z0 F600", "M30"]
            .map(String::from)
            .to_vec();
        tc.send(Cmd::StartFile {
            lines,
            start: 0,
            preamble: vec![],
            tool: 0,
            z_shift: 10.0,
            serial: 0,
            tools: Default::default(),
        })
        .unwrap();
        let (mut up, mut low, mut end_z) = (false, f64::MAX, f64::NAN);
        let done = wait(&re, 15, |e| match e {
            Event::Status(st) => {
                if st.wpos[2] > 9.99 {
                    up = true;
                }
                if up {
                    low = low.min(st.wpos[2]);
                }
                end_z = st.wpos[2];
                None
            }
            Event::FileEnd { ok, .. } => Some(*ok),
            _ => None,
        });
        assert_eq!(done, Some(true), "program finished");
        wait(&re, 3, |e| match e {
            Event::Status(st) if st.state == "Idle" => {
                end_z = st.wpos[2];
                Some(())
            }
            _ => None,
        });
        assert!(up, "the tool went up to the shifted Z");
        assert!(
            (end_z - 10.0).abs() < 1e-3,
            "Z0 of the program = work Z 10: {end_z}"
        );
        assert!(low > 9.99, "never below the shifted zero: {low}");
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// #21: handwheel on grbl-Mega-5X, turned, reversed, stopped many times:
    /// after each pause a new turn still moves the machine (never frozen).
    #[test]
    fn manivelle_ne_fige_pas_mega5x() {
        manivelle_stress(Target::SimKind(crate::sim::SimKind::Mega5x));
    }

    /// Same handwheel test on the other boards: the deferred jog cancel changes nothing for them.
    #[test]
    fn manivelle_ne_fige_pas_grbl() {
        manivelle_stress(Target::Sim);
    }

    #[test]
    fn manivelle_ne_fige_pas_grblhal() {
        manivelle_stress(Target::SimHal);
    }

    #[test]
    fn manivelle_ne_fige_pas_esp32() {
        manivelle_stress(Target::SimKind(crate::sim::SimKind::Esp32));
    }

    #[test]
    fn manivelle_ne_fige_pas_fluidnc() {
        manivelle_stress(Target::SimKind(crate::sim::SimKind::Fluid));
    }

    #[test]
    fn manivelle_ne_fige_pas_hal_5_axes() {
        manivelle_stress(Target::SimKind(crate::sim::SimKind::HalAxes(5)));
    }

    fn manivelle_stress(target: Target) {
        let (tc, re) = spawn(target, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(())).expect("caps");
        tc.send(Cmd::Line("$X".into())).unwrap();
        wait(&re, 5, |e| {
            matches!(e, Event::Status(st) if st.state == "Idle").then_some(())
        })
        .expect("Idle");
        let mut x = f64::NAN;
        for round in 0..30 {
            let sign = if round % 2 == 0 { 1.0 } else { -1.0 };
            let n = 5 + (round * 7) % 40;
            for k in 0..n {
                // a reversal in the middle of some turns
                let s = if round % 3 == 0 && k == n / 2 {
                    -sign
                } else {
                    sign
                };
                tc.send(Cmd::Wheel {
                    axis: 'X',
                    dist: s * 0.1,
                    max_feed: 2000.0,
                    precise: false,
                    idle_ms: 100,
                })
                .unwrap();
                std::thread::sleep(Duration::from_millis(3 + (round as u64 % 4) * 4));
            }
            if round % 4 == 1 {
                tc.send(Cmd::WheelStop { hard: false }).unwrap();
            }
            // pause of the operator, then a check: one more turn must move the machine
            let pause = 40 + (round as u64 * 37) % 300;
            std::thread::sleep(Duration::from_millis(pause));
            while let Ok(e) = re.try_recv() {
                if let Event::Status(st) = e {
                    x = st.mpos[0];
                }
            }
            let before = x;
            for _ in 0..10 {
                tc.send(Cmd::Wheel {
                    axis: 'X',
                    dist: 0.2,
                    max_feed: 2000.0,
                    precise: false,
                    idle_ms: 100,
                })
                .unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            let moved = wait(&re, 2, |e| match e {
                Event::Status(st) if (st.mpos[0] - before).abs() > 0.05 || before.is_nan() => {
                    Some(st.mpos[0])
                }
                _ => None,
            });
            assert!(
                moved.is_some(),
                "round {round}: the handwheel is frozen at X {before}"
            );
            x = moved.unwrap();
            std::thread::sleep(Duration::from_millis(300));
        }
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// SET G28 HERE against the simulator: G28.1 then $# → the G28 line is the machine
    /// position; SET G30 still works the same way.
    #[test]
    fn set_g28_g30_ici() {
        let (tc, re) = spawn(Target::Sim, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(())).expect("caps");
        tc.send(Cmd::Line("$X".into())).unwrap();
        tc.send(Cmd::Line("G53 G0 X-20 Y-35 Z-4".into())).unwrap();
        let m = wait(&re, 10, |e| match e {
            Event::Status(st)
                if st.state == "Idle"
                    && (st.mpos[0] + 20.0).abs() < 1e-6
                    && (st.mpos[1] + 35.0).abs() < 1e-6 =>
            {
                Some(st.mpos)
            }
            _ => None,
        })
        .expect("machine at X-20 Y-35");
        for n in [28, 30] {
            tc.send(Cmd::Line(format!("G{n}.1"))).unwrap();
            tc.send(Cmd::Hidden("$#".into())).unwrap();
            let key = format!("G{n}");
            // (the previous $# also printed this line, with the old value)
            let same = |v: &[f64; 3]| (0..3).all(|i| (v[i] - m[i]).abs() < 1e-3);
            let v = wait(&re, 5, |e| match e {
                Event::Msg(protocol::Msg::Offset(k, v, _)) if *k == key && same(v) => Some(*v),
                _ => None,
            });
            assert!(v.is_some(), "{key} never became the machine position {m:?}");
        }
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// A whole program on each member of the family (buffers 128, 255, 1024 bytes):
    /// detected, streamed to the end without error.
    #[test]
    fn programme_sur_chaque_variante() {
        use crate::sim::SimKind;
        let prog: Vec<String> = std::iter::once("G21G90".to_string())
            .chain((0..60).map(|i| format!("G1X{}Y{}F6000", -100 - (i % 10), -80 - (i % 7))))
            .collect();
        for (t, rx) in [
            (Target::Sim, 128),
            (Target::SimKind(SimKind::Mega5x), 255),
            (Target::SimHal, 1024),
            (Target::SimKind(SimKind::Esp32), 128),
            (Target::SimKind(SimKind::Fluid), 128),
        ] {
            let (tc, re) = spawn(t, egui::Context::default());
            let caps = wait(&re, 10, |e| {
                if let Event::Caps(c) = e {
                    Some(c.clone())
                } else {
                    None
                }
            })
            .expect("caps");
            assert_eq!(caps.rx_buffer, rx, "{}", caps.summary());
            tc.send(Cmd::Line("$X".into())).unwrap();
            tc.send(Cmd::StartFile {
                lines: prog.clone(),
                start: 0,
                preamble: vec![],
                tool: 0,
                z_shift: 0.0,
                serial: 0,
                tools: Default::default(),
            })
            .unwrap();
            let mut errors = 0;
            let end = wait(&re, 30, |e| match e {
                Event::GrblError { .. } => {
                    errors += 1;
                    None
                }
                Event::FileEnd { ok, .. } => Some(*ok),
                _ => None,
            });
            assert_eq!(end, Some(true), "{}", caps.summary());
            assert_eq!(errors, 0, "{}", caps.summary());
            tc.send(Cmd::Disconnect).unwrap();
        }
    }

    /// FluidNC: the YAML is read on connection (kinematics as $100...), a value
    /// changed with $/path=value is in the next $CD.
    #[test]
    fn fluidnc_reglages_yaml() {
        let (tc, re) = spawn(
            Target::SimKind(crate::sim::SimKind::Fluid),
            egui::Context::default(),
        );
        let caps = wait(&re, 10, |e| {
            if let Event::Caps(c) = e {
                Some(c.clone())
            } else {
                None
            }
        })
        .expect("caps");
        assert_eq!(caps.settings, crate::core::SettingsStyle::Yaml);
        let y = wait(&re, 5, |e| {
            if let Event::Yaml(t) = e {
                Some(t.clone())
            } else {
                None
            }
        })
        .expect("$CD on connection");
        let e = crate::core::yaml::parse(&y).expect("valid YAML");
        assert!(crate::core::yaml::as_grbl_settings(&e).contains(&(100, 800.0)));
        tc.send(Cmd::Line("$/axes/x/steps_per_mm=81.5".into()))
            .unwrap();
        tc.send(Cmd::YamlRead).unwrap();
        let y = wait(&re, 5, |e| {
            if let Event::Yaml(t) = e {
                Some(t.clone())
            } else {
                None
            }
        })
        .expect("$CD again");
        assert!(y.contains("steps_per_mm: 81.5"), "{y}");
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// Waits for an event that `f` accepts (and returns its value), at most `secs` seconds.
    fn wait<T>(
        re: &Receiver<Event>,
        secs: u64,
        mut f: impl FnMut(&Event) -> Option<T>,
    ) -> Option<T> {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if let Ok(e) = re.recv_timeout(Duration::from_millis(50)) {
                if let Some(v) = f(&e) {
                    return Some(v);
                }
            }
        }
        None
    }

    /// Plasma: a torch still on after the stop order gets a RESET; a normal one, and a
    /// mill, never do.
    #[test]
    fn torche_qui_ne_s_eteint_pas() {
        for (target, torch, reset) in [
            (Target::SimTorchStuck, true, true),
            (Target::Sim, true, false),
            (Target::SimTorchStuck, false, false),
        ] {
            let (tc, re) = spawn(target, egui::Context::default());
            let on = |e: &Event| matches!(e, Event::Status(s) if s.acc.contains('S')).then_some(());
            wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(())).expect("connected");
            tc.send(Cmd::SetOpts {
                sb: false,
                opt: false,
                bd: false,
                m6_native: false,
                torch,
                turning: false,
            })
            .unwrap();
            for l in ["$X", "M3S1000", "G1X50F100"] {
                tc.send(Cmd::Line(l.into())).unwrap();
            }
            wait(&re, 5, on).expect("torch on");
            tc.send(Cmd::Realtime(protocol::rt::FEED_HOLD)).unwrap();
            let (mut cut, mut err) = (false, false);
            wait(&re, 4, |e| -> Option<()> {
                cut |= matches!(e, Event::TorchCut);
                err |= matches!(e, Event::Error(m) if m.contains("RESET"));
                None
            });
            assert_eq!((cut, err), (torch, reset));
        }
    }

    /// Smoothieware isn't supported: recognized, a clear message, connection closed,
    /// and nothing but the identification query was sent.
    #[test]
    fn smoothie_refusee() {
        let (_tc, re) = spawn(Target::SimSmoothie, egui::Context::default());
        let mut msg = None;
        let mut caps = false;
        let closed = wait(&re, 10, |e| match e {
            Event::Error(m) => {
                msg = Some(m.clone());
                None
            }
            Event::Caps(_) => {
                caps = true;
                None
            }
            Event::Disconnected => Some(()),
            _ => None,
        });
        assert!(closed.is_some(), "connection not closed");
        assert!(!caps, "a Smoothieware board must not be used");
        assert!(msg.is_some_and(|m| m.contains("Smoothieware")));
    }

    fn stream(lines: &[&str], start: usize, features: &'static [Feature]) -> Stream {
        let lines = lines.iter().map(|s| s.to_string()).collect();
        Stream::new(
            lines,
            start,
            vec![],
            0,
            Translator::with_features(Capabilities::default(), features),
            None,
        )
    }

    /// Everything `prepare` produces, without pauses (as if every pause were resumed).
    fn drain(s: &mut Stream, sb: bool) -> Vec<(Kind, String)> {
        let mut out = vec![];
        for _ in 0..100 {
            s.prepare(sb, false, false).unwrap();
            if s.pending.is_empty() {
                break;
            }
            out.extend(s.pending.drain(..));
            s.waiting = None;
            if s.ending {
                break;
            }
        }
        out
    }

    fn files(v: &[(Kind, String)]) -> Vec<(usize, usize, usize)> {
        v.iter()
            .filter_map(|(k, _)| match k {
                Kind::File(p) => Some((p.source, p.sub, p.of)),
                _ => None,
            })
            .collect()
    }

    /// Vérifs 2026-12-04: nothing after M30 / M2 is sent (GRBL would run it).
    #[test]
    fn rien_apres_m30() {
        let mut s = stream(&["G0X0", "G1X1F100M30", "G0X50", "c"], 0, TEST_FEATURES);
        let v = drain(&mut s, false);
        let sent: Vec<&str> = v
            .iter()
            .filter(|(k, _)| matches!(k, Kind::File(_)))
            .map(|(_, l)| l.as_str())
            .collect();
        assert_eq!(sent, vec!["G0X0", "G1X1F100M30"]);
        assert!(v.iter().any(|(k, _)| *k == Kind::EndSync));
    }

    #[test]
    fn index_pendant_une_expansion() {
        let mut s = stream(&["G0X0", "M300", "G1X5"], 0, TEST_FEATURES);
        let v = drain(&mut s, false);
        assert_eq!(
            files(&v),
            vec![(0, 0, 1), (1, 0, 3), (1, 1, 3), (1, 2, 3), (2, 0, 1)]
        );
        let sent: Vec<&str> = v
            .iter()
            .filter(|(k, _)| matches!(k, Kind::File(_)))
            .map(|(_, l)| l.as_str())
            .collect();
        assert_eq!(sent, vec!["G0X0", "G0Z5", "G1X1F100", "G1X2", "G1X5"]);
        assert!(v.iter().any(|(k, _)| *k == Kind::EndSync));
        let modes: Vec<Mode> = v
            .iter()
            .filter_map(|(k, _)| {
                if let Kind::File(p) = k {
                    Some(p.mode)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(modes[1], Mode::Emulated);
        assert_eq!(modes[0], Mode::Native);
    }

    #[test]
    fn single_block_dans_une_expansion() {
        let mut s = stream(&["M300", "G0X1"], 0, TEST_FEATURES);
        // each CYCLE START: a single line sent, then a sync and a pause
        let mut steps = vec![];
        for _ in 0..4 {
            s.prepare(true, false, false).unwrap();
            let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
            assert_eq!(v.len(), 2, "{v:?}");
            assert!(matches!(v[1].0, Kind::StreamSync));
            assert!(matches!(s.waiting, Some(Pause::SingleBlock)));
            steps.push(files(&v)[0]);
            s.waiting = None; // CYCLE START
        }
        assert_eq!(steps, vec![(0, 0, 3), (0, 1, 3), (0, 2, 3), (1, 0, 1)]);
    }

    #[test]
    fn reprise_au_debut_de_la_ligne_source() {
        // the restart gives a source line: the expansion restarts at its 1st sub-line
        let mut s = stream(&["G0X0", "M300", "G1X5"], 1, TEST_FEATURES);
        let v = drain(&mut s, false);
        assert_eq!(files(&v)[0], (1, 0, 3));
        assert_eq!(files(&v).len(), 4);
    }

    #[test]
    fn filet_ligne_impossible() {
        let mut s = stream(&["G0X0", "G76X-10Z-20P1.5K0.9", "G0X1"], 0, FEATURES);
        s.prepare(false, false, false).unwrap();
        let first: Vec<(Kind, String)> = s.pending.drain(..).collect();
        assert_eq!(files(&first), vec![(0, 0, 1)]);
        // the G76 line is rejected before it is put in the send queue
        let e = s.prepare(false, false, false).unwrap_err();
        assert_eq!(e.line, 1);
        assert!(s.pending.is_empty());
    }

    #[test]
    fn single_block_g83_emule() {
        // GRBL 1.1: G83 emulated; one CYCLE START = one generated line
        let mut s = stream(
            &["G21G90G17", "G0X0Y0Z10", "G83X10Y0Z-5R2Q3F100"],
            2,
            FEATURES,
        );
        let mut sent = vec![];
        for _ in 0..50 {
            s.prepare(true, false, false).unwrap();
            let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
            if v.iter().any(|(k, _)| *k == Kind::EndSync) {
                break;
            }
            assert_eq!(v.len(), 2, "une ligne puis la pause : {v:?}");
            assert!(matches!(s.waiting, Some(Pause::SingleBlock)));
            if let (Kind::File(p), l) = &v[0] {
                assert_eq!((p.source, p.mode), (2, Mode::Emulated));
                sent.push((p.sub, l.clone()));
            }
            s.waiting = None; // CYCLE START
        }
        assert_eq!(sent.len(), 10);
        assert_eq!(sent[0], (0, "G0X10Y0".to_string()));
        assert_eq!(
            sent.iter().map(|x| x.0).collect::<Vec<_>>(),
            (0..10).collect::<Vec<_>>()
        );
    }

    #[test]
    fn m6_apres_l_expansion() {
        let mut s = stream(&["T2M6", "G0X1"], 0, FEATURES);
        s.prepare(false, false, false).unwrap();
        let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
        assert_eq!(v[0].1, "T2");
        assert!(matches!(v[1].0, Kind::StreamSync));
        assert!(matches!(
            s.waiting,
            Some(Pause::ToolChange { tool: 2, line: 0 })
        ));
    }

    /// Operator pause in the middle of an emulated G83: the whole cycle is sent
    /// first, then the sync and the pause before the next source line.
    #[test]
    fn pause_fin_de_bloc_g83() {
        let mut s = stream(
            &[
                "G21G90G17",
                "G0X0Y0Z10",
                "G83X10Y0Z-5R2Q3F100",
                "G80",
                "G0X20",
            ],
            2,
            FEATURES,
        );
        // first generated line of the G83 sent, then PAUSE asked
        s.prepare(false, false, false).unwrap();
        let first: Vec<(Kind, String)> = s.pending.drain(..).collect();
        assert!(matches!(first[0].0, Kind::File(p) if p.source == 2));
        s.pause_req = true;
        let mut g83 = 1;
        loop {
            s.prepare(false, false, false).unwrap();
            let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
            if v.iter().any(|(k, _)| *k == Kind::StreamSync) {
                assert_eq!(v.len(), 1, "the sync alone: {v:?}");
                break;
            }
            assert!(
                v.iter()
                    .all(|(k, _)| matches!(k, Kind::File(p) if p.source == 2)),
                "only the G83 before the pause: {v:?}"
            );
            g83 += v.len();
            assert!(g83 < 100);
        }
        assert_eq!(g83, 10, "the whole G83 is finished before the pause");
        assert!(matches!(s.waiting, Some(Pause::Operator { next: 3 })));
        // CYCLE START (after the return): the program goes on with G80
        s.waiting = None;
        s.prepare(false, false, false).unwrap();
        assert!(
            matches!(s.pending.front(), Some((Kind::File(p), _)) if p.source >= 3),
            "{:?}",
            s.pending
        );
    }

    /// Native arc: the pause comes after the line, the arc is never cut.
    #[test]
    fn pause_fin_de_bloc_arc() {
        let mut s = stream(
            &["G21G90", "G0X0Y0", "G2X10Y0I5J0F300", "G1X20"],
            2,
            FEATURES,
        );
        s.prepare(false, false, false).unwrap();
        let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].1, "G2X10Y0I5J0F300");
        s.pause_req = true;
        s.prepare(false, false, false).unwrap();
        assert!(matches!(s.pending.front(), Some((Kind::StreamSync, _))));
        assert!(matches!(s.waiting, Some(Pause::Operator { next: 3 })));
    }

    const G47: &str = "G47P0(II)X0Y0J21R5Z-0.5F300";

    /// SINGLE BLOCK in a G47: one stop per stroke, not per line (#26).
    #[test]
    fn g47_bloc_par_bloc() {
        let mut s = stream(&[G47, "G0X1"], 0, FEATURES);
        let mut stops = vec![];
        for _ in 0..20 {
            s.prepare(true, false, false).unwrap();
            let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
            if v.is_empty() || s.ending {
                break;
            }
            if matches!(s.waiting, Some(Pause::SingleBlock)) {
                stops.push(files(&v).last().copied());
            }
            s.waiting = None;
        }
        assert_eq!(
            stops,
            vec![Some((0, 4, 9)), Some((0, 8, 9)), Some((1, 0, 1))]
        );
    }

    /// Restart after a G47 P1: the replayed one does not count, the serial number set
    /// after `Stream::new` is engraved, then the next one is reported.
    #[test]
    fn g47_rejeu_ne_compte_pas() {
        let l = "G47P1(##)X0Y0J21R5Z-0.5F300";
        let mut s = stream(&[l, l], 1, FEATURES);
        s.set_serial(7);
        let v = drain(&mut s, false);
        let sent: Vec<String> = v
            .iter()
            .filter(|(k, _)| matches!(k, Kind::File(_)))
            .map(|(_, l)| l.clone())
            .collect();
        assert_eq!(
            sent,
            crate::engrave::develop(
                l,
                &crate::engrave::Ctx {
                    serial: 7,
                    z: Some(5.0),
                    ..Default::default()
                }
            )
            .unwrap()
            .lines
        );
        let marks: Vec<Option<u32>> = v
            .iter()
            .filter_map(|(k, _)| {
                if let Kind::File(p) = k {
                    p.serial
                } else {
                    None
                }
                .map(Some)
            })
            .collect();
        assert_eq!(marks, vec![Some(8)], "next number on the last line only");
    }

    /// Operator pause during a G47: only after its last line.
    #[test]
    fn g47_pause_fin_de_bloc() {
        let mut s = stream(&[G47, "G0X1"], 0, FEATURES);
        s.prepare(false, false, false).unwrap();
        s.pending.clear();
        s.pause_req = true;
        let mut n = 1;
        loop {
            s.prepare(false, false, false).unwrap();
            let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
            if v.iter().any(|(k, _)| *k == Kind::StreamSync) {
                break;
            }
            n += v.len();
            assert!(n < 50);
        }
        assert_eq!(n, 9, "the whole G47 before the pause");
        assert!(matches!(s.waiting, Some(Pause::Operator { next: 1 })));
    }

    /// RAPIDS 5 %: the Z of G43.1 (tool length, sent by RESTART) is not a rapid to slow down.
    #[test]
    fn rapides_5_pourcent_longueur_outil() {
        let mut s = stream(&["G0X1"], 0, FEATURES);
        s.preamble = ["G21", "G43.1Z12.5"].map(String::from).into();
        s.slow_rapid = Some(150.0);
        let v: Vec<String> = drain(&mut s, false).into_iter().map(|(_, l)| l).collect();
        assert!(v.contains(&"G43.1Z12.5".into()), "{v:?}");
        assert!(v.contains(&"G1X1F150".into()), "{v:?}");
    }

    /// DRY RUN: the strokes are raised (Z absolute, G90 at the start of the development).
    #[test]
    fn g47_dry_run() {
        let mut s = stream(&["G91", G47], 0, FEATURES);
        s.z_shift = 10.0;
        let v = drain(&mut s, false);
        assert!(v.iter().any(|(_, l)| l == "G1Z9.5F300"), "{v:?}");
        assert!(v.iter().any(|(_, l)| l == "G90G0Z15"), "{v:?}");
    }

    /// DRY RUN resumed after FEED HOLD + JOG in an inch program: the G20 is in the
    /// preamble; the Z after it are raised by 10 mm, not 10 inches.
    #[test]
    fn dry_run_unites_du_preambule() {
        let mut s = stream(&["G1Z0.6F10", "G91", "G1Z0.1"], 0, FEATURES);
        s.preamble = ["G21", "G90", "G0Z5", "G20"].map(String::from).into();
        s.z_shift = 10.0;
        let v: Vec<String> = drain(&mut s, false).into_iter().map(|(_, l)| l).collect();
        assert!(v.contains(&"G0Z5".into()), "preamble not raised: {v:?}");
        let z = v
            .iter()
            .find_map(|l| {
                l.strip_prefix("G1Z")?
                    .strip_suffix("F10")?
                    .parse::<f64>()
                    .ok()
            })
            .expect("first cut");
        assert!((z - (0.6 + 10.0 / 25.4)).abs() < 1e-3, "{v:?}");
        // G91 at the end of the preamble: relative Z left alone
        let mut s = stream(&["G1Z-1F10"], 0, FEATURES);
        s.preamble = ["G21", "G91"].map(String::from).into();
        s.z_shift = 10.0;
        assert!(drain(&mut s, false).iter().any(|(_, l)| l == "G1Z-1F10"));
    }

    /// Plasma: SINGLE BLOCK and pause wait for the torch to be off (the arc would burn on
    /// the spot); a mill stops at each line.
    #[test]
    fn plasma_pas_d_arret_torche_allumee() {
        let prog = ["G0X1", "S1000M3", "G4P0.5", "G1X9F100", "M5", "G0X0"];
        for (torch, stops) in [(true, vec![0, 4, 5]), (false, vec![0, 1, 2, 3, 4, 5])] {
            let mut s = stream(&prog, 0, FEATURES);
            s.torch = torch;
            let mut seen = vec![];
            while !s.ending {
                s.prepare(true, false, false).unwrap();
                let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
                if matches!(s.waiting.take(), Some(Pause::SingleBlock)) {
                    seen.push(files(&v).last().unwrap().0);
                }
            }
            assert_eq!(seen, stops, "torch {torch}");
        }
        let mut s = stream(&prog, 1, FEATURES);
        s.torch = true;
        s.prepare(false, false, false).unwrap();
        s.pending.clear();
        s.pause_req = true; // asked while the torch is on: taken after the M5
        let mut sent = vec![];
        while s.waiting.is_none() {
            s.prepare(false, false, false).unwrap();
            sent.extend(s.pending.drain(..).map(|(_, l)| l));
        }
        assert_eq!(sent[..3], ["G4P0.5", "G1X9F100", "M5"]);
        assert!(matches!(s.waiting, Some(Pause::Operator { next: 5 })));
    }

    /// DRY RUN of a plasma: no M3 / M4 sent, the rest is; a mill keeps its spindle.
    #[test]
    fn dry_run_plasma_sans_torche() {
        for torch in [true, false] {
            let mut s = stream(
                &["G0X1Z5", "S1000M3", "M4", "G4P0.5", "G1Z1.5F100", "M5"],
                0,
                FEATURES,
            );
            s.preamble = ["G21", "S1000M3"].map(String::from).into();
            (s.torch, s.z_shift) = (torch, 10.0);
            let v: Vec<String> = drain(&mut s, false).into_iter().map(|(_, l)| l).collect();
            assert_eq!(
                v.iter().any(|l| torch_word(l) == Some(true)),
                !torch,
                "{v:?}"
            );
            assert!(
                v.contains(&"G1Z11.5F100".into()) && v.contains(&"M5".into()),
                "{v:?}"
            );
        }
    }

    /// M6: native (controller tool change, sent as is) or emulated (pause and
    /// VANADIUM tool change), depending on the Capabilities and the setting.
    #[test]
    fn m6_natif_ou_emule() {
        let mut e = stream(&["T2M6", "G0X1"], 0, FEATURES);
        e.prepare(false, false, false).unwrap();
        assert!(
            matches!(e.waiting, Some(Pause::ToolChange { tool: 2, .. })),
            "emulated: pause for the tool change"
        );
        let mut n = stream(&["T2M6", "G0X1"], 0, FEATURES);
        n.native_m6 = true;
        let v = drain(&mut n, false);
        assert!(
            v.iter().any(|(_, l)| l.contains("M6")),
            "native: M6 sent to the controller {v:?}"
        );
        assert!(
            !v.iter().any(|(k, _)| *k == Kind::StreamSync),
            "native: no pause {v:?}"
        );
    }
}
