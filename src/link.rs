//! Communication thread: serial port or simulator.
//! Manages the controller receive buffer ("character counting", size read
//! from the Capabilities: 128 on GRBL 1.1), detection with `$I`, program
//! streaming with SINGLE BLOCK, OPTION STOP (M01), BLOCK DELETE (/)
//! and the stop at M6 for tool changes.

#[cfg(not(target_arch = "wasm32"))]
use crate::core::transport::SerialT;
use crate::core::transport::TcpT;
pub use crate::core::transport::Transport;
use crate::core::translate::{Pos, Problem, Translator};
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
/// Simulator that answers like Smoothieware (CNC build).
pub const SIM_SMOOTHIE_PORT: &str = "SIMULATION Smoothie";
/// Simulators of the other members of the GRBL family (port name, kind).
pub const SIM_FAMILY: [(&str, crate::sim::SimKind); 6] = [
    ("SIMULATION grbl-Mega-5X", crate::sim::SimKind::Mega5x),
    ("SIMULATION Grbl_ESP32", crate::sim::SimKind::Esp32),
    ("SIMULATION FluidNC", crate::sim::SimKind::Fluid),
    ("SIMULATION grblHAL 4 axes", crate::sim::SimKind::HalAxes(4)),
    ("SIMULATION grblHAL 5 axes", crate::sim::SimKind::HalAxes(5)),
    ("SIMULATION grblHAL 6 axes", crate::sim::SimKind::HalAxes(6)),
];
/// Port list entry: grblHAL board over the network (address in SETTING / next to it).
pub const TCP_PORT: &str = "NETWORK (TCP)";
const POLL: Duration = Duration::from_millis(150);
/// Silence after opening the port, while the board restarts: the bootloader
/// of an Arduino Mega hangs if anything is sent to it ("?" included).
/// We wait for the "Grbl ..." greeting; with no greeting after this delay (board that
/// doesn't restart when the port opens), we start anyway.
const BOOT_WAIT: Duration = Duration::from_millis(6000);
/// Smoothieboard on USB (or a board that doesn't restart): no bootloader to wait for.
const QUICK_WAIT: Duration = Duration::from_millis(400);
/// Smoothieware jog: small moves sent while the jog lasts (seconds of motion each),
/// so that releasing the button stops within a few millimeters.
const JOG_CHUNK_S: f64 = 0.12;

/// Smoothieware settings read with `config-get` (config.txt on the SD card).
pub const SMOOTHIE_KEYS: &[&str] = &[
    "alpha_steps_per_mm",
    "beta_steps_per_mm",
    "gamma_steps_per_mm",
    "alpha_max_rate",
    "beta_max_rate",
    "gamma_max_rate",
    "x_axis_max_speed",
    "y_axis_max_speed",
    "z_axis_max_speed",
    "acceleration",
    "z_acceleration",
    "junction_deviation",
    "default_feed_rate",
    "default_seek_rate",
    "alpha_min",
    "alpha_max",
    "beta_min",
    "beta_max",
    "gamma_min",
    "gamma_max",
    "alpha_homing_direction",
    "beta_homing_direction",
    "gamma_homing_direction",
    "homing_order",
    "spindle.enable",
    "spindle.type",
    "spindle.max_rpm",
    "zprobe.enable",
    "zprobe.fast_feedrate",
    "zprobe.slow_feedrate",
    "laser_module_enable",
];

/// Name of a CNC board from its USB identifier (None: not a known board / USB-serial chip).
/// The "?" marks a guess: the chip is common on these boards but proves nothing.
pub fn board_label(vid: u16, pid: u16, product: Option<&str>) -> Option<String> {
    let prod = product.unwrap_or("").trim();
    let low = prod.to_lowercase();
    Some(match (vid, pid) {
        (0x1d50, 0x6015) => "Smoothieboard".into(),
        _ if low.contains("smoothie") => "Smoothieboard".into(),
        _ if low.contains("grblhal") => "grblHAL".into(),
        (0x2341 | 0x2a03, 0x0042 | 0x0010 | 0x0242) => "Arduino Mega – GRBL".into(),
        (0x2341 | 0x2a03, 0x0043 | 0x0001 | 0x0243) => "Arduino Uno – GRBL".into(),
        (0x2341 | 0x2a03, _) => format!("Arduino {}", if prod.is_empty() { "" } else { prod }).trim().to_string(),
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

/// Serial ports that look like a CNC board, with a readable name: "Smoothieboard · ttyACM0".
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
            let short = p.port_name.rsplit('/').next().unwrap_or(&p.port_name).to_string();
            match &p.port_type {
                serialport::SerialPortType::UsbPort(u) => {
                    let name = board_label(u.vid, u.pid, u.product.as_deref()).unwrap_or_else(|| format!("USB {:04x}:{:04x}", u.vid, u.pid));
                    Some((p.port_name.clone(), format!("{name} · {short}")))
                }
                // no USB details (udev missing): keep the usual USB serial names
                _ if short.starts_with("ttyACM") || short.starts_with("ttyUSB") => Some((p.port_name.clone(), short)),
                _ => None,
            }
        })
        .collect();
    v.sort();
    v
}

/// Smoothieboard USB identifier (1d50:6015), also used by Re-ARM / MKS SBase with Smoothieware.
#[cfg(target_arch = "wasm32")]
pub fn is_smoothie_usb(_port: &str) -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub fn is_smoothie_usb(port: &str) -> bool {
    serialport::available_ports().map_or(false, |ps| {
        ps.iter().any(|p| {
            p.port_name == port
                && matches!(&p.port_type, serialport::SerialPortType::UsbPort(u)
                    if (u.vid == 0x1d50 && u.pid == 0x6015) || u.product.as_deref().map_or(false, |n| n.to_lowercase().contains("smoothie")))
        })
    })
}
pub enum Target {
    Serial(String, u32),
    Sim,
    SimHal,
    SimSmoothie,
    /// grbl-Mega-5X, Grbl_ESP32 or FluidNC simulator.
    SimKind(crate::sim::SimKind),
    /// grblHAL Ethernet / WiFi: "192.168.5.1:23".
    Tcp(String),
}

