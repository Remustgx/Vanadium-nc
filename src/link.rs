//! Communication thread: serial port or simulator.
//! Manages the controller receive buffer ("character counting", size read
//! from the Capabilities: 128 on GRBL 1.1), detection with `$I`, program
//! streaming with SINGLE BLOCK, OPTION STOP (M01), BLOCK DELETE (/)
//! and the stop at M6 for tool changes.

use crate::core::transport::{SerialT, TcpT};
pub use crate::core::transport::Transport;
use crate::core::translate::{Pos, Problem, Translator};
use crate::core::window::RxWindow;
use crate::core::Capabilities;
use crate::gcode::{self, SYNC};
use crate::protocol::{self, Msg, Status, StatusParser};
use crate::sim::Sim;
use eframe::egui;
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

pub const SIM_PORT: &str = "SIMULATION";
/// Simulator that presents itself as grblHAL (1024 buffer, native M6).
pub const SIM_HAL_PORT: &str = "SIMULATION grblHAL";
/// Port list entry: grblHAL board over the network (address in SETTING / next to it).
pub const TCP_PORT: &str = "NETWORK (TCP)";
const POLL: Duration = Duration::from_millis(150);
/// Silence after opening the port, while the board restarts: the bootloader
/// of an Arduino Mega hangs if anything is sent to it ("?" included).
/// We wait for the "Grbl ..." greeting; with no greeting after this delay (board that
/// doesn't restart when the port opens), we start anyway.
const BOOT_WAIT: Duration = Duration::from_millis(6000);

pub enum Target {
    Serial(String, u32),
    Sim,
    SimHal,
    /// grblHAL Ethernet / WiFi: "192.168.5.1:23".
    Tcp(String),
}

pub enum Cmd {
    Line(String),
    /// Line sent without echo in the console ($G, $#, $$).
    Hidden(String),
    Realtime(u8),
    /// Synchronization: `Event::Synced(id)` when all moves are finished.
    Sync(u64),
    StartFile { lines: Vec<String>, start: usize, preamble: Vec<String>, tool: u32 },
    ResumeFile,
    AbortFile,
    SetOpts { sb: bool, opt: bool, bd: bool },
    SoftReset,
    Disconnect,
}

#[derive(Clone, Debug)]
pub enum Pause {
    SingleBlock,
    ToolChange { tool: u32, line: usize },
}

pub enum Event {
    Connected(String),
    /// Reply to `$I`: what the controller can do.
    Caps(Capabilities),
    Rx(String),
    Tx(String),
    Status(Status),
    Msg(Msg),
    Setting(u32, f64),
    Synced(u64),
    /// `at`: position (source line, sub-line) of the last finished line.
    Progress { sent: usize, acked: usize, at: Pos },
    /// Impossible line met while machining: feed hold sent, nothing of it was sent.
    Fault { line: usize, msg: String },
    Paused(Pause),
    FileEnd { ok: bool, msg: String },
    Alarm(u32),
    GrblError { code: u32, line: Option<usize>, cmd: String },
    Reset,
    Error(String),
    Disconnected,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Manual,
    Hidden,
    /// Reply to `$I` being read.
    Caps,
    File(Pos),
    Preamble,
    Sync(u64),
    StreamSync,
    EndSync,
}

struct Stream {
    lines: Vec<String>,
    next: usize,
    preamble: VecDeque<String>,
    pending: VecDeque<(Kind, String)>,
    paused: bool,
    waiting: Option<Pause>,
    ending: bool,
    last_t: u32,
    sent: usize,
    /// Expansions of the current source line.
    tr: Translator,
    /// M6 of the current source line: pause once all its lines are sent.
    m6_after: Option<Pause>,
}

impl Stream {
    /// `start` is always a source line: a restart begins at the start of the line,
    /// never in the middle of an expansion. The modal state (active drilling cycle, R, Q,
    /// Z, G98/G99, F) is rebuilt by replaying the previous lines; `pos` is the
    /// machine position (last status report), tracked through the preamble.
    fn new(lines: Vec<String>, start: usize, preamble: Vec<String>, tool: u32, mut tr: Translator, pos: Option<[f64; 3]>) -> Self {
        tr.replay(&lines[..start.min(lines.len())]);
        if let Some(p) = pos {
            tr.set_pos(p);
        }
        tr.replay(&preamble);
        Self {
            lines,
            next: start,
            preamble: preamble.into(),
            pending: VecDeque::new(),
            paused: false,
            waiting: None,
            ending: false,
            last_t: tool,
            sent: start,
            tr,
            m6_after: None,
        }
    }

