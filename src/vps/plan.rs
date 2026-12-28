//! Work plan: the stock and a list of operations, written as ONE program (Haas adds each VPS
//! operation after the others, Siemens and Mazak keep a list of steps). No egui here.

use super::*;
use crate::drawing::{Drawing, Imported, Role, Unit};
use cavalier_contours::polyline::{PlineSource, PlineSourceMut, Polyline};
use std::ops::Range;
use std::sync::Arc;

/// Block of material: its top is Z0.
#[derive(Clone, Debug, PartialEq)]
pub struct Stock {
    pub anchor: Anchor,
    pub x: f64,
    pub y: f64,
    pub len: f64,
    pub wid: f64,
    pub thick: f64,
}

#[derive(Clone, Debug)]
pub struct Op {
    /// Turned off: kept in the list, not in the program.
    pub on: bool,
    pub t: Template,
    pub c: Common,
    pub drawing: Option<Arc<Imported>>,
}

/// ER collet holder: size, nut Ø and height, largest shank (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Er {
    pub size: u32,
    pub nut: f32,
    pub high: f32,
    pub max: f32,
}

/// Nuts of the REGO-FIX catalogue (inventor of the system): MS for ER 8, Hi-Q for the others.
pub const ER: [Er; 7] = [
    er(8, 12.0, 10.8, 5.0),
    er(11, 19.0, 11.3, 7.0),
    er(16, 28.0, 17.5, 10.0),
    er(20, 34.0, 19.0, 13.0),
    er(25, 42.0, 20.0, 16.0),
    er(32, 50.0, 22.5, 20.0),
    er(40, 63.0, 25.5, 26.0),
];

const fn er(size: u32, nut: f32, high: f32, max: f32) -> Er {
    Er {
        size,
        nut,
        high,
        max,
    }
}

/// Holder of size `size`; 0: the smallest that takes a shank of Ø `dia`, else the largest.
pub fn holder(size: u32, dia: f32) -> Er {
    let fits = |e: &&Er| {
        if size == 0 {
            dia <= e.max
        } else {
            e.size == size
        }
    };
    *ER.iter().find(fits).unwrap_or(&ER[ER.len() - 1])
}

/// What all the operations share, like the header of a ShopMill program.
#[derive(Clone, Debug)]
pub struct Plan {
    pub stock: Stock,
    pub wcs: usize,
    pub safe_z: f64,
    pub inch: bool,
    /// Optional stop (M1) after each tool.
    pub stops: bool,
    /// ER collet holder drawn in the simulation (8 to 40; 0: the smallest that takes the tool).
    pub er: u32,
    pub ops: Vec<Op>,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            stock: Stock {
                anchor: Anchor::LowerLeft,
                x: 0.0,
                y: 0.0,
                len: 100.0,
                wid: 60.0,
                thick: 20.0,
            },
            wcs: 1,
            safe_z: 5.0,
            inch: false,
            stops: true,
            er: 0,
            ops: vec![],
        }
    }
}

/// The program of a plan.
#[derive(Clone, Debug, Default)]
pub struct Output {
    pub lines: Vec<String>,
    /// Lines of each operation (empty: off or refused).
    pub spans: Vec<Range<usize>>,
    /// Message of each operation that cannot be made.
    pub errors: Vec<Option<String>>,
    /// Notes of each operation.
    pub notes: Vec<Vec<String>>,
    /// Tools in the order they are called (a tool called twice is there twice).
    pub tools: Vec<u32>,
}

impl Output {
    /// Every operation that is on can be made, and there is one.
    pub fn ok(&self) -> bool {
        !self.tools.is_empty() && self.errors.iter().all(|e| e.is_none())
    }

    pub fn text(&self) -> String {
        self.lines.join("\n") + "\n"
    }
}

