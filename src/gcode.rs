//! G-code tools: line cleanup, words, toolpath analysis
//! (graphic, extent, estimated time) and program restart preamble.

use crate::i18n::tr;
use std::f64::consts::TAU;

/// Sync line: GRBL only answers "ok" to a G4 once
/// all previous moves are finished.
pub const SYNC: &str = "G4P0.01";

/// Removes comments ( ... ) and ; ..., spaces, and converts to upper case.
/// Keeps the block delete "/" at the start of the line.
/// A G47 line (#26) keeps its parentheses as they are: they hold the text to engrave.
pub fn clean_line(l: &str) -> String {
    let out = clean_with(l, false);
    if words(&out)
        .iter()
        .any(|(c, v)| *c == 'G' && (v * 10.0).round() as i32 == 470)
    {
        return clean_with(l, true);
    }
    out
}

fn clean_with(l: &str, keep_text: bool) -> String {
    let mut out = String::new();
    let mut paren = false;
    for c in l.chars() {
        match c {
            '(' if !paren => {
                paren = true;
                if keep_text {
                    out.push(c);
                }
            }
            ')' if paren => {
                paren = false;
                if keep_text {
                    out.push(c);
                }
            }
            c if paren && keep_text => out.push(c),
            ';' if !paren => break,
            '%' => {}
            c if paren || c.is_whitespace() => {}
            c => out.push(c.to_ascii_uppercase()),
        }
    }
    out
}

/// Cleaned line without its `( … )` parts (the G47 text).
pub fn code_part(cl: &str) -> String {
    let mut out = String::new();
    let mut paren = false;
    for c in cl.chars() {
        match c {
            '(' => paren = true,
            ')' => paren = false,
            c if !paren => out.push(c),
            _ => {}
        }
    }
    out
}

/// Words of a cleaned line: (letter, value, start, end) in bytes. `( … )` is skipped.
pub fn tokens(line: &str) -> Vec<(char, f64, usize, usize)> {
    let b = line.as_bytes();
    let mut v = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'(' {
            while i < b.len() && b[i] != b')' {
                i += 1;
            }
            i += 1;
        } else if b[i].is_ascii_alphabetic() {
            let mut j = i + 1;
            while j < b.len()
                && (b[j].is_ascii_digit() || b[j] == b'.' || b[j] == b'-' || b[j] == b'+')
            {
                j += 1;
            }
            if let Ok(n) = line[i + 1..j].parse::<f64>() {
                v.push(((b[i] as char).to_ascii_uppercase(), n, i, j));
            }
            i = j;
        } else {
            i += 1;
        }
    }
    v
}

/// Words of a code part (no `( … )`) whose value is missing or unreadable ("X", "Y1.2.3",
/// "GOTO"): `tokens` drops them, so they must be refused before anything is sent.
pub fn bad_words(code: &str) -> Vec<String> {
    let b = code.as_bytes();
    let mut v = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_alphabetic() {
            let mut j = i + 1;
            while j < b.len()
                && (b[j].is_ascii_digit() || b[j] == b'.' || b[j] == b'-' || b[j] == b'+')
            {
                j += 1;
            }
            if code[i + 1..j].parse::<f64>().is_err() {
                v.push(code[i..j].to_string());
            }
            i = j;
        } else {
            i += 1;
        }
    }
    v
}

/// First line that ends the program (M30 or M2, not on a "/" line): the sender stops
/// there, like a Haas control, and the lines after it are neither sent nor checked.
pub fn end_line<S: AsRef<str>>(lines: &[S]) -> Option<usize> {
    lines.iter().position(|l| {
        let cl = clean_line(l.as_ref());
        !cl.starts_with('/') && !cl.starts_with('$') && (has_m(&cl, 30.0) || has_m(&cl, 2.0))
    })
}

pub fn words(line: &str) -> Vec<(char, f64)> {
    tokens(line)
        .into_iter()
        .map(|(c, v, _, _)| (c, v))
        .collect()
}

pub fn has_m(line: &str, n: f64) -> bool {
    !line.starts_with('$')
        && words(line)
            .iter()
            .any(|(c, v)| *c == 'M' && (*v - n).abs() < 1e-6)
}

pub fn remove_m(line: &str, n: f64) -> String {
    let mut out = String::new();
    let mut last = 0;
    for (c, v, s, e) in tokens(line) {
        if c == 'M' && (v - n).abs() < 1e-6 {
            out.push_str(&line[last..s]);
            last = e;
        }
    }
    out.push_str(&line[last..]);
    out
}

pub fn t_word(line: &str) -> Option<u32> {
    if line.starts_with('$') {
        return None;
    }
    words(line)
        .iter()
        .find(|(c, _)| *c == 'T')
        .map(|(_, v)| *v as u32)
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

// ---------------------------------------------------------------------------
// Toolpath analysis
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Seg {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub rapid: bool,
    pub line: u32,
    /// Programmed feed (mm/min), 0 for rapids.
    pub feed: f32,
}

/// Controller kinematics ($110-$112 max speeds mm/min, $120-$122 accelerations
/// mm/s², $11 junction deviation mm): estimated time like the GRBL planner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kin {
    pub vmax: [f64; 3],
    pub accel: [f64; 3],
    pub junction: f64,
}

/// Analysis result. Coordinates in mm, in the program's work coordinates.
#[derive(Default)]
pub struct Analysis {
    pub segs: Vec<Seg>,
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub has_motion: bool,
    /// Cumulative time (s) at the end of each line.
    pub time_end: Vec<f64>,
    pub total: f64,
    pub has_g53: bool,
    pub has_m6: bool,
    pub tools: Vec<u32>,
    /// Dwells (line, seconds): full stop.
    pub dwells: Vec<(usize, f64)>,
    /// The time accounts for the controller acceleration.
    pub with_accel: bool,
    /// A, B, C after each line that moves them (line, values in degrees; None =
    /// not set yet). Empty: the program has no rotary axis.
    pub rot_at: Vec<(usize, [Option<f64>; 3])>,
    /// Range of the moves in each work offset (travel check).
    pub boxes: Vec<WcsBox>,
    /// Axes given since the last change of work offset: the others keep their machine
    /// position, unknown in the new offset.
    given: [bool; 3],
}

/// Moves made in one work offset (mm). `min > max`: axis not moved in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WcsBox {
    /// G code × 10 (540 = G54, 591 = G59.1), None: the one active at the start.
    pub wcs: Option<i32>,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl WcsBox {
    fn new(wcs: Option<i32>) -> Self {
        Self {
            wcs,
            min: [f64::MAX; 3],
            max: [f64::MIN; 3],
        }
    }
}

impl Analysis {
    /// G54 to G59.3 met: the next moves go in its box (always the last one).
    fn set_wcs(&mut self, g: i32) {
        if self.boxes.last().is_some_and(|b| b.wcs == Some(g)) {
            return;
        }
        let b = match self.boxes.iter().position(|b| b.wcs == Some(g)) {
            Some(i) => self.boxes.remove(i),
            None => WcsBox::new(Some(g)),
        };
        self.boxes.push(b);
        self.given = [false; 3];
    }

    /// A, B, C in effect at line `n` (after it), degrees.
    pub fn rot_of(&self, n: usize) -> [Option<f64>; 3] {
        match self.rot_at.partition_point(|(l, _)| *l <= n) {
            0 => [None; 3],
            i => self.rot_at[i - 1].1,
        }
    }
}

impl Analysis {
    fn push(&mut self, a: [f64; 3], b: [f64; 3], rapid: bool, line: usize, feed: f64) {
        for k in 0..3 {
            self.min[k] = self.min[k].min(a[k]).min(b[k]);
            self.max[k] = self.max[k].max(a[k]).max(b[k]);
        }
        if let Some(x) = self.boxes.last_mut() {
            for k in (0..3).filter(|k| self.given[*k]) {
                // the start point is the end of the move before, already counted, except
                // the first one of the program
                let a = if x.wcs.is_none() { a[k] } else { b[k] };
                x.min[k] = x.min[k].min(a).min(b[k]);
                x.max[k] = x.max[k].max(a).max(b[k]);
            }
        }
        self.has_motion = true;
        self.segs.push(Seg {
            a: a.map(|v| v as f32),
            b: b.map(|v| v as f32),
            rapid,
            line: line as u32,
            feed: if rapid { 0.0 } else { feed as f32 },
        });
    }
}

/// Points of an arc (G2/G3), from the start (excluded) to the end (included).
pub fn arc(
    start: [f64; 3],
    end: [f64; 3],
    ijk: [Option<f64>; 3],
    r: Option<f64>,
    cw: bool,
    plane: i32,
) -> Vec<[f64; 3]> {
    let (a0, a1, al) = match plane {
        18 => (2, 0, 1),
        19 => (1, 2, 0),
        _ => (0, 1, 2),
    };
    let (sx, sy, ex, ey) = (start[a0], start[a1], end[a0], end[a1]);
    let (ci, cj) = if let Some(rr) = r {
        // Same computation as GRBL (gcode.c)
        let (x, y) = (ex - sx, ey - sy);
        let d2 = x * x + y * y;
        let h2 = 4.0 * rr * rr - d2;
        if h2 < 0.0 || d2 == 0.0 {
            return vec![end];
        }
        let mut h = -h2.sqrt() / d2.sqrt();
        if !cw {
            h = -h;
        }
        if rr < 0.0 {
            h = -h;
        }
        (0.5 * (x - y * h), 0.5 * (y + x * h))
    } else {
        (ijk[a0].unwrap_or(0.0), ijk[a1].unwrap_or(0.0))
    };
    let (cx, cy) = (sx + ci, sy + cj);
    let rad = ci.hypot(cj);
    if rad < 1e-9 {
        return vec![end];
    }
    let ang0 = (sy - cy).atan2(sx - cx);
    let ang1 = (ey - cy).atan2(ex - cx);
    let mut sweep = ang1 - ang0;
    if cw {
        if sweep >= -1e-9 {
            sweep -= TAU;
        }
    } else if sweep <= 1e-9 {
        sweep += TAU;
    }
    let n = ((sweep.abs() * rad / 0.5).ceil() as usize).clamp(4, 720);
    (1..=n)
        .map(|i| {
            if i == n {
                return end;
            }
            let t = i as f64 / n as f64;
            let ang = ang0 + sweep * t;
            let mut p = [0.0; 3];
            p[a0] = cx + rad * ang.cos();
            p[a1] = cy + rad * ang.sin();
            p[al] = start[al] + (end[al] - start[al]) * t;
            p
        })
        .collect()
}