    /// Fills `pending` with the next line(s) to send.
    /// Error: the next source line is impossible (nothing of it is sent).
    fn prepare(&mut self, sb: bool, opt: bool, bd: bool) -> Result<(), Problem> {
        if !self.pending.is_empty() || self.paused || self.waiting.is_some() {
            return Ok(());
        }
        if let Some(p) = self.preamble.pop_front() {
            self.pending.push_back((Kind::Preamble, p));
            return Ok(());
        }
        while self.pending.is_empty() {
            // a) lines of the current expansion
            if let Some((pos, l)) = self.tr.next_line() {
                self.pending.push_back((Kind::File(pos), l));
                if self.tr.is_idle() && self.m6_after.is_some() {
                    self.pending.push_back((Kind::StreamSync, SYNC.to_string()));
                    self.waiting = self.m6_after.take();
                } else if sb {
                    // SINGLE BLOCK: one line sent (native or emulated) per CYCLE START
                    self.pending.push_back((Kind::StreamSync, SYNC.to_string()));
                    self.waiting = Some(Pause::SingleBlock);
                }
                continue;
            }
            // b) source line reduced to nothing ("M6" alone): pause right away
            if let Some(p) = self.m6_after.take() {
                self.pending.push_back((Kind::StreamSync, SYNC.to_string()));
                self.waiting = Some(p);
                break;
            }
            // c) next source line, translated now
            if self.next >= self.lines.len() {
                break;
            }
            let idx = self.next;
            let mut l = self.lines[idx].clone();
            if l.starts_with('/') {
                if bd {
                    self.next += 1;
                    continue; // BLOCK DELETE active: the line is skipped
                }
                l = l[1..].to_string();
            }
            if l.is_empty() {
                self.next += 1;
                continue;
            }
            let m6 = gcode::has_m(&l, 6.0);
            if m6 {
                l = gcode::remove_m(&l, 6.0);
            }
            if gcode::has_m(&l, 1.0) {
                // GRBL ignores M1: replaced by M0 if OPTION STOP is active
                l = gcode::remove_m(&l, 1.0);
                if opt {
                    l.push_str("M0");
                }
            }
            let e = self.tr.translate(idx, &l)?;
            self.next += 1;
            if let Some(t) = gcode::t_word(&l) {
                self.last_t = t;
            }
            if m6 {
                self.m6_after = Some(Pause::ToolChange { tool: self.last_t, line: idx });
            }
            self.tr.push(e);
        }
        if self.pending.is_empty() && self.next >= self.lines.len() && self.tr.is_idle() && self.waiting.is_none() && !self.ending {
            // Last sync: the end is reported when the machine has really finished.
            self.pending.push_back((Kind::EndSync, SYNC.to_string()));
            self.ending = true;
        }
        Ok(())
    }
}

pub fn spawn(target: Target, ctx: egui::Context) -> (Sender<Cmd>, Receiver<Event>) {
    let (tc, rc) = mpsc::channel();
    let (te, re) = mpsc::channel();
    thread::spawn(move || run(target, rc, te, ctx));
    (tc, re)
}

