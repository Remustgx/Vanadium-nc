//! Cutter radius compensation G41 / G42 (#32), computed by the software.
//!
//! GRBL has no G41 / G42 (grblHAL only when built with CUTTER_COMP_ENABLE, `CCMP` in
//! `$I`). The whole program is read at once, so every move sees the next one (the
//! "lookahead" a controller needs): the compensated path replaces the program lines.
//!
//! - G41 = tool on the left of the travel, G42 = on the right, G40 = off.
//! - D = tool number in the TOOL table (radius = (Ø + Ø wear) / 2); no D: the tool in
//!   the spindle (last T).
//! - The first XY move after G41 / G42 (the entry, a straight line) ends on the
//!   compensated start of the next move; the first XY move after G40 (the exit, a
//!   straight line) starts from the compensated end of the last one.
//! - Outside corners: an arc of the tool radius around the corner; inside corners: the
//!   compensated moves are cut where they meet.
//! - With `native` (grblHAL `CCMP`): G41 / G42 are sent to the controller as G41.1 /
//!   G42.1 with the diameter of the TOOL table (D = diameter, no tool table needed).

use super::translate::Problem;
use crate::gcode;
use std::collections::HashMap;

type P = (f64, f64);

const EPS: f64 = 1e-9;

/// Tool diameters for the compensation (mm, Ø + Ø wear).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolRadii {
    /// Tool number → diameter + diameter wear (mm).
    pub dia: HashMap<u32, f64>,
    /// Tool in the spindle at the start (G41 without D before any T word).
    pub current: u32,
}

/// Lines replacing program lines (None: the line is sent as is), and the problems.
#[derive(Clone, Debug, Default)]
pub struct Prepared {
    pub table: Vec<Option<Vec<String>>>,
    pub problems: Vec<Problem>,
}

impl Prepared {
    pub fn lines(&self, n: usize) -> Option<&Vec<String>> {
        self.table.get(n).and_then(|o| o.as_ref())
    }

    pub fn problem(&self, n: usize) -> Option<&Problem> {
        self.problems.iter().find(|p| p.line == n)
    }
}

fn g10(w: &[(char, f64)]) -> Vec<i32> {
    w.iter()
        .filter(|(c, _)| *c == 'G')
        .map(|(_, v)| (v * 10.0).round() as i32)
        .collect()
}

/// The line turns the compensation on (G41, G42, G41.1, G42.1).
pub fn turns_on(w: &[(char, f64)]) -> bool {
    g10(w).iter().any(|g| matches!(g, 410 | 411 | 420 | 421))
}

/// The program uses G41 / G42 somewhere.
pub fn needed<S: AsRef<str>>(lines: &[S]) -> bool {
    lines.iter().any(|l| {
        let s = l.as_ref();
        (s.contains('4') && (s.contains('G') || s.contains('g')))
            && turns_on(&gcode::words(&gcode::clean_line(s)))
    })
}

/// Short number: 4 decimals, no trailing zeros.
fn num(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

fn word(c: char, v: f64) -> String {
    format!("{c}{}", num(v))
}

fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}
fn add(a: P, b: P) -> P {
    (a.0 + b.0, a.1 + b.1)
}
fn mul(a: P, k: f64) -> P {
    (a.0 * k, a.1 * k)
}
fn dot(a: P, b: P) -> f64 {
    a.0 * b.0 + a.1 * b.1
}
fn cross(a: P, b: P) -> f64 {
    a.0 * b.1 - a.1 * b.0
}
fn len(a: P) -> f64 {
    a.0.hypot(a.1)
}
fn unit(a: P) -> P {
    let l = len(a);
    if l < EPS {
        (0.0, 0.0)
    } else {
        (a.0 / l, a.1 / l)
    }
}
fn left(t: P) -> P {
    (-t.1, t.0)
}
fn dist(a: P, b: P) -> f64 {
    len(sub(a, b))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Geo {
    Line,
    Arc { c: P, ccw: bool },
}

/// One XY move of the program (program units, absolute work coordinates).
#[derive(Clone, Debug)]
struct Mv {
    line: usize,
    geo: Geo,
    a: P,
    b: P,
    /// Z before and after the move.
    za: Option<f64>,
    zb: Option<f64>,
    /// The line has a Z word.
    has_z: bool,
    /// 0, 10, 20, 30 (G0..G3).
    motion: i32,
    abs: bool,
    /// The other words of the line (F, S, M, G90…), written before the first move.
    rest: String,
}

impl Mv {
    fn tangent(&self, p: P) -> P {
        match self.geo {
            Geo::Line => unit(sub(self.b, self.a)),
            Geo::Arc { c, ccw } => {
                let r = sub(p, c);
                unit(if ccw { (-r.1, r.0) } else { (r.1, -r.0) })
            }
        }
    }
    fn t_start(&self) -> P {
        self.tangent(self.a)
    }
    fn t_end(&self) -> P {
        self.tangent(self.b)
    }
    fn full_circle(&self) -> bool {
        matches!(self.geo, Geo::Arc { .. }) && dist(self.a, self.b) < 1e-7
    }
}

/// Offset of a move: a line (point, direction) or a circle (center, radius).
#[derive(Clone, Copy, Debug)]
enum Prim {
    Line(P, P),
    Circ(P, f64),
}

fn intersect(a: Prim, b: Prim) -> Vec<P> {
    match (a, b) {
        (Prim::Line(p, u), Prim::Line(q, v)) => {
            let d = cross(u, v);
            if d.abs() < 1e-12 {
                return vec![];
            }
            let t = cross(sub(q, p), v) / d;
            vec![add(p, mul(u, t))]
        }
        (Prim::Line(p, u), Prim::Circ(c, r)) | (Prim::Circ(c, r), Prim::Line(p, u)) => {
            // |p + t u - c|² = r², u unit
            let f = sub(p, c);
            let bq = dot(f, u);
            let cq = dot(f, f) - r * r;
            let disc = bq * bq - cq;
            if disc < -1e-12 {
                return vec![];
            }
            let s = disc.max(0.0).sqrt();
            vec![add(p, mul(u, -bq + s)), add(p, mul(u, -bq - s))]
        }
        (Prim::Circ(c1, r1), Prim::Circ(c2, r2)) => {
            let d = dist(c1, c2);
            if d < 1e-12 || d > r1 + r2 + 1e-9 || d < (r1 - r2).abs() - 1e-9 {
                return vec![];
            }
            let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
            let h = (r1 * r1 - a * a).max(0.0).sqrt();
            let e = unit(sub(c2, c1));
            let m = add(c1, mul(e, a));
            vec![add(m, mul(left(e), h)), sub(m, mul(left(e), h))]
        }
    }
}

/// Sweep (0..2π] of an arc from `a` to `b` around `c`.
fn sweep(c: P, a: P, b: P, ccw: bool) -> f64 {
    let (aa, ab) = ((a.1 - c.1).atan2(a.0 - c.0), (b.1 - c.1).atan2(b.0 - c.0));
    let mut s = if ccw { ab - aa } else { aa - ab };
    while s <= 1e-9 {
        s += std::f64::consts::TAU;
    }
    while s > std::f64::consts::TAU + 1e-9 {
        s -= std::f64::consts::TAU;
    }
    s
}

/// What comes between two compensated moves.
enum Corner {
    /// Arc of the tool radius around the program corner (outside).
    Arc { c: P, ccw: bool },
    /// Straight line (rapid moves).
    Straight,
}

/// One compensated move: start and end on the offset path.
struct Out {
    s: P,
    e: P,
    /// Corner to go through before this move.
    corner: Option<(Corner, P)>,
}

/// One G41 / G42 block, from the entry to the exit.
struct Run {
    side: f64,
    r: f64,
    start_line: usize,
    entry: Option<Mv>,
    moves: Vec<Mv>,
    exit: Option<Mv>,
    /// Lines with only G41 / G42 / D / G40 words to strip (no XY move).
    strip: Vec<(usize, String)>,
    problem: Option<(usize, String)>,
}

fn code_of(side: f64) -> &'static str {
    if side > 0.0 {
        "G41"
    } else {
        "G42"
    }
}