/// Analyzes a cleaned program. `rapid` = rapid speed in mm/min.
/// Analysis with the controller kinematics, if known, for the estimated time.
/// `serial`: next serial number, for the `G47 P1` lines (#26).
#[cfg(test)]
pub fn analyze_kin(lines: &[String], rapid: f64, kin: Option<Kin>, serial: u32) -> Analysis {
    analyze_tools(lines, rapid, kin, serial, None)
}

/// Same, with the TOOL table: G41 / G42 drawn as the compensated path (#32), the
/// same computation as the moves sent (core/comp.rs).
pub fn analyze_tools(
    lines: &[String],
    rapid: f64,
    kin: Option<Kin>,
    serial: u32,
    tools: Option<&crate::core::comp::ToolRadii>,
) -> Analysis {
    let comp = tools
        .filter(|_| crate::core::comp::needed(lines))
        .map(|t| crate::core::comp::compensate(lines, t, false));
    let mut an = analyze_comp(lines, rapid, serial, comp.as_ref());
    if let Some(k) = kin {
        plan_time(&mut an, lines.len(), &k);
    }
    an
}

/// Time at 100 % speed, like the GRBL planner: speed and acceleration
/// limited per axis, junction speed (deviation $11), trapezoidal profiles.
pub fn plan_time(an: &mut Analysis, nlines: usize, k: &Kin) {
    struct S {
        len: f64,
        u: [f64; 3],
        v: f64,
        a: f64,
        line: usize,
    }
    let mut segs: Vec<S> = Vec::new();
    for sg in &an.segs {
        let d = [
            (sg.b[0] - sg.a[0]) as f64,
            (sg.b[1] - sg.a[1]) as f64,
            (sg.b[2] - sg.a[2]) as f64,
        ];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if len < 1e-6 {
            continue;
        }
        let u = d.map(|x| x / len);
        let (mut vmax, mut amax) = (f64::MAX, f64::MAX);
        for i in 0..3 {
            if u[i].abs() > 1e-9 {
                vmax = vmax.min(k.vmax[i].max(1.0) / 60.0 / u[i].abs());
                amax = amax.min(k.accel[i].max(0.1) / u[i].abs());
            }
        }
        let v = if sg.rapid {
            vmax
        } else {
            ((sg.feed as f64) / 60.0).min(vmax).max(1e-3)
        };
        segs.push(S {
            len,
            u,
            v,
            a: amax,
            line: sg.line as usize,
        });
    }
    let n = segs.len();
    // maximum speed at the entry of each segment (junction with the previous one)
    let dwell_lines: std::collections::HashSet<usize> = an.dwells.iter().map(|d| d.0).collect();
    let mut entry = vec![0.0f64; n + 1];
    for i in 1..n {
        let (p, c) = (&segs[i - 1], &segs[i]);
        // full stop if a dwell is in between
        if (p.line + 1..=c.line).any(|l| dwell_lines.contains(&l)) {
            continue;
        }
        let cos = -(p.u[0] * c.u[0] + p.u[1] * c.u[1] + p.u[2] * c.u[2]);
        let vj = if cos > 0.999999 {
            0.0
        } else if cos < -0.999999 {
            f64::MAX
        } else {
            let sh = ((1.0 - cos) / 2.0).sqrt();
            (p.a.min(c.a) * k.junction.max(1e-4) * sh / (1.0 - sh)).sqrt()
        };
        entry[i] = vj.min(p.v).min(c.v);
    }
    // backward pass (we must be able to brake), then forward pass (we must be able to accelerate)
    for i in (0..n).rev() {
        let lim = (entry[i + 1].powi(2) + 2.0 * segs[i].a * segs[i].len).sqrt();
        entry[i] = entry[i].min(lim);
    }
    for i in 0..n {
        let lim = (entry[i].powi(2) + 2.0 * segs[i].a * segs[i].len).sqrt();
        entry[i + 1] = entry[i + 1].min(lim);
    }
    let mut per_line = vec![0.0f64; nlines];
    for (i, s) in segs.iter().enumerate() {
        let (v0, v1, vm, a, l) = (entry[i], entry[i + 1], s.v, s.a, s.len);
        let da = ((vm * vm - v0 * v0) / (2.0 * a)).max(0.0);
        let dd = ((vm * vm - v1 * v1) / (2.0 * a)).max(0.0);
        let t = if da + dd <= l {
            (vm - v0) / a + (vm - v1) / a + (l - da - dd) / vm
        } else {
            let vp = ((2.0 * a * l + v0 * v0 + v1 * v1) / 2.0).sqrt();
            ((vp - v0) / a + (vp - v1) / a).max(0.0)
        };
        if let Some(x) = per_line.get_mut(s.line) {
            *x += t;
        }
    }
    for (l, d) in &an.dwells {
        if let Some(x) = per_line.get_mut(*l) {
            *x += d;
        }
    }
    let mut acc = 0.0;
    an.time_end = per_line
        .iter()
        .map(|x| {
            acc += x;
            acc
        })
        .collect();
    an.total = acc;
    an.with_accel = true;
}

/// Analysis of a program, without the controller kinematics.
pub fn analyze(lines: &[String], rapid: f64) -> Analysis {
    analyze_comp(lines, rapid, 0, None)
}

/// `serial`: next serial number, for the `G47 P1` lines drawn (#26).
#[cfg(test)]
pub fn analyze_serial(lines: &[String], rapid: f64, serial: u32) -> Analysis {
    analyze_comp(lines, rapid, serial, None)
}

/// Work offset called by a line (×10).
fn wcs_of(w: &[(char, f64)]) -> Option<i32> {
    w.iter()
        .filter(|(c, _)| *c == 'G')
        .map(|(_, v)| (v * 10.0).round() as i32)
        .find(|g| matches!(g, 540 | 550 | 560 | 570 | 580 | 590..=593))
}

