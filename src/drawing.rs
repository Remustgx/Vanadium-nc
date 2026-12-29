//! Drawings imported into the VPS (#30): DXF and SVG read into contours made of
//! segments and arcs (cavalier_contours polylines with bulges), chained end to end,
//! with the units of the file. No dependency on the interface (egui).

use crate::i18n::tr;
use cavalier_contours::polyline::{PlineSource, PlineSourceMut, Polyline};

/// Length units the operator can pick for a drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    Mm,
    Cm,
    Dm,
    M,
    Inch,
    Foot,
    Yard,
}

/// Drawing read from a file, in the units of the file.
#[derive(Clone, Debug, Default)]
pub struct Drawing {
    /// Contours (closed or open), in file units, Y up.
    pub contours: Vec<Polyline<f64>>,
    /// Units given by the file (None: the file does not say).
    pub unit: Option<Unit>,
    /// What was left out (texts, hatches, blocks…).
    pub notes: Vec<String>,
}

impl Unit {
    pub const ALL: [Unit; 7] = [
        Unit::Mm,
        Unit::Cm,
        Unit::Dm,
        Unit::M,
        Unit::Inch,
        Unit::Foot,
        Unit::Yard,
    ];

    /// Length of one unit in mm.
    pub fn mm(self) -> f64 {
        match self {
            Unit::Mm => 1.0,
            Unit::Cm => 10.0,
            Unit::Dm => 100.0,
            Unit::M => 1000.0,
            Unit::Inch => 25.4,
            Unit::Foot => 304.8,
            Unit::Yard => 914.4,
        }
    }

    /// Decimals shown: 0.001 mm or finer.
    pub fn decimals(self) -> usize {
        match self {
            Unit::Mm => 3,
            Unit::Cm | Unit::Inch => 4,
            Unit::Dm => 5,
            Unit::M | Unit::Foot | Unit::Yard => 6,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Unit::Mm => "mm",
            Unit::Cm => "cm",
            Unit::Dm => "dm",
            Unit::M => "m",
            Unit::Inch => tr("po"),
            Unit::Foot => tr("pied"),
            Unit::Yard => tr("verge"),
        }
    }
}

/// What is done with a contour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Outside,
    Inside,
    OnLine,
    Pocket,
    Ignore,
}

/// Closed contour `a` lies inside closed contour `b`.
pub fn inside(a: &Polyline<f64>, b: &Polyline<f64>) -> bool {
    a.is_closed()
        && b.is_closed()
        && b.contains(a) == cavalier_contours::polyline::PlineContainsResult::Pline2InsidePline1
}

/// Automatic roles: a closed contour inside an even number of others is OUTSIDE
/// (a part, even drawn in the hole of another), odd is INSIDE; open is ON LINE.
pub fn classify(contours: &[Polyline<f64>]) -> Vec<Role> {
    contours
        .iter()
        .map(|c| {
            if !c.is_closed() {
                return Role::OnLine;
            }
            let n = contours
                .iter()
                .filter(|o| !std::ptr::eq(*o, c) && inside(c, o))
                .count();
            if n % 2 == 0 {
                Role::Outside
            } else {
                Role::Inside
            }
        })
        .collect()
}

/// Drawing loaded on the VPS page, with the operator's choices.
#[derive(Clone, Debug)]
pub struct Imported {
    /// File name (without the folder).
    pub name: String,
    pub drawing: Drawing,
    /// One role per contour.
    pub roles: Vec<Role>,
    /// Units of the drawing (from the file, or chosen).
    pub unit: Unit,
    /// Number of tabs per contour (#46), used on the closed OUTSIDE / INSIDE ones.
    pub tabs: Vec<u32>,
    /// Scale chosen by the operator in X and in Y (1 = size of the file).
    pub scale: [f64; 2],
    /// Resizing one side resizes the other.
    pub keep_ratio: bool,
}

impl Imported {
    /// Width and height `size` of the placed drawing, in program units, given in the
    /// units of the drawing (#121).
    pub fn in_drawing_units(&self, (w, h): (f64, f64), inch: bool) -> [f64; 2] {
        let k = if inch { 25.4 } else { 1.0 } / self.unit.mm();
        [w * k, h * k]
    }

    /// Side `axis` (0 = X, 1 = Y), now `from` long, becomes `to` long. A side without
    /// length (a straight line) or a size of 0 changes nothing.
    pub fn resize(&mut self, axis: usize, from: f64, to: f64) {
        if from <= 0.0 || to <= 0.0 {
            return;
        }
        for (i, s) in self.scale.iter_mut().enumerate() {
            if self.keep_ratio || i == axis {
                *s *= to / from;
            }
        }
    }

