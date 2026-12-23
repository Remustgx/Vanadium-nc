//! Mach3 USB motion boards of the RNR family (USB a720:f803, plugin RnRMotion.dll).
//!
//! These boards keep nothing and know no G-code: the PC reads the program, plans the
//! speeds and sends the number of steps to make every 5 ms. This module does it and
//! answers like a GRBL board, so that the rest of VANADIUM drives it as any other one.
//!
//! The USB protocol and the way to drive the board come from GRBL2MACH (GPL-3.0-or-later,
//! https://github.com/manuprendlair/GRBL2MACH, docs/PROTOCOL.md), rewritten in Rust.

mod board;
mod ctl;
mod plan;

pub use board::present;
pub use ctl::{open, open_sim};

use std::collections::BTreeMap;
use std::path::Path;

/// X, Y, Z, A.
pub const AXES: usize = 4;
/// Steps are sent by slices of this length.
pub const SLICE_MS: u8 = 5;

// Settings numbers: those of GRBL / grblHAL, then the ones Mach3 keeps in "Ports & Pins".
/// First input, in the order X Y Z A home, X Y Z A limit ++, X Y Z A limit --, probe, e-stop.
pub const IN_PIN: u32 = 600;
pub const IN_LOW: u32 = 620;
pub const N_IN: u32 = 14;
pub const IN_LIM_POS: u32 = 4;
pub const IN_LIM_NEG: u32 = 8;
pub const IN_PROBE: u32 = 12;
pub const IN_ESTOP: u32 = 13;
/// Outputs: spindle, spindle reverse, flood, mist (0 = none, else OUT1..OUT4).
pub const OUT_PIN: u32 = 640;
pub const PULSE_KHZ: u32 = 644;
pub const USE_A: u32 = 645;
/// S-curve: time the acceleration takes to come (ms), 0 = off.
pub const SMOOTH: u32 = 646;
/// Spindle speed sent to the AVI terminal (0-10 V or PWM); 0 = the spindle only has on / off.
pub const SPEED_OUT: u32 = 647;

/// The machine: everything Mach3 keeps in its .xml profile, in mm (degrees for A).
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    v: BTreeMap<u32, f64>,
    /// G54..G59, G28, G30 (machine coordinates).
    pub pos: BTreeMap<String, [f64; AXES]>,
    /// Text of the owner (`$I=`).
    pub build: String,
    /// False until the axes were set once: nothing moves with made-up steps per mm.
    pub ready: bool,
}

/// Allowed values of a setting: (default, min, max, whole number).
fn def(n: u32) -> Option<(f64, f64, f64, bool)> {
    let a = (n % 10) as usize;
    Some(match n {
        2 | 3 | 23 => (0.0, 0.0, 15.0, true),
        11 => (0.01, 0.0001, 1.0, false),
        12 => (0.002, 0.0005, 1.0, false),
        20..=22 => (if n == 20 { 0.0 } else { 1.0 }, 0.0, 1.0, true),
        24 => (45.0, 1.0, 5000.0, false),
        25 => (500.0, 1.0, 50000.0, false),
        27 => (0.5, 0.01, 50.0, false),
        30 => (24000.0, 1.0, 1e6, false),
        31 => (0.0, 0.0, 1e6, false),
        100..=103 => (200.0, 0.01, 1e5, false),
        110..=113 => (1000.0, 1.0, 1e6, false),
        120..=123 => (50.0, 0.1, 1e5, false),
        130..=133 => ([300.0, 300.0, 100.0, 360.0][a], 1.0, 1e6, false),
        600..=613 => (0.0, 0.0, 15.0, true),
        620..=633 => (0.0, 0.0, 1.0, true),
        640..=643 => (0.0, 0.0, 4.0, true),
        PULSE_KHZ => (100.0, 1.0, 100.0, true),
        SPEED_OUT => (1.0, 0.0, 1.0, true),
        USE_A => (0.0, 0.0, 1.0, true),
        SMOOTH => (0.0, 0.0, 200.0, true),
        _ => return None,
    })
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            v: (0..700).filter_map(|n| Some((n, def(n)?.0))).collect(),
            pos: BTreeMap::new(),
            build: String::new(),
            ready: false,
        }
    }
}

