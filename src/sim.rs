//! Simulateur GRBL 1.1 pour tester l'interface sans machine (port « SIMULATION »).
//! Mode « faux grblHAL » (port « SIMULATION grblHAL ») : `$I` répond
//! [FIRMWARE:grblHAL], tampon de 1024, M6 natif.
//! Il répond comme GRBL : ok/error, rapports d'état, $G, $#, $$, jog,
//! G10, G43.1, G92, G28/G30, palpage G38.2 (contact à 60 % de la course), M0.

use crate::gcode::{arc, words};
use crate::link::Transport;
use std::collections::VecDeque;
use std::io;
use std::time::{Duration, Instant};

const RAPID: f64 = 4000.0;

#[derive(Clone)]
enum Blk {
    Move { to: [f64; 3], rate: f64, jog: bool, rapid: bool },
    Probe { to: [f64; 3], rate: f64 },
    Dwell(f64),
    Home(f64),
    Pause,
}

pub struct Sim {
    out: VecDeque<u8>,
    inb: Vec<u8>,
    lines: VecDeque<String>,
    last: Instant,
    mpos: [f64; 3],
    plan: [f64; 3],
    wcs: [[f64; 3]; 9],
    active: usize,
    g92: [f64; 3],
    tlo: f64,
    g28: [f64; 3],
    g30: [f64; 3],
    prb: [f64; 3],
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
    /// Se présente comme grblHAL.
    hal: bool,
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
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
            last: Instant::now(),
            mpos: [-120.0, -80.0, -20.0],
            plan: [-120.0, -80.0, -20.0],
            wcs: [[-200.0, -150.0, -60.0], [-100.0, -100.0, -50.0], [0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3]],
            active: 0,
            g92: [0.0; 3],
            tlo: 0.0,
            g28: [0.0; 3],
            g30: [-2.0, -2.0, -2.0],
            prb: [0.0; 3],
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
        };
        s.greet();
        s.say("[MSG:'$H'|'$X' to unlock]");
        s
    }

    /// Faux grblHAL : mêmes mouvements, autre identité et capacités.
    pub fn new_hal() -> Self {
        let mut s = Self::new();
        s.hal = true;
        s.out.clear();
        s.greet();
        s.say("[MSG:'$H'|'$X' to unlock]");
        s
    }

    fn greet(&mut self) {
        self.say("");
        if self.hal {
            self.say("GrblHAL 1.1f ['$' or '$HELP' for help]");
        } else {
            self.say("Grbl 1.1h ['$' for help]");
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
        let bump = |v: &mut u32, d: i32, lo: u32, hi: u32| *v = ((*v as i32 + d).max(lo as i32) as u32).min(hi);
        match b {
            b'?' => self.report(),
            b'!' => self.hold = true,
            b'~' => {
                self.hold = false;
                self.m0 = false;
            }
            0x18 => self.reset(),
            0x85 => {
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
        } else if self.hold {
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
            Some(Blk::Probe { rate, .. }) => *rate,
            _ => 0.0,
        };
        let spin = if self.spin == 5 { 0.0 } else { self.s * self.ov[2] as f64 / 100.0 };
        let m = self.mpos;
        let mut s = format!("<{state}|MPos:{:.3},{:.3},{:.3}|FS:{:.0},{:.0}", m[0], m[1], m[2], feed, spin);
        if self.reports % 10 == 0 {
            s += &format!("|WCO:{:.3},{:.3},{:.3}", self.off(0), self.off(1), self.off(2));
        }
        if self.reports % 10 == 5 {
            s += &format!("|Ov:{},{},{}", self.ov[0], self.ov[1], self.ov[2]);
            let mut a = String::new();
            if self.spin == 3 {
                a.push('S');
            }
            if self.spin == 4 {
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
        s.push('>');
        self.reports += 1;
        self.say(&s);
    }

    fn process_lines(&mut self) {
        while !self.blocked && self.q.len() < 15 {
            let Some(l) = self.lines.pop_front() else { break };
            match self.exec(&l) {
                Ok(true) => self.say("ok"),
                Ok(false) => {} // « ok » envoyé à la fin du mouvement synchronisé
                Err(c) => self.say(&format!("error:{c}")),
            }
        }
    }

    fn exec(&mut self, line: &str) -> Result<bool, u32> {
        let l: String = line.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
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
                    let name = if i < 6 { format!("G{}", 54 + i) } else { format!("G59.{}", i - 5) };
                    self.say(&format!("[{name}:{:.3},{:.3},{:.3}]", w[0], w[1], w[2]));
                }
                let (a, b, c, p) = (self.g28, self.g30, self.g92, self.prb);
                self.say(&format!("[G28:{:.3},{:.3},{:.3}]", a[0], a[1], a[2]));
                self.say(&format!("[G30:{:.3},{:.3},{:.3}]", b[0], b[1], b[2]));
                self.say(&format!("[G92:{:.3},{:.3},{:.3}]", c[0], c[1], c[2]));
                self.say(&format!("[TLO:{:.3}]", self.tlo));
                self.say(&format!("[PRB:{:.3},{:.3},{:.3}:1]", p[0], p[1], p[2]));
                Ok(true)
            }
            "$$" => {
                for s in [
                    "$0=10", "$1=25", "$2=0", "$3=0", "$4=0", "$5=0", "$6=0", "$10=1", "$11=0.010", "$12=0.002",
                    "$13=0", "$20=1", "$21=0", "$22=1", "$23=0", "$24=25.000", "$25=500.000", "$26=250",
                    "$27=1.000", "$30=24000", "$31=0", "$32=0", "$100=800.000", "$101=800.000", "$102=800.000",
                    "$110=4000.000", "$111=4000.000", "$112=1500.000", "$120=200.000", "$121=200.000",
                    "$122=100.000", "$130=400.000", "$131=300.000", "$132=100.000",
                ] {
                    self.say(s);
                }
                Ok(true)
            }
            "$EG" if self.hal => {
                for g in ["[SETTINGGROUP:1|0|General]", "[SETTINGGROUP:5|0|Homing]", "[SETTINGGROUP:19|0|Axes]"] {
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
                self.say("[VER:1.1f.SIMULATION:]");
                self.say("[OPT:VNMSL,35,1024,3,0]");
                self.say("[AXS:3:XYZ]");
                self.say("[NEWOPT:ENUMS,RT+,HOME,TC]");
                self.say("[FIRMWARE:grblHAL]");
                Ok(true)
            }
            "$I" => {
                self.say("[VER:1.1h.SIMULATION:]");
                self.say("[OPT:V,15,128]");
                Ok(true)
            }
            "$C" => {
                self.check = !self.check;
                self.say(if self.check { "[MSG:Enabled]" } else { "[MSG:Disabled]" });
                Ok(true)
            }
            _ if l.len() > 1 && l[1..].contains('=') => Ok(true),
            _ => Err(3),
        }
    }

    fn jog(&mut self, rest: &str) -> Result<bool, u32> {
        let (mut inch, mut abs, mut g53, mut f) = (self.inch, self.abs, false, None);
        let mut axis: [Option<f64>; 3] = [None; 3];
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
                'F' => f = Some(v),
                _ => return Err(16),
            }
        }
        let Some(f) = f else { return Err(22) };
        let u = if inch { 25.4 } else { 1.0 };
        let mut to = self.plan;
        for k in 0..3 {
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

    fn push_move(&mut self, to: [f64; 3], rate: f64, jog: bool, rapid: bool) {
        self.q.push_back(Blk::Move { to, rate, jog, rapid });
        self.plan = to;
    }

    fn gcode(&mut self, l: &str) -> Result<bool, u32> {
        let ws = words(l);
        if ws.is_empty() {
            return Err(1);
        }
        let mut axis: [Option<f64>; 3] = [None; 3];
        let mut ijk: [Option<f64>; 3] = [None; 3];
        let mut rw: Option<f64> = None;
        let (mut non, mut g53, mut lw, mut pw, mut fw, mut motion, mut m0) = (None, false, None, None, None, None, false);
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
                        540 | 550 | 560 | 570 | 580 | 590 => self.active = ((g - 540) / 10) as usize,
                        591 | 592 | 593 if self.hal => self.active = (g - 585) as usize,
                        530 => g53 = true,
                        40 | 100 | 280 | 281 | 300 | 301 | 920 | 921 | 431 | 490 => non = Some(g),
                        930 | 940 | 400 | 610 | 901 | 911 => {}
                        _ => return Err(20),
                    }
                }
                'M' => match v as i32 {
                    0 => m0 = true,
                    1 | 2 | 30 => {}
                    3 => self.spin = 3,
                    4 => self.spin = 4,
                    5 => self.spin = 5,
                    7 => self.mist = true,
                    8 => self.flood = true,
                    9 => {
                        self.flood = false;
                        self.mist = false;
                    }
                    6 if self.hal => {} // M6 natif (l'outil est déjà pris par T)
                    _ => return Err(20), // M6 n'existe pas dans GRBL : l'envoyeur l'intercepte
                },
                'X' => axis[0] = Some(v),
                'Y' => axis[1] = Some(v),
                'Z' => axis[2] = Some(v),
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
                            for k in 0..3 {
                                if let Some(v) = axis[k] {
                                    self.wcs[idx][k] = v * u;
                                }
                            }
                        }
                        Some(20) => {
                            for k in 0..3 {
                                if let Some(v) = axis[k] {
                                    self.wcs[idx][k] = self.plan[k] - self.g92[k] - self.tz(k) - v * u;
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
                    for k in 0..3 {
                        if let Some(v) = axis[k] {
                            self.g92[k] = self.plan[k] - self.wcs[self.active][k] - self.tz(k) - v * u;
                        }
                    }
                }
                921 => self.g92 = [0.0; 3],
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
            for k in 0..3 {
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
                    // Arc découpé en petits segments, comme GRBL
                    let f = self.feed;
                    let pts = arc(self.plan, to, ijk.map(|o| o.map(|v| v * u)), rw.map(|v| v * u), m == 20, self.plane);
                    for q in pts {
                        self.push_move(q, f, false, false);
                    }
                }
                382 | 383 | 384 | 385 => {
                    if self.feed <= 0.0 {
                        return Err(22);
                    }
                    if dist(to, self.plan) < 1e-6 {
                        return Err(33);
                    }
                    let mut c = self.plan;
                    for k in 0..3 {
                        c[k] += (to[k] - self.plan[k]) * 0.6;
                    }
                    self.q.push_back(Blk::Probe { to: c, rate: self.feed });
                    self.blocked = true;
                    return Ok(false);
                }
                _ => {}
            }
        } else if let Some(m) = motion {
            self.motion = m;
        }
        if m0 {
            self.q.push_back(Blk::Pause);
        }
        Ok(true)
    }

    /// Avance vers `to`. Retourne vrai si la cible est atteinte.
    fn advance(&mut self, to: [f64; 3], rate: f64, dt: &mut f64) -> bool {
        let speed = (rate / 60.0).max(0.01);
        let d = dist(self.mpos, to);
        let step = speed * *dt;
        if step >= d {
            *dt -= d / speed;
            self.mpos = to;
            true
        } else {
            for k in 0..3 {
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
            let Some(b) = self.q.front().cloned() else { break };
            match b {
                Blk::Move { to, rate, rapid, .. } => {
                    if self.hold {
                        break;
                    }
                    let o = (if rapid { self.ov[1] } else { self.ov[0] }) as f64 / 100.0;
                    if self.advance(to, rate * o, &mut dt) {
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
                        self.say(&format!("[PRB:{:.3},{:.3},{:.3}:1]", to[0], to[1], to[2]));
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
                        self.mpos = [-1.0; 3];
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
        s.send(b"$X\nG21G90G0X0Y0\nG91G38.2Z-10F600\nG90\n").unwrap();
        let o = run(&mut s, 3000);
        assert!(o.contains("[PRB:"), "{o}");
        s.send(b"?").unwrap();
        let o = run(&mut s, 30);
        assert!(o.contains("<Idle|MPos:"), "{o}");
    }

    /// $I du simulateur → Capabilities : GRBL 1.1 et faux grblHAL.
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
        assert_eq!((c.firmware, c.rx_buffer, c.native_m6), (Firmware::Grbl, 128, false));
        let (c, hello) = caps_of(Sim::new_hal());
        assert!(hello.contains("GrblHAL"));
        assert_eq!((c.firmware, c.rx_buffer, c.native_m6), (Firmware::GrblHal, 1024, true));
        // M6 : refusé par GRBL 1.1, accepté par le faux grblHAL
        for (mut s, want) in [(Sim::new(), "error:20"), (Sim::new_hal(), "ok")] {
            s.send(b"$X\nT2M6\n").unwrap();
            let o = run(&mut s, 30);
            assert!(o.lines().last().unwrap_or("").contains(want), "{o}");
        }
    }
}
