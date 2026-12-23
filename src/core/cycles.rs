//! Modal state tracked by the translator and emulation of drilling cycles
//! (G73, G81, G82, G83, G85, G86, G89) as G0 / G1 / G4 for GRBL 1.1.
//!
//! GRBL doesn't know canned cycles: the translator keeps the active cycle
//! (modal), R, Q, Z, P, G98/G99 and the position, to drill another hole
//! on every "X20" line until G80 or another motion code.
//! Positions kept in mm, work coordinates; generated lines in the current unit.

use super::lathe;

const MM: f64 = 25.4;
/// Plunges one cycle line may generate (pecks × L).
const MAX_PECKS: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cyc {
    G73,
    G81,
    G82,
    G83,
    G85,
    G86,
    G89,
}

impl Cyc {
    /// From code × 10 (G81 = 810).
    pub fn from10(c: i32) -> Option<Self> {
        Some(match c {
            730 => Cyc::G73,
            810 => Cyc::G81,
            820 => Cyc::G82,
            830 => Cyc::G83,
            850 => Cyc::G85,
            860 => Cyc::G86,
            890 => Cyc::G89,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Cyc::G73 => "G73",
            Cyc::G81 => "G81",
            Cyc::G82 => "G82",
            Cyc::G83 => "G83",
            Cyc::G85 => "G85",
            Cyc::G86 => "G86",
            Cyc::G89 => "G89",
        }
    }

    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Cyc::G73 => ("brise-copeaux", "chip breaking"),
            Cyc::G81 => ("perçage", "drilling"),
            Cyc::G82 => ("perçage avec temporisation", "drilling with dwell"),
            Cyc::G83 => ("débourrage", "peck drilling"),
            Cyc::G85 => ("alésage, retour en avance", "boring, feed out"),
            Cyc::G86 => ("alésage, arrêt broche", "boring, spindle stop"),
            Cyc::G89 => (
                "alésage, temporisation, retour en avance",
                "boring, dwell, feed out",
            ),
        }
    }

    fn pecks(self) -> bool {
        matches!(self, Cyc::G73 | Cyc::G83)
    }
}

/// All G codes related to cycles (× 10).
pub fn is_cycle_g(c: i32) -> bool {
    matches!(c, 730 | 800 | 810..=890 | 980 | 990) && c % 10 == 0
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cycle {
    pub kind: Cyc,
    /// R and Z: absolute (G90) or relative (G91), in mm.
    pub r: Option<f64>,
    pub z: Option<f64>,
    /// Peck, mm.
    pub q: Option<f64>,
    /// Dwell at the bottom, seconds.
    pub p: f64,
    /// Z before the first hole (mm, work coordinates), if known.
    pub initial_z: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Modal {
    pub inch: bool,
    pub abs: bool,
    pub plane: u8,
    /// Modal motion (code × 10): 0, 10, 20, 30, 800 (none), or a cycle.
    pub motion: i32,
    /// Feed, mm/min.
    pub feed: Option<f64>,
    /// Known position (mm, work coordinates).
    pub pos: [Option<f64>; 3],
    /// 3, 4 or 5.
    pub spindle: u8,
    pub s: f64,
    /// G99: return to R; otherwise G98 (initial Z).
    pub g99: bool,
    pub cycle: Option<Cycle>,
}

impl Default for Modal {
    fn default() -> Self {
        Self {
            inch: false,
            abs: true,
            plane: 17,
            motion: 0,
            feed: None,
            pos: [None; 3],
            spindle: 5,
            s: 0.0,
            g99: false,
            cycle: None,
        }
    }
}

fn get(w: &[(char, f64)], c: char) -> Option<f64> {
    w.iter().find(|(l, _)| *l == c).map(|(_, v)| *v)
}

fn gs(w: &[(char, f64)]) -> Vec<i32> {
    w.iter()
        .filter(|(c, _)| *c == 'G')
        .map(|(_, v)| (v * 10.0).round() as i32)
        .collect()
}

/// Short number: "12.5", "-0.25", "3".
pub fn num(v: f64, dec: usize) -> String {
    let mut s = format!("{v:.dec$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".into();
    }
    s
}

/// Lines generated for one hole, with Z tracking (absolute in G90, delta in G91).
struct Gen<'a> {
    m: &'a Modal,
    out: Vec<String>,
    /// Current Z (mm). In G91 without a known position: virtual frame (0 at the start).
    z: f64,
}

impl Gen<'_> {
    fn u(&self) -> f64 {
        if self.m.inch {
            MM
        } else {
            1.0
        }
    }
    /// 6 decimals: a G91 program copied as written (3 decimals lost a little of every
    /// increment, and the error added up hole after hole).
    fn n(&self, mm: f64) -> String {
        num(mm / self.u(), 6)
    }
    /// Z word to reach `target`, and the Z the controller will really be at: in G91 the
    /// increment as written, so a rounding never adds up from one move to the next.
    fn zword(&self, target: f64) -> (String, f64) {
        if self.m.abs {
            (format!("Z{}", self.n(target)), target)
        } else {
            let d = self.n(target - self.z);
            let z = self.z + d.parse::<f64>().unwrap_or(0.0) * self.u();
            (format!("Z{d}"), z)
        }
    }
    fn rapid_z(&mut self, target: f64) {
        if (target - self.z).abs() > 1e-9 {
            let (w, z) = self.zword(target);
            self.out.push(format!("G0{w}"));
            self.z = z;
        }
    }
    fn feed_z(&mut self, target: f64, f: Option<f64>) {
        let fw = f
            .map(|f| format!("F{}", num(f / self.u(), 3)))
            .unwrap_or_default();
        let (w, z) = self.zword(target);
        self.out.push(format!("G1{w}{fw}"));
        self.z = z;
    }
}