impl Profile {
    pub fn get(&self, n: u32) -> f64 {
        self.v.get(&n).copied().unwrap_or(0.0)
    }

    pub fn on(&self, n: u32) -> bool {
        self.get(n) != 0.0
    }

    pub fn axes(&self, base: u32) -> [f64; AXES] {
        std::array::from_fn(|k| self.get(base + k as u32))
    }

    pub fn n_axes(&self) -> usize {
        if self.on(USE_A) {
            4
        } else {
            3
        }
    }

    pub fn all(&self) -> impl Iterator<Item = (u32, f64)> + '_ {
        self.v.iter().map(|(n, v)| (*n, *v))
    }

    /// GRBL error code when refused: unknown setting (3), value out of range (4).
    pub fn set(&mut self, n: u32, v: f64) -> Result<(), u32> {
        let (_, min, max, whole) = def(n).ok_or(3u32)?;
        if !v.is_finite() || v < min || v > max || (whole && v.fract() != 0.0) {
            return Err(4);
        }
        self.v.insert(n, v);
        Ok(())
    }

    /// Input `i` (`IN_PROBE`...) seen active in the raw inputs of the board.
    pub fn input(&self, i: u32, raw: u16) -> bool {
        let pin = self.get(IN_PIN + i) as u32;
        pin > 0 && (raw >> (pin - 1) & 1 == 1) != self.on(IN_LOW + i)
    }

    /// Axis `k` finds its machine zero with a switch. None on the whole machine: no homing.
    pub fn homes(&self, k: usize) -> bool {
        k < 3 && self.on(22) && self.on(IN_PIN + k as u32)
    }

    /// The settings without what belongs to one job: the work offsets.
    pub fn to_export(&self) -> String {
        let p = Self {
            pos: BTreeMap::new(),
            build: String::new(),
            ..self.clone()
        };
        p.to_text()
    }

    pub fn to_text(&self) -> String {
        let mut s = String::from("# VANADIUM NC - machine\nvanadium-mach3=1\n");
        s += &format!("ready={}\nbuild={}\n", self.ready, self.build);
        for (n, v) in &self.v {
            s += &format!("{n}={v}\n");
        }
        for (k, p) in &self.pos {
            s += &format!("{k}={},{},{},{}\n", p[0], p[1], p[2], p[3]);
        }
        s
    }

    /// A value that cannot be read or is out of range makes the whole file refused: a
    /// machine must not run on half of its settings.
    pub fn from_text(t: &str) -> Result<Self, String> {
        if !t.contains("vanadium-mach3=") {
            return Err(crate::t!(
                "ce n'est pas un fichier de machine VANADIUM (.vcnc)",
                "this is not a VANADIUM machine file (.vcnc)"
            ));
        }
        let mut p = Self::default();
        let skip = |l: &str| l.is_empty() || l.starts_with('#');
        for l in t.lines().map(str::trim).filter(|l| !skip(l)) {
            let bad = || crate::t!("ligne illisible : {l}", "unreadable line: {l}");
            let (k, v) = l.split_once('=').ok_or_else(bad)?;
            if let Ok(n) = k.parse::<u32>() {
                let v = v.trim().parse().map_err(|_| bad())?;
                p.set(n, v).map_err(|_| bad())?;
            } else if k == "ready" {
                p.ready = v == "true";
            } else if k == "build" {
                p.build = v.to_string();
            } else if k.starts_with('G') {
                let x: Vec<f64> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                p.pos
                    .insert(k.to_string(), x.try_into().map_err(|_| bad())?);
            }
        }
        Ok(p)
    }

    /// The saved profile; the default one when there is none yet.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(t) => Self::from_text(&t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Reads a Mach3 profile (.xml). The second value lists what was left out.
    pub fn from_mach3(xml: &str) -> Result<(Self, Vec<String>), String> {
        // flat file: the first <key>value</key> is the one Mach3 uses
        let num = |key: &str| -> Option<f64> {
            let at = xml.find(&format!("<{key}>"))? + key.len() + 2;
            let end = xml[at..].find(&format!("</{key}>"))?;
            xml[at..at + end].trim().parse().ok()
        };
        let int = |key: &str| num(key).unwrap_or(0.0).round() as i64;
        if !xml.contains("<profile>") || num("Steps0").is_none() {
            return Err(crate::t!(
                "ce fichier n'est pas un profil Mach3 (.xml)",
                "this file is not a Mach3 profile (.xml)"
            ));
        }
        for k in 0..AXES {
            let m = num(&format!("AxisToMotor{k}")).unwrap_or(k as f64);
            if m != k as f64 {
                return Err(crate::t!(
                    "l'axe {} est relié au moteur {m} : seulement X-0 Y-1 Z-2 A-3",
                    "axis {} is mapped to motor {m}: only X-0 Y-1 Z-2 A-3",
                    char::from(b"XYZA"[k])
                ));
            }
        }
        let mut p = Self::default();
        let mut notes = Vec::new();
        let unit = if int("Units") == 1 { 25.4 } else { 1.0 };
        let mut put = |p: &mut Self, n: u32, v: f64, what: String| {
            if p.set(n, v).is_err() {
                notes.push(crate::t!(
                    "{what} = {v} refusé, à régler",
                    "{what} = {v} refused, to be set"
                ));
            }
        };
        let (mut seek, mut masks) = (f64::MAX, [0.0; 3]);
        for k in 0..AXES as u32 {
            let u = if k < 3 { unit } else { 1.0 };
            let mut axis = |p: &mut Self, base: u32, key: String, f: f64| {
                if let Some(v) = num(&key) {
                    put(p, base + k, (v * f * 1e6).round() / 1e6, key);
                }
            };
            axis(&mut p, 100, format!("Steps{k}"), 1.0 / u);
            axis(&mut p, 110, format!("Vel{k}"), 60.0 * u);
            axis(&mut p, 120, format!("Acc{k}"), u);
            let lim = |m: &str| num(&format!("M{k}{m}")).unwrap_or(0.0) * u;
            if lim("Max") > lim("Min") {
                put(
                    &mut p,
                    130 + k,
                    lim("Max") - lim("Min"),
                    format!("M{k}Max - M{k}Min"),
                );
            }
            if k < 3 {
                let pct = num(&format!("RefSpeed{k}")).unwrap_or(20.0);
                seek = seek.min(p.get(110 + k) * pct / 100.0);
            }
            for (m, key) in ["StepNeg", "DirNeg"].iter().enumerate() {
                masks[m] += ((int(&format!("Motor{k}{key}")) != 0) as u32 * (1 << k)) as f64;
            }
            masks[2] += ((int(&format!("M{k}Neg")) != 0) as u32 * (1 << k)) as f64;
        }
        for (n, m) in [2, 3, 23].into_iter().zip(masks) {
            put(&mut p, n, m, format!("${n}"));
        }
        put(&mut p, 25, seek.round().max(1.0), "RefSpeed".into());
        put(
            &mut p,
            20,
            (int("SoftLimit") != 0) as u32 as f64,
            "SoftLimit".into(),
        );
        let pull = ["X", "Y", "Z"].map(|a| num(&format!("{a}PullOff")).unwrap_or(0.5));
        put(
            &mut p,
            27,
            pull.iter().fold(0.0f64, |a, b| a.max(*b)) * unit,
            "PullOff".into(),
        );
        let ratio = num("SpindleRatio").filter(|r| *r > 0.0).unwrap_or(1.0);
        let pulley = int("PULLEY") + 1;
        for (n, key) in [(30, "SPEED"), (31, "LSPEED")] {
            let key = format!("{key}{pulley}");
            if let Some(v) = num(&key) {
                put(&mut p, n, v / ratio, key);
            }
        }
        put(
            &mut p,
            PULSE_KHZ,
            num("PulseRates").unwrap_or(100.0),
            "PulseRates".into(),
        );
        // signals of "Ports & Pins": port 3 pin n is INn or OUTn of the board
        for i in 0..N_IN {
            let sig = match i {
                0..=3 => 3 * i + 2,
                4..=7 => 3 * (i - 4),
                8..=11 => 3 * (i - 8) + 1,
                IN_PROBE => 22,
                _ => 25,
            };
            let g = |w: &str| int(&format!("Input{sig}{w}"));
            put(
                &mut p,
                IN_LOW + i,
                (g("Neg") != 0) as u32 as f64,
                format!("Input{sig}Neg"),
            );
            if g("Active") != 0 {
                let pin = if g("Port") == 3 {
                    g("Pin") as f64
                } else {
                    -1.0
                };
                put(&mut p, IN_PIN + i, pin, format!("Input{sig}Pin"));
            }
        }
        for (i, (key, off)) in [
            ("SpinCW", "NoSpindle"),
            ("SpinCCW", "NoSpindle"),
            ("Flood", "NoFlood"),
            ("Mist", "NoFlood"),
        ]
        .into_iter()
        .enumerate()
        {
            let sig = int(key);
            let g = |w: &str| int(&format!("Output{sig}{w}"));
            if sig > 0 && int(off) == 0 && g("Active") != 0 && !(i == 1 && sig == int("SpinCW")) {
                let pin = if g("Port") == 3 {
                    g("Pin") as f64
                } else {
                    -1.0
                };
                put(&mut p, OUT_PIN + i as u32, pin, format!("Output{sig}Pin"));
            }
        }
        if int("MultiStep") != 0 {
            notes.push(crate::t!(
                "vitesses de broche sur plusieurs sorties : pas géré",
                "spindle speeds on several outputs: not handled"
            ));
        }
        let lim = |k: usize, w: &str| num(&format!("M{k}{w}")).unwrap_or(0.0);
        if (0..3).any(|k| p.homes(k) && (lim(k, "RefHome") != 0.0 || lim(k, "Max") != 0.0)) {
            notes.push(crate::t!(
                "le zéro machine de Mach3 n'est pas aux capteurs : ici il l'est, vérifie les courses",
                "the machine zero of Mach3 is not at the switches: here it is, check the travels"
            ));
        }
        // what Mach3 puts in a new profile: nobody measured it
        if (0..3).all(|k| lim(k, "Max") == 100.0 && lim(k, "Min") == -100.0) {
            notes.push(crate::t!(
                "courses jamais réglées dans Mach3 (-100 à 100 partout) : mesure la vraie course de chaque axe",
                "travels never set in Mach3 (-100 to 100 everywhere): measure the real travel of each axis"
            ));
        }
        p.ready = notes.iter().all(|n| !n.contains("Steps"));
        Ok((p, notes))
    }
}