#[derive(Clone)]
struct St {
    inch: bool,
    abs: bool,
    plane: i32,
    motion: i32,
    pos: [Option<f64>; 3],
    tool: u32,
    side: f64,
}

/// Formats a move: absolute or relative to `from` (G91).
/// A move line, and the point the controller really reaches: the coordinates as written
/// (4 decimals). In G91 the next increment starts from there, so the roundings never add up.
fn mv_line(
    motion: i32,
    to: P,
    z: Option<(f64, f64)>,
    from: P,
    center: Option<P>,
    abs: bool,
) -> (String, P) {
    let mut s = format!("G{}", motion / 10);
    let (x, y) = if abs { to } else { sub(to, from) };
    let (wx, wy) = (num(x), num(y));
    let read = |w: &str| w.parse::<f64>().unwrap_or(0.0);
    let reached = if abs {
        (read(&wx), read(&wy))
    } else {
        add(from, (read(&wx), read(&wy)))
    };
    s += &format!("X{wx}Y{wy}");
    if let Some((za, zb)) = z {
        s += &word('Z', if abs { zb } else { zb - za });
    }
    if let Some(c) = center {
        let ij = sub(c, from);
        s += &word('I', ij.0);
        s += &word('J', ij.1);
    }
    (s, reached)
}

/// Words of a line except motion, compensation and coordinates.
fn rest_of(w: &[(char, f64)], keep_g40: bool) -> String {
    let mut s = String::new();
    for (c, v) in w {
        let g = (v * 10.0).round() as i32;
        let skip = match c {
            'G' => matches!(g, 0 | 10 | 20 | 30 | 410 | 411 | 420 | 421) || (g == 400 && !keep_g40),
            'X' | 'Y' | 'Z' | 'I' | 'J' | 'K' | 'R' | 'D' | 'N' => true,
            _ => false,
        };
        if !skip {
            s += &if *c == 'G' && g % 10 != 0 {
                format!("G{}.{}", g / 10, g % 10)
            } else {
                word(*c, *v)
            };
        }
    }
    s
}

impl Run {
    fn fail(&mut self, line: usize, reason: String) {
        if self.problem.is_none() {
            self.problem = Some((line, reason));
        }
    }

    /// Compensated point of `p` on move `m` (tool on the `side`).
    fn off(&self, m: &Mv, p: P) -> P {
        add(p, mul(left(m.tangent(p)), self.side * self.r))
    }

    fn prim(&self, m: &Mv) -> Prim {
        match m.geo {
            Geo::Line => Prim::Line(self.off(m, m.a), m.t_start()),
            Geo::Arc { c, ccw } => Prim::Circ(
                c,
                dist(c, m.a) - if ccw { self.side } else { -self.side } * self.r,
            ),
        }
    }