impl Plan {
    pub fn scaled(&self, k: f64, inch: bool) -> Plan {
        let s = &self.stock;
        Plan {
            stock: Stock {
                anchor: s.anchor,
                x: s.x * k,
                y: s.y * k,
                len: s.len * k,
                wid: s.wid * k,
                thick: s.thick * k,
            },
            safe_z: self.safe_z * k,
            inch,
            ops: self
                .ops
                .iter()
                .map(|o| Op {
                    t: o.t.scaled(k),
                    c: Common {
                        inch,
                        ..o.c.scaled(k)
                    },
                    ..o.clone()
                })
                .collect(),
            ..self.clone()
        }
    }

    /// Common parameters of an operation once in the plan: the shared ones come from it.
    fn common(&self, o: &Op, z_top: Option<f64>) -> Common {
        Common {
            wcs: self.wcs,
            safe_z: self.safe_z,
            inch: self.inch,
            z_top,
            plasma: None,
            ..o.c.clone()
        }
    }

    /// One program: a tool is called only when it changes, the spindle keeps turning
    /// between two operations of the same tool, M1 after each tool.
    pub fn generate(&self, z_top: Option<f64>) -> Output {
        let mut out = Output::default();
        let o = Out::new(self.inch);
        let u = if self.inch { "po" } else { "mm" };
        let s = &self.stock;
        let mut l = vec![
            "(VPS - PLAN D'USINAGE)".to_string(),
            format!(
                "(Brut {} x {} x {} {u}, dessus = Z0)",
                o.num(s.len),
                o.num(s.wid),
                o.num(s.thick)
            ),
            format!("G90 G94 G17 {}", if self.inch { "G20" } else { "G21" }),
            format!("G{}", 53 + self.wcs.clamp(1, 6)),
        ];
        // up before a tool change and at the end: top of the machine, else the safe Z
        let up = |l: &mut Vec<String>| {
            l.push(format!("G0 Z{}", o.num(self.safe_z)));
            if let Some(z) = z_top {
                l.push(format!("G53 G0 Z{}", o.num(z)));
            }
        };
        let mut now: Option<(u32, f64, Coolant)> = None;
        for (k, op) in self.ops.iter().enumerate() {
            let at = l.len();
            out.spans.push(at..at);
            out.errors.push(None);
            out.notes.push(vec![]);
            if !op.on {
                continue;
            }
            let c = self.common(op, z_top);
            let (body, notes) = match toolpath(&op.t, &c, op.drawing.as_deref()) {
                Ok(v) => v,
                Err(e) => {
                    out.errors[k] = Some(e);
                    continue;
                }
            };
            out.notes[k] = notes;
            let spin = format!("S{} M3", c.rpm.round());
            let changed = now.is_none_or(|n| n.0 != c.tool);
            if changed {
                if let Some((_, _, cool)) = now {
                    up(&mut l);
                    if cool != Coolant::Off {
                        l.push("M9".into());
                    }
                    l.push("M5".into());
                    if self.stops {
                        l.push("M1".into());
                    }
                }
                out.tools.push(c.tool);
            }
            let at = l.len();
            l.push(format!("(--- {} : {} T{} ---)", k + 1, op.t.name(), c.tool));
            if changed {
                l.push(format!("T{} M6", c.tool));
            }
            if changed || now.is_some_and(|n| n.1 != c.rpm) {
                l.push(spin);
            }
            let cool = now.filter(|_| !changed).map_or(Coolant::Off, |n| n.2);
            if cool != c.coolant {
                // M7 and M8 add up: off first
                if cool != Coolant::Off {
                    l.push("M9".into());
                }
                l.extend(c.coolant.code().map(String::from));
            }
            let mut body = body
                .lines
                .into_iter()
                .skip_while(|b| b.starts_with("G0 Z"))
                .peekable();
            // X Y at the top of the machine after a tool change, at the safe Z otherwise
            match z_top.filter(|_| changed) {
                Some(z) => {
                    l.push(format!("G53 G0 Z{}", o.num(z)));
                    if let Some(xy) = body.next_if(|b| b.starts_with("G0") && !b.contains('Z')) {
                        l.push(xy);
                    }
                    l.push(format!("G0 Z{}", o.num(self.safe_z)));
                }
                None => l.push(format!("G0 Z{}", o.num(self.safe_z))),
            }
            l.extend(body);
            l.push(format!("G0 Z{}", o.num(self.safe_z)));
            now = Some((c.tool, c.rpm, c.coolant));
            out.spans[k] = at..l.len();
        }
        if let Some((_, _, cool)) = now {
            up(&mut l);
            if cool != Coolant::Off {
                l.push("M9".into());
            }
        }
        l.push("M5".into());
        l.push("M30".into());
        out.lines = l;
        out
    }

