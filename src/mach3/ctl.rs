//! The controller: reads G-code like GRBL 1.1, plans the motion, drives the board.
//! It runs in its own thread: the interface may be late, the board must not run dry.

use super::board::{Board, Fake, Usb};
use super::plan::{Limits, Planner, P, QUEUE};
use super::*;
use crate::core::transport::Transport;
use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::{Duration, Instant};

/// Slices kept ahead of the board (150 ms, as GRBL2MACH; Mach3 keeps 500 ms): the time a
/// late PC is forgiven, and the delay before a FEED HOLD starts to slow down.
const LEAD: f64 = 30.0;
const SLICE: f64 = SLICE_MS as f64 / 1000.0;
/// The board really takes this long per slice.
const REAL_SLICE: f64 = 0.00502;
const WATCHDOG: Duration = Duration::from_millis(500);
/// Outputs switched by hand go off when they are not asked for again in this time.
const TEST_MAX: Duration = Duration::from_secs(1);
/// A run is closed when nothing more came for this long.
const REST: Duration = Duration::from_millis(50);
/// Slices remembered to find where the board is in the run.
const TRACK: usize = 400;
/// Lines waiting (the size told to the sender, in characters).
const RX: usize = 1024;

pub const ALARM_ESTOP: u32 = 90;
pub const ALARM_BOARD: u32 = 91;

struct Link {
    tx: Sender<Vec<u8>>,
    rx: Receiver<Vec<u8>>,
}

impl Transport for Link {
    fn send(&mut self, d: &[u8]) -> io::Result<()> {
        self.tx
            .send(d.to_vec())
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }

    fn recv(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self.rx.recv_timeout(Duration::from_millis(5)) {
            // the controller never sends more than this at once
            Ok(v) => {
                b[..v.len()].copy_from_slice(&v);
                Ok(v.len())
            }
            Err(RecvTimeoutError::Timeout) => Ok(0),
            Err(RecvTimeoutError::Disconnected) => Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                crate::t!(
                    "la carte Mach3 ne répond plus",
                    "the Mach3 board no longer answers"
                ),
            )),
        }
    }
}

/// Connects to the board plugged in; its settings are read from and kept in `file`.
pub fn open(file: PathBuf) -> Result<Box<dyn Transport>, String> {
    let p = Profile::load(&file).map_err(|e| format!("{} : {e}", file.display()))?;
    Ok(start(Usb::open()?, p, Some(file)))
}

/// The fake board, with the settings of `file` when they were made; changed settings are
/// kept there too (a machine can be prepared without its board), not the work offsets.
pub fn open_sim(file: Option<PathBuf>) -> Result<Box<dyn Transport>, String> {
    let mut p = match &file {
        Some(f) => Profile::load(f).map_err(|e| format!("{} : {e}", f.display()))?,
        None => Profile::default(),
    };
    if p == Profile::default() {
        for n in [600, 601, 602] {
            let _ = p.set(n, 3.0);
        }
        let _ = p.set(IN_PIN + IN_PROBE, 2.0);
        let _ = p.set(IN_PIN + IN_ESTOP, 1.0);
        let _ = p.set(OUT_PIN, 1.0);
    }
    let fake = Fake::new(&p);
    let mut c = Ctl::new(fake, p, file);
    c.sim = true;
    Ok(spawn(c))
}

fn start<B: Board + 'static>(b: B, p: Profile, file: Option<PathBuf>) -> Box<dyn Transport> {
    spawn(Ctl::new(b, p, file))
}

fn spawn<B: Board + 'static>(mut c: Ctl<B>) -> Box<dyn Transport> {
    let (tx, from) = channel::<Vec<u8>>();
    let (to, rx) = channel();
    std::thread::spawn(move || {
        let mut res = c.connect();
        while res.is_ok() {
            loop {
                match from.try_recv() {
                    Ok(d) => d.into_iter().for_each(|b| c.byte(b)),
                    Err(TryRecvError::Empty) => break,
                    // disconnected: the board is left stopped, everything off
                    Err(TryRecvError::Disconnected) => {
                        let _ = c.disarm();
                        return;
                    }
                }
            }
            res = c.step();
            for part in std::mem::take(&mut c.out).chunks(512) {
                let _ = to.send(part.to_vec());
            }
        }
        // link lost: a last try to stop the machine
        let _ = c.disarm();
    });
    Box::new(Link { tx, rx })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Program,
    /// Towards the home switch of an axis: the board stops by itself on it.
    Home(usize),
    Jog(usize),
    Probe,
}

/// Slices being run by the board.
struct Run {
    kind: Kind,
    start: [i32; AXES],
    /// Steps sent since the start, after each of the last slices.
    cum: VecDeque<[i32; AXES]>,
    n: usize,
    /// Slices the board has run (estimate), at `at`.
    done: f64,
    at: Instant,
    /// Frame that opened the run; true once the board has it.
    opened: u16,
    seen: bool,
    ended: Option<(u16, Instant)>,
    last: Instant,
}

/// The counters may have changed: the machine, at rest, is at `to`. Nothing moves until they
/// are known again.
struct Align {
    to: [i32; AXES],
    /// Last frame that may change them.
    seq: u16,
    /// Counters of the report before: two alike are asked for.
    last: Option<[i32; AXES]>,
    since: Instant,
}

/// Longest wait for steady counters.
const ALIGN_MAX: Duration = Duration::from_secs(2);

/// What a line asks for, in order. Those that need the machine at rest wait for it.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Line {
        to: P,
        /// mm/min, None: rapid.
        feed: Option<f64>,
        jog: bool,
    },
    /// Waits for the machine at rest.
    Spindle(i32, f64),
    Coolant(bool, bool),
    Dwell(f64),
    Pause,
    End,
    /// Work offsets changed: seen in the reports and saved.
    Offsets,
    Home(Vec<usize>, u8),
    Probe {
        to: P,
        feed: f64,
        must: bool,
        started: bool,
    },
    Set(u32, f64),
    /// Outputs and spindle command switched by hand (DIAGNOSTIC page).
    Test(u8, u16),
    Alarm(u32),
}

#[derive(Clone)]
struct Modal {
    motion: i32,
    plane: i32,
    inch: bool,
    abs: bool,
    wcs: usize,
    feed: f64,
    s: f64,
    spin: i32,
    flood: bool,
    mist: bool,
    tool: u32,
    g92: P,
    tlo: f64,
}

impl Default for Modal {
    fn default() -> Self {
        Self {
            motion: 0,
            plane: 17,
            inch: false,
            abs: true,
            wcs: 0,
            feed: 0.0,
            s: 0.0,
            spin: 5,
            flood: false,
            mist: false,
            tool: 0,
            g92: [0.0; AXES],
            tlo: 0.0,
        }
    }
}

struct Ctl<B: Board> {
    b: B,
    p: Profile,
    file: Option<PathBuf>,
    sim: bool,
    seq: u16,
    st: Report,
    last_report: Instant,
    armed: bool,
    outputs: u8,
    pwm: u16,
    /// Outputs switched by hand, and when they were last asked for.
    test: Option<(u8, u16, Instant)>,
    /// Inputs that changed since the last status.
    edges: u16,
    plan: Planner,
    /// Steps sent so far, as the counters of the board will show them.
    cmd: [i32; AXES],
    /// Machine position minus the counters of the board (steps). Some boards take the position
    /// they are given, others ignore it and start again at 0 after a reset: neither is trusted.
    shift: [i32; AXES],
    align: Option<Align>,
    run: Option<Run>,
    /// First move waiting with no run open.
    queued: Option<Instant>,
    /// Last homing or probing run stopped by its switch.
    hit: bool,
    /// Everything stopped: waiting for the position at the end of this frame.
    halting: Option<u16>,
    alarm: bool,
    homed: bool,
    limits_on: bool,
    m: Modal,
    /// End of the last line read (machine, mm).
    pos: P,
    acts: VecDeque<Act>,
    /// "ok" to answer when `acts` is empty.
    owed: bool,
    lines: VecDeque<String>,
    inb: Vec<u8>,
    out: Vec<u8>,
    wco: P,
    prb: (P, bool),
    hold: bool,
    /// Jog being cancelled: what is left of it is dropped once stopped.
    drop_jog: bool,
    paused: bool,
    spin_off: bool,
    dwell: Option<Instant>,
    check: bool,
    ov: [u32; 3],
    reports: u32,
}