    /// Fills the table with the lines of this block.
    fn finish(mut self, table: &mut [Option<Vec<String>>], problems: &mut Vec<Problem>) {
        let n = self.moves.len();
        // offset arcs must keep a radius
        let small: Vec<(usize, f64)> = self
            .moves
            .iter()
            .filter_map(|m| match m.geo {
                Geo::Arc { c, ccw }
                    if dist(c, m.a) - if ccw { self.side } else { -self.side } * self.r < 1e-6 =>
                {
                    Some((m.line, dist(c, m.a)))
                }
                _ => None,
            })
            .collect();
        for (l, rad) in small {
            let reason = t!(
                "{} : arc de rayon {} trop petit pour le rayon d'outil {} (côté intérieur)",
                "{}: arc of radius {} too small for the tool radius {} (inside)",
                code_of(self.side),
                num(rad),
                num(self.r)
            );
            self.fail(l, reason);
        }
        let mut outs: Vec<Out> = self
            .moves
            .iter()
            .map(|m| Out {
                s: self.off(m, m.a),
                e: self.off(m, m.b),
                corner: None,
            })
            .collect();
        for i in 1..n {
            let (a, b) = (&self.moves[i - 1], &self.moves[i]);
            let p = a.b;
            let (ta, tb) = (a.t_end(), b.t_start());
            let cr = cross(ta, tb);
            let turn = self.side * cr;
            if cr.abs() < 1e-9 && dot(ta, tb) > 0.0 {
                // same direction: nothing in between
                let q = self.off(a, p);
                outs[i - 1].e = q;
                outs[i].s = q;
            } else if turn > 1e-9 {
                // inside: the offset moves are cut where they meet
                let pts = intersect(self.prim(a), self.prim(b));
                match pts
                    .into_iter()
                    .min_by(|x, y| dist(*x, p).total_cmp(&dist(*y, p)))
                {
                    Some(x) if dist(x, p) < self.r * 50.0 + 1e-6 => {
                        outs[i - 1].e = x;
                        outs[i].s = x;
                    }
                    _ => {
                        let l = b.line;
                        self.fail(
                            l,
                            t!(
                                "{} : coin intérieur impossible avec le rayon d'outil {}",
                                "{}: inside corner impossible with the tool radius {}",
                                code_of(self.side),
                                num(self.r)
                            ),
                        );
                    }
                }
            } else {
                // outside (or a U-turn): around the corner
                let corner = if b.motion == 0 {
                    Corner::Straight
                } else {
                    Corner::Arc {
                        c: p,
                        ccw: self.side < 0.0,
                    }
                };
                outs[i].corner = Some((corner, outs[i - 1].e));
            }
        }
        // closed contour starting on an inside corner (a pocket started at a corner): the
        // entry and the exit would stop square to the first and last moves, inside the
        // other wall (the cutter bit up to a radius into it). Joined like any inside corner
        // (vérifs 2026-12-04; Haas / Fanuc leave it to the programmer)
        if n >= 2 && dist(self.moves[n - 1].b, self.moves[0].a) < 1e-3 {
            let (a, b) = (&self.moves[n - 1], &self.moves[0]);
            let p = b.a;
            let (ta, tb) = (a.t_end(), b.t_start());
            if self.side * cross(ta, tb) > 1e-9 {
                let pts = intersect(self.prim(a), self.prim(b));
                match pts
                    .into_iter()
                    .min_by(|x, y| dist(*x, p).total_cmp(&dist(*y, p)))
                {
                    Some(x) if dist(x, p) < self.r * 50.0 + 1e-6 => {
                        outs[n - 1].e = x;
                        outs[0].s = x;
                    }
                    _ => {
                        let l = b.line;
                        self.fail(
                            l,
                            t!(
                                "{} : coin intérieur impossible avec le rayon d'outil {}",
                                "{}: inside corner impossible with the tool radius {}",
                                code_of(self.side),
                                num(self.r)
                            ),
                        );
                    }
                }
            }
        }
        // a move cut too much would go backwards (the tool would cut the part)
        let short: Vec<usize> = self
            .moves
            .iter()
            .zip(&outs)
            .filter(|(m, o)| match m.geo {
                Geo::Line => dot(sub(o.e, o.s), m.t_start()) < -1e-7,
                Geo::Arc { c, ccw } => {
                    !m.full_circle()
                        && sweep(c, o.s, o.e, ccw) > sweep(c, m.a, m.b, ccw) + 1e-6
                        && dist(o.s, o.e) > 1e-6
                }
            })
            .map(|(m, _)| m.line)
            .collect();
        for l in short {
            self.fail(l, t!("{} : déplacement trop court pour le rayon d'outil {} (la fraise entaillerait la pièce)", "{}: move too short for the tool radius {} (the cutter would gouge the part)", code_of(self.side), num(self.r)));
        }
        if let Some((line, reason)) = self.problem.take() {
            let code = code_of(self.side).to_string();
            problems.push(Problem {
                line,
                code: code.clone(),
                reason: reason.clone(),
            });
            if line != self.start_line {
                problems.push(Problem {
                    line: self.start_line,
                    code,
                    reason,
                });
            }
            return;
        }
        for (l, s) in &self.strip {
            table[*l] = Some(if s.is_empty() {
                vec![]
            } else {
                vec![s.clone()]
            });
        }
        // entry: straight to the compensated start of the first move (or square to itself)
        let Some(entry) = &self.entry else { return };
        let entry_end = match outs.first() {
            Some(o) => o.s,
            None => self.off(entry, entry.b),
        };
        let mut at = entry.a;
        let emit = |m: &Mv, lines: Vec<String>, table: &mut [Option<Vec<String>>]| {
            let mut v = lines;
            if !m.rest.is_empty() {
                if let Some(f) = v.first_mut() {
                    *f = format!("{}{}", m.rest, f);
                } else {
                    v.push(m.rest.clone());
                }
            }
            table[m.line] = Some(v);
        };
        let z = |m: &Mv| m.has_z.then(|| (m.za.unwrap_or(0.0), m.zb.unwrap_or(0.0)));
        let (l, reached) = mv_line(entry.motion, entry_end, z(entry), at, None, entry.abs);
        emit(entry, vec![l], table);
        at = reached;
        for (m, o) in self.moves.iter().zip(&outs) {
            let mut v = Vec::new();
            if let Some((corner, _)) = &o.corner {
                // a corner too small to write: its arc would start and end on the same
                // written point, and GRBL would cut a whole circle (G2 X=start = 360°)
                let tiny = dist(at, o.s) < 1e-3;
                let (l, reached) = match corner {
                    Corner::Arc { .. } if tiny => mv_line(10, o.s, None, at, None, m.abs),
                    Corner::Arc { c, ccw } => {
                        mv_line(if *ccw { 30 } else { 20 }, o.s, None, at, Some(*c), m.abs)
                    }
                    Corner::Straight => mv_line(0, o.s, None, at, None, m.abs),
                };
                v.push(l);
                at = reached;
            }
            // same for a move cut down to almost nothing (unless the program asks for a circle)
            let (motion, center) = match m.geo {
                Geo::Arc { .. } if !m.full_circle() && dist(at, o.e) < 1e-3 => (10, None),
                Geo::Arc { c, .. } => (m.motion, Some(c)),
                Geo::Line => (m.motion, None),
            };
            let (l, reached) = mv_line(motion, o.e, z(m), at, center, m.abs);
            v.push(l);
            at = reached;
            emit(m, v, table);
        }
        // exit: from the compensated end, square to the last move
        if let Some(x) = &self.exit {
            let mut v = vec![mv_line(x.motion, x.b, z(x), at, None, x.abs).0];
            if let Some(f) = v.first_mut() {
                *f = format!("{}{}", x.rest, f);
            }
            table[x.line] = Some(v);
        }
    }
}

