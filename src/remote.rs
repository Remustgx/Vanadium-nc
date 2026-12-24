//! Remote screen (#115): a small local web server, the page of the phone or tablet, and the
//! watch that stops the machine when the communication is lost.
//! What stops the machine never goes through the interface: it works with a frozen or
//! minimized window.

use crate::link::Cmd;
use crate::protocol::rt;
use eframe::egui;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("remote.html");
/// First port tried, then the next ones.
pub const PORT: u16 = 8090;
/// No news of the remote for this long: what it started is stopped.
pub const LOST: Duration = Duration::from_millis(1500);
/// Same for a held jog key, renewed by the page while the finger is down.
pub const JOG_LOST: Duration = Duration::from_millis(500);
/// A command the interface could not run in time is dropped, never run late.
pub const STALE: Duration = Duration::from_millis(700);
/// Stop asked again at this pace until the board shows it.
const AGAIN: Duration = Duration::from_millis(250);
/// Still moving after this: RESET.
const LAST_RESORT: Duration = Duration::from_secs(3);
const MAX_BODY: usize = 64 * 1024;
const MAX_CONN: usize = 16;
const MAX_BAD: u32 = 5;
const LOCKED: Duration = Duration::from_secs(60);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // a panic elsewhere must not take the stop away
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Last machine state reported by the board, written by the thread that talks to it.
#[derive(Default)]
pub struct Board(Mutex<String>);

impl Board {
    pub fn set(&self, s: &str) {
        let mut g = lock(&self.0);
        if *g != s {
            *g = s.to_string();
        }
    }
    fn get(&self) -> String {
        lock(&self.0).clone()
    }
}

/// What the remote started and has not finished: when.
#[derive(Default, Clone, Copy)]
pub struct Arm {
    pub run: Option<Instant>,
    pub jog: Option<Instant>,
    pub home: Option<Instant>,
    /// Spindle or coolant.
    pub spin: Option<Instant>,
}

impl Arm {
    fn any(&self) -> bool {
        self.run.is_some() || self.jog.is_some() || self.home.is_some() || self.spin.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stopped {
    /// Jog cancelled.
    Jog,
    /// FEED HOLD: the position is kept.
    Hold,
    /// RESET: homing and the tool changer ignore FEED HOLD; spindle alone.
    Reset,
}

struct Stop {
    kind: Stopped,
    first: Instant,
    last: Instant,
    /// Jog with the spindle on: RESET once the jog is stopped.
    then_reset: bool,
}

struct Owner {
    token: String,
    ip: IpAddr,
    beat: Instant,
}

/// A command for the interface.
pub struct Req {
    at: Instant,
    p: Vec<(String, String)>,
}

impl Req {
    pub fn get(&self, k: &str) -> &str {
        param(&self.p, k)
    }
    pub fn stale(&self) -> bool {
        self.at.elapsed() > STALE
    }
}

fn param<'a>(p: &'a [(String, String)], k: &str) -> &'a str {
    p.iter().find(|(a, _)| a == k).map_or("", |(_, v)| v)
}

#[derive(Default)]
pub struct Inner {
    tx: Option<Sender<Cmd>>,
    owner: Option<Owner>,
    code: String,
    bad: u32,
    locked: Option<Instant>,
    pub queue: VecDeque<Req>,
    /// Jog key held on the page: its number, last renewal.
    held: Option<(u64, Instant)>,
    pub arm: Arm,
    stop: Option<Stop>,
    /// Communication lost: what was done, for the message.
    pub lost: Option<Stopped>,
    snap: String,
    snap_at: Option<Instant>,
    /// Tool changer moving: FEED HOLD would leave it half way (the interface refuses it too).
    pub no_hold: bool,
}

