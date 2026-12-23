//! Motion planner of the Mach3 USB boards: the board only takes a number of steps per
//! 5 ms, the acceleration is worked out here. Same rules as GRBL (constant acceleration,
//! junction deviation), but the speed is followed exactly in time instead of by a timer.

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
}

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
    jog: bool,
}

#[derive(Default)]
pub struct Planner {
    q: VecDeque<Block>,
    /// Entry speed of each block of `q` that still lets the machine stop at the end.
    entry: Vec<f64>,
    dirty: bool,
    /// Distance done in the first block, and speed (mm/s).
    s: f64,
    pub v: f64,
    pos: P,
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
            ov: [1.0; 2],
            ..Self::default()
        }
    }

    /// Forgets every move: the machine is at rest at `pos`.
    pub fn stop_at(&mut self, pos: P) {
        self.q.clear();
        self.dirty = true;
        (self.s, self.v, self.hold, self.pos) = (0.0, 0.0, false, pos);
    }

    pub fn len(&self) -> usize {
        self.q.len()
    }

    pub fn is_empty(&self) -> bool {
        self.q.is_empty()
    }

    pub fn jog(&self) -> bool {
        self.q.front().is_some_and(|b| b.jog)
    }

    /// Something left to run now (not stopped by a hold).
    pub fn moving(&self) -> bool {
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
        self.q.push_back(Block {
            from,
            unit,
            len,
            feed: feed.unwrap_or(f64::INFINITY),
            vmax: by_axis(&l.vmax, &unit),
            acc: by_axis(&l.acc, &unit),
            corner,
            jog,
        });
        self.dirty = true;
    }

    /// Speed the first block, or block `i`, is run at with the overrides.
    fn nominal(&self, i: usize) -> f64 {
        let b = &self.q[i];
        if b.jog {
            b.feed.min(b.vmax)
        } else if b.feed.is_infinite() {
            b.vmax * self.ov[1]
        } else {
            (b.feed * self.ov[0]).min(b.vmax)
        }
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

    /// Position after `dt` more seconds.
    pub fn advance(&mut self, mut dt: f64) -> P {
        while dt > 1e-12 && self.moving() {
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
                self.v = (v + acc * t).max(0.0);
                if self.hold && self.v < 1e-9 {
                    self.v = 0.0;
                }
                dt -= t;
            }
        }
        self.at()
    }

    fn next(&mut self) {
        if let Some(b) = self.q.pop_front() {
            self.pos = std::array::from_fn(|k| b.from[k] + b.unit[k] * b.len);
        }
        self.s = 0.0;
        if self.q.is_empty() {
            self.v = 0.0;
        }
        self.dirty = true;
    }

    pub fn at(&self) -> P {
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
                slow = slow.min(p.v);
            }
        });
        assert!(slow < 3.0, "corner at {slow} mm/s");
    }

    /// Hold in the middle of a contour, override changes: never off the limits, and the
    /// end is where it must be.
    #[test]
    fn hold_et_correcteurs() {
        let l = lim();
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