pub enum Cmd {
    Line(String),
    /// Line sent without echo in the console ($G, $#, $$).
    Hidden(String),
    Realtime(u8),
    /// Handwheel turned by `dist` mm (see `core::wheel`): no stacking, stop when it stops.
    Wheel { axis: char, dist: f64, max_feed: f64, precise: bool, idle_ms: u64 },
    /// Handwheel released (`hard` = false) or page / axis / focus changed (`hard` = true).
    WheelStop { hard: bool },
    /// Synchronization: `Event::Synced(id)` when all moves are finished.
    Sync(u64),
    StartFile { lines: Vec<String>, start: usize, preamble: Vec<String>, tool: u32 },
    ResumeFile,
    /// Pause at the end of the current block: no more lines sent, the controller
    /// buffer empties, then `Event::Paused(Pause::Operator)`. An arc or an emulated
    /// cycle (G81-G89) is finished first.
    PauseFile,
    AbortFile,
    /// SINGLE BLOCK, OPTION STOP, BLOCK DELETE; M6 left to the controller if it can.
    SetOpts { sb: bool, opt: bool, bd: bool, m6_native: bool },
    /// RAPIDS 5 %: G0 moves sent as G1 at this feed (mm/min); None = normal rapids.
    SlowRapid(Option<f64>),
    /// Smoothieware: `config-get sd <key>`.
    ConfGet(String),
    /// Smoothieware: `config-set sd <key> <value>` (written to config.txt, effect after a board reset).
    ConfSet(String, String),
    /// Smoothieware: `cat <path>` (read-only copy of a file on the SD card).
    Cat(String),
    /// FluidNC: `$CD`, the running config as YAML (`Event::Yaml`).
    YamlRead,
    SoftReset,
    Disconnect,
}

#[derive(Clone, Debug)]
pub enum Pause {
    SingleBlock,
    ToolChange { tool: u32, line: usize },
    /// Operator pause at the end of a block (`Cmd::PauseFile`): everything sent is
    /// finished, `next` is the first source line not sent yet.
    Operator { next: usize },
}

pub enum Event {
    Connected(String),
    /// Reply to `$I`: what the controller can do.
    Caps(Capabilities),
    Rx(String),
    Tx(String),
    Status(Status),
    Msg(Msg),
    Setting(u32, f64),
    /// Smoothieware setting: key, value (None: not in config.txt).
    Config(String, Option<String>),
    /// Smoothieware file read with `cat`.
    ConfigFile(String),
    /// FluidNC running config (`$CD`), as printed by the board.
    Yaml(String),
    Synced(u64),
    /// `at`: position (source line, sub-line) of the last finished line.
    Progress { sent: usize, acked: usize, at: Pos },
    /// Impossible line met while machining: feed hold sent, nothing of it was sent.
    Fault { line: usize, msg: String },
    Paused(Pause),
    FileEnd { ok: bool, msg: String },
    Alarm(u32),
    GrblError { code: u32, line: Option<usize>, cmd: String },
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
    /// Reply to `version` being read (Smoothieware).
    CapsVersion,
    /// `config-get` / `config-set` (Smoothieware).
    Conf,
    /// `cat` of a file (Smoothieware).
    Cat,
    /// `$CD` (FluidNC): lines collected until "ok".
    ConfDump,
    /// Smoothieware jog move.
    JogChunk,
    /// `$J` of the handwheel.
    Wheel,
    File(Pos),
    Preamble,
    Sync(u64),
    StreamSync,
    EndSync,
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
}