    /// Text of a .vps file.
    pub fn save(&self) -> String {
        let (s, b) = (&self.stock, |v: bool| v as u8);
        let anchor = Anchor::ALL.iter().position(|a| *a == s.anchor).unwrap_or(0);
        let mut t = format!(
            "VANADIUM VPS 1\ninch={}\nwcs={}\nsafe_z={}\nstops={}\ner={}\nstock={anchor},{},{},{},{},{}\n",
            b(self.inch),
            self.wcs,
            self.safe_z,
            b(self.stops),
            self.er,
            s.x,
            s.y,
            s.len,
            s.wid,
            s.thick
        );
        for op in &self.ops {
            let (mut tpl, mut c) = (op.t.clone(), op.c.clone());
            t += &format!("[{}]\non={}\n", key(&op.t), b(op.on));
            let mut w = |n: &str, v: Val| {
                t += &match v {
                    Val::Len(v) | Val::Num(v) => format!("{n}={v}\n"),
                    Val::Int(v) => format!("{n}={v}\n"),
                    Val::On(v) => format!("{n}={}\n", *v as u8),
                    Val::Text(v) => format!("{n}={}\n", v.replace(['\n', '\r'], " ")),
                    Val::Pts(p) => format!("{n}={}\n", pairs(p.iter().map(|p| vec![p.0, p.1]))),
                }
            };
            tpl.visit(&mut |n, v| w(n, v));
            // the same names in both (x of the shape, …) stay apart
            c.visit(&mut |n, v| w(&format!("c.{n}"), v));
            if let Some(d) = &op.drawing {
                let unit = Unit::ALL.iter().position(|u| *u == d.unit).unwrap_or(0);
                t += &format!(
                    "d.name={}\nd.unit={unit}\n",
                    d.name.replace(['\n', '\r'], " ")
                );
                if d.scale != [1.0; 2] {
                    t += &format!("d.scale={},{}\n", d.scale[0], d.scale[1]);
                }
                for (i, p) in d.drawing.contours.iter().enumerate() {
                    let role = ROLES.iter().position(|r| Some(r) == d.roles.get(i));
                    t += &format!(
                        "d.contour={},{},{}|{}\n",
                        b(p.is_closed()),
                        role.unwrap_or(0),
                        d.tabs.get(i).copied().unwrap_or(0),
                        pairs(p.iter_vertexes().map(|v| vec![v.x, v.y, v.bulge]))
                    );
                }
            }
        }
        t
    }

