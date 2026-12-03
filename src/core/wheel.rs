//! Handwheel without lag: the machine only moves while the wheel turns.
//!
//! - Jogs are never stacked: at most `MAX_IN_FLIGHT` `$J` lines wait for their
//!   `ok`, and a new segment is only sent when the previous one is nearly done
//!   (time model: length / feed). The clicks received meanwhile add up into ONE
//!   next `$J`.
//! - Speed follows the rotation: the segment holds what was turned since the
//!   last one, at the feed that covers it in the same time (capped).
//! - Immediate stop: no click for `idle_ms` → jog cancel (0x85), and the same on
//!   a direction change, a page / axis change or a loss of focus.
//! - Precise mode (small steps): N clicks = N exact steps, nothing is sent while
//!   a step is still moving, no cancel on the timeout (nothing is lost).
//!
//! Pure state machine: the time is given by the caller (tests without waiting).

use std::time::Duration;
use web_time::Instant;

/// `$J` lines sent and not acknowledged yet, at most.
pub const MAX_IN_FLIGHT: usize = 2;
/// Default delay without a click before the jog cancel.
pub const IDLE_MS: u64 = 100;
/// A new segment is sent when what is queued ends in less than this.
const LOOKAHEAD: Duration = Duration::from_millis(40);
/// Shortest / longest time used to compute the speed of a segment.
const MIN_SPAN: f64 = 0.05;
const MAX_SPAN: f64 = 0.25;
/// Lowest feed of a segment (mm/min).
const MIN_FEED: f64 = 10.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// Line to send (`$J=...`).
    Jog(String),
    /// Jog cancel byte (0x85) to send right away.
    Cancel,
}

#[derive(Debug)]
pub struct Wheel {
    axis: char,
    /// Turned and not sent yet (mm, signed).
    acc: f64,
    /// Time of the first click not sent yet (speed of the segment).
    acc_since: Option<Instant>,
    last_click: Option<Instant>,
    /// Direction of what is moving (0 = nothing).
    dir: f64,
    /// End of the queued motion (estimate).
    busy_until: Option<Instant>,
    in_flight: usize,
    /// A cancel was sent while `$J` lines were still in the controller buffer:
    /// those lines can still start a move, so a second cancel follows their `ok`.
    recancel: bool,
    precise: bool,
    max_feed: f64,
    idle: Duration,
    /// State of the controller allows the wheel (Idle or Jog).
    allowed: bool,
}

impl Default for Wheel {
    fn default() -> Self {
        Self::new()
    }
}

impl Wheel {
    pub fn new() -> Self {
        Self {
            axis: 'X',
            acc: 0.0,
            acc_since: None,
            last_click: None,
            dir: 0.0,
            busy_until: None,
            in_flight: 0,
            recancel: false,
            precise: false,
            max_feed: 1000.0,
            idle: Duration::from_millis(IDLE_MS),
            allowed: true,
        }
    }

    pub fn set_idle_ms(&mut self, ms: u64) {
        self.idle = Duration::from_millis(ms.max(20));
    }

    /// Nothing turned, nothing moving.
    pub fn is_quiet(&self) -> bool {
        self.acc == 0.0 && self.dir == 0.0 && self.in_flight == 0
    }

    #[cfg(test)]
    pub fn in_flight(&self) -> usize {
        self.in_flight
    }

    fn moving(&self, now: Instant) -> bool {
        self.in_flight > 0 || self.busy_until.is_some_and(|t| t > now)
    }

    /// Everything stops: cancel if something may move.
    fn cancel(&mut self, now: Instant, out: &mut Vec<Out>) {
        let was = self.moving(now) || self.dir != 0.0;
        self.acc = 0.0;
        self.acc_since = None;
        self.dir = 0.0;
        self.busy_until = None;
        if was {
            out.push(Out::Cancel);
            if self.in_flight > 0 {
                self.recancel = true;
            }
        }
    }

    /// Wheel turned by `dist` mm on `axis`, `max_feed` mm/min at most.
    pub fn click(
        &mut self,
        now: Instant,
        axis: char,
        dist: f64,
        max_feed: f64,
        precise: bool,
    ) -> Vec<Out> {
        let mut out = Vec::new();
        if !self.allowed || dist == 0.0 {
            return out;
        }
        if axis != self.axis || precise != self.precise {
            self.cancel(now, &mut out);
            self.axis = axis;
            self.precise = precise;
        }
        self.max_feed = max_feed.max(MIN_FEED);
        // direction change while moving: cancel, then the new direction
        let sign = dist.signum();
        if !self.precise && self.dir != 0.0 && sign != self.dir && self.moving(now) {
            self.cancel(now, &mut out);
        }
        if self.acc_since.is_none() {
            self.acc_since = Some(now);
        }
        self.acc += dist;
        self.last_click = Some(now);
        out.extend(self.tick(now));
        out
    }