impl Modal {
    fn u(&self) -> f64 {
        if self.inch {
            MM
        } else {
            1.0
        }
    }

    pub fn cycle_active(&self) -> bool {
        self.cycle.is_some()
    }

    /// Modal words of a line (units, distances, plane, retract, F, S, M3/M4/M5).
    fn modal_words(&mut self, w: &[(char, f64)]) {
        for g in gs(w) {
            match g {
                170 => self.plane = 17,
                180 => self.plane = 18,
                190 => self.plane = 19,
                200 => self.inch = true,
                210 => self.inch = false,
                900 => self.abs = true,
                910 => self.abs = false,
                980 => self.g99 = false,
                990 => self.g99 = true,
                _ => {}
            }
        }
        if let Some(f) = get(w, 'F') {
            self.feed = Some(f * self.u());
        }
        if let Some(s) = get(w, 'S') {
            self.s = s;
        }
        for (c, v) in w {
            if *c == 'M' {
                match v.round() as i32 {
                    3 => self.spindle = 3,
                    4 => self.spindle = 4,
                    5 | 2 | 30 => self.spindle = 5,
                    _ => {}
                }
            }
        }
    }

    /// Haas threading of a lathe (#16), developed from the position known here. None: not
    /// one. A line that moves right after it must say how (the board is still in G33, or
    /// a G76 of the program is not the G0 of its last move).
    pub fn threading(&mut self, w: &[(char, f64)]) -> Option<Result<lathe::Thread, String>> {
        let explicit = gs(w)
            .iter()
            .any(|c| matches!(c, 0 | 10 | 20 | 30 | 280 | 300 | 330 | 382..=385 | 530 | 800..=890));
        let thread = lathe::threading(w);
        let moves = w.iter().any(|(c, _)| matches!(c, 'X' | 'Y' | 'Z'));
        if matches!(self.motion, 320 | 760) && moves && !explicit && (!thread || self.motion == 320)
        {
            return Some(Err(t!(
                "écrire G0 ou G1 sur le mouvement qui suit un filetage (un G32 par filet)",
                "write G0 or G1 on the move after a threading (one G32 per thread)"
            )));
        }
        if !thread {
            return None;
        }
        let r = lathe::develop(w, self);
        if let Ok(t) = &r {
            (self.pos[0], self.pos[2]) = (Some(t.end[0]), Some(t.end[1]));
        }
        self.motion = if gs(w).contains(&320) { 320 } else { 760 };
        Some(r)
    }

