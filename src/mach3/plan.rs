//! Motion planner of the Mach3 USB boards: the board only takes a number of steps per
//! 5 ms, the acceleration is worked out here. Same rules as GRBL (constant acceleration,
//! junction deviation), but the speed is followed exactly in time instead of by a timer.
//!
//! S-curve (`Limits::smooth`): the distance done along the path is averaged over that time.
//! The path stays the same, the acceleration comes and goes gradually and never gets above
//! the one of the trapezoid. Around a corner the trapezoid keeps the corner speed for the
//! whole window, else the average would go through the corner too fast.

use super::AXES;
use std::collections::VecDeque;

pub type P = [f64; AXES];

/// Blocks looked ahead.
pub const QUEUE: usize = 128;

/// Limits of the machine, in mm and seconds (degrees for A).
#[derive(Clone, Debug)]
pub struct Limits {
    pub vmax: P,
    pub acc: P,
    /// Junction deviation (mm).
    pub dev: f64,
    /// Time the acceleration takes to come (s), 0: at once.
    pub smooth: f64,
}

/// Margin around a corner (s): the window is made of whole slices.
const MARGIN: f64 = 0.005;

#[derive(Clone)]
struct Block {
    from: P,
    unit: P,
    len: f64,
    /// Feed asked for (mm/s); infinite for a rapid.
    feed: f64,
    /// Fastest the axes allow in this direction.
    vmax: f64,
    acc: f64,
    /// Fastest entry the corner before it allows.
    corner: f64,
    /// Speed kept near a corner (S-curve), infinite elsewhere.
    cap: f64,
    jog: bool,
}

impl Block {
    /// Cuts the block at `z`; returns the second part.
    fn cut(&mut self, z: f64) -> Block {
        let mut b = self.clone();
        b.from = std::array::from_fn(|k| self.from[k] + self.unit[k] * z);
        b.len = self.len - z;
        b.corner = f64::INFINITY;
        self.len = z;
        b
    }
}

#[derive(Default)]
pub struct Planner {
    q: VecDeque<Block>,
    /// Entry speed of each block of `q` that still lets the machine stop at the end.
    entry: Vec<f64>,
    dirty: bool,
    /// Distance done in the first block, and speed (mm/s).
    s: f64,
    v: f64,
    pos: P,
    smooth: f64,
    /// Distance done since the start, and its last values: one per call of `advance`.
    total: f64,
    win: VecDeque<f64>,
    /// Blocks the trapezoid has left and the average not yet.
    done: VecDeque<Block>,
    /// Corner speeds still to keep, and for what distance after the last block.
    ahead: Vec<(f64, f64)>,
    out: P,
    out_v: f64,
    /// Slowing down to a stop, then waiting.
    pub hold: bool,
    ov: [f64; 2],
}

fn by_axis(max: &P, unit: &P) -> f64 {
    (0..AXES)
        .filter(|&k| unit[k].abs() > 1e-12)
        .map(|k| max[k] / unit[k].abs())
        .fold(f64::INFINITY, f64::min)
}

impl Planner {
    pub fn new(pos: P) -> Self {
        Self {
            pos,
            out: pos,
            ov: [1.0; 2],
            ..Self::default()
        }
    }

    /// Forgets every move: the machine is at rest at `pos`.
    pub fn stop_at(&mut self, pos: P) {
        self.q.clear();
        self.done.clear();
        self.win.clear();
        (self.out, self.out_v) = (pos, 0.0);
        self.dirty = true;
        (self.s, self.v, self.hold, self.pos) = (0.0, 0.0, false, pos);
    }

    pub fn len(&self) -> usize {
        self.q.len()
    }

    pub fn is_empty(&self) -> bool {
        self.q.is_empty() && self.settled()
    }

    pub fn jog(&self) -> bool {
        let b = self.q.front().or(self.done.back());
        b.is_some_and(|b| b.jog)
    }

    /// The average has caught up with the trapezoid.
    fn settled(&self) -> bool {
        self.win.iter().all(|d| *d == self.total)
    }

    /// Speed along the path (mm/s).
    pub fn speed(&self) -> f64 {
        if self.moving() {
            self.out_v
        } else {
            0.0
        }
    }

    /// Something left to run now (not stopped by a hold).
    pub fn moving(&self) -> bool {
        self.ahead_moving() || !self.settled()
    }

    fn ahead_moving(&self) -> bool {
        !self.q.is_empty() && !(self.hold && self.v <= 0.0)
    }

