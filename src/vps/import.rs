//! IMPORT DXF/SVG toolpaths (#30): the contours of the drawing, offset by the tool
//! radius with `cavalier_contours`, written as G0/G1/G2/G3 (arcs stay arcs), with
//! pockets around islands, on-line marking and tabs on the closed contours (count per contour, #46).

use super::*;
use crate::drawing::{curve, inside, Imported, Role};
use cavalier_contours::polyline::{PlineOrientation, PlineSource, PlineSourceMut, Polyline};
use cavalier_contours::shape_algorithms::{Shape, ShapeOffsetOptions};

type P = (f64, f64);

fn dist(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// One move of a toolpath: straight (bulge 0) or arc (bulge = tan(sweep / 4), > 0 counterclockwise).
#[derive(Clone, Copy, Debug)]
struct Seg {
    a: P,
    b: P,
    bulge: f64,
}

impl Seg {
    fn is_arc(&self) -> bool {
        self.bulge.abs() > 1e-12
    }

    /// Signed sweep angle (radians).
    fn sweep(&self) -> f64 {
        4.0 * self.bulge.atan()
    }

    fn center(&self) -> P {
        let (cx, cy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        let k = (1.0 - self.bulge * self.bulge) / (4.0 * self.bulge);
        (
            (self.a.0 + self.b.0) / 2.0 - cy * k,
            (self.a.1 + self.b.1) / 2.0 + cx * k,
        )
    }

    fn radius(&self) -> f64 {
        dist(self.center(), self.a)
    }

    fn len(&self) -> f64 {
        if self.is_arc() {
            self.radius() * self.sweep().abs()
        } else {
            dist(self.a, self.b)
        }
    }

    /// Point at the fraction f (0..1) of the move.
    fn at(&self, f: f64) -> P {
        if !self.is_arc() {
            return (
                self.a.0 + (self.b.0 - self.a.0) * f,
                self.a.1 + (self.b.1 - self.a.1) * f,
            );
        }
        let c = self.center();
        let (s, co) = (self.sweep() * f).sin_cos();
        let (dx, dy) = (self.a.0 - c.0, self.a.1 - c.1);
        (c.0 + dx * co - dy * s, c.1 + dx * s + dy * co)
    }

    /// The two halves at the fraction f.
    fn split(&self, f: f64) -> (Seg, Seg) {
        let m = self.at(f);
        let q = self.bulge.atan();
        (
            Seg {
                a: self.a,
                b: m,
                bulge: (q * f).tan(),
            },
            Seg {
                a: m,
                b: self.b,
                bulge: (q * (1.0 - f)).tan(),
            },
        )
    }

    /// Unit direction of travel at the start (f = 0) or the end (f = 1).
    fn tangent(&self, f: f64) -> P {
        let (x, y) = if self.is_arc() {
            let c = self.center();
            let p = if f < 0.5 { self.a } else { self.b };
            let (rx, ry) = (p.0 - c.0, p.1 - c.1);
            if self.bulge > 0.0 {
                (-ry, rx)
            } else {
                (ry, -rx)
            }
        } else {
            (self.b.0 - self.a.0, self.b.1 - self.a.1)
        };
        let l = x.hypot(y).max(1e-300);
        (x / l, y / l)
    }
}

/// Moves of a polyline (with the closing move when closed), tiny ones dropped.
fn segs(p: &Polyline<f64>) -> Vec<Seg> {
    p.iter_segments()
        .map(|(v1, v2)| Seg {
            a: (v1.x, v1.y),
            b: (v2.x, v2.y),
            bulge: v1.bulge,
        })
        .filter(|s| dist(s.a, s.b) > 1e-9)
        .collect()
}

/// Closed path starting in the middle of its longest straight move (not in a corner).
fn start_mid_longest_line(s: Vec<Seg>) -> Vec<Seg> {
    let best = s
        .iter()
        .enumerate()
        .filter(|(_, g)| !g.is_arc())
        .max_by(|a, b| a.1.len().total_cmp(&b.1.len()))
        .map(|(i, _)| i);
    let Some(i) = best else { return s };
    let (h1, h2) = s[i].split(0.5);
    let mut out = vec![h2];
    out.extend_from_slice(&s[i + 1..]);
    out.extend_from_slice(&s[..i]);
    out.push(h1);
    out
}

fn oriented(p: &Polyline<f64>, ccw: bool) -> Polyline<f64> {
    let mut p = p.clone();
    if (p.orientation() == PlineOrientation::CounterClockwise) != ccw {
        p.invert_direction_mut();
    }
    p
}

/// Closed polyline offset by d towards the outside or the inside, results turning `ccw`.
fn offset(p: &Polyline<f64>, d: f64, outward: bool, ccw: bool) -> Vec<Polyline<f64>> {
    // positive offset = to the left of the direction of travel = inside of a counterclockwise loop
    let left_is_inside = p.orientation() == PlineOrientation::CounterClockwise;
    let sign = if left_is_inside != outward { 1.0 } else { -1.0 };
    p.parallel_offset(sign * d)
        .iter()
        .map(|q| oriented(q, ccw))
        .collect()
}

/// Z along a path: knots (path length, Z arriving, Z leaving), straight between knots.
type Knots = Vec<(f64, f64, f64)>;

fn z_at(k: &Knots, s: f64, z: f64) -> f64 {
    let mut prev = (0.0, z);
    for &(ks, zl, zr) in k {
        if s <= ks {
            return if ks - prev.0 < 1e-12 {
                zl
            } else {
                prev.1 + (zl - prev.1) * (s - prev.0) / (ks - prev.0)
            };
        }
        prev = (ks, zr);
    }
    prev.1
}

/// Z just before and just after the path length s (a knot can be a step).
fn z_lr(k: &Knots, s: f64, z: f64) -> (f64, f64) {
    match k.iter().find(|q| (q.0 - s).abs() <= 1e-9) {
        Some(&(_, zl, zr)) => (zl, zr),
        None => (z_at(k, s, z), z_at(k, s, z)),
    }
}

/// The highest of several Z profiles (knots, Z before the first knot) from 0 to `end`,
/// as knots: a helix and the tabs over it (#47).
fn envelope(profiles: &[(Knots, f64)], end: f64) -> Knots {
    let dedup = |v: &mut Vec<f64>| {
        v.retain(|s| (0.0..=end).contains(s));
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    };
    let mut ss: Vec<f64> = profiles
        .iter()
        .flat_map(|(k, _)| k.iter().map(|q| q.0))
        .chain([0.0, end])
        .collect();
    dedup(&mut ss);
    // between two knots every profile is straight: add where two of them cross
    let mut cross = vec![];
    for w in ss.windows(2) {
        let v: Vec<(f64, f64)> = profiles
            .iter()
            .map(|(k, z)| (z_lr(k, w[0], *z).1, z_lr(k, w[1], *z).0))
            .collect();
        for i in 0..v.len() {
            for j in i + 1..v.len() {
                let (da, db) = (v[i].0 - v[j].0, v[i].1 - v[j].1);
                if da * db < 0.0 {
                    cross.push(w[0] + (w[1] - w[0]) * da / (da - db));
                }
            }
        }
    }
    ss.extend(cross);
    dedup(&mut ss);
    let top = |s: f64| {
        profiles
            .iter()
            .map(|(k, z)| z_lr(k, s, *z))
            .fold((f64::MIN, f64::MIN), |m, v| (m.0.max(v.0), m.1.max(v.1)))
    };
    let all: Knots = ss.iter().map(|&s| (s, top(s).0, top(s).1)).collect();
    // keep the knots that change something: a step, or a bend
    let mut out: Knots = Vec::new();
    for (i, &(s, zl, zr)) in all.iter().enumerate() {
        let bend = match (out.last(), all.get(i + 1)) {
            (Some(&(s0, _, z0)), Some(&(s1, z1, _))) => {
                (z0 + (z1 - z0) * (s - s0) / (s1 - s0) - zl).abs() > 1e-9
            }
            _ => true,
        };
        if bend || (zr - zl).abs() > 1e-9 {
            out.push((s, zl, zr));
        }
    }
    out
}

/// Writes the path at depth z, raised where the knots say (tabs).
fn write_path(o: &mut Out, c: &Common, path: &[Seg], z: f64, knots: &Knots) {
    let eps = 1e-7;
    let mut s0 = 0.0;
    let emit = |o: &mut Out, g: &Seg, zend: f64| {
        if g.len() < 1e-7 {
            return;
        }
        // an arc whose end rounds to its start would be read as a full circle (#48)
        let full_circle = o.num(g.b.0) == o.num(o.pos[0]) && o.num(g.b.1) == o.num(o.pos[1]);
        if g.is_arc() && !full_circle {
            let cc = g.center();
            o.arc(
                g.bulge > 0.0,
                g.b.0,
                g.b.1,
                Some(zend),
                cc.0 - g.a.0,
                cc.1 - g.a.1,
                c.feed,
            );
        } else {
            o.g1(Some(g.b.0), Some(g.b.1), Some(zend), c.feed);
        }
    };
    for g in path {
        let l = g.len();
        let s1 = s0 + l;
        let mut cur = *g;
        let mut cs = s0;
        for &(ks, zl, zr) in knots.iter().filter(|k| k.0 > s0 + eps && k.0 < s1 - eps) {
            let (h1, h2) = cur.split((ks - cs) / (s1 - cs));
            emit(o, &h1, zl);
            if (zr - zl).abs() > 1e-9 {
                o.g1(None, None, Some(zr), c.plunge);
            }
            cur = h2;
            cs = ks;
        }
        emit(o, &cur, z_at(knots, s1, z));
        for &(_, zl, zr) in knots.iter().filter(|k| (k.0 - s1).abs() <= eps) {
            if (zr - zl).abs() > 1e-9 {
                o.g1(None, None, Some(zr), c.plunge);
            }
        }
        s0 = s1;
    }
}

/// Path lengths of the corners: offset joins (arcs of the tool radius), tangent breaks
/// over 30° (a circle drawn with small sides is a curve, not corners), and the start.
fn corners(path: &[Seg], r: f64) -> Vec<f64> {
    let mut out = vec![0.0];
    let mut s = 0.0;
    for (i, g) in path.iter().enumerate() {
        let prev = &path[(i + path.len() - 1) % path.len()];
        let (t0, t1) = (prev.tangent(1.0), g.tangent(0.0));
        if (t0.0 * t1.0 + t0.1 * t1.1) < 30f64.to_radians().cos() {
            out.push(s);
        }
        if g.is_arc() && g.radius() <= r * (1.0 + 1e-6) + 1e-9 {
            out.push(s + g.len() / 2.0);
        }
        s += g.len();
    }
    out
}

/// Tab centers (path length) evenly spread, slid away from the corners; the numbers
/// (1..) of the tabs that found no room.
fn place_tabs(path: &[Seg], n: u32, keep: f64, spacing: f64, r: f64) -> (Vec<f64>, Vec<u32>) {
    let total: f64 = path.iter().map(Seg::len).sum();
    let cyc = |a: f64, b: f64| {
        let d = (a - b).rem_euclid(total);
        d.min(total - d)
    };
    let cs = corners(path, r);
    let mut placed: Vec<f64> = Vec::new();
    let mut missing = Vec::new();
    let step = total / 4000.0;
    // evenly spaced, the whole set turned to be as far as possible from the corners
    let gap = total / n as f64;
    let worst = |phase: f64| {
        (0..n)
            .flat_map(|k| cs.iter().map(move |c| (k, c)))
            .map(|(k, c)| cyc(phase + k as f64 * gap, *c))
            .fold(f64::MAX, f64::min)
    };
    let phase = (0..200)
        .map(|j| j as f64 * gap / 200.0)
        .max_by(|a, b| worst(*a).total_cmp(&worst(*b)))
        .unwrap_or(0.0);
    for k in 0..n {
        let want = phase + k as f64 * gap;
        let ok = |s: f64, placed: &[f64]| {
            cs.iter().all(|c| cyc(s, *c) >= keep) && placed.iter().all(|p| cyc(s, *p) >= spacing)
        };
        let found = (0..2000)
            .flat_map(|j| [want + j as f64 * step, want - j as f64 * step])
            .map(|s| s.rem_euclid(total))
            .find(|s| ok(*s, &placed));
        match found {
            Some(s) => placed.push(s),
            None => missing.push(k + 1),
        }
    }
    placed.sort_by(f64::total_cmp);
    (placed, missing)
}

/// Lead-in and lead-out of a closed path (#47): quarter arcs tangent to its start and
/// its end, on the scrap side (left of the travel when `left`), of radius `lr` (#55), or
/// smaller when that does not fit (the tool of radius r on the arc would come closer
/// than r to one of the `walls`). None when even a quarter of lr does not fit.
fn leads(
    path: &[Seg],
    r: f64,
    lr: f64,
    left: bool,
    walls: &[&Polyline<f64>],
) -> Option<(Seg, Seg)> {
    let (first, last) = (path.first()?, path.last()?);
    let side = |t: P| if left { (-t.1, t.0) } else { (t.1, -t.0) };
    let bulge = if left { 1.0 } else { -1.0 } * (std::f64::consts::PI / 8.0).tan();
    let fits = |g: &Seg| {
        (0..=16).all(|j| {
            let q = g.at(j as f64 / 16.0);
            let v = cavalier_contours::core::math::Vector2::new(q.0, q.1);
            walls.iter().all(|w| {
                w.closest_point(v, 1e-9)
                    .is_none_or(|cp| cp.distance >= r * (1.0 - 1e-6) - 1e-9)
            })
        })
    };
    [1.0, 0.5, 0.25]
        .into_iter()
        .map(|k| k * lr)
        .find_map(|rho| {
            let (t, n) = (first.tangent(0.0), side(first.tangent(0.0)));
            let p = first.a;
            let lin = Seg {
                a: (p.0 + rho * (n.0 - t.0), p.1 + rho * (n.1 - t.1)),
                b: p,
                bulge,
            };
            let (t, n) = (last.tangent(1.0), side(last.tangent(1.0)));
            let q = last.b;
            let lout = Seg {
                a: q,
                b: (q.0 + rho * (n.0 + t.0), q.1 + rho * (n.1 + t.1)),
                bulge,
            };
            (fits(&lin) && fits(&lout)).then_some((lin, lout))
        })
}

/// One contour to machine.
struct Item {
    n: usize,
    /// How many closed contours it lies in: the deepest are cut first.
    nest: usize,
    role: Role,
    /// Loops in machining order (pocket: from the center to the wall).
    loops: Vec<Vec<Seg>>,
    closed: bool,
    depth: f64,
    /// Number of tabs (#46).
    tabs: u32,
}

fn role_word(r: Role) -> &'static str {
    match r {
        Role::Outside => "OUTSIDE",
        Role::Inside => "INSIDE",
        Role::OnLine => "ON LINE",
        Role::Pocket => "POCKET",
        Role::Ignore => "IGNORE",
    }
}

/// Contour scaled by kx and ky. Stretched, an arc is no longer an arc: arcs within
/// `tol` of the true curve are fitted on it.
fn stretch(p: &Polyline<f64>, [kx, ky]: [f64; 2], tol: f64) -> Polyline<f64> {
    if kx == ky {
        let mut p = p.clone();
        p.scale_mut(kx);
        return p;
    }
    let mut out = Polyline::new();
    out.set_is_closed(p.is_closed());
    let segs = segs(p);
    for g in &segs {
        let at = |f: f64| {
            let q = g.at(f);
            (q.0 * kx, q.1 * ky)
        };
        if g.is_arc() {
            let q = curve(&at, 0.0, 1.0, tol);
            // its last point starts the next move
            for v in q.iter_vertexes().take(q.vertex_count() - 1) {
                out.add(v.x, v.y, v.bulge);
            }
        } else {
            out.add(g.a.0 * kx, g.a.1 * ky, 0.0);
        }
    }
    if let Some(g) = segs.last().filter(|_| !p.is_closed()) {
        out.add(g.b.0 * kx, g.b.1 * ky, 0.0);
    }
    out
}

/// The contours of the drawing placed in program units (with the roles that machine
/// something), and the box of the non-IGNORE ones once placed.
pub fn placed(t: &Template, c: &Common, d: &Imported) -> (Vec<Polyline<f64>>, [f64; 4]) {
    let Template::Import { anchor, x, y, .. } = *t else {
        return (vec![], [0.0; 4]);
    };
    let mm = if c.inch { 25.4 } else { 1.0 };
    let k = d.scale.map(|s| s * d.unit.mm() / mm);
    let mut bb = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for (i, p) in d.drawing.contours.iter().enumerate() {
        if d.roles.get(i).is_some_and(|r| *r != Role::Ignore) {
            if let Some(e) = p.extents() {
                bb = [
                    bb[0].min(e.min_x * k[0]),
                    bb[1].min(e.min_y * k[1]),
                    bb[2].max(e.max_x * k[0]),
                    bb[3].max(e.max_y * k[1]),
                ];
            }
        }
    }
    let mut cs: Vec<Polyline<f64>> = d
        .drawing
        .contours
        .iter()
        .map(|p| stretch(p, k, 0.01 / mm))
        .collect();
    if bb[0] > bb[2] {
        return (cs, [0.0; 4]);
    }
    let (w, h) = (bb[2] - bb[0], bb[3] - bb[1]);
    let (x0, y0) = rect_origin(anchor, x, y, w, h);
    for p in cs.iter_mut() {
        p.translate_mut(x0 - bb[0], y0 - bb[1]);
    }
    (cs, [x0, y0, x0 + w, y0 + h])
}

/// Tab spacing rules: (keep-out around corners, minimum distance between tab centers).
fn tab_rules(t: &Template, c: &Common) -> (f64, f64) {
    let Template::Import {
        tab_w,
        tab_h,
        tab_shape,
        ..
    } = *t
    else {
        return (0.0, 0.0);
    };
    let ramp = if tab_shape == TabShape::Trapezoid {
        tab_h
    } else {
        0.0
    };
    (
        tab_w / 2.0 + c.tool_dia + ramp,
        tab_w + c.tool_dia + 2.0 * ramp,
    )
}

/// Tabs wanted on contour i (#46): its own count, on closed OUTSIDE / INSIDE contours only.
/// None in plasma: the torch cannot lift over them.
fn tab_count(c: &Common, d: &Imported, i: usize) -> u32 {
    match d.roles.get(i) {
        _ if c.plasma.is_some() => 0,
        Some(Role::Outside | Role::Inside) => d.tabs.get(i).copied().unwrap_or(0),
        _ => 0,
    }
}

/// Where the tabs of the outside and inside contours are (on the toolpath), for the sketch.
pub fn tab_points(t: &Template, c: &Common, d: &Imported) -> Vec<P> {
    if !matches!(t, Template::Import { .. }) {
        return vec![];
    }
    let r = c.tool_dia / 2.0;
    let (keep, spacing) = tab_rules(t, c);
    let mut out = Vec::new();
    for (i, p) in placed(t, c, d).0.iter().enumerate() {
        let tabs = tab_count(c, d, i);
        if tabs == 0 || !p.is_closed() {
            continue;
        }
        let outward = d.roles[i] == Role::Outside;
        for q in offset(p, r, outward, outward != c.climb) {
            let path = start_mid_longest_line(segs(&q));
            for s in place_tabs(&path, tabs, keep, spacing, r).0 {
                let mut acc = 0.0;
                if let Some(g) = path.iter().find(|g| {
                    acc += g.len();
                    acc >= s
                }) {
                    let l = g.len();
                    out.push(g.at(((s - (acc - l)) / l).clamp(0.0, 1.0)));
                }
            }
        }
    }
    out
}

/// Toolpath body of an IMPORT template.
pub(super) fn body(
    o: &mut Out,
    warn: &mut Vec<String>,
    t: &Template,
    c: &Common,
    d: Option<&Imported>,
) -> Result<(), String> {
    let Template::Import {
        stepover,
        tab_w,
        tab_h,
        tab_shape,
        on_line,
        on_line_depth,
        descent,
        ..
    } = *t
    else {
        return Ok(());
    };
    let helix = descent == Descent::Helix && c.plasma.is_none();
    let Some(d) = d else {
        return Err(tr("ouvre un fichier DXF ou SVG (OPEN FILE…)").into());
    };
    let r = c.tool_dia / 2.0;
    let (cs, _) = placed(t, c, d);
    let role = |i: usize| d.roles.get(i).copied().unwrap_or(Role::Ignore);
    for (i, p) in cs.iter().enumerate() {
        if !p.is_closed() && !matches!(role(i), Role::OnLine | Role::Ignore) {
            return Err(t!(
                "contour {} ouvert : seulement ON LINE ou IGNORE",
                "contour {} is open: ON LINE or IGNORE only",
                i + 1
            ));
        }
    }
    let active = |i: usize| match role(i) {
        Role::Ignore => false,
        Role::OnLine => on_line,
        _ => true,
    };
    if !(0..cs.len()).any(active) {
        return Err(
            tr("rien à usiner : tous les contours sont IGNORE (ou ON LINE décoché)").into(),
        );
    }
    let has = |want: Role| (0..cs.len()).any(|i| active(i) && role(i) == want);
    if c.plasma.is_some() && has(Role::Pocket) {
        return Err(t!(
            "POCKET impossible en plasma : choisis INSIDE, OUTSIDE ou ON LINE",
            "No POCKET with plasma: choose INSIDE, OUTSIDE or ON LINE"
        ));
    }
    let tabbed = (0..cs.len()).any(|i| active(i) && cs[i].is_closed() && tab_count(c, d, i) > 0);
    if tabbed {
        pos(tab_w, tr("la largeur des attaches"))?;
        pos(tab_h, tr("la hauteur des attaches"))?;
        if tab_h >= c.depth {
            return Err(t!(
                "la hauteur des attaches ({}) doit être plus petite que la profondeur ({})",
                "the tab height ({}) must be smaller than the depth ({})",
                o.num(tab_h),
                o.num(c.depth)
            ));
        }
    }
    if has(Role::OnLine) {
        pos(on_line_depth, tr("la profondeur ON LINE"))?;
    }
    // over 50 % a ring that ends on one side only (around an island, in a lobe) can
    // leave a thin wall standing; at 50 % the step is at most the tool radius and every
    // point of the pocket is within reach of a ring
    if has(Role::Pocket) && stepover > 50.0 {
        return Err(t!("POCKET : le pas latéral doit être d'au plus 50 % du diamètre de l'outil (sinon une fine paroi peut rester debout)", "POCKET: the stepover must be at most 50 % of the tool diameter (otherwise a thin wall can be left standing)"));
    }
    // a closed contour that crosses itself has no inside: its offset comes back open
    // and each pass would join its end to its start at depth, across the part
    for (i, p) in cs.iter().enumerate() {
        if active(i)
            && p.is_closed()
            && matches!(role(i), Role::Outside | Role::Inside | Role::Pocket)
            && p.scan_for_self_intersect()
        {
            return Err(t!(
                "contour {} : il se croise lui-même, à corriger dans le dessin (ou ON LINE / IGNORE)",
                "contour {}: it crosses itself, fix the drawing (or ON LINE / IGNORE)",
                i + 1
            ));
        }
    }
    let step = if has(Role::Pocket) {
        step_from_stepover(c.tool_dia, stepover)?
    } else {
        0.0
    };

    // islands: closed contours directly inside a pocket, left uncut (an IGNORE contour
    // is as if not drawn)
    let closed: Vec<usize> = (0..cs.len())
        .filter(|i| cs[*i].is_closed() && role(*i) != Role::Ignore)
        .collect();
    let direct = |j: usize, i: usize| {
        inside(&cs[j], &cs[i])
            && !closed
                .iter()
                .any(|&m| m != i && m != j && inside(&cs[j], &cs[m]) && inside(&cs[m], &cs[i]))
    };
    // closed contours that touch or cross: the automatic roles may be wrong
    for (a, &i) in closed.iter().enumerate() {
        for &j in &closed[a + 1..] {
            if cs[i].contains(&cs[j])
                == cavalier_contours::polyline::PlineContainsResult::Intersected
            {
                warn.push(t!(
                    "contours {} et {} se touchent ou se croisent : vérifier les rôles",
                    "contours {} and {} touch or cross: check the roles",
                    i + 1,
                    j + 1
                ));
            }
        }
    }
    // two parts closer than the tool: cutting around one bites into the other
    let outs: Vec<usize> = closed
        .iter()
        .copied()
        .filter(|&i| active(i) && role(i) == Role::Outside)
        .collect();
    let grown: Vec<(usize, Polyline<f64>)> = outs
        .iter()
        .flat_map(|&i| {
            offset(&cs[i], r, true, true)
                .into_iter()
                .map(move |q| (i, q))
        })
        .collect();
    for (a, (i, qa)) in grown.iter().enumerate() {
        for (j, qb) in &grown[a + 1..] {
            if i == j || inside(&cs[*i], &cs[*j]) || inside(&cs[*j], &cs[*i]) {
                continue;
            }
            let (Some(ea), Some(eb)) = (qa.extents(), qb.extents()) else {
                continue;
            };
            if ea.max_x < eb.min_x
                || eb.max_x < ea.min_x
                || ea.max_y < eb.min_y
                || eb.max_y < ea.min_y
            {
                continue;
            }
            if qa.contains(qb) != cavalier_contours::polyline::PlineContainsResult::Disjoint {
                let msg = t!(
                    "contours {} et {} à moins d'un Ø d'outil l'un de l'autre : l'outil entame l'autre pièce",
                    "contours {} and {} closer than the tool Ø: the tool cuts into the other part",
                    i.min(j) + 1,
                    i.max(j) + 1
                );
                if !warn.contains(&msg) {
                    warn.push(msg);
                }
            }
        }
    }
    // nesting: closed contours around a contour (around the start of an open one)
    let nest = |i: usize| {
        let v = cs[i].at(0);
        closed
            .iter()
            .filter(|&&j| {
                j != i
                    && if cs[i].is_closed() {
                        inside(&cs[i], &cs[j])
                    } else {
                        cs[j].winding_number(cavalier_contours::core::math::Vector2::new(v.x, v.y))
                            != 0
                    }
            })
            .count()
    };
    let mut island = vec![false; cs.len()];
    for &i in closed
        .iter()
        .filter(|i| active(**i) && role(**i) == Role::Pocket)
    {
        for &j in &closed {
            if j != i && direct(j, i) {
                island[j] = true;
            }
        }
    }

    let mut items: Vec<Item> = Vec::new();
    for (i, p) in cs.iter().enumerate() {
        if !active(i) || (island[i] && role(i) != Role::Pocket) {
            continue;
        }
        let n = i + 1;
        let too_big = || {
            t!(
                "contour {n} : outil trop gros (Ø {})",
                "contour {n}: tool too big (Ø {})",
                o.num(c.tool_dia)
            )
        };
        let nest = nest(i);
        let tabs = tab_count(c, d, i);
        let item = |role, loops, closed, depth| Item {
            n,
            nest,
            role,
            loops,
            closed,
            depth,
            tabs,
        };
        let no_path = || {
            t!(
                "contour {n} : aucun parcours possible (contour trop petit ou décalage impossible)",
                "contour {n}: no toolpath possible (contour too small or offset failed)"
            )
        };
        match role(i) {
            Role::Outside => {
                let qs = offset(p, r, true, !c.climb);
                if qs.is_empty() || qs.iter().any(|q| !q.is_closed()) {
                    return Err(no_path());
                }
                for q in qs {
                    items.push(item(
                        Role::Outside,
                        vec![start_mid_longest_line(segs(&q))],
                        true,
                        c.depth,
                    ));
                }
            }
            Role::Inside => {
                let qs = offset(p, r, false, c.climb);
                if qs.is_empty() {
                    return Err(too_big());
                }
                if qs.iter().any(|q| !q.is_closed()) {
                    return Err(no_path());
                }
                if qs.len() > 1 {
                    warn.push(t!(
                        "contour {n} : passage étroit, usiné en {} morceaux",
                        "contour {n}: narrow passage, machined in {} pieces",
                        qs.len()
                    ));
                }
                for q in qs {
                    items.push(item(
                        Role::Inside,
                        vec![start_mid_longest_line(segs(&q))],
                        true,
                        c.depth,
                    ));
                }
            }
            Role::OnLine => {
                let s = segs(p);
                let s = if p.is_closed() {
                    start_mid_longest_line(s)
                } else {
                    s
                };
                items.push(item(Role::OnLine, vec![s], p.is_closed(), on_line_depth));
            }
            Role::Pocket => {
                let mut plines = vec![oriented(p, true)];
                plines.extend(
                    closed
                        .iter()
                        .filter(|&&j| island[j] && direct(j, i))
                        .map(|&j| oriented(&cs[j], false)),
                );
                let shape = Shape::from_plines(plines);
                let opts = ShapeOffsetOptions::default();
                // (outer loops, loops around islands) at an offset
                let ring = |dd: f64| -> (Vec<Polyline<f64>>, Vec<Polyline<f64>>) {
                    let s = shape.parallel_offset(dd, &opts);
                    (
                        s.ccw_plines.into_iter().map(|ip| ip.polyline).collect(),
                        s.cw_plines.into_iter().map(|ip| ip.polyline).collect(),
                    )
                };
                let mut rings: Vec<(f64, Polyline<f64>)> = Vec::new();
                let mut dd = r;
                let mut cur = ring(dd);
                if cur.0.is_empty() && cur.1.is_empty() {
                    return Err(too_big());
                }
                loop {
                    let next = ring(dd + step);
                    // a lobe that ends before the next ring gets one more loop half a step
                    // further, else its middle stays uncut
                    for h in ring(dd + step / 2.0).0 {
                        if !next.0.iter().any(|q| inside(q, &h)) {
                            rings.push((dd + step / 2.0, h));
                        }
                    }
                    let (outer, around) = std::mem::replace(&mut cur, next);
                    rings.extend(outer.into_iter().chain(around).map(|q| (dd, q)));
                    if cur.0.is_empty() && cur.1.is_empty() {
                        break;
                    }
                    dd += step;
                    if dd > r + 2000.0 * step {
                        return Err(t!(
                            "contour {n} : poche trop grande pour cet outil (trop d'anneaux)",
                            "contour {n}: pocket too large for this tool (too many rings)"
                        ));
                    }
                }
                // from the middle to the wall
                rings.sort_by(|a, b| b.0.total_cmp(&a.0));
                let loops = rings
                    .iter()
                    .map(|(_, q)| {
                        let mut q = q.clone();
                        if !c.climb {
                            q.invert_direction_mut();
                        }
                        start_mid_longest_line(segs(&q))
                    })
                    .filter(|s| !s.is_empty())
                    .collect();
                items.push(item(Role::Pocket, loops, true, c.depth));
            }
            Role::Ignore => {}
        }
        if items.last().is_some_and(|it| {
            it.n == n && (it.loops.is_empty() || it.loops.iter().any(|l| l.is_empty()))
        }) {
            return Err(no_path());
        }
    }
    if has(Role::Pocket) {
        warn.push(tr("POCKET : plongée au début de chaque anneau, il faut une fraise qui coupe au centre").into());
    }
    if helix && (has(Role::Pocket) || has(Role::OnLine)) {
        warn.push(tr("HÉLICE : les contours POCKET et ON LINE restent en passes").into());
    }

    // order: the deepest first (a part drawn in a hole before that hole), at the same
    // depth inside work before the outside; nearest start first in each group
    let mut at: P = (0.0, 0.0);
    let mut keys: Vec<(std::cmp::Reverse<usize>, bool)> = items
        .iter()
        .map(|it| (std::cmp::Reverse(it.nest), it.role == Role::Outside))
        .collect();
    keys.sort();
    keys.dedup();
    let mut order: Vec<Item> = Vec::new();
    for key in keys {
        let mut group: Vec<Item> = items
            .extract_if(.., |it| {
                (std::cmp::Reverse(it.nest), it.role == Role::Outside) == key
            })
            .collect();
        while !group.is_empty() {
            let k = (0..group.len())
                .min_by(|a, b| {
                    dist(at, group[*a].loops[0][0].a).total_cmp(&dist(at, group[*b].loops[0][0].a))
                })
                .unwrap_or(0);
            let it = group.remove(k);
            at = it.loops.last().and_then(|l| l.last()).map_or(at, |s| s.b);
            order.push(it);
        }
    }

    let (keep, spacing) = tab_rules(t, c);
    let walls: Vec<&Polyline<f64>> = closed.iter().map(|&i| &cs[i]).collect();
    for it in order {
        let levels = z_levels(it.depth, c.step_z);
        // the scrap is on the left of the travel in climb, for OUTSIDE and INSIDE alike
        // no lead arcs in HELIX (#55): the helix already enters along the contour
        let lead = if c.lead && !helix && matches!(it.role, Role::Outside | Role::Inside) {
            let l = leads(&it.loops[0], r, c.lead_radius(), c.climb, &walls);
            if l.is_none() {
                warn.push(t!(
                    "contour {} : pas de place pour l'arc d'entrée, plongée sur le contour",
                    "contour {}: no room for the lead-in arc, plunge on the contour",
                    it.n
                ));
            }
            l
        } else {
            None
        };
        let start = lead.map_or(it.loops[0][0].a, |l| l.0.a);
        o.g0(None, None, Some(c.safe_z));
        o.g0(Some(start.0), Some(start.1), None);
        o.raw(format!("(CONTOUR {} {})", it.n, role_word(it.role)));
        if let Some(p) = &c.plasma {
            // one pass: pierce on the scrap, cut, torch off before Z goes up
            torch_on(o, c, p);
            for g in lead.iter().map(|l| l.0) {
                write_path(o, c, &[g], p.cut_h, &vec![]);
            }
            write_path(o, c, &it.loops[0], p.cut_h, &vec![]);
            if let Some((lin, out)) = lead {
                // radius of the quarter arc, from its chord
                let rho = dist(lin.a, lin.b) / 2f64.sqrt();
                if let Some(k) = c.lead_out_part(rho) {
                    let g = Seg {
                        a: out.a,
                        b: out.at(k),
                        bulge: out.bulge.signum() * (k * std::f64::consts::PI / 8.0).tan(),
                    };
                    write_path(o, c, &[g], p.cut_h, &vec![]);
                }
            }
            o.raw("M5");
            continue;
        }
        let mut prev = 0.0;
        if it.role == Role::Pocket {
            for &z in &levels {
                for lp in &it.loops {
                    if o.pos[2] < clearance(c) - 1e-9 {
                        o.g0(None, None, Some(clearance(c)));
                    }
                    o.g0(Some(lp[0].a.0), Some(lp[0].a.1), None);
                    plunge_to(o, c, prev, z);
                    write_path(o, c, lp, z, &vec![]);
                }
                prev = z;
            }
            continue;
        }
        let path = &it.loops[0];
        if !it.closed {
            for (k, &z) in levels.iter().enumerate() {
                if k > 0 {
                    o.g0(None, None, Some(clearance(c)));
                    o.g0(Some(start.0), Some(start.1), None);
                }
                plunge_to(o, c, prev, z);
                write_path(o, c, path, z, &vec![]);
                prev = z;
            }
            continue;
        }
        let centers = if it.tabs > 0 && matches!(it.role, Role::Outside | Role::Inside) {
            let total: f64 = path.iter().map(Seg::len).sum();
            if it.tabs as f64 * spacing > total {
                return Err(t!(
                    "contour {} : trop d'attaches pour sa longueur",
                    "contour {}: too many tabs for its length",
                    it.n
                ));
            }
            let (cs, missing) = place_tabs(path, it.tabs, keep, spacing, r);
            for k in missing {
                warn.push(t!(
                    "contour {} : attache {k} impossible (trop près des coins)",
                    "contour {}: tab {k} impossible (too close to the corners)",
                    it.n
                ));
            }
            cs
        } else {
            vec![]
        };
        let ztab = -c.depth + tab_h;
        let half = (tab_w + c.tool_dia) / 2.0;
        if helix && matches!(it.role, Role::Outside | Role::Inside) {
            // one helix along the contour from the top, step_z at most per turn, one flat
            // turn at the depth; the tabs raise it as in the passes (#47)
            let n = levels.len();
            let turn: f64 = path.iter().map(Seg::len).sum();
            let end = (n + 1) as f64 * turn;
            let low = -1e9;
            let mut profiles: Vec<(Knots, f64)> = vec![(
                vec![(0.0, 0.0, 0.0), (n as f64 * turn, -it.depth, -it.depth)],
                0.0,
            )];
            for k in 0..=n {
                for &sc in &centers {
                    let (a, b) = (k as f64 * turn + sc - half, k as f64 * turn + sc + half);
                    profiles.push(match tab_shape {
                        TabShape::Rect => (vec![(a, low, ztab), (b, ztab, low)], low),
                        TabShape::Trapezoid => {
                            let rise = ztab + it.depth;
                            (
                                vec![
                                    (a - rise, low, ztab - rise),
                                    (a, ztab, ztab),
                                    (b, ztab, ztab),
                                    (b + rise, ztab - rise, low),
                                ],
                                low,
                            )
                        }
                    });
                }
            }
            let knots = envelope(&profiles, end);
            let turns: Vec<Seg> = (0..=n).flat_map(|_| path.iter().copied()).collect();
            plunge_to(o, c, 0.0, 0.0);
            if let Some((lin, _)) = lead {
                write_path(o, c, &[lin], 0.0, &vec![]);
            }
            write_path(o, c, &turns, 0.0, &knots);
            if let Some((_, lout)) = lead {
                write_path(o, c, &[lout], -it.depth, &vec![]);
            }
            continue;
        }
        for &z in &levels {
            let mut knots: Knots = Vec::new();
            if z < ztab - 1e-9 {
                for &sc in &centers {
                    let (a, b) = (sc - half, sc + half);
                    match tab_shape {
                        TabShape::Rect => knots.extend([(a, z, ztab), (b, ztab, z)]),
                        TabShape::Trapezoid => {
                            let rise = ztab - z;
                            knots.extend([
                                (a - rise, z, z),
                                (a, ztab, ztab),
                                (b, ztab, ztab),
                                (b + rise, z, z),
                            ]);
                        }
                    }
                }
            }
            if let Some((lin, lout)) = lead {
                // each pass enters from the scrap: back up and over to the entry point
                if o.pos[0] != lin.a.0 || o.pos[1] != lin.a.1 {
                    o.g0(None, None, Some(clearance(c)));
                    o.g0(Some(lin.a.0), Some(lin.a.1), None);
                }
                plunge_to(o, c, prev, z);
                write_path(o, c, &[lin], z, &vec![]);
                write_path(o, c, path, z, &knots);
                write_path(o, c, &[lout], z, &vec![]);
            } else {
                plunge_to(o, c, prev, z);
                write_path(o, c, path, z, &knots);
            }
            prev = z;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poly(pts: &[P]) -> Vec<Seg> {
        let mut p = Polyline::new_closed();
        for &(x, y) in pts {
            p.add(x, y, 0.0);
        }
        segs(&p)
    }

    /// A circle drawn as a 33-sided polygon (11° per vertex, like the DXF wheels) is a
    /// curve, not 33 corners: its tabs find room. A square keeps its 4 corners.
    #[test]
    fn attaches_sur_cercle_a_facettes() {
        let n = 33;
        let circle: Vec<P> = (0..n)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / n as f64;
                (60.0 * a.cos(), 60.0 * a.sin())
            })
            .collect();
        let path = poly(&circle);
        let (placed, missing) = place_tabs(&path, 2, 9.85, 13.7, 3.175);
        assert!(missing.is_empty(), "tabs missing {missing:?}");
        assert_eq!(placed.len(), 2);
        let square = poly(&[(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (0.0, 50.0)]);
        // start of the path + the 4 corners (the start is a corner here)
        assert_eq!(corners(&square, 3.175).len(), 5);
    }
}