    /// Tracks a line sent as is (position, modal motion).
    fn track_native(&mut self, w: &[(char, f64)]) {
        let g = gs(w);
        let u = self.u();
        let axes = |w: &[(char, f64)]| [get(w, 'X'), get(w, 'Y'), get(w, 'Z')];
        if g.iter().any(|c| {
            matches!(
                c,
                280 | 281
                    | 300
                    | 301
                    | 540
                    | 550
                    | 560
                    | 570
                    | 580
                    | 590
                    | 591
                    | 592
                    | 593
                    | 921
                    | 922
            )
        }) {
            self.pos = [None; 3];
            return;
        }
        if g.contains(&431) || g.contains(&490) {
            self.pos[2] = None;
        }
        if g.contains(&920) || (g.contains(&100) && get(w, 'L') == Some(20.0)) {
            // G92 / G10 L20: the current position becomes the given value
            for (k, v) in axes(w).into_iter().enumerate() {
                if let Some(v) = v {
                    self.pos[k] = Some(v * u);
                }
            }
            return;
        }
        if g.contains(&100) {
            self.pos = [None; 3];
            return;
        }
        for c in &g {
            if matches!(c, 0 | 10 | 20 | 30 | 800) {
                self.motion = *c;
            }
        }
        let probe = g.iter().any(|c| (382..=385).contains(c));
        let g53 = g.contains(&530);
        let moves = probe || g53 || matches!(self.motion, 0 | 10 | 20 | 30);
        if !moves {
            return;
        }
        for (k, v) in axes(w).into_iter().enumerate() {
            if let Some(v) = v {
                self.pos[k] = if probe || g53 {
                    None
                } else if self.abs {
                    Some(v * u)
                } else {
                    self.pos[k].map(|p| p + v * u)
                };
            }
        }
    }

    /// One program line. `emulate`: generate the cycles (otherwise the controller
    /// runs them and we only track the state).
    /// Ok(Some(lines)): generated lines; Ok(None): line sent as is.
    // self.u() is read before the cycle is borrowed mutably (hence is_some + unwrap)
    #[allow(clippy::unnecessary_unwrap)]
    pub fn line(
        &mut self,
        w: &[(char, f64)],
        text: &str,
        emulate: bool,
    ) -> Result<Option<Vec<String>>, String> {
        self.modal_words(w);
        let g = gs(w);
        let new_cyc = g.iter().find_map(|c| Cyc::from10(*c));
        let g80 = g.contains(&800);
        let other_motion = g
            .iter()
            .any(|c| matches!(c, 0 | 10 | 20 | 30 | 382 | 383 | 384 | 385));
        let has_axis = w
            .iter()
            .any(|(c, _)| matches!(c, 'X' | 'Y' | 'Z' | 'R' | 'Q' | 'P' | 'L'));

        if let Some(k) = new_cyc {
            let prev = self.cycle.take();
            let keep = |f: fn(&Cycle) -> Option<f64>| prev.as_ref().and_then(f);
            self.cycle = Some(Cycle {
                kind: k,
                r: get(w, 'R').map(|v| v * self.u()).or(keep(|c| c.r)),
                z: get(w, 'Z').map(|v| v * self.u()).or(keep(|c| c.z)),
                q: get(w, 'Q').map(|v| v * self.u()).or(keep(|c| c.q)),
                p: get(w, 'P').or(prev.as_ref().map(|c| c.p)).unwrap_or(0.0),
                // Initial Z: the one before the first hole of the cycle
                initial_z: prev.as_ref().map_or(self.pos[2], |c| c.initial_z),
            });
            self.motion = (k.name()[1..].parse::<i32>().unwrap_or(81)) * 10;
        } else if self.cycle.is_some() && !g80 && !other_motion && has_axis {
            let u = self.u();
            let c = self.cycle.as_mut().unwrap();
            if let Some(v) = get(w, 'R') {
                c.r = Some(v * u);
            }
            if let Some(v) = get(w, 'Z') {
                c.z = Some(v * u);
            }
            if let Some(v) = get(w, 'Q') {
                c.q = Some(v * u);
            }
            if let Some(v) = get(w, 'P') {
                c.p = v;
            }
        } else {
            if g80 || other_motion {
                self.cycle = None;
            }
            // G80, G98, G99: nothing to send for them (GRBL refuses G98 / G99: error:20);
            // the rest of the line goes as is
            let retract = g.iter().any(|c| matches!(c, 980 | 990));
            if (g80 || retract) && emulate {
                self.track_native(w);
                if g80 {
                    self.motion = 800;
                }
                let rest = strip(text, w, |c, v| c == 'G' && matches!(v, 800 | 980 | 990));
                return Ok(Some(if rest.is_empty() { vec![] } else { vec![rest] }));
            }
            self.track_native(w);
            return Ok(None);
        }

        // --- one or more holes
        let res = self.holes(w, text);
        match res {
            Ok(lines) => Ok(emulate.then_some(lines)),
            Err(e) if emulate => Err(e),
            Err(_) => {
                self.pos = [None; 3];
                Ok(None)
            }
        }
    }