impl Inner {
    fn send(&self, c: Cmd) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(c);
        }
    }

    fn act(&self, k: Stopped) {
        self.send(match k {
            Stopped::Jog => Cmd::JogStop,
            Stopped::Hold => Cmd::Realtime(rt::FEED_HOLD),
            Stopped::Reset => Cmd::SoftReset,
        });
    }

    fn begin(&mut self, kind: Stopped, then_reset: bool, now: Instant) {
        self.act(kind);
        self.stop = Some(Stop {
            kind,
            first: now,
            last: now,
            then_reset,
        });
    }

    pub fn holds(&self, id: u64) -> bool {
        self.held.is_some_and(|h| h.0 == id)
    }

    /// Finger lifted, or the key no longer renewed.
    fn jog_release(&mut self, now: Instant) {
        self.held = None;
        self.queue.retain(|r| r.get("c") != "jogstart");
        self.begin(Stopped::Jog, false, now);
    }

    fn snap_age(&self) -> Duration {
        self.snap_at.map_or(Duration::MAX, |t| t.elapsed())
    }

    /// The watch, every 20 ms.
    fn tick(&mut self, state: &str, now: Instant) {
        if let Some((_, t)) = self.held {
            if now.saturating_duration_since(t) > JOG_LOST {
                self.jog_release(now);
                self.lost = Some(Stopped::Jog);
            }
        }
        let quiet = self
            .owner
            .as_ref()
            .is_none_or(|o| now.saturating_duration_since(o.beat) > LOST);
        if quiet {
            self.queue.clear();
            if self.arm.any() {
                let a = std::mem::take(&mut self.arm);
                self.held = None;
                let kind = if a.home.is_some() || (a.run.is_some() && self.no_hold) {
                    Stopped::Reset
                } else if a.run.is_some() {
                    Stopped::Hold
                } else if a.jog.is_some() {
                    Stopped::Jog
                } else {
                    Stopped::Reset
                };
                self.begin(kind, kind == Stopped::Jog && a.spin.is_some(), now);
                self.lost = Some(kind);
            }
        }
        let Some(s) = &mut self.stop else { return };
        let since = now.saturating_duration_since(s.first);
        let moving = ["Run", "Jog", "Home"].iter().any(|m| state.starts_with(m));
        let done = match s.kind {
            Stopped::Jog => state != "Jog" && since > Duration::from_millis(400),
            Stopped::Hold => {
                ["Hold", "Door", "Alarm", "Sleep"]
                    .iter()
                    .any(|m| state.starts_with(m))
                    || !moving && since > Duration::from_secs(1)
            }
            Stopped::Reset => true,
        };
        if done {
            let reset = s.then_reset;
            self.stop = None;
            if reset {
                self.act(Stopped::Reset);
            }
        } else if now.saturating_duration_since(s.last) > AGAIN {
            s.last = now;
            let kind = s.kind;
            if since > LAST_RESORT {
                self.stop = None;
                self.act(Stopped::Reset);
            } else {
                self.act(kind);
            }
        }
    }
}

/// Shared by the interface, the server and the watch.
#[derive(Default)]
pub struct Shared {
    m: Mutex<Inner>,
    pub board: Arc<Board>,
}

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        lock(&self.m)
    }

    /// New connection to a board.
    pub fn connected(&self, tx: Sender<Cmd>) {
        let _ = tx.send(Cmd::Watch(self.board.clone()));
        let mut g = self.lock();
        g.tx = Some(tx);
        g.arm = Arm::default();
        g.stop = None;
    }

    /// The operator at the machine takes over: losing the remote stops nothing any more.
    pub fn local_takes_over(&self) {
        self.lock().arm = Arm::default();
    }

    pub fn publish(&self, snap: String) {
        let mut g = self.lock();
        g.snap = snap;
        g.snap_at = Some(Instant::now());
    }

    /// Address of the remote in command.
    pub fn who(&self) -> Option<IpAddr> {
        let g = self.lock();
        g.owner
            .as_ref()
            .filter(|o| o.beat.elapsed() < LOST)
            .map(|o| o.ip)
    }

    pub fn code(&self) -> String {
        self.lock().code.clone()
    }

    /// Remote sent away: a new code, what it started stops.
    pub fn kick(&self) {
        let mut g = self.lock();
        g.owner = None;
        g.code = new_code();
    }
}

fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    // keys drawn by the system for the hash tables: no other source in std
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
}

fn new_code() -> String {
    format!("{:06}", random() % 1_000_000)
}

/// Text in quotes for JSON.
pub fn js(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push(' '),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

pub struct Server {
    pub shared: Arc<Shared>,
    pub port: u16,
    off: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) {
        // the watch stops what the remote started before it ends
        self.shared.kick();
        self.off.store(true, SeqCst);
    }
}