/// True when frame `seq` is covered by the acknowledged one.
fn covers(ack: u16, seq: u16) -> bool {
    (ack.wrapping_sub(seq) as i16) >= 0
}

impl<B: Board> Ctl<B> {
    fn new(b: B, p: Profile, file: Option<PathBuf>) -> Self {
        let now = Instant::now();
        Self {
            b,
            // like GRBL: home first when the machine can
            alarm: (0..3).any(|k| p.homes(k)),
            p,
            file,
            sim: false,
            seq: 0,
            st: Report::default(),
            last_report: now,
            armed: false,
            outputs: 0,
            pwm: 0,
            test: None,
            edges: 0,
            plan: Planner::new([0.0; AXES]),
            cmd: [0; AXES],
            shift: [0; AXES],
            align: None,
            run: None,
            queued: None,
            hit: false,
            halting: None,
            homed: false,
            limits_on: false,
            m: Modal::default(),
            pos: [0.0; AXES],
            acts: VecDeque::new(),
            owed: false,
            lines: VecDeque::new(),
            inb: Vec::new(),
            out: Vec::new(),
            wco: [0.0; AXES],
            prb: ([0.0; AXES], false),
            hold: false,
            drop_jog: false,
            paused: false,
            spin_off: false,
            dwell: None,
            check: false,
            ov: [100; 3],
            reports: 0,
        }
    }

    // ---- board ------------------------------------------------------------------------

    fn tx(&mut self, mut f: Frame) -> io::Result<()> {
        self.seq = self.seq.wrapping_add(1);
        f[3..5].copy_from_slice(&self.seq.to_le_bytes());
        self.b.write(&f)
    }

    fn short(&mut self, op: Op, arg: u8) -> io::Result<()> {
        self.tx(frame(op, &[arg]))
    }