fn run(target: Target, cmds: Receiver<Cmd>, tx: Sender<Event>, ctx: egui::Context) {
    let emit = |e: Event| {
        let _ = tx.send(e);
        ctx.request_repaint();
    };

    // network: no board restart when opening, no need to wait long
    let boot_wait = if matches!(target, Target::Tcp(_)) { Duration::from_millis(500) } else { BOOT_WAIT };
    let opened: Result<(Box<dyn Transport>, String), String> = match target {
        Target::Sim => Ok((Box::new(Sim::new()) as Box<dyn Transport>, SIM_PORT.to_string())),
        Target::SimHal => Ok((Box::new(Sim::new_hal()) as Box<dyn Transport>, SIM_HAL_PORT.to_string())),
        Target::Serial(n, b) => serialport::new(&n, b)
            .timeout(Duration::from_millis(10))
            .open()
            .map(|p| (Box::new(SerialT(p)) as Box<dyn Transport>, format!("{n} @ {b}")))
            .map_err(|e| format!("Impossible d'ouvrir {n} : {e}")),
        Target::Tcp(a) => TcpT::open(&a).map(|t| (Box::new(t) as Box<dyn Transport>, format!("tcp://{a}"))).map_err(|e| format!("Impossible de joindre {a} : {e}")),
    };
    let (mut port, name) = match opened {
        Ok(v) => v,
        Err(e) => {
            emit(Event::Error(e));
            emit(Event::Disconnected);
            return;
        }
    };
    emit(Event::Connected(name));

    let mut manual: VecDeque<(Kind, String)> = VecDeque::new();
    let mut caps = Capabilities::default();
    // work position from the last status report (mm): starting point for cycle tracking
    let mut last_wpos: Option<[f64; 3]> = None;
    let mut caps_rx = Capabilities::default();
    let mut in_flight: RxWindow<Kind> = RxWindow::new(caps.rx_buffer);
    let mut stream: Option<Stream> = None;
    let (mut sb, mut opt, mut bd) = (false, false, false);
    let mut rxb: Vec<u8> = Vec::new();
    let mut buf = [0u8; 1024];
    let mut parser = StatusParser::new();
    let t0 = Instant::now();
    let mut greeted = false;
    let mut last_poll = Instant::now();
    let mut last_gc = Instant::now();

    macro_rules! out {
        ($d:expr) => {{
            if let Err(e) = port.send($d) {
                emit(Event::Error(format!("Port série : {e}")));
                emit(Event::Disconnected);
                return;
            }
        }};
    }

    let queries = |m: &mut VecDeque<(Kind, String)>| {
        m.push_back((Kind::Caps, "$I".to_string()));
        for q in ["$$", "$#", "$G"] {
            m.push_back((Kind::Hidden, q.to_string()));
        }
    };

    loop {
        // 1) Commands from the interface
        loop {
            match cmds.try_recv() {
                Ok(Cmd::Line(l)) => manual.push_back((Kind::Manual, l)),
                Ok(Cmd::Hidden(l)) => manual.push_back((Kind::Hidden, l)),
                Ok(Cmd::Sync(id)) => manual.push_back((Kind::Sync(id), SYNC.to_string())),
                Ok(Cmd::Realtime(b)) => {
                    if greeted {
                        out!(&[b]); // while the board is starting: nothing is sent
                    }
                }
                Ok(Cmd::SetOpts { sb: a, opt: b, bd: c }) => {
                    sb = a;
                    opt = b;
                    bd = c;
                }
                Ok(Cmd::StartFile { lines, start, preamble, tool }) => {
                    stream = Some(Stream::new(lines, start, preamble, tool, Translator::new(caps.clone()), last_wpos));
                }
                Ok(Cmd::ResumeFile) => {
                    if let Some(s) = stream.as_mut() {
                        s.paused = false;
                    }
                }
                Ok(Cmd::AbortFile) => {
                    if stream.take().is_some() {
                        emit(Event::FileEnd { ok: false, msg: "Programme annulé.".into() });
                    }
                }
                Ok(Cmd::SoftReset) => {
                    out!(&[protocol::rt::SOFT_RESET]);
                    manual.clear();
                    in_flight.clear();
                    if stream.take().is_some() {
                        emit(Event::FileEnd { ok: false, msg: "Programme arrêté (RESET).".into() });
                    }
                }
                Ok(Cmd::Disconnect) | Err(TryRecvError::Disconnected) => {
                    emit(Event::Disconnected);
                    return;
                }
                Err(TryRecvError::Empty) => break,
            }
        }

        // 2) Prepare the program lines (translated when they are sent)
        if let Some(s) = stream.as_mut() {
            if let Err(p) = s.prepare(sb, opt, bd) {
                // Safety net: impossible line while machining → stop BEFORE sending it
                out!(&[protocol::rt::FEED_HOLD]);
                emit(Event::Fault { line: p.line, msg: p.reason.clone() });
                stream = None;
                emit(Event::FileEnd { ok: false, msg: format!("Programme arrêté avant la ligne {} : {}", p.line + 1, p.reason) });
            }
        }

        // 3) Fill the GRBL buffer (not while the board is starting)
        while greeted {
            let from_manual = !manual.is_empty();
            let front = if from_manual {
                manual.front().cloned()
            } else {
                stream.as_ref().and_then(|s| s.pending.front().cloned())
            };
            let Some((kind, line)) = front else { break };
            let n = line.len() + 1;
            if in_flight.too_long(n) {
                emit(Event::Error(format!("Ligne trop longue ignorée : {line}")));
                if from_manual {
                    manual.pop_front();
                } else if let Some(s) = stream.as_mut() {
                    s.pending.pop_front();
                }
                continue;
            }
            if !in_flight.fits(n) {
                break;
            }
            if from_manual {
                manual.pop_front();
            } else if let Some(s) = stream.as_mut() {
                s.pending.pop_front();
                if let Kind::File(p) = kind {
                    s.sent = p.source;
                }
            }
            out!(format!("{line}\n").as_bytes());
            in_flight.push(kind, n);
            if kind == Kind::Manual {
                emit(Event::Tx(line));
            }
        }

        // 4) Read the replies
        match port.recv(&mut buf) {
            Ok(n) => rxb.extend_from_slice(&buf[..n]),
            Err(e) => {
                emit(Event::Error(format!("Port série : {e}")));
                emit(Event::Disconnected);
                return;
            }
        }

        while let Some(pos) = rxb.iter().position(|&b| b == b'\n') {
            let raw: Vec<u8> = rxb.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&raw).trim().to_string();
            if line.is_empty() {
                continue;
            }
            let front_hidden = matches!(in_flight.front(), Some(Kind::Hidden | Kind::Caps));

            if line.starts_with('<') {
                if let Some(st) = parser.parse(&line) {
                    last_wpos = Some(st.wpos);
                    emit(Event::Status(st));
                }
            } else if line == "ok" || line.starts_with("error:") {
                let code = line.strip_prefix("error:").and_then(|c| c.trim().parse::<u32>().ok());
                match in_flight.pop() {
                    Some(Kind::Caps) => {
                        // end of $I (or "error" from a board that doesn't know it: safe defaults)
                        caps = std::mem::take(&mut caps_rx);
                        in_flight.set_size(caps.rx_buffer);
                        emit(Event::Caps(caps.clone()));
                    }
                    Some(Kind::File(p)) => {
                        let i = p.source;
                        let mut cmd = String::new();
                        if let Some(s) = stream.as_ref() {
                            cmd = s.lines.get(i).cloned().unwrap_or_default();
                            emit(Event::Progress { sent: s.sent, acked: i, at: p });
                        }
                        if let Some(c) = code {
                            emit(Event::GrblError { code: c, line: Some(i), cmd });
                            if stream.take().is_some() {
                                emit(Event::FileEnd { ok: false, msg: format!("Programme arrêté : error:{c} à la ligne {}", i + 1) });
                            }
                        }
                    }
                    Some(Kind::Sync(id)) => emit(Event::Synced(id)),
                    Some(Kind::StreamSync) => {
                        if let Some(s) = stream.as_mut() {
                            if let Some(p) = s.waiting.take() {
                                s.paused = true;
                                emit(Event::Paused(p));
                            }
                        }
                    }
                    Some(Kind::EndSync) => {
                        if stream.take().is_some() {
                            emit(Event::FileEnd { ok: true, msg: "Fin du programme.".into() });
                        }
                    }
                    Some(Kind::Hidden) => {}
                    Some(Kind::Manual) => match code {
                        Some(c) => emit(Event::GrblError { code: c, line: None, cmd: String::new() }),
                        None => emit(Event::Rx(line.clone())),
                    },
                    Some(Kind::Preamble) | None => {
                        if let Some(c) = code {
                            emit(Event::GrblError { code: c, line: None, cmd: String::new() });
                            if stream.take().is_some() {
                                emit(Event::FileEnd { ok: false, msg: format!("Reprise arrêtée : error:{c} dans le préambule") });
                            }
                        }
                    }
                }
            } else if line.starts_with('[') {
                if matches!(in_flight.front(), Some(Kind::Caps)) {
                    caps_rx.feed(&line);
                }
                if let Some(m) = protocol::parse_bracket(&line) {
                    emit(Event::Msg(m));
                }
                if !front_hidden {
                    emit(Event::Rx(line));
                }
            } else if line.starts_with('$') && line.contains('=') {
                if let Some((k, v)) = line[1..].split_once('=') {
                    if let (Ok(k), Ok(v)) = (k.parse::<u32>(), v.trim().parse::<f64>()) {
                        emit(Event::Setting(k, v));
                    }
                }
                if !front_hidden {
                    emit(Event::Rx(line));
                }
            } else if line.starts_with("ALARM:") {
                let n = line[6..].trim().parse().unwrap_or(0);
                emit(Event::Alarm(n));
                emit(Event::Rx(line.clone()));
                if stream.take().is_some() {
                    emit(Event::FileEnd { ok: false, msg: format!("Programme arrêté : {line}") });
                }
            } else if line.starts_with("Grbl") {
                // Startup or reset: the GRBL buffer is empty.
                in_flight.clear();
                manual.clear();
                caps_rx = Capabilities::default();
                greeted = true;
                if stream.take().is_some() {
                    emit(Event::FileEnd { ok: false, msg: "Programme arrêté : GRBL a redémarré.".into() });
                }
                emit(Event::Reset);
                emit(Event::Rx(line));
                queries(&mut manual);
            } else {
                emit(Event::Rx(line));
            }
        }

        // 5) Periodic queries
        if greeted && last_poll.elapsed() >= POLL {
            out!(b"?");
            last_poll = Instant::now();
        }
        if !greeted && t0.elapsed() > boot_wait {
            greeted = true; // board that doesn't restart when the port opens
            queries(&mut manual);
        }
        let hidden_busy = in_flight.kinds().any(|k| matches!(k, Kind::Hidden | Kind::Caps)) || manual.iter().any(|(k, _)| matches!(k, Kind::Hidden | Kind::Caps));
        if greeted && !hidden_busy && last_gc.elapsed() >= Duration::from_secs(1) {
            manual.push_back((Kind::Hidden, "$G".to_string()));
            last_gc = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::translate::{Emu, Feature, Mode, FEATURES};

    /// Test emulation: M100 → 3 lines.
    static TEST_FEATURES: &[Feature] = &[Feature {
        code: "M100",
        description: ("test", "test"),
        matches: |w| w.iter().any(|(c, v)| *c == 'M' && *v == 100.0),
        consumes: |c, v| c == 'M' && v == 1000,
        native: |_| false,
        requires: ("", ""),
        emulate: Emu::Lines(|_| vec!["G0Z5".into(), "G1X1F100".into(), "G1X2".into()]),
    }];

    fn stream(lines: &[&str], start: usize, features: &'static [Feature]) -> Stream {
        let lines = lines.iter().map(|s| s.to_string()).collect();
        Stream::new(lines, start, vec![], 0, Translator::with_features(Capabilities::default(), features), None)
    }

    /// Everything `prepare` produces, without pauses (as if every pause were resumed).
    fn drain(s: &mut Stream, sb: bool) -> Vec<(Kind, String)> {
        let mut out = vec![];
        for _ in 0..100 {
            s.prepare(sb, false, false).unwrap();
            if s.pending.is_empty() {
                break;
            }
            out.extend(s.pending.drain(..));
            s.waiting = None;
            if s.ending {
                break;
            }
        }
        out
    }

    fn files(v: &[(Kind, String)]) -> Vec<(usize, usize, usize)> {
        v.iter()
            .filter_map(|(k, _)| match k {
                Kind::File(p) => Some((p.source, p.sub, p.of)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn index_pendant_une_expansion() {
        let mut s = stream(&["G0X0", "M100", "G1X5"], 0, TEST_FEATURES);
        let v = drain(&mut s, false);
        assert_eq!(files(&v), vec![(0, 0, 1), (1, 0, 3), (1, 1, 3), (1, 2, 3), (2, 0, 1)]);
        let sent: Vec<&str> = v.iter().filter(|(k, _)| matches!(k, Kind::File(_))).map(|(_, l)| l.as_str()).collect();
        assert_eq!(sent, vec!["G0X0", "G0Z5", "G1X1F100", "G1X2", "G1X5"]);
        assert!(v.iter().any(|(k, _)| *k == Kind::EndSync));
        let modes: Vec<Mode> = v.iter().filter_map(|(k, _)| if let Kind::File(p) = k { Some(p.mode) } else { None }).collect();
        assert_eq!(modes[1], Mode::Emulated);
        assert_eq!(modes[0], Mode::Native);
    }

    #[test]
    fn single_block_dans_une_expansion() {
        let mut s = stream(&["M100", "G0X1"], 0, TEST_FEATURES);
        // each CYCLE START: a single line sent, then a sync and a pause
        let mut steps = vec![];
        for _ in 0..4 {
            s.prepare(true, false, false).unwrap();
            let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
            assert_eq!(v.len(), 2, "{v:?}");
            assert!(matches!(v[1].0, Kind::StreamSync));
            assert!(matches!(s.waiting, Some(Pause::SingleBlock)));
            steps.push(files(&v)[0]);
            s.waiting = None; // CYCLE START
        }
        assert_eq!(steps, vec![(0, 0, 3), (0, 1, 3), (0, 2, 3), (1, 0, 1)]);
    }

    #[test]
    fn reprise_au_debut_de_la_ligne_source() {
        // the restart gives a source line: the expansion restarts at its 1st sub-line
        let mut s = stream(&["G0X0", "M100", "G1X5"], 1, TEST_FEATURES);
        let v = drain(&mut s, false);
        assert_eq!(files(&v)[0], (1, 0, 3));
        assert_eq!(files(&v).len(), 4);
    }

    #[test]
    fn filet_ligne_impossible() {
        let mut s = stream(&["G0X0", "G76X-10Z-20P1.5K0.9", "G0X1"], 0, FEATURES);
        s.prepare(false, false, false).unwrap();
        let first: Vec<(Kind, String)> = s.pending.drain(..).collect();
        assert_eq!(files(&first), vec![(0, 0, 1)]);
        // the G76 line is rejected before it is put in the send queue
        let e = s.prepare(false, false, false).unwrap_err();
        assert_eq!(e.line, 1);
        assert!(s.pending.is_empty());
    }

    #[test]
    fn single_block_g83_emule() {
        // GRBL 1.1: G83 emulated; one CYCLE START = one generated line
        let mut s = stream(&["G21G90G17", "G0X0Y0Z10", "G83X10Y0Z-5R2Q3F100"], 2, FEATURES);
        let mut sent = vec![];
        for _ in 0..50 {
            s.prepare(true, false, false).unwrap();
            let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
            if v.iter().any(|(k, _)| *k == Kind::EndSync) {
                break;
            }
            assert_eq!(v.len(), 2, "une ligne puis la pause : {v:?}");
            assert!(matches!(s.waiting, Some(Pause::SingleBlock)));
            if let (Kind::File(p), l) = &v[0] {
                assert_eq!((p.source, p.mode), (2, Mode::Emulated));
                sent.push((p.sub, l.clone()));
            }
            s.waiting = None; // CYCLE START
        }
        assert_eq!(sent.len(), 10);
        assert_eq!(sent[0], (0, "G0X10Y0".to_string()));
        assert_eq!(sent.iter().map(|x| x.0).collect::<Vec<_>>(), (0..10).collect::<Vec<_>>());
    }

    #[test]
    fn m6_apres_l_expansion() {
        let mut s = stream(&["T2M6", "G0X1"], 0, FEATURES);
        s.prepare(false, false, false).unwrap();
        let v: Vec<(Kind, String)> = s.pending.drain(..).collect();
        assert_eq!(v[0].1, "T2");
        assert!(matches!(v[1].0, Kind::StreamSync));
        assert!(matches!(s.waiting, Some(Pause::ToolChange { tool: 2, line: 0 })));
    }
}