    /// Feed and rapid overrides, 1 = 100 %.
    pub fn set_override(&mut self, feed: f64, rapid: f64) {
        self.ov = [feed, rapid];
        self.dirty = true;
    }

    /// Straight move from the end of the last one. `feed` in mm/s, None: rapid.
    pub fn line(&mut self, from: P, to: P, feed: Option<f64>, jog: bool, l: &Limits) {
        let d: P = std::array::from_fn(|k| to[k] - from[k]);
        let len = d.iter().map(|v| v * v).sum::<f64>().sqrt();
        if len < 1e-9 {
            return;
        }
        let unit = d.map(|v| v / len);
        let corner = match self.q.back() {
            None => 0.0,
            Some(p) => {
                let cos = -(0..AXES).map(|k| p.unit[k] * unit[k]).sum::<f64>();
                if cos > 0.999_999 {
                    0.0
                } else if cos < -0.999_999 {
                    f64::INFINITY
                } else {
                    let j: P = std::array::from_fn(|k| unit[k] - p.unit[k]);
                    let n = j.iter().map(|v| v * v).sum::<f64>().sqrt();
                    let acc = by_axis(&l.acc, &j.map(|v| v / n));
                    let half = (0.5 * (1.0 - cos)).sqrt();
                    (acc * l.dev * half / (1.0 - half)).sqrt()
                }
            }
        };
        let mut b = Block {
            from,
            unit,
            len,
            feed: feed.unwrap_or(f64::INFINITY),
            vmax: by_axis(&l.vmax, &unit),
            acc: by_axis(&l.acc, &unit),
            corner,
            cap: f64::INFINITY,
            jog,
        };
        self.dirty = true;
        self.smooth = l.smooth;
        if self.smooth <= 0.0 {
            self.q.push_back(b);
            return;
        }
        self.keep_corner(&b);
        // the block in parts, each with the slowest corner speed to keep there
        for a in &mut self.ahead {
            a.1 = if len - a.1 < 1e-6 { a.1.max(len) } else { a.1 };
        }
        let mut z = 0.0;
        loop {
            let on = || self.ahead.iter().filter(|a| a.1 > z + 1e-6);
            b.cap = on().map(|a| a.0).fold(f64::INFINITY, f64::min);
            let end = on().map(|a| a.1).fold(f64::INFINITY, f64::min);
            if end >= len {
                break;
            }
            let rest = b.cut(end - z);
            self.q.push_back(std::mem::replace(&mut b, rest));
            z = end;
        }
        self.q.push_back(b);
        self.ahead.retain_mut(|a| {
            a.1 -= len;
            a.1 > 1e-6
        });
    }

    /// Corner between the last block and `b`: its speed is kept half a window before
    /// and after.
    fn keep_corner(&mut self, b: &Block) {
        let Some(p) = self.q.back() else {
            self.ahead.clear();
            return;
        };
        let v = b.corner.min(b.vmax).min(p.vmax);
        // an override gives up to twice the feed
        let top = |b: &Block| b.vmax.min(2.0 * b.feed);
        if v >= top(b).max(top(p)) {
            return;
        }
        let zone = v * (self.smooth / 2.0 + MARGIN);
        self.ahead.push((v, zone));
        let (mut left, mut i) = (zone, self.q.len());
        while left > 1e-6 && i > 0 {
            i -= 1;
            let s = if i == 0 { self.s } else { 0.0 };
            let b = &mut self.q[i];
            if b.len - s > left + 1e-6 {
                let mut end = b.cut(b.len - left);
                end.cap = end.cap.min(v);
                self.q.insert(i + 1, end);
                return;
            }
            b.cap = b.cap.min(v);
            left -= b.len;
        }
    }

    /// Speed the first block, or block `i`, is run at with the overrides.
    fn nominal(&self, i: usize) -> f64 {
        let b = &self.q[i];
        let v = if b.jog {
            b.feed.min(b.vmax)
        } else if b.feed.is_infinite() {
            b.vmax * self.ov[1]
        } else {
            (b.feed * self.ov[0]).min(b.vmax)
        };
        v.min(b.cap)
    }

    fn replan(&mut self) {
        self.dirty = false;
        self.entry = vec![0.0; self.q.len()];
        let mut exit = 0.0f64;
        for i in (1..self.q.len()).rev() {
            let b = &self.q[i];
            exit = (exit * exit + 2.0 * b.acc * b.len)
                .sqrt()
                .min(b.corner)
                .min(self.nominal(i));
            self.entry[i] = exit;
        }
    }