/// Reads the whole program: lines to replace (software compensation, or G41.1 / G42.1
/// for a controller with `native` compensation) and the problems.
pub fn compensate<S: AsRef<str>>(lines: &[S], tools: &ToolRadii, native: bool) -> Prepared {
    let mut table: Vec<Option<Vec<String>>> = vec![None; lines.len()];
    let mut problems: Vec<Problem> = Vec::new();
    let mut st = St {
        inch: false,
        abs: true,
        plane: 17,
        motion: 0,
        pos: [None; 3],
        tool: tools.current,
        side: 0.0,
    };
    let mut run: Option<Run> = None;
    let dia_of = |t: u32, inch: bool| {
        tools
            .dia
            .get(&t)
            .copied()
            .filter(|d| *d > 0.0)
            .map(|d| if inch { d / 25.4 } else { d })
    };

    for (i, raw) in lines.iter().enumerate() {
        let cl = gcode::clean_line(raw.as_ref());
        let cl = cl.strip_prefix('/').unwrap_or(&cl).to_string();
        if cl.is_empty() || cl.starts_with('$') {
            continue;
        }
        let w = gcode::words(&cl);
        let gs = g10(&w);
        let get = |c: char| w.iter().find(|(l, _)| *l == c).map(|(_, v)| *v);
        for g in &gs {
            match g {
                170 | 180 | 190 => st.plane = g / 10,
                200 => st.inch = true,
                210 => st.inch = false,
                900 => st.abs = true,
                910 => st.abs = false,
                0 | 10 | 20 | 30 => st.motion = *g,
                800 | 730 | 810..=890 => st.motion = *g,
                _ => {}
            }
        }
        if let Some(t) = get('T') {
            st.tool = t as u32;
        }
        let on = gs.iter().find_map(|g| match g {
            410 | 411 => Some(1.0),
            420 | 421 => Some(-1.0),
            _ => None,
        });
        let off = gs.contains(&400);

        // --- controller compensation (grblHAL CCMP): G41.1 / G42.1 with the diameter
        if native {
            if let Some(side) = on {
                let dynamic = gs.iter().any(|g| matches!(g, 411 | 421));
                if !dynamic {
                    let t = get('D').map_or(st.tool, |d| d as u32);
                    match dia_of(t, st.inch) {
                        Some(d) => {
                            let g = if side > 0.0 { "G41.1" } else { "G42.1" };
                            table[i] = Some(vec![format!("{}{g}D{}", native_words(&w), num(d))]);
                        }
                        None => problems.push(Problem {
                            line: i,
                            code: code_of(side).into(),
                            reason: no_tool(side, t),
                        }),
                    }
                }
            }
            track(&mut st, &w, &gs);
            continue;
        }

        // --- software compensation
        let mut stripped = false;
        if let Some(side) = on {
            if st.side != 0.0 {
                let r = run.get_or_insert_with(|| empty_run(side, 0.0, i));
                r.fail(
                    i,
                    t!(
                        "{} : compensation déjà active (G40 avant de la changer)",
                        "{}: compensation already active (G40 before changing it)",
                        code_of(side)
                    ),
                );
            } else {
                let dynamic = gs.iter().any(|g| matches!(g, 411 | 421));
                let t = get('D').map_or(st.tool, |d| d as u32);
                let dia = if dynamic {
                    get('D')
                } else {
                    dia_of(t, st.inch)
                };
                let mut r = empty_run(side, dia.unwrap_or(0.0) / 2.0, i);
                if dia.is_none() {
                    r.fail(i, no_tool(side, t));
                }
                if st.plane != 17 {
                    r.fail(
                        i,
                        t!(
                            "{} : seulement dans le plan XY (G17)",
                            "{}: XY plane (G17) only",
                            code_of(side)
                        ),
                    );
                }
                st.side = side;
                run = Some(r);
            }
            stripped = true;
        }
        let in_comp = st.side != 0.0 || off && run.is_some();
        if in_comp {
            if let Some(r) = run.as_mut() {
                let bad = gs.iter().find(|g| matches!(g, 280 | 281 | 300 | 301 | 530 | 920 | 921 | 100 | 470 | 730 | 810..=890 | 180 | 190 | 380..=389))
                    .map(|g| if g % 10 == 0 { format!("G{}", g / 10) } else { format!("G{}.{}", g / 10, g % 10) })
                    .or_else(|| w.iter().any(|(c, v)| *c == 'M' && (*v - 6.0).abs() < 1e-6).then(|| "M6".to_string()))
                    // a custom macro moves without compensation and the path would lose its position
                    .or_else(|| crate::core::usermacro::number_of(&w).map(|n| format!("M{n}")));
                if let Some(b) = bad {
                    r.fail(
                        i,
                        t!(
                            "{b} pas permis pendant la compensation {} : G40 d'abord",
                            "{b} not allowed while the compensation {} is on: G40 first",
                            code_of(r.side)
                        ),
                    );
                }
            }
        }
        // the move of the line
        let active = st.side != 0.0 || (off && run.is_some());
        if active {
            match motion_of(&st, &w, &gs, i) {
                Some(Ok(m)) if dist(m.a, m.b) > 1e-9 || m.full_circle() => {
                    stripped = false; // the move carries the other words of the line
                    let r = run.as_mut().expect("active block");
                    if off {
                        if matches!(m.geo, Geo::Arc { .. }) {
                            r.fail(i, t!("G40 : la sortie de compensation doit être une droite G0 / G1", "G40: the move leaving the compensation must be a straight G0 / G1"));
                        }
                        if r.entry.is_some() {
                            r.exit = Some(m);
                        }
                    } else if r.entry.is_none() {
                        if matches!(m.geo, Geo::Arc { .. }) {
                            r.fail(i, t!("{} : l'entrée en compensation doit être une droite G0 / G1", "{}: the move entering the compensation must be a straight G0 / G1", code_of(r.side)));
                        }
                        r.entry = Some(m);
                    } else {
                        r.moves.push(m);
                    }
                }
                Some(Err(e)) => run.as_mut().expect("active block").fail(i, e),
                _ => {}
            }
        }
        if stripped {
            if let Some(r) = run.as_mut() {
                r.strip.push((i, rest_of(&w, true) + &axes_of(&w)));
            }
        }
        if off {
            // G40 with or without an exit move: the block is done
            st.side = 0.0;
            if let Some(r) = run.take() {
                r.finish(&mut table, &mut problems);
            }
        }
        track(&mut st, &w, &gs);
    }
    if let Some(r) = run.take() {
        r.finish(&mut table, &mut problems);
    }
    Prepared { table, problems }
}

fn empty_run(side: f64, r: f64, line: usize) -> Run {
    Run {
        side,
        r,
        start_line: line,
        entry: None,
        moves: vec![],
        exit: None,
        strip: vec![],
        problem: None,
    }
}

fn no_tool(side: f64, t: u32) -> String {
    t!(
        "{} : T{} sans diamètre dans la table TOOL",
        "{}: T{} has no diameter in the TOOL table",
        code_of(side),
        t
    )
}

