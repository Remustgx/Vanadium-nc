//! GRBL 1.1 simulator to test the interface without a machine ("SIMULATION" port).
//! "Fake grblHAL" mode ("SIMULATION grblHAL" port): `$I` answers
//! [FIRMWARE:grblHAL], 1024 buffer, native M6.
//! It answers like GRBL: ok/error, status reports, $G, $#, $$, jog,
//! G10, G43.1, G92, G28/G30, G38.2 probing (contact at 60 % of the travel), M0.
//! "Smoothie" identity (tests only): answers `version` like Smoothieware, so that
//! VANADIUM can be checked to refuse it (Smoothieware isn't supported).

use crate::gcode::{arc, words};
use crate::link::Transport;
use std::collections::VecDeque;
use std::io;
#[cfg_attr(target_arch = "wasm32", allow(unused_imports))]
use std::time::Duration;
use web_time::Instant;

const RAPID: f64 = 4000.0;

#[derive(Clone)]
enum Blk {
    Move {
        to: [f64; 6],
        rate: f64,
        jog: bool,
        rapid: bool,
    },
    Probe {
        to: [f64; 6],
        rate: f64,
    },
    /// G33: feed hold and overrides ignored until its end, like grblHAL.
    Thread {
        to: [f64; 6],
        rate: f64,
    },
    Dwell(f64),
    Home(f64),
    /// Tool change macro of FluidNC (RapidChange, #15); the change to T8 always fails.
    Atc(f64),
    Pause,
}

/// Other members of the GRBL family (same motion, their own identity).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimKind {
    /// grbl-Mega-5X (MPCNC: X and Y doubled, 255-byte buffer, 5 positions in the reports).
    Mega5x,
    /// Grbl_ESP32 (1.3a, numbered settings, WiFi, SD).
    Esp32,
    /// FluidNC (YAML config: `$CD`, `$/path=value`, `$CD=file`).
    Fluid,
    /// grblHAL with rotary axes: 4 (XYZA), 5 (XYZAC, trunnion table) or 6 (XYZABC).
    HalAxes(u8),
    /// grblHAL lathe with a spindle encoder: G33, real spindle speed.
    HalLathe,
}

pub struct Sim {
    out: VecDeque<u8>,
    inb: Vec<u8>,
    lines: VecDeque<String>,
    /// When each line of `lines` arrived (serial / USB latency, see `rx_lag`).
    lines_at: VecDeque<Instant>,
    /// A line is only read this long after it arrived (real link: a few ms).
    rx_lag: Duration,
    last: Instant,
    mpos: [f64; 6],
    plan: [f64; 6],
    wcs: [[f64; 6]; 9],
    active: usize,
    g92: [f64; 6],
    tlo: f64,
    /// $13=1: positions, lengths and feed reported in inches.
    rep_inch: bool,
    g28: [f64; 6],
    g30: [f64; 6],
    prb: [f64; 6],
    inch: bool,
    abs: bool,
    motion: i32,
    plane: i32,
    feed: f64,
    s: f64,
    spin: i32,
    flood: bool,
    mist: bool,
    tool: u32,
    q: VecDeque<Blk>,
    hold: bool,
    alarm: bool,
    m0: bool,
    ov: [u32; 3],
    reports: u32,
    blocked: bool,
    check: bool,
    /// Presents itself as grblHAL.
    hal: bool,
    /// Presents itself as Smoothieware (tests: it must be refused).
    smoothie: bool,
    kind: Option<SimKind>,
    /// FluidNC: running config, and the file written by `$CD=file`.
    yaml: Vec<crate::core::yaml::Entry>,
    saved: Option<(String, String)>,
    /// Rotary axes of the grblHAL 4 / 5 / 6 axes simulators ("A", "AC", "ABC").
    rot_axes: String,
    /// Text written by `$I=` (`$Firmware/Build=` on FluidNC and Grbl_ESP32).
    build: String,
    /// Output switched off by 0x9E; tests: a torch that ignores it.
    spin_off: bool,
    torch_stuck: bool,
    /// Tests: lathe whose spindle encoder gives no index.
    pub no_index: bool,
}

/// Small FluidNC config of the simulator (same kinematics as the `$$` of the fake GRBL).
pub const FLUID_YAML: &str = "board: VANADIUM simulation
name: Sim FluidNC

stepping:
  engine: RMT
  idle_ms: 255

axes:
  x:
    steps_per_mm: 800.000
    max_rate_mm_per_min: 4000.000
    acceleration_mm_per_sec2: 200.000
    max_travel_mm: 400.000
    homing:
      cycle: 2
  y:
    steps_per_mm: 800.000
    max_rate_mm_per_min: 4000.000
    acceleration_mm_per_sec2: 200.000
    max_travel_mm: 300.000
    homing:
      cycle: 2
  z:
    steps_per_mm: 800.000
    max_rate_mm_per_min: 1500.000
    acceleration_mm_per_sec2: 100.000
    max_travel_mm: 100.000
    homing:
      cycle: 1

10V:
  speed_map: 0=0% 24000=100%
  m6_macro: $LocalFS/Run=toolchange.nc
";

/// Like GRBL: every axis counts in the length of a move (degrees as mm).
fn dist(a: [f64; 6], b: [f64; 6]) -> f64 {
    (0..6).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn p6(v: [f64; 3]) -> [f64; 6] {
    [v[0], v[1], v[2], 0.0, 0.0, 0.0]
}

fn xyz(v: [f64; 6]) -> [f64; 3] {
    [v[0], v[1], v[2]]
}

fn mname(m: i32) -> &'static str {
    match m {
        0 => "G0",
        10 => "G1",
        20 => "G2",
        30 => "G3",
        382 => "G38.2",
        383 => "G38.3",
        384 => "G38.4",
        385 => "G38.5",
        _ => "G80",
    }
}