    /// Reads a .vps file. Unknown names are skipped; a wrong value stops the reading (a plan
    /// read halfway would machine something else).
    pub fn load(text: &str) -> Result<Plan, String> {
        let mut lines = text.lines().enumerate();
        if lines.next().map(|l| l.1.trim()) != Some("VANADIUM VPS 1") {
            return Err(t!("ce n'est pas un plan VPS", "this is not a VPS plan"));
        }
        let bad = |i: usize| t!("ligne {} illisible", "line {} cannot be read", i + 1);
        let mut p = Plan {
            ops: vec![],
            ..Default::default()
        };
        // values of each operation, given to its template at the end
        let mut vals: Vec<Vec<(usize, String, String)>> = vec![];
        for (i, l) in lines {
            let l = l.trim_end();
            if l.is_empty() {
                continue;
            }
            if let Some(k) = l.strip_prefix('[').and_then(|k| k.strip_suffix(']')) {
                let t = Template::defaults().into_iter().find(|t| key(t) == k);
                p.ops.push(Op {
                    on: true,
                    t: t.ok_or_else(|| bad(i))?,
                    c: Common::default(),
                    drawing: None,
                });
                vals.push(vec![]);
                continue;
            }
            let (k, v) = l.split_once('=').ok_or_else(|| bad(i))?;
            if let Some(last) = vals.last_mut() {
                last.push((i, k.to_string(), v.to_string()));
                continue;
            }
            let n = floats(v).ok_or_else(|| bad(i))?;
            match (k, n.as_slice()) {
                ("inch", [v]) => p.inch = *v != 0.0,
                ("stops", [v]) => p.stops = *v != 0.0,
                ("er", [v]) if *v == 0.0 || ER.iter().any(|e| e.size as f64 == *v) => {
                    p.er = *v as u32
                }
                ("wcs", [v]) if (1.0..=6.0).contains(v) => p.wcs = *v as usize,
                ("safe_z", [v]) => p.safe_z = *v,
                ("stock", [a, x, y, len, wid, thick]) => {
                    p.stock = Stock {
                        anchor: Anchor::ALL[(*a as usize).min(8)],
                        x: *x,
                        y: *y,
                        len: *len,
                        wid: *wid,
                        thick: *thick,
                    }
                }
                ("inch" | "er" | "stops" | "wcs" | "safe_z" | "stock", _) => return Err(bad(i)),
                _ => {}
            }
        }
        let inch = p.inch;
        for (op, vals) in p.ops.iter_mut().zip(vals) {
            op.c.inch = inch;
            let mut err = None;
            let mut set = |name: &str, v: Val| {
                let Some((i, _, s)) = vals.iter().find(|x| x.1 == name) else {
                    return;
                };
                let ok = match v {
                    Val::Text(t) => {
                        *t = s.clone();
                        true
                    }
                    Val::Len(t) | Val::Num(t) => one(s).map(|n| *t = n).is_some(),
                    // counts: no more than the page allows
                    Val::Int(t) => one(s)
                        .filter(|n| (0.0..=1e9).contains(n))
                        .map(|n| *t = n as u32)
                        .is_some(),
                    Val::On(t) => one(s).map(|n| *t = n != 0.0).is_some(),
                    Val::Pts(t) => rows(s, 2)
                        .map(|r| *t = r.iter().map(|q| (q[0], q[1])).collect())
                        .is_some(),
                };
                if !ok {
                    err.get_or_insert(*i);
                }
            };
            op.t.visit(&mut |n, v| set(n, v));
            op.c.visit(&mut |n, v| set(&format!("c.{n}"), v));
            if let Some(i) = err {
                return Err(bad(i));
            }
            if let Template::DrillGrid { nx, ny, .. } = &mut op.t {
                (*nx, *ny) = ((*nx).min(200), (*ny).min(200));
            }
            if let Template::BoltCircle { n, .. } = &mut op.t {
                *n = (*n).min(360);
            }
            op.on = !vals.iter().any(|v| v.1 == "on" && v.2 == "0");
            op.drawing = drawing(&vals).map_err(bad)?.map(Arc::new);
        }
        Ok(p)
    }
}

const ROLES: [Role; 5] = [
    Role::Outside,
    Role::Inside,
    Role::OnLine,
    Role::Pocket,
    Role::Ignore,
];

/// Name of a template in a file: its program name, which never changes with the language.
fn key(t: &Template) -> &'static str {
    let n = t.file_name();
    n.strip_prefix("vps-")
        .and_then(|n| n.strip_suffix(".nc"))
        .unwrap_or(n)
}