/// The words of a line without G41 / G42 / G41.1 / G42.1 / D (N dropped).
fn native_words(w: &[(char, f64)]) -> String {
    let mut s = String::new();
    for (c, v) in w {
        let g = (v * 10.0).round() as i32;
        if (*c == 'G' && matches!(g, 410 | 411 | 420 | 421)) || matches!(c, 'D' | 'N') {
            continue;
        }
        s += &if *c == 'G' && g % 10 != 0 {
            format!("G{}.{}", g / 10, g % 10)
        } else {
            word(*c, *v)
        };
    }
    s
}

/// The X Y Z I J K R words of a line, as written.
fn axes_of(w: &[(char, f64)]) -> String {
    w.iter()
        .filter(|(c, _)| matches!(c, 'X' | 'Y' | 'Z' | 'I' | 'J' | 'K' | 'R'))
        .map(|(c, v)| word(*c, *v))
        .collect()
}

/// The XY move of a line in the current state, if it has one.
fn motion_of(st: &St, w: &[(char, f64)], gs: &[i32], line: usize) -> Option<Result<Mv, String>> {
    if gs.iter().any(|g| {
        matches!(
            g,
            280 | 281 | 300 | 301 | 530 | 920 | 921 | 100 | 430 | 431 | 490
        )
    }) {
        return None;
    }
    if !matches!(st.motion, 0 | 10 | 20 | 30) {
        return None;
    }
    let get = |c: char| w.iter().find(|(l, _)| *l == c).map(|(_, v)| *v);
    let (x, y, z) = (get('X'), get('Y'), get('Z'));
    let arc = matches!(st.motion, 20 | 30);
    if x.is_none()
        && y.is_none()
        && z.is_none()
        && !(arc && (get('I').is_some() || get('J').is_some()))
    {
        return None;
    }
    let tgt = |k: usize, v: Option<f64>| -> Option<f64> {
        match v {
            Some(v) if st.abs => Some(v),
            Some(v) => st.pos[k].map(|p| p + v),
            None => st.pos[k],
        }
    };
    let (Some(ax), Some(ay)) = (st.pos[0], st.pos[1]) else {
        if x.is_none() && y.is_none() && !arc {
            return None; // Z only
        }
        return Some(Err(t!(
            "position X Y inconnue avant la compensation : fais d'abord un mouvement X Y",
            "unknown X Y position before the compensation: make an X Y move first"
        )));
    };
    // G91: the Z of the line is rewritten from the start Z, which must be known
    if !st.abs && z.is_some() && st.pos[2].is_none() {
        return Some(Err(t!(
            "position Z inconnue en G91 pendant la compensation : fais d'abord un mouvement Z en G90",
            "unknown Z position in G91 during the compensation: make a Z move in G90 first"
        )));
    }
    let (Some(bx), Some(by)) = (tgt(0, x), tgt(1, y)) else {
        return Some(Err(t!(
            "position X Y inconnue pendant la compensation",
            "unknown X Y position during the compensation"
        )));
    };
    let (a, b) = ((ax, ay), (bx, by));
    let geo = if arc {
        let ccw = st.motion == 30;
        let c = if let Some(r) = get('R') {
            let (dx, dy) = sub(b, a);
            let d2 = dx * dx + dy * dy;
            let h2 = 4.0 * r * r - d2;
            if h2 < -1e-9 || d2 < 1e-18 {
                return Some(Err(t!("arc R impossible", "impossible R arc")));
            }
            let mut h = -(h2.max(0.0)).sqrt() / d2.sqrt();
            if ccw {
                h = -h;
            }
            if r < 0.0 {
                h = -h;
            }
            add(a, ((dx - dy * h) / 2.0, (dy + dx * h) / 2.0))
        } else {
            add(a, (get('I').unwrap_or(0.0), get('J').unwrap_or(0.0)))
        };
        if dist(c, a) < 1e-9 || (dist(c, a) - dist(c, b)).abs() > 1e-3 * dist(c, a).max(1.0) {
            return Some(Err(t!(
                "arc G{} invalide (centre I J ou R manquant ou faux)",
                "invalid G{} arc (center I J or R missing or wrong)",
                st.motion / 10
            )));
        }
        Geo::Arc { c, ccw }
    } else {
        Geo::Line
    };
    Some(Ok(Mv {
        line,
        geo,
        a,
        b,
        za: st.pos[2],
        zb: tgt(2, z),
        has_z: z.is_some(),
        motion: st.motion,
        abs: st.abs,
        rest: rest_of(w, true),
    }))
}