// ---- Frames ---------------------------------------------------------------------------

pub const OUT_BYTES: usize = 27;
pub const IN_BYTES: usize = 49;
pub type Frame = [u8; OUT_BYTES];

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
pub enum Op {
    /// Stops at once, drops the buffer, disarms.
    EStop = 1,
    ClearEStop = 2,
    Outputs = 3,
    /// Program slice, opens a run.
    Slice = 4,
    /// Slice of a jog, homing or probing run.
    JogSlice = 5,
    End = 6,
    PreReset = 7,
    /// Stops at once, drops the buffer, stays armed.
    Cancel = 8,
    Positions = 9,
    StartJog = 10,
    ArmProbe = 12,
    ArmHome = 13,
    Pwm = 14,
    Configure = 15,
}

fn frame(op: Op, body: &[u8]) -> Frame {
    let mut f = [0; OUT_BYTES];
    let long = matches!(op, Op::Slice | Op::JogSlice | Op::Positions | Op::Configure);
    f[0] = if long { 3 } else { 2 };
    f[1] = op as u8;
    f[5..5 + body.len()].copy_from_slice(body);
    f
}

/// Bytes really sent: the report the board declares for this frame.
fn frame_len(f: &Frame) -> usize {
    if f[0] == 3 {
        OUT_BYTES
    } else {
        9
    }
}