    /// Lines for the current cycle line: words not related to the cycle, then the holes.
    fn holes(&mut self, w: &[(char, f64)], text: &str) -> Result<Vec<String>, String> {
        let c = self.cycle.clone().expect("cycle actif");
        let k = c.kind;
        let en = crate::i18n::en();
        let e = |fr: &str, eng: &str| format!("{} : {}", k.name(), if en { eng } else { fr });
        if self.plane != 17 {
            return Err(e(
                &format!(
                    "plan G{} actif : cycles de perçage en G17 seulement",
                    self.plane
                ),
                &format!("plane G{} active: drilling cycles in G17 only", self.plane),
            ));
        }
        // L0, like Haas / Fanuc: the cycle is stored (R, Z, Q, P, F), no hole and no move
        // on this line; the next X / Y lines drill (vérifs 2026-12-04: it drilled one)
        if let Some(l) = get(w, 'L').map(f64::round) {
            if l < 0.0 {
                return Err(e("L négatif", "negative L"));
            }
            if l == 0.0 {
                let rest = strip(text, w, |c, v| {
                    (c == 'G' && is_cycle_g(v))
                        || matches!(c, 'X' | 'Y' | 'Z' | 'R' | 'Q' | 'P' | 'L' | 'F' | 'N')
                });
                return Ok(if rest.is_empty() { vec![] } else { vec![rest] });
            }
        }
        let Some(f) = self.feed else {
            return Err(e("avance F non définie", "feed F not set"));
        };
        let Some(r) = c.r else {
            return Err(e("plan de retrait R non défini", "retract plane R not set"));
        };
        let Some(z) = c.z else {
            return Err(e("profondeur Z non définie", "depth Z not set"));
        };
        if k.pecks() && !c.q.is_some_and(|q| q > 0.0) {
            return Err(e("Q (palier) absent ou nul", "Q (peck) missing or zero"));
        }
        let u = self.u();
        let reps = get(w, 'L').map_or(1, |l| l.round().max(1.0) as usize);
        let clear = if self.inch { 0.010 * MM } else { 0.25 };

        // Start Z: known, or virtual frame (only useful in G91)
        let z_known = self.pos[2].is_some();
        let z0 = self.pos[2].unwrap_or(0.0);
        let (r_abs, bottom) = if self.abs {
            (r, z)
        } else {
            (z0 + r, z0 + r + z)
        };
        if bottom >= r_abs - 1e-9 {
            return Err(e("Z doit être sous R", "Z must be below R"));
        }
        // a typo (Q0.000006, L100000) would make millions of lines: memory full, crash
        let pecks = match (k.pecks(), c.q) {
            (true, Some(q)) => ((r_abs - bottom) / q).ceil(),
            _ => 1.0,
        };
        if pecks * reps as f64 > MAX_PECKS {
            return Err(e(
                &format!(
                    "{} descentes à générer (Q trop petit ou L trop grand, maximum {})",
                    num(pecks * reps as f64, 0),
                    MAX_PECKS
                ),
                &format!(
                    "{} plunges to generate (Q too small or L too large, maximum {})",
                    num(pecks * reps as f64, 0),
                    MAX_PECKS
                ),
            ));
        }
        let initial = if self.abs {
            c.initial_z
        } else {
            Some(c.initial_z.unwrap_or(z0))
        };
        let ret = if self.g99 {
            r_abs
        } else {
            initial.map_or(r_abs, |i| i.max(r_abs))
        };

        let mut g = Gen {
            m: self,
            out: vec![],
            z: z0,
        };
        // words of the line that are not part of the cycle (M3, S, T, M8...)
        let rest = strip(text, w, |c, v| {
            (c == 'G' && is_cycle_g(v))
                || matches!(c, 'X' | 'Y' | 'Z' | 'R' | 'Q' | 'P' | 'L' | 'F' | 'N')
        });
        if !rest.is_empty() {
            g.out.push(rest);
        }
        let (xw, yw) = (get(w, 'X'), get(w, 'Y'));
        for _ in 0..reps {
            // 1) below R: go up to R first (unknown Z in G90: we go there for safety)
            if !z_known && self.abs {
                let (w, z) = g.zword(r_abs);
                g.out.push(format!("G0{w}"));
                g.z = z;
            } else if g.z < r_abs - 1e-9 {
                g.rapid_z(r_abs);
            }
            // 2) rapid in XY over the hole
            let mut xy = String::new();
            if let Some(x) = xw {
                xy += &format!("X{}", g.n(x * u));
            }
            if let Some(y) = yw {
                xy += &format!("Y{}", g.n(y * u));
            }
            if !xy.is_empty() {
                g.out.push(format!("G0{xy}"));
            }
            // 3) rapid down to R
            g.rapid_z(r_abs);
            // 4) the cycle
            match k {
                Cyc::G81 | Cyc::G82 => {
                    g.feed_z(bottom, Some(f));
                    if k == Cyc::G82 && c.p > 0.0 {
                        g.out.push(format!("G4P{}", num(c.p, 3)));
                    }
                    g.rapid_z(ret);
                }
                Cyc::G83 | Cyc::G73 => {
                    let q = c.q.unwrap_or(1.0);
                    let mut depth = r_abs;
                    let mut first = true;
                    loop {
                        let next = (depth - q).max(bottom);
                        if !first {
                            if k == Cyc::G83 {
                                g.rapid_z(r_abs);
                            }
                            // rapid back to the previous depth, minus the clearance
                            g.rapid_z(depth + clear);
                        }
                        g.feed_z(next, first.then_some(f));
                        first = false;
                        depth = next;
                        if depth <= bottom + 1e-9 {
                            break;
                        }
                    }
                    g.rapid_z(ret);
                }
                Cyc::G85 | Cyc::G89 => {
                    g.feed_z(bottom, Some(f));
                    if k == Cyc::G89 && c.p > 0.0 {
                        g.out.push(format!("G4P{}", num(c.p, 3)));
                    }
                    g.feed_z(r_abs, None);
                    g.rapid_z(ret);
                }
                Cyc::G86 => {
                    g.feed_z(bottom, Some(f));
                    g.out.push("M5".into());
                    g.rapid_z(ret);
                    if matches!(self.spindle, 3 | 4) {
                        g.out.push(format!("M{}S{}", self.spindle, num(self.s, 1)));
                    }
                }
            }
        }
        let (out, zend) = (g.out, g.z);
        // position after the hole(s)
        for (k, v) in [xw, yw].into_iter().enumerate() {
            if let Some(v) = v {
                self.pos[k] = if self.abs {
                    Some(v * u)
                } else {
                    self.pos[k].map(|p| p + v * u * reps as f64)
                };
            }
        }
        self.pos[2] = (z_known || self.abs).then_some(zend);
        if let Some(cy) = self.cycle.as_mut() {
            cy.initial_z = initial;
        }
        Ok(out)
    }
}