impl Sim {
    pub fn new() -> Self {
        let mut s = Self {
            out: VecDeque::new(),
            inb: Vec::new(),
            lines: VecDeque::new(),
            lines_at: VecDeque::new(),
            rx_lag: Duration::ZERO,
            last: Instant::now(),
            mpos: p6([-120.0, -80.0, -20.0]),
            plan: p6([-120.0, -80.0, -20.0]),
            wcs: [
                p6([-200.0, -150.0, -60.0]),
                p6([-100.0, -100.0, -50.0]),
                [0.0; 6],
                [0.0; 6],
                [0.0; 6],
                [0.0; 6],
                [0.0; 6],
                [0.0; 6],
                [0.0; 6],
            ],
            active: 0,
            g92: [0.0; 6],
            tlo: 0.0,
            rep_inch: false,
            g28: [0.0; 6],
            g30: p6([-2.0, -2.0, -2.0]),
            prb: [0.0; 6],
            inch: false,
            abs: true,
            motion: 0,
            plane: 17,
            feed: 0.0,
            s: 0.0,
            spin: 5,
            flood: false,
            mist: false,
            tool: 0,
            q: VecDeque::new(),
            hold: false,
            alarm: true,
            m0: false,
            ov: [100, 100, 100],
            reports: 0,
            blocked: false,
            check: false,
            hal: false,
            smoothie: false,
            kind: None,
            yaml: Vec::new(),
            saved: None,
            rot_axes: String::new(),
            build: String::new(),
            spin_off: false,
            torch_stuck: false,
            no_index: false,
        };
        s.greet();
        s.say("[MSG:'$H'|'$X' to unlock]");
        s
    }

    /// Fake grblHAL: same motion, different identity and capabilities.
    pub fn new_hal() -> Self {
        let mut s = Self::new();
        s.hal = true;
        s.out.clear();
        s.greet();
        s.say("[MSG:'$H'|'$X' to unlock]");
        s
    }

    /// Fake member of the GRBL family (grbl-Mega-5X, Grbl_ESP32, FluidNC).
    pub fn new_kind(k: SimKind) -> Self {
        let mut s = Self::new();
        s.kind = Some(k);
        if k == SimKind::Mega5x {
            // real board over USB: the lines arrive a few ms after being sent
            s.rx_lag = Duration::from_millis(12);
        }
        if let SimKind::HalAxes(n) = k {
            s.hal = true;
            s.rot_axes = match n {
                4 => "A",
                5 => "AC",
                _ => "ABC",
            }
            .into();
        }
        if k == SimKind::HalLathe {
            s.hal = true;
        }
        if k == SimKind::Fluid {
            s.yaml = crate::core::yaml::parse(FLUID_YAML).unwrap_or_default();
        }
        s.out.clear();
        s.greet();
        s.say("[MSG:'$H'|'$X' to unlock]");
        s
    }

    fn lathe(&self) -> bool {
        self.kind == Some(SimKind::HalLathe)
    }

    /// Fake GRBL whose spindle output ignores 0x9E (tests).
    #[cfg(test)]
    pub fn new_torch_stuck() -> Self {
        let mut s = Self::new();
        s.torch_stuck = true;
        s
    }

    /// Fake Smoothieboard (tests: VANADIUM must refuse it): silent when the port
    /// opens, `$I` unknown, `version` answered like the real board (no "ok").
    #[cfg(test)]
    pub fn new_smoothie() -> Self {
        let mut s = Self::new();
        s.smoothie = true;
        s.alarm = false;
        s.out.clear();
        s
    }

    /// Smoothieware identity; None = not one of its commands.
    fn smoothie_console(&mut self, line: &str) -> Option<Result<bool, u32>> {
        match line.trim() {
            "version" => {
                self.say("Build version: edge-SIMULATION, Build date: Jan  1 2026 12:00:00, MCU: LPC1769, System Clock: 120MHz");
                self.say("  CNC Build ");
                self.say("  3 axis");
                Some(Ok(false))
            }
            l if l.to_uppercase().starts_with("$I") => {
                self.say("error:Unsupported command");
                Some(Ok(false))
            }
            _ => None,
        }
    }

    fn greet(&mut self) {
        if self.smoothie {
            self.say("Smoothie");
            self.say("ok");
            return;
        }
        self.say("");
        match self.kind {
            _ if self.hal => self.say("GrblHAL 1.1f ['$' or '$HELP' for help]"),
            Some(SimKind::Esp32) => self.say("Grbl 1.3a ['$' for help]"),
            Some(SimKind::Fluid) => self.say("Grbl 3.7 [FluidNC v3.7.8 (esp32-wifi) '$' for help]"),
            _ => self.say("Grbl 1.1h ['$' for help]"),
        }
    }

    fn say(&mut self, s: &str) {
        self.out.extend(s.as_bytes());
        self.out.extend(b"\r\n");
    }

    fn tz(&self, k: usize) -> f64 {
        if k == 2 {
            self.tlo
        } else {
            0.0
        }
    }

    fn off(&self, k: usize) -> f64 {
        self.wcs[self.active][k] + self.g92[k] + self.tz(k)
    }

    fn byte(&mut self, b: u8) {
        let bump = |v: &mut u32, d: i32, lo: u32, hi: u32| {
            *v = ((*v as i32 + d).max(lo as i32) as u32).min(hi)
        };
        match b {
            b'?' => self.report(),
            b'!' => self.hold = true,
            // spindle stop override: only during a hold, like GRBL
            0x9E if self.hold && self.spin != 5 => {
                self.spin_off = !self.spin_off && !self.torch_stuck;
                self.reports = self.reports / 10 * 10 + 5; // reported at once
            }
            b'~' => {
                self.hold = false;
                self.spin_off = false;
                self.reports = self.reports / 10 * 10 + 5;
                self.m0 = false;
            }
            0x18 => self.reset(),
            0x85 => {
                // grbl-Mega-5X empties its serial buffer on a jog cancel (serial.c:
                // serial_reset_read_buffer): the lines not read yet are lost, no "ok"
                if self.kind == Some(SimKind::Mega5x)
                    && self
                        .q
                        .iter()
                        .any(|b| matches!(b, Blk::Move { jog: true, .. }))
                {
                    self.lines.clear();
                    self.lines_at.clear();
                    self.lines_at.clear();
                    self.inb.clear();
                }
                self.q.retain(|b| !matches!(b, Blk::Move { jog: true, .. }));
                if self.q.is_empty() {
                    self.plan = self.mpos;
                }
            }
            0x90 => self.ov[0] = 100,
            0x91 => bump(&mut self.ov[0], 10, 10, 200),
            0x92 => bump(&mut self.ov[0], -10, 10, 200),
            0x93 => bump(&mut self.ov[0], 1, 10, 200),
            0x94 => bump(&mut self.ov[0], -1, 10, 200),
            0x95 => self.ov[1] = 100,
            0x96 => self.ov[1] = 50,
            0x97 => self.ov[1] = 25,
            0x99 => self.ov[2] = 100,
            0x9A => bump(&mut self.ov[2], 10, 10, 200),
            0x9B => bump(&mut self.ov[2], -10, 10, 200),
            0x9C => bump(&mut self.ov[2], 1, 10, 200),
            0x9D => bump(&mut self.ov[2], -1, 10, 200),
            b'\n' => {
                let l = String::from_utf8_lossy(&self.inb).to_string();
                self.inb.clear();
                self.lines.push_back(l);
                self.lines_at.push_back(Instant::now());
            }
            b'\r' => {}
            b if b >= 0x80 => {}
            b => self.inb.push(b),
        }
    }