fn slice_frame(op: Op, steps: [i32; AXES], outputs: u8) -> Frame {
    let mut b = [0; 21];
    for (k, s) in steps.iter().enumerate() {
        b[4 + 4 * k..8 + 4 * k].copy_from_slice(&s.to_le_bytes());
    }
    b[20] = outputs;
    frame(op, &b)
}

fn positions_frame(steps: [i32; AXES], mask: u8) -> Frame {
    let mut b = [0; 17];
    for (k, s) in steps.iter().enumerate() {
        b[4 * k..4 + 4 * k].copy_from_slice(&s.to_le_bytes());
    }
    b[16] = mask;
    frame(Op::Positions, &b)
}

fn configure_frame(p: &Profile) -> Frame {
    let mut b = [0u8; 13];
    let pin = |i: u32| p.get(IN_PIN + i) as u8;
    let low = |i: u32, bit: u8| if p.on(IN_LOW + i) { bit } else { 0 };
    for k in 0..AXES as u32 {
        let (h, pos, neg) = (k, IN_LIM_POS + k, IN_LIM_NEG + k);
        b[2 * k as usize] = pin(neg) << 4 | pin(pos);
        b[2 * k as usize + 1] = low(h, 0x40) | low(neg, 0x20) | low(pos, 0x10) | pin(h);
    }
    b[8] = pin(IN_ESTOP) << 4 | pin(IN_PROBE);
    b[9] = low(IN_ESTOP, 0x20) | low(IN_PROBE, 0x10);
    b[10] = p.get(2) as u8 | (p.get(3) as u8) << 4;
    b[11] = p.get(PULSE_KHZ) as u8;
    b[12] = SLICE_MS;
    frame(Op::Configure, &b)
}

