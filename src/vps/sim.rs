//! Material removal: the block as a grid of heights, cut by every move of the program. Finds
//! the rapids through the material and the cuts under the block, and draws the part.
//!
//! shortcut: three axes, tool without its holder (the TOOL table has no flute length); add
//! the holder when the table gives it.

/// Shape of the tool under its tip.
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Flat {
        r: f32,
    },
    /// Cone: flat tip radius, slope (radius per unit of height), largest radius.
    Cone {
        tip: f32,
        slope: f32,
        r: f32,
    },
}

impl Shape {
    fn radius(self) -> f32 {
        match self {
            Shape::Flat { r } | Shape::Cone { r, .. } => r,
        }
    }

    /// Height of the tool above its tip at the distance `d` of its axis.
    fn rise(self, d: f32) -> f32 {
        match self {
            Shape::Flat { .. } => 0.0,
            Shape::Cone { tip, slope, .. } => (d - tip).max(0.0) / slope,
        }
    }
}

/// One straight move of an operation, in mm.
#[derive(Clone, Copy, Debug)]
pub struct Move {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub rapid: bool,
    pub op: usize,
    pub shape: Shape,
    pub hold: Hold,
}

/// What is above the cutting edges: heights from the tip (mm), infinite when not known.
#[derive(Clone, Copy, Debug)]
pub struct Hold {
    /// Length of the flutes.
    pub cut: f32,
    /// Bottom of the collet nut.
    pub stick: f32,
    /// Radius and height of the nut.
    pub nut: [f32; 2],
}

impl Hold {
    #[cfg(test)]
    pub const NONE: Self = Self {
        cut: f32::INFINITY,
        stick: f32::INFINITY,
        nut: [0.0; 2],
    };

    /// Height of the nut at `d` from the axis: flat, then a bevel (as drawn).
    fn nut_at(&self, d: f32) -> f32 {
        let t = (d / self.nut[0] - NUT_FLAT) / (1.0 - NUT_FLAT);
        self.stick + t.clamp(0.0, 1.0) * NUT_BEVEL * self.nut[1]
    }
}

/// Flat front of a collet nut (part of its radius) and height of its bevel (part of its height).
pub const NUT_FLAT: f32 = 0.72;
pub const NUT_BEVEL: f32 = 0.2;

/// Block: lower-left corner, size, thickness (mm), its top at Z0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub x: f32,
    pub y: f32,
    pub len: f32,
    pub wid: f32,
    pub thick: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Alert {
    /// Rapid through the material, at this point.
    Rapid([f32; 3]),
    /// Goes under the block by this much.
    Under(f32),
    /// Removes this thickness in one pass, over twice the tool Ø.
    Deep(f32),
    /// The holder goes into the material by this much (mm), near this X Y.
    Holder(f32, [f32; 2]),
    /// Material this much higher than the flutes: the shank rubs or pushes.
    Shank(f32),
}

/// What is drawn on a band of a tool.
#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Plain,
    /// Flutes of a cutter, 30° helix.
    Flutes(u32),
    /// Wrench slots of a nut.
    Slots(u32),
}

/// Slice of a turned shape: height above the tip and radius at both ends (mm).
#[derive(Clone, Copy)]
pub struct Band {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub color: [u8; 3],
    pub mark: Mark,
}

/// Tool and holder, seen through: the tip, then the bands from the tip up.
pub struct Turned {
    pub at: [f32; 3],
    pub bands: Vec<Band>,
}