fn one(s: &str) -> Option<f64> {
    s.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

fn floats(s: &str) -> Option<Vec<f64>> {
    s.split(',').map(one).collect()
}

/// "a,b;c,d" rows of `n` numbers.
fn rows(s: &str, n: usize) -> Option<Vec<Vec<f64>>> {
    let rows = s.split(';').filter(|r| !r.is_empty());
    rows.map(|r| floats(r).filter(|v| v.len() == n)).collect()
}

fn pairs(it: impl Iterator<Item = Vec<f64>>) -> String {
    let row = |v: Vec<f64>| v.iter().map(f64::to_string).collect::<Vec<_>>().join(",");
    it.map(row).collect::<Vec<_>>().join(";")
}

/// The drawing kept in an operation; Err: number of the wrong line.
fn drawing(vals: &[(usize, String, String)]) -> Result<Option<Imported>, usize> {
    let Some(name) = vals.iter().find(|v| v.1 == "d.name") else {
        return Ok(None);
    };
    let mut d = Drawing {
        unit: Some(Unit::Mm),
        ..Default::default()
    };
    let (mut roles, mut tabs) = (vec![], vec![]);
    let mut scale = [1.0; 2];
    for (i, k, v) in vals {
        match k.as_str() {
            "d.unit" => {
                let n = one(v).ok_or(*i)?;
                d.unit = Some(*Unit::ALL.get(n as usize).ok_or(*i)?);
            }
            "d.scale" => {
                let s = floats(v).and_then(|s| <[f64; 2]>::try_from(s).ok());
                scale = s.filter(|s| s.iter().all(|k| *k > 0.0)).ok_or(*i)?;
            }
            "d.contour" => {
                let (head, pts) = v.split_once('|').ok_or(*i)?;
                let h = floats(head).filter(|h| h.len() == 3).ok_or(*i)?;
                let mut p = Polyline::new();
                p.set_is_closed(h[0] != 0.0);
                for r in super::plan::rows(pts, 3).ok_or(*i)? {
                    p.add(r[0], r[1], r[2]);
                }
                d.contours.push(p);
                roles.push(*ROLES.get(h[1] as usize).ok_or(*i)?);
                tabs.push((h[2] as u32).min(20));
            }
            _ => {}
        }
    }
    let mut im = Imported::new(name.2.clone(), d);
    (im.roles, im.tabs) = (roles, tabs);
    (im.scale, im.keep_ratio) = (scale, scale[0] == scale[1]);
    Ok(Some(im))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gcode;

    fn op(t: Template, tool: u32, dia: f64) -> Op {
        Op {
            on: true,
            t,
            c: Common {
                tool,
                tool_dia: dia,
                ..Default::default()
            },
            drawing: None,
        }
    }

    pub(super) fn part() -> Plan {
        let d = Template::defaults();
        let mut p = Plan::default();
        p.ops = vec![
            op(d[0].clone(), 1, 6.0),
            op(d[1].clone(), 1, 6.0),
            op(d[6].clone(), 2, 5.0),
        ];
        p
    }

    /// One tool call per tool, the spindle left running between operations of the same tool,
    /// everything accepted by the checker, a stop after each tool.
    #[test]
    fn plan_un_seul_programme() {
        let mut p = part();
        let g = p.generate(Some(-1.0));
        assert!(g.ok(), "{:?}", g.errors);
        let n = |w: &str| g.lines.iter().filter(|l| *l == w).count();
        assert_eq!(
            (n("T1 M6"), n("T2 M6"), n("M5"), n("M1"), n("M30")),
            (1, 1, 2, 1, 1)
        );
        assert_eq!(g.tools, [1, 2]);
        let issues = gcode::check(&g.lines);
        assert!(
            issues.iter().all(|i| i.level == gcode::Level::Info),
            "{issues:?}"
        );
        // up at the top of the machine before the tool change, spindle off
        let t2 = g.lines.iter().position(|l| l == "T2 M6").unwrap();
        assert_eq!(g.lines[t2 - 4..t2 - 1], ["G53 G0 Z-1", "M5", "M1"]);
        assert!(g.lines[t2 - 1].starts_with("(--- 3"));
        // the same moves as the operations alone
        let clean = |l: &[String]| l.iter().map(|l| gcode::clean_line(l)).collect::<Vec<_>>();
        let an = gcode::analyze(&clean(&g.lines), 3000.0);
        for (k, o) in p.ops.iter().enumerate() {
            let alone = generate(&o.t, &o.c).unwrap();
            let a = gcode::analyze(&clean(&alone.lines), 3000.0);
            let cut = |s: &&gcode::Seg| !s.rapid;
            let want: f32 = a.segs.iter().filter(cut).map(len).sum();
            let r = &g.spans[k];
            let got: f32 = an
                .segs
                .iter()
                .filter(cut)
                .filter(|s| r.contains(&(s.line as usize)))
                .map(len)
                .sum();
            assert!((want - got).abs() < 1.5, "{k}: {want} {got}");
        }
        // off: not in the program; an operation refused: named, no program
        p.ops[2].on = false;
        assert_eq!(p.generate(None).tools, [1]);
        p.ops[1].c.tool_dia = 80.0;
        let g = p.generate(None);
        assert!(!g.ok() && g.errors[1].is_some() && g.errors[0].is_none());
        assert!(!Plan::default().generate(None).ok(), "empty plan");
    }

    fn len(s: &gcode::Seg) -> f32 {
        (0..3)
            .map(|k| (s.b[k] - s.a[k]).powi(2))
            .sum::<f32>()
            .sqrt()
    }

    /// A saved plan comes back the same, drawing included; a damaged file is refused.
    #[test]
    fn plan_fichier_aller_retour() {
        let mut p = part();
        p.ops = Template::defaults()
            .into_iter()
            .map(|t| op(t, 3, 4.0))
            .collect();
        p.ops[8].on = false;
        p.ops[2].c.finish.on = true;
        p.ops[2].c.coolant = Coolant::Flood;
        p.stock.thick = 12.7;
        p.er = 25;
        let d = crate::drawing::load(
            "carre.svg",
            crate::drawing::tests::SQUARE_HOLE_SVG.as_bytes(),
        );
        let mut d = Imported::new("carre.svg".into(), d.unwrap());
        d.roles[0] = Role::Pocket;
        d.scale = [1.5, 1.2];
        p.ops[9].drawing = Some(Arc::new(d));
        let txt = p.save();
        let q = Plan::load(&txt).unwrap();
        assert_eq!(q.save(), txt);
        assert_eq!(q.stock, p.stock);
        for (a, b) in p.ops.iter().zip(&q.ops) {
            assert_eq!((a.on, &a.t), (b.on, &b.t));
            let mut c = b.c.clone();
            c.tool_dia = a.c.tool_dia; // from the TOOL table
            assert_eq!(a.c, c);
        }
        let mut same = q.clone();
        same.ops.iter_mut().for_each(|o| o.c.tool_dia = 4.0);
        assert_eq!(same.generate(None).lines, p.generate(None).lines);
        assert!(Plan::load("G0 X0").is_err());
        assert!(Plan::load(&txt.replace("er=25", "er=26")).is_err());
        assert_eq!(
            Plan::load(&txt.replace("er=25\n", "")).unwrap().er,
            0,
            "older file"
        );
        for wrong in ["0,1", "-1,1", "1", "nan,1"] {
            assert!(
                Plan::load(&txt.replace("d.scale=1.5,1.2", &format!("d.scale={wrong}"))).is_err()
            );
        }
        let old = Plan::load(&txt.replace("d.scale=1.5,1.2\n", "")).unwrap();
        assert_eq!(old.ops[9].drawing.as_ref().unwrap().scale, [1.0; 2]);
        for wrong in ["nan", "inf", "abc", ""] {
            assert!(Plan::load(&txt.replace("c.depth=3", &format!("c.depth={wrong}"))).is_err());
        }
        assert!(Plan::load(&txt.replace("[poche-rect]", "[autre]")).is_err());
    }

    #[test]
    fn porte_outil_er() {
        for (size, dia, want) in [
            (0, 3.0, 8),
            (0, 6.0, 11),
            (0, 12.7, 20),
            (0, 50.0, 40),
            (32, 6.0, 32),
        ] {
            assert_eq!(holder(size, dia).size, want, "ER{size} Ø{dia}");
        }
        assert!(ER
            .windows(2)
            .all(|w| w[0].nut < w[1].nut && w[0].max < w[1].max));
    }

    #[test]
    fn plan_mm_pouces() {
        let p = part();
        let i = p.scaled(1.0 / 25.4, true);
        assert!((i.stock.len - 100.0 / 25.4).abs() < 1e-9 && i.ops[0].c.inch);
        let g = i.generate(None);
        assert!(g.ok() && g.lines.iter().any(|l| l.contains("G20")));
    }
}