/// RAPIDS 5 %: a rapid move (modal G0 with axis words) becomes `G1 … F<slow>`, followed by
/// `G0 F<program feed>` so that GRBL is back in G0 with the program feed afterwards.
/// Other lines are returned unchanged. Tracks the modal state of every line sent.
fn slow_rapid_line(l: String, slow: Option<f64>, motion: &mut i32, inch: &mut bool, f: &mut f64) -> Vec<String> {
    let toks = gcode::tokens(&l);
    let (mut axis, mut non_modal) = (false, false);
    for (c, v, _, _) in &toks {
        match c {
            'G' => match (v * 10.0).round() as i32 {
                m @ (0 | 10 | 20 | 30 | 382 | 383 | 384 | 385 | 730 | 800 | 810..=890) => *motion = m,
                200 => *inch = true,
                210 => *inch = false,
                // axis words of these codes are not a motion of the modal mode
                100 | 280 | 281 | 300 | 301 | 920 | 921 | 922 | 923 => non_modal = true,
                _ => {}
            },
            'F' => *f = *v,
            'X' | 'Y' | 'Z' | 'A' | 'B' | 'C' => axis = true,
            _ => {}
        }
    }
    let Some(slow) = slow.filter(|_| *motion == 0 && axis && !non_modal) else { return vec![l] };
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

fn trim_num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl Stream {
    /// `start` is always a source line: a restart begins at the start of the line,
    /// never in the middle of an expansion. The modal state (active drilling cycle, R, Q,
    /// Z, G98/G99, F) is rebuilt by replaying the previous lines; `pos` is the
    /// machine position (last status report), tracked through the preamble.
    fn new(lines: Vec<String>, start: usize, preamble: Vec<String>, tool: u32, mut tr: Translator, pos: Option<[f64; 3]>) -> Self {
        tr.replay(&lines[..start.min(lines.len())]);
        if let Some(p) = pos {
            tr.set_pos(p);
        }
        tr.replay(&preamble);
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
        }
    }

    /// Fills `pending` with the next line(s) to send.
    /// Error: the next source line is impossible (nothing of it is sent).
    fn prepare(&mut self, sb: bool, opt: bool, bd: bool) -> Result<(), Problem> {
        if !self.pending.is_empty() || self.paused || self.waiting.is_some() {
            return Ok(());
        }
        // operator pause: once the current source line is completely sent
        // (whole emulated cycle, whole preamble), never in the middle of it
        if self.pause_req && self.preamble.is_empty() && self.tr.is_idle() && self.m6_after.is_none() {
            self.pause_req = false;
            self.pending.push_back((Kind::StreamSync, SYNC.to_string()));
            self.waiting = Some(Pause::Operator { next: self.next });
            return Ok(());
        }
        if let Some(p) = self.preamble.pop_front() {
            for x in slow_rapid_line(p, self.slow_rapid, &mut self.sent_motion, &mut self.sent_inch, &mut self.sent_f) {
                self.pending.push_back((Kind::Preamble, x));
            }
            return Ok(());
        }
        while self.pending.is_empty() {
            // a) lines of the current expansion
            if let Some((pos, l)) = self.tr.next_line() {
                for x in slow_rapid_line(l, self.slow_rapid, &mut self.sent_motion, &mut self.sent_inch, &mut self.sent_f) {
                    self.pending.push_back((Kind::File(pos), x));
                }
                if self.tr.is_idle() && self.m6_after.is_some() {
                    self.pending.push_back((Kind::StreamSync, SYNC.to_string()));
                    self.waiting = self.m6_after.take();
                    self.pause_req = false; // the tool change already stops the program
                } else if sb {
                    // SINGLE BLOCK: one line sent (native or emulated) per CYCLE START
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
            if let Some(t) = gcode::t_word(&l) {
                self.last_t = t;
            }
            if m6 {
                self.m6_after = Some(Pause::ToolChange { tool: self.last_t, line: idx });
            }
            self.tr.push(e);
        }
        if self.pending.is_empty() && self.next >= self.lines.len() && self.tr.is_idle() && self.waiting.is_none() && !self.ending {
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

/// Smoothieware jog in progress (`$J=` is translated into small G1 moves).
struct JogEmu {
    axis: char,
    dir: f64,
    remaining: f64,
    feed: f64,
    started: bool,
    last: Option<Instant>,
}

/// Lines that end a Smoothieware jog: absolute mode, units and feed back as they were.
fn jog_end(j: &JogEmu, inch: bool, f: Option<f64>) -> Option<String> {
    j.started.then(|| {
        let mut l = String::from("G90");
        if inch {
            l += " G20";
        }
        if let Some(f) = f.filter(|f| *f > 0.0) {
            l += &format!(" F{f}");
        }
        l
    })
}

/// `$J=G91G21X-1.0000F500` → (axis, signed distance mm, feed).
fn parse_jog(l: &str) -> Option<(char, f64, f64)> {
    let w = gcode::words(l.strip_prefix("$J=")?);
    let f = w.iter().find(|(c, _)| *c == 'F').map(|(_, v)| *v)?;
    let (c, d) = w.into_iter().find(|(c, _)| matches!(c, 'X' | 'Y' | 'Z' | 'A' | 'B' | 'C'))?;
    Some((c, d, f))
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

    // Smoothieboard (USB identifier): answers `version`, no bootloader to wait for
    let smoothie_hint = match &target {
        Target::Serial(n, _) => is_smoothie_usb(n),
        Target::SimSmoothie => true,
        _ => false,
    };
    // network: no board restart when opening, no need to wait long
    let boot_wait = if matches!(target, Target::Tcp(_)) {
        Duration::from_millis(500)
    } else if smoothie_hint {
        QUICK_WAIT
    } else {
        BOOT_WAIT
    };
    let opened: Result<(Box<dyn Transport>, String), String> = match target {
        Target::Sim => Ok((Box::new(Sim::new()) as Box<dyn Transport>, SIM_PORT.to_string())),
        Target::SimHal => Ok((Box::new(Sim::new_hal()) as Box<dyn Transport>, SIM_HAL_PORT.to_string())),
        Target::SimSmoothie => Ok((Box::new(Sim::new_smoothie()) as Box<dyn Transport>, SIM_SMOOTHIE_PORT.to_string())),
        Target::SimKind(k) => {
            let name = SIM_FAMILY.iter().find(|(_, x)| *x == k).map_or(SIM_PORT, |(n, _)| n);
            Ok((Box::new(Sim::new_kind(k)) as Box<dyn Transport>, name.to_string()))
        }
        #[cfg(target_arch = "wasm32")]
        Target::Serial(n, _) => Err(format!("{n} : pas de port série dans la version web")),
        #[cfg(not(target_arch = "wasm32"))]
        Target::Serial(n, b) => serialport::new(&n, b)
            .timeout(Duration::from_millis(10))
            .open()
            .map(|p| (Box::new(SerialT(p)) as Box<dyn Transport>, format!("{n} @ {b}")))
            .map_err(|e| format!("Impossible d'ouvrir {n} : {e}")),
        Target::Tcp(a) => TcpT::open(&a).map(|t| (Box::new(t) as Box<dyn Transport>, format!("tcp://{a}"))).map_err(|e| format!("Impossible de joindre {a} : {e}")),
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
    let mut caps_rx = Capabilities::default();
    let mut in_flight: RxWindow<Kind> = RxWindow::new(caps.rx_buffer);
    let mut stream: Option<Stream> = None;
    let (mut sb, mut opt, mut bd) = (false, false, false);
    let mut rxb: Vec<u8> = Vec::new();
    let mut buf = [0u8; 1024];
    let mut parser = StatusParser::new();
    let t0 = Instant::now();
    let mut greeted = false;
    let mut last_poll = Instant::now();
    let mut last_gc = Instant::now();
    // `$I` got no version (Smoothieware over the network...): `version` is tried once
    let mut tried_version = smoothie_hint;
    // last line sent or received (status reports excluded): end of replies without "ok"
    let mut quiet = Instant::now();
    let mut cat_buf: Vec<String> = Vec::new();
    let mut dump_buf: Vec<String> = Vec::new();
    let mut jog: Option<JogEmu> = None;
    let mut wheel = crate::core::wheel::Wheel::new();
    // Jog cancel of the handwheel waiting for the "ok" of the lines sent (#21):
    // grbl-Mega-5X empties its serial buffer on 0x85, a line not read yet would be
    // lost with its "ok" and the handwheel would wait for it forever.
    let mut cancel_wait: Option<Instant> = None;
    let mut m6_native = false;
    // modal state seen in $G (Smoothieware jog puts it back)
    let mut modal_inch = false;
    let mut modal_f: Option<f64> = None;
    let mut feed_ov: u32 = 100;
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

    let queries = |m: &mut VecDeque<(Kind, String)>, smoothie: bool| {
        if smoothie {
            m.push_back((Kind::CapsVersion, "version".to_string()));
        } else {
            m.push_back((Kind::Caps, "$I".to_string()));
        }
    };

    // End of the capability reply: settings, offsets and modal state follow.
    macro_rules! finish_caps {
        () => {{
            let mut c = std::mem::take(&mut caps_rx);
            c.finish();
            if c.firmware == Firmware::Grbl && c.version.is_empty() && !tried_version {
                tried_version = true;
                manual.push_front((Kind::CapsVersion, "version".to_string()));
            } else {
                caps = c;
                parser.map = caps.axis_map();
                in_flight.set_size(caps.rx_buffer);
                in_flight.set_max_lines(caps.ping_pong.then_some(1));
                emit(Event::Caps(caps.clone()));
                if caps.dollar_settings {
                    manual.push_back((Kind::Hidden, "$$".to_string()));
                }
                if caps.settings == crate::core::SettingsStyle::Yaml {
                    manual.push_back((Kind::ConfDump, "$CD".to_string()));
                    manual.push_back((Kind::Hidden, "$Config/Filename".to_string()));
                }
                if caps.settings == crate::core::SettingsStyle::SmoothieConfig {
                    for k in SMOOTHIE_KEYS {
                        manual.push_back((Kind::Conf, format!("config-get sd {k}")));
                    }
                }
                for q in ["$#", "$G"] {
                    manual.push_back((Kind::Hidden, q.to_string()));
                }
            }
        }};
    }

    // Smoothieware: no $J=, the jog is sent as small G1 moves
    macro_rules! manual_jog {
        ($l:expr) => {{
            let l: String = $l;
            if let Some(old) = jog.take() {
                if let Some(e) = jog_end(&old, modal_inch, modal_f) {
                    manual.push_back((Kind::Hidden, e));
                }
            }
            if let Some((axis, d, feed)) = parse_jog(&l) {
                jog = Some(JogEmu { axis, dir: d.signum(), remaining: d.abs(), feed, started: false, last: None });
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
                Ok(Cmd::Line(l)) if !caps.dollar_jog && l.starts_with("$J=") => manual_jog!(l),
                Ok(Cmd::Line(l)) => {
                    // RAPIDS 5 % also for the moves sent directly (GO TO, console):
                    // only an explicit G0 is converted (the modal motion of the board isn't known here)
                    if l.contains(['G', 'g']) && gcode::tokens(&gcode::clean_line(&l)).iter().any(|(c, v, _, _)| *c == 'G' && *v == 20.0) {
                        man_inch = true;
                    }
                    if gcode::tokens(&gcode::clean_line(&l)).iter().any(|(c, v, _, _)| *c == 'G' && *v == 21.0) {
                        man_inch = false;
                    }
                    let explicit_g0 = gcode::tokens(&gcode::clean_line(&l)).iter().any(|(c, v, _, _)| *c == 'G' && *v == 0.0);
                    if slow_rapid.is_some() && explicit_g0 {
                        let (mut m, mut inch, mut f) = (0, man_inch, modal_f.unwrap_or(0.0));
                        for (i, x) in slow_rapid_line(gcode::clean_line(&l), slow_rapid, &mut m, &mut inch, &mut f).into_iter().enumerate() {
                            manual.push_back((if i == 0 { Kind::Manual } else { Kind::Hidden }, x));
                        }
                    } else {
                        manual.push_back((Kind::Manual, l));
                    }
                }
                Ok(Cmd::Wheel { axis, dist, max_feed, precise, idle_ms }) => {
                    wheel.set_idle_ms(idle_ms);
                    if caps.dollar_jog {
                        for o in wheel.click(Instant::now(), axis, dist, max_feed, precise) {
                            wheel_out!(o);
                        }
                    } else {
                        // Smoothieware: the jog emulation replaces the previous move (no queue)
                        manual_jog!(format!("$J=G91G21{axis}{dist:.4}F{max_feed:.0}"));
                    }
                }
                Ok(Cmd::WheelStop { hard }) => {
                    if caps.dollar_jog {
                        for o in wheel.stop(Instant::now(), hard) {
                            wheel_out!(o);
                        }
                    } else if let Some(j) = jog.take() {
                        if let Some(e) = jog_end(&j, modal_inch, modal_f) {
                            manual.push_back((Kind::Hidden, e));
                        }
                    }
                }
                Ok(Cmd::ConfGet(k)) => manual.push_back((Kind::Conf, format!("config-get sd {k}"))),
                Ok(Cmd::ConfSet(k, v)) => {
                    manual.push_back((Kind::Conf, format!("config-set sd {k} {v}")));
                    manual.push_back((Kind::Conf, format!("config-get sd {k}")));
                }
                Ok(Cmd::Cat(p)) => manual.push_back((Kind::Cat, format!("cat {p}"))),
                Ok(Cmd::YamlRead) => manual.push_back((Kind::ConfDump, "$CD".to_string())),
                Ok(Cmd::Hidden(l)) => manual.push_back((Kind::Hidden, l)),
                Ok(Cmd::Sync(id)) => manual.push_back((Kind::Sync(id), SYNC.to_string())),
                Ok(Cmd::Realtime(b)) => {
                    if !greeted {
                        // while the board is starting: nothing is sent
                    } else if caps.realtime_ov || b < 0x80 {
                        out!(&[b]);
                    } else {
                        // Smoothieware: feed override with M220, jog cancel stops the small moves
                        use protocol::rt;
                        let new_ov = match b {
                            rt::FEED_100 => Some(100),
                            rt::FEED_PLUS_10 => Some((feed_ov + 10).min(200)),
                            rt::FEED_MINUS_10 => Some(feed_ov.saturating_sub(10).max(10)),
                            _ => None,
                        };
                        if let Some(v) = new_ov {
                            feed_ov = v;
                            manual.push_back((Kind::Manual, format!("M220 S{v}")));
                        } else if b == rt::JOG_CANCEL {
                            if let Some(j) = jog.take() {
                                if let Some(e) = jog_end(&j, modal_inch, modal_f) {
                                    manual.push_back((Kind::Hidden, e));
                                }
                            }
                        } else {
                            emit(Event::Rx(t!("[Non disponible sur {} : corrections broche / rapides]", "[Not available on {}: spindle / rapid overrides]", caps.summary())));
                        }
                    }
                }
                Ok(Cmd::SetOpts { sb: a, opt: b, bd: c, m6_native: m }) => {
                    sb = a;
                    opt = b;
                    bd = c;
                    m6_native = m;
                }
                Ok(Cmd::StartFile { lines, start, preamble, tool }) => {
                    let mut s = Stream::new(lines, start, preamble, tool, Translator::new(caps.clone()), last_wpos);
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
                        emit(Event::FileEnd { ok: false, msg: "Programme annulé.".into() });
                    }
                }
                Ok(Cmd::SoftReset) => {
                    out!(&[protocol::rt::SOFT_RESET]);
                    jog = None;
                    wheel.reset();
                    cancel_wait = None;
                    manual.clear();
                    in_flight.clear();
                    if stream.take().is_some() {
                        emit(Event::FileEnd { ok: false, msg: "Programme arrêté (RESET).".into() });
                    }
                }
                Ok(Cmd::Disconnect) | Err(TryRecvError::Disconnected) => {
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
            if let Err(p) = s.prepare(sb, opt, bd) {
                // Safety net: impossible line while machining → stop BEFORE sending it
                out!(&[protocol::rt::FEED_HOLD]);
                emit(Event::Fault { line: p.line, msg: p.reason.clone() });
                stream = None;
                emit(Event::FileEnd { ok: false, msg: format!("Programme arrêté avant la ligne {} : {}", p.line + 1, p.reason) });
            }
        }

        // Smoothieware jog: next small move once the previous one is accepted and nearly done
        if let Some(j) = jog.as_mut() {
            let due = j.last.map_or(true, |t| t.elapsed().as_secs_f64() >= JOG_CHUNK_S * 0.8);
            if greeted && due && manual.is_empty() && in_flight.is_empty() {
                let step = (j.feed / 60.0 * JOG_CHUNK_S).max(0.05).min(j.remaining);
                let pre = if j.started { "" } else { "G21 G91 " };
                manual.push_back((Kind::JogChunk, format!("{pre}G1 {}{:.4} F{:.0}", j.axis, j.dir * step, j.feed)));
                j.started = true;
                j.remaining -= step;
                j.last = Some(Instant::now());
                if j.remaining <= 1e-6 {
                    if let Some(e) = jog_end(j, modal_inch, modal_f) {
                        manual.push_back((Kind::Hidden, e));
                    }
                    jog = None;
                }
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
            let from_manual = !manual.is_empty();
            let front = if from_manual {
                manual.front().cloned()
            } else {
                stream.as_ref().and_then(|s| s.pending.front().cloned())
            };
            let Some((kind, line)) = front else { break };
            let n = line.len() + 1;
            if in_flight.too_long(n) {
                emit(Event::Error(format!("Ligne trop longue ignorée : {line}")));
                if from_manual {
                    manual.pop_front();
                } else if let Some(s) = stream.as_mut() {
                    s.pending.pop_front();
                }
                continue;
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
            quiet = Instant::now();
            if kind == Kind::Manual {
                emit(Event::Tx(line));
            }
        }

        // 4) Read the replies
        match port.recv(&mut buf) {
            Ok(n) => rxb.extend_from_slice(&buf[..n]),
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
            // Smoothieware network shell: replies may follow a "> " prompt
            let line = line.strip_prefix("> ").map(str::to_string).unwrap_or(line);
            if line.is_empty() {
                continue;
            }
            let front_hidden = matches!(in_flight.front(), Some(Kind::Hidden | Kind::Caps | Kind::Conf | Kind::JogChunk | Kind::Wheel | Kind::ConfDump));
            let is_ok = line == "ok" || line.starts_with("ok ");
            // Smoothieware answers "!!" instead of "ok" while halted (alarm)
            let is_err = line.starts_with("error:") || line == "!!";
            if !line.starts_with('<') {
                quiet = Instant::now();
            }

            if line.starts_with('<') {
                if let Some(st) = parser.parse(&line) {
                    last_wpos = Some(st.wpos);
                    wheel.state(&st.state);
                    if !caps.realtime_ov {
                        // M220 override (Smoothieware): the board reports it in the status
                        feed_ov = st.ov[0];
                    }
                    emit(Event::Status(st));
                }
            } else if matches!(in_flight.front(), Some(Kind::Cat)) && !is_ok && !is_err {
                cat_buf.push(line);
            } else if matches!(in_flight.front(), Some(Kind::ConfDump)) && !is_ok && !is_err && !line.starts_with('[') {
                dump_buf.push(untrimmed);
            } else if is_ok || is_err {
                // "error:Alarm lock" (Smoothieware) has no number: the text is shown as is
                let code = if line == "!!" {
                    Some(9)
                } else {
                    line.strip_prefix("error:").map(|c| c.trim().parse::<u32>().unwrap_or(0))
                };
                if code == Some(0) {
                    emit(Event::Rx(line.clone()));
                }
                match in_flight.pop() {
                    Some(Kind::Caps) | Some(Kind::CapsVersion) => {
                        // end of $I / version (or "error" from a board that doesn't know it: safe defaults)
                        finish_caps!();
                    }
                    Some(Kind::Conf) => {}
                    Some(Kind::Cat) => emit(Event::ConfigFile(std::mem::take(&mut cat_buf).join("\n"))),
                    Some(Kind::ConfDump) => {
                        let text = std::mem::take(&mut dump_buf).join("\n");
                        match code {
                            None => emit(Event::Yaml(text)),
                            Some(c) => emit(Event::GrblError { code: c, line: None, cmd: "$CD".into() }),
                        }
                    }
                    Some(Kind::Wheel) => {
                        for o in wheel.acked(code.is_some()) {
                            wheel_out!(o);
                        }
                        if let Some(c) = code {
                            emit(Event::GrblError { code: c, line: None, cmd: String::new() });
                        }
                    }
                    Some(Kind::JogChunk) => {
                        if code.is_some() {
                            jog = None; // alarm, limit...: the jog stops
                        }
                    }
                    Some(Kind::File(p)) => {
                        let i = p.source;
                        let mut cmd = String::new();
                        if let Some(s) = stream.as_ref() {
                            cmd = s.lines.get(i).cloned().unwrap_or_default();
                            emit(Event::Progress { sent: s.sent, acked: i, at: p });
                        }
                        if let Some(c) = code {
                            emit(Event::GrblError { code: c, line: Some(i), cmd });
                            if stream.take().is_some() {
                                emit(Event::FileEnd { ok: false, msg: format!("Programme arrêté : error:{c} à la ligne {}", i + 1) });
                            }
                        }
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
                            emit(Event::FileEnd { ok: true, msg: "Fin du programme.".into() });
                        }
                    }
                    Some(Kind::Hidden) => {}
                    Some(Kind::Manual) => match code {
                        Some(c) => emit(Event::GrblError { code: c, line: None, cmd: String::new() }),
                        None => emit(Event::Rx(line.clone())),
                    },
                    Some(Kind::Preamble) | None => {
                        if let Some(c) = code {
                            emit(Event::GrblError { code: c, line: None, cmd: String::new() });
                            if stream.take().is_some() {
                                emit(Event::FileEnd { ok: false, msg: format!("Reprise arrêtée : error:{c} dans le préambule") });
                            }
                        }
                    }
                }
            } else if matches!(in_flight.front(), Some(Kind::CapsVersion)) {
                caps_rx.feed(&line);
                emit(Event::Rx(line));
            } else if let Some((k, v)) = protocol::parse_smoothie_config(&line) {
                emit(Event::Config(k, v));
                if !matches!(in_flight.front(), Some(Kind::Conf)) {
                    emit(Event::Rx(line));
                }
            } else if line.starts_with('[') {
                if matches!(in_flight.front(), Some(Kind::Caps)) {
                    caps_rx.feed(&line);
                }
                if let Some(m) = protocol::parse_bracket_axes(&line, &parser.map) {
                    if let protocol::Msg::Gc(w) = &m {
                        modal_inch = w.iter().any(|x| x == "G20");
                        man_inch = modal_inch;
                        modal_f = w.iter().find_map(|x| x.strip_prefix('F').and_then(|f| f.parse().ok()));
                    }
                    emit(Event::Msg(m));
                }
                if !front_hidden {
                    emit(Event::Rx(line));
                }
            } else if line.starts_with('$') && line.contains('=') {
                if let Some((k, v)) = line[1..].split_once('=') {
                    if let (Ok(k), Ok(v)) = (k.parse::<u32>(), v.trim().parse::<f64>()) {
                        emit(Event::Setting(k, v));
                    }
                }
                if !front_hidden {
                    emit(Event::Rx(line));
                }
            } else if line.starts_with("ALARM:") {
                let n = line[6..].trim().parse().unwrap_or(0);
                emit(Event::Alarm(n));
                emit(Event::Rx(line.clone()));
                if stream.take().is_some() {
                    emit(Event::FileEnd { ok: false, msg: format!("Programme arrêté : {line}") });
                }
            } else if line.starts_with("Grbl") || line == "Smoothie" {
                // Startup or reset: the GRBL buffer is empty.
                let smoothie = line == "Smoothie" || caps.firmware == Firmware::Smoothie;
                in_flight.clear();
                manual.clear();
                jog = None;
                // the handwheel's lines are gone with the buffer: it doesn't wait for them
                wheel.reset();
                cancel_wait = None;
                caps_rx = Capabilities::default();
                tried_version = smoothie;
                greeted = true;
                if stream.take().is_some() {
                    emit(Event::FileEnd { ok: false, msg: "Programme arrêté : GRBL a redémarré.".into() });
                }
                emit(Event::Reset);
                emit(Event::Rx(line));
                queries(&mut manual, smoothie);
            } else {
                emit(Event::Rx(line));
            }
        }

        // 5) Periodic queries
        if greeted && last_poll.elapsed() >= POLL {
            out!(b"?");
            last_poll = Instant::now();
        }
        if !greeted && t0.elapsed() > boot_wait {
            greeted = true; // board that doesn't restart when the port opens
            queries(&mut manual, smoothie_hint);
        }
        // Smoothieware console commands (version, config-get, cat) may not answer "ok":
        // the reply ends after a short silence. `$I` gets 2 s before safe defaults.
        let limit = match in_flight.front() {
            Some(Kind::CapsVersion | Kind::Conf) => Some(Duration::from_millis(400)),
            Some(Kind::Cat) => Some(Duration::from_millis(700)),
            Some(Kind::Caps) => Some(Duration::from_millis(2000)),
            _ => None,
        };
        if limit.map_or(false, |l| quiet.elapsed() > l) {
            match in_flight.pop() {
                Some(Kind::Caps | Kind::CapsVersion) => finish_caps!(),
                Some(Kind::Cat) => emit(Event::ConfigFile(std::mem::take(&mut cat_buf).join("\n"))),
                _ => {}
            }
            quiet = Instant::now();
        }
        let busy = |k: &Kind| matches!(k, Kind::Hidden | Kind::Caps | Kind::CapsVersion | Kind::Conf | Kind::Cat | Kind::JogChunk | Kind::Wheel | Kind::ConfDump);
        let hidden_busy = in_flight.kinds().any(busy) || manual.iter().any(|(k, _)| busy(k)) || jog.is_some() || !wheel.is_quiet();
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

    /// Test emulation: M100 → 3 lines.
    static TEST_FEATURES: &[Feature] = &[Feature {
        code: "M100",
        description: ("test", "test"),
        matches: |w| w.iter().any(|(c, v)| *c == 'M' && *v == 100.0),
        consumes: |c, v| c == 'M' && v == 1000,
        native: |_| false,
        requires: ("", ""),
        emulate: Emu::Lines(|_| vec!["G0Z5".into(), "G1X1F100".into(), "G1X2".into()]),
    }];

    /// RAPIDS 5 %: a program rapid and a direct G0 (GO TO, console) both run at the slow feed,
    /// and the program ends normally.
    #[test]
    fn rapides_5_pourcent_session() {
        let (tc, re) = spawn(Target::Sim, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(()));
        tc.send(Cmd::Line("$X".into())).unwrap();
        tc.send(Cmd::SlowRapid(Some(120.0))).unwrap();
        tc.send(Cmd::StartFile { lines: vec!["G21G91".into(), "G0X2".into(), "G90".into()], start: 0, preamble: vec![], tool: 0 }).unwrap();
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
        tc.send(Cmd::StartFile { lines, start: 0, preamble: vec![], tool: 0 }).unwrap();
        wait(&re, 5, |e| matches!(e, Event::Status(st) if st.state == "Run").then_some(()));
        tc.send(Cmd::SlowRapid(Some(300.0))).unwrap();
        let f = wait(&re, 20, |e| match e {
            Event::Status(st) if st.state == "Run" && (st.feed - 300.0).abs() < 1e-6 => Some(st.feed),
            _ => None,
        });
        eprintln!("slow feed seen: {f:?}");
        assert!(f.is_some(), "the rapids never slowed down");
        tc.send(Cmd::Disconnect).unwrap();
    }

    #[test]
    fn rapides_5_pourcent() {
        let (mut m, mut inch, mut f) = (0, false, 0.0);
        let mut go = |l: &str, slow: Option<f64>| slow_rapid_line(l.to_string(), slow, &mut m, &mut inch, &mut f);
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
        assert_eq!(board_label(0x1d50, 0x6015, None).as_deref(), Some("Smoothieboard"));
        assert_eq!(board_label(0x2341, 0x0042, Some("Arduino Mega 2560")).as_deref(), Some("Arduino Mega – GRBL"));
        assert_eq!(board_label(0x1a86, 0x7523, None).as_deref(), Some("CH340 – GRBL ?"));
        assert_eq!(board_label(0x1234, 0x0001, Some("grblHAL")).as_deref(), Some("grblHAL"));
        assert_eq!(board_label(0x1234, 0x0001, Some("My board")).as_deref(), Some("My board"));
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
            tc.send(Cmd::Wheel { axis: 'X', dist: 0.1, max_feed: 300.0, precise: false, idle_ms: 100 }).unwrap();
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
        eprintln!("moved {:.3} of {turned:.3} mm, last move {} ms after the stop", x_end - x0, last_move.as_millis());
        assert!(x_end - x0 > 0.5, "the wheel did not move the machine");
        assert!(x_end - x0 < turned / 2.0, "the turned clicks were stacked");
        // 100 ms of timeout + one status period (150 ms, simulated deceleration is immediate)
        assert!(last_move <= Duration::from_millis(280), "still moving {} ms after the stop", last_move.as_millis());
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// #21: handwheel on grbl-Mega-5X, turned, reversed, stopped many times:
    /// after each pause a new turn still moves the machine (never frozen).
    #[test]
    fn manivelle_ne_fige_pas_mega5x() {
        manivelle_stress(Target::SimKind(crate::sim::SimKind::Mega5x));
    }

    /// Same handwheel test on the other $J boards: the deferred jog cancel changes nothing for them.
    /// (Smoothieware has no $J: its jog emulation doesn't use this path.)
    #[test]
    fn manivelle_ne_fige_pas_autres_cartes() {
        use crate::sim::SimKind;
        for t in [Target::Sim, Target::SimHal, Target::SimKind(SimKind::Esp32), Target::SimKind(SimKind::Fluid), Target::SimKind(SimKind::HalAxes(5))] {
            manivelle_stress(t);
        }
    }

    fn manivelle_stress(target: Target) {
        let (tc, re) = spawn(target, egui::Context::default());
        wait(&re, 10, |e| matches!(e, Event::Caps(_)).then_some(())).expect("caps");
        tc.send(Cmd::Line("$X".into())).unwrap();
        wait(&re, 5, |e| matches!(e, Event::Status(st) if st.state == "Idle").then_some(())).expect("Idle");
        let mut x = f64::NAN;
        for round in 0..30 {
            let sign = if round % 2 == 0 { 1.0 } else { -1.0 };
            let n = 5 + (round * 7) % 40;
            for k in 0..n {
                // a reversal in the middle of some turns
                let s = if round % 3 == 0 && k == n / 2 { -sign } else { sign };
                tc.send(Cmd::Wheel { axis: 'X', dist: s * 0.1, max_feed: 2000.0, precise: false, idle_ms: 100 }).unwrap();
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
                tc.send(Cmd::Wheel { axis: 'X', dist: 0.2, max_feed: 2000.0, precise: false, idle_ms: 100 }).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            let moved = wait(&re, 2, |e| match e {
                Event::Status(st) if (st.mpos[0] - before).abs() > 0.05 || before.is_nan() => Some(st.mpos[0]),
                _ => None,
            });
            assert!(moved.is_some(), "round {round}: the handwheel is frozen at X {before}");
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
            Event::Status(st) if st.state == "Idle" && (st.mpos[0] + 20.0).abs() < 1e-6 && (st.mpos[1] + 35.0).abs() < 1e-6 => Some(st.mpos),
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
        let prog: Vec<String> = std::iter::once("G21G90".to_string()).chain((0..60).map(|i| format!("G1X{}Y{}F6000", -100 - (i % 10), -80 - (i % 7)))).collect();
        for (t, rx) in [(Target::Sim, 128), (Target::SimKind(SimKind::Mega5x), 255), (Target::SimHal, 1024), (Target::SimKind(SimKind::Esp32), 128), (Target::SimKind(SimKind::Fluid), 128)] {
            let (tc, re) = spawn(t, egui::Context::default());
            let caps = wait(&re, 10, |e| if let Event::Caps(c) = e { Some(c.clone()) } else { None }).expect("caps");
            assert_eq!(caps.rx_buffer, rx, "{}", caps.summary());
            tc.send(Cmd::Line("$X".into())).unwrap();
            tc.send(Cmd::StartFile { lines: prog.clone(), start: 0, preamble: vec![], tool: 0 }).unwrap();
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
        let (tc, re) = spawn(Target::SimKind(crate::sim::SimKind::Fluid), egui::Context::default());
        let caps = wait(&re, 10, |e| if let Event::Caps(c) = e { Some(c.clone()) } else { None }).expect("caps");
        assert_eq!(caps.settings, crate::core::SettingsStyle::Yaml);
        let y = wait(&re, 5, |e| if let Event::Yaml(t) = e { Some(t.clone()) } else { None }).expect("$CD on connection");
        let e = crate::core::yaml::parse(&y).expect("valid YAML");
        assert!(crate::core::yaml::as_grbl_settings(&e).contains(&(100, 800.0)));
        tc.send(Cmd::Line("$/axes/x/steps_per_mm=81.5".into())).unwrap();
        tc.send(Cmd::YamlRead).unwrap();
        let y = wait(&re, 5, |e| if let Event::Yaml(t) = e { Some(t.clone()) } else { None }).expect("$CD again");
        assert!(y.contains("steps_per_mm: 81.5"), "{y}");
        tc.send(Cmd::Disconnect).unwrap();
    }

    /// Waits for an event that `f` accepts (and returns its value), at most `secs` seconds.
    fn wait<T>(re: &Receiver<Event>, secs: u64, mut f: impl FnMut(&Event) -> Option<T>) -> Option<T> {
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

    /// Whole Smoothieware session against the simulator: detection, config-get,
    /// jog as small moves, M220 feed override, cat and config-set.
    #[test]
    fn session_smoothie() {
        let (tc, re) = spawn(Target::SimSmoothie, egui::Context::default());
        let caps = wait(&re, 5, |e| if let Event::Caps(c) = e { Some(c.clone()) } else { None }).expect("caps");
        assert_eq!(caps.firmware, Firmware::Smoothie);
        assert!(caps.ping_pong && !caps.realtime_ov);
        let steps = wait(&re, 5, |e| match e {
            Event::Config(k, v) if k == "alpha_steps_per_mm" => v.clone(),
            _ => None,
        });
        assert_eq!(steps.as_deref(), Some("80"));
        // all the config-get are answered before the jog starts
        wait(&re, 8, |e| matches!(e, Event::Config(k, _) if k == "laser_module_enable").then_some(()));

        // jog 5 mm in X (simulator starts at X-120): small G1 moves, back in G90
        tc.send(Cmd::Line("$J=G91G21X5.0000F3000".into())).unwrap();
        let x = wait(&re, 10, |e| match e {
            Event::Status(st) if st.state == "Idle" && (st.mpos[0] + 115.0).abs() < 1e-3 => Some(st.mpos[0]),
            _ => None,
        });
        assert!(x.is_some(), "jog did not reach X-115");
        tc.send(Cmd::Line("$G".into())).unwrap();
        let gc = wait(&re, 5, |e| if let Event::Msg(protocol::Msg::Gc(w)) = e { Some(w.clone()) } else { None }).unwrap();
        assert!(gc.iter().any(|w| w == "G90"), "{gc:?}");

        // feed override → M220 S90, read back in the status
        tc.send(Cmd::Realtime(protocol::rt::FEED_MINUS_10)).unwrap();
        assert!(wait(&re, 5, |e| matches!(e, Event::Status(st) if st.ov[0] == 90).then_some(())).is_some());

        tc.send(Cmd::Cat("/sd/config.txt".into())).unwrap();
        let f = wait(&re, 5, |e| if let Event::ConfigFile(t) = e { Some(t.clone()) } else { None }).unwrap();
        assert!(f.contains("alpha_steps_per_mm") && f.lines().count() > 5, "{f}");

        tc.send(Cmd::ConfSet("alpha_steps_per_mm".into(), "81.5".into())).unwrap();
        let v = wait(&re, 5, |e| match e {
            Event::Config(k, Some(v)) if k == "alpha_steps_per_mm" && v == "81.5" => Some(()),
            _ => None,
        });
        assert!(v.is_some());
        tc.send(Cmd::Disconnect).unwrap();
    }

    fn stream(lines: &[&str], start: usize, features: &'static [Feature]) -> Stream {
        let lines = lines.iter().map(|s| s.to_string()).collect();
        Stream::new(lines, start, vec![], 0, Translator::with_features(Capabilities::default(), features), None)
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

    #[test]
    fn index_pendant_une_expansion() {
        let mut s = stream(&["G0X0", "M100", "G1X5"], 0, TEST_FEATURES);
        let v = drain(&mut s, false);
        assert_eq!(files(&v), vec![(0, 0, 1), (1, 0, 3), (1, 1, 3), (1, 2, 3), (2, 0, 1)]);
        let sent: Vec<&str> = v.iter().filter(|(k, _)| matches!(k, Kind::File(_))).map(|(_, l)| l.as_str()).collect();
        assert_eq!(sent, vec!["G0X0", "G0Z5", "G1X1F100", "G1X2", "G1X5"]);
        assert!(v.iter().any(|(k, _)| *k == Kind::EndSync));
        let modes: Vec<Mode> = v.iter().filter_map(|(k, _)| if let Kind::File(p) = k { Some(p.mode) } else { None }).collect();
        assert_eq!(modes[1], Mode::Emulated);
        assert_eq!(modes[0], Mode::Native);
    }

    #[test]
    fn single_block_dans_une_expansion() {
        let mut s = stream(&["M100", "G0X1"], 0, TEST_FEATURES);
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
        let mut s = stream(&["G0X0", "M100", "G1X5"], 1, TEST_FEATURES);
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
        let mut s = stream(&["G21G90G17", "G0X0Y0Z10", "G83X10Y0Z-5R2Q3F100"], 2, FEATURES);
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
        assert_eq!(sent.iter().map(|x| x.0).collect::<Vec<_>>(), (0..10).collect::<Vec<_>>());
    }

    #[test]
    fn m6_apres_l_expansion() {
        let mut s = stream(&["T2M6", "G0X1"], 0, FEATURES);
        s.prepare(false, false, false).unwrap();
        let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
        assert_eq!(v[0].1, "T2");
        assert!(matches!(v[1].0, Kind::StreamSync));
        assert!(matches!(s.waiting, Some(Pause::ToolChange { tool: 2, line: 0 })));
    }

    /// Operator pause in the middle of an emulated G83: the whole cycle is sent
    /// first, then the sync and the pause before the next source line.
    #[test]
    fn pause_fin_de_bloc_g83() {
        let mut s = stream(&["G21G90G17", "G0X0Y0Z10", "G83X10Y0Z-5R2Q3F100", "G80", "G0X20"], 2, FEATURES);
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
            assert!(v.iter().all(|(k, _)| matches!(k, Kind::File(p) if p.source == 2)), "only the G83 before the pause: {v:?}");
            g83 += v.len();
            assert!(g83 < 100);
        }
        assert_eq!(g83, 10, "the whole G83 is finished before the pause");
        assert!(matches!(s.waiting, Some(Pause::Operator { next: 3 })));
        // CYCLE START (after the return): the program goes on with G80
        s.waiting = None;
        s.prepare(false, false, false).unwrap();
        assert!(matches!(s.pending.front(), Some((Kind::File(p), _)) if p.source >= 3), "{:?}", s.pending);
    }

    /// Native arc: the pause comes after the line, the arc is never cut.
    #[test]
    fn pause_fin_de_bloc_arc() {
        let mut s = stream(&["G21G90", "G0X0Y0", "G2X10Y0I5J0F300", "G1X20"], 2, FEATURES);
        s.prepare(false, false, false).unwrap();
        let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].1, "G2X10Y0I5J0F300");
        s.pause_req = true;
        s.prepare(false, false, false).unwrap();
        assert!(matches!(s.pending.front(), Some((Kind::StreamSync, _))));
        assert!(matches!(s.waiting, Some(Pause::Operator { next: 3 })));
    }

    /// M6: native (controller tool change, sent as is) or emulated (pause and
    /// VANADIUM tool change), depending on the Capabilities and the setting.
    #[test]
    fn m6_natif_ou_emule() {
        let mut e = stream(&["T2M6", "G0X1"], 0, FEATURES);
        e.prepare(false, false, false).unwrap();
        assert!(matches!(e.waiting, Some(Pause::ToolChange { tool: 2, .. })), "emulated: pause for the tool change");
        let mut n = stream(&["T2M6", "G0X1"], 0, FEATURES);
        n.native_m6 = true;
        let v = drain(&mut n, false);
        assert!(v.iter().any(|(_, l)| l.contains("M6")), "native: M6 sent to the controller {v:?}");
        assert!(!v.iter().any(|(k, _)| *k == Kind::StreamSync), "native: no pause {v:?}");
    }
}