impl Turned {
    fn draw(
        &self,
        img: &mut [u8],
        far: &[f32],
        size: (usize, usize),
        proj: &dyn Fn([f32; 3]) -> [f32; 3],
    ) {
        const N: usize = 48;
        let mut layer = vec![0u8; img.len()];
        let mut near = vec![f32::MAX; far.len()];
        for b in &self.bands {
            let long = b.to[0] - b.from[0];
            // the flutes turn: thin slices
            let cuts = match b.mark {
                Mark::Flutes(_) => (long / (b.to[1] * 0.2).max(0.2)).clamp(1.0, 60.0) as usize,
                _ => 1,
            };
            for j in 0..cuts {
                let end = |k: usize| {
                    let t = k as f32 / cuts as f32;
                    [b.from[0] + long * t, b.from[1] + (b.to[1] - b.from[1]) * t]
                };
                let (lo, hi) = (end(j), end(j + 1));
                for i in 0..N {
                    let ang = |k: usize| k as f32 / N as f32 * std::f32::consts::TAU;
                    let p = |[z, r]: [f32; 2], k: usize| {
                        proj([
                            self.at[0] + r * ang(k).cos(),
                            self.at[1] + r * ang(k).sin(),
                            self.at[2] + z,
                        ])
                    };
                    let a = (ang(i) + ang(i + 1)) / 2.0;
                    // light from the front left; a flat ring gets the same everywhere
                    let side = long / long.hypot(b.to[1] - b.from[1]).max(1e-6);
                    let face = (a - 4.1).cos().max(0.0);
                    let mut l =
                        0.5 + side * (0.3 * face + 0.2 * face.powi(12)) + (1.0 - side) * 0.2;
                    let turn = |n: u32, z: f32| {
                        let twist = z * 0.577 / b.to[1].max(0.1);
                        ((a - twist) * n as f32 / std::f32::consts::TAU).rem_euclid(1.0)
                    };
                    match b.mark {
                        Mark::Flutes(n) if turn(n, lo[0]) < 0.42 => l *= 0.5,
                        Mark::Slots(n) if turn(n, 0.0) < 0.22 => l *= 0.6,
                        _ => {}
                    }
                    let q = [p(lo, i), p(lo, i + 1), p(hi, i + 1), p(hi, i)];
                    quad(&mut layer, &mut near, size, q, shade(b.color, l));
                }
            }
        }
        for (k, z) in near.iter().enumerate().filter(|(_, z)| **z < f32::MAX) {
            // in the material: a ghost only
            let a = if *z < far[k] { 0.74 } else { 0.22 };
            for c in k * 3..k * 3 + 3 {
                img[c] = (img[c] as f32 * (1.0 - a) + layer[c] as f32 * a) as u8;
            }
        }
    }
}

/// Never cut by an operation.
const RAW: u8 = u8::MAX;

#[derive(Clone)]
pub struct Sim {
    pub nx: usize,
    pub ny: usize,
    pub cell: f32,
    pub block: Block,
    pub h: Vec<f32>,
    /// Last operation that cut the cell.
    by: Vec<u8>,
    pub alerts: Vec<(usize, Alert)>,
}