    /// Every contour of role `from` gets role `to` (#60); an open contour only takes
    /// ON LINE or IGNORE (it has no inside) and keeps its role. Going OUTSIDE with no
    /// tabs gives `def_tabs`. Returns how many contours were left as they were.
    pub fn set_group_role(&mut self, from: Role, to: Role, def_tabs: u32) -> usize {
        let mut kept = 0;
        for i in 0..self.roles.len() {
            if self.roles[i] != from {
                continue;
            }
            if !self.drawing.contours[i].is_closed() && !matches!(to, Role::OnLine | Role::Ignore) {
                kept += 1;
                continue;
            }
            self.roles[i] = to;
            if to == Role::Outside && self.tabs.get(i) == Some(&0) {
                self.tabs[i] = def_tabs;
            }
        }
        kept
    }

    /// `n` tabs on every closed contour of role `role` (#60).
    pub fn set_group_tabs(&mut self, role: Role, n: u32) {
        self.tabs.resize(self.roles.len(), 0);
        for i in 0..self.roles.len() {
            if self.roles[i] == role && self.drawing.contours[i].is_closed() {
                self.tabs[i] = n;
            }
        }
    }

    pub fn new(name: String, mut drawing: Drawing) -> Self {
        let roles = classify(&drawing.contours);
        if drawing.unit.is_none() {
            drawing.notes.insert(
                0,
                tr("le fichier ne dit pas ses unités : mm choisis, à vérifier").into(),
            );
        }
        let unit = drawing.unit.unwrap_or(Unit::Mm);
        let tabs = vec![0; roles.len()];
        Self {
            name,
            drawing,
            roles,
            unit,
            tabs,
            scale: [1.0; 2],
            keep_ratio: true,
        }
    }

    /// The default number of tabs on each OUTSIDE contour, none on the others (#46).
    pub fn set_default_tabs(&mut self, n: u32) {
        self.tabs = self
            .roles
            .iter()
            .map(|r| if *r == Role::Outside { n } else { 0 })
            .collect();
    }
}

/// Coordinates further than this from the origin (1 km) mean a broken file.
const LIMIT_MM: f64 = 1e6;

/// Chaining and closing tolerance: 0.01 mm, in file units.
fn tolerance(unit: Option<Unit>) -> f64 {
    0.01 / unit.unwrap_or(Unit::Mm).mm()
}

/// Reads a .dxf or .svg file (chosen by the extension of `name`).
pub fn load(name: &str, bytes: &[u8]) -> Result<Drawing, String> {
    let low = name.to_lowercase();
    let named = |e: String| t!("{name} : {e}", "{name}: {e}");
    let mut d = if low.ends_with(".dxf") {
        load_dxf(bytes).map_err(named)?
    } else if low.ends_with(".svg") {
        load_svg(bytes).map_err(named)?
    } else {
        return Err(t!(
            "{name} : il faut un fichier .dxf ou .svg",
            "{name}: a .dxf or .svg file is needed"
        ));
    };
    // beyond 1 km the file is broken (and the curve fitting would never end)
    let far = LIMIT_MM / d.unit.unwrap_or(Unit::Mm).mm();
    if d.contours
        .iter()
        .flat_map(|p| p.iter_vertexes())
        .any(|v| !(v.x.abs() <= far && v.y.abs() <= far && v.bulge.is_finite()))
    {
        return Err(t!(
            "{name} : coordonnées invalides dans le fichier",
            "{name}: invalid coordinates in the file"
        ));
    }
    let tol = tolerance(d.unit);
    d.contours = chain(std::mem::take(&mut d.contours), tol);
    if d.contours.is_empty() {
        return Err(t!(
            "{name} : aucun contour dans le fichier",
            "{name}: no contour in the file"
        ));
    }
    Ok(d)
}

type P = (f64, f64);