fn analyze_comp(
    lines: &[String],
    rapid: f64,
    mut serial: u32,
    comp: Option<&crate::core::comp::Prepared>,
) -> Analysis {
    let mut an = Analysis {
        min: [f64::MAX; 3],
        max: [f64::MIN; 3],
        boxes: vec![WcsBox::new(None)],
        given: [true; 3],
        ..Default::default()
    };
    let rapid = rapid.max(1.0);
    let mut pos = [0.0f64; 3];
    let (mut inch, mut abs, mut motion, mut feed, mut plane) = (false, true, 0i32, 0.0f64, 17i32);
    let mut t = 0.0f64;
    let mut rot_now: [Option<f64>; 3] = [None; 3];
    // drilling cycles (G73 G81 … G89): drawn as their emulation in G0 / G1 / G4 (#53)
    let mut cyc = crate::core::cycles::Modal::default();

    // custom macros M100-M199 (#19): drawn as their lines
    let macros = crate::core::usermacro::global();
    for (i, l) in lines.iter().enumerate() {
        let l = l.trim_start_matches('/');
        let srcs = match crate::core::usermacro::number_of(&words(l)).and_then(|n| macros.get(&n)) {
            Some(m) => crate::core::usermacro::lines(&m.body),
            None => vec![l.to_string()],
        };
        let mut subs: Vec<String> = Vec::new();
        // G41 / G42 (#32): the compensated moves computed for this line
        let compensated = comp.and_then(|c| c.lines(i));
        if let Some(v) = compensated {
            let _ = cyc.line(&words(l), l, true);
            subs = v.clone();
        }
        for l in srcs.iter().filter(|_| compensated.is_none()) {
            let l = l.as_str();
            // lathe threading (#16): drawn as its passes
            if let Some(Ok(t)) = cyc.threading(&words(l)) {
                subs.extend(t.lines);
                continue;
            }
            let drilled = match cyc.line(&words(l), l, true) {
                Ok(Some(v)) => Some(v),
                _ => None,
            };
            // G47: drawn as the strokes sent to the machine (engrave.rs)
            subs.extend(if let Some(v) = drilled {
                v
            } else if words(l)
                .iter()
                .any(|(c, v)| *c == 'G' && (v * 10.0).round() as i32 == 470)
            {
                let u = if inch { 25.4 } else { 1.0 };
                match crate::engrave::develop(
                    l,
                    &crate::engrave::Ctx {
                        serial,
                        feed: (feed > 0.0).then_some(feed / u),
                        inch,
                        g91: !abs,
                        motion: if motion == 10 { 10 } else { 0 },
                        z: Some(pos[2] / u),
                    },
                ) {
                    Ok(d) => {
                        serial += d.serial as u32;
                        d.lines
                    }
                    Err(_) => vec![],
                }
            } else {
                vec![l.to_string()]
            });
        }
        // a cycle or a compensated line is replaced by its moves: its G55 is read here
        if let [l] = srcs.as_slice() {
            if let Some(g) = wcs_of(&words(l)) {
                an.set_wcs(g);
            }
        }
        for l in &subs {
            let l = l.as_str();
            if !l.is_empty() && !l.starts_with('$') {
                let mut axis: [Option<f64>; 3] = [None; 3];
                let mut ijk: [Option<f64>; 3] = [None; 3];
                let mut rot_w: [Option<f64>; 3] = [None; 3];
                let (mut r, mut p, mut fw, mut nonmodal, mut g53) = (None, None, None, None, false);
                for (c, v) in words(l) {
                    match c {
                        'G' => {
                            let g = (v * 10.0).round() as i32;
                            match g {
                                0 | 10 | 20 | 30 | 330 | 382 | 383 | 384 | 385 | 800 => motion = g,
                                170 | 180 | 190 => plane = g / 10,
                                200 => inch = true,
                                210 => inch = false,
                                900 => abs = true,
                                910 => abs = false,
                                530 => g53 = true,
                                40 | 100 | 280 | 281 | 300 | 301 | 920 | 921 | 431 | 490 => {
                                    nonmodal = Some(g)
                                }
                                540 | 550 | 560 | 570 | 580 | 590..=593 => an.set_wcs(g),
                                _ => {}
                            }
                        }
                        'X' => axis[0] = Some(v),
                        'Y' => axis[1] = Some(v),
                        'Z' => axis[2] = Some(v),
                        // rotary axes: degrees, never scaled by G20 (no 3D rotation in the preview)
                        'A' | 'B' | 'C' => rot_w[(c as u8 - b'A') as usize] = Some(v),
                        'I' => ijk[0] = Some(v),
                        'J' => ijk[1] = Some(v),
                        'K' => ijk[2] = Some(v),
                        'R' => r = Some(v),
                        'P' => p = Some(v),
                        'F' => fw = Some(v),
                        'T' => {
                            let n = v as u32;
                            if !an.tools.contains(&n) {
                                an.tools.push(n);
                            }
                        }
                        'M' if (v - 6.0).abs() < 1e-6 => an.has_m6 = true,
                        _ => {}
                    }
                }
                // G10 / G92 / G28...: the A B C words are not a move of the program
                if nonmodal.is_none() && !g53 && rot_w.iter().any(|r| r.is_some()) {
                    for k in 0..3 {
                        if let Some(v) = rot_w[k] {
                            rot_now[k] = Some(if abs {
                                v
                            } else {
                                rot_now[k].unwrap_or(0.0) + v
                            });
                        }
                    }
                    an.rot_at.push((i, rot_now));
                }
                let u = if inch { 25.4 } else { 1.0 };
                if let Some(f) = fw {
                    feed = f * u;
                }
                if nonmodal == Some(40) {
                    t += p.unwrap_or(0.0);
                    an.dwells.push((i, p.unwrap_or(0.0)));
                } else if nonmodal.is_none() && axis.iter().any(|a| a.is_some()) {
                    if g53 {
                        an.has_g53 = true;
                    } else {
                        let mut tgt = pos;
                        for k in 0..3 {
                            an.given[k] |= axis[k].is_some();
                            if let Some(v) = axis[k] {
                                tgt[k] = if abs { v * u } else { pos[k] + v * u };
                            }
                        }
                        match motion {
                            0 => {
                                t += dist(pos, tgt) / rapid * 60.0;
                                an.push(pos, tgt, true, i, 0.0);
                            }
                            330 => {
                                // lead × spindle speed
                                let f = ijk[2].unwrap_or(0.0) * u * cyc.s;
                                if f > 0.0 {
                                    t += dist(pos, tgt) / f * 60.0;
                                }
                                an.push(pos, tgt, false, i, f);
                            }
                            10 | 382 | 383 | 384 | 385 => {
                                if feed > 0.0 {
                                    t += dist(pos, tgt) / feed * 60.0;
                                }
                                an.push(pos, tgt, false, i, feed);
                            }
                            20 | 30 => {
                                let pts = arc(
                                    pos,
                                    tgt,
                                    ijk.map(|o| o.map(|v| v * u)),
                                    r.map(|v| v * u),
                                    motion == 20,
                                    plane,
                                );
                                let mut prev = pos;
                                let mut len = 0.0;
                                for q in pts {
                                    len += dist(prev, q);
                                    an.push(prev, q, false, i, feed);
                                    prev = q;
                                }
                                if feed > 0.0 {
                                    t += len / feed * 60.0;
                                }
                            }
                            _ => {}
                        }
                        pos = tgt;
                    }
                }
            }
        }
        an.time_end.push(t);
    }
    an.total = t;
    if !an.has_motion {
        an.min = [0.0; 3];
        an.max = [0.0; 3];
    }
    an
}

// ---------------------------------------------------------------------------
// Program restart (as on an industrial control)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Scan {
    pub inch: bool,
    pub abs: bool,
    pub wcs: String,
    pub plane: i32,
    pub feed_raw: f64,
    pub s: f64,
    pub spindle: i32,
    pub flood: bool,
    pub mist: bool,
    pub tool: u32,
    pub pos_mm: [f64; 3],
    /// A, B, C (work, degrees: never scaled by G20); None = not set before line n.
    pub rot: [Option<f64>; 3],
    /// X Y Z A B C moved to a place the program does not give (G53, G28, G30, probing,
    /// M6 macro): the work position is unknown until the program gives it again in G90.
    pub lost: [bool; 6],
}

impl Scan {
    fn lose(&mut self, axes: [bool; 6]) {
        for (k, _) in axes.iter().enumerate().filter(|(_, m)| **m) {
            self.lost[k] = true;
            if k >= 3 {
                self.rot[k - 3] = None;
            }
        }
    }

    /// Letters of the axes whose position is unknown ("" = all known).
    pub fn lost_axes(&self) -> String {
        "XYZABC"
            .chars()
            .zip(self.lost)
            .filter_map(|(c, l)| l.then_some(c))
            .collect()
    }
}

/// First line after `n` where a restart knows every axis again.
pub fn next_known(lines: &[String], n: usize, m6: [bool; 6]) -> Option<usize> {
    let lost = scan_m6(lines, n, m6).lost_axes();
    // shortcut: 20 candidate lines at most (each one scans the program again), a
    // resumable scan if programs need more
    (n + 1..lines.len())
        .filter(|&m| words(&lines[m - 1]).iter().any(|(c, _)| lost.contains(*c)))
        .take(20)
        .find(|&m| scan_m6(lines, m, m6).lost_axes().is_empty())
}

/// The calls M100 to M199 replaced by the lines of the macro.
fn with_macros(lines: &[String]) -> std::borrow::Cow<'_, [String]> {
    use crate::core::usermacro as um;
    let macros = um::global();
    let body = |l: &String| {
        um::number_of(&words(l))
            .and_then(|n| macros.get(&n))
            .map(|m| um::lines(&m.body))
    };
    if macros.is_empty() || !lines.iter().any(|l| body(l).is_some()) {
        return lines.into();
    }
    lines
        .iter()
        .flat_map(|l| body(l).unwrap_or_else(|| vec![l.clone()]))
        .collect::<Vec<_>>()
        .into()
}

/// Modal state rebuilt from lines 0..n (line n excluded).
pub fn scan_to(lines: &[String], n: usize) -> Scan {
    scan_m6(lines, n, [false; 6])
}