    fn reset(&mut self) {
        let moving = !self.q.is_empty() && !self.hold;
        self.q.clear();
        self.lines.clear();
        self.inb.clear();
        self.blocked = false;
        self.hold = false;
        self.m0 = false;
        self.plan = self.mpos;
        self.motion = 0;
        self.abs = true;
        self.inch = false;
        self.active = 0;
        self.tlo = 0.0;
        self.spin = 5;
        self.spin_off = false;
        self.flood = false;
        self.mist = false;
        self.ov = [100, 100, 100];
        self.check = false;
        if moving {
            self.alarm = true;
            self.say("ALARM:3");
        }
        self.greet();
        if self.alarm {
            self.say("[MSG:'$H'|'$X' to unlock]");
        }
    }

    fn report(&mut self) {
        if self.hold && !self.m0 && self.q.is_empty() {
            self.hold = false;
        }
        let state = if self.alarm {
            "Alarm"
        } else if self.check {
            "Check"
        } else if self.hold && !matches!(self.q.front(), Some(Blk::Thread { .. })) {
            "Hold:0"
        } else {
            match self.q.front() {
                Some(Blk::Home(_)) => "Home",
                Some(Blk::Move { jog: true, .. }) => "Jog",
                Some(_) => "Run",
                None => "Idle",
            }
        };
        let feed = match self.q.front() {
            Some(Blk::Move { rate, rapid, .. }) if !self.hold => {
                let o = if *rapid { self.ov[1] } else { self.ov[0] };
                rate * o as f64 / 100.0
            }
            Some(Blk::Probe { rate, .. } | Blk::Thread { rate, .. }) => *rate,
            _ => 0.0,
        };
        let spin = if self.spin == 5 || self.spin_off {
            0.0
        } else {
            self.s * self.ov[2] as f64 / 100.0
        };
        let m = self.mpos;
        let mut s = format!(
            "<{state}|MPos:{}|FS:{:.0},{:.0}",
            self.axes_text(m),
            if self.rep_inch { feed / 25.4 } else { feed },
            spin
        );
        if self.lathe() {
            s += &format!(",{:.0}", spin * 0.99); // measured by the encoder
        }
        if self.kind == Some(SimKind::Fluid) {
            s = s.replace("|FS:", "|Bf:15,128|FS:"); // FluidNC reports its buffers
        }
        if self.reports.is_multiple_of(10) {
            s += &format!(
                "|WCO:{}",
                self.axes_text(std::array::from_fn(|k| self.off(k)))
            );
        }
        if self.reports % 10 == 5 {
            s += &format!("|Ov:{},{},{}", self.ov[0], self.ov[1], self.ov[2]);
            let mut a = String::new();
            if self.spin == 3 && !self.spin_off {
                a.push('S');
            }
            if self.spin == 4 && !self.spin_off {
                a.push('C');
            }
            if self.flood {
                a.push('F');
            }
            if self.mist {
                a.push('M');
            }
            if !a.is_empty() {
                s += &format!("|A:{a}");
            }
        }
        if self.hal && self.build == "VANADIUM:PLASMA" {
            // plasma plugin: arc voltage, then its letters
            let on = matches!(self.spin, 3 | 4) && !self.spin_off;
            s += if on { "|THC:118.5,ATER" } else { "|THC:0.0" };
        }
        s.push('>');
        self.reports += 1;
        self.say(&s);
    }

    /// Positions as the board reports them: grbl-Mega-5X gives 5 values (XYZXY).
    /// grblHAL 4 / 5 / 6 axes: one value per axis present (XYZA, XYZAC, XYZABC).
    fn axes_text(&self, v: [f64; 6]) -> String {
        let u = if self.rep_inch { 25.4 } else { 1.0 };
        let v: [f64; 6] = std::array::from_fn(|k| if k < 3 { v[k] / u } else { v[k] });
        match self.kind {
            Some(SimKind::Mega5x) => format!(
                "{:.3},{:.3},{:.3},{:.3},{:.3}",
                v[0], v[1], v[2], v[0], v[1]
            ),
            _ => {
                let mut s = format!("{:.3},{:.3},{:.3}", v[0], v[1], v[2]);
                for c in self.rot_axes.chars() {
                    s += &format!(",{:.3}", v[3 + (c as u8 - b'A') as usize]);
                }
                s
            }
        }
    }

    /// FluidNC commands on the config tree (the original line, not upper-cased).
    fn fluid_cmd(&mut self, line: &str) -> Option<Result<bool, u32>> {
        use crate::core::yaml;
        let t = line.trim();
        let low = t.to_ascii_lowercase();
        if low == "$cd" || low == "$config/dump" {
            let text = yaml::render(&self.yaml);
            for l in text.lines() {
                self.say(l);
            }
            return Some(Ok(true));
        }
        if let Some(f) = low
            .strip_prefix("$cd=")
            .or_else(|| low.strip_prefix("$config/dump="))
        {
            self.saved = Some((f.to_string(), yaml::render(&self.yaml)));
            return Some(Ok(true));
        }
        if low == "$config/filename" {
            self.say("$Config/Filename=config.yaml");
            return Some(Ok(true));
        }
        let rest = t.strip_prefix("$/")?;
        let (path, val) = rest.split_once('=')?;
        match self
            .yaml
            .iter_mut()
            .find(|e| e.path.eq_ignore_ascii_case(path.trim()) && !e.value.is_empty())
        {
            Some(e) => {
                e.value = val.trim().to_string();
                Some(Ok(true))
            }
            None => Some(Err(3)),
        }
    }