fn dist(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn first(p: &Polyline<f64>) -> P {
    let v = p.at(0);
    (v.x, v.y)
}

fn last(p: &Polyline<f64>) -> P {
    let v = p.at(p.vertex_count() - 1);
    (v.x, v.y)
}

/// Joins the open pieces end to end (reversed when needed); a chain whose ends
/// meet becomes a closed contour. Closed pieces stay as they are.
pub fn chain(pieces: Vec<Polyline<f64>>, tol: f64) -> Vec<Polyline<f64>> {
    let mut out = Vec::new();
    let mut open: Vec<Polyline<f64>> = Vec::new();
    for mut p in pieces.into_iter().filter(|p| p.vertex_count() >= 2) {
        if p.is_closed {
            out.push(p);
        } else if p.vertex_count() > 2 && dist(first(&p), last(&p)) <= tol {
            // one piece whose ends meet (a closed LWPOLYLINE without the flag)
            p.vertex_data.pop();
            p.is_closed = true;
            out.push(p);
        } else {
            open.push(p);
        }
    }
    // file order kept: pieces taken from the front
    open.reverse();
    while let Some(mut cur) = open.pop() {
        let mut flipped = false;
        loop {
            let end = last(&cur);
            if let Some(i) = open
                .iter()
                .rposition(|q| dist(first(q), end) <= tol || dist(last(q), end) <= tol)
            {
                let mut q = open.remove(i);
                if dist(first(&q), end) > tol {
                    q.invert_direction_mut();
                }
                let n = cur.vertex_count();
                cur.vertex_data[n - 1].bulge = q.at(0).bulge;
                cur.vertex_data.extend(q.vertex_data.into_iter().skip(1));
            } else if !flipped {
                // nothing at this end: grow from the other end
                cur.invert_direction_mut();
                flipped = true;
            } else {
                // back to the drawn direction of the first piece
                cur.invert_direction_mut();
                break;
            }
            if cur.vertex_count() > 2 && dist(first(&cur), last(&cur)) <= tol {
                cur.vertex_data.pop();
                cur.is_closed = true;
                break;
            }
        }
        out.push(cur);
    }
    out
}

/// Pieces of a curve f(t), t in [t0, t1], each one a straight segment or an arc
/// within `tol` of the curve: (start point, bulge). The end point is added by the caller.
fn fit(f: &dyn Fn(f64) -> P, t0: f64, t1: f64, tol: f64, out: &mut Vec<(P, f64)>, depth: u32) {
    let at = |u: f64| f(t0 + (t1 - t0) * u);
    let (a, m, b) = (at(0.0), at(0.5), at(1.0));
    let probes = [at(0.125), at(0.25), at(0.75), at(0.875)];
    let chord = dist(a, b);
    if chord > 1e-12 {
        // straight: every probe near the line a b
        let off_line = |p: P| ((b.0 - a.0) * (a.1 - p.1) - (a.0 - p.0) * (b.1 - a.1)).abs() / chord;
        if off_line(m) <= tol && probes.iter().all(|p| off_line(*p) <= tol) {
            out.push((a, 0.0));
            return;
        }
        // arc through a, m, b: every probe near the circle
        let cross = (m.0 - a.0) * (b.1 - m.1) - (m.1 - a.1) * (b.0 - m.0);
        let d = 2.0 * (a.0 * (m.1 - b.1) + m.0 * (b.1 - a.1) + b.0 * (a.1 - m.1));
        if d.abs() > 1e-15 {
            let sq = |p: P| p.0 * p.0 + p.1 * p.1;
            let (sa, sm, sb) = (sq(a), sq(m), sq(b));
            let c = (
                (sa * (m.1 - b.1) + sm * (b.1 - a.1) + sb * (a.1 - m.1)) / d,
                (sa * (b.0 - m.0) + sm * (a.0 - b.0) + sb * (m.0 - a.0)) / d,
            );
            let r = dist(c, a);
            if probes.iter().all(|p| (dist(*p, c) - r).abs() <= tol) {
                let ccw = cross > 0.0;
                let ang = |p: P| (p.1 - c.1).atan2(p.0 - c.0);
                let sweep = (if ccw {
                    ang(b) - ang(a)
                } else {
                    ang(a) - ang(b)
                })
                .rem_euclid(std::f64::consts::TAU);
                let bulge = (sweep / 4.0).tan();
                out.push((a, if ccw { bulge } else { -bulge }));
                return;
            }
        }
    }
    if depth >= 14 {
        out.push((a, 0.0));
        return;
    }
    let tm = (t0 + t1) / 2.0;
    fit(f, t0, tm, tol, out, depth + 1);
    fit(f, tm, t1, tol, out, depth + 1);
}

/// Open polyline from fitted pieces and the end point.
fn pline(pieces: Vec<(P, f64)>, end: P) -> Polyline<f64> {
    let mut p = Polyline::new();
    for ((x, y), b) in pieces {
        p.add(x, y, b);
    }
    p.add(end.0, end.1, 0.0);
    p
}

/// Curve f(t) over [t0, t1] as one open polyline of lines and arcs.
pub fn curve(f: &dyn Fn(f64) -> P, t0: f64, t1: f64, tol: f64) -> Polyline<f64> {
    let mut v = Vec::new();
    // at least 4 pieces: the 3-point test cannot see a full loop
    for k in 0..4 {
        let (a, b) = (
            t0 + (t1 - t0) * k as f64 / 4.0,
            t0 + (t1 - t0) * (k + 1) as f64 / 4.0,
        );
        fit(f, a, b, tol, &mut v, 2);
    }
    pline(v, f(t1))
}

// ---------------------------------------------------------------------------
// DXF
// ---------------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
fn load_dxf(_bytes: &[u8]) -> Result<Drawing, String> {
    Err(tr("DXF : pas dans la version web").into())
}

#[cfg(not(target_arch = "wasm32"))]
fn load_dxf(bytes: &[u8]) -> Result<Drawing, String> {
    use dxf::entities::EntityType as E;
    use dxf::enums::Units;
    use std::f64::consts::TAU;
    let dw = dxf::Drawing::load(&mut std::io::Cursor::new(bytes))
        .map_err(|e| t!("DXF illisible : {e}", "unreadable DXF: {e}"))?;
    let unit = match dw.header.default_drawing_units {
        Units::Millimeters => Some(Unit::Mm),
        Units::Centimeters => Some(Unit::Cm),
        Units::Decimeters => Some(Unit::Dm),
        Units::Meters => Some(Unit::M),
        Units::Inches => Some(Unit::Inch),
        Units::Feet => Some(Unit::Foot),
        Units::Yards => Some(Unit::Yard),
        _ => None,
    };
    let tol = tolerance(unit);
    let mut pieces: Vec<Polyline<f64>> = Vec::new();
    let mut skipped: Vec<(String, usize)> = Vec::new();
    let mut skip = |k: String| match skipped.iter_mut().find(|(n, _)| *n == k) {
        Some(s) => s.1 += 1,
        None => skipped.push((k, 1)),
    };
    // entity drawn upside down (extrusion -Z): X mirrored, arcs turn the other way
    let mx = |z: f64| if z < 0.0 { -1.0 } else { 1.0 };
    for e in dw.entities() {
        match &e.specific {
            E::Line(l) => {
                let mut p = Polyline::new();
                p.add(l.p1.x, l.p1.y, 0.0);
                p.add(l.p2.x, l.p2.y, 0.0);
                pieces.push(p);
            }
            E::Arc(a) => {
                let s = mx(a.normal.z);
                let (a0, a1) = (a.start_angle.to_radians(), a.end_angle.to_radians());
                let mut sweep = (a1 - a0).rem_euclid(TAU);
                if sweep < 1e-12 {
                    sweep = TAU;
                }
                let pt = |t: f64| {
                    (
                        s * (a.center.x + a.radius * t.cos()),
                        a.center.y + a.radius * t.sin(),
                    )
                };
                // two halves: bulges stay below 1 and a full turn stays possible
                let b = s * (sweep / 8.0).tan();
                let (p0, pm, p1) = (pt(a0), pt(a0 + sweep / 2.0), pt(a0 + sweep));
                let mut p = Polyline::new();
                p.add(p0.0, p0.1, b);
                p.add(pm.0, pm.1, b);
                p.add(p1.0, p1.1, 0.0);
                pieces.push(p);
            }
            E::Circle(c) => {
                let cx = mx(c.normal.z) * c.center.x;
                let mut p = Polyline::new_closed();
                p.add(cx + c.radius, c.center.y, 1.0);
                p.add(cx - c.radius, c.center.y, 1.0);
                pieces.push(p);
            }
            E::LwPolyline(l) => {
                let s = mx(l.extrusion_direction.z);
                let mut p = Polyline::new();
                for v in &l.vertices {
                    p.add(s * v.x, v.y, s * v.bulge);
                }
                p.is_closed = l.is_closed();
                pieces.push(close_dup(p, tol));
            }
            E::Polyline(l) => {
                if l.is_3d_polyline() || l.is_3d_polygon_mesh() || l.is_polyface_mesh() {
                    skip("POLYLINE 3D".into());
                    continue;
                }
                let s = mx(l.normal.z);
                let mut p = Polyline::new();
                for v in l.vertices() {
                    p.add(s * v.location.x, v.location.y, s * v.bulge);
                }
                p.is_closed = l.is_closed();
                pieces.push(close_dup(p, tol));
            }
            E::Ellipse(el) => {
                // center and major axis in world coordinates; minor axis = normal × major
                // (with extrusion −Z the curve turns clockwise)
                let (c, mj) = (&el.center, &el.major_axis);
                let r = el.minor_axis_ratio * mx(el.normal.z);
                let (t0, mut t1) = (el.start_parameter, el.end_parameter);
                if t1 <= t0 + 1e-12 {
                    t1 += TAU;
                }
                let f = |t: f64| {
                    (
                        c.x + mj.x * t.cos() - r * mj.y * t.sin(),
                        c.y + mj.y * t.cos() + r * mj.x * t.sin(),
                    )
                };
                pieces.push(curve(&f, t0, t1, tol));
            }
            E::Spline(sp) => {
                if let Some((f, t0, t1)) = spline(sp) {
                    pieces.push(curve(&f, t0, t1, tol));
                } else if sp.fit_points.len() >= 2 {
                    let mut p = Polyline::new();
                    for q in &sp.fit_points {
                        p.add(q.x, q.y, 0.0);
                    }
                    pieces.push(p);
                } else {
                    skip("SPLINE".into());
                }
            }
            other => {
                let k = format!("{other:?}");
                skip(
                    k.split(['(', ' ', '{'])
                        .next()
                        .unwrap_or("?")
                        .to_uppercase(),
                );
            }
        }
    }
    let notes = skipped
        .into_iter()
        .map(|(k, n)| t!("{n} {k} ignoré(s)", "{n} {k} ignored"))
        .collect();
    Ok(Drawing {
        contours: pieces,
        unit,
        notes,
    })
}

/// Closed polyline whose last vertex repeats the first: the repeat is removed.
#[cfg(not(target_arch = "wasm32"))]
fn close_dup(mut p: Polyline<f64>, tol: f64) -> Polyline<f64> {
    if p.is_closed && p.vertex_count() > 2 && dist(first(&p), last(&p)) <= tol {
        p.vertex_data.pop();
    }
    p
}

/// B-spline (rational when it has weights) as a function of its parameter
/// (de Boor), with its parameter range. None: no usable control points.
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::type_complexity)] // the curve and its range
fn spline(sp: &dxf::entities::Spline) -> Option<(Box<dyn Fn(f64) -> P + '_>, f64, f64)> {
    let p = sp.degree_of_curve.max(1) as usize;
    let cp = &sp.control_points;
    let k = &sp.knot_values;
    if cp.len() < p + 1 || k.len() != cp.len() + p + 1 {
        return None;
    }
    let w: Vec<f64> = if sp.weight_values.len() == cp.len() {
        sp.weight_values.clone()
    } else {
        vec![1.0; cp.len()]
    };
    let (t0, t1) = (k[p], k[cp.len()]);
    let f = move |t: f64| {
        let t = t.clamp(t0, t1);
        let mut s = p;
        while s < cp.len() - 1 && t >= k[s + 1] {
            s += 1;
        }
        let mut d: Vec<[f64; 3]> = (0..=p)
            .map(|j| {
                let (q, wj) = (&cp[j + s - p], w[j + s - p]);
                [q.x * wj, q.y * wj, wj]
            })
            .collect();
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = j + s - p;
                let den = k[i + p + 1 - r] - k[i];
                let a = if den.abs() < 1e-15 {
                    0.0
                } else {
                    (t - k[i]) / den
                };
                for c in 0..3 {
                    d[j][c] = (1.0 - a) * d[j - 1][c] + a * d[j][c];
                }
            }
        }
        (d[p][0] / d[p][2], d[p][1] / d[p][2])
    };
    Some((Box::new(f), t0, t1))
}