const ST_ESTOP: u8 = 0;
const ST_READY: u8 = 1;

/// Status sent by the board about every 50 ms.
#[derive(Clone, Copy, Debug, Default)]
pub struct Report {
    pub state: u8,
    pub flags: u8,
    /// Last frame buffered (not run).
    pub ack: u16,
    pub live: [i32; AXES],
    /// Counters at the last probe contact.
    pub latch: [i32; AXES],
    pub inputs: u16,
}

impl Report {
    fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < IN_BYTES || b[0] != 1 {
            return None;
        }
        let i32_at = |i: usize| i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        Some(Self {
            state: b[1],
            flags: b[2],
            ack: u16::from_le_bytes([b[3], b[4]]),
            live: std::array::from_fn(|k| i32_at(9 + 8 * k)),
            latch: std::array::from_fn(|k| i32_at(13 + 8 * k)),
            inputs: u16::from_le_bytes([b[42], b[43]]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference machine of the protocol notes: homes X Y Z on IN3 and probe IN2, e-stop
    /// IN1; every input active low except the probe and the e-stop.
    pub fn machine() -> Profile {
        let mut p = Profile::default();
        for i in 0..12 {
            p.set(IN_LOW + i, 1.0).unwrap();
        }
        for (n, v) in [
            (600, 3.0),
            (601, 3.0),
            (602, 3.0),
            (612, 2.0),
            (613, 1.0),
            (640, 1.0),
        ] {
            p.set(n, v).unwrap();
        }
        p.ready = true;
        p
    }

    #[test]
    fn trames() {
        let f = configure_frame(&machine());
        let want = [0x00, 0x73, 0x00, 0x73, 0x00, 0x73, 0x00, 0x70, 0x12, 0x00];
        assert_eq!(f[5..15], want);
        assert_eq!(
            (f[0], f[1], f[16], f[17], frame_len(&f)),
            (3, 15, 100, 5, 27)
        );
        let s = slice_frame(Op::Slice, [1, -2, 300, 0], 1);
        assert_eq!(s[9..17], [1, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff]);
        assert_eq!((s[17], s[18], s[25], s[26]), (44, 1, 1, 0));
        assert_eq!(frame_len(&frame(Op::EStop, &[])), 9);
        let q = positions_frame([5, 0, 0, -1], 15);
        assert_eq!((q[5], q[17], q[21]), (5, 255, 15));
    }

    #[test]
    fn profil_relu_et_refuse() {
        let mut p = machine();
        p.set(100, 801.5).unwrap();
        p.pos.insert("G54".into(), [-10.5, 2.0, 0.0, 0.0]);
        p.build = "VANADIUM:MILL".into();
        assert_eq!(Profile::from_text(&p.to_text()).unwrap(), p);
        assert_eq!(p.set(100, 0.0), Err(4));
        assert_eq!(p.set(600, 1.5), Err(4));
        assert_eq!(p.set(99, 1.0), Err(3));
        assert!(Profile::from_text("vanadium-mach3=1\n100=abc").is_err());
        assert!(Profile::from_text("vanadium-mach3=1\n100=-3").is_err());
        assert!(Profile::from_text("G0 X0\nM30\n").is_err());
        let e = Profile::from_text(&p.to_export()).unwrap();
        assert!(e.pos.is_empty() && e.all().eq(p.all()));
    }

    #[test]
    fn import_xml_mach3() {
        let inp = |i: u32, pin: u32, neg: u32| {
            format!("<Input{i}Active>1</Input{i}Active><Input{i}Port>3</Input{i}Port><Input{i}Pin>{pin}</Input{i}Pin><Input{i}Neg>{neg}</Input{i}Neg>")
        };
        let axis = |k: u32, s: &str, v: &str, min: &str| {
            format!("<Steps{k}>{s}</Steps{k}><Vel{k}>{v}</Vel{k}><Acc{k}>45.</Acc{k}><M{k}Max>0.</M{k}Max><M{k}Min>{min}</M{k}Min><RefSpeed{k}>80</RefSpeed{k}><Motor{k}StepNeg>1</Motor{k}StepNeg>")
        };
        let xml = |units: u32, more: &str| {
            format!(
                "<profile><Preferences><Units>{units}</Units>{}{}{}{}{}{}{}<SpinCW>7</SpinCW><SpinCCW>7</SpinCCW><Output7Active>1</Output7Active><Output7Port>3</Output7Port><Output7Pin>1</Output7Pin><SPEED1>24000</SPEED1><SoftLimit>1</SoftLimit>{more}</Preferences></profile>",
                axis(0, "801.5", "10.", "-285."),
                axis(1, "806.5", "13.33", "-376."),
                axis(2, "803.9", "8.", "-50."),
                inp(2, 3, 1),
                inp(22, 2, 0),
                inp(25, 1, 0),
                inp(0, 4, 0),
            )
        };
        let (p, notes) = Profile::from_mach3(&xml(0, "")).unwrap();
        assert!(notes.is_empty() && p.ready, "{notes:?}");
        for (n, v) in [
            (100, 801.5),
            (110, 600.0),
            (120, 45.0),
            (130, 285.0),
            (132, 50.0),
            (25, 384.0),
            (2, 7.0),
            (20, 1.0),
            (600, 3.0),
            (620, 1.0),
            (604, 4.0),
            (612, 2.0),
            (613, 1.0),
            (640, 1.0),
            (641, 0.0),
            (30, 24000.0),
        ] {
            assert_eq!(p.get(n), v, "${n}");
        }
        // inches: steps per inch become steps per mm
        let (p, _) = Profile::from_mach3(&xml(1, "")).unwrap();
        assert!((p.get(100) - 801.5 / 25.4).abs() < 1e-5 && (p.get(130) - 7239.0).abs() < 1e-6);
        // a signal on the parallel port is not one of the board
        let lpt =
            "<Input8Active>1</Input8Active><Input8Port>1</Input8Port><Input8Pin>12</Input8Pin>";
        let (p, notes) = Profile::from_mach3(&xml(0, lpt)).unwrap();
        assert!(p.get(602) == 0.0 && notes.len() == 1, "{notes:?}");
        let map = "<AxisToMotor0>1</AxisToMotor0>";
        assert!(Profile::from_mach3(&xml(0, map)).is_err());
        assert!(Profile::from_mach3("<html></html>").is_err());
    }
}