/// Same, with the axes (X Y Z A B C) moved by the M6 macro.
pub fn scan_m6(lines: &[String], n: usize, m6: [bool; 6]) -> Scan {
    let mut sc = Scan {
        inch: false,
        abs: true,
        wcs: "G54".into(),
        plane: 17,
        feed_raw: 0.0,
        s: 0.0,
        spindle: 5,
        flood: false,
        mist: false,
        tool: 0,
        pos_mm: [0.0; 3],
        rot: [None; 3],
        lost: [false; 6],
    };
    // drilling cycle (G73, G81-G89): its Z is the hole depth, the tool ends at the
    // retract plane R (G99) or back at the initial Z (G98), never at the bottom
    let (mut cyc_on, mut cyc_init, mut cyc_r, mut g99) = (false, 0.0, None::<f64>, false);
    // the M6 macro runs after the rest of its line
    let mut changed = false;
    for l in with_macros(&lines[..n.min(lines.len())]).iter() {
        if std::mem::take(&mut changed) {
            sc.lose(m6);
        }
        let l = l.trim_start_matches('/');
        if l.is_empty() || l.starts_with('$') {
            continue;
        }
        let w = words(l);
        changed = w.contains(&('M', 6.0));
        if crate::core::lathe::threading(&w) {
            // its F is a lead, not a feed; a G76 comes back to its start
            let g32 = w.iter().any(|(c, v)| *c == 'G' && (*v - 32.0).abs() < 1e-6);
            for (k, a) in [(0, 'X'), (2, 'Z')] {
                if let Some((_, v)) = w.iter().find(|(c, _)| g32 && *c == a) {
                    sc.pos_mm[k] = v * if sc.inch { 25.4 } else { 1.0 };
                    sc.lost[k] = false;
                }
            }
            continue;
        }
        if w.iter()
            .any(|(c, v)| *c == 'G' && (v * 10.0).round() as i32 == 470)
        {
            // G47: a run ends above the end of its last stroke, at the return plane R (#26);
            // P1: the digits of the number change that end a little, still at R
            let get = |k: char| w.iter().find(|(c, _)| *c == k).map(|(_, v)| *v);
            let u = if sc.inch { 25.4 } else { 1.0 };
            let ctx = crate::engrave::Ctx {
                inch: sc.inch,
                feed: Some(1.0),
                ..Default::default()
            };
            let end = crate::engrave::develop(l, &ctx).ok().and_then(|d| {
                d.lines.iter().rev().find_map(|x| {
                    let xw = words(x);
                    let g = |k: char| xw.iter().find(|(c, _)| *c == k).map(|(_, v)| *v);
                    Some((g('X')?, g('Y')?))
                })
            });
            let (ex, ey) = end.unwrap_or((
                get('X').unwrap_or(sc.pos_mm[0] / u),
                get('Y').unwrap_or(sc.pos_mm[1] / u),
            ));
            sc.pos_mm[0] = ex * u;
            sc.pos_mm[1] = ey * u;
            sc.lost[0] &= end.is_none() && get('X').is_none();
            sc.lost[1] &= end.is_none() && get('Y').is_none();
            if let Some(r) = get('R') {
                sc.lost[2] = false;
                sc.pos_mm[2] = r * u;
            }
            continue;
        }
        let mut axis: [Option<f64>; 3] = [None; 3];
        let mut rot: [Option<f64>; 3] = [None; 3];
        let mut skip_pos = false;
        // g53: also a probing move, it stops at the contact
        let (mut g53, mut go_home) = (false, false);
        let (mut cyc_g, mut r_w) = (false, None);
        for (c, v) in words(l) {
            match c {
                'G' => {
                    let g = (v * 10.0).round() as i32;
                    g53 |= g == 530 || (382..=385).contains(&g);
                    go_home |= g == 280 || g == 300;
                    match g {
                        170 | 180 | 190 => sc.plane = g / 10,
                        200 => sc.inch = true,
                        210 => sc.inch = false,
                        900 => sc.abs = true,
                        910 => sc.abs = false,
                        540 | 550 | 560 | 570 | 580 | 590 => sc.wcs = format!("G{}", g / 10),
                        0 | 10 | 20 | 30 | 800 => cyc_on = false,
                        980 => g99 = false,
                        990 => g99 = true,
                        730 | 810..=890 if g % 10 == 0 => {
                            if !cyc_on {
                                cyc_init = sc.pos_mm[2];
                                cyc_r = None;
                            }
                            cyc_on = true;
                            cyc_g = true;
                        }
                        530 | 40 | 100 | 280 | 281 | 300 | 301 | 920 | 921 | 431 | 490 | 382
                        | 383 | 384 | 385 => skip_pos = true,
                        _ => {}
                    }
                }
                'M' => match v as i32 {
                    3 => sc.spindle = 3,
                    4 => sc.spindle = 4,
                    5 => sc.spindle = 5,
                    7 => sc.mist = true,
                    8 => sc.flood = true,
                    9 => {
                        sc.flood = false;
                        sc.mist = false;
                    }
                    2 | 30 => {
                        sc.spindle = 5;
                        sc.flood = false;
                        sc.mist = false;
                    }
                    _ => {}
                },
                'X' => axis[0] = Some(v),
                'Y' => axis[1] = Some(v),
                'Z' => axis[2] = Some(v),
                'R' => r_w = Some(v),
                'A' => rot[0] = Some(v),
                'B' => rot[1] = Some(v),
                'C' => rot[2] = Some(v),
                'F' => sc.feed_raw = v,
                'S' => sc.s = v,
                'T' => sc.tool = v as u32,
                _ => {}
            }
        }
        if g53 || go_home {
            // G28 / G30 without an axis move them all
            let all = go_home && axis.iter().chain(&rot).all(Option::is_none);
            let mut moved = [false; 6];
            for k in 0..3 {
                moved[k] = all || axis[k].is_some();
                moved[k + 3] = rot[k].is_some() || (all && sc.rot[k].is_some());
            }
            sc.lose(moved);
        }
        if skip_pos {
            continue;
        }
        let u = if sc.inch { 25.4 } else { 1.0 };
        if cyc_on && (cyc_g || r_w.is_some() || axis.iter().any(Option::is_some)) {
            if let Some(r) = r_w {
                // G91: R is measured from the initial Z
                cyc_r = Some(if sc.abs { r * u } else { cyc_init + r * u });
            }
            for k in 0..2 {
                if let Some(v) = axis[k] {
                    sc.lost[k] &= !sc.abs;
                    sc.pos_mm[k] = if sc.abs { v * u } else { sc.pos_mm[k] + v * u };
                }
            }
            // G99 ends at R; G98 goes back to the initial Z, as unknown as before
            if g99 && sc.abs && r_w.is_some() {
                sc.lost[2] = false;
            }
            let r = cyc_r.unwrap_or(cyc_init);
            sc.pos_mm[2] = if g99 { r } else { cyc_init.max(r) };
            continue;
        }
        for k in 0..3 {
            if let Some(v) = axis[k] {
                sc.lost[k] &= !sc.abs;
                sc.pos_mm[k] = if sc.abs { v * u } else { sc.pos_mm[k] + v * u };
            }
            if let Some(v) = rot[k] {
                if sc.lost[k + 3] && !sc.abs {
                    continue;
                }
                sc.lost[k + 3] = false;
                sc.rot[k] = Some(if sc.abs {
                    v
                } else {
                    sc.rot[k].unwrap_or(0.0) + v
                });
            }
        }
    }
    if changed {
        sc.lose(m6);
    }
    sc
}

/// G41 / G42 in effect at line `n` (turned on before it, not cancelled by G40): a
/// restart there must approach the compensated path (#32).
pub fn comp_active_at(clean: &[String], n: usize) -> bool {
    let mut on = false;
    for l in clean.iter().take(n) {
        for (c, v) in words(l) {
            if c == 'G' {
                match (v * 10.0).round() as i32 {
                    410 | 411 | 420 | 421 => on = true,
                    400 => on = false,
                    _ => {}
                }
            }
        }
    }
    on
}

/// Start point of line `n` on the path drawn (compensated, mm work coordinates): the
/// end of the last move before it. None: no move before it.
pub fn path_start(an: &Analysis, n: usize) -> Option<[f64; 3]> {
    an.segs
        .iter()
        .take_while(|s| (s.line as usize) < n)
        .last()
        .map(|s| s.b.map(|v| v as f64))
}