    fn process_lines(&mut self) {
        while !self.blocked && self.q.len() < 15 {
            if self
                .lines_at
                .front()
                .is_some_and(|t| t.elapsed() < self.rx_lag)
            {
                break;
            }
            let Some(l) = self.lines.pop_front() else {
                break;
            };
            self.lines_at.pop_front();
            // like GRBL: a spindle / coolant change waits for the moves before it
            let u = l.to_uppercase();
            let syncs = !u.trim_start().starts_with('$')
                && words(&u.chars().filter(|c| !c.is_whitespace()).collect::<String>())
                    .iter()
                    .any(|(c, v)| *c == 'M' && matches!(*v as i32, 3 | 4 | 5 | 7 | 8 | 9));
            if syncs && !self.q.is_empty() {
                self.lines.push_front(l);
                self.lines_at.push_front(Instant::now() - self.rx_lag);
                break;
            }
            match self.exec(&l) {
                Ok(true) => self.say("ok"),
                Ok(false) => {} // "ok" sent at the end of the synchronized move
                Err(c) => self.say(&format!("error:{c}")),
            }
        }
    }

    fn exec(&mut self, line: &str) -> Result<bool, u32> {
        if self.smoothie {
            if let Some(r) = self.smoothie_console(line) {
                return r;
            }
        }
        if self.kind == Some(SimKind::Fluid) {
            if let Some(r) = self.fluid_cmd(line) {
                return r;
            }
        }
        let l: String = line
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_uppercase();
        if l.is_empty() {
            return Ok(true);
        }
        if l.starts_with('$') {
            return self.system(&l);
        }
        if self.alarm {
            return Err(9);
        }
        self.gcode(&l)
    }

    fn system(&mut self, l: &str) -> Result<bool, u32> {
        if let Some(rest) = l.strip_prefix("$J=") {
            if self.alarm {
                return Err(9);
            }
            return self.jog(rest);
        }
        let fluid = matches!(self.kind, Some(SimKind::Fluid | SimKind::Esp32));
        if let Some(t) = l.strip_prefix(if fluid { "$FIRMWARE/BUILD=" } else { "$I=" }) {
            self.build = t.to_string();
            return Ok(true);
        }
        match l {
            "$H" => {
                self.alarm = false;
                self.q.push_back(Blk::Home(2.0));
                self.blocked = true;
                Ok(false)
            }
            "$X" => {
                if self.alarm {
                    self.alarm = false;
                    self.say("[MSG:Caution: Unlocked]");
                }
                Ok(true)
            }
            "$G" => {
                let u = if self.inch { 25.4 } else { 1.0 };
                let cool = match (self.mist, self.flood) {
                    (true, true) => "M7 M8",
                    (true, false) => "M7",
                    (false, true) => "M8",
                    _ => "M9",
                };
                let s = format!(
                    "[GC:{} G{} G{} G{} G{} G94 M{} {} T{} F{} S{}]",
                    mname(self.motion),
                    54 + self.active,
                    self.plane,
                    if self.inch { 20 } else { 21 },
                    if self.abs { 90 } else { 91 },
                    self.spin,
                    cool,
                    self.tool,
                    self.feed / u,
                    self.s
                );
                self.say(&s);
                Ok(true)
            }
            "$#" => {
                for i in 0..if self.hal { 9 } else { 6 } {
                    let w = self.wcs[i];
                    let name = if i < 6 {
                        format!("G{}", 54 + i)
                    } else {
                        format!("G59.{}", i - 5)
                    };
                    self.say(&format!("[{name}:{}]", self.axes_text(w)));
                }
                let (a, b, c, p) = (self.g28, self.g30, self.g92, self.prb);
                self.say(&format!("[G28:{}]", self.axes_text(a)));
                self.say(&format!("[G30:{}]", self.axes_text(b)));
                self.say(&format!("[G92:{}]", self.axes_text(c)));
                let u = if self.rep_inch { 25.4 } else { 1.0 };
                self.say(&format!("[TLO:{:.3}]", self.tlo / u));
                self.say(&format!("[PRB:{}:1]", self.axes_text(p)));
                Ok(true)
            }
            "$$" => {
                for s in [
                    "$0=10",
                    "$1=25",
                    "$2=0",
                    "$3=0",
                    "$4=0",
                    "$5=0",
                    "$6=0",
                    "$10=1",
                    "$11=0.010",
                    "$12=0.002",
                    if self.rep_inch { "$13=1" } else { "$13=0" },
                    "$20=1",
                    "$21=0",
                    "$22=1",
                    "$23=0",
                    "$24=25.000",
                    "$25=500.000",
                    "$26=250",
                    "$27=1.000",
                    "$30=24000",
                    "$31=0",
                    "$32=0",
                    "$100=800.000",
                    "$101=800.000",
                    "$102=800.000",
                    "$110=4000.000",
                    "$111=4000.000",
                    "$112=1500.000",
                    "$120=200.000",
                    "$121=200.000",
                    "$122=100.000",
                    "$130=400.000",
                    "$131=300.000",
                    "$132=100.000",
                ] {
                    self.say(s);
                }
                // rotary axes (grblHAL numbering: A = 3, B = 4, C = 5): degrees
                for c in self.rot_axes.clone().chars() {
                    let k = 3 + (c as u8 - b'A') as u32;
                    for (base, v) in [
                        (100, "88.889"),
                        (110, "7200.000"),
                        (120, "300.000"),
                        (130, "360.000"),
                    ] {
                        self.say(&format!("${}={v}", base + k));
                    }
                }
                Ok(true)
            }
            "$EG" if self.hal => {
                for g in [
                    "[SETTINGGROUP:1|0|General]",
                    "[SETTINGGROUP:5|0|Homing]",
                    "[SETTINGGROUP:19|0|Axes]",
                ] {
                    self.say(g);
                }
                Ok(true)
            }
            "$ES" if self.hal => {
                for s in [
                    "[SETTING:0|1|Step pulse time|microseconds|6|#0.0|2.0|]",
                    "[SETTING:22|5|Homing cycle|||0|||]",
                    "[SETTING:100|19|X-axis travel resolution|step/mm|6|###0.000||]",
                    "[SETTING:101|19|Y-axis travel resolution|step/mm|6|###0.000||]",
                    "[SETTING:102|19|Z-axis travel resolution|step/mm|6|###0.000||]",
                ] {
                    self.say(s);
                }
                Ok(true)
            }
            "$I" if self.hal => {
                self.say(&format!("[VER:1.1f.SIMULATION:{}]", self.build));
                let n = 3 + self.rot_axes.len();
                self.say(&format!("[OPT:VNMSL,35,1024,{n},0]"));
                self.say(&format!("[AXS:{n}:XYZ{}]", self.rot_axes));
                self.say(if self.lathe() {
                    "[NEWOPT:ENUMS,RT+,HOME,LATHE,SS]"
                } else {
                    "[NEWOPT:ENUMS,RT+,HOME,TC]"
                });
                self.say("[FIRMWARE:grblHAL]");
                Ok(true)
            }
            "$I" => {
                match self.kind {
                    Some(SimKind::Mega5x) => {
                        self.say(&format!("[VER:1.1l.20190605:{}]", self.build));
                        self.say("[AXS:5:XYZXY]");
                        self.say("[OPT:VNM,35,255,48]");
                    }
                    Some(SimKind::Esp32) => {
                        self.say(&format!("[VER:1.3a.20210424:{}]", self.build));
                        self.say("[OPT:VNMHSL,15,128,0]");
                        self.say("[MSG: Machine: Test Drive]");
                    }
                    Some(SimKind::Fluid) => {
                        self.say(&format!(
                            "[VER:3.7 FluidNC v3.7.8 (esp32-wifi) :{}]",
                            self.build
                        ));
                        self.say("[OPT:PHS]");
                        self.say("[CLUSTER:16]");
                        self.say("[MSG:INFO: Machine: Sim FluidNC]");
                    }
                    None | Some(SimKind::HalAxes(_) | SimKind::HalLathe) => {
                        self.say(&format!("[VER:1.1h.SIMULATION:{}]", self.build));
                        self.say("[OPT:V,15,128]");
                    }
                }
                Ok(true)
            }
            "$C" => {
                self.check = !self.check;
                self.say(if self.check {
                    "[MSG:Enabled]"
                } else {
                    "[MSG:Disabled]"
                });
                Ok(true)
            }
            "$13=0" | "$13=1" => {
                self.rep_inch = l == "$13=1";
                Ok(true)
            }
            _ if l.len() > 1 && l[1..].contains('=') => Ok(true),
            _ => Err(3),
        }
    }