// ---------------------------------------------------------------------------
// SVG
// ---------------------------------------------------------------------------

fn load_svg(bytes: &[u8]) -> Result<Drawing, String> {
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default())
        .map_err(|e| t!("SVG illisible : {e}", "unreadable SVG: {e}"))?;
    let mut d = Drawing {
        unit: Some(Unit::Mm),
        ..Default::default()
    };
    let mut texts = 0;
    if !svg_group(tree.root(), &mut d.contours, &mut texts) {
        return Err(tr("coordonnées invalides dans le fichier").into());
    }
    if texts > 0 {
        d.notes.push(t!(
            "{texts} texte(s) ignoré(s) : les changer en chemins avant l'export",
            "{texts} text(s) ignored: convert them to paths before exporting"
        ));
    }
    Ok(d)
}

/// Paths of an SVG group (and its sub-groups), in mm, Y up. False: a point is not a
/// number or is further than 1 km (broken file), checked before any curve is fitted.
fn svg_group(g: &usvg::Group, out: &mut Vec<Polyline<f64>>, texts: &mut usize) -> bool {
    use usvg::tiny_skia_path::PathSegment as S;
    // px at 96 per inch
    let k = 25.4 / 96.0;
    let tol = 0.01;
    for n in g.children() {
        let p = match n {
            usvg::Node::Group(g) => {
                if !svg_group(g, out, texts) {
                    return false;
                }
                continue;
            }
            usvg::Node::Text(_) => {
                *texts += 1;
                continue;
            }
            usvg::Node::Image(_) => continue,
            usvg::Node::Path(p) => p,
        };
        let Some(data) = p.data().clone().transform(p.abs_transform()) else {
            continue;
        };
        let mm = |q: usvg::tiny_skia_path::Point| (q.x as f64 * k, -(q.y as f64) * k);
        if data
            .points()
            .iter()
            .any(|q| !(mm(*q).0.abs() <= LIMIT_MM && mm(*q).1.abs() <= LIMIT_MM))
        {
            return false;
        }
        let mut cur: Vec<(P, f64)> = Vec::new();
        let (mut at, mut start): (P, P) = ((0.0, 0.0), (0.0, 0.0));
        let flush =
            |cur: &mut Vec<(P, f64)>, end: P, closed: bool, out: &mut Vec<Polyline<f64>>| {
                if cur.is_empty() {
                    return;
                }
                let mut pl = pline(std::mem::take(cur), end);
                if closed {
                    if pl.vertex_count() > 2 && dist(first(&pl), last(&pl)) <= tol {
                        pl.vertex_data.pop();
                    }
                    pl.is_closed = true;
                }
                out.push(pl);
            };
        for s in data.segments() {
            match s {
                S::MoveTo(q) => {
                    flush(&mut cur, at, false, out);
                    at = mm(q);
                    start = at;
                }
                S::LineTo(q) => {
                    cur.push((at, 0.0));
                    at = mm(q);
                }
                S::QuadTo(c, q) => {
                    let (a, c, b) = (at, mm(c), mm(q));
                    let f = |t: f64| {
                        let u = 1.0 - t;
                        (
                            u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                            u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
                        )
                    };
                    fit(&f, 0.0, 1.0, tol, &mut cur, 0);
                    at = b;
                }
                S::CubicTo(c1, c2, q) => {
                    let (a, c1, c2, b) = (at, mm(c1), mm(c2), mm(q));
                    let f = |t: f64| {
                        let u = 1.0 - t;
                        let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                        (
                            w[0] * a.0 + w[1] * c1.0 + w[2] * c2.0 + w[3] * b.0,
                            w[0] * a.1 + w[1] * c1.1 + w[2] * c2.1 + w[3] * b.1,
                        )
                    };
                    fit(&f, 0.0, 1.0, tol, &mut cur, 0);
                    at = b;
                }
                S::Close => {
                    if dist(at, start) > tol {
                        cur.push((at, 0.0));
                    }
                    flush(&mut cur, start, true, out);
                    at = start;
                }
            }
        }
        flush(&mut cur, at, false, out);
    }
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Minimal DXF: header with $INSUNITS (None: no header) and the entities.
    pub fn dxf(units: Option<i32>, entities: &str) -> Vec<u8> {
        let mut s = String::new();
        if let Some(u) = units {
            s += &format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{u}\n0\nENDSEC\n");
        }
        s += "0\nSECTION\n2\nENTITIES\n";
        s += entities;
        s += "0\nENDSEC\n0\nEOF\n";
        s.into_bytes()
    }

    pub fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> String {
        format!("0\nLINE\n8\n0\n10\n{x1}\n20\n{y1}\n30\n0\n11\n{x2}\n21\n{y2}\n31\n0\n")
    }

    pub fn circle(cx: f64, cy: f64, r: f64) -> String {
        format!("0\nCIRCLE\n8\n0\n10\n{cx}\n20\n{cy}\n30\n0\n40\n{r}\n")
    }

    /// Square 50 × 50 at (0, 0) with a hole Ø 10 in the middle.
    pub fn square_hole_dxf(units: Option<i32>) -> Vec<u8> {
        let e = [
            line(0.0, 0.0, 50.0, 0.0),
            line(50.0, 0.0, 50.0, 50.0),
            line(50.0, 50.0, 0.0, 50.0),
            line(0.0, 50.0, 0.0, 0.0),
            circle(25.0, 25.0, 5.0),
        ]
        .concat();
        dxf(units, &e)
    }

    pub const SQUARE_HOLE_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="60mm" viewBox="0 0 60 60">
<rect x="5" y="5" width="50" height="50" fill="none" stroke="black"/>
<circle cx="30" cy="20" r="5" fill="none" stroke="black"/>
</svg>"#;

    fn ext(p: &Polyline<f64>) -> (f64, f64, f64, f64) {
        let e = p.extents().unwrap();
        (e.min_x, e.min_y, e.max_x, e.max_y)
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.02
    }

    fn has_arc(p: &Polyline<f64>) -> bool {
        p.iter_vertexes().any(|v| v.bulge.abs() > 1e-9)
    }

    #[test]
    fn dxf_carre_et_trou() {
        let d = load("a.dxf", &square_hole_dxf(Some(4))).unwrap();
        assert_eq!(d.contours.len(), 2, "{:?}", d.contours);
        assert!(d.contours.iter().all(|c| c.is_closed()));
        assert_eq!(d.unit, Some(Unit::Mm));
        let hole = d.contours.iter().find(|c| ext(c).2 < 40.0).unwrap();
        assert!(has_arc(hole), "the circle stays arcs");
        let (x0, y0, x1, y1) = ext(hole);
        assert!(near(x0, 20.0) && near(y0, 20.0) && near(x1, 30.0) && near(y1, 30.0));
    }

    #[test]
    fn chainage_lignes_en_vrac() {
        // square in random order, some lines reversed, small gaps (< 0.01)
        let e = [
            line(50.0, 50.0, 50.0, 0.0),
            line(0.0, 0.0, 0.0, 50.0),
            line(0.004, 50.0, 50.0, 50.0),
            line(50.0, 0.0, 0.0, 0.0),
        ]
        .concat();
        let d = load("a.dxf", &dxf(Some(4), &e)).unwrap();
        assert_eq!(d.contours.len(), 1, "{:?}", d.contours);
        assert!(d.contours[0].is_closed());
        assert_eq!(d.contours[0].vertex_count(), 4);
        assert!(near(d.contours[0].area().abs(), 2500.0));
    }

    #[test]
    fn dxf_unites() {
        assert_eq!(
            load("a.dxf", &square_hole_dxf(Some(1))).unwrap().unit,
            Some(Unit::Inch)
        );
        assert_eq!(
            load("a.dxf", &square_hole_dxf(Some(5))).unwrap().unit,
            Some(Unit::Cm)
        );
        assert_eq!(load("a.dxf", &square_hole_dxf(None)).unwrap().unit, None);
        assert_eq!(load("a.dxf", &square_hole_dxf(Some(0))).unwrap().unit, None);
    }

    #[test]
    fn dxf_arc_et_polyligne() {
        // slot: two half circles joined by lines, as ARC + LINE, and an LWPOLYLINE with bulges
        let arc = |cx: f64, cy: f64, r: f64, a0: f64, a1: f64| {
            format!("0\nARC\n8\n0\n10\n{cx}\n20\n{cy}\n30\n0\n40\n{r}\n50\n{a0}\n51\n{a1}\n")
        };
        let e = [
            line(0.0, 0.0, 20.0, 0.0),
            arc(20.0, 5.0, 5.0, 270.0, 90.0),
            line(20.0, 10.0, 0.0, 10.0),
            arc(0.0, 5.0, 5.0, 90.0, 270.0),
        ]
        .concat();
        let d = load("a.dxf", &dxf(Some(4), &e)).unwrap();
        assert_eq!(d.contours.len(), 1);
        let (x0, _, x1, y1) = ext(&d.contours[0]);
        assert!(
            near(x0, -5.0) && near(x1, 25.0) && near(y1, 10.0),
            "{:?}",
            ext(&d.contours[0])
        );
        let lw = "0\nLWPOLYLINE\n8\n0\n90\n2\n70\n1\n10\n0\n20\n0\n42\n1\n10\n10\n20\n0\n42\n1\n";
        let d = load("a.dxf", &dxf(Some(4), lw)).unwrap();
        assert!(
            d.contours[0].is_closed()
                && near(d.contours[0].area().abs(), std::f64::consts::PI * 25.0)
        );
    }

    #[test]
    fn dxf_textes_ignores_avec_note() {
        let e = [
            line(0.0, 0.0, 10.0, 0.0),
            "0\nTEXT\n8\n0\n10\n0\n20\n0\n40\n2\n1\nHello\n".to_string(),
        ]
        .concat();
        let d = load("a.dxf", &dxf(Some(4), &e)).unwrap();
        assert_eq!(d.contours.len(), 1);
        assert!(!d.contours[0].is_closed(), "open line");
        assert_eq!(
            (d.contours[0].at(0).x, d.contours[0].at(1).x),
            (0.0, 10.0),
            "drawn direction kept"
        );
        assert!(d.notes.iter().any(|n| n.contains("TEXT")), "{:?}", d.notes);
    }

    #[test]
    fn svg_carre_et_trou() {
        let d = load("a.svg", SQUARE_HOLE_SVG.as_bytes()).unwrap();
        assert_eq!(d.unit, Some(Unit::Mm));
        assert_eq!(d.contours.len(), 2, "{:?}", d.contours);
        assert!(d.contours.iter().all(|c| c.is_closed()));
        let sq = d.contours.iter().find(|c| ext(c).2 > 40.0).unwrap();
        let (x0, y0, x1, y1) = ext(sq);
        assert!(
            near(x0, 5.0) && near(x1, 55.0) && near(y1 - y0, 50.0),
            "{:?}",
            ext(sq)
        );
        let hole = d.contours.iter().find(|c| ext(c).2 < 40.0).unwrap();
        assert!(has_arc(hole), "the circle comes back as arcs, not segments");
        assert!(hole.vertex_count() <= 8, "{}", hole.vertex_count());
        // Y up: the hole near the top of the SVG (y = 20 down) is in the upper half
        let (_, hy0, _, hy1) = ext(hole);
        let mid = (hy0 + hy1) / 2.0;
        assert!(
            near(mid - y0, 40.0 - 5.0),
            "hole at {mid}, square from {y0}"
        );
        assert!(near(hy1 - hy0, 10.0));
    }

    #[test]
    fn svg_unites_viewbox_mm() {
        // 100 user units = 10 mm
        let s = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 100 100"><path d="M10 10 H90 V90 H10 Z" fill="none" stroke="black"/></svg>"#;
        let d = load("b.SVG", s.as_bytes()).unwrap();
        let (x0, _, x1, _) = ext(&d.contours[0]);
        assert!(near(x1 - x0, 8.0), "{x0} {x1}");
        // no size: px at 96 per inch
        let s =
            r#"<svg xmlns="http://www.w3.org/2000/svg"><path d="M0 0 H96" stroke="black"/></svg>"#;
        let d = load("b.svg", s.as_bytes()).unwrap();
        let (x0, _, x1, _) = ext(&d.contours[0]);
        assert!(near(x1 - x0, 25.4));
        assert!(!d.contours[0].is_closed());
    }

    /// Closed contours: even nesting = OUTSIDE, odd = INSIDE; open = ON LINE.
    #[test]
    fn reconnaissance_auto() {
        // a small part (Ø 20) drawn in a big hole (Ø 60) of a square, and an open line
        let ents = [
            line(0.0, 0.0, 100.0, 0.0),
            line(100.0, 0.0, 100.0, 100.0),
            line(100.0, 100.0, 0.0, 100.0),
            line(0.0, 100.0, 0.0, 0.0),
            circle(50.0, 50.0, 30.0),
            circle(50.0, 50.0, 10.0),
            line(5.0, 5.0, 15.0, 5.0),
        ]
        .concat();
        let d = load("a.dxf", &dxf(Some(4), &ents)).unwrap();
        let roles = classify(&d.contours);
        let size = |i: usize| ext(&d.contours[i]).2 - ext(&d.contours[i]).0;
        for (i, r) in roles.iter().enumerate() {
            let want = if !d.contours[i].is_closed() {
                Role::OnLine
            } else if near(size(i), 60.0) {
                Role::Inside
            } else {
                Role::Outside
            };
            assert_eq!(*r, want, "contour {i} size {}", size(i));
        }
        let im = Imported::new("a.dxf".into(), d);
        assert_eq!(im.roles, roles);
        assert_eq!(im.unit, Unit::Mm);
        // #60: a whole group changed at once, one contour still on its own
        let mut g = im;
        let n_out = g.roles.iter().filter(|r| **r == Role::Outside).count();
        assert_eq!(g.set_group_role(Role::Outside, Role::Inside, 4), 0);
        assert_eq!(
            g.roles.iter().filter(|r| **r == Role::Inside).count(),
            roles.iter().filter(|r| **r == Role::Inside).count() + n_out
        );
        assert_eq!(g.set_group_role(Role::Inside, Role::Outside, 4), 0);
        assert!(g.roles.iter().all(|r| *r != Role::Inside));
        let outs: Vec<usize> = (0..g.roles.len())
            .filter(|i| g.roles[*i] == Role::Outside)
            .collect();
        assert_eq!(outs.len(), 3);
        assert!(
            outs.iter().all(|i| g.tabs[*i] == 4),
            "OUTSIDE gets the default tabs"
        );
        // the open line refuses OUTSIDE, stays ON LINE
        assert_eq!(g.set_group_role(Role::OnLine, Role::Outside, 4), 1);
        g.set_group_tabs(Role::Outside, 2);
        // still one by one
        g.tabs[outs[0]] = 6;
        g.roles[outs[1]] = Role::Ignore;
        assert_eq!((g.tabs[outs[0]], g.tabs[outs[2]]), (6, 2));
        assert_eq!(g.roles[outs[1]], Role::Ignore);
        let none = Imported::new(
            "b.dxf".into(),
            load("b.dxf", &square_hole_dxf(None)).unwrap(),
        );
        assert_eq!(none.unit, Unit::Mm, "unknown: mm");
        assert!(
            none.drawing.notes.iter().any(|n| n.contains("mm")),
            "with a warning {:?}",
            none.drawing.notes
        );
    }

    /// ELLIPSE center and major axis are in world coordinates, even with extrusion −Z
    /// (only the curve turns the other way).
    #[test]
    fn ellipse_normale_negative() {
        let el = |nz: i32| {
            format!("0\nELLIPSE\n8\n0\n10\n50\n20\n20\n30\n0\n11\n10\n21\n0\n31\n0\n210\n0\n220\n0\n230\n{nz}\n40\n0.5\n41\n0\n42\n6.283185307179586\n")
        };
        for nz in [1, -1] {
            let d = load("e.dxf", &dxf(Some(4), &el(nz))).unwrap();
            let (x0, y0, x1, y1) = ext(&d.contours[0]);
            assert!(
                near(x0, 40.0) && near(x1, 60.0) && near(y0, 15.0) && near(y1, 25.0),
                "normal {nz}: {:?}",
                ext(&d.contours[0])
            );
        }
    }

    /// Geometry that is not a number (broken file) is refused, never passed on.
    #[test]
    fn geometrie_non_finie_refusee() {
        let e = [
            line(0.0, 0.0, 10.0, 0.0),
            "0\nLINE\n8\n0\n10\nNaN\n20\n0\n30\n0\n11\n5\n21\n5\n31\n0\n".to_string(),
        ]
        .concat();
        assert!(load("a.dxf", &dxf(Some(4), &e)).is_err());
    }

    /// Passe VPS 2026-12-04: a broken SVG with a point 10^29 mm away was refused only
    /// after fitting its curves, which never ended (memory full). Refused at once now.
    #[test]
    fn coordonnees_hors_limites() {
        let s = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><path d="M56.5587e28.6775 C88 33 32 23 14 86 Q61 24 38 80" fill="none" stroke="black"/></svg>"#;
        assert!(load("a.svg", s.as_bytes()).is_err());
        let e = [line(0.0, 0.0, 10.0, 0.0), line(0.0, 0.0, 2e9, 0.0)].concat();
        assert!(load("a.dxf", &dxf(Some(4), &e)).is_err());
        // 900 m is still a drawing
        assert!(load("a.dxf", &dxf(Some(6), &line(0.0, 0.0, 0.9, 0.0))).is_ok());
    }

    #[test]
    fn fichier_illisible() {
        assert!(load("a.dxf", b"garbage").is_err());
        assert!(load("a.svg", b"<html>").is_err());
        assert!(load("a.dxf", &dxf(Some(4), "")).is_err_and(|e| e.contains("contour")));
        assert!(load("a.png", b"x").is_err());
    }
}