    /// Called often (each turn of the send loop).
    pub fn tick(&mut self, now: Instant) -> Vec<Out> {
        let mut out = Vec::new();
        if !self.allowed {
            return out;
        }
        if self.busy_until.is_some_and(|t| t <= now) && self.in_flight == 0 {
            self.busy_until = None;
            self.dir = 0.0;
        }
        // timeout: the wheel stopped turning
        let idle = self
            .last_click
            .is_none_or(|t| now.duration_since(t) >= self.idle);
        if !self.precise && idle && (self.moving(now) || self.acc != 0.0) {
            self.cancel(now, &mut out);
            return out;
        }
        if self.acc.abs() < 1e-9 {
            self.acc = 0.0;
            self.acc_since = None;
            return out;
        }
        if self.recancel {
            return out;
        }
        let ready = if self.precise {
            // no queue: the previous step is finished
            !self.moving(now)
        } else {
            self.in_flight < MAX_IN_FLIGHT && self.busy_until.is_none_or(|t| t <= now + LOOKAHEAD)
        };
        if !ready {
            return out;
        }
        // 4 decimals on the line: the rest stays for the next segment (exact sum)
        let d = (self.acc * 1e4).round() / 1e4;
        if d == 0.0 {
            return out;
        }
        let span = self
            .acc_since
            .map_or(MIN_SPAN, |t| now.duration_since(t).as_secs_f64())
            .clamp(MIN_SPAN, MAX_SPAN);
        let feed = if self.precise {
            self.max_feed
        } else {
            (d.abs() / span * 60.0).clamp(MIN_FEED, self.max_feed)
        };
        self.acc -= d;
        if self.acc.abs() < 1e-9 {
            self.acc = 0.0;
        }
        self.acc_since = if self.acc == 0.0 { None } else { Some(now) };
        let dur = Duration::from_secs_f64(d.abs() / feed * 60.0);
        let start = self.busy_until.filter(|t| *t > now).unwrap_or(now);
        self.busy_until = Some(start + dur);
        self.dir = d.signum();
        self.in_flight += 1;
        out.push(Out::Jog(format!(
            "$J=G91G21{}{:.4}F{:.0}",
            self.axis, d, feed
        )));
        out
    }

    /// `ok` (or `error`) of a `$J` sent by the wheel.
    pub fn acked(&mut self, error: bool) -> Vec<Out> {
        let mut out = Vec::new();
        self.in_flight = self.in_flight.saturating_sub(1);
        if error {
            // limit, alarm...: nothing more
            self.acc = 0.0;
            self.acc_since = None;
        }
        if self.recancel && self.in_flight == 0 {
            self.recancel = false;
            out.push(Out::Cancel);
        }
        out
    }

    /// `n` `$J` lines removed from the queue before being sent (after a cancel).
    pub fn dropped(&mut self, n: usize) {
        self.in_flight = self.in_flight.saturating_sub(n);
        if self.in_flight == 0 {
            self.recancel = false;
        }
    }

    /// Finger released (`hard` = false) or page / axis / focus changed (`hard` = true).
    /// Precise mode keeps the steps already turned when the finger is released.
    pub fn stop(&mut self, now: Instant, hard: bool) -> Vec<Out> {
        let mut out = Vec::new();
        if hard || !self.precise {
            self.cancel(now, &mut out);
        }
        out
    }

    /// Controller state: the wheel only works in Idle or Jog.
    pub fn state(&mut self, state: &str) {
        let ok = matches!(state, "Idle" | "Jog");
        if !ok && self.allowed {
            // Alarm, Run, Hold...: what was turned is forgotten (no cancel byte:
            // it would mean nothing outside a jog)
            self.acc = 0.0;
            self.acc_since = None;
            self.dir = 0.0;
            self.busy_until = None;
        }
        if ok && !self.allowed {
            self.last_click = None;
        }
        self.allowed = ok;
    }