    fn jog(&mut self, rest: &str) -> Result<bool, u32> {
        let (mut inch, mut abs, mut g53, mut f) = (self.inch, self.abs, false, None);
        let mut axis: [Option<f64>; 6] = [None; 6];
        for (c, v) in words(rest) {
            match c {
                'G' => match (v * 10.0).round() as i32 {
                    200 => inch = true,
                    210 => inch = false,
                    900 => abs = true,
                    910 => abs = false,
                    530 => g53 = true,
                    _ => return Err(16),
                },
                'X' => axis[0] = Some(v),
                'Y' => axis[1] = Some(v),
                'Z' => axis[2] = Some(v),
                'A' if self.rot_axes.contains('A') => axis[3] = Some(v),
                'B' if self.rot_axes.contains('B') => axis[4] = Some(v),
                'C' if self.rot_axes.contains('C') => axis[5] = Some(v),
                'F' => f = Some(v),
                _ => return Err(16),
            }
        }
        let Some(f) = f else { return Err(22) };
        let u = if inch { 25.4 } else { 1.0 };
        let mut to = self.plan;
        for k in 0..6 {
            if let Some(v) = axis[k] {
                to[k] = if g53 {
                    v * u
                } else if abs {
                    v * u + self.off(k)
                } else {
                    self.plan[k] + v * u
                };
            }
        }
        self.push_move(to, f * u, true, false);
        Ok(true)
    }

    fn push_move(&mut self, to: [f64; 6], rate: f64, jog: bool, rapid: bool) {
        // rapid with a rotary axis, like GRBL: as fast as the slowest axis allows
        // ($110-$115: X Y Z 4000 mm/min, A B C 7200°/min); X Y Z alone: unchanged
        let rot_moves = (3..6).any(|k| (to[k] - self.plan[k]).abs() > 1e-9);
        let rate = if rapid && rot_moves {
            let d = dist(self.plan, to);
            let vmax = [RAPID, RAPID, RAPID, 7200.0, 7200.0, 7200.0];
            (0..6)
                .filter(|k| (to[*k] - self.plan[*k]).abs() > 1e-9)
                .map(|k| vmax[k] * d / (to[k] - self.plan[k]).abs())
                .fold(f64::MAX, f64::min)
                .min(1e6)
        } else {
            rate
        };
        self.q.push_back(Blk::Move {
            to,
            rate,
            jog,
            rapid,
        });
        self.plan = to;
    }