/// Program position after the line (unknown after G28, G53, G92, G10…).
fn track(st: &mut St, w: &[(char, f64)], gs: &[i32]) {
    if gs.iter().any(|g| {
        matches!(
            g,
            280 | 281 | 300 | 301 | 530 | 920 | 921 | 100 | 382 | 383 | 384 | 385
        )
    }) {
        st.pos = [None; 3];
        return;
    }
    if gs.iter().any(|g| matches!(g, 430 | 431 | 490)) {
        return;
    }
    if !matches!(st.motion, 0 | 10 | 20 | 30) {
        // drilling cycles: X Y are the holes, Z / R the depth
        for (k, c) in ['X', 'Y'].into_iter().enumerate() {
            if let Some(v) = w.iter().find(|(l, _)| *l == c).map(|(_, v)| *v) {
                st.pos[k] = if st.abs {
                    Some(v)
                } else {
                    st.pos[k].map(|p| p + v)
                };
            }
        }
        st.pos[2] = None;
        return;
    }
    for (k, c) in ['X', 'Y', 'Z'].into_iter().enumerate() {
        if let Some(v) = w.iter().find(|(l, _)| *l == c).map(|(_, v)| *v) {
            st.pos[k] = if st.abs {
                Some(v)
            } else {
                st.pos[k].map(|p| p + v)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools(d: &[(u32, f64)], current: u32) -> ToolRadii {
        ToolRadii {
            dia: d.iter().copied().collect(),
            current,
        }
    }

    fn run(p: &[&str], t: &ToolRadii) -> Prepared {
        compensate(p, t, false)
    }

    /// The compensated program: the replacement lines, or the line itself.
    fn flat(p: &[&str], pr: &Prepared) -> Vec<String> {
        p.iter()
            .enumerate()
            .flat_map(|(i, l)| pr.lines(i).cloned().unwrap_or_else(|| vec![l.to_string()]))
            .collect()
    }

    /// Points reached by the XY moves (absolute programs).
    fn ends(lines: &[String]) -> Vec<(f64, f64, i32)> {
        let mut out = vec![];
        let (mut x, mut y) = (0.0, 0.0);
        for l in lines {
            let w = gcode::words(l);
            let g = w
                .iter()
                .filter(|(c, _)| *c == 'G')
                .map(|(_, v)| (v * 10.0).round() as i32)
                .find(|g| matches!(g, 0 | 10 | 20 | 30));
            let get = |c: char| w.iter().find(|(l, _)| *l == c).map(|(_, v)| *v);
            if get('X').is_some() || get('Y').is_some() {
                x = get('X').unwrap_or(x);
                y = get('Y').unwrap_or(y);
                out.push((x, y, g.unwrap_or(-1)));
            }
        }
        out
    }

    fn near(a: (f64, f64, i32), x: f64, y: f64) -> bool {
        (a.0 - x).abs() < 1e-3 && (a.1 - y).abs() < 1e-3
    }

    /// OUTSIDE of a square, G41 clockwise: offset by the radius, an arc around every
    /// corner, exit square to the last side.
    #[test]
    fn carre_exterieur_g41() {
        let p = [
            "G90 G21 G17",
            "G0 X-10 Y-10",
            "G41 D1 G1 X0 Y-5 F100",
            "Y20",
            "X20",
            "Y0",
            "X-5",
            "G40 G1 X-10 Y-10",
            "M30",
        ];
        let pr = run(&p, &tools(&[(1, 6.0)], 0));
        assert!(pr.problems.is_empty(), "{:?}", pr.problems);
        let out = flat(&p, &pr);
        let e = ends(&out);
        let want = [
            (-10.0, -10.0),
            (-3.0, -5.0),
            (-3.0, 20.0),
            (0.0, 23.0),
            (20.0, 23.0),
            (23.0, 20.0),
            (23.0, 0.0),
            (20.0, -3.0),
            (-5.0, -3.0),
            (-10.0, -10.0),
        ];
        assert_eq!(e.len(), want.len(), "{out:#?}");
        for (k, (x, y)) in want.iter().enumerate() {
            assert!(
                near(e[k], *x, *y),
                "point {k}: {:?} ≠ ({x}, {y})\n{out:#?}",
                e[k]
            );
        }
        // the corners: G2 arcs of the tool radius around the corner
        assert!(out.iter().any(|l| l.starts_with("G2X0Y23I3J0")), "{out:#?}");
        assert_eq!(out.iter().filter(|l| l.starts_with("G2")).count(), 3);
        assert!(
            !out.iter().any(|l| l.contains("G41") || l.contains('D')),
            "{out:#?}"
        );
        // F kept on its line, G40 on the exit
        assert!(out.iter().any(|l| l.contains("F100")));
        assert!(out.iter().any(|l| l.contains("G40")));
        // G42 on the same path: the other side (inside, corners cut)
        let p2 = [
            "G0 X-10 Y-10",
            "G42 D1 G1 X0 Y-5",
            "Y20",
            "X20",
            "G40 G1 X30 Y30",
        ];
        let out = flat(&p2, &run(&p2, &tools(&[(1, 6.0)], 0)));
        let e = ends(&out);
        assert!(
            near(e[1], 3.0, -5.0) && near(e[2], 3.0, 17.0) && near(e[3], 20.0, 17.0),
            "{out:#?}"
        );
    }

    /// Inside pocket, G41 counter-clockwise: the corners are cut where the offset sides
    /// meet, no arc.
    #[test]
    fn poche_interieure() {
        let p = [
            "G0 X10 Y10",
            "G41 D1 G1 X10 Y0 F200",
            "X20",
            "Y20",
            "X0",
            "Y0",
            "X10",
            "G40 G1 X10 Y10",
        ];
        let pr = run(&p, &tools(&[(1, 6.0)], 0));
        assert!(pr.problems.is_empty(), "{:?}", pr.problems);
        let out = flat(&p, &pr);
        let e = ends(&out);
        let want = [
            (10.0, 10.0),
            (10.0, 3.0),
            (17.0, 3.0),
            (17.0, 17.0),
            (3.0, 17.0),
            (3.0, 3.0),
            (10.0, 3.0),
            (10.0, 10.0),
        ];
        assert_eq!(e.len(), want.len(), "{out:#?}");
        for (k, (x, y)) in want.iter().enumerate() {
            assert!(near(e[k], *x, *y), "point {k}: {:?}\n{out:#?}", e[k]);
        }
        assert!(!out
            .iter()
            .any(|l| l.starts_with("G2") || l.starts_with("G3")));
    }

    /// Arc: G42 outside a full circle grows its radius, G41 inside shrinks it; too small
    /// for the tool: refused.
    #[test]
    fn arc_compense() {
        let p = [
            "G0 X20 Y0",
            "G42 D1 G1 X10 Y0",
            "G3 X10 Y0 I-10 J0",
            "G40 G1 X20 Y0",
        ];
        let pr = run(&p, &tools(&[(1, 6.0)], 0));
        assert!(pr.problems.is_empty(), "{:?}", pr.problems);
        let out = flat(&p, &pr);
        assert!(out.iter().any(|l| l == "G1X13Y0"), "{out:#?}");
        assert!(out.iter().any(|l| l == "G3X13Y0I-13J0"), "{out:#?}");
        let p = [
            "G0 X0 Y0",
            "G41 D1 G1 X10 Y0",
            "G3 X10 Y0 I-10 J0",
            "G40 G1 X0 Y0",
        ];
        let out = flat(&p, &run(&p, &tools(&[(1, 6.0)], 0)));
        assert!(out.iter().any(|l| l == "G3X7Y0I-7J0"), "{out:#?}");
        // Ø 24 inside a R10 circle
        let pr = run(&p, &tools(&[(1, 24.0)], 0));
        assert!(
            pr.problems
                .iter()
                .any(|p| p.line == 2 && p.reason.contains("trop petit")),
            "{:?}",
            pr.problems
        );
        assert!(
            pr.problem(1).is_some(),
            "the start of the block is blocked too"
        );
    }

    /// R arcs and a line meeting an arc inside.
    #[test]
    fn arc_r_et_coin_interieur() {
        // half circle R10 on top of a line, G41 counter-clockwise (inside)
        let p = [
            "G0 X0 Y5",
            "G41 D1 G1 X0 Y0",
            "X20",
            "G3 X0 Y0 R10",
            "G40 G1 X0 Y5",
        ];
        let pr = run(&p, &tools(&[(1, 4.0)], 0));
        assert!(pr.problems.is_empty(), "{:?}", pr.problems);
        let out = flat(&p, &pr);
        // the line at y = 2 meets the offset circle R8 around (10, 0)
        let x = 10.0 + (64.0f64 - 4.0).sqrt();
        let e = ends(&out);
        assert!(near(e[2], x, 2.0), "{:?}\n{out:#?}", e[2]);
        assert!(
            out.iter().any(|l| l.starts_with("G3") && l.contains("I-")),
            "{out:#?}"
        );
    }

    /// The wear is in the diameter given to the compensation: Ø 6 + 0.2 → offset 3.1.
    #[test]
    fn usure_change_le_rayon() {
        let p = ["G0 X-10 Y-10", "G41 D1 G1 X0 Y-5", "Y20", "G40 G1 X-10 Y30"];
        let out = flat(&p, &run(&p, &tools(&[(1, 6.2)], 0)));
        assert!(near(ends(&out)[1], -3.1, -5.0), "{out:#?}");
    }

    /// D = tool number; no D: the tool in the spindle (T word, or the current tool).
    #[test]
    fn d_ou_outil_actif() {
        let t = tools(&[(1, 6.0), (2, 10.0)], 2);
        let p = ["G0 X-10 Y-10", "G41 D1 G1 X0 Y-5", "Y20", "G40 G1 X-10 Y30"];
        assert!(near(ends(&flat(&p, &run(&p, &t)))[1], -3.0, -5.0));
        let p = ["G0 X-10 Y-10", "G41 G1 X0 Y-5", "Y20", "G40 G1 X-10 Y30"];
        assert!(
            near(ends(&flat(&p, &run(&p, &t)))[1], -5.0, -5.0),
            "current tool T2"
        );
        let p = [
            "T1",
            "G0 X-10 Y-10",
            "G41 G1 X0 Y-5",
            "Y20",
            "G40 G1 X-10 Y30",
        ];
        assert!(near(ends(&flat(&p, &run(&p, &t)))[1], -3.0, -5.0), "T word");
        let p = ["G0 X-10 Y-10", "G41 D7 G1 X0 Y-5", "Y20", "G40 G1 X-10 Y30"];
        let pr = run(&p, &t);
        assert!(
            pr.problem(1).is_some_and(|p| p.reason.contains("T7")),
            "{:?}",
            pr.problems
        );
    }

    /// G40: what follows is not touched; G41 alone on its line is removed.
    #[test]
    fn g40_et_lignes_seules() {
        let p = [
            "G0 X-10 Y-10",
            "G41 D1",
            "G1 X0 Y-5 F100",
            "Z-2",
            "Y20",
            "G40",
            "G1 X-10 Y30",
            "X50",
        ];
        let pr = run(&p, &tools(&[(1, 6.0)], 0));
        assert!(pr.problems.is_empty(), "{:?}", pr.problems);
        assert_eq!(pr.lines(1), Some(&vec![]), "G41 D1 alone: nothing sent");
        assert!(pr.lines(3).is_none(), "Z alone: as is");
        assert!(pr.lines(5).is_none(), "G40 alone: as is");
        assert!(
            pr.lines(6).is_none() && pr.lines(7).is_none(),
            "after G40: as is"
        );
        let out = flat(&p, &pr);
        assert!(
            near(ends(&out)[2], -3.0, 20.0),
            "last move ends square: {out:#?}"
        );
    }

    /// Refused: entry on an arc, a drilling cycle or G28 while compensating, another
    /// plane, a side change without G40.
    #[test]
    fn refus() {
        let t = tools(&[(1, 6.0)], 1);
        let bad = |p: &[&str], what: &str| {
            let pr = run(p, &t);
            assert!(
                pr.problems.iter().any(|x| x.reason.contains(what)),
                "{p:?}: {:?}",
                pr.problems
            );
        };
        bad(
            &["G0 X0 Y0", "G41 D1 G2 X10 Y0 I5 J0", "G40 G1 X0 Y0"],
            "droite",
        );
        bad(
            &[
                "G0 X0 Y0",
                "G41 D1 G1 X10 Y0",
                "G81 X5 Y5 Z-1 R1",
                "G80",
                "G40 G1 X0 Y0",
            ],
            "G81",
        );
        bad(&["G0 X0 Y0", "G41 D1 G1 X10 Y0", "G28", "G40"], "G28");
        // audit 2026-12-03 (2): custom macro, G91 Z with an unknown start Z
        bad(
            &["G0 X0 Y0", "G41 D1 G1 X10 Y0", "M101", "G40 G1 X0 Y0"],
            "M101",
        );
        bad(
            &[
                "G0 X0 Y0",
                "G91",
                "G41 D1 G1 X10 Y0",
                "G1 X10 Z-1",
                "G40 G1 X-10 Y0",
            ],
            "Z inconnue",
        );
        bad(&["G18", "G0 X0 Y0", "G41 D1 G1 X10 Y0", "G40"], "G17");
        bad(
            &["G0 X0 Y0", "G41 D1 G1 X10 Y0", "G42 D1 G1 X20", "G40"],
            "déjà active",
        );
        bad(&["G41 D1 G1 X10 Y0", "Y10", "G40"], "inconnue");
        bad(
            &[
                "G0 X0 Y0",
                "G41 D1 G1 X10 Y0",
                "G2 X20 Y-10 I0 J-10",
                "X0",
                "G40 G1 X0 Y0",
            ],
            "arc G2 invalide",
        );
        // a side shorter than the radius on an inside corner
        bad(
            &[
                "G0 X10 Y10",
                "G41 D1 G1 X10 Y0",
                "X12",
                "Y20",
                "G40 G1 X10 Y10",
            ],
            "trop court",
        );
    }

    /// G91: the compensated moves stay incremental.
    #[test]
    fn incremental() {
        let p = [
            "G0 X-10 Y-10",
            "G91",
            "G41 D1 G1 X10 Y5",
            "Y25",
            "G40 G1 X-10 Y10",
            "G90",
        ];
        let pr = run(&p, &tools(&[(1, 6.0)], 0));
        assert!(pr.problems.is_empty(), "{:?}", pr.problems);
        assert_eq!(pr.lines(2), Some(&vec!["G1X7Y5".to_string()]));
        assert_eq!(pr.lines(3), Some(&vec!["G1X0Y25".to_string()]));
        assert_eq!(pr.lines(4), Some(&vec!["G40G1X-7Y10".to_string()]));
        // G91 with a known Z: the Z stays incremental
        let p = [
            "G0 X-10 Y-10 Z5",
            "G91",
            "G41 D1 G1 X10 Y5",
            "Y25 Z-1",
            "G40 G1 X-10 Y10",
            "G90",
        ];
        let pr = run(&p, &tools(&[(1, 6.0)], 0));
        assert!(pr.problems.is_empty(), "{:?}", pr.problems);
        assert_eq!(pr.lines(3), Some(&vec!["G1X0Y25Z-1".to_string()]));
    }

    /// grblHAL with CCMP: G41 D1 → G41.1 with the diameter, nothing else touched.
    #[test]
    fn carte_avec_ccmp() {
        let p = [
            "G0 X-10 Y-10",
            "G41 D1 G1 X0 Y-5 F100",
            "Y20",
            "G40 G1 X-10 Y30",
        ];
        let pr = compensate(&p, &tools(&[(1, 6.2)], 0), true);
        assert!(pr.problems.is_empty());
        assert_eq!(pr.lines(1), Some(&vec!["G1X0Y-5F100G41.1D6.2".to_string()]));
        assert!(pr.lines(2).is_none() && pr.lines(3).is_none());
        // inch program: the diameter in inches
        let p = ["G20", "G42 D1 G1 X0 Y0"];
        let pr = compensate(&p, &tools(&[(1, 6.35)], 0), true);
        assert_eq!(pr.lines(1), Some(&vec!["G1X0Y0G42.1D0.25".to_string()]));
    }

    /// Vérifs 2026-12-04: a pocket started at a corner. The entry and the exit stop on the
    /// joined inside corner (3, 3), not square to the first / last side, inside the other
    /// wall (the cutter bit 3 mm into it).
    #[test]
    fn poche_depart_dans_un_coin() {
        let p = [
            "G0 X10 Y10",
            "G41 D1 G1 X0 Y0 F200",
            "X20",
            "Y20",
            "X0",
            "Y0",
            "G40 G1 X10 Y10",
        ];
        let pr = run(&p, &tools(&[(1, 6.0)], 0));
        assert!(pr.problems.is_empty(), "{:?}", pr.problems);
        let out = flat(&p, &pr);
        let e = ends(&out);
        let want = [
            (10.0, 10.0),
            (3.0, 3.0),
            (17.0, 3.0),
            (17.0, 17.0),
            (3.0, 17.0),
            (3.0, 3.0),
            (10.0, 10.0),
        ];
        assert_eq!(e.len(), want.len(), "{out:#?}");
        for (k, (x, y)) in want.iter().enumerate() {
            assert!(near(e[k], *x, *y), "point {k}: {:?}\n{out:#?}", e[k]);
        }
        // the same contour from outside (G42): outside corner, nothing changes
        let p2 = [
            "G0 X-10 Y-10",
            "G42 D1 G1 X0 Y0 F200",
            "X20",
            "Y20",
            "X0",
            "Y0",
            "G40 G1 X-10 Y-10",
        ];
        let out2 = flat(&p2, &run(&p2, &tools(&[(1, 6.0)], 0)));
        let e2 = ends(&out2);
        assert!(
            near(e2[1], 0.0, -3.0) && near(e2[e2.len() - 2], -3.0, 0.0),
            "{out2:#?}"
        );
    }

    /// Vérifs 2026-12-04: an outside corner too small to write (two moves almost in line):
    /// its arc started and ended on the same written point, and GRBL cut a whole circle.
    #[test]
    fn coin_minuscule_pas_de_cercle() {
        let p = [
            "G0 X-10 Y10",
            "G41 D1 G1 X0 Y0 F200",
            "X20",
            "X40 Y-0.0001",
            "G40 G1 X50 Y10",
        ];
        let pr = run(&p, &tools(&[(1, 6.0)], 0));
        assert!(pr.problems.is_empty(), "{:?}", pr.problems);
        let out = flat(&p, &pr);
        assert!(
            !out.iter()
                .any(|l| l.starts_with("G2") || l.starts_with("G3")),
            "{out:#?}"
        );
    }

    /// Vérifs 2026-12-04: in G91 the written increments (4 decimals) never add up their
    /// roundings: after 200 compensated moves the tool is where the program says.
    #[test]
    fn incremental_sans_derive() {
        let mut p = vec![
            "G21 G90 G0 X0 Y-10".to_string(),
            "G41 D1 G1 X0 Y0 F200".to_string(),
            "G91".to_string(),
        ];
        for k in 0..200 {
            let _ = k;
            p.push("G1 X0.12345".into());
        }
        p.push("G90".into());
        p.push("G40 G1 X30 Y-10".into());
        let pr = compensate(&p, &tools(&[(1, 6.0)], 0), false);
        assert!(pr.problems.is_empty(), "{:?}", pr.problems);
        // follow the written lines: absolute until G91, then the increments
        let (mut x, mut abs) = (0.0f64, true);
        for (i, l) in p.iter().enumerate() {
            for out in pr.lines(i).cloned().unwrap_or_else(|| vec![l.clone()]) {
                let w = gcode::words(&out);
                if w.iter().any(|(c, v)| *c == 'G' && *v == 91.0) {
                    abs = false;
                }
                if w.iter().any(|(c, v)| *c == 'G' && *v == 90.0) {
                    abs = true;
                }
                if i == p.len() - 1 {
                    break; // the exit: stop on the compensated end of the last move
                }
                if let Some((_, v)) = w.iter().find(|(c, _)| *c == 'X') {
                    x = if abs { *v } else { x + v };
                }
            }
        }
        let want = 200.0 * 0.12345;
        assert!((x - want).abs() < 1e-4, "x {x} ≠ {want}");
    }

    /// Vérifs 2026-12-04: G47 inside a compensation is refused (it went out mixed with the
    /// compensated move, the controller refused the line).
    #[test]
    fn g47_refuse_pendant_compensation() {
        let p = [
            "G0 X-10 Y-10",
            "G41 D1 G1 X0 Y0 F200",
            "G47 P0 (A) X5 Y5 R2 Z-1 F100",
            "X20",
            "G40 G1 X30 Y-10",
        ];
        let pr = run(&p, &tools(&[(1, 6.0)], 0));
        assert!(
            pr.problems
                .iter()
                .any(|q| q.line == 2 && q.reason.contains("G47")),
            "{:?}",
            pr.problems
        );
    }
}