    fn connect(&mut self) -> io::Result<()> {
        self.tx(configure_frame(&self.p))?;
        self.short(Op::EStop, 0)?;
        self.send_pwm(0)?;
        self.short(Op::Outputs, 0)?;
        self.tx(positions_frame([0; AXES], 15))?;
        self.align([0; AXES]);
        let end = Instant::now() + Duration::from_secs(1);
        while Instant::now() < end {
            if let Some(mut r) = self.b.read(10)? {
                self.machine_steps(&mut r);
                if self.align.is_none() {
                    self.st = r;
                    self.last_report = Instant::now();
                    self.rest_at_board();
                    self.refresh_wco();
                    self.limits_on = self.limit_active();
                    self.greet();
                    return Ok(());
                }
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }

    fn send_pwm(&mut self, duty: u16) -> io::Result<()> {
        self.pwm = duty;
        let d = duty.to_le_bytes();
        self.tx(frame(Op::Pwm, &[d[0], d[1], 0xe8, 0x03]))
    }

    /// Spindle and coolant as asked, sent only when they change.
    fn apply_outputs(&mut self) -> io::Result<()> {
        if let Some((out, duty, _)) = self.test {
            self.outputs = out;
            self.send_pwm(duty)?;
            return self.short(Op::Outputs, out);
        }
        let on = matches!(self.m.spin, 3 | 4) && !self.spin_off;
        let bit = |n: u32| match self.p.get(n) as u8 {
            0 => 0,
            o => 1u8 << (o - 1),
        };
        let mut out = 0;
        if on {
            let ccw = self.m.spin == 4 && self.p.on(OUT_PIN + 1);
            out |= bit(OUT_PIN + ccw as u32);
        }
        if self.m.flood {
            out |= bit(OUT_PIN + 2);
        }
        if self.m.mist {
            out |= bit(OUT_PIN + 3);
        }
        let duty = if on && self.m.s > 0.0 && self.p.on(SPEED_OUT) {
            let max = self.p.get(30);
            let s = (self.m.s * self.ov[2] as f64 / 100.0).clamp(self.p.get(31).min(max), max);
            (s / max * 1000.0).round() as u16
        } else {
            0
        };
        if duty != self.pwm {
            self.send_pwm(duty)?;
        }
        if out != self.outputs {
            self.outputs = out;
            // during a run every slice carries them
            if self.run.is_none() {
                self.short(Op::Outputs, out)?;
            }
        }
        Ok(())
    }

    fn end_test(&mut self) -> io::Result<()> {
        if self.test.take().is_some() {
            self.outputs_off()?;
        }
        Ok(())
    }

    fn outputs_off(&mut self) -> io::Result<()> {
        self.test = None;
        (self.m.spin, self.m.flood, self.m.mist) = (5, false, false);
        self.outputs = 0;
        self.send_pwm(0)?;
        self.short(Op::Outputs, 0)
    }

    fn disarm(&mut self) -> io::Result<()> {
        self.armed = false;
        self.short(Op::EStop, 0)?;
        self.outputs_off()
    }

    /// To call once the frames that may change the counters are sent, machine at rest.
    fn align(&mut self, to: [i32; AXES]) {
        self.align = Some(Align {
            to,
            seq: self.seq,
            last: None,
            since: Instant::now(),
        });
    }

    /// Counters of a report turned into machine steps.
    fn machine_steps(&mut self, r: &mut Report) {
        if let Some(a) = self.align.as_mut().filter(|a| covers(r.ack, a.seq)) {
            if a.last.replace(r.live) == Some(r.live) {
                self.shift = std::array::from_fn(|k| a.to[k].wrapping_sub(r.live[k]));
                self.align = None;
            }
        }
        for k in 0..AXES {
            r.live[k] = match &self.align {
                Some(a) => a.to[k],
                None => r.live[k].wrapping_add(self.shift[k]),
            };
            r.latch[k] = r.latch[k].wrapping_add(self.shift[k]);
        }
    }

    /// Same frames as the Reset button of Mach3.
    fn arm(&mut self) -> io::Result<()> {
        self.short(Op::PreReset, 0)?;
        self.short(Op::ClearEStop, 0)?;
        self.tx(positions_frame(self.st.live, 15))?;
        self.tx(configure_frame(&self.p))?;
        self.align(self.st.live);
        self.armed = true;
        Ok(())
    }

    fn input(&self, i: u32) -> bool {
        self.p.input(i, self.st.inputs)
    }

    fn estop(&self) -> bool {
        self.st.flags & 0x20 != 0 || self.input(IN_ESTOP)
    }

    fn limit_active(&self) -> bool {
        self.p.on(21) && (IN_LIM_POS..IN_PROBE).any(|i| self.input(i))
    }

    fn covered(&self) -> bool {
        covers(self.st.ack, self.seq)
    }

    /// Every frame taken, and the counters of the board known.
    fn settled(&self) -> bool {
        self.covered() && self.align.is_none()
    }

    fn mm(&self, steps: [i32; AXES]) -> P {
        let spm = self.p.axes(100);
        std::array::from_fn(|k| steps[k] as f64 / spm[k])
    }

    /// The machine is at rest: the last report is its position.
    fn rest_at_board(&mut self) {
        self.run = None;
        self.cmd = self.st.live;
        self.pos = self.mm(self.cmd);
        self.plan.stop_at(self.pos);
        self.queued = None;
    }

    /// Nothing moving, nothing left to run, the board ready for something else.
    fn at_rest(&self) -> bool {
        self.run.is_none() && self.plan.is_empty() && self.halting.is_none() && self.settled()
    }

    /// Stops at once. `keep`: the board stays armed (Mach3's Stop), else e-stop.
    fn halt(&mut self, keep: bool) -> io::Result<()> {
        if keep && self.armed {
            self.short(Op::Cancel, 0)?;
            self.outputs_off()?;
        } else {
            self.disarm()?;
        }
        self.run = None;
        self.plan.stop_at(self.pos);
        self.halting = Some(self.seq);
        self.acts.clear();
        self.lines.clear();
        self.inb.clear();
        self.owed = false;
        (self.hold, self.paused, self.drop_jog, self.spin_off) = (false, false, false, false);
        (self.dwell, self.check, self.ov) = (None, false, [100; 3]);
        self.plan.set_override(1.0, 1.0);
        self.m = Modal {
            tool: self.m.tool,
            ..Modal::default()
        };
        Ok(())
    }

    fn fault(&mut self, code: u32, keep: bool) -> io::Result<()> {
        self.halt(keep)?;
        self.alarm = true;
        self.say(&format!("ALARM:{code}"));
        Ok(())
    }

    fn step(&mut self) -> io::Result<()> {
        if let Some(r) = self.b.read(2)? {
            self.report_in(r)?;
        }
        if self.last_report.elapsed() > WATCHDOG {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if self
            .align
            .as_ref()
            .is_some_and(|a| a.since.elapsed() > ALIGN_MAX)
        {
            self.align = None;
            self.say(&crate::t!(
                "[MSG:Position de la carte pas stable : refais le homing]",
                "[MSG:Position of the board not steady: home again]"
            ));
            self.homed = false;
            self.fault(ALARM_BOARD, false)?;
        }
        if let Some(seq) = self.halting {
            if !covers(self.st.ack, seq) || self.align.is_some() {
                return Ok(());
            }
            self.halting = None;
            self.rest_at_board();
            self.refresh_wco();
            self.greet();
        }
        if self.drop_jog && !self.plan.moving() && self.plan.is_empty() | self.plan.hold {
            // stopped: the end of the jog is dropped
            self.pos = self.plan.at();
            self.plan.stop_at(self.pos);
            self.drop_jog = false;
        }
        // nobody asks for the outputs any more: frozen or closed window
        if self.test.is_some_and(|t| t.2.elapsed() > TEST_MAX) {
            self.end_test()?;
        }
        self.do_acts()?;
        self.plan.hold = self.hold || self.drop_jog;
        self.pump()
    }

    fn report_in(&mut self, mut r: Report) -> io::Result<()> {
        self.machine_steps(&mut r);
        let now = Instant::now();
        self.last_report = now;
        self.edges |= self.st.inputs ^ r.inputs;
        self.st = r;
        if self.halting.is_some() {
            return Ok(());
        }
        let dropped = self.armed && self.covered() && r.state == ST_ESTOP;
        if self.estop() || dropped {
            if !self.alarm || self.armed {
                self.say(&crate::t!(
                    "[MSG:ARRET D'URGENCE de la carte]",
                    "[MSG:Board EMERGENCY STOP]"
                ));
                self.homed = false;
                return self.fault(ALARM_ESTOP, false);
            }
            return Ok(());
        }
        let lim = self.limit_active();
        let new = lim && !self.limits_on;
        self.limits_on = lim;
        // a homing run may go through a limit switch wired with its home
        if new && !matches!(self.acts.front(), Some(Act::Home(..))) {
            return self.fault(1, false);
        }
        let Some(run) = &mut self.run else {
            return Ok(());
        };
        run.seen |= covers(r.ack, run.opened);
        if !run.seen {
            return Ok(());
        }
        // where the board is in the run: the slice whose counters match
        run.done = (run.done + (now - run.at).as_secs_f64() / REAL_SLICE).min(run.n as f64);
        run.at = now;
        let rel: [i32; AXES] = std::array::from_fn(|k| r.live[k].wrapping_sub(run.start[k]));
        let first = run.n - run.cum.len();
        let far = |c: &[i32; AXES]| -> i64 {
            (0..AXES).map(|k| (c[k] as i64 - rel[k] as i64).abs()).sum()
        };
        if let Some((i, best)) = run.cum.iter().map(far).enumerate().min_by_key(|c| c.1) {
            let step = match i {
                0 => 0,
                _ => (0..AXES)
                    .map(|k| (run.cum[i][k] - run.cum[i - 1][k]).abs() as i64)
                    .sum(),
            };
            let tol = step.max(2);
            // a path may pass twice by the same point: then the clock alone is used
            let twice = run
                .cum
                .iter()
                .enumerate()
                .any(|(j, c)| j.abs_diff(i) > 3 && far(c) <= best + tol);
            if best <= tol && !twice {
                run.done = (first + i + 1) as f64;
            }
        }
        let (kind, ended) = (run.kind, run.ended);
        if r.state == ST_READY {
            if let Some((seq, at)) = ended {
                if covers(r.ack, seq) {
                    if r.live == self.cmd {
                        self.run = None;
                    } else if at.elapsed() > Duration::from_millis(400) {
                        self.say(&crate::t!(
                            "[MSG:La carte n'a pas fait tous les pas : refais le homing]",
                            "[MSG:The board did not make every step: home again]"
                        ));
                        self.homed = false;
                        return self.fault(ALARM_BOARD, true);
                    }
                }
            } else if matches!(kind, Kind::Home(_) | Kind::Probe) {
                // stopped by the switch; the slices still on their way are ignored
                self.hit = true;
                self.rest_at_board();
            } else {
                // a program or a jog that the board stopped by itself
                self.say(&crate::t!(
                    "[MSG:La carte s'est arrêtée toute seule]",
                    "[MSG:The board stopped by itself]"
                ));
                self.homed = false;
                return self.fault(ALARM_BOARD, false);
            }
        }
        Ok(())
    }

    /// Sends the slices that are due, opens and closes the runs.
    fn pump(&mut self) -> io::Result<()> {
        if self.halting.is_some() {
            return Ok(());
        }
        let now = Instant::now();
        if self.run.is_none() {
            if !self.plan.moving() {
                self.queued = None;
                return Ok(());
            }
            let since = *self.queued.get_or_insert(now);
            let kind = match self.acts.front() {
                Some(Act::Home(ax, ph)) => {
                    let k = ax[0];
                    if matches!(ph, 3 | 5) {
                        Kind::Home(k)
                    } else {
                        Kind::Jog(k)
                    }
                }
                Some(Act::Probe { .. }) => Kind::Probe,
                _ => Kind::Program,
            };
            // a few blocks are waited for: the board would stop and start again
            if kind == Kind::Program
                && self.plan.len() < QUEUE
                && !matches!(self.acts.front(), Some(a) if !matches!(a, Act::Line { .. }))
                && since.elapsed() < Duration::from_millis(30)
            {
                return Ok(());
            }
            if !self.settled() {
                return Ok(());
            }
            if !self.armed {
                return self.arm();
            }
            if self.st.state != ST_READY {
                return if since.elapsed() > Duration::from_secs(1) {
                    self.fault(ALARM_BOARD, false)
                } else {
                    Ok(())
                };
            }
            match kind {
                Kind::Home(k) => self.short(Op::ArmHome, k as u8)?,
                Kind::Jog(k) => self.short(Op::StartJog, k as u8)?,
                Kind::Probe => self.short(Op::ArmProbe, 0)?,
                Kind::Program => {}
            }
            self.hit = false;
            self.queued = None;
            self.run = Some(Run {
                kind,
                start: self.cmd,
                cum: VecDeque::new(),
                n: 0,
                done: 0.0,
                at: now,
                // opened by its first slice
                opened: self.seq.wrapping_add((kind == Kind::Program) as u16),
                seen: false,
                ended: None,
                last: now,
            });
        }
        let spm = self.p.axes(100);
        for _ in 0..8 {
            let Some(run) = &self.run else { break };
            let done = run.done + (now - run.at).as_secs_f64() / REAL_SLICE;
            if run.ended.is_some()
                || run.n as f64 - done.min(run.n as f64) >= LEAD
                || !self.plan.moving()
            {
                break;
            }
            let op = if run.kind == Kind::Program {
                Op::Slice
            } else {
                Op::JogSlice
            };
            let to = self.plan.advance(SLICE);
            let steps: [i32; AXES] = std::array::from_fn(|k| (to[k] * spm[k]).round() as i32);
            let d = std::array::from_fn(|k| steps[k] - self.cmd[k]);
            self.cmd = steps;
            self.tx(slice_frame(op, d, self.outputs))?;
            if let Some(run) = &mut self.run {
                run.n += 1;
                run.last = now;
                run.cum
                    .push_back(std::array::from_fn(|k| steps[k].wrapping_sub(run.start[k])));
                if run.cum.len() > TRACK {
                    run.cum.pop_front();
                }
            }
        }
        let held = self.plan.hold && !self.plan.is_empty();
        let outputs = self.outputs;
        if let Some(run) = &self.run {
            let waited = !matches!(self.acts.front(), None | Some(Act::Line { .. }));
            let close = run.ended.is_none()
                && !self.plan.moving()
                && match run.kind {
                    Kind::Program => waited || run.last.elapsed() > REST,
                    // the switch may still come: closed once every slice has surely run
                    _ => {
                        !held
                            && covers(self.st.ack, self.seq)
                            && run.last.elapsed()
                                > REST + Duration::from_millis(SLICE_MS as u64 * LEAD as u64)
                    }
                };
            if close {
                self.short(Op::End, outputs)?;
                if let Some(run) = &mut self.run {
                    run.ended = Some((self.seq, now));
                }
            }
        }
        Ok(())
    }

    // ---- acts -------------------------------------------------------------------------

    fn limits(&self) -> Limits {
        let (spm, rate) = (self.p.axes(100), self.p.axes(110));
        // the pulse rate of the board is a limit too
        let khz = self.p.get(PULSE_KHZ) * 1000.0 * 0.95;
        Limits {
            vmax: std::array::from_fn(|k| (rate[k] / 60.0).min(khz / spm[k])),
            acc: self.p.axes(120),
            dev: self.p.get(11),
            smooth: self.p.get(SMOOTH) / 1000.0,
        }
    }

    fn do_acts(&mut self) -> io::Result<()> {
        loop {
            if self.drop_jog || self.halting.is_some() {
                return Ok(());
            }
            let Some(act) = self.acts.front().cloned() else {
                if std::mem::take(&mut self.owed) {
                    self.say("ok");
                }
                let Some(l) = self.lines.pop_front() else {
                    return Ok(());
                };
                match self.read_line(&l) {
                    Ok(v) => {
                        self.acts = v.into();
                        self.owed = true;
                    }
                    Err(c) => self.say(&format!("error:{c}")),
                }
                continue;
            };
            if let Act::Line { to, feed, jog } = act {
                if self.plan.len() >= QUEUE {
                    return Ok(());
                }
                // a jog and a program never mix in one motion
                if !self.plan.is_empty() && self.plan.jog() != jog {
                    return Ok(());
                }
                let from = self.pos;
                self.plan
                    .line(from, to, feed.map(|f| f / 60.0), jog, &self.limits());
                self.pos = to;
                self.acts.pop_front();
                continue;
            }
            if !self.at_rest() || (self.hold && act != Act::Pause) {
                return Ok(());
            }
            match act {
                Act::Line { .. } => {}
                Act::Spindle(d, s) => {
                    if d != 5 && !self.armed {
                        return self.arm();
                    }
                    (self.m.spin, self.m.s) = (d, s);
                    self.reports = self.reports / 10 * 10 + 5;
                    self.apply_outputs()?;
                }
                Act::Test(out, duty) => {
                    if (out, duty) == (0, 0) {
                        self.end_test()?;
                    } else {
                        if !self.armed {
                            return self.arm();
                        }
                        self.test = Some((out, duty, Instant::now()));
                        self.apply_outputs()?;
                    }
                }
                Act::Coolant(f, m) => {
                    if (f || m) && !self.armed {
                        return self.arm();
                    }
                    (self.m.flood, self.m.mist) = (f, m);
                    self.reports = self.reports / 10 * 10 + 5;
                    self.apply_outputs()?;
                }
                Act::Dwell(s) => {
                    let end = *self
                        .dwell
                        .get_or_insert_with(|| Instant::now() + Duration::from_secs_f64(s));
                    if Instant::now() < end {
                        return Ok(());
                    }
                    self.dwell = None;
                }
                Act::Pause => {
                    if !self.paused {
                        self.paused = true;
                        self.hold = true;
                    } else if !self.hold {
                        self.paused = false;
                    }
                    if self.paused {
                        return Ok(());
                    }
                }
                Act::End => {
                    self.m = Modal {
                        tool: self.m.tool,
                        g92: self.m.g92,
                        tlo: self.m.tlo,
                        feed: self.m.feed,
                        inch: self.m.inch,
                        motion: 10,
                        ..Modal::default()
                    };
                    self.apply_outputs()?;
                    self.refresh_wco();
                    self.say("[MSG:Pgm End]");
                }
                Act::Offsets => {
                    self.refresh_wco();
                    self.save();
                }
                Act::Set(n, v) => {
                    if self.p.set(n, v).is_ok() {
                        self.p.ready |= (100..133).contains(&n);
                        self.save();
                        self.tx(configure_frame(&self.p))?;
                        // steps per mm changed: same steps, other position
                        self.rest_at_board();
                        if (100..=103).contains(&n) {
                            self.homed = false;
                        }
                    }
                }
                Act::Alarm(n) => return self.fault(n, true),
                Act::Home(ax, ph) => return self.home(ax, ph),
                Act::Probe {
                    to,
                    feed,
                    must,
                    started: false,
                } => {
                    if self.input(IN_PROBE) {
                        return self.fault(4, true);
                    }
                    let (from, l) = (self.pos, self.limits());
                    self.plan.line(from, to, Some(feed / 60.0), false, &l);
                    self.acts[0] = Act::Probe {
                        to,
                        feed,
                        must,
                        started: true,
                    };
                    self.hit = false;
                    return Ok(());
                }
                Act::Probe { must, .. } => {
                    // a contact seen during the last millimetres counts too
                    let at = if self.hit {
                        self.st.latch
                    } else {
                        self.st.live
                    };
                    self.prb = (self.mm(at), self.hit);
                    let t = self.axes_text(self.prb.0);
                    self.say(&format!("[PRB:{t}:{}]", self.hit as u8));
                    if must && !self.hit {
                        return self.fault(5, true);
                    }
                }
            }
            self.acts.pop_front();
        }
    }

    /// One step of the homing, each at rest: off the switch if on it, seek, back off, slow
    /// approach, back off, machine position set. Z first, then X, then Y, as Mach3.
    fn home(&mut self, mut ax: Vec<usize>, ph: u8) -> io::Result<()> {
        let Some(&k) = ax.first() else {
            self.homed = true;
            self.alarm = false;
            self.acts.pop_front();
            return Ok(());
        };
        let to_home = if self.p.get(23) as u32 >> k & 1 == 1 {
            -1.0
        } else {
            1.0
        };
        let (pull, on) = (self.p.get(27), self.input(k as u32));
        let go = |c: &mut Self, dist: f64, rate: f64| {
            let (from, mut to) = (c.pos, c.pos);
            to[k] += dist * to_home;
            let l = c.limits();
            c.plan.line(from, to, Some(rate / 60.0), false, &l);
            c.pos = to;
            c.hit = false;
        };
        let (seek, slow) = (self.p.get(25), self.p.get(24));
        let mut next = ph + 1;
        match ph {
            0 if on => go(self, -pull, slow),
            0 => {}
            1 | 4 | 6 if on => return self.fault(8, true),
            1 => {}
            2 => go(self, 1.5 * self.p.get(130 + k as u32), seek),
            3 | 5 if !self.hit => return self.fault(9, true),
            3 | 5 => go(self, -pull, slow),
            4 => go(self, 5.0 * pull, slow),
            6 => {
                let travel = self.p.get(130 + k as u32);
                let at = if to_home < 0.0 { pull - travel } else { -pull };
                let mut live = self.st.live;
                live[k] = (at * self.p.get(100 + k as u32)).round() as i32;
                self.tx(positions_frame(live, 1 << k))?;
                self.tx(configure_frame(&self.p))?;
                self.align(live);
            }
            _ => {
                // at rest again: the position set is in the last report
                self.rest_at_board();
                ax.remove(0);
                next = 0;
            }
        }
        if let Some(a) = self.acts.front_mut() {
            *a = Act::Home(ax, next);
        }
        Ok(())
    }

    // ---- characters and lines ---------------------------------------------------------

    fn say(&mut self, s: &str) {
        self.out.extend(s.as_bytes());
        self.out.extend(b"\r\n");
    }

    fn greet(&mut self) {
        self.say("");
        self.say("Grbl 1.1h ['$' for help]");
        if self.alarm {
            self.say("[MSG:'$H'|'$X' to unlock]");
        }
        if !self.p.ready && !self.sim {
            self.say(&crate::t!(
                "[MSG:Axes pas réglés : MACHINE, PARAMETERS]",
                "[MSG:Axes not set: MACHINE, PARAMETERS]"
            ));
        }
    }

    fn busy(&self) -> bool {
        self.run.is_some() || !self.plan.is_empty() || !self.acts.is_empty()
    }

    fn byte(&mut self, b: u8) {
        let bump = |v: &mut u32, d: i32, max: i32| *v = (*v as i32 + d).clamp(10, max) as u32;
        // errors of the USB link come back at the next frame
        match b {
            b'?' => self.status(),
            // 0x84: door, the same stop
            b'!' | 0x84 => {
                if self.plan.jog() {
                    self.cancel_jog();
                } else if self.busy() || !self.lines.is_empty() {
                    self.hold = true;
                    self.plan.hold = true;
                }
            }
            b'~' if self.halting.is_none() => {
                self.hold = false;
                if !self.drop_jog {
                    self.plan.hold = false;
                }
                if std::mem::take(&mut self.spin_off) {
                    let _ = self.apply_outputs();
                }
            }
            0x9E if self.hold && self.run.is_none() && self.m.spin != 5 => {
                self.spin_off = !self.spin_off;
                self.reports = self.reports / 10 * 10 + 5;
                let _ = self.apply_outputs();
            }
            0x18 => {
                let moving = self.run.is_some();
                let homing = matches!(self.acts.front(), Some(Act::Home(..)));
                let _ = self.halt(true);
                if moving {
                    self.alarm = true;
                    self.homed = false;
                    self.say(if homing { "ALARM:6" } else { "ALARM:3" });
                }
            }
            0x85 => self.cancel_jog(),
            0x90..=0x97 | 0x99..=0x9D => {
                match b {
                    0x90 => self.ov[0] = 100,
                    0x91 => bump(&mut self.ov[0], 10, 200),
                    0x92 => bump(&mut self.ov[0], -10, 200),
                    0x93 => bump(&mut self.ov[0], 1, 200),
                    0x94 => bump(&mut self.ov[0], -1, 200),
                    0x95 => self.ov[1] = 100,
                    0x96 => self.ov[1] = 50,
                    0x97 => self.ov[1] = 25,
                    0x99 => self.ov[2] = 100,
                    0x9A => bump(&mut self.ov[2], 10, 200),
                    0x9B => bump(&mut self.ov[2], -10, 200),
                    0x9C => bump(&mut self.ov[2], 1, 200),
                    _ => bump(&mut self.ov[2], -1, 200),
                }
                let o = |k: usize| self.ov[k] as f64 / 100.0;
                self.plan.set_override(o(0), o(1));
                self.reports = self.reports / 10 * 10 + 5;
                if b >= 0x99 && self.armed {
                    let _ = self.apply_outputs();
                }
            }
            b'\n' => {
                let l = String::from_utf8_lossy(&self.inb).to_string();
                self.inb.clear();
                self.lines.push_back(l);
            }
            b'\r' => {}
            b if b >= 0x80 => {}
            b if self.inb.len() < RX => self.inb.push(b),
            _ => {}
        }
    }

    fn cancel_jog(&mut self) {
        if self.plan.jog() {
            self.plan.hold = true;
            self.drop_jog = true;
        }
    }

    fn off(&self, k: usize) -> f64 {
        let w = self.origin(self.m.wcs)[k] + self.m.g92[k];
        w + if k == 2 { self.m.tlo } else { 0.0 }
    }

    fn origin(&self, i: usize) -> P {
        self.stored(&format!("G{}", 54 + i))
    }

    fn stored(&self, name: &str) -> P {
        self.p.pos.get(name).copied().unwrap_or([0.0; AXES])
    }

    fn refresh_wco(&mut self) {
        self.wco = std::array::from_fn(|k| self.off(k));
        self.reports = self.reports / 10 * 10;
    }

    fn save(&mut self) {
        let Some(f) = self.file.clone() else { return };
        let mut p = self.p.clone();
        if self.sim {
            // the work offsets of the real machine are not those of the simulation
            if !p.ready {
                return;
            }
            // and a real board asks to check and save before it moves
            let real = Profile::load(&f).unwrap_or_default();
            (p.pos, p.ready) = (real.pos, real.ready);
        }
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Err(e) = crate::shop::atomic_write(&f, &p.to_text()) {
            self.say(&crate::t!(
                "[MSG:Réglages PAS enregistrés : {e}]",
                "[MSG:Settings NOT saved: {e}]"
            ));
        }
    }

    fn axes_text(&self, v: P) -> String {
        let t: Vec<String> = v[..self.p.n_axes()]
            .iter()
            .map(|x| format!("{x:.3}"))
            .collect();
        t.join(",")
    }

    fn status(&mut self) {
        // like GRBL, a hold with nothing left to hold is over
        if self.hold && !self.paused && !self.busy() && self.lines.is_empty() {
            self.hold = false;
            self.plan.hold = false;
        }
        let state = if self.alarm && !matches!(self.acts.front(), Some(Act::Home(..))) {
            "Alarm"
        } else if self.check {
            "Check"
        } else if self.hold {
            if self.run.is_some() {
                "Hold:1"
            } else {
                "Hold:0"
            }
        } else if matches!(self.acts.front(), Some(Act::Home(..))) {
            "Home"
        } else if self.plan.jog() || self.drop_jog {
            "Jog"
        } else if self.busy() {
            "Run"
        } else {
            "Idle"
        };
        let spin = if self.m.spin == 5 || self.spin_off {
            0.0
        } else {
            self.m.s * self.ov[2] as f64 / 100.0
        };
        let mut s = format!(
            "<{state}|MPos:{}|FS:{:.0},{spin:.0}",
            self.axes_text(self.mm(self.st.live)),
            self.plan.speed() * 60.0,
        );
        let mut pn = String::new();
        if self.input(IN_PROBE) {
            pn.push('P');
        }
        for k in 0..AXES as u32 {
            if [k, IN_LIM_POS + k, IN_LIM_NEG + k]
                .iter()
                .any(|i| self.input(*i))
            {
                pn.push(char::from(b"XYZA"[k as usize]));
            }
        }
        if self.estop() {
            pn.push('E');
        }
        if !pn.is_empty() {
            s += &format!("|Pn:{pn}");
        }
        s += &format!(
            "|Bd:{},{},{},{},{},{}",
            self.st.inputs,
            std::mem::take(&mut self.edges),
            self.outputs,
            self.pwm,
            self.st.state,
            self.plan.len()
        );
        if self.reports.is_multiple_of(10) {
            s += &format!("|WCO:{}", self.axes_text(self.wco));
        }
        if self.reports % 10 == 5 {
            s += &format!("|Ov:{},{},{}", self.ov[0], self.ov[1], self.ov[2]);
            let mut a = String::new();
            for (on, c) in [
                (self.m.spin == 3 && !self.spin_off, 'S'),
                (self.m.spin == 4 && !self.spin_off, 'C'),
                (self.m.flood, 'F'),
                (self.m.mist, 'M'),
            ] {
                if on {
                    a.push(c);
                }
            }
            if !a.is_empty() {
                s += &format!("|A:{a}");
            }
        }
        s.push('>');
        self.reports = (self.reports + 1) % 1000;
        self.say(&s);
    }

    fn read_line(&mut self, raw: &str) -> Result<Vec<Act>, u32> {
        // comments out: ( ... ) and ;
        let (mut l, mut par) = (String::new(), false);
        for c in raw.chars() {
            match c {
                '(' => par = true,
                ')' => par = false,
                ';' if !par => break,
                _ if par || c.is_whitespace() => {}
                _ => l.push(c.to_ascii_uppercase()),
            }
        }
        if l.is_empty() {
            return Ok(vec![]);
        }
        // anything else than a question ends the output test
        if self.test.is_some()
            && !l.starts_with("$OUT")
            && !matches!(l.as_str(), "$$" | "$#" | "$G" | "$I")
        {
            // errors of the USB link come back at the next frame
            let _ = self.end_test();
        }
        if l.starts_with('$') {
            return self.system(&l, raw.trim());
        }
        if self.alarm {
            return Err(9);
        }
        self.gcode(&l, false)
    }

    /// Nothing may move with made-up steps per mm, nor under the emergency stop.
    fn may_move(&mut self) -> Result<(), u32> {
        if !self.p.ready && !self.sim {
            self.say(&crate::t!(
                "[MSG:Axes pas réglés : MACHINE, PARAMETERS]",
                "[MSG:Axes not set: MACHINE, PARAMETERS]"
            ));
            return Err(9);
        }
        if self.estop() {
            return Err(9);
        }
        Ok(())
    }

    fn system(&mut self, l: &str, raw: &str) -> Result<Vec<Act>, u32> {
        if let Some(rest) = l.strip_prefix("$J=") {
            if self.alarm || self.check {
                return Err(9);
            }
            return self.gcode(rest, true);
        }
        if l.starts_with("$I=") {
            let t = raw.split_once('=').map_or("", |t| t.1);
            let t: String = t.chars().filter(|c| !c.is_control()).collect();
            self.p.build = t.trim().to_string();
            self.save();
            return Ok(vec![]);
        }
        let idle = !self.busy();
        // goes on with the test, never starts it again: once off, only the operator does
        if l == "$OUT" {
            self.test.as_mut().ok_or(8u32)?.2 = Instant::now();
            return Ok(vec![]);
        }
        if let Some(v) = l.strip_prefix("$OUT=") {
            let (out, duty) = v.split_once(',').ok_or(3u32)?;
            let out = out.parse::<u8>().ok().filter(|v| *v < 16).ok_or(4u32)?;
            let duty = duty
                .parse::<u16>()
                .ok()
                .filter(|v| *v <= 1000)
                .ok_or(4u32)?;
            // never over a program, a jog or a spindle already on
            let used = self.test.is_none() && (self.outputs != 0 || self.pwm != 0);
            if !idle || self.check || self.hold || used {
                return Err(8);
            }
            if self.estop() {
                return Err(9);
            }
            return Ok(match self.test {
                None if out == 0 && duty == 0 => vec![],
                _ => vec![Act::Test(out, duty)],
            });
        }
        match l {
            "$H" => {
                self.may_move()?;
                let ax: Vec<usize> = [2, 0, 1].into_iter().filter(|k| self.p.homes(*k)).collect();
                if ax.is_empty() {
                    return Err(5);
                }
                Ok(vec![Act::Home(ax, 0)])
            }
            "$X" => {
                if self.estop() {
                    return Err(9);
                }
                if std::mem::take(&mut self.alarm) {
                    self.say("[MSG:Caution: Unlocked]");
                }
                Ok(vec![])
            }
            "$C" if !idle => Err(8),
            "$C" => {
                self.check = !self.check;
                let on = self.check;
                self.say(if on {
                    "[MSG:Enabled]"
                } else {
                    "[MSG:Disabled]"
                });
                if !on {
                    // the program was read without moving: back to the machine as it is
                    self.pos = self.mm(self.cmd);
                    self.m = Modal {
                        tool: self.m.tool,
                        ..Modal::default()
                    };
                    self.refresh_wco();
                }
                Ok(vec![])
            }
            "$G" => {
                let m = &self.m;
                let cool = match (m.mist, m.flood) {
                    (true, true) => "M7 M8",
                    (true, false) => "M7",
                    (false, true) => "M8",
                    _ => "M9",
                };
                let mot = match m.motion {
                    n if n % 10 == 0 => format!("G{}", n / 10),
                    n => format!("G{}.{}", n / 10, n % 10),
                };
                let s = format!(
                    "[GC:{mot} G{} G{} G{} G{} G94 M{} {cool} T{} F{} S{}]",
                    54 + m.wcs,
                    m.plane,
                    if m.inch { 20 } else { 21 },
                    if m.abs { 90 } else { 91 },
                    m.spin,
                    m.tool,
                    m.feed / if m.inch { 25.4 } else { 1.0 },
                    m.s
                );
                self.say(&s);
                Ok(vec![])
            }
            "$#" => {
                for n in ["G54", "G55", "G56", "G57", "G58", "G59", "G28", "G30"] {
                    let t = self.axes_text(self.stored(n));
                    self.say(&format!("[{n}:{t}]"));
                }
                let t = self.axes_text(self.m.g92);
                self.say(&format!("[G92:{t}]"));
                self.say(&format!("[TLO:{:.3}]", self.m.tlo));
                let t = self.axes_text(self.prb.0);
                self.say(&format!("[PRB:{t}:{}]", self.prb.1 as u8));
                Ok(vec![])
            }
            "$$" => {
                let a = self.p.n_axes() == 4;
                let v: Vec<(u32, f64)> = self
                    .p
                    .all()
                    .filter(|(n, _)| a || !matches!(n, 103 | 113 | 123 | 133))
                    .collect();
                // what a sender expects of a GRBL, fixed here
                self.say("$10=1");
                self.say("$13=0");
                self.say("$32=0");
                let homes = (0..3).any(|k| self.p.homes(k));
                for (n, v) in v {
                    // without a switch there is no homing: the sender must not ask for it
                    let v = if n == 22 { homes as u32 as f64 } else { v };
                    self.say(&format!("${n}={v}"));
                }
                Ok(vec![])
            }
            "$I" => {
                self.say(&format!("[VER:1.1h.MACH3:{}]", self.p.build));
                self.say(&format!("[OPT:VM,{QUEUE},{RX}]"));
                let n = self.p.n_axes();
                self.say(&format!("[AXS:{n}:{}]", &"XYZA"[..n]));
                Ok(vec![])
            }
            "$10=1" | "$13=0" | "$32=0" => Ok(vec![]),
            _ => {
                let (n, v) = l[1..].split_once('=').ok_or(3u32)?;
                let (n, v) = (
                    n.parse::<u32>().map_err(|_| 3u32)?,
                    v.parse::<f64>().map_err(|_| 2u32)?,
                );
                if !idle {
                    return Err(8);
                }
                self.p.clone().set(n, v)?;
                Ok(vec![Act::Set(n, v)])
            }
        }
    }

    /// One block, strict: anything not known or not used is refused, nothing of it is done.
    fn gcode(&mut self, l: &str, jog: bool) -> Result<Vec<Act>, u32> {
        let mut g: Vec<i32> = Vec::new();
        let mut ms: Vec<i32> = Vec::new();
        let mut w: BTreeMap<char, f64> = BTreeMap::new();
        let mut rest = l.trim_start_matches('/');
        while let Some(c) = rest.chars().next() {
            if !c.is_ascii_uppercase() {
                return Err(1);
            }
            rest = &rest[1..];
            let n = rest
                .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))
                .unwrap_or(rest.len());
            let v: f64 = rest[..n].parse().map_err(|_| 2u32)?;
            rest = &rest[n..];
            match c {
                'G' => g.push((v * 10.0).round() as i32),
                'M' if v.fract() == 0.0 && !jog => ms.push(v as i32),
                'M' => return Err(23),
                _ => {
                    if w.insert(c, v).is_some() {
                        return Err(25);
                    }
                }
            }
        }
        let mut m = self.m.clone();
        let (mut motion, mut non, mut g53) = (None, None, false);
        let mut groups = Vec::new();
        for c in g {
            let group = match c {
                0 | 10 | 20 | 30 | 382 | 383 | 800 if !jog => {
                    motion = Some(c);
                    1
                }
                170 | 180 | 190 if !jog => {
                    m.plane = c / 10;
                    2
                }
                200 | 210 => {
                    m.inch = c == 200;
                    6
                }
                900 | 910 => {
                    m.abs = c == 900;
                    3
                }
                540 | 550 | 560 | 570 | 580 | 590 if !jog => {
                    m.wcs = (c / 10 - 54) as usize;
                    12
                }
                530 => {
                    g53 = true;
                    0
                }
                40 | 100 | 280 | 281 | 300 | 301 | 920 | 921 if !jog => {
                    non = Some(c);
                    0
                }
                431 | 490 if !jog => {
                    if c == 490 {
                        m.tlo = 0.0;
                    }
                    non = non.or(Some(c));
                    8
                }
                // already so
                940 | 400 | 610 | 911 if !jog => 100 + c,
                _ if jog => return Err(16),
                _ => return Err(20),
            };
            if groups.contains(&group) {
                return Err(21);
            }
            groups.push(group);
        }
        let u = if m.inch { 25.4 } else { 1.0 };
        let mut take = |c: char| w.remove(&c);
        let has_a = self.p.n_axes() == 4;
        let mut ax: [Option<f64>; AXES] = [None; AXES];
        for (k, c) in "XYZA".chars().enumerate() {
            if c != 'A' || has_a {
                ax[k] = take(c).map(|v| if k < 3 { v * u } else { v });
            }
        }
        let any = ax.iter().any(Option::is_some);
        let jog_feed = take('F').map(|f| f * u);
        if let Some(f) = jog_feed {
            if f < 0.0 {
                return Err(4);
            }
            if !jog {
                m.feed = f;
            }
        }
        take('N');
        let mut acts = Vec::new();
        let (mut spin, mut end, mut stop) = (None, false, false);
        let mut cool = (m.flood, m.mist);
        for c in ms {
            match c {
                3..=5 if spin.is_none() => spin = Some(c),
                7 => cool.1 = true,
                8 => cool.0 = true,
                9 => cool = (false, false),
                0 => stop = true,
                1 => {}
                2 | 30 => end = true,
                3..=5 => return Err(21),
                // M6 is done by the sender, like with GRBL
                _ => return Err(20),
            }
        }
        if !jog {
            let s = take('S');
            if s.is_some_and(|s| s < 0.0) {
                return Err(4);
            }
            if let Some(t) = take('T') {
                if t < 0.0 || t.fract() != 0.0 {
                    return Err(38);
                }
                m.tool = t as u32;
            }
            if spin.is_some() || s.is_some_and(|s| s != m.s) {
                acts.push(Act::Spindle(spin.unwrap_or(m.spin), s.unwrap_or(m.s)));
            }
            if cool != (m.flood, m.mist) {
                acts.push(Act::Coolant(cool.0, cool.1));
            }
        }
        // from here the new offsets are used, but `self` keeps the old ones until accepted
        let before = std::mem::replace(&mut self.m, m);
        let r = self.motions(
            &mut acts, motion, non, g53, ax, any, jog, jog_feed, &mut w, &before,
        );
        let r = match r {
            Ok(()) if !w.is_empty() => Err(36),
            r => r,
        };
        if let Err(e) = r {
            self.m = before;
            return Err(e);
        }
        // spindle and coolant change when their turn comes, not when the line is read
        let new = self.m.clone();
        (self.m.spin, self.m.s, self.m.flood, self.m.mist) =
            (before.spin, before.s, before.flood, before.mist);
        if stop {
            acts.push(Act::Pause);
        }
        if end {
            acts.push(Act::End);
        }
        if self.check {
            // read only: the state goes on as if it had been done
            let sp = acts.iter().find_map(|a| match a {
                Act::Spindle(_, s) => Some(*s),
                _ => None,
            });
            self.m.s = sp.unwrap_or(new.s);
            for a in &acts {
                if let Act::Line { to, .. } | Act::Probe { to, .. } = a {
                    self.pos = *to;
                }
            }
            return if acts.iter().any(|a| matches!(a, Act::Alarm(_))) {
                Err(33)
            } else {
                Ok(vec![])
            };
        }
        if acts.iter().any(|a| {
            matches!(
                a,
                Act::Line { .. } | Act::Probe { .. } | Act::Spindle(3 | 4, _)
            )
        }) {
            if let Err(e) = self.may_move() {
                self.m = before;
                return Err(e);
            }
        }
        Ok(acts)
    }

    #[allow(clippy::too_many_arguments)] // the words of one block
    fn motions(
        &mut self,
        acts: &mut Vec<Act>,
        motion: Option<i32>,
        non: Option<i32>,
        g53: bool,
        ax: [Option<f64>; AXES],
        any: bool,
        jog: bool,
        jog_feed: Option<f64>,
        w: &mut BTreeMap<char, f64>,
        before: &Modal,
    ) -> Result<(), u32> {
        let u = if self.m.inch { 25.4 } else { 1.0 };
        // where the lines read so far end
        let from = self.pos_after();
        if self.m.wcs != before.wcs || self.m.tlo != before.tlo {
            acts.push(Act::Offsets);
        }
        let target = |c: &Self| -> P {
            std::array::from_fn(|k| match ax[k] {
                None => from[k],
                Some(v) if g53 => v,
                Some(v) if c.m.abs => v + c.off(k),
                Some(v) => from[k] + v,
            })
        };
        if let Some(n) = non {
            // axis words belong to one code only
            if motion.is_some() && any && n != 490 {
                return Err(24);
            }
            match n {
                40 => {
                    let s = w.remove(&'P').ok_or(28u32)?;
                    if !(0.0..=86400.0).contains(&s) {
                        return Err(4);
                    }
                    acts.push(Act::Dwell(s));
                }
                100 => {
                    let l = w.remove(&'L').ok_or(28u32)?;
                    let p = w.remove(&'P').ok_or(28u32)?;
                    if !any {
                        return Err(26);
                    }
                    if !(0.0..=6.0).contains(&p) || p.fract() != 0.0 {
                        return Err(29);
                    }
                    let i = if p == 0.0 { self.m.wcs } else { p as usize - 1 };
                    let mut o = self.origin(i);
                    for k in 0..AXES {
                        let Some(v) = ax[k] else { continue };
                        o[k] = match l as i32 {
                            2 => v,
                            20 => {
                                from[k] - self.m.g92[k] - if k == 2 { self.m.tlo } else { 0.0 } - v
                            }
                            _ => return Err(20),
                        };
                    }
                    if self.check {
                        return Ok(());
                    }
                    if !w.is_empty() {
                        return Err(36);
                    }
                    self.p.pos.insert(format!("G{}", 54 + i), o);
                    acts.push(Act::Offsets);
                }
                280 | 300 => {
                    let p = self.stored(if n == 280 { "G28" } else { "G30" });
                    let mut to = p;
                    if any {
                        self.go(acts, target(self), None, false);
                        let mid = target(self);
                        to = std::array::from_fn(|k| if ax[k].is_some() { p[k] } else { mid[k] });
                    }
                    self.go(acts, to, None, false);
                }
                281 | 301 => {
                    if self.check {
                        return Ok(());
                    }
                    if !w.is_empty() {
                        return Err(36);
                    }
                    let name = if n == 281 { "G28" } else { "G30" };
                    self.p.pos.insert(name.into(), from);
                    acts.push(Act::Offsets);
                }
                920 => {
                    if !any {
                        return Err(26);
                    }
                    for k in 0..AXES {
                        if let Some(v) = ax[k] {
                            self.m.g92[k] += from[k] - self.off(k) - v;
                        }
                    }
                    acts.push(Act::Offsets);
                }
                921 => {
                    self.m.g92 = [0.0; AXES];
                    acts.push(Act::Offsets);
                }
                431 => {
                    if ax[0].is_some() || ax[1].is_some() || ax[3].is_some() || ax[2].is_none() {
                        return Err(37);
                    }
                    self.m.tlo = ax[2].unwrap_or(0.0);
                    acts.push(Act::Offsets);
                }
                // G49 is done above; axis words then belong to the motion
                _ if any => return self.move_to(acts, motion, target(self), from, w, u),
                _ => {}
            }
            if let Some(m) = motion {
                self.m.motion = m;
            }
            return Ok(());
        }
        if jog {
            let f = jog_feed.filter(|f| *f > 0.0).ok_or(22u32)?;
            if !any {
                return Err(26);
            }
            let to = target(self);
            if self.outside(to) {
                return Err(15);
            }
            acts.push(Act::Line {
                to,
                feed: Some(f),
                jog: true,
            });
            // a jog changes nothing of the program state
            self.m = before.clone();
            return Ok(());
        }
        if !any {
            if let Some(m) = motion {
                if m != 0 && m != 10 && m != 800 {
                    return Err(26);
                }
                self.m.motion = m;
            }
            if g53 {
                return Err(30);
            }
            return Ok(());
        }
        if g53 && !matches!(motion.unwrap_or(self.m.motion), 0 | 10) {
            return Err(30);
        }
        self.move_to(acts, motion, target(self), from, w, u)
    }

    /// Lines are read one at a time, once the acts of the one before are planned.
    fn pos_after(&self) -> P {
        self.pos
    }

    fn move_to(
        &mut self,
        acts: &mut Vec<Act>,
        motion: Option<i32>,
        to: P,
        from: P,
        w: &mut BTreeMap<char, f64>,
        u: f64,
    ) -> Result<(), u32> {
        if let Some(m) = motion {
            self.m.motion = m;
        }
        let feed = self.m.feed;
        if self.m.motion != 0 && self.m.motion != 800 && feed <= 0.0 {
            return Err(22);
        }
        match self.m.motion {
            0 => self.go(acts, to, None, false),
            10 => self.go(acts, to, Some(feed), false),
            20 | 30 => {
                let ijk = ['I', 'J', 'K'].map(|c| w.remove(&c).map(|v| v * u));
                let r = w.remove(&'R').map(|v| v * u);
                let cw = self.m.motion == 20;
                for p in arc(from, to, ijk, r, cw, self.m.plane, self.p.get(12))? {
                    self.go(acts, p, Some(feed), false);
                }
            }
            382 | 383 => {
                if !self.p.on(IN_PIN + IN_PROBE) {
                    self.say(&crate::t!(
                        "[MSG:Entrée du palpeur pas réglée : MACHINE, PARAMETERS]",
                        "[MSG:Probe input not set: MACHINE, PARAMETERS]"
                    ));
                    return Err(20);
                }
                if (0..AXES).all(|k| (to[k] - from[k]).abs() < 1e-6) {
                    return Err(33);
                }
                if self.outside(to) {
                    acts.push(Act::Alarm(2));
                    return Ok(());
                }
                acts.push(Act::Probe {
                    to,
                    feed,
                    must: self.m.motion == 382,
                    started: false,
                });
            }
            _ => return Err(31),
        }
        Ok(())
    }

    fn outside(&self, to: P) -> bool {
        self.p.on(20)
            && self.homed
            && (0..3)
                .filter(|k| self.p.homes(*k))
                .any(|k| to[k] > 1e-3 || to[k] < -self.p.get(130 + k as u32) - 1e-3)
    }

    /// Off the travel: the moves before are finished, then the soft limit alarm.
    fn go(&self, acts: &mut Vec<Act>, to: P, feed: Option<f64>, jog: bool) {
        if acts.iter().any(|a| matches!(a, Act::Alarm(_))) {
            return;
        }
        acts.push(if self.outside(to) {
            Act::Alarm(2)
        } else {
            Act::Line { to, feed, jog }
        });
    }
}

/// Points of an arc, with the checks of GRBL and a chord error of `tol`.
fn arc(
    from: P,
    to: P,
    ijk: [Option<f64>; 3],
    r: Option<f64>,
    cw: bool,
    plane: i32,
    tol: f64,
) -> Result<Vec<P>, u32> {
    let (a, b, off) = match plane {
        18 => (2, 0, 1),
        19 => (1, 2, 0),
        _ => (0, 1, 2),
    };
    let (x, y) = (to[a] - from[a], to[b] - from[b]);
    let (ci, cj) = if let Some(r) = r {
        if ijk.iter().any(Option::is_some) {
            return Err(36);
        }
        let d2 = x * x + y * y;
        let h2 = 4.0 * r * r - d2;
        if d2 < 1e-12 {
            return Err(33);
        }
        if h2 < 0.0 {
            return Err(34);
        }
        let mut h = -h2.sqrt() / d2.sqrt();
        if cw == (r < 0.0) {
            h = -h;
        }
        (0.5 * (x - y * h), 0.5 * (y + x * h))
    } else {
        if ijk[off].is_some() {
            return Err(36);
        }
        if ijk[a].is_none() && ijk[b].is_none() {
            return Err(35);
        }
        (ijk[a].unwrap_or(0.0), ijk[b].unwrap_or(0.0))
    };
    let rad = ci.hypot(cj);
    let end = (x - ci).hypot(y - cj);
    let err = (rad - end).abs();
    if rad < 1e-6 || err > 0.5 || (err > 0.005 && err > 0.001 * rad) {
        return Err(33);
    }
    let a0 = (-cj).atan2(-ci);
    let mut sweep = (y - cj).atan2(x - ci) - a0;
    let full = std::f64::consts::TAU;
    if cw && sweep >= -5e-7 {
        sweep -= full;
    } else if !cw && sweep <= 5e-7 {
        sweep += full;
    }
    let tol = tol.min(rad);
    let step = 2.0 * (tol * (2.0 * rad - tol)).sqrt();
    let n = ((sweep.abs() * rad / step).ceil() as usize).clamp(1, 20_000);
    Ok((1..=n)
        .map(|i| {
            if i == n {
                return to;
            }
            let t = i as f64 / n as f64;
            let mut p: P = std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t);
            // the small difference of the two radii is spread along the arc
            let (r, ang) = (rad + (end - rad) * t, a0 + sweep * t);
            p[a] = from[a] + ci + r * ang.cos();
            p[b] = from[b] + cj + r * ang.sin();
            p
        })
        .collect())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