impl Sim {
    /// None when the block has no size.
    pub fn new(block: Block, cells: usize) -> Option<Sim> {
        let big = block.len.max(block.wid);
        let ok = [block.len, block.wid, block.thick]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0);
        if !ok || !(block.x.is_finite() && block.y.is_finite()) {
            return None;
        }
        let cell = big / cells as f32;
        let n = |v: f32| ((v / cell).round() as usize).max(2);
        let (nx, ny) = (n(block.len), n(block.wid));
        Some(Sim {
            nx,
            ny,
            cell,
            block,
            h: vec![0.0; nx * ny],
            by: vec![RAW; nx * ny],
            alerts: vec![],
        })
    }

    pub fn run(&mut self, moves: &[Move]) {
        for m in moves {
            if matches!(m.shape, Shape::Flat { .. }) {
                // the walls beside the tool count too
                let near = m.shape.radius() + 1.5 * self.cell;
                if let Some((v, _)) = self.above(m, near, m.hold.cut, |_| m.hold.cut) {
                    self.note(m.op, Alert::Shank(v));
                }
            }
            self.cut(m);
            if let Some((v, p)) = self.clash(m) {
                self.note(m.op, Alert::Holder(v, p));
            }
        }
    }

    /// Holder in the material during a move, once its tool has cut: by how much, and where.
    pub fn clash(&self, m: &Move) -> Option<(f32, [f32; 2])> {
        self.above(m, m.hold.nut[0], m.hold.stick, |d| m.hold.nut_at(d))
    }

    /// Highest material over a turned shape that follows the move: `floor` is its height
    /// above the tip at a distance from the axis, `low` its lowest, `reach` its radius.
    fn above(
        &self,
        m: &Move,
        reach: f32,
        low: f32,
        floor: impl Fn(f32) -> f32,
    ) -> Option<(f32, [f32; 2])> {
        // nothing is higher than the top of the block (Z0): most moves stop here
        if m.a[2].min(m.b[2]) + low >= 0.0 {
            return None;
        }
        let mut worst = None;
        let (xs, ys) = self.around(m, reach);
        for j in ys {
            for i in xs.clone() {
                let ([x, y], d, z) = self.nearest(m, i, j);
                // cut through: no material left
                let h = self.height(i, j);
                if d > reach || h <= -self.block.thick {
                    continue;
                }
                let v = h - z - floor(d);
                if v > worst.map_or(0.05, |(w, _)| w) {
                    worst = Some((v, [x, y]));
                }
            }
        }
        worst
    }

    /// Cells within `r` of the box of a move.
    fn around(&self, m: &Move, r: f32) -> (Range<usize>, Range<usize>) {
        let lim = |k: usize, o: f32, n: usize| {
            let to = |v: f32| (v - o) / self.cell - 0.5;
            let a = to(m.a[k].min(m.b[k]) - r).ceil().max(0.0) as usize;
            let b = (to(m.a[k].max(m.b[k]) + r).floor() + 1.0).clamp(0.0, n as f32) as usize;
            a.min(b)..b
        };
        (lim(0, self.block.x, self.nx), lim(1, self.block.y, self.ny))
    }

    /// Point of the tool path nearest to a cell, its distance, height of the tip there.
    fn nearest(&self, m: &Move, i: usize, j: usize) -> ([f32; 2], f32, f32) {
        let x = self.block.x + (i as f32 + 0.5) * self.cell;
        let y = self.block.y + (j as f32 + 0.5) * self.cell;
        let (dx, dy) = (m.b[0] - m.a[0], m.b[1] - m.a[1]);
        let l2 = dx * dx + dy * dy;
        if l2 <= 1e-12 {
            let d = (x - m.a[0]).hypot(y - m.a[1]);
            return ([m.a[0], m.a[1]], d, m.a[2].min(m.b[2]));
        }
        let t = (((x - m.a[0]) * dx + (y - m.a[1]) * dy) / l2).clamp(0.0, 1.0);
        let p = [m.a[0] + t * dx, m.a[1] + t * dy];
        (
            p,
            (x - p[0]).hypot(y - p[1]),
            m.a[2] + t * (m.b[2] - m.a[2]),
        )
    }

    fn cut(&mut self, m: &Move) {
        let r = m.shape.radius();
        let l2 = (m.b[0] - m.a[0]).powi(2) + (m.b[1] - m.a[1]).powi(2);
        let low = m.a[2].min(m.b[2]);
        if low > 0.0 {
            return;
        }
        let cell = self.cell;
        let (xs, ys) = self.around(m, r);
        // a rapid may graze a wall: only what is clearly inside the tool counts
        let sure = (r - cell).max(0.0);
        let (mut deep, mut hit, mut touched) = (0.0f32, None, false);
        for j in ys {
            for i in xs.clone() {
                let ([px, py], d, tip) = self.nearest(m, i, j);
                if d > r {
                    continue;
                }
                let z = tip + m.shape.rise(d);
                let k = j * self.nx + i;
                touched = true;
                if self.h[k] > z + 1e-4 {
                    let cut = self.h[k] - z;
                    if m.rapid && cut > 0.02 && d <= sure {
                        hit.get_or_insert([px, py, z]);
                    }
                    // a thin finishing pass on a high wall is not a deep cut
                    if d <= r * 0.5 {
                        deep = deep.max(cut);
                    }
                    self.h[k] = z.max(-self.block.thick);
                    self.by[k] = m.op.min(RAW as usize - 1) as u8;
                }
            }
        }
        let under = -self.block.thick - low;
        if touched && under > 0.01 {
            self.note(m.op, Alert::Under(under));
        }
        if let Some(p) = hit {
            self.note(m.op, Alert::Rapid(p));
        } else if matches!(m.shape, Shape::Flat { .. }) && l2 > 1e-6 && deep > 4.0 * r + 0.01 {
            self.note(m.op, Alert::Deep(deep));
        }
    }

    /// One alert of each kind per operation: the first rapid, the worst of the others.
    fn note(&mut self, op: usize, a: Alert) {
        let kind = std::mem::discriminant(&a);
        let old = self
            .alerts
            .iter_mut()
            .find(|(o, b)| *o == op && std::mem::discriminant(b) == kind);
        match (old, a) {
            (None, a) => self.alerts.push((op, a)),
            (Some((_, Alert::Under(v))), Alert::Under(n))
            | (Some((_, Alert::Deep(v))), Alert::Deep(n))
            | (Some((_, Alert::Shank(v))), Alert::Shank(n)) => *v = v.max(n),
            (Some((_, Alert::Holder(v, p))), Alert::Holder(n, q)) if n > *v => (*v, *p) = (n, q),
            _ => {}
        }
    }

    fn height(&self, i: usize, j: usize) -> f32 {
        self.h[j * self.nx + i]
    }

    /// Draws the part into a w × h image, RGB. `proj` gives the pixel and the distance from the
    /// eye of a point (mm).
    pub fn draw(
        &self,
        (w, h): (usize, usize),
        back: [u8; 3],
        colors: &dyn Fn(usize) -> [u8; 3],
        tool: Option<&Turned>,
        proj: &dyn Fn([f32; 3]) -> [f32; 3],
    ) -> Vec<u8> {
        let mut img: Vec<u8> = back.iter().copied().cycle().take(w * h * 3).collect();
        let mut far = vec![f32::MAX; w * h];
        let (c, b) = (self.cell, &self.block);
        let floor = -b.thick;
        let at = |i: usize, j: usize| [b.x + (i as f32 + 0.5) * c, b.y + (j as f32 + 0.5) * c];
        const STOCK: [u8; 3] = [150, 158, 168];
        for j in 0..self.ny {
            for i in 0..self.nx {
                let z = self.height(i, j);
                if z <= floor + 1e-4 {
                    continue; // cut through: the background shows
                }
                let op = self.by[j * self.nx + i];
                let base = if op == RAW {
                    STOCK
                } else {
                    colors(op as usize)
                };
                let [x, y] = at(i, j);
                let (e, half) = (c * 0.5, c * 0.5);
                // flat top of the cell, then a wall down to each lower neighbor
                let q = [
                    [x - e, y - half, z],
                    [x + e, y - half, z],
                    [x + e, y + half, z],
                    [x - e, y + half, z],
                ];
                quad(&mut img, &mut far, (w, h), q.map(proj), shade(base, 1.0));
                let side = |di: i32, dj: i32| {
                    let (a, b) = (i as i32 + di, j as i32 + dj);
                    if a < 0 || b < 0 || a >= self.nx as i32 || b >= self.ny as i32 {
                        floor
                    } else {
                        self.height(a as usize, b as usize)
                    }
                };
                for (k, (di, dj, l)) in [(0, -1, 0.72), (1, 0, 0.55), (0, 1, 0.6), (-1, 0, 0.8)]
                    .into_iter()
                    .enumerate()
                {
                    let n = side(di, dj);
                    if n < z - 1e-3 {
                        let (p, r) = (q[k], q[(k + 1) % 4]);
                        let wall = [p, r, [r[0], r[1], n], [p[0], p[1], n]];
                        quad(&mut img, &mut far, (w, h), wall.map(proj), shade(base, l));
                    }
                }
            }
        }
        if let Some(t) = tool {
            t.draw(&mut img, &far, (w, h), proj);
        }
        img
    }
}