/// FEED HOLD + JOG: the rest of block `n`, from `stop` (mm, program work coordinates,
/// on the block) to its end, as one line in G21 G90; `dz` is added to the Z sent
/// (DRY RUN). A line or an arc only: a cycle, a G47, a subprogram, a macro… can't be
/// cut in the middle (Err = why, to show the operator).
pub fn hold_rest(clean: &[String], n: usize, stop: [f64; 3], dz: f64) -> Result<String, String> {
    let l = clean
        .get(n)
        .map(|l| l.trim_start_matches('/'))
        .unwrap_or("");
    let w = words(l);
    let mut motion = None;
    for (c, v) in &w {
        let g = (v * 10.0).round() as i32;
        match c {
            'G' => match g {
                0 | 10 | 20 | 30 => motion = Some(g / 10),
                470 => return Err(t!("gravure G47", "G47 engraving")),
                730 | 760 | 800..=890 => return Err(t!("cycle de perçage", "drilling cycle")),
                280 | 281 | 300 | 301 | 530 | 920 | 921 | 382..=385 => {
                    return Err(t!("bloc G{}", "block G{}", v))
                }
                _ => {}
            },
            'M' if matches!(g, 60 | 970 | 980 | 990) || (1000..=1990).contains(&g) => {
                return Err(t!("bloc M{}", "block M{}", v))
            }
            _ => {}
        }
    }
    // modal motion of the lines before (a cycle stays active until G80 / G0-G3)
    let motion = match motion {
        Some(m) => m,
        None => {
            let mut m = 0;
            for p in clean.iter().take(n) {
                for (c, v) in words(p) {
                    if c == 'G' {
                        match (v * 10.0).round() as i32 {
                            g @ (0 | 10 | 20 | 30) => m = g / 10,
                            730 | 760 | 810..=890 => m = 81,
                            800 => m = 80,
                            _ => {}
                        }
                    }
                }
            }
            match m {
                81 => return Err(t!("cycle de perçage", "drilling cycle")),
                80 => return Err(t!("pas de mouvement (G80)", "no motion (G80)")),
                m => m,
            }
        }
    };
    let before = scan_to(clean, n);
    let sc = scan_to(clean, n + 1);
    let u = if sc.inch { 25.4 } else { 1.0 };
    let get = |k: char| w.iter().find(|(c, _)| *c == k).map(|(_, v)| *v);
    let start = before.pos_mm;
    let mut end = start;
    for (k, c) in ['X', 'Y', 'Z'].into_iter().enumerate() {
        if let Some(v) = get(c) {
            end[k] = if sc.abs { v * u } else { start[k] + v * u };
        }
    }
    let num = |v: f64| {
        let s = format!("{v:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let xyz = format!("X{}Y{}Z{}", num(end[0]), num(end[1]), num(end[2] + dz));
    let feed = if sc.feed_raw > 0.0 {
        format!("F{}", num(sc.feed_raw * u))
    } else {
        String::new()
    };
    match motion {
        0 => Ok(format!("G21G90G0{xyz}")),
        1 => Ok(format!("G21G90G1{xyz}{feed}")),
        _ => {
            // same center as the programmed arc, I J K from the stop point
            let (a0, a1) = match sc.plane {
                18 => (2, 0),
                19 => (1, 2),
                _ => (0, 1),
            };
            let ijk = [
                get('I').map(|v| v * u),
                get('J').map(|v| v * u),
                get('K').map(|v| v * u),
            ];
            let (ci, cj) = match get('R') {
                Some(r) => {
                    let r = r * u;
                    let (x, y) = (end[a0] - start[a0], end[a1] - start[a1]);
                    let d2 = x * x + y * y;
                    let h2 = 4.0 * r * r - d2;
                    if h2 < 0.0 || d2 == 0.0 {
                        return Err(t!("arc R impossible", "impossible R arc"));
                    }
                    let mut h = -h2.sqrt() / d2.sqrt();
                    if motion == 3 {
                        h = -h;
                    }
                    if r < 0.0 {
                        h = -h;
                    }
                    (0.5 * (x - y * h), 0.5 * (y + x * h))
                }
                None => (ijk[a0].unwrap_or(0.0), ijk[a1].unwrap_or(0.0)),
            };
            let (cx, cy) = (start[a0] + ci, start[a1] + cj);
            let letters = ['I', 'J', 'K'];
            Ok(format!(
                "G21G90G{motion}{xyz}{}{}{}{}{feed}",
                letters[a0],
                num(cx - stop[a0]),
                letters[a1],
                num(cy - stop[a1])
            ))
        }
    }
}

/// Lines to send before resuming: Z clearance, modes, tool,
/// spindle, coolant, approach to the start point.
/// `safe_z` = machine Z (G53) in mm, `h` = tool length offset in mm.
pub fn restart_preamble(sc: &Scan, safe_z: f64, h: Option<f64>, clear_mm: f64) -> Vec<String> {
    let u = if sc.inch { 25.4 } else { 1.0 };
    let d = if sc.inch { 4 } else { 3 };
    let f = |v: f64| format!("{:.*}", d, v / u);
    let mut v = vec!["G21".to_string(), format!("G53G0Z{:.3}", safe_z)];
    if let Some(h) = h {
        v.push(format!("G43.1Z{h:.4}"));
    }
    v.push(format!("G{}", sc.plane));
    v.push(sc.wcs.clone());
    // rotary axes at the safe Z, still in G21 (degrees, never scaled by G20)
    let rot: String = sc
        .rot
        .iter()
        .zip(['A', 'B', 'C'])
        .filter_map(|(r, c)| r.map(|v| format!("{c}{v:.3}")))
        .collect();
    if !rot.is_empty() {
        v.push(format!("G90G0{rot}"));
    }
    v.push(if sc.inch { "G20".into() } else { "G21".into() });
    v.push("G90".into());
    if sc.tool > 0 {
        v.push(format!("T{}", sc.tool));
    }
    if sc.spindle == 3 || sc.spindle == 4 {
        v.push(format!("S{:.0}M{}", sc.s, sc.spindle));
        v.push("G4P3".into()); // let the spindle reach its speed
    }
    if sc.flood {
        v.push("M8".into());
    }
    if sc.mist {
        v.push("M7".into());
    }
    v.push(format!("G0X{}Y{}", f(sc.pos_mm[0]), f(sc.pos_mm[1])));
    v.push(format!("G0Z{}", f(sc.pos_mm[2] + clear_mm)));
    if sc.feed_raw > 0.0 {
        v.push(format!("G1Z{}F{}", f(sc.pos_mm[2]), sc.feed_raw));
    } else {
        v.push(format!("G0Z{}", f(sc.pos_mm[2])));
    }
    if !sc.abs {
        v.push("G91".into());
    }
    v
}

// ---------------------------------------------------------------------------
// Checking: what GRBL 1.1 does not accept
// ---------------------------------------------------------------------------

/// Maximum length of a cleaned line in the GRBL buffer.
pub const GRBL_LINE_MAX: usize = 79;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// GRBL will reject the line (error:…) or do something unexpected.
    Error,
    /// Accepted, but worth checking.
    Warn,
    /// Handled by this software, not by GRBL.
    Info,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// Line, from 0.
    pub line: usize,
    pub level: Level,
    pub msg: String,
}

pub(crate) fn g_issue(code: i32, line: &str) -> Option<(Level, String)> {
    let e = |m: String| Some((Level::Error, m));
    match code {
        // Supported by GRBL 1.1
        0 | 10 | 20 | 30 | 40 | 170 | 180 | 190 | 200 | 210 | 280 | 281 | 300 | 301 | 382 | 383 | 384 | 385 | 400 | 431 | 490 | 530 | 540
        | 550 | 560 | 570 | 580 | 590 | 610 | 800 | 900 | 910 | 911 | 920 | 921 | 930 | 940 => None,
        100 => {
            let l = words(line).iter().find(|(c, _)| *c == 'L').map(|(_, v)| *v);
            match l {
                Some(v) if (v - 2.0).abs() < 1e-6 || (v - 20.0).abs() < 1e-6 => None,
                Some(v) => e(t!("G10 L{v} non supporté : GRBL accepte seulement G10 L2 et G10 L20", "G10 L{v} not supported: GRBL only accepts G10 L2 and G10 L20")),
                None => e(tr("G10 sans L : GRBL exige G10 L2 ou G10 L20").into()),
            }
        }
        // computed by the software (core/comp.rs), or by grblHAL with CCMP
        410 | 420 | 411 | 421 => Some((
            Level::Info,
            t!(
                "G{}{} : compensation de rayon calculée par le logiciel (Ø + usure Ø de la table TOOL ; sur grblHAL avec CCMP : par le contrôleur)",
                "G{}{}: radius compensation computed by the software (Ø + Ø wear of the TOOL table; on grblHAL with CCMP: by the controller)",
                code / 10,
                if code % 10 == 1 { ".1" } else { "" }
            ),
        )),
        430 => e(tr("G43 non supporté : GRBL n'accepte que G43.1 ; la longueur H de la table TOOL est appliquée par le logiciel au M6").into()),
        // drilling cycles emulated by the translator (core/cycles.rs)
        730 | 810 | 820 | 830 | 850 | 860 | 890 => Some((
            Level::Info,
            t!("cycle G{} : émulé par le logiciel en G0/G1/G4 (sur grblHAL : exécuté par le contrôleur)", "cycle G{}: emulated by the software with G0/G1/G4 (on grblHAL: executed by the controller)", code / 10),
        )),
        980 | 990 => None,
        470 => Some((Level::Info, tr("G47 : gravure développée par le logiciel en G0/G1").into())),
        840 => e(tr("G84 : taraudage : nécessite synchro broche (non émulé)").into()),
        740 | 760 | 870 | 880 => e(t!(
            "cycle fixe G{} non supporté par GRBL (non émulé)", "canned cycle G{} not supported by GRBL (not emulated)",
            code / 10
        )),
        120 | 130 => e(t!("G{} (poche circulaire) non supporté : utilise VPS « Poche circulaire »", "G{} (circular pocket) not supported: use VPS “CIRC POCKET”", code / 10)),
        640 => e(tr("G64 non supporté : GRBL travaille toujours en G61 (arrêt exact)").into()),
        650 => e(tr("G65 (appel de macro) non supporté par GRBL").into()),
        680 | 690 => e(tr("rotation de repère (G68/G69) non supportée par GRBL").into()),
        500 | 510 => e(tr("mise à l'échelle (G50/G51) non supportée par GRBL").into()),
        150 | 160 => e(tr("coordonnées polaires (G15/G16) non supportées par GRBL").into()),
        520 => e(tr("G52 non supporté : utilise G92 ou un repère G54 à G59").into()),
        901 => e(tr("G90.1 (centres d'arc absolus) non supporté : GRBL utilise G91.1").into()),
        c if c % 10 == 0 => e(t!("G{} non supporté par GRBL", "G{} not supported by GRBL", c / 10)),
        c => e(t!("G{}.{} non supporté par GRBL", "G{}.{} not supported by GRBL", c / 10, c % 10)),
    }
}

pub(crate) fn m_issue(code: i32) -> Option<(Level, String)> {
    match code {
        0 | 1 | 2 | 30 | 3 | 4 | 5 | 7 | 8 | 9 | 56 => None,
        6 => Some((
            Level::Info,
            tr("M6 : changement d'outil géré par le logiciel (arrêt de la broche, position de changement, CYCLE START, longueur H)").into(),
        )),
        97..=99 => Some((Level::Error, t!("M{code} : sous-programmes non supportés par GRBL", "M{code}: subprograms not supported by GRBL"))),
        c => Some((Level::Error, t!("M{c} non supporté par GRBL", "M{c} not supported by GRBL"))),
    }
}

pub(crate) fn letter_issue(c: char) -> Option<String> {
    match c {
        'F' | 'G' | 'I' | 'J' | 'K' | 'L' | 'M' | 'N' | 'P' | 'R' | 'S' | 'T' | 'X' | 'Y' | 'Z' => {
            None
        }
        'O' => Some(tr("numéro de programme O non supporté par GRBL : retire-le").into()),
        'H' => Some(tr("mot H non supporté : la longueur d'outil vient de la table TOOL").into()),
        'D' => {
            Some(tr("mot D (numéro d'outil de la compensation) seulement avec G41 / G42").into())
        }
        'Q' => Some(tr("mot Q (débourrage des cycles fixes) non supporté par GRBL").into()),
        'A' | 'B' | 'C' | 'U' | 'V' | 'W' => Some(t!(
            "axe {c} non supporté (GRBL 3 axes X Y Z)",
            "axis {c} not supported (GRBL 3 axes X Y Z)"
        )),
        c => Some(t!(
            "mot {c} non supporté par GRBL",
            "word {c} not supported by GRBL"
        )),
    }
}

/// Reports, line by line, what GRBL 1.1 does not support.
#[cfg(test)]
pub fn check(raw: &[String]) -> Vec<Issue> {
    check_axes(raw, [false; 3])
}

/// Same, A / B / C allowed where `rotary` says the controller has them.
pub fn check_axes(raw: &[String], rotary: [bool; 3]) -> Vec<Issue> {
    let mut out: Vec<Issue> = Vec::new();
    let mut last_code: Option<usize> = None;
    let mut has_end = false;
    let end = end_line(raw);
    for (n, r) in raw.iter().enumerate() {
        let mut push = |level: Level, msg: String| {
            if !out.iter().any(|i| i.line == n && i.msg == msg) {
                out.push(Issue {
                    line: n,
                    level,
                    msg,
                });
            }
        };
        let cl = clean_line(r);
        let cl = cl.strip_prefix('/').unwrap_or(&cl).to_string();
        if cl.is_empty() {
            continue;
        }
        if let Some(e) = end.filter(|e| n > *e) {
            let after = raw[n..]
                .iter()
                .filter(|l| !clean_line(l).is_empty())
                .count();
            push(
                Level::Warn,
                t!(
                    "{after} ligne(s) après le M30 / M2 de la ligne {} : ignorées, jamais envoyées",
                    "{after} line(s) after the M30 / M2 of line {}: ignored, never sent",
                    e + 1
                ),
            );
            break;
        }
        last_code = Some(n);
        if cl.starts_with('$') {
            push(
                Level::Warn,
                tr("commande système $ dans un programme : GRBL l'accepte seulement au repos")
                    .into(),
            );
            continue;
        }
        // G47: its text (in parentheses) is not sent, nor checked as G-code
        let code = code_part(&cl);
        if code.len() > GRBL_LINE_MAX {
            push(Level::Error, t!("ligne trop longue ({} caractères sans espaces ni commentaires, maximum {GRBL_LINE_MAX})", "line too long ({} characters without spaces or comments, maximum {GRBL_LINE_MAX})", code.len()));
        }
        if code.contains('#') || code.contains('[') {
            push(
                Level::Error,
                tr("variables et expressions (#, [ ]) non supportées par GRBL").into(),
            );
            continue;
        }
        // Letter without a readable number (e.g. "GOTO", "X", "Y1.2.3")
        for w in bad_words(&code) {
            push(
                Level::Error,
                t!(
                    "« {} » n'est pas un mot G-code valide",
                    "“{}” is not a valid G-code word",
                    w
                ),
            );
        }
        // drilling cycle words (R, Q, P, L): handled by the emulation
        let drill = words(&cl).iter().any(|(c, v)| {
            *c == 'G'
                && matches!(
                    (v * 10.0).round() as i32,
                    730 | 810 | 820 | 830 | 850 | 860 | 890
                )
        });
        let g47 = words(&cl)
            .iter()
            .any(|(c, v)| *c == 'G' && (v * 10.0).round() as i32 == 470);
        // G41 / G42 D: the tool number (core/comp.rs)
        let comp = crate::core::comp::turns_on(&words(&cl));
        for (c, v) in words(&cl) {
            let code = (v * 10.0).round() as i32;
            if drill && matches!(c, 'Q' | 'R' | 'P' | 'L') {
                continue;
            }
            if g47 && matches!(c, 'P' | 'I' | 'J' | 'R' | 'E') {
                continue;
            }
            if comp && c == 'D' {
                continue;
            }
            let issue = match c {
                'G' => g_issue(code, &cl),
                'M' => {
                    if code % 10 != 0 {
                        Some((
                            Level::Error,
                            t!("M{v} non supporté par GRBL", "M{v} not supported by GRBL"),
                        ))
                    } else {
                        if matches!(code / 10, 2 | 30) {
                            has_end = true;
                        }
                        m_issue(code / 10)
                    }
                }
                'A' | 'B' | 'C' if rotary[(c as u8 - b'A') as usize] => None,
                c => letter_issue(c).map(|m| (Level::Error, m)),
            };
            if let Some((l, m)) = issue {
                push(l, m);
            }
        }
    }
    if let (Some(n), false) = (last_code, has_end) {
        out.push(Issue {
            line: n,
            level: Level::Warn,
            msg: tr("pas de M30 ni de M2 : la fin du programme n'est pas marquée").into(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mots_illisibles_et_fin() {
        assert!(bad_words("G1X10Y20").is_empty());
        assert_eq!(bad_words("G1X10Y"), vec!["Y"]);
        assert_eq!(bad_words("Y1.2.3X."), vec!["Y1.2.3", "X."]);
        assert_eq!(end_line(&["G0X0", "/M30", "M2", "M30"]), Some(2));
        assert_eq!(end_line(&["G0X0", "M20"]), None);
        let p = lines(&["G0X0", "M30", "", "c", "G0X1"]);
        let v = check(&p);
        assert!(v
            .iter()
            .any(|i| i.line == 3 && i.level == Level::Warn && i.msg.contains('2')));
        assert!(!v.iter().any(|i| i.level == Level::Error));
    }

    #[test]
    fn nettoyage() {
        assert_eq!(clean_line("g1 x2 (cmt) y3 ; fin"), "G1X2Y3");
        assert_eq!(clean_line("/G0 X1"), "/G0X1");
        assert_eq!(clean_line("%"), "");
    }

    /// G47 (#26): the text in parentheses is kept as is, and is never taken as words.
    #[test]
    fn nettoyage_g47() {
        assert_eq!(
            clean_line("g47 p0 (Hello 5%; x) x1 y2 ; fin"),
            "G47P0(Hello 5%; x)X1Y2"
        );
        assert_eq!(clean_line("G1 X1 (cmt)"), "G1X1");
        assert!(!words("G47P0(SN42)X1").iter().any(|(c, _)| *c == 'N'));
        assert_eq!(code_part("G47P1(####)X1"), "G47P1X1");
    }

    /// G47 drawn in the preview with the same development as the sending.
    #[test]
    fn apercu_g47() {
        let p = lines(&[
            "G21G90",
            "G0X0Y0Z10",
            "G47P1(##)X10Y0J5R2Z-0.2F300",
            "G0X50",
        ]);
        let a = analyze_serial(&p, 3000.0, 7);
        let on = |n: u32| a.segs.iter().filter(|s| s.line == n).collect::<Vec<_>>();
        assert!(on(2).len() > 10, "strokes of 07: {}", on(2).len());
        let zs: Vec<f32> = on(2).iter().flat_map(|s| [s.a[2], s.b[2]]).collect();
        assert!(zs.iter().all(|z| (*z - 2.0).abs() < 1e-4
            || (*z + 0.2).abs() < 1e-4
            || (*z - 10.0).abs() < 1e-4));
        assert!(on(2)
            .iter()
            .any(|s| !s.rapid && (s.a[2] + 0.2).abs() < 1e-4 && s.a[0] >= 10.0));
        assert_eq!(a.time_end.len(), 4);
        // another serial number: other strokes
        assert_ne!(analyze_serial(&p, 3000.0, 1).segs.len(), 0);
    }

    #[test]
    fn verification_g47() {
        let v = check(&lines(&[
            "G21G90",
            "G47 P1 (####) X0 Y0 I0 J5 R2 Z-0.2 F300 E100",
            "G47 P0 (Go 1-2 ; ok) X0 Y9 J5 R2 Z-0.2 F300",
            "M30",
        ]));
        assert!(v.iter().all(|i| i.level == Level::Info), "{v:?}");
        assert_eq!(v.len(), 2, "{v:?}");
    }

    /// Restart after a G47: above its start, at R (never at the engraving depth).
    #[test]
    fn reprise_apres_deplacement_machine() {
        let lost = |p: &str| {
            let p: Vec<String> = p.lines().map(clean_line).collect();
            scan_to(&p, p.len()).lost_axes()
        };
        for (p, want) in [
            ("G90 G0 X1 Y1 Z5\nG1 Z-5 F100", ""),
            ("G1 Z-5 F100\nG53 G0 Z0", "Z"),
            ("G53 G0 X0 Y0", "XY"),
            ("G53 G0 Z0\nG0 X100 Y80", "Z"),
            ("G53 G0 Z0\nG0 X100 Y80\nG0 Z5", ""),
            ("G53 G0 Z0\nG91 G0 Z5", "Z"),
            ("G91 G28 Z0\nG90", "Z"),
            ("G28", "XYZ"),
            ("G30\nG90 G0 X0 Y0", "Z"),
            ("G28.1\nG30.1", ""),
            ("G90 G0 A10\nG53 G0 A0", "A"),
            ("G53 G0 A0\nG91 G0 A5", "A"),
            ("G53 G0 A0\nG90 G0 A5", ""),
            ("G53 G0 Z0\nG99 G81 X1 Y1 Z-5 R2 F100", ""),
            ("G53 G0 Z0\nG98 G81 X1 Y1 Z-5 R2 F100", "Z"),
            ("G38.2 Z-10 F50", "Z"),
            ("G38.2 Z-10 F50\nG10 L20 P1 Z0\nG0 Z5", ""),
            ("G0 X1 Y1 Z5\nT2 M6", ""),
        ] {
            assert_eq!(lost(p), want, "{p}");
        }
        let p: Vec<String> = "G1 Z-5 F100\nG53 G0 Z0\nG0 X100 Y80\nG0 Z5\nG1 X0\nM30"
            .lines()
            .map(clean_line)
            .collect();
        assert_eq!(next_known(&p, 2, [false; 6]), Some(4), "after G0 Z5");
        assert_eq!(next_known(&p[..3], 2, [false; 6]), None);
        // M6 macro moving X Y Z: known at the M6 itself, then once each axis is given
        let p: Vec<String> = "G0 X1 Y1 Z5\nT2 M6\nS1000 M3\nG0 X5 Y5\nG0 Z5\nG1 Z-1 F100"
            .lines()
            .map(clean_line)
            .collect();
        let m6 = [true, true, true, false, false, false];
        let lost: Vec<String> = (1..6).map(|n| scan_m6(&p, n, m6).lost_axes()).collect();
        assert_eq!(lost, ["", "XYZ", "XYZ", "Z", ""]);
        assert_eq!(next_known(&p, 2, m6), Some(5));
        // custom macro: its moves and its modes count (its number is used by this test only)
        crate::core::usermacro::insert_global(crate::core::usermacro::UserMacro {
            num: 177,
            title: String::new(),
            body: "G0 X50 (loin)\nG53 G0 Z0\nG91".into(),
        });
        let p = ["G90G0X1Y1Z5".to_string(), "M177".into()];
        let sc = scan_to(&p, 2);
        assert_eq!(
            (sc.lost_axes().as_str(), sc.pos_mm[0], sc.abs),
            ("Z", 50.0, false)
        );
    }

    #[test]
    fn reprise_apres_g47() {
        let p = lines(&["G21G90F500", "G47P0(AB)X10Y5J5R2Z-0.2F300", "G0X50"]);
        let sc = scan_to(&p, 2);
        // a normal run ends above the end of the last stroke, at R (review #5)
        let end = *crate::engrave::strokes("AB", 10.0, 5.0, 0.0, 5.0)
            .last()
            .unwrap()
            .last()
            .unwrap();
        assert!(
            (sc.pos_mm[0] - end[0]).abs() < 1e-3 && (sc.pos_mm[1] - end[1]).abs() < 1e-3,
            "{:?} {end:?}",
            sc.pos_mm
        );
        assert_eq!(sc.pos_mm[2], 2.0);
        assert_eq!(sc.feed_raw, 500.0);
    }

    #[test]
    fn m_codes() {
        assert!(has_m("T2M6", 6.0));
        assert!(!has_m("M60", 6.0));
        assert_eq!(remove_m("T2M06", 6.0), "T2");
        assert_eq!(remove_m("G0X1M1", 1.0), "G0X1");
        assert_eq!(t_word("T12M6"), Some(12));
    }

    #[test]
    fn analyse_carre_et_cercle() {
        let p: Vec<String> = [
            "G21G90",
            "G0X0Y0",
            "G1X10F600",
            "Y10",
            "G2X0Y0I-5J-5",
            "G20",
            "G0X1",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let a = analyze(&p, 3000.0);
        assert!(a.has_motion);
        assert!((a.max[0] - 25.4).abs() < 1e-6);
        assert!(a.total > 0.0);
        assert_eq!(a.time_end.len(), p.len());
    }

    #[test]
    fn reprise() {
        let p: Vec<String> = [
            "G20G90G55",
            "T3M6",
            "S8000M3",
            "M8",
            "G0X1Y2",
            "G1Z-0.1F20",
            "X2",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let sc = scan_to(&p, 6);
        assert!(sc.inch && sc.flood && sc.spindle == 3 && sc.tool == 3);
        assert_eq!(sc.wcs, "G55");
        assert!((sc.pos_mm[0] - 25.4).abs() < 1e-9);
        let pre = restart_preamble(&sc, -2.0, Some(1.5), 5.0);
        assert!(pre.contains(&"G55".to_string()));
        assert!(pre.contains(&"S8000M3".to_string()));
        assert!(pre.iter().any(|l| l.starts_with("G1Z-0.1000F20")));
    }

    /// A, B, C per line for the preview: degrees even in G20, G91 adds up,
    /// G92 / G10 words are not moves.
    #[test]
    fn valeurs_rotatives_par_ligne() {
        let p: Vec<String> = [
            "G20G90", "G0X1A30", "G92A0", "G91", "A15B5", "G90", "X2", "C-10", "M30",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let a = analyze(&p, 3000.0);
        assert_eq!(a.rot_of(0), [None; 3]);
        assert_eq!(a.rot_of(1), [Some(30.0), None, None]);
        assert_eq!(
            a.rot_of(2),
            [Some(30.0), None, None],
            "G92 A0 is not a move"
        );
        assert_eq!(a.rot_of(4), [Some(45.0), Some(5.0), None]);
        assert_eq!(a.rot_of(6), [Some(45.0), Some(5.0), None]);
        assert_eq!(a.rot_of(8), [Some(45.0), Some(5.0), Some(-10.0)]);
        assert!(analyze(&p[..1], 3000.0).rot_at.is_empty());
    }

    /// Program restart with rotary axes: A and C rebuilt up to line N, in degrees
    /// even in G20, positioned at the safe Z before the XY approach.
    #[test]
    fn reprise_axe_rotatif() {
        let p: Vec<String> = [
            "G20G90G54",
            "G0X1Y1A30",
            "G1Z-0.1F20",
            "G91",
            "A15C-10",
            "G90",
            "X2A90",
            "M30",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let sc = scan_to(&p, 6); // restart at "X2A90": A = 30 + 15, C = -10, B never set
        assert_eq!(sc.rot, [Some(45.0), None, Some(-10.0)]);
        let pre = restart_preamble(&sc, -2.0, None, 5.0);
        let ia = pre
            .iter()
            .position(|l| l == "G90G0A45.000C-10.000")
            .expect("rotary line");
        let i20 = pre.iter().position(|l| l == "G20").unwrap();
        let ixy = pre.iter().position(|l| l.starts_with("G0X")).unwrap();
        let iz = pre.iter().position(|l| l.starts_with("G53G0Z")).unwrap();
        assert!(
            iz < ia && ia < i20 && ia < ixy,
            "Z safe, then rotary (in G21), then G20 and XY: {pre:?}"
        );
        // no rotary word in the program: no rotary line
        let sc = scan_to(&p, 1);
        assert_eq!(sc.rot, [None; 3]);
        assert!(
            !restart_preamble(&sc, -2.0, None, 5.0)
                .iter()
                .any(|l| l.contains('A')),
            "restart before A30: no rotary move"
        );
    }

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// Audit 2026-12-03: after a drilling cycle the tool is at R (G99) or back at the
    /// initial Z (G98), not at the hole bottom: a RESTART must not go down to Z-5 and
    /// then move sideways at that depth.
    #[test]
    fn reprise_apres_cycle_de_percage() {
        let p = lines(&[
            "G21 G90 G17",
            "G0 X0 Y0 Z10",
            "G98 G81 X10 Y5 Z-5 R2 F100",
            "X20 Y5",
            "G80",
            "G0 X50 Y50",
        ]);
        for n in 3..=5 {
            let sc = scan_to(&p, n);
            assert_eq!(
                sc.pos_mm[2],
                10.0,
                "G98: initial Z (restart at line {})",
                n + 1
            );
        }
        assert_eq!(scan_to(&p, 4).pos_mm[0], 20.0, "last hole X");
        let pre = restart_preamble(&scan_to(&p, 5), -2.0, None, 5.0);
        assert!(
            !pre.iter().any(|l| l.contains("Z-5")),
            "never down to the hole bottom: {pre:?}"
        );

        let mut q = p.clone();
        q[2] = "G99 G81 X10 Y5 Z-5 R2 F100".into();
        assert_eq!(scan_to(&q, 5).pos_mm[2], 2.0, "G99: retract plane R");
        // G83 in G91: R from the initial Z
        let r = lines(&[
            "G21 G90",
            "G0 X0 Y0 Z10",
            "G91 G98 G83 X5 Z-8 R-7 Q2 F100",
            "G90 G80",
        ]);
        assert_eq!(scan_to(&r, 4).pos_mm[2], 10.0);
        // a G0 after the cycle moves Z normally again
        let mut t = p.clone();
        t[5] = "G0 Z25".into();
        assert_eq!(scan_to(&t, 6).pos_mm[2], 25.0);
    }

    #[test]
    fn verification_grbl() {
        let p = lines(&[
            "O1234 (programme industriel)",
            "G90 G54 G17",
            "T1 M6",
            "G43 H1 Z5.",
            "G41 D1 X0 Y0",
            "G81 R2. Z-10. F100",
            "G83 Q2 Z-12",
            "G43.1 Z1.5",
            "/G0 X0 Y0",
            "G10 L2 P1 X0",
            "G10 L1 P1 Z2",
            "M98 P100",
            "#100 = 2",
            "M30",
        ]);
        let v = check(&p);
        let at = |n: usize| v.iter().filter(|i| i.line == n).collect::<Vec<_>>();
        assert!(at(0)
            .iter()
            .any(|i| i.level == Level::Error && i.msg.contains("O")));
        assert!(at(1).is_empty());
        assert!(at(2).iter().all(|i| i.level == Level::Info) && at(2).len() == 1);
        assert!(at(3).iter().any(|i| i.msg.contains("G43 non supporté")));
        assert!(at(3).iter().any(|i| i.msg.contains("mot H")));
        assert!(at(4).iter().any(|i| i.msg.contains("G41")));
        assert!(
            at(5)
                .iter()
                .any(|i| i.msg.contains("G81") && i.level == Level::Info),
            "G81 émulé"
        );
        assert!(at(6)
            .iter()
            .any(|i| i.msg.contains("G83") && i.level == Level::Info));
        assert!(
            !at(6).iter().any(|i| i.msg.contains("mot Q")),
            "Q fait partie du cycle émulé"
        );
        assert!(at(7).is_empty(), "G43.1 est supporté");
        assert!(at(8).is_empty(), "block delete accepté");
        assert!(at(9).is_empty());
        assert!(at(10).iter().any(|i| i.msg.contains("G10 L1")));
        assert!(at(11).iter().any(|i| i.msg.contains("sous-programmes")));
        assert!(at(12).iter().any(|i| i.msg.contains("variables")));
        assert!(!v.iter().any(|i| i.msg.contains("M30")));
    }

    #[test]
    fn verification_fin_et_longueur() {
        let long = format!("G1X{}", "1".repeat(90));
        let v = check(&lines(&["G0 X1", &long]));
        assert!(v
            .iter()
            .any(|i| i.line == 1 && i.msg.contains("trop longue")));
        assert!(v
            .iter()
            .any(|i| i.level == Level::Warn && i.msg.contains("M30")));
        assert!(check(&lines(&["G0X1", "M2"])).is_empty());
        assert!(check(&lines(&["GOTO 5", "M30"]))
            .iter()
            .any(|i| i.line == 0));
    }

    #[test]
    fn temps_avec_acceleration() {
        let p: Vec<String> = ["G21G90", "G1X100F6000", "X0"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let simple = analyze(&p, 3000.0).total; // 2 × 100 mm at 6000 mm/min = 2 s
        assert!((simple - 2.0).abs() < 1e-6);
        // acceleration 100 mm/s²: 100 mm/s reached after 50 mm → triangle, reversal at a stop
        let k = Kin {
            vmax: [10000.0; 3],
            accel: [100.0; 3],
            junction: 0.01,
        };
        let an = analyze_kin(&p, 3000.0, Some(k), 0);
        assert!(an.with_accel);
        assert!((an.total - 4.0).abs() < 1e-3, "{}", an.total); // 2 × (2 × 1 s)
        assert_eq!(an.time_end.len(), 3);
        // axis max speed lower than F: limited by $110
        let k2 = Kin {
            vmax: [3000.0; 3],
            accel: [10000.0; 3],
            junction: 0.01,
        };
        let t2 = analyze_kin(&p, 3000.0, Some(k2), 0).total;
        assert!((t2 - 4.0).abs() < 0.05, "{t2}");
        // straight line in 2 segments: no stop at the junction
        let q: Vec<String> = ["G1X50F6000", "X100"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let tq = analyze_kin(&q, 3000.0, Some(k), 0).total;
        assert!((tq - 2.0).abs() < 1e-3, "{tq}");
    }

    /// #53: drilling cycles are drawn as the holes they drill (feed down to Z, back
    /// up), not as one rapid to the bottom of the first hole.
    #[test]
    fn cycles_de_percage_dessines() {
        let l: Vec<String> = [
            "G90 G21 G54",
            "G0 X0 Y0 Z5",
            "G81 R2 Z-10 F100 X10 Y10",
            "X20",
            "G80",
            "G0 Z5",
            "G83 R2 Z-12 Q3 X40",
            "G80",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let an = analyze(&l, 3000.0);
        assert!(
            !an.segs
                .iter()
                .any(|s| s.rapid && s.b[2] < 0.0 && (s.a[0] != s.b[0] || s.a[1] != s.b[1])),
            "no rapid across below Z0"
        );
        // each hole: a feed line straight down to its bottom (#58: the line, no cylinder)
        for (x, y, z) in [
            (10.0, 10.0, -10.0),
            (20.0, 10.0, -10.0),
            (40.0, 10.0, -12.0),
        ] {
            assert!(
                an.segs.iter().any(|s| !s.rapid
                    && s.a[0] == x
                    && s.b[0] == x
                    && s.a[1] == y
                    && s.b[1] == y
                    && s.b[2] == z),
                "plunge at X{x} Y{y} to Z{z}"
            );
        }
        assert!(
            an.segs
                .iter()
                .filter(|s| !s.rapid && (s.a[0] - 40.0).abs() < 1e-6)
                .count()
                >= 4,
            "G83: pecks of 3"
        );
    }

    /// #19: a custom macro is drawn as its lines, one time entry for the call line.
    #[test]
    fn macro_perso_dessinee() {
        use crate::core::usermacro::{insert_global, UserMacro};
        // M177: used by this test only (the macros are global)
        insert_global(UserMacro {
            num: 177,
            title: "essai".into(),
            body: "G0 X5 Y5\nG1 Z-1 F100 (descente)\n".into(),
        });
        let l: Vec<String> = ["G0 X0 Y0 Z5", "M177", "G0 Z5"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let an = analyze(&l, 3000.0);
        assert_eq!(an.time_end.len(), 3);
        assert!(
            an.segs
                .iter()
                .any(|s| !s.rapid && s.line == 1 && s.b == [5.0, 5.0, -1.0]),
            "the macro moves, on line 2"
        );
    }

    /// G41 / G42 drawn as the compensated path (#32), not the program line.
    #[test]
    fn compensation_dessinee() {
        let p: Vec<String> = ["G0X-10Y-10", "G41D1G1X0Y-5F100", "Y20", "G40G1X-10Y30"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let tools = crate::core::comp::ToolRadii {
            dia: [(1, 6.0)].into_iter().collect(),
            current: 1,
        };
        let an = analyze_tools(&p, 3000.0, None, 0, Some(&tools));
        assert!(
            an.segs.iter().any(|s| s.line == 2
                && (s.b[0] + 3.0).abs() < 1e-3
                && (s.b[1] - 20.0).abs() < 1e-3),
            "{:?}",
            an.segs.iter().map(|s| (s.line, s.b)).collect::<Vec<_>>()
        );
        let raw = analyze(&p, 3000.0);
        assert!(raw.segs.iter().any(|s| s.line == 2 && s.b[0].abs() < 1e-3));
        // G41 is handled: no error any more
        assert!(
            check(&p)
                .iter()
                .all(|i| i.level != Level::Error || !i.msg.contains("G41")),
            "{:?}",
            check(&p)
        );
    }

    /// #32: a restart inside G41 / G42 starts from the compensated path, not from the
    /// coordinates written in the program.
    #[test]
    fn reprise_en_compensation() {
        let p: Vec<String> = [
            "G0X-10Y-10",
            "G41D1G1X0Y-5F100",
            "Y20",
            "X20",
            "G40G1X30Y30",
            "G0X0Y0",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            (0..6).map(|n| comp_active_at(&p, n)).collect::<Vec<_>>(),
            vec![false, false, true, true, true, false]
        );
        let tools = crate::core::comp::ToolRadii {
            dia: [(1, 6.0)].into_iter().collect(),
            current: 1,
        };
        let an = analyze_tools(&p, 3000.0, None, 0, Some(&tools));
        // line 4 (X20) starts at the end of "Y20" compensated: X-3 Y20, not X0 Y20
        let s = path_start(&an, 3).unwrap();
        assert!(
            (s[0] + 3.0).abs() < 1e-3 && (s[1] - 20.0).abs() < 1e-3,
            "{s:?}"
        );
        assert_eq!(scan_to(&p, 3).pos_mm[0], 0.0, "the program itself says X0");
    }

    /// FEED HOLD + JOG: rest of the cut block from the stop point.
    #[test]
    fn reste_du_bloc_coupe() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        // line, absolute
        let p = v(&["G21G90G0X0Y0Z1", "G1Z-1F200", "X10Y0", "M30"]);
        assert_eq!(
            hold_rest(&p, 2, [4.0, 0.0, -1.0], 0.0).unwrap(),
            "G21G90G1X10Y0Z-1F200"
        );
        // incremental: the end of the block in absolute
        let p = v(&["G21G90G0X0Y0Z1", "G1Z-1F200", "G91X10Y5", "M30"]);
        assert_eq!(
            hold_rest(&p, 2, [4.0, 2.0, -1.0], 0.0).unwrap(),
            "G21G90G1X10Y5Z-1F200"
        );
        // inch: in mm; DRY RUN: Z raised
        let p = v(&["G20G90G0X0Y0Z0", "G1X1F10", "M30"]);
        assert_eq!(
            hold_rest(&p, 1, [10.0, 0.0, 0.0], 5.0).unwrap(),
            "G21G90G1X25.4Y0Z5F254"
        );
        // arc IJ: same center (X10 Y0), I J from the stop point (X10 Y10)
        let p = v(&["G21G90G0X0Y0Z0", "G2X20Y0I10J0F100", "M30"]);
        assert_eq!(
            hold_rest(&p, 1, [10.0, 10.0, 0.0], 0.0).unwrap(),
            "G21G90G2X20Y0Z0I0J-10F100"
        );
        // arc R: same center
        let p = v(&["G21G90G0X0Y0Z0", "G3X20Y0R10F100", "M30"]);
        assert_eq!(
            hold_rest(&p, 1, [10.0, -10.0, 0.0], 0.0).unwrap(),
            "G21G90G3X20Y0Z0I0J10F100"
        );
        // modal arc and modal G0
        let p = v(&[
            "G21G90G0X0Y0Z0",
            "G2X20Y0I10J0F100",
            "X0Y0I-10J0",
            "G0X5",
            "Y5",
        ]);
        assert!(hold_rest(&p, 2, [10.0, -10.0, 0.0], 0.0)
            .unwrap()
            .starts_with("G21G90G2X0Y0"));
        assert_eq!(
            hold_rest(&p, 4, [5.0, 2.0, 0.0], 0.0).unwrap(),
            "G21G90G0X5Y5Z0"
        );
        // refused: cycle (written or modal), G47, macro, subprogram, G28
        let p = v(&[
            "G21G90G0X0Y0Z5",
            "G81X1Y1Z-3R1F100",
            "X2",
            "G80",
            "G47P0(A)X0Y0I1J0R1Z-0.1F100",
            "M101",
            "M98P10",
            "G28",
            "G0X1",
        ]);
        for n in [1, 2, 4, 5, 6, 7] {
            assert!(hold_rest(&p, n, [0.0; 3], 0.0).is_err(), "line {n}");
        }
        assert!(hold_rest(&p, 8, [0.5, 0.0, 5.0], 0.0).is_ok());
    }
}