impl Server {
    pub fn start(shared: Arc<Shared>, ctx: egui::Context) -> std::io::Result<Server> {
        let mut l = Err(std::io::ErrorKind::AddrInUse.into());
        for p in PORT..PORT + 10 {
            l = TcpListener::bind(("0.0.0.0", p));
            if l.is_ok() {
                break;
            }
        }
        Self::on(l?, shared, ctx)
    }

    pub fn on(l: TcpListener, shared: Arc<Shared>, ctx: egui::Context) -> std::io::Result<Server> {
        let port = l.local_addr()?.port();
        l.set_nonblocking(true)?;
        let off = Arc::new(AtomicBool::new(false));
        {
            let mut g = shared.lock();
            g.code = new_code();
            (g.owner, g.bad, g.locked) = (None, 0, None);
        }
        let (s, o) = (shared.clone(), off.clone());
        std::thread::spawn(move || loop {
            {
                let state = s.board.get();
                let mut g = s.lock();
                g.tick(&state, Instant::now());
                if o.load(SeqCst) && g.stop.is_none() && !g.arm.any() {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        });
        let (s, o) = (shared.clone(), off.clone());
        std::thread::spawn(move || {
            let n = Arc::new(AtomicUsize::new(0));
            while !o.load(SeqCst) {
                match l.accept() {
                    Ok((c, from)) if n.load(SeqCst) < MAX_CONN && local(from.ip()) => {
                        n.fetch_add(1, SeqCst);
                        let (s, o, n, ctx) = (s.clone(), o.clone(), n.clone(), ctx.clone());
                        std::thread::spawn(move || {
                            let _ = serve(c, from, &s, &o, &ctx);
                            n.fetch_sub(1, SeqCst);
                        });
                    }
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Ok(Server { shared, port, off })
    }

    /// Address to type on the phone.
    pub fn url(&self) -> Option<String> {
        // nothing is sent: only asks the system which network card it would use
        let s = UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect("192.168.0.1:9").ok()?;
        let ip = s.local_addr().ok()?.ip();
        (!ip.is_loopback() && !ip.is_unspecified()).then(|| format!("http://{ip}:{}", self.port))
    }
}

/// Address for the QR code. The code comes after `#`: the browser keeps that part for the
/// page and never sends it on the network.
pub fn qr_link(url: &str, code: &str) -> String {
    format!("{url}/#{code}")
}

/// Only the network of the shop.
fn local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
        IpAddr::V6(v) => v.is_loopback(),
    }
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                o.push((h * 16 + l) as u8);
                i += 2;
            }
            (b'+', _, _) => o.push(b' '),
            (c, _, _) => o.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

fn form(s: &str) -> Vec<(String, String)> {
    s.split('&')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect()
}

fn reply(c: &mut TcpStream, code: &str, kind: &str, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n\
         Referrer-Policy: no-referrer\r\n\r\n",
        body.len()
    );
    c.write_all(&[head.as_bytes(), body.as_bytes()].concat())
}

fn serve(
    mut c: TcpStream,
    from: SocketAddr,
    s: &Shared,
    off: &AtomicBool,
    ctx: &egui::Context,
) -> std::io::Result<()> {
    c.set_nonblocking(false)?;
    c.set_nodelay(true)?;
    c.set_read_timeout(Some(Duration::from_secs(3)))?;
    c.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut r = BufReader::new(c.try_clone()?);
    loop {
        let (mut first, mut len, mut token) = (String::new(), 0usize, String::new());
        // headers: 8 KB at most
        let mut head = (&mut r).take(8192);
        if head.read_line(&mut first)? == 0 {
            return Ok(());
        }
        loop {
            let mut l = String::new();
            if head.read_line(&mut l)? == 0 {
                return Ok(());
            }
            let l = l.trim_end();
            if l.is_empty() {
                break;
            }
            if let Some((k, v)) = l.split_once(':') {
                match k.to_ascii_lowercase().as_str() {
                    "content-length" => len = v.trim().parse().unwrap_or(usize::MAX),
                    "x-token" => token = v.trim().to_string(),
                    _ => {}
                }
            }
        }
        if len > MAX_BODY {
            return reply(&mut c, "413 Payload Too Large", "text/plain", "");
        }
        let mut body = vec![0; len];
        r.read_exact(&mut body)?;
        if off.load(SeqCst) {
            return Ok(());
        }
        let p = form(&String::from_utf8_lossy(&body));
        let mut w = first.split_whitespace();
        match (w.next().unwrap_or(""), w.next().unwrap_or("")) {
            ("GET", "/") => reply(&mut c, "200 OK", "text/html", PAGE)?,
            ("POST", "/login") => {
                let (code, text) = login(s, param(&p, "code"), from.ip());
                reply(&mut c, code, "text/plain", &text)?;
            }
            ("POST", path @ ("/hb" | "/cmd" | "/bye")) => {
                let (code, text) = order(s, path, &token, p, ctx);
                reply(&mut c, code, "application/json", &text)?;
            }
            _ => reply(&mut c, "404 Not Found", "text/plain", "")?,
        }
    }
}

const OK: &str = "200 OK";
const REFUSED: &str = "403 Forbidden";
const BUSY: &str = "409 Conflict";

fn login(s: &Shared, code: &str, ip: IpAddr) -> (&'static str, String) {
    let mut g = s.lock();
    if g.locked.is_some_and(|t| t.elapsed() < LOCKED) {
        return (
            REFUSED,
            t!(
                "Trop d'essais : attends une minute.",
                "Too many tries: wait a minute."
            ),
        );
    }
    if g.code.is_empty() || code.trim() != g.code {
        g.bad += 1;
        if g.bad >= MAX_BAD {
            (g.bad, g.locked) = (0, Some(Instant::now()));
        }
        return (REFUSED, t!("Code refusé.", "Wrong code."));
    }
    // one remote at a time
    if g.owner.as_ref().is_some_and(|o| o.beat.elapsed() < LOST) {
        return (
            BUSY,
            t!(
                "Un autre appareil commande déjà la machine.",
                "Another device already controls the machine."
            ),
        );
    }
    g.bad = 0;
    let token = format!("{:016x}{:016x}", random(), random());
    g.owner = Some(Owner {
        token: token.clone(),
        ip,
        beat: Instant::now(),
    });
    (OK, token)
}

fn order(
    s: &Shared,
    path: &str,
    token: &str,
    p: Vec<(String, String)>,
    ctx: &egui::Context,
) -> (&'static str, String) {
    let now = Instant::now();
    let mut g = s.lock();
    match &mut g.owner {
        Some(o) if o.token == token => o.beat = now,
        _ => return ("401 Unauthorized", "{}".into()),
    }
    let id = param(&p, "id").parse::<u64>().ok();
    match (path, param(&p, "c")) {
        ("/bye", _) => g.owner = None,
        ("/hb", _) => {
            if let (Some(h), Some(id)) = (&mut g.held, id) {
                if h.0 == id {
                    h.1 = now;
                }
            }
            let age = g.snap_age().as_millis().min(99_999);
            let snap = if g.snap.is_empty() { "null" } else { &g.snap };
            return (OK, format!("{{\"age\":{age},\"s\":{snap}}}"));
        }
        // stops: straight to the board
        (_, "hold") if !g.no_hold => g.act(Stopped::Hold),
        (_, "jogstop") => g.jog_release(now),
        (_, "reset") if g.snap_age() > STALE => g.act(Stopped::Reset),
        (_, c) => {
            if c != "reset" && (g.snap_age() > STALE || g.queue.len() > 20) {
                return ("503 Service Unavailable", "{}".into());
            }
            if c == "jogstart" {
                let Some(id) = id else {
                    return ("400 Bad Request", "{}".into());
                };
                g.held = Some((id, now));
            }
            g.queue.push_back(Req { at: now, p });
            drop(g);
            ctx.request_repaint();
        }
    }
    (OK, "{}".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver};

    fn armed(arm: Arm) -> (Inner, Receiver<Cmd>, Instant) {
        let (tx, rx) = channel();
        let now = Instant::now();
        let g = Inner {
            tx: Some(tx),
            arm,
            owner: Some(Owner {
                token: "t".into(),
                ip: IpAddr::from([127, 0, 0, 1]),
                beat: now,
            }),
            ..Default::default()
        };
        (g, rx, now)
    }

    fn sent(rx: &Receiver<Cmd>) -> String {
        rx.try_iter()
            .map(|c| match c {
                Cmd::JogStop => 'J',
                Cmd::Realtime(rt::FEED_HOLD) => 'H',
                Cmd::SoftReset => 'R',
                _ => '?',
            })
            .collect()
    }

    /// Communication lost: what stops the machine depends on what the remote started.
    #[test]
    fn perte_de_communication_arrete() {
        let t = Some(Instant::now());
        let d = Arm::default();
        for (arm, state, want) in [
            (Arm { run: t, ..d }, "Run", "H"),
            (Arm { jog: t, ..d }, "Jog", "J"),
            (Arm { home: t, ..d }, "Home", "R"),
            (Arm { spin: t, ..d }, "Idle", "R"),
            (
                Arm {
                    run: t,
                    spin: t,
                    ..d
                },
                "Run",
                "H",
            ),
            (d, "Run", ""),
        ] {
            let (mut g, rx, t0) = armed(arm);
            g.tick(state, t0 + LOST);
            assert_eq!(sent(&rx), "", "{state}: still in time");
            g.tick(state, t0 + LOST + Duration::from_millis(1));
            assert_eq!(sent(&rx), want, "{state}");
            assert_eq!(g.lost.is_some(), !want.is_empty());
        }
    }

    /// The stop is asked again until the board shows it; RESET if it goes on moving.
    #[test]
    fn arret_repete_puis_reset() {
        let run = Arm {
            run: Some(Instant::now()),
            ..Default::default()
        };
        let (mut g, rx, t0) = armed(run);
        let at = |ms| t0 + LOST + Duration::from_millis(ms);
        g.tick("Run", at(1));
        g.tick("Run", at(300));
        assert_eq!(sent(&rx), "HH");
        g.tick("Hold:0", at(600));
        g.tick("Hold:0", at(5000));
        assert_eq!(sent(&rx), "", "stopped: nothing more");

        let (mut g, rx, t0) = armed(run);
        for i in 0..200 {
            g.tick("Run", t0 + LOST + Duration::from_millis(1 + i * 20));
        }
        let s = sent(&rx);
        assert!(s.starts_with("HHH") && s.ends_with("HR"), "{s}");
    }

    /// Tool changer: FEED HOLD would leave it half way.
    #[test]
    fn changeur_reset() {
        let (mut g, rx, t0) = armed(Arm {
            run: Some(Instant::now()),
            ..Default::default()
        });
        g.no_hold = true;
        g.tick("Run", t0 + LOST * 2);
        assert_eq!(sent(&rx), "R");
    }

    /// A held jog key: stopped without renewal even if the page still talks.
    #[test]
    fn jog_tenu_sans_nouvelles() {
        let (mut g, rx, t0) = armed(Arm::default());
        g.held = Some((7, t0));
        g.tick("Jog", t0 + JOG_LOST);
        assert_eq!(sent(&rx), "");
        g.tick("Jog", t0 + JOG_LOST + Duration::from_millis(1));
        assert_eq!(sent(&rx), "J");
        assert!(!g.holds(7));
    }

    #[test]
    fn code_et_un_seul_appareil() {
        let s = Shared::default();
        let ip = IpAddr::from([192, 168, 1, 5]);
        assert_eq!(login(&s, "", ip).0, REFUSED, "no code yet");
        s.kick();
        let code = s.code();
        assert_eq!(code.len(), 6);
        let (r, token) = login(&s, &code, ip);
        assert_eq!((r, token.len()), (OK, 32));
        assert_eq!(login(&s, &code, ip).0, BUSY, "one at a time");
        let ctx = egui::Context::default();
        assert_eq!(order(&s, "/hb", "x", vec![], &ctx).0, "401 Unauthorized");
        assert_eq!(order(&s, "/hb", &token, vec![], &ctx).0, OK);
        s.kick();
        assert_eq!(order(&s, "/hb", &token, vec![], &ctx).0, "401 Unauthorized");
        for _ in 0..MAX_BAD {
            assert_eq!(login(&s, "no", ip).0, REFUSED);
        }
        assert_eq!(login(&s, &s.code(), ip).0, REFUSED, "locked");
    }

    #[test]
    fn texte_et_reseau() {
        assert_eq!(decode("G0+X1%0AG1%C3%A9%"), "G0 X1\nG1é%");
        assert_eq!(js("a\"b\\\n\u{1}é"), "\"a\\\"b\\\\\\n é\"");
        assert!(local("192.168.1.2".parse().unwrap()));
        assert!(!local("8.8.8.8".parse().unwrap()));
    }
}
