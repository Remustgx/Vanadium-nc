//! Fil de communication : port série ou simulateur.
//! Gère le tampon de 128 octets de GRBL (« character counting »), l'envoi
//! de programme avec SINGLE BLOCK, OPTION STOP (M01), BLOCK DELETE (/)
//! et l'arrêt au M6 pour le changement d'outil.

use crate::gcode::{self, SYNC};
use crate::protocol::{self, Msg, Status, StatusParser};
use crate::sim::Sim;
use eframe::egui;
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

pub const SIM_PORT: &str = "SIMULATION";
const RX_BUFFER: usize = 127;
const POLL: Duration = Duration::from_millis(150);

pub trait Transport: Send {
    fn send(&mut self, d: &[u8]) -> io::Result<()>;
    fn recv(&mut self, b: &mut [u8]) -> io::Result<usize>;
}

struct SerialT(Box<dyn serialport::SerialPort>);

impl Transport for SerialT {
    fn send(&mut self, d: &[u8]) -> io::Result<()> {
        self.0.write_all(d)
    }
    fn recv(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self.0.read(b) {
            Err(e) if e.kind() == io::ErrorKind::TimedOut => Ok(0),
            r => r,
        }
    }
}

pub enum Target {
    Serial(String, u32),
    Sim,
}

pub enum Cmd {
    Line(String),
    /// Ligne envoyée sans écho dans la console ($G, $#, $$).
    Hidden(String),
    Realtime(u8),
    /// Synchronisation : `Event::Synced(id)` quand tous les mouvements sont finis.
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
    Rx(String),
    Tx(String),
    Status(Status),
    Msg(Msg),
    Setting(u32, f64),
    Synced(u64),
    Progress { sent: usize, acked: usize },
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
    File(usize),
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

    let opened: Result<(Box<dyn Transport>, String), String> = match target {
        Target::Sim => Ok((Box::new(Sim::new()) as Box<dyn Transport>, SIM_PORT.to_string())),
        Target::Serial(n, b) => serialport::new(&n, b)
            .timeout(Duration::from_millis(10))
            .open()
            .map(|p| (Box::new(SerialT(p)) as Box<dyn Transport>, format!("{n} @ {b}")))
            .map_err(|e| format!("Impossible d'ouvrir {n} : {e}")),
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
    let mut in_flight: VecDeque<(Kind, usize)> = VecDeque::new();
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
        for q in ["$$", "$#", "$G"] {
            m.push_back((Kind::Hidden, q.to_string()));
        }
    };