    /// Soft reset: the controller buffer is empty.
    pub fn reset(&mut self) {
        *self = Self {
            idle: self.idle,
            ..Self::new()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn jogs(v: &[Out]) -> Vec<f64> {
        v.iter()
            .filter_map(|o| match o {
                Out::Jog(l) => {
                    let s = l
                        .strip_prefix("$J=G91G21X")
                        .or_else(|| l.strip_prefix("$J=G91G21Y"))
                        .or_else(|| l.strip_prefix("$J=G91G21Z"))?;
                    s.split('F').next()?.parse().ok()
                }
                _ => None,
            })
            .collect()
    }

    /// Fast rotation, every `ok` returned at once: never more than 2 $J waiting,
    /// the clicks add up instead of making a queue.
    #[test]
    fn no_stacking() {
        let t0 = Instant::now();
        let mut w = Wheel::new();
        let mut sent = 0;
        let mut max_wait = 0;
        for i in 0..200 {
            let out = w.click(ms(t0, i * 2), 'X', 0.1, 3000.0, false);
            sent += jogs(&out).len();
            max_wait = max_wait.max(w.in_flight());
            // the controller acknowledges one line every 10 ms only
            if i % 5 == 0 && w.in_flight() > 0 {
                w.acked(false);
            }
        }
        assert!(max_wait <= MAX_IN_FLIGHT, "{max_wait} $J en attente");
        assert!(
            sent < 200,
            "les clics doivent s'additionner : {sent} $J pour 200 clics"
        );
    }

    /// Fast rotation then stop: 0x85 within the idle delay, nothing more is sent.
    #[test]
    fn stop_cancels_quickly() {
        let t0 = Instant::now();
        let mut w = Wheel::new();
        let mut t = 0;
        for _ in 0..50 {
            for o in w.click(ms(t0, t), 'X', 0.1, 6000.0, false) {
                if matches!(o, Out::Jog(_)) {
                    w.acked(false);
                }
            }
            t += 5;
        }
        let last = t - 5;
        let mut cancel_at = None;
        for k in 0..30 {
            let now = last + k * 10;
            let out = w.tick(ms(t0, now));
            for o in &out {
                if matches!(o, Out::Jog(_)) {
                    w.acked(false);
                }
            }
            if out.contains(&Out::Cancel) {
                cancel_at = Some(now - last);
                break;
            }
        }
        let c = cancel_at.expect("0x85 attendu");
        assert!(c <= 150, "0x85 envoyé {c} ms après l'arrêt");
        assert!(w.is_quiet());
        // and nothing more afterwards
        for k in 1..20 {
            assert!(
                w.tick(ms(t0, last + c + k * 10)).is_empty(),
                "rien après le 0x85"
            );
        }
    }

    #[test]
    fn direction_change() {
        let t0 = Instant::now();
        let mut w = Wheel::new();
        let a = w.click(ms(t0, 0), 'Y', 0.1, 3000.0, false);
        assert_eq!(jogs(&a).len(), 1);
        w.acked(false);
        let b = w.click(ms(t0, 10), 'Y', -0.1, 3000.0, false);
        assert_eq!(b.first(), Some(&Out::Cancel), "{b:?}");
        assert_eq!(jogs(&b), vec![-0.1], "puis le jog inverse : {b:?}");
    }

    #[test]
    fn page_change_cancels() {
        let t0 = Instant::now();
        let mut w = Wheel::new();
        w.click(ms(t0, 0), 'X', 1.0, 3000.0, false);
        assert_eq!(w.stop(ms(t0, 20), true), vec![Out::Cancel]);
        assert!(w.is_quiet() || w.in_flight() > 0);
        // the $J still in the buffer: a second cancel after its ok
        assert_eq!(w.acked(false), vec![Out::Cancel]);
        // quiet wheel: page change sends nothing
        let mut q = Wheel::new();
        assert!(q.stop(ms(t0, 0), true).is_empty());
    }

    /// Precise mode: N clicks = N exact steps, never two moves at once, no timeout cancel.
    #[test]
    fn precise_mode_exact() {
        let t0 = Instant::now();
        let mut w = Wheel::new();
        let mut total = 0.0;
        let mut t = 0;
        let n = 37;
        for _ in 0..n {
            let out = w.click(ms(t0, t), 'Z', 0.001, 100.0, true);
            assert!(!out.contains(&Out::Cancel));
            for d in jogs(&out) {
                assert!(w.in_flight() <= 1);
                total += d;
                w.acked(false);
            }
            t += 3;
        }
        // the rest goes once the steps are finished (long after the last click)
        for k in 0..200 {
            let out = w.tick(ms(t0, t + k * 10));
            assert!(!out.contains(&Out::Cancel));
            for d in jogs(&out) {
                total += d;
                w.acked(false);
            }
        }
        assert!((total - n as f64 * 0.001).abs() < 1e-9, "{total}");
    }

    #[test]
    fn only_idle_or_jog() {
        let t0 = Instant::now();
        let mut w = Wheel::new();
        w.state("Run");
        assert!(w.click(ms(t0, 0), 'X', 0.1, 3000.0, false).is_empty());
        w.state("Alarm");
        assert!(w.click(ms(t0, 1), 'X', 0.1, 3000.0, false).is_empty());
        w.state("Idle");
        assert_eq!(jogs(&w.click(ms(t0, 2), 'X', 0.1, 3000.0, false)).len(), 1);
    }

    /// Speed follows the rotation, capped by the max feed.
    #[test]
    fn speed_follows_rotation() {
        let feed = |l: &Out| match l {
            Out::Jog(s) => s.rsplit('F').next().unwrap().parse::<f64>().unwrap(),
            _ => 0.0,
        };
        let t0 = Instant::now();
        let mut slow = Wheel::new();
        let a = slow.click(ms(t0, 0), 'X', 0.01, 5000.0, false);
        let mut fast = Wheel::new();
        // first segment sent, then 10 clicks in 50 ms while it moves
        let mut f = Vec::new();
        f.extend(fast.click(ms(t0, 0), 'X', 0.1, 1500.0, false));
        fast.acked(false);
        for i in 1..=10 {
            f.extend(fast.click(ms(t0, i * 5), 'X', 0.1, 1500.0, false));
        }
        let fs: Vec<f64> = f
            .iter()
            .filter(|o| matches!(o, Out::Jog(_)))
            .map(feed)
            .collect();
        assert!(feed(&a[0]) < fs[fs.len() - 1], "{a:?} {f:?}");
        assert!(fs.iter().all(|v| *v <= 1500.0));
    }
}