/// Text of the line without some words.
fn strip(text: &str, _w: &[(char, f64)], drop: impl Fn(char, i32) -> bool) -> String {
    let mut out = String::new();
    for (c, v, a, b) in crate::gcode::tokens(text) {
        if !drop(c, (v * 10.0).round() as i32) {
            out += &text[a..b];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::core::translate::{Expansion, Mode, Translator};
    use crate::core::Capabilities;
    use crate::link::Transport;
    use crate::sim::Sim;
    use std::time::{Duration, Instant};

    /// Translates the whole program; one Expansion per source line.
    fn run(prog: &[&str]) -> Vec<Expansion> {
        let mut t = Translator::new(Capabilities::default());
        prog.iter()
            .enumerate()
            .map(|(i, l)| {
                t.translate(i, l)
                    .unwrap_or_else(|p| panic!("ligne {i} : {}", p.reason))
            })
            .collect()
    }

    fn lines(e: &Expansion) -> Vec<&str> {
        e.lines.iter().map(String::as_str).collect()
    }

    /// Feeds the generated lines to the GRBL 1.1 simulator: no error, ends idle.
    fn on_sim(ex: &[Expansion]) {
        let mut s = Sim::new();
        let mut all = String::from("$X\n");
        for e in ex {
            for l in &e.lines {
                assert!(l.len() < 80, "ligne trop longue : {l}");
                all += l;
                all += "\n";
            }
        }
        s.send(all.as_bytes()).unwrap();
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let n = s.recv(&mut buf).unwrap();
            out.extend_from_slice(&buf[..n]);
            s.send(b"?").unwrap();
            let o = String::from_utf8_lossy(&out);
            let done = o.matches("ok").count() > ex.iter().map(|e| e.lines.len()).sum::<usize>();
            let idle = o.rsplit('<').next().is_some_and(|l| l.starts_with("Idle"));
            if (done && idle) || o.contains("error") || Instant::now() > end {
                break;
            }
        }
        let o = String::from_utf8_lossy(&out);
        assert!(!o.contains("error"), "{o}");
    }

    const HEAD: [&str; 2] = ["G21G90G17", "G0X0Y0Z10"];

    fn hole(cycle: &str) -> Vec<Expansion> {
        let mut p: Vec<&str> = HEAD.to_vec();
        p.push(cycle);
        let ex = run(&p);
        on_sim(&ex);
        ex
    }

    #[test]
    fn g81_g98_et_g99() {
        let ex = hole("G98G81X10Y5Z-5R2F100");
        assert_eq!(ex[2].mode, Mode::Emulated);
        assert_eq!(lines(&ex[2]), ["G0X10Y5", "G0Z2", "G1Z-5F100", "G0Z10"]);
        assert!(ex[2].description.starts_with("G81"));
        let ex = hole("G99G81X10Y5Z-5R2F100");
        assert_eq!(
            lines(&ex[2]),
            ["G0X10Y5", "G0Z2", "G1Z-5F100", "G0Z2"],
            "G99 : retour à R"
        );
    }

    #[test]
    fn g82_temporisation() {
        assert_eq!(
            lines(&hole("G82X10Y5Z-5R2P0.5F100")[2]),
            ["G0X10Y5", "G0Z2", "G1Z-5F100", "G4P0.5", "G0Z10"]
        );
        assert_eq!(
            lines(&hole("G99G82X10Y5Z-5R2P0.5F100")[2]),
            ["G0X10Y5", "G0Z2", "G1Z-5F100", "G4P0.5", "G0Z2"]
        );
    }

    #[test]
    fn g83_debourrage_dernier_palier_plus_court() {
        // 7 mm from R to Z, Q2: pecks 2, 2, 2, then 1
        let ex = hole("G83X10Y5Z-5R2Q2F100");
        assert_eq!(
            lines(&ex[2]),
            [
                "G0X10Y5", "G0Z2", "G1Z0F100", "G0Z2", "G0Z0.25", "G1Z-2", "G0Z2", "G0Z-1.75",
                "G1Z-4", "G0Z2", "G0Z-3.75", "G1Z-5", "G0Z10"
            ]
        );
        let ex = hole("G99G83X10Y5Z-5R2Q2F100");
        assert_eq!(lines(&ex[2]).last(), Some(&"G0Z2"), "G99 : retour à R");
        assert_eq!(lines(&ex[2]).len(), 13);
        assert_eq!(lines(&ex[2])[11], "G1Z-5");
    }

    #[test]
    fn g73_brise_copeaux() {
        assert_eq!(
            lines(&hole("G73X10Y5Z-5R2Q2F100")[2]),
            [
                "G0X10Y5", "G0Z2", "G1Z0F100", "G0Z0.25", "G1Z-2", "G0Z-1.75", "G1Z-4", "G0Z-3.75",
                "G1Z-5", "G0Z10"
            ]
        );
        assert_eq!(
            lines(&hole("G99G73X10Y5Z-5R2Q2F100")[2]).last(),
            Some(&"G0Z2")
        );
    }

    #[test]
    fn g85_g89_retour_en_avance() {
        assert_eq!(
            lines(&hole("G85X10Y5Z-5R2F100")[2]),
            ["G0X10Y5", "G0Z2", "G1Z-5F100", "G1Z2", "G0Z10"]
        );
        assert_eq!(
            lines(&hole("G99G85X10Y5Z-5R2F100")[2]),
            ["G0X10Y5", "G0Z2", "G1Z-5F100", "G1Z2"]
        );
        assert_eq!(
            lines(&hole("G89X10Y5Z-5R2P1F100")[2]),
            ["G0X10Y5", "G0Z2", "G1Z-5F100", "G4P1", "G1Z2", "G0Z10"]
        );
        assert_eq!(
            lines(&hole("G99G89X10Y5Z-5R2P1F100")[2]),
            ["G0X10Y5", "G0Z2", "G1Z-5F100", "G4P1", "G1Z2"]
        );
    }

    #[test]
    fn g86_arret_et_remise_en_marche_broche() {
        let p = [
            "G21G90G17",
            "M4S1200",
            "G0X0Y0Z10",
            "G86X10Y5Z-5R2F100",
            "G99X20",
        ];
        let ex = run(&p);
        on_sim(&ex);
        assert_eq!(
            lines(&ex[3]),
            ["G0X10Y5", "G0Z2", "G1Z-5F100", "M5", "G0Z10", "M4S1200"]
        );
        // G99 on the modal line: return to R; same direction and same S
        assert_eq!(
            lines(&ex[4]),
            ["G0X20", "G0Z2", "G1Z-5F100", "M5", "G0Z2", "M4S1200"]
        );
    }

    #[test]
    fn cycle_modal_trois_trous_puis_g80() {
        let p = [
            "G21G90G17",
            "G0X0Y0Z10",
            "G99G83X10Y0Z-5R2Q3F100",
            "X20",
            "X30",
            "G80",
            "G0Z10",
        ];
        let ex = run(&p);
        on_sim(&ex);
        assert_eq!(lines(&ex[2])[..3], ["G0X10Y0", "G0Z2", "G1Z-1F100"]);
        // each hole: its own Expansion, attached to its source line
        assert_eq!((ex[3].source, ex[4].source), (3, 4));
        assert_eq!(ex[3].mode, Mode::Emulated);
        assert_eq!(
            lines(&ex[3]),
            [
                "G0X20",
                "G1Z-1F100",
                "G0Z2",
                "G0Z-0.75",
                "G1Z-4",
                "G0Z2",
                "G0Z-3.75",
                "G1Z-5",
                "G0Z2"
            ]
        );
        assert_eq!(lines(&ex[4])[0], "G0X30");
        assert!(ex[5].lines.is_empty(), "G80 : rien n'est envoyé");
        assert_eq!((ex[6].mode, lines(&ex[6])), (Mode::Native, vec!["G0Z10"]));
    }

    #[test]
    fn g91_avec_l3() {
        let p = ["G21G90G17", "G0X0Y0Z10", "G91G81X10Z-5R-8L3F100", "G90G80"];
        let ex = run(&p);
        on_sim(&ex);
        // R-8 from Z10: R at Z2; Z-5 below R: bottom at Z-3; G98: return to Z10 (+13)
        let h = ["G0X10", "G0Z-8", "G1Z-5F100", "G0Z13"];
        let mut want = vec!["G91"];
        for _ in 0..3 {
            want.extend(h);
        }
        assert_eq!(lines(&ex[2]), want);
        assert_eq!(lines(&ex[3]), ["G90"]);
    }

    #[test]
    fn g20_et_g21_degagement() {
        let ex = run(&["G20G90G17", "G0X0Y0Z0.5", "G83X1Y1Z-0.3R0.1Q0.15F10"]);
        on_sim(&ex);
        assert_eq!(
            lines(&ex[2]),
            [
                "G0X1Y1",
                "G0Z0.1",
                "G1Z-0.05F10",
                "G0Z0.1",
                "G0Z-0.04",
                "G1Z-0.2",
                "G0Z0.1",
                "G0Z-0.19",
                "G1Z-0.3",
                "G0Z0.5"
            ]
        );
        let ex = run(&["G21G90G17", "G0X0Y0Z5", "G83X1Y1Z-3R1Q1.5F200"]);
        assert_eq!(lines(&ex[2])[4], "G0Z-0.25", "0,25 mm en G21");
    }

    #[test]
    fn erreurs_claires() {
        let t = Translator::new(Capabilities::default());
        let pb = |p: &[&str]| {
            t.check(p)
                .into_iter()
                .map(|p| (p.line, p.reason))
                .collect::<Vec<_>>()
        };
        let r = pb(&["G0Z10", "G81X0Y0Z5R2F100"]);
        assert!(
            r.len() == 1 && r[0].1.contains("Z doit être sous R"),
            "{r:?}"
        );
        let r = pb(&["G0Z10", "G83X0Y0Z-5R2F100"]);
        assert!(r[0].1.contains("Q (palier) absent ou nul"), "{r:?}");
        let r = pb(&["G0Z10", "G83X0Y0Z-5R2Q0F100"]);
        assert!(r[0].1.contains("Q (palier) absent ou nul"), "{r:?}");
        let r = pb(&["G18", "G0Z10", "G81X0Y0Z-5R2F100"]);
        assert!(r[0].1.contains("G17 seulement"), "{r:?}");
        let r = pb(&["G0Z10", "G81X0Y0Z-5R2"]);
        assert!(r[0].1.contains("F non définie"), "{r:?}");
        let r = pb(&["G0Z10", "G84X0Y0Z-5R2F100"]);
        assert!(
            r[0].1.contains("taraudage : nécessite synchro broche"),
            "{r:?}"
        );
        // correct program: nothing
        assert!(pb(&["G0Z10", "G99G83X10Y0Z-5R2Q3F100", "X20", "G80", "M30"]).is_empty());
    }

    #[test]
    fn faux_grblhal_ligne_telle_quelle() {
        let hal = Capabilities::from_lines([
            "[OPT:VNMSL,35,1024,3,0]",
            "[NEWOPT:ENUMS,RT+,HOME,TC]",
            "[FIRMWARE:grblHAL]",
        ]);
        let mut t = Translator::new(hal);
        let p = ["G0X0Y0Z10", "G99G83X10Y0Z-5R2Q3F100", "X20", "G80"];
        assert!(t.check(&p).is_empty());
        let ex: Vec<Expansion> = p
            .iter()
            .enumerate()
            .map(|(i, l)| t.translate(i, l).unwrap())
            .collect();
        for (e, l) in ex.iter().zip(p) {
            assert_eq!((e.mode, lines(e)), (Mode::Native, vec![l]));
        }
        assert!(ex[1].description.starts_with("G83"));
    }

    #[test]
    fn reprise_sur_une_ligne_de_trou() {
        let p = [
            "G21G90G17",
            "G0X0Y0Z10",
            "G99G83X10Y0Z-5R2Q3F100",
            "X20",
            "X30",
            "G80",
        ];
        // state rebuilt from the start, machine raised to Z50 by the preamble
        let mut t = Translator::new(Capabilities::default());
        t.replay(&p[..3]);
        t.set_pos([10.0, 0.0, 50.0]);
        let e = t.translate(3, p[3]).unwrap();
        assert_eq!(
            lines(&e)[..3],
            ["G0X20", "G0Z2", "G1Z-1F100"],
            "trou refait au complet"
        );
        assert_eq!(t.expansion_at(&p, 4).unwrap().unwrap().lines[0], "G0X30");
    }

    /// Vérifs 2026-12-04: in G91 the hole lines are written as the program gives them (6
    /// decimals), and Z follows what was written: no rounding adds up hole after hole.
    #[test]
    fn g91_sans_derive() {
        let mut t = Translator::new(Capabilities::default());
        let prog = [
            "G21G90G17",
            "G0X0Y0Z10",
            "G91",
            "G81X1.23456R-2.00003Z-1.00007F100L200",
        ];
        let mut out = vec![];
        for (i, l) in prog.iter().enumerate() {
            out.extend(t.translate(i, l).unwrap().lines);
        }
        let (mut x, mut z) = (0.0f64, 10.0f64);
        for l in out.iter().skip(2) {
            for (c, v) in crate::gcode::words(l) {
                match c {
                    'X' => x += v,
                    'Z' => z += v,
                    _ => {}
                }
            }
        }
        assert!((x - 200.0 * 1.23456).abs() < 1e-6, "x {x}");
        // G98: back to the initial Z (10) after every hole
        assert!((z - 10.0).abs() < 1e-6, "z {z}");
    }

    /// Vérifs 2026-12-04: L0 (Haas / Fanuc) stores the cycle, no hole and no move on its
    /// line; the next X line drills with it.
    #[test]
    fn l0_sans_trou() {
        let ex = run(&["G21G90G17", "G0X0Y0Z10", "G81X10Y5Z-5R2F100L0M8", "X20"]);
        assert_eq!(lines(&ex[2]), vec!["M8"], "L0: nothing but the other words");
        assert_eq!(
            lines(&ex[3]),
            vec!["G0X20", "G0Z2", "G1Z-5F100", "G0Z10"],
            "the hole of the next line"
        );
        let t = Translator::new(Capabilities::default());
        let p = ["G21G90", "G0Z10", "G81X10Y5Z-5R2F100L-2"];
        let probs = t.check(&p);
        assert!(probs.iter().any(|q| q.reason.contains("L")), "{probs:?}");
    }

    /// Vérifs 2026-12-04: a peck Q far too small (Q0.000006) made millions of lines: the
    /// software ran out of memory. Refused with a reason.
    #[test]
    fn q_minuscule_refuse() {
        let t = Translator::new(Capabilities::default());
        let p = ["G21G90", "G0X0Y0Z10", "G83X0Y0Z-50R2Q0.000006F100"];
        let probs = t.check(&p);
        assert!(
            probs
                .iter()
                .any(|q| q.line == 2 && q.reason.contains("Q trop petit")),
            "{probs:?}"
        );
        let p = ["G21G90", "G0X0Y0Z10", "G91G81X1Z-5R-2F100L1000000"];
        assert!(!t.check(&p).is_empty());
    }

    /// Vérifs 2026-12-04: G98 / G99 alone (or with G80) are not sent: GRBL answers error:20.
    #[test]
    fn g98_g99_pas_envoyes() {
        let ex = run(&["G21G90", "G0X0Y0Z10", "G99", "G80G98", "G98G0X5"]);
        assert!(
            lines(&ex[2]).is_empty() && lines(&ex[3]).is_empty(),
            "{ex:?}"
        );
        assert_eq!(lines(&ex[4]), vec!["G0X5"]);
        on_sim(&ex);
    }
}