    /// Position after `dt` more seconds; `dt` is the same for a whole move.
    pub fn advance(&mut self, dt: f64) -> P {
        if self.v <= 0.0 && self.settled() {
            let n = (self.smooth / dt).round() as usize;
            self.win = vec![self.total; n].into();
            self.done.clear();
        }
        self.trapezoid(dt);
        let old = self.out;
        self.out = self.ahead_at();
        if self.win.pop_front().is_some() {
            self.win.push_back(self.total);
            if !self.settled() {
                let n = self.win.len() as f64;
                self.out = self.behind(self.win.iter().map(|d| self.total - d).sum::<f64>() / n);
            }
        }
        let d = (0..AXES).map(|k| (self.out[k] - old[k]).powi(2));
        self.out_v = d.sum::<f64>().sqrt() / dt;
        self.out
    }

    /// Point of the path `lag` mm before the trapezoid.
    fn behind(&mut self, mut lag: f64) -> P {
        // left by the whole window: not needed any more
        let far = self.total - self.win[0] - self.s;
        let (mut kept, mut n) = (0.0, 0);
        for b in self.done.iter().rev() {
            if kept > far {
                break;
            }
            kept += b.len;
            n += 1;
        }
        self.done.drain(..self.done.len() - n);
        if lag <= self.s {
            if let Some(b) = self.q.front() {
                return std::array::from_fn(|k| b.from[k] + b.unit[k] * (self.s - lag));
            }
        }
        lag -= self.s;
        for b in self.done.iter().rev() {
            if lag <= b.len {
                return std::array::from_fn(|k| b.from[k] + b.unit[k] * (b.len - lag));
            }
            lag -= b.len;
        }
        self.done.front().map_or(self.pos, |b| b.from)
    }

    fn trapezoid(&mut self, mut dt: f64) {
        while dt > 1e-12 && self.ahead_moving() {
            // a new start waits for the end of the last stop
            if self.v < 1e-6 && !self.settled() {
                self.v = 0.0;
                return;
            }
            if self.dirty {
                self.replan();
            }
            let vn = self.nominal(0);
            let (rem, a) = (self.q[0].len - self.s, self.q[0].acc);
            if rem <= 1e-9 {
                self.next();
                continue;
            }
            let v = self.v;
            let ve = self.entry.get(1).copied().unwrap_or(0.0);
            let ve = ve.min((v * v + 2.0 * a * rem).sqrt());
            // distance needed to be down to the exit speed
            let brake = (v * v - ve * ve) / (2.0 * a);
            // acceleration, and how long it is kept
            let (acc, t) = if self.hold {
                (-a, v / a)
            } else if v > ve && brake >= rem - 1e-9 {
                let d = ((v * v - ve * ve) / (2.0 * rem)).min(a);
                (-d, (v - ve) / d)
            } else if v > vn + 1e-9 {
                (-a, (v - vn) / a)
            } else if v < vn - 1e-9 {
                let peak = (a * rem + (v * v + ve * ve) / 2.0).sqrt().min(vn);
                (a, ((peak - v) / a).max(1e-9))
            } else {
                (0.0, (rem - brake.max(0.0)) / v)
            };
            let t = t.min(dt);
            let d = v * t + 0.5 * acc * t * t;
            if d >= rem - 1e-12 {
                // the block ends within this time
                let end = (v * v + 2.0 * acc * rem).max(0.0).sqrt();
                dt -= if acc.abs() < 1e-12 {
                    rem / v
                } else {
                    (end - v) / acc
                };
                self.v = end;
                self.next();
            } else {
                self.s += d;
                self.total += d;
                self.v = (v + acc * t).max(0.0);
                if self.hold && self.v < 1e-9 {
                    self.v = 0.0;
                }
                dt -= t;
            }
        }
    }

    fn next(&mut self) {
        if let Some(b) = self.q.pop_front() {
            self.pos = std::array::from_fn(|k| b.from[k] + b.unit[k] * b.len);
            self.total += b.len - self.s;
            if !self.win.is_empty() {
                self.done.push_back(b);
            }
        }
        self.s = 0.0;
        if self.q.is_empty() {
            self.v = 0.0;
        }
        self.dirty = true;
    }

    pub fn at(&self) -> P {
        self.out
    }