fn shade(c: [u8; 3], l: f32) -> [u8; 3] {
    c.map(|v| (v as f32 * l) as u8)
}

/// Fills a flat four-sided face, the nearest one wins.
fn quad(img: &mut [u8], far: &mut [f32], (w, h): (usize, usize), p: [[f32; 3]; 4], col: [u8; 3]) {
    for t in [[p[0], p[1], p[2]], [p[0], p[2], p[3]]] {
        let area =
            (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1]);
        if area.abs() < 1e-6 {
            continue;
        }
        let lo = |k: usize| t.iter().map(|v| v[k]).fold(f32::MAX, f32::min);
        let hi = |k: usize| t.iter().map(|v| v[k]).fold(f32::MIN, f32::max);
        let xs = (lo(0) - 0.5).ceil().max(0.0) as usize
            ..(hi(0) + 0.5).floor().clamp(0.0, w as f32) as usize;
        let ys = (lo(1) - 0.5).ceil().max(0.0) as usize
            ..(hi(1) + 0.5).floor().clamp(0.0, h as f32) as usize;
        for y in ys {
            for x in xs.clone() {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let e = |a: [f32; 3], b: [f32; 3]| {
                    ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) / area
                };
                let (u, v, s) = (e(t[1], t[2]), e(t[2], t[0]), e(t[0], t[1]));
                if u < -1e-3 || v < -1e-3 || s < -1e-3 {
                    continue;
                }
                let z = u * t[0][2] + v * t[1][2] + s * t[2][2];
                let k = y * w + x;
                if z < far[k] {
                    far[k] = z;
                    img[k * 3..k * 3 + 3].copy_from_slice(&col);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: Block = Block {
        x: 0.0,
        y: 0.0,
        len: 50.0,
        wid: 30.0,
        thick: 10.0,
    };

    fn mv(a: [f32; 3], b: [f32; 3], rapid: bool) -> Move {
        Move {
            a,
            b,
            rapid,
            op: 0,
            shape: Shape::Flat { r: 3.0 },
            hold: Hold::NONE,
        }
    }

    fn sim(m: &[Move]) -> Sim {
        let mut s = Sim::new(BLOCK, 200).unwrap();
        s.run(m);
        s
    }

    #[test]
    fn matiere_enlevee() {
        let s = sim(&[
            mv([10.0, 15.0, 5.0], [10.0, 15.0, 1.0], true),
            mv([10.0, 15.0, 1.0], [10.0, 15.0, -2.0], false),
            mv([10.0, 15.0, -2.0], [40.0, 15.0, -2.0], false),
            mv([40.0, 15.0, -2.0], [40.0, 15.0, 5.0], true),
        ]);
        assert!(s.alerts.is_empty(), "{:?}", s.alerts);
        // slot 30 long, 6 wide, round ends
        let area = s.h.iter().filter(|h| **h < -1.9).count() as f32 * s.cell * s.cell;
        assert!((area - (180.0 + 28.27)).abs() < 4.0, "{area}");
        assert_eq!(
            s.h.iter().filter(|h| **h < 0.0).count(),
            s.h.iter().filter(|h| **h < -1.9).count()
        );
    }

    #[test]
    fn alertes_de_la_simulation() {
        // rapid across the block, then back through the groove it left
        let s = sim(&[mv([5.0, 15.0, -1.0], [45.0, 15.0, -1.0], true)]);
        assert!(
            matches!(s.alerts[..], [(0, Alert::Rapid(_))]),
            "{:?}",
            s.alerts
        );
        // rapid in the air, beside the block and in a groove already cut: nothing
        let ok = [
            mv([5.0, 15.0, -1.0], [45.0, 15.0, -1.0], false),
            mv([45.0, 15.0, -1.0], [5.0, 15.0, -1.0], true),
            mv([5.0, -4.0, -9.0], [45.0, -4.0, -9.0], true),
            mv([0.0, 0.0, 2.0], [45.0, 20.0, 2.0], true),
        ];
        assert!(sim(&ok).alerts.is_empty(), "{:?}", sim(&ok).alerts);
        let s = sim(&[mv([25.0, 15.0, 1.0], [25.0, 15.0, -11.5], false)]);
        assert_eq!(s.alerts, [(0, Alert::Under(1.5))]);
        let s = sim(&[mv([5.0, 15.0, -9.0], [45.0, 15.0, -9.0], false)]);
        assert!(s.alerts.is_empty(), "9 mm: under twice the tool Ø");
        let mut m = mv([5.0, 15.0, -9.0], [45.0, 15.0, -9.0], false);
        m.shape = Shape::Flat { r: 1.5 };
        assert_eq!(sim(&[m]).alerts, [(0, Alert::Deep(9.0))]);
        assert!(Sim::new(Block { len: 0.0, ..BLOCK }, 200).is_none());
    }

    #[test]
    fn finition_haute_sans_alerte() {
        let block = Block {
            thick: 20.0,
            ..BLOCK
        };
        let pass = |y: f32, z: f32| mv([0.0, y, z], [50.0, y, z], false);
        let alerts = |m: &[Move]| {
            let mut s = Sim::new(block, 300).unwrap();
            s.run(m);
            s.alerts
        };
        // Ø6: two roughing passes, then 0.4 mm on the whole 18 mm wall
        let ok = [pass(10.0, -9.0), pass(10.0, -18.0), pass(10.4, -18.0)];
        assert_eq!(alerts(&ok), []);
        // half the tool in 18 mm of material: too deep
        let bad = alerts(&[pass(10.0, -9.0), pass(10.0, -18.0), pass(13.0, -18.0)]);
        assert!(matches!(bad[..], [(0, Alert::Deep(_))]), "{bad:?}");
    }

    /// Ø6 tool, nut Ø20 x 10 mm: a slot across the block, 15 mm deep in passes of 5.
    #[test]
    fn collision_du_porte_outil() {
        let block = Block {
            thick: 20.0,
            ..BLOCK
        };
        let run = |x: [f32; 2], stick: f32, cut: f32| {
            let hold = Hold {
                cut,
                stick,
                nut: [10.0, 10.0],
            };
            let pass = |z: f32| Move {
                hold,
                ..mv([x[0], 15.0, z], [x[1], 15.0, z], false)
            };
            let mut s = Sim::new(block, 300).unwrap();
            s.run(&[pass(-5.0), pass(-10.0), pass(-15.0)]);
            s.alerts
        };
        let inside = [10.0, 40.0];
        assert_eq!(run(inside, 15.5, 15.5), [], "just above the block");
        let hit = run(inside, 12.0, f32::INFINITY);
        assert!(
            matches!(hit[..], [(0, Alert::Holder(v, _))] if (v - 3.0).abs() < 0.01),
            "3 mm too short: {hit:?}"
        );
        let rub = run(inside, 20.0, 11.0);
        assert!(
            matches!(rub[..], [(0, Alert::Shank(v))] if (v - 4.0).abs() < 0.01),
            "walls 4 mm above the flutes: {rub:?}"
        );
        assert_eq!(run([-30.0, -11.0], 12.0, 11.0), [], "beside the block");
        let edge = run([-30.0, -5.0], 12.0, 11.0);
        assert!(matches!(edge[..], [(0, Alert::Holder(..))]), "{edge:?}");
    }

    /// In a hole already opened wide enough, the holder goes down without a collision.
    #[test]
    fn porte_outil_dans_une_poche() {
        let hold = Hold {
            cut: 5.0,
            stick: 5.0,
            nut: [6.0, 8.0],
        };
        let wide = Move {
            shape: Shape::Flat { r: 9.0 },
            ..mv([25.0, 15.0, -9.0], [25.0, 15.0, -9.0], false)
        };
        let down = Move {
            hold,
            ..mv([25.0, 15.0, 5.0], [25.0, 15.0, -9.5], false)
        };
        assert_eq!(sim(&[wide, down]).alerts, []);
        assert!(!sim(&[down]).alerts.is_empty());
    }

    #[test]
    fn dessin_de_la_piece() {
        let s = sim(&[mv([25.0, 15.0, 0.0], [25.0, 15.0, -10.5], false)]);
        let img = s.draw((50, 30), [1, 2, 3], &|_| [200, 0, 0], None, &|p| {
            [p[0], 30.0 - p[1], -p[2]]
        });
        let px = |x: usize, y: usize| {
            [
                img[(y * 50 + x) * 3],
                img[(y * 50 + x) * 3 + 1],
                img[(y * 50 + x) * 3 + 2],
            ]
        };
        assert_eq!(px(25, 15), [1, 2, 3], "through hole");
        assert_eq!(px(5, 5), [150, 158, 168], "untouched block");
    }

    /// The tool lets the part show through, less so inside the material, and never hides
    /// what is beside it.
    #[test]
    fn outil_translucide() {
        let s = sim(&[]);
        let t = |z: f32| Turned {
            at: [25.0, 15.0, z],
            bands: vec![
                Band {
                    from: [0.0, 0.0],
                    to: [0.0, 5.0],
                    color: [255, 255, 255],
                    mark: Mark::Plain,
                },
                Band {
                    from: [0.0, 5.0],
                    to: [4.0, 5.0],
                    color: [255, 255, 255],
                    mark: Mark::Flutes(2),
                },
            ],
        };
        let red = |t: Option<&Turned>, x: usize| {
            let img = s.draw((50, 30), [0; 3], &|_| [0; 3], t, &|p| {
                [p[0], 30.0 - p[1], -p[2]]
            });
            img[(15 * 50 + x) * 3] as i32
        };
        let part = red(None, 25);
        let (above, inside) = (red(Some(&t(5.0)), 25), red(Some(&t(-8.0)), 25));
        assert!(above != part && inside != part);
        assert!((above - part).abs() > (inside - part).abs());
        assert_eq!(red(Some(&t(5.0)), 5), part, "beside the tool");
    }

    /// Material left by one operation in a 60 x 60 x 10 block around X0 Y0: (height of the
    /// part at a point, alerts).
    fn machined(t: &super::super::Template, c: &super::super::Common, shape: Shape) -> Sim {
        let g = super::super::generate(t, c).unwrap_or_else(|e| panic!("{}: {e}", t.name()));
        let clean: Vec<String> = g
            .lines
            .iter()
            .map(|l| crate::gcode::clean_line(l))
            .collect();
        let an = crate::gcode::analyze(&clean, 3000.0);
        let b = Block {
            x: -30.0,
            y: -30.0,
            len: 60.0,
            wid: 60.0,
            thick: 10.0,
        };
        let mut s = Sim::new(b, 300).unwrap();
        let mv = |s: &crate::gcode::Seg| Move {
            a: s.a,
            b: s.b,
            rapid: s.rapid,
            op: 0,
            shape,
            hold: Hold::NONE,
        };
        s.run(&an.segs.iter().map(mv).collect::<Vec<_>>());
        s
    }

    fn z(s: &Sim, x: f32, y: f32) -> f32 {
        let i = |v: f32| ((v + 30.0) / s.cell) as usize;
        s.height(i(x), i(y))
    }

    /// Every new shape, roughed and finished, climb and conventional: the size asked, the
    /// depth asked, nothing left standing, no rapid in the material.
    #[test]
    fn formes_dans_la_matiere() {
        use super::super::*;
        let flat = Shape::Flat { r: 3.0 };
        for (climb, on) in [(true, false), (false, false), (true, true), (false, true)] {
            let mut c = Common {
                z_top: None,
                depth: 4.0,
                step_z: 1.5,
                climb,
                helix_in: true,
                ..Default::default()
            };
            c.finish.on = on;
            let what = format!("climb {climb} finish {on}");
            // boss 30 x 20 in the middle: whole up to its wall, all cleared around
            let boss = Template::RectBoss {
                anchor: Anchor::Center,
                x: 0.0,
                y: 0.0,
                len: 30.0,
                wid: 20.0,
                corner_r: 2.0,
                around: 20.0,
                stepover: 60.0,
            };
            let s = machined(&boss, &c, flat);
            assert!(s.alerts.is_empty(), "{what}: {:?}", s.alerts);
            for (x, y) in [(14.7, 0.0), (0.0, 9.7), (-14.7, -7.0), (0.0, 0.0)] {
                assert_eq!(z(&s, x, y), 0.0, "{what}: boss {x} {y}");
            }
            for j in 0..s.ny {
                for i in 0..s.nx {
                    let (x, y) = (
                        -30.0 + (i as f32 + 0.5) * 0.2,
                        -30.0 + (j as f32 + 0.5) * 0.2,
                    );
                    if x.abs() > 15.3 || y.abs() > 10.3 {
                        assert!((s.height(i, j) + 4.0).abs() < 1e-3, "{what}: left {x} {y}");
                    }
                }
            }
            // round boss: the corners of the square block need the diagonal
            let round = Template::CircBoss {
                x: 0.0,
                y: 0.0,
                dia: 24.0,
                around: 31.0,
                stepover: 60.0,
            };
            let s = machined(&round, &c, flat);
            assert!(s.alerts.is_empty(), "{what}: {:?}", s.alerts);
            assert_eq!((z(&s, 11.7, 0.0), z(&s, 0.0, -11.7)), (0.0, 0.0));
            for (x, y) in [(12.4, 0.0), (29.8, 29.8), (-29.8, 0.0), (0.0, 20.0)] {
                assert!((z(&s, x, y) + 4.0).abs() < 1e-3, "{what}: round {x} {y}");
            }
            // pocket entered by a helix, then the same one deeper from its floor
            let pocket = |len, wid| Template::RectPocket {
                anchor: Anchor::Center,
                x: 0.0,
                y: 0.0,
                len,
                wid,
                corner_r: 3.0,
                stepover: 50.0,
            };
            for (len, wid) in [(40.0, 24.0), (24.0, 40.0), (30.0, 30.0)] {
                let s = machined(&pocket(len, wid), &c, flat);
                assert!(s.alerts.is_empty(), "{what} {len}: {:?}", s.alerts);
                let (a, b) = (len as f32 / 2.0, wid as f32 / 2.0);
                for (x, y) in [
                    (0.0, 0.0),
                    (a - 0.3, 0.0),
                    (0.3 - a, 0.0),
                    (0.0, b - 0.3),
                    (a / 2.0, 0.3 - b),
                ] {
                    assert!((z(&s, x, y) + 4.0).abs() < 1e-3, "{what}: pocket {x} {y}");
                }
                assert_eq!((z(&s, a + 0.3, 0.0), z(&s, 0.0, b + 0.3)), (0.0, 0.0));
            }
            let circ = Template::CircPocket {
                x: 0.0,
                y: 0.0,
                dia: 30.0,
                helix: true,
                stepover: 50.0,
            };
            let s = machined(&circ, &c, flat);
            assert!(s.alerts.is_empty(), "{what}: {:?}", s.alerts);
            assert!((z(&s, 14.7, 0.0) + 4.0).abs() < 1e-3 && z(&s, 15.3, 0.0) == 0.0);
            // contours: the finishing enters in the groove of the roughing
            for side in [Side::Outside, Side::Inside] {
                let t = Template::RectContour {
                    anchor: Anchor::Center,
                    x: 0.0,
                    y: 0.0,
                    len: 36.0,
                    wid: 28.0,
                    corner_r: 4.0,
                    side,
                };
                let s = machined(&t, &c, flat);
                assert!(s.alerts.is_empty(), "{what} {side:?}: {:?}", s.alerts);
                let q = if side == Side::Outside { 1.0 } else { -1.0 };
                assert_eq!(z(&s, 18.0 - 0.3 * q, 0.0), 0.0, "{what} {side:?}");
                assert!(
                    (z(&s, 18.0 + 0.3 * q, 0.0) + 4.0).abs() < 1e-3,
                    "{what} {side:?}"
                );
            }
            // wide slot at an angle
            let slot = Template::Slot {
                ax: -12.0,
                ay: -9.0,
                bx: 12.0,
                by: 9.0,
                wid: 14.0,
            };
            let s = machined(&slot, &c, flat);
            assert!(s.alerts.is_empty(), "{what}: {:?}", s.alerts);
            // across the middle (normal -0.6, 0.8) and past the ends (0.8, 0.6)
            for d in [0.0f32, 3.0, 6.0, 6.7, -6.7] {
                assert!(
                    (z(&s, -0.6 * d, 0.8 * d) + 4.0).abs() < 1e-3,
                    "{what}: slot {d}"
                );
            }
            assert_eq!((z(&s, -4.4, 5.8), z(&s, 4.4, -5.8)), (0.0, 0.0), "{what}");
            assert!((z(&s, 12.0 + 5.3, 9.0 + 4.0) + 4.0).abs() < 1e-3 && z(&s, 18.0, 13.6) == 0.0);
        }
    }

    /// Start depth: the rapid goes down to the floor of the pocket; on a whole block the
    /// simulation sees it.
    #[test]
    fn depart_plus_bas() {
        use super::super::*;
        let hole = Template::HoleList {
            pts: vec![(0.0, 0.0), (5.0, 5.0)],
            mode: Drill::Peck,
            hole_dia: 6.0,
            finish: HoleFinish::default(),
        };
        let c = Common {
            z_top: None,
            depth: 8.0,
            from: 4.0,
            step_z: 1.0,
            ..Default::default()
        };
        let s = machined(&hole, &c, Shape::Flat { r: 2.0 });
        assert!(
            matches!(s.alerts[..], [(0, Alert::Rapid(_))]),
            "{:?}",
            s.alerts
        );
        assert!((z(&s, 5.0, 5.0) + 8.0).abs() < 1e-3);
        let zs = generate(&hole, &c).unwrap().text();
        assert!(
            zs.contains("Z-3\n"),
            "rapid down to 1 mm above the floor: {zs}"
        );
        assert!(generate(&hole, &Common { from: 8.0, ..c }).is_err());
    }

    /// Chamfers: the width asked at the top, 45°, on an edge, a pocket and holes, by
    /// plunging and by turning.
    #[test]
    fn chanfreins() {
        use super::super::*;
        let mut c = Common {
            z_top: None,
            tool_dia: 10.0,
            ..Default::default()
        };
        c.bevel = Bevel {
            width: 1.0,
            angle: 90.0,
            tip: 1.0,
        };
        let v = Shape::Cone {
            tip: 0.5,
            slope: 1.0,
            r: 5.0,
        };
        let chamfer = |circle, side| Template::Chamfer {
            circle,
            anchor: Anchor::Center,
            x: 0.0,
            y: 0.0,
            len: 40.0,
            wid: 30.0,
            corner_r: 5.0,
            dia: 40.0,
            side,
        };
        // height 0.5 mm inside the edge: half the chamfer
        for (circle, side) in [
            (false, Side::Outside),
            (false, Side::Inside),
            (true, Side::Outside),
            (true, Side::Inside),
        ] {
            let s = machined(&chamfer(circle, side), &c, v);
            let q = if side == Side::Outside { -1.0 } else { 1.0 };
            let at = z(&s, 20.0 + 0.5 * q, 0.0);
            assert!((at + 0.5).abs() < 0.15, "{circle} {side:?}: {at}");
            assert_eq!(z(&s, 20.0 + 1.3 * q, 0.0), 0.0);
        }
        // hole Ø 6: plunged by a Ø 10 cutter; hole Ø 20: turned
        for dia in [6.0, 20.0] {
            let t = Template::HoleList {
                pts: vec![(0.0, 0.0)],
                mode: Drill::Chamfer,
                hole_dia: dia,
                finish: HoleFinish::default(),
            };
            let s = machined(&t, &c, v);
            let at = z(&s, dia as f32 / 2.0 + 0.5, 0.0);
            assert!((at + 0.5).abs() < 0.15, "Ø {dia}: {at}");
            assert_eq!(z(&s, dia as f32 / 2.0 + 1.3, 0.0), 0.0);
        }
        c.bevel.width = 6.0;
        assert!(
            generate(&chamfer(false, Side::Outside), &c).is_err(),
            "too wide"
        );
    }

    /// Thread M20 x 2.5: right-hand (counterclockwise goes up), the tool on the major Ø, never
    /// out of the hole wall, the feed slowed at the tool center.
    #[test]
    fn filetage_a_la_fraise() {
        use super::super::*;
        let t = Template::HoleList {
            pts: vec![(0.0, 0.0)],
            mode: Drill::Thread,
            hole_dia: 20.0,
            finish: HoleFinish::default(),
        };
        let mut c = Common {
            z_top: None,
            tool_dia: 10.0,
            depth: 15.0,
            feed: 400.0,
            ..Default::default()
        };
        c.thread = Thread {
            pitch: 2.5,
            passes: 3,
            left: false,
        };
        for (climb, left) in [(true, false), (true, true), (false, false), (false, true)] {
            c.climb = climb;
            c.thread.left = left;
            let g = generate(&t, &c).unwrap();
            let clean: Vec<String> = g
                .lines
                .iter()
                .map(|l| crate::gcode::clean_line(l))
                .collect();
            let an = crate::gcode::analyze(&clean, 3000.0);
            let (mut big, mut turn) = (0.0f32, 0.0f32);
            for s in an.segs.iter().filter(|s| !s.rapid) {
                big = big.max(s.b[0].hypot(s.b[1]));
                let dz = s.b[2] - s.a[2];
                let cross = s.a[0] * s.b[1] - s.a[1] * s.b[0];
                if dz.abs() > 1e-4 && cross.abs() > 1e-3 {
                    turn += (dz * cross).signum();
                }
            }
            assert!(
                (big - 5.0).abs() < 0.01,
                "tool center at 20/2 - 10/2: {big}"
            );
            assert_eq!(turn > 0.0, !left, "climb {climb} left {left}");
            assert!((an.min[2] + 15.0).abs() < 1e-3);
            // last pass: 400 x 5 / 10
            assert!(g.text().contains("F200"), "{}", g.text());
        }
        c.tool_dia = 17.5;
        assert!(generate(&t, &c).is_err(), "bigger than the drilled hole");
    }
}