    fn gcode(&mut self, l: &str) -> Result<bool, u32> {
        let ws = words(l);
        if ws.is_empty() {
            return Err(1);
        }
        let mut axis: [Option<f64>; 6] = [None; 6];
        let mut ijk: [Option<f64>; 3] = [None; 3];
        let mut rw: Option<f64> = None;
        let mut m6 = false;
        let (mut non, mut g53, mut lw, mut pw, mut fw, mut motion, mut m0) =
            (None, false, None, None, None, None, false);
        for (c, v) in ws {
            match c {
                'G' => {
                    let g = (v * 10.0).round() as i32;
                    match g {
                        0 | 10 | 20 | 30 | 382 | 383 | 384 | 385 | 800 => motion = Some(g),
                        170 | 180 | 190 => self.plane = g / 10,
                        200 => self.inch = true,
                        210 => self.inch = false,
                        900 => self.abs = true,
                        910 => self.abs = false,
                        540 | 550 | 560 | 570 | 580 | 590 => {
                            self.active = ((g - 540) / 10) as usize
                        }
                        591..=593 if self.hal => self.active = (g - 585) as usize,
                        530 => g53 = true,
                        40 | 100 | 280 | 281 | 300 | 301 | 920 | 921 | 431 | 490 => non = Some(g),
                        330 if self.lathe() => motion = Some(g),
                        80 | 950 if self.lathe() => {}
                        930 | 940 | 400 | 610 | 901 | 911 => {}
                        _ => return Err(20),
                    }
                }
                'M' => match v as i32 {
                    0 => m0 = true,
                    1 | 2 | 30 => {}
                    3..=5 => {
                        self.spin = v as i32;
                        self.reports = self.reports / 10 * 10 + 5; // GRBL reports it at once
                    }
                    7 => self.mist = true,
                    8 => self.flood = true,
                    9 => {
                        self.flood = false;
                        self.mist = false;
                    }
                    6 if self.kind == Some(SimKind::Fluid) => m6 = true,
                    // M61 Q: only says which tool is there
                    61 if self.kind == Some(SimKind::Fluid) => return Ok(true),
                    6 if self.hal => {} // native M6 (the tool is already selected by T)
                    _ => return Err(20), // M6 doesn't exist in GRBL: the sender intercepts it
                },
                'X' => axis[0] = Some(v),
                'Y' => axis[1] = Some(v),
                'Z' => axis[2] = Some(v),
                'A' if self.rot_axes.contains('A') => axis[3] = Some(v),
                'B' if self.rot_axes.contains('B') => axis[4] = Some(v),
                'C' if self.rot_axes.contains('C') => axis[5] = Some(v),
                'F' => fw = Some(v),
                'S' => self.s = v,
                'T' => self.tool = v as u32,
                'P' => pw = Some(v),
                'L' => lw = Some(v as i32),
                'I' => ijk[0] = Some(v),
                'J' => ijk[1] = Some(v),
                'K' => ijk[2] = Some(v),
                'R' => rw = Some(v),
                'N' => {}
                _ => return Err(20),
            }
        }
        let u = if self.inch { 25.4 } else { 1.0 };
        if let Some(f) = fw {
            self.feed = f * u;
        }
        if self.check {
            return Ok(true);
        }

        if let Some(n) = non {
            match n {
                40 => {
                    self.q.push_back(Blk::Dwell(pw.unwrap_or(0.0)));
                    self.blocked = true;
                    return Ok(false);
                }
                100 => {
                    let pn = pw.unwrap_or(0.0) as usize;
                    let max = if self.hal { 8 } else { 5 };
                    if pn > max + 1 {
                        return Err(29);
                    }
                    let idx = if pn == 0 { self.active } else { pn - 1 };
                    match lw {
                        Some(2) => {
                            for k in 0..6 {
                                if let Some(v) = axis[k] {
                                    self.wcs[idx][k] = v * u;
                                }
                            }
                        }
                        Some(20) => {
                            for k in 0..6 {
                                if let Some(v) = axis[k] {
                                    self.wcs[idx][k] =
                                        self.plan[k] - self.g92[k] - self.tz(k) - v * u;
                                }
                            }
                        }
                        _ => return Err(28),
                    }
                }
                280 => self.push_move(self.g28, RAPID, false, true),
                300 => self.push_move(self.g30, RAPID, false, true),
                281 => self.g28 = self.plan,
                301 => self.g30 = self.plan,
                920 => {
                    for k in 0..6 {
                        if let Some(v) = axis[k] {
                            self.g92[k] =
                                self.plan[k] - self.wcs[self.active][k] - self.tz(k) - v * u;
                        }
                    }
                }
                921 => self.g92 = [0.0; 6],
                431 => {
                    if axis[0].is_some() || axis[1].is_some() {
                        return Err(37);
                    }
                    self.tlo = axis[2].unwrap_or(0.0) * u;
                }
                490 => self.tlo = 0.0,
                _ => {}
            }
            if m0 {
                self.q.push_back(Blk::Pause);
            }
            return Ok(true);
        }

        if axis.iter().any(|a| a.is_some()) {
            if let Some(m) = motion {
                self.motion = m;
            }
            let m = self.motion;
            let mut to = self.plan;
            for k in 0..6 {
                if let Some(v) = axis[k] {
                    to[k] = if g53 {
                        v * u
                    } else {
                        let off = self.off(k);
                        let w = self.plan[k] - off;
                        (if self.abs { v * u } else { w + v * u }) + off
                    };
                }
            }
            match m {
                0 => self.push_move(to, RAPID, false, true),
                10 => {
                    if self.feed <= 0.0 {
                        return Err(22);
                    }
                    let f = self.feed;
                    self.push_move(to, f, false, false);
                }
                20 | 30 => {
                    if self.feed <= 0.0 {
                        return Err(22);
                    }
                    // Arc split into small segments, like GRBL
                    let f = self.feed;
                    let pts = arc(
                        xyz(self.plan),
                        xyz(to),
                        ijk.map(|o| o.map(|v| v * u)),
                        rw.map(|v| v * u),
                        m == 20,
                        self.plane,
                    );
                    // rotary axes during an arc: linear from start to end
                    let (from, n) = (self.plan, pts.len().max(1) as f64);
                    for (i, q) in pts.into_iter().enumerate() {
                        let mut p = p6(q);
                        for k in 3..6 {
                            p[k] = from[k] + (to[k] - from[k]) * (i + 1) as f64 / n;
                        }
                        self.push_move(p, f, false, false);
                    }
                }
                330 => {
                    if self.spin == 5 || self.s <= 0.0 {
                        return Err(14); // spindle not running
                    }
                    self.q.push_back(Blk::Thread {
                        to,
                        rate: ijk[2].unwrap_or(0.0) * u * self.s,
                    });
                    self.plan = to;
                }
                382..=385 => {
                    if self.feed <= 0.0 {
                        return Err(22);
                    }
                    if dist(to, self.plan) < 1e-6 {
                        return Err(33);
                    }
                    let mut c = self.plan;
                    for k in 0..6 {
                        c[k] += (to[k] - self.plan[k]) * 0.6;
                    }
                    self.q.push_back(Blk::Probe {
                        to: c,
                        rate: self.feed,
                    });
                    self.blocked = true;
                    return Ok(false);
                }
                _ => {}
            }
        } else if let Some(m) = motion {
            self.motion = m;
        }
        if m6 {
            self.q.push_back(Blk::Atc(3.0));
            self.blocked = true;
            return Ok(false);
        }
        if m0 {
            self.q.push_back(Blk::Pause);
        }
        Ok(true)
    }