    fn ahead_at(&self) -> P {
        match self.q.front() {
            Some(b) => std::array::from_fn(|k| b.from[k] + b.unit[k] * self.s),
            None => self.pos,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lim() -> Limits {
        Limits {
            vmax: [50.0, 40.0, 10.0, 100.0],
            acc: [200.0, 150.0, 50.0, 300.0],
            dev: 0.01,
            smooth: 0.0,
        }
    }

    /// Runs everything; every 1 ms, speed and acceleration of each axis stay in the limits.
    fn run(p: &mut Planner, l: &Limits, mut each: impl FnMut(&mut Planner, usize)) -> (P, f64) {
        let dt = 0.001;
        let (mut at, mut v, mut n) = (p.at(), [0.0; AXES], 0);
        while p.moving() {
            each(p, n);
            let b = p.advance(dt);
            for k in 0..AXES {
                let w = (b[k] - at[k]) / dt;
                assert!(w.abs() <= l.vmax[k] * 1.001, "axis {k} speed {w} at {n}");
                // a corner may change the speed at once by what the deviation allows
                let jump = 2.0 * (2.0 * l.acc[k] * l.dev).sqrt().max(1.5);
                assert!(
                    (w - v[k]).abs() <= l.acc[k] * dt * 1.01 + jump,
                    "axis {k} jump {} at {n}",
                    w - v[k]
                );
                v[k] = w;
            }
            at = b;
            n += 1;
            assert!(n < 1_000_000, "never ends");
        }
        (at, n as f64 * dt)
    }

    #[test]
    fn trapeze_exact() {
        let l = lim();
        let mut p = Planner::new([0.0; 4]);
        p.line([0.0; 4], [100.0, 0.0, 0.0, 0.0], Some(20.0), false, &l);
        let (at, t) = run(&mut p, &l, |_, _| {});
        assert!((at[0] - 100.0).abs() < 1e-9);
        // d / v + v / a
        assert!((t - 5.1).abs() < 0.002, "{t}");
        // too short to reach the feed: 2 × sqrt(d / a)
        p.line(at, [99.0, 0.0, 0.0, 0.0], None, false, &l);
        let (_, t) = run(&mut p, &l, |_, _| {});
        assert!((t - 2.0 * (1.0f64 / 200.0).sqrt()).abs() < 0.002, "{t}");
    }

    /// Small segments in line go at full speed; a square corner almost stops.
    #[test]
    fn petits_segments_et_coins() {
        let l = lim();
        let mut p = Planner::new([0.0; 4]);
        for i in 0..100 {
            let x = i as f64 * 0.2;
            p.line(
                [x, 0., 0., 0.],
                [x + 0.2, 0., 0., 0.],
                Some(20.0),
                false,
                &l,
            );
        }
        let (at, t) = run(&mut p, &l, |_, _| {});
        assert!(
            (at[0] - 20.0).abs() < 1e-9 && (t - 1.1).abs() < 0.003,
            "{t}"
        );
        p.line(at, [40., 0., 0., 0.], Some(20.0), false, &l);
        p.line([40., 0., 0., 0.], [40., 20., 0., 0.], Some(20.0), false, &l);
        let mut slow = f64::MAX;
        run(&mut p, &l, |p, _| {
            if (p.at()[0] - 40.0).abs() < 0.02 && p.at()[1] < 0.02 {
                slow = slow.min(p.speed());
            }
        });
        assert!(slow < 3.0, "corner at {slow} mm/s");
    }

    /// S-curve: same end, one window longer, and the acceleration never changes at once.
    #[test]
    fn s_curve_accel_progressive() {
        let mut l = lim();
        l.smooth = 0.1;
        let mut p = Planner::new([0.0; 4]);
        p.line([0.0; 4], [100.0, 0.0, 0.0, 0.0], Some(20.0), false, &l);
        let (dt, mut x, mut v, mut a, mut t, mut top) = (0.005, 0.0, 0.0, 0.0f64, 0.0, 0.0f64);
        while p.moving() {
            let n = p.advance(dt)[0];
            let w = (n - x) / dt;
            let b = (w - v) / dt;
            assert!(b.abs() <= 200.1, "acceleration {b}");
            // 200 mm/s² come in 0.1 s: 10 per slice
            assert!((b - a).abs() <= 10.1, "acceleration {a} then {b} at {t}");
            (x, v, a, t, top) = (n, w, b, t + dt, top.max(b));
        }
        assert!((x - 100.0).abs() < 1e-9 && top > 190.0, "{x} {top}");
        assert!((t - 5.2).abs() < 0.011, "{t}");
    }

    /// S-curve through corners and small segments: on the path, corners not faster than
    /// the trapezoid takes them.
    #[test]
    fn s_curve_trajet_et_coins() {
        let mut pts = vec![[0.0; 4], [30., 0., 0., 0.], [30., 20., 0., 0.]];
        pts.extend([[30., 20., -5., 0.], [0., 20., -5., 0.], [10., 20., -5., 0.]]);
        for i in 1..200 {
            let a = i as f64 * 0.03;
            pts.push([10. + 10. * a.sin(), 10. + 10. * a.cos(), -5., 0.]);
        }
        let go = |smooth: f64| {
            let mut l = lim();
            l.smooth = smooth;
            let mut p = Planner::new(pts[0]);
            for w in pts.windows(2) {
                p.line(w[0], w[1], Some(40.0), false, &l);
            }
            let (mut at, mut v, mut jump, mut far) = (p.at(), [0.0; AXES], 0.0f64, 0.0f64);
            let mut t = 0.0;
            while p.moving() {
                let b = p.advance(0.005);
                t += 0.005;
                assert!(t < 100.0, "never ends");
                let w: P = std::array::from_fn(|k| (b[k] - at[k]) / 0.005);
                for k in 0..AXES {
                    assert!(w[k].abs() <= l.vmax[k] * 1.001, "axis {k}: {}", w[k]);
                    // what the acceleration does not explain
                    jump = jump.max((w[k] - v[k]).abs() - l.acc[k] * 0.005);
                }
                let off = |s: &[P]| {
                    let d: P = std::array::from_fn(|k| s[1][k] - s[0][k]);
                    let e: P = std::array::from_fn(|k| b[k] - s[0][k]);
                    let dot = |a: &P, b: &P| (0..AXES).map(|k| a[k] * b[k]).sum::<f64>();
                    let u = (dot(&d, &e) / dot(&d, &d)).clamp(0.0, 1.0);
                    let f: P = std::array::from_fn(|k| e[k] - d[k] * u);
                    dot(&f, &f).sqrt()
                };
                far = far.max(pts.windows(2).map(off).fold(f64::INFINITY, f64::min));
                (at, v) = (b, w);
            }
            for k in 0..AXES {
                assert!((at[k] - pts[pts.len() - 1][k]).abs() < 1e-9);
            }
            (jump, far, t)
        };
        let (j0, _, t0) = go(0.0);
        for ms in [20.0, 50.0, 200.0] {
            let (j, far, t) = go(ms / 1000.0);
            assert!(far < 1e-6, "{ms} ms: {far} mm off the path");
            assert!(j <= j0 + 0.1, "{ms} ms: corner jump {j}, trapezoid {j0}");
            assert!(
                t > t0 && t < t0 * 1.0 + 40.0 * ms / 1000.0,
                "{ms} ms: {t} {t0}"
            );
        }
    }

    #[test]
    fn hold_et_correcteurs() {
        hold_ov(0.0);
        hold_ov(0.06);
    }

    /// Hold in the middle of a contour, override changes: never off the limits, and the
    /// end is where it must be.
    fn hold_ov(smooth: f64) {
        let mut l = lim();
        l.smooth = smooth;
        let mut p = Planner::new([0.0; 4]);
        let pt = |i: usize| {
            let a = i as f64 * 0.1;
            [10.0 * a.cos() - 10.0, 10.0 * a.sin(), -0.02 * i as f64, a]
        };
        for i in 0..100 {
            let f = if i % 40 < 20 { Some(15.0) } else { None };
            p.line(pt(i), pt(i + 1), f, false, &l);
        }
        let mut stopped = 0;
        for k in 0..60 {
            p.set_override([0.1, 1.0, 2.0][k % 3], [0.25, 1.0][k % 2]);
            for _ in 0..40 {
                p.advance(0.005);
            }
            if k % 7 == 3 {
                p.hold = true;
                let from = p.at();
                while p.moving() {
                    p.advance(0.005);
                }
                stopped += 1;
                let d: f64 = (0..3).map(|k| (p.at()[k] - from[k]).powi(2)).sum();
                assert!(d.sqrt() < 10.0);
                assert_eq!(p.speed(), 0.0);
                p.hold = false;
            }
        }
        assert!(stopped > 5);
        let (at, _) = run(&mut p, &l, |_, _| {});
        for k in 0..4 {
            assert!((at[k] - pt(100)[k]).abs() < 1e-9);
        }
    }
}