    loop {
        // 1) Commandes de l'interface
        loop {
            match cmds.try_recv() {
                Ok(Cmd::Line(l)) => manual.push_back((Kind::Manual, l)),
                Ok(Cmd::Hidden(l)) => manual.push_back((Kind::Hidden, l)),
                Ok(Cmd::Sync(id)) => manual.push_back((Kind::Sync(id), SYNC.to_string())),
                Ok(Cmd::Realtime(b)) => out!(&[b]),
                Ok(Cmd::SetOpts { sb: a, opt: b, bd: c }) => {
                    sb = a;
                    opt = b;
                    bd = c;
                }
                Ok(Cmd::StartFile { lines, start, preamble, tool }) => {
                    stream = Some(Stream {
                        lines,
                        next: start,
                        preamble: preamble.into(),
                        pending: VecDeque::new(),
                        paused: false,
                        waiting: None,
                        ending: false,
                        last_t: tool,
                        sent: start,
                    });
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

        // 2) Préparer les lignes du programme
        if let Some(s) = stream.as_mut() {
            if s.pending.is_empty() && !s.paused && s.waiting.is_none() {
                if let Some(p) = s.preamble.pop_front() {
                    s.pending.push_back((Kind::Preamble, p));
                } else {
                    while s.pending.is_empty() && s.next < s.lines.len() {
                        let idx = s.next;
                        s.next += 1;
                        let mut l = s.lines[idx].clone();
                        if l.starts_with('/') {
                            if bd {
                                continue; // BLOCK DELETE actif : on saute la ligne
                            }
                            l = l[1..].to_string();
                        }
                        if l.is_empty() {
                            continue;
                        }
                        if let Some(t) = gcode::t_word(&l) {
                            s.last_t = t;
                        }
                        let m6 = gcode::has_m(&l, 6.0);
                        if m6 {
                            l = gcode::remove_m(&l, 6.0);
                        }
                        if gcode::has_m(&l, 1.0) {
                            // GRBL ignore M1 : on le remplace par M0 si OPTION STOP est actif
                            l = gcode::remove_m(&l, 1.0);
                            if opt {
                                l.push_str("M0");
                            }
                        }
                        let has = !l.is_empty();
                        if has {
                            s.pending.push_back((Kind::File(idx), l));
                        }
                        if m6 {
                            s.pending.push_back((Kind::StreamSync, SYNC.to_string()));
                            s.waiting = Some(Pause::ToolChange { tool: s.last_t, line: idx });
                        } else if sb && has {
                            s.pending.push_back((Kind::StreamSync, SYNC.to_string()));
                            s.waiting = Some(Pause::SingleBlock);
                        }
                    }
                    if s.pending.is_empty() && s.next >= s.lines.len() && !s.ending {
                        // Dernière synchro : la fin est annoncée quand la machine a vraiment fini.
                        s.pending.push_back((Kind::EndSync, SYNC.to_string()));
                        s.ending = true;
                    }
                }
            }
        }

        // 3) Remplir le tampon de GRBL
        loop {
            let used: usize = in_flight.iter().map(|(_, n)| *n).sum();
            let from_manual = !manual.is_empty();
            let front = if from_manual {
                manual.front().cloned()
            } else {
                stream.as_ref().and_then(|s| s.pending.front().cloned())
            };
            let Some((kind, line)) = front else { break };
            let n = line.len() + 1;
            if n > RX_BUFFER {
                emit(Event::Error(format!("Ligne trop longue ignorée : {line}")));
                if from_manual {
                    manual.pop_front();
                } else if let Some(s) = stream.as_mut() {
                    s.pending.pop_front();
                }
                continue;
            }
            if used + n > RX_BUFFER {
                break;
            }
            if from_manual {
                manual.pop_front();
            } else if let Some(s) = stream.as_mut() {
                s.pending.pop_front();
                if let Kind::File(i) = kind {
                    s.sent = i;
                }
            }
            out!(format!("{line}\n").as_bytes());
            in_flight.push_back((kind, n));
            if kind == Kind::Manual {
                emit(Event::Tx(line));
            }
        }

        // 4) Lire les réponses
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
            let front_hidden = matches!(in_flight.front(), Some((Kind::Hidden, _)));

            if line.starts_with('<') {
                if let Some(st) = parser.parse(&line) {
                    emit(Event::Status(st));
                }
            } else if line == "ok" || line.starts_with("error:") {
                let code = line.strip_prefix("error:").and_then(|c| c.trim().parse::<u32>().ok());
                match in_flight.pop_front().map(|x| x.0) {
                    Some(Kind::File(i)) => {
                        let mut cmd = String::new();
                        if let Some(s) = stream.as_ref() {
                            cmd = s.lines.get(i).cloned().unwrap_or_default();
                            emit(Event::Progress { sent: s.sent, acked: i });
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
                // Démarrage ou reset : le tampon de GRBL est vide.
                in_flight.clear();
                manual.clear();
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

        // 5) Interrogations périodiques
        if last_poll.elapsed() >= POLL {
            out!(b"?");
            last_poll = Instant::now();
        }
        if !greeted && t0.elapsed() > Duration::from_millis(2500) {
            greeted = true; // carte qui ne redémarre pas à l'ouverture
            queries(&mut manual);
        }
        let hidden_busy = in_flight.iter().any(|(k, _)| *k == Kind::Hidden) || manual.iter().any(|(k, _)| *k == Kind::Hidden);
        if greeted && !hidden_busy && last_gc.elapsed() >= Duration::from_secs(1) {
            manual.push_back((Kind::Hidden, "$G".to_string()));
            last_gc = Instant::now();
        }
    }
}