    /// Moves towards `to`. Returns true if the target is reached.
    fn advance(&mut self, to: [f64; 6], rate: f64, dt: &mut f64) -> bool {
        let speed = (rate / 60.0).max(0.01);
        let d = dist(self.mpos, to);
        let step = speed * *dt;
        if step >= d {
            *dt -= d / speed;
            self.mpos = to;
            true
        } else {
            for k in 0..6 {
                self.mpos[k] += (to[k] - self.mpos[k]) * step / d;
            }
            *dt = 0.0;
            false
        }
    }

    fn tick(&mut self, mut dt: f64) {
        if self.alarm {
            self.q.clear();
            self.plan = self.mpos;
            return;
        }
        while dt > 1e-9 {
            let Some(b) = self.q.front().cloned() else {
                break;
            };
            match b {
                Blk::Move {
                    to, rate, rapid, ..
                } => {
                    if self.hold {
                        break;
                    }
                    let o = (if rapid { self.ov[1] } else { self.ov[0] }) as f64 / 100.0;
                    if self.advance(to, rate * o, &mut dt) {
                        self.q.pop_front();
                    }
                }
                Blk::Thread { to, rate } => {
                    if self.no_index {
                        // the index pulse never comes (grblHAL waits 5 s)
                        self.alarm = true;
                        self.say("ALARM:14");
                        return;
                    }
                    if self.advance(to, rate, &mut dt) {
                        self.q.pop_front();
                    }
                }
                Blk::Probe { to, rate } => {
                    if self.hold {
                        break;
                    }
                    if self.advance(to, rate, &mut dt) {
                        self.q.pop_front();
                        self.prb = to;
                        self.plan = to;
                        let t = self.axes_text(to);
                        self.say(&format!("[PRB:{t}:1]"));
                        self.say("ok");
                        self.blocked = false;
                    }
                }
                Blk::Dwell(left) => {
                    if self.hold {
                        break;
                    }
                    if left <= dt {
                        dt -= left;
                        self.q.pop_front();
                        self.say("ok");
                        self.blocked = false;
                    } else {
                        if let Some(Blk::Dwell(l)) = self.q.front_mut() {
                            *l -= dt;
                        }
                        dt = 0.0;
                    }
                }
                Blk::Home(left) => {
                    if left <= dt {
                        dt -= left;
                        self.q.pop_front();
                        // rotary axes: no homing switch, they stay where they are
                        self.mpos[..3].copy_from_slice(&[-1.0; 3]);
                        self.plan = self.mpos;
                        self.say("ok");
                        self.blocked = false;
                    } else {
                        if let Some(Blk::Home(l)) = self.q.front_mut() {
                            *l -= dt;
                        }
                        dt = 0.0;
                    }
                }
                Blk::Atc(left) => {
                    if left > dt {
                        if let Some(Blk::Atc(l)) = self.q.front_mut() {
                            *l -= dt;
                        }
                        dt = 0.0;
                        continue;
                    }
                    dt -= left;
                    self.q.pop_front();
                    self.blocked = false;
                    if self.tool == 8 {
                        self.alarm = true;
                        self.say("[MSG:ERR: ATC: no tool detected]");
                        self.say("ALARM:3");
                        // FluidNC drops the macro and answers the M6
                        self.say("error:9");
                        return;
                    }
                    self.tlo = -f64::from(self.tool);
                    self.say("ok");
                }
                Blk::Pause => {
                    self.q.pop_front();
                    self.m0 = true;
                    self.hold = true;
                    break;
                }
            }
        }
    }
}

impl Transport for Sim {
    fn send(&mut self, d: &[u8]) -> io::Result<()> {
        for &b in d {
            self.byte(b);
        }
        Ok(())
    }

    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::sleep(Duration::from_millis(5));
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.process_lines();
        self.tick(dt);
        self.process_lines();
        let n = buf.len().min(self.out.len());
        for b in buf.iter_mut().take(n) {
            *b = self.out.pop_front().unwrap_or(b'\n');
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Sim, ms: u64) -> String {
        let mut all = Vec::new();
        let mut buf = [0u8; 4096];
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            let n = s.recv(&mut buf).unwrap();
            all.extend_from_slice(&buf[..n]);
        }
        String::from_utf8_lossy(&all).to_string()
    }

    #[test]
    fn deverrouille_bouge_et_palpe() {
        let mut s = Sim::new();
        s.send(b"G0X0\n").unwrap();
        assert!(run(&mut s, 30).contains("error:9"));
        s.send(b"$X\nG21G90G0X0Y0\nG91G38.2Z-10F600\nG90\n")
            .unwrap();
        let o = run(&mut s, 3000);
        assert!(o.contains("[PRB:"), "{o}");
        s.send(b"?").unwrap();
        let o = run(&mut s, 30);
        assert!(o.contains("<Idle|MPos:"), "{o}");
    }

    /// Lathe: an encoder that gives no index stops the thread (grblHAL alarm 14).
    #[test]
    fn filetage_sans_index() {
        for no_index in [false, true] {
            let mut s = Sim::new_kind(SimKind::HalLathe);
            s.no_index = no_index;
            s.send(b"$X\nG21G18G90G0X0Z0\nM3S3000\nG33Z-2K1\n").unwrap();
            assert_eq!(run(&mut s, 2500).contains("ALARM:14"), no_index);
        }
    }

    /// Simulator $I → Capabilities: GRBL 1.1 and fake grblHAL.
    fn caps_of(mut s: Sim) -> (crate::core::Capabilities, String) {
        let hello = run(&mut s, 20);
        s.send(b"$I\n").unwrap();
        let o = run(&mut s, 30);
        (crate::core::Capabilities::from_lines(o.lines()), hello)
    }

    #[test]
    fn detection_11_et_grblhal() {
        use crate::core::Firmware;
        let (c, hello) = caps_of(Sim::new());
        assert!(hello.contains("Grbl 1.1h"));
        assert_eq!(
            (c.firmware, c.rx_buffer, c.native_m6),
            (Firmware::Grbl, 128, false)
        );
        let (c, hello) = caps_of(Sim::new_hal());
        assert!(hello.contains("GrblHAL"));
        assert_eq!(
            (c.firmware, c.rx_buffer, c.native_m6),
            (Firmware::GrblHal, 1024, true)
        );
        // M6: rejected by GRBL 1.1, accepted by the fake grblHAL
        for (mut s, want) in [(Sim::new(), "error:20"), (Sim::new_hal(), "ok")] {
            s.send(b"$X\nT2M6\n").unwrap();
            let o = run(&mut s, 30);
            assert!(o.lines().last().unwrap_or("").contains(want), "{o}");
        }
    }

    /// Each member of the GRBL family is detected from its realistic $I.
    #[test]
    fn famille_grbl_detectee() {
        use crate::core::{Firmware, SettingsStyle};
        let (m, hello) = caps_of(Sim::new_kind(SimKind::Mega5x));
        assert!(hello.contains("Grbl 1.1h"));
        assert_eq!(
            (m.firmware, m.variant.as_str(), m.axes, m.rx_buffer),
            (Firmware::Grbl, "grbl-Mega-5X", 5, 255)
        );
        let (e, _) = caps_of(Sim::new_kind(SimKind::Esp32));
        assert_eq!(
            (e.firmware, e.settings),
            (Firmware::GrblEsp32, SettingsStyle::Numbered)
        );
        let (f, hello) = caps_of(Sim::new_kind(SimKind::Fluid));
        assert!(hello.contains("FluidNC"));
        assert_eq!(
            (f.firmware, f.settings, f.rx_buffer),
            (Firmware::FluidNc, SettingsStyle::Yaml, 128)
        );
        for c in [&m, &e, &f] {
            assert!(c.warning.is_none(), "{c:?}");
        }
    }

    /// Fake FluidNC: $CD prints the YAML, $/path=value changes it, unknown path = error,
    /// $CD=file writes it.
    #[test]
    fn fluidnc_yaml() {
        let mut s = Sim::new_kind(SimKind::Fluid);
        run(&mut s, 20);
        s.send(b"$CD\n").unwrap();
        let o = run(&mut s, 30);
        assert!(
            o.contains("steps_per_mm: 800.000") && o.trim_end().ends_with("ok"),
            "{o}"
        );
        s.send(b"$/axes/x/steps_per_mm=81.5\n").unwrap();
        assert!(run(&mut s, 20).contains("ok"));
        s.send(b"$/axes/x/stepz_per_mm=1\n").unwrap();
        assert!(run(&mut s, 20).contains("error:3"));
        s.send(b"$CD=config.yaml\n").unwrap();
        run(&mut s, 20);
        let (name, text) = s.saved.clone().expect("file written");
        assert_eq!(name, "config.yaml");
        assert!(text.contains("steps_per_mm: 81.5"));
    }

    /// grbl-Mega-5X reports 5 positions (XYZXY).
    #[test]
    fn mega5x_cinq_positions() {
        let mut s = Sim::new_kind(SimKind::Mega5x);
        run(&mut s, 20);
        s.send(b"?").unwrap();
        let o = run(&mut s, 20);
        let mpos = o
            .split("MPos:")
            .nth(1)
            .and_then(|r| r.split('|').next())
            .unwrap_or("");
        assert_eq!(mpos.split(',').count(), 5, "{o}");
    }

    /// Like GRBL: M5 waits for the moves before it (the spindle turns during the cut).
    #[test]
    fn broche_synchronisee() {
        let mut s = Sim::new();
        run(&mut s, 20);
        s.send(b"$X\nG21 G91\nS10000 M3\nG1 X5 F600\nG1 X-5\nM5\n")
            .unwrap();
        run(&mut s, 200);
        s.send(b"?").unwrap();
        let o = run(&mut s, 30);
        assert!(
            o.contains("|FS:600,10000"),
            "spindle still on during the moves: {o}"
        );
    }

    #[test]
    fn simulateur_4_5_6_axes() {
        use crate::core::Firmware;
        for (n, letters) in [(4u8, "XYZA"), (5, "XYZAC"), (6, "XYZABC")] {
            let (c, _) = caps_of(Sim::new_kind(SimKind::HalAxes(n)));
            assert_eq!(
                (c.firmware, c.axes, c.axis_letters.as_str()),
                (Firmware::GrblHal, n, letters)
            );
            let mut s = Sim::new_kind(SimKind::HalAxes(n));
            let last = letters.chars().last().unwrap();
            s.send(format!("$X\nG21G90G1{last}90F7200\n").as_bytes())
                .unwrap();
            run(&mut s, 1200);
            s.send(b"?").unwrap();
            let o = run(&mut s, 30);
            let st = o.lines().find(|l| l.starts_with('<')).unwrap_or("");
            let mut p = crate::protocol::StatusParser::new();
            p.map = c.axis_map();
            let r = p.parse(st).expect(st);
            assert_eq!(r.mpos, [-120.0, -80.0, -20.0], "{st}");
            let k = (last as u8 - b'A') as usize;
            assert!((r.rm[k] - 90.0).abs() < 1e-3, "{last} {st}");
            // $#: one value per axis
            s.send(b"$#\n").unwrap();
            let o = run(&mut s, 30);
            let g54 = o.lines().find(|l| l.starts_with("[G54:")).unwrap();
            assert_eq!(g54.matches(',').count(), n as usize - 1, "{g54}");
        }
        // B absent on the 4-axis simulator: error, nothing moves
        let mut s = Sim::new_kind(SimKind::HalAxes(4));
        s.send(b"$X\nG0B10\n").unwrap();
        assert!(run(&mut s, 50).contains("error:20"));
    }
}
