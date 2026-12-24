//! Remote screen (#115), interface side: what the phone may ask, with the same refusals as
//! the buttons of this screen, and what it sees. No VPS, no machine settings.
//! Everything here makes the machine move: read with care.

use super::*;
use crate::remote::{js, Arm, Req, Server, Stopped};

/// Questions the remote may answer: running the machine, nothing that changes files or settings.
/// Lighting a torch needs eyes on it.
fn may_answer(a: &ConfirmAct) -> bool {
    matches!(
        a,
        ConfirmAct::Start
            | ConfirmAct::Restart { .. }
            | ConfirmAct::StartMdi(..)
            | ConfirmAct::HoldJog
            | ConfirmAct::HoldReturn { .. }
            | ConfirmAct::PauseReturn(_)
            | ConfirmAct::Warmup
            | ConfirmAct::WornTool { .. }
            | ConfirmAct::MissingTool { .. }
            | ConfirmAct::ToolChangeNoHome { .. }
            | ConfirmAct::AtcFirst { .. }
    )
}

/// Identity of a question: an answer never goes to another one.
fn ask_key(c: &Confirm) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&c.title, &c.text).hash(&mut h);
    format!("{:x}", h.finish())
}

/// QR code on white, with the 4 blank modules around it that the readers need.
fn qr(ui: &mut egui::Ui, text: &str, size: f32) {
    use qrcodegen::{QrCode, QrCodeEcc};
    let Ok(q) = QrCode::encode_text(text, QrCodeEcc::Medium) else {
        return;
    };
    let n = q.size() + 8;
    // whole pixels: no grey lines between the modules
    let ppp = ui.ctx().pixels_per_point();
    let m = (size * ppp / n as f32).round().max(1.0) / ppp;
    let (r, _) = ui.allocate_exact_size(Vec2::splat(m * n as f32), Sense::hover());
    let o = (r.min.to_vec2() * ppp).round() / ppp;
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_size(o.to_pos2(), r.size()),
        0.0,
        Color32::WHITE,
    );
    for y in 0..q.size() {
        for x in (0..q.size()).filter(|x| q.get_module(*x, y)) {
            let at = o + vec2((x + 4) as f32, (y + 4) as f32) * m;
            p.rect_filled(
                Rect::from_min_size(at.to_pos2(), Vec2::splat(m)),
                0.0,
                Color32::BLACK,
            );
        }
    }
}

impl App {
    /// Commands of the remote, then what it sees. Once per frame.
    pub(super) fn remote_tick(&mut self, ctx: &egui::Context) {
        if self.remote.is_none() {
            return;
        }
        let lost = self.remote_sh.lock().lost.take();
        if let Some(k) = lost {
            let what = match k {
                Stopped::Jog => t!("JOG arrêté", "JOG stopped"),
                Stopped::Hold => t!(
                    "FEED HOLD, position gardée. Vérifie la machine, puis CYCLE START pour reprendre",
                    "FEED HOLD, position kept. Check the machine, then CYCLE START to resume"
                ),
                Stopped::Reset => t!("RESET envoyé", "RESET sent"),
            };
            let m = t!(
                "ÉCRAN À DISTANCE : communication perdue. {what}.",
                "REMOTE SCREEN: communication lost. {what}."
            );
            self.hist("PAUSE", 0, m.clone());
            self.show_refusal(m);
            if k == Stopped::Reset {
                self.reset_sent = true;
                self.atc_fail("RESET");
                self.routine = None;
                self.op_pause = None;
                (self.paused, self.pause_asked, self.hold_reset) = (false, false, false);
            }
        }
        // one at a time: the lock is never kept while the interface works
        loop {
            let r = self.remote_sh.lock().queue.pop_front();
            let Some(r) = r else { break };
            if !r.stale() {
                self.remote_cmd(&r, ctx);
            }
        }
        self.remote_disarm();
        if self
            .lp
            .scanned
            .is_none_or(|t| t.elapsed() > Duration::from_secs(5))
        {
            self.lp_scan();
        }
        self.remote_sh.publish(self.remote_snap());
    }

    /// What the remote started and is finished no longer needs it.
    fn remote_disarm(&self) {
        // time for the board to report the new state
        let old = |t: Option<std::time::Instant>, ms| {
            t.is_some_and(|t| t.elapsed() > Duration::from_millis(ms))
        };
        let st = self.st.state.as_str();
        let on = self.connected();
        let mut g = self.remote_sh.lock();
        g.no_hold = self.atc_run.is_some();
        let a = &mut g.arm;
        let busy = self.streaming || self.routine.is_some() || self.homing_sent;
        if !on {
            *a = Arm::default();
        }
        if old(a.run, 1000) && !busy && matches!(st, "Idle" | "Alarm") {
            a.run = None;
        }
        if old(a.jog, 1000) && st != "Jog" {
            a.jog = None;
        }
        if old(a.home, 1500) && st != "Home" && !self.homing_sent {
            a.home = None;
        }
        if old(a.spin, 1500) && !self.st.acc.contains(['S', 'C', 'F', 'M']) {
            a.spin = None;
        }
    }

    fn remote_refuse(&mut self, why: String) {
        self.show_refusal(t!("Écran à distance : {why}", "Remote screen: {why}"));
    }

    fn remote_cmd(&mut self, r: &Req, ctx: &egui::Context) {
        let now = std::time::Instant::now();
        let mut a = Acts::default();
        let idle = self.can_move() && self.st.state == "Idle" && !self.streaming;
        let num = |k: &str| r.get(k).parse::<f64>().ok().filter(|v| v.is_finite());
        let axis = r
            .get("ax")
            .parse::<usize>()
            .ok()
            .filter(|i| self.axes().iter().any(|x| x.id == *i));
        let busy = || {
            t!(
                "refusé, la machine n'est pas prête (il faut Idle)",
                "refused, the machine is not ready (Idle needed)"
            )
        };
        match r.get("c") {
            "reset" => a.ui.push(UiAct::Reset),
            // tool change running: refused with its message, like here
            "hold" => a.cmds.push(Cmd::Realtime(rt::FEED_HOLD)),
            "start" => {
                if self.confirm.is_some() {
                    return self.remote_refuse(t!(
                        "réponds d'abord à la question affichée",
                        "answer the question on screen first"
                    ));
                }
                if self.settings.plasma() {
                    return self.remote_refuse(t!(
                        "pas de départ à distance pour le plasma",
                        "no remote start for plasma"
                    ));
                }
                let fresh = !self.streaming
                    && self.routine.is_none()
                    && self.op_pause.is_none()
                    && !matches!(self.st.state.as_str(), "Hold" | "Door");
                if fresh {
                    if !idle {
                        return self.remote_refuse(busy());
                    }
                    if r.get("mode") == "mdi" {
                        let text = r.get("text");
                        // $ and [ESP...]: settings of the board
                        if text.lines().any(|l| l.trim().starts_with(['$', '['])) {
                            return self.remote_refuse(t!(
                                "commandes $ refusées, elles règlent la machine",
                                "$ commands refused, they set the machine"
                            ));
                        }
                        self.mdi = text.replace('\r', "");
                        self.mdi_check = false;
                        self.placing = None;
                        self.screen = Screen::Mdi;
                    } else {
                        self.screen = Screen::Memory;
                    }
                }
                a.ui.push(UiAct::CycleStart);
                self.remote_sh.lock().arm.run = Some(now);
            }
            "confirm" => {
                let Some(c) = &self.confirm else { return };
                if ask_key(c) != r.get("k") || !may_answer(&c.action) {
                    return;
                }
                let ok = r.get("ok") == "1";
                if ok {
                    let spin = matches!(c.action, ConfirmAct::HoldJog);
                    let mut g = self.remote_sh.lock();
                    g.arm.run = Some(now);
                    if spin {
                        g.arm.spin = Some(now);
                    }
                }
                a.ui.push(UiAct::Confirm(ok));
            }
            "jog" | "jogstart" => {
                let (Some(ax), Some(d)) = (axis, num("dir").filter(|d| d.abs() == 1.0)) else {
                    return;
                };
                if !self.can_move() || !matches!(self.st.state.as_str(), "Idle" | "Jog" | "Hold") {
                    return self.remote_refuse(busy());
                }
                if let Some(f) = num("feed") {
                    self.settings.jog_feed = f.clamp(1.0, self.settings.rapid.max(1.0));
                }
                let was = (self.continuous, self.step_idx);
                self.continuous = r.get("c") == "jogstart";
                let sh = self.remote_sh.clone();
                if self.continuous {
                    // under the lock: a finger lifted meanwhile is before or after, never lost
                    let mut g = sh.lock();
                    if r.get("id").parse().is_ok_and(|id| g.holds(id)) {
                        g.arm.jog = Some(now);
                        self.key_jog(ax, d);
                    }
                } else if let Some(n) = num("step") {
                    self.step_idx = (n.max(0.0) as usize).min(4);
                    sh.lock().arm.jog = Some(now);
                    self.key_jog(ax, d);
                }
                (self.continuous, self.step_idx) = was;
                if let Some((m, _)) = self.jog_note.take() {
                    self.remote_refuse(m);
                }
            }
            "home" => {
                if !self.can_move() || !matches!(self.st.state.as_str(), "Idle" | "Alarm") {
                    return self.remote_refuse(busy());
                }
                self.remote_sh.lock().arm.home = Some(now);
                a.cmds.push(Cmd::Line("$H".into()));
            }
            "unlock" if self.connected() && !self.streaming => a.cmds.push(Cmd::Line("$X".into())),
            "rewind" => a.ui.push(UiAct::Rewind),
            "sb" => a.ui.push(UiAct::ToggleSB),
            "opt" => a.ui.push(UiAct::ToggleOpt),
            "bd" => a.ui.push(UiAct::ToggleBD),
            "ov" => {
                let b = match r.get("k") {
                    "f-" => rt::FEED_MINUS_10,
                    "f0" => rt::FEED_100,
                    "f+" => rt::FEED_PLUS_10,
                    "s-" => rt::SPINDLE_MINUS_10,
                    "s0" => rt::SPINDLE_100,
                    "s+" => rt::SPINDLE_PLUS_10,
                    "r25" => rt::RAPID_25,
                    "r50" => rt::RAPID_50,
                    "r100" => rt::RAPID_100,
                    _ => return,
                };
                if r.get("k").starts_with('r') {
                    a.ui.push(UiAct::SlowRapid(None));
                }
                a.cmds.push(Cmd::Realtime(b));
            }
            "spindle" | "cool" if !self.can_move() => self.remote_refuse(busy()),
            "spindle" if !self.settings.plasma() => {
                let rpm = num("rpm")
                    .unwrap_or(0.0)
                    .clamp(0.0, self.settings.spindle_max.max(1.0));
                let l = match r.get("m") {
                    "M5" => "M5".to_string(),
                    m @ ("M3" | "M4") => {
                        self.settings.rpm = rpm as _;
                        self.remote_sh.lock().arm.spin = Some(now);
                        format!("{m}S{rpm:.0}")
                    }
                    _ => return,
                };
                a.cmds.push(Cmd::Line(l));
            }
            "cool" => {
                let m = r.get("m");
                if !matches!(m, "M7" | "M8" | "M9") {
                    return;
                }
                if m != "M9" {
                    self.remote_sh.lock().arm.spin = Some(now);
                }
                a.cmds.push(Cmd::Line(m.into()));
            }
            "zero" | "wcs" | "load" if !idle => self.remote_refuse(busy()),
            "zero" => {
                let Some(ax) = axis else { return };
                a.ui.push(UiAct::Mm(format!("G10L20P0{}0", LETTERS[ax])));
                a.cmds.push(Cmd::Hidden("$#".into()));
            }
            "wcs" => {
                let g = r.get("g");
                if matches!(g, "G54" | "G55" | "G56" | "G57" | "G58" | "G59") {
                    a.cmds.push(Cmd::Line(g.into()));
                    a.cmds.push(Cmd::Hidden("$G".into()));
                }
            }
            "load" => {
                // a name of the list, never a path
                let name = r.get("name");
                if !self.lp.entries.iter().any(|e| e.name == name) {
                    return;
                }
                if self.edit.dirty {
                    return self.remote_refuse(t!(
                        "le programme d'EDIT n'est pas enregistré, fais SAVE sur le PC",
                        "the program in EDIT is not saved, SAVE it on the PC"
                    ));
                }
                a.ui.push(UiAct::OpenFile(self.prog_dir().join(name)));
                self.screen = Screen::Memory;
            }
            _ => {}
        }
        self.remote_acts = true;
        self.apply(a, ctx);
        self.remote_acts = false;
    }

    fn remote_snap(&self) -> String {
        let inch = self.settings.inch;
        let list = |v: Vec<String>| format!("[{}]", v.join(","));
        let axes = self
            .axes()
            .iter()
            .map(|x| {
                format!(
                    "{{\"i\":{},\"l\":{},\"w\":{},\"m\":{}}}",
                    x.id,
                    js(&self.ax_name(x.id)),
                    js(&self.ax_fmt(x.id, self.ax_w(x.id))),
                    js(&self.ax_fmt(x.id, self.ax_m(x.id)))
                )
            })
            .collect();
        let notes = self
            .notes()
            .iter()
            .take(4)
            .map(|n| {
                format!(
                    "{{\"e\":{},\"t\":{}}}",
                    n.level == NoteLevel::Error,
                    js(&n.text)
                )
            })
            .collect();
        let (line, total, left, all) = self.prog.as_ref().map_or((0, 0, 0.0, 0.0), |p| {
            let cur = self.active_line();
            let run = self.streaming && !self.mdi_running;
            let done = if run {
                p.an.time_end.get(cur).copied().unwrap_or(0.0)
            } else {
                0.0
            };
            let line = if run { cur } else { self.restart_line };
            (
                line + 1,
                p.raw.len(),
                (p.an.total - done).max(0.0),
                p.an.total,
            )
        });
        let frac = if all > 0.0 { 1.0 - left / all } else { 0.0 };
        let ask = self.confirm.as_ref().map_or("null".into(), |c| {
            format!(
                "{{\"k\":{},\"t\":{},\"x\":{},\"ok\":{}}}",
                js(&ask_key(c)),
                js(&c.title),
                js(&c.text),
                may_answer(&c.action)
            )
        });
        let state = if self.st.sub.is_empty() {
            self.st.state.clone()
        } else {
            format!("{}:{}", self.st.state, self.st.sub)
        };
        let files = self.lp.entries.iter().take(300).map(|e| js(&e.name));
        format!(
            "{{\"conn\":{},\"silent\":{},\"state\":{},\"free\":{},\"run\":{},\"plasma\":{},\
             \"axes\":{},\"notes\":{},\"wcs\":{},\"prog\":{},\"line\":{line},\"total\":{total},\
             \"left\":{},\"frac\":{frac:.3},\"ov\":[{},{},{}],\"sb\":{},\"opt\":{},\"bd\":{},\
             \"feed\":{},\"rpm\":{},\"steps\":{},\"files\":{},\"ask\":{ask}}}",
            self.connected(),
            self.silent,
            js(&state),
            self.can_move(),
            self.streaming,
            self.settings.plasma(),
            list(axes),
            list(notes),
            js(&self.modal.wcs()),
            js(self.prog.as_ref().map_or("", |p| &p.name)),
            js(&fmt_secs(left)),
            self.st.ov[0],
            self.st.ov[1],
            self.st.ov[2],
            self.sb,
            self.opt,
            self.bd,
            self.settings.jog_feed,
            self.settings.rpm,
            list((0..5).map(|i| js(&step_label(i, inch))).collect()),
            list(files.collect()),
        )
    }

    /// MACHINE › SETTING: switch, address and code.
    pub(super) fn remote_setting(&mut self, ui: &mut egui::Ui) {
        tc::section(ui, &t!("ÉCRAN À DISTANCE (BÊTA)", "REMOTE SCREEN (BETA)"));
        ui.horizontal(|ui| {
            let on = self.remote.is_some();
            if tc::lamp(ui, if on { "ON" } else { "OFF" }, on, vec2(110.0, 44.0)).clicked() {
                if on {
                    self.remote = None;
                } else {
                    match Server::start(self.remote_sh.clone(), ui.ctx().clone()) {
                        Ok(s) => self.remote = Some(s),
                        Err(e) => self.show_refusal(t!(
                            "Écran à distance impossible : {e}",
                            "Remote screen failed: {e}"
                        )),
                    }
                }
            }
            let Some(s) = &self.remote else {
                ui.label(
                    RichText::new(t!(
                        "Piloter la machine depuis un téléphone ou une tablette, sur le même Wi-Fi",
                        "Run the machine from a phone or a tablet, on the same Wi-Fi"
                    ))
                    .color(DIM),
                );
                return;
            };
            match s.url() {
                Some(u) => ui.label(RichText::new(u).monospace().size(22.0).color(TEXT)),
                None => ui.label(RichText::new(t!("Aucun réseau", "No network")).color(AMBER)),
            };
            ui.add_space(16.0);
            ui.label(RichText::new("CODE").color(DIM));
            ui.label(
                RichText::new(s.shared.code())
                    .monospace()
                    .size(26.0)
                    .strong()
                    .color(tc::LAMP),
            );
            ui.add_space(16.0);
            if let Some(ip) = s.shared.who() {
                ui.label(RichText::new(t!("Connecté : {ip}", "Connected: {ip}")).color(GREEN));
                if tc::btn(ui, "DISCONNECT", vec2(140.0, 44.0), CARD_HI, true).clicked() {
                    s.shared.kick();
                }
            }
        });
        // hidden once a device is connected: nothing left to scan
        let link = self
            .remote
            .as_ref()
            .filter(|s| s.shared.who().is_none())
            .and_then(|s| Some(crate::remote::qr_link(&s.url()?, &s.shared.code())));
        if let Some(link) = link {
            ui.horizontal(|ui| {
                qr(ui, &link, 190.0);
                ui.add_space(10.0);
                ui.label(RichText::new(t!(
                    "Scanne avec l'appareil photo du téléphone :\nl'adresse et le code sont dedans.",
                    "Scan it with the camera of the phone:\nthe address and the code are inside."
                )).size(18.0));
            });
        }
        ui.label(RichText::new(t!(
            "⚠ Un seul appareil à la fois. S'il se tait 1,5 s, ce qu'il a lancé s'arrête : JOG annulé, programme en FEED HOLD, homing ou broche seule en RESET. Garde un arrêt d'urgence câblé à portée de main et n'ouvre jamais ce port sur Internet.",
            "⚠ One device at a time. If it stays silent for 1.5 s, what it started stops: JOG cancelled, program in FEED HOLD, homing or spindle alone by RESET. Keep a wired emergency stop within reach and never open this port to the Internet."
        )).color(DIM));
        ui.add_space(8.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, Read, Write};

    struct Phone {
        port: u16,
        token: String,
    }

    impl Phone {
        fn post(&self, path: &str, body: &str) -> (u32, String) {
            let mut c = std::net::TcpStream::connect(("127.0.0.1", self.port)).unwrap();
            let q = format!(
                "POST {path} HTTP/1.1\r\nHost: x\r\nX-Token: {}\r\nContent-Length: {}\r\n\r\n{body}",
                self.token,
                body.len()
            );
            c.write_all(q.as_bytes()).unwrap();
            c.shutdown(std::net::Shutdown::Write).unwrap();
            // like a browser: the length announced, then no more. Windows sometimes resets
            // the connection after a complete reply.
            let mut r = std::io::BufReader::new(c);
            let (mut h, mut len) = (String::new(), 0);
            loop {
                let mut l = String::new();
                assert!(r.read_line(&mut l).unwrap() > 0, "cut in the headers: {h}");
                if let Some(n) = l.strip_prefix("Content-Length: ") {
                    len = n.trim().parse().unwrap();
                }
                if l == "\r\n" {
                    break;
                }
                h += &l;
            }
            let mut b = vec![0; len];
            r.read_exact(&mut b).unwrap();
            (h[9..12].parse().unwrap(), String::from_utf8(b).unwrap())
        }
        fn cmd(&self, body: &str) {
            assert_eq!(self.post("/cmd", body).0, 200, "{body}");
        }
    }

    /// The simulator, unlocked, with this program, and a phone in command.
    fn remote_app(prog: &str) -> (App, egui::Context, Phone) {
        let ctx = egui::Context::default();
        style_ctx(&ctx);
        let mut app = shots::sim_app(3, &ctx);
        app.load_text("p.nc".into(), None, prog);
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        app.remote = Some(Server::on(l, app.remote_sh.clone(), ctx.clone()).unwrap());
        let mut ph = Phone {
            port: app.remote.as_ref().unwrap().port,
            token: "bad".into(),
        };
        assert_eq!(ph.post("/cmd", "c=start").0, 401);
        assert_eq!(ph.post("/login", "code=nope").0, 403);
        let (n, t) = ph.post("/login", &format!("code={}", app.remote_sh.code()));
        assert_eq!(n, 200, "{t}");
        ph.token = t;
        app.remote_tick(&ctx);
        (app, ctx, ph)
    }

    /// The interface runs, the phone talks or not, until `done`.
    fn go(
        app: &mut App,
        ctx: &egui::Context,
        beat: Option<(&Phone, &str)>,
        ms: u64,
        mut done: impl FnMut(&App) -> bool,
    ) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            if let Some((p, b)) = beat {
                assert_eq!(p.post("/hb", b).0, 200);
            }
            app.poll_events();
            app.remote_tick(ctx);
            if done(app) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    const LONG: &str = "G21 G90 G54\nG1 X-10 F60\nG1 X-60\nM30";

    /// CYCLE START from the phone, then silence: FEED HOLD, and nothing restarts by itself
    /// when the phone comes back.
    #[test]
    fn programme_arrete_si_telephone_perdu() {
        let (mut app, ctx, ph) = remote_app(LONG);
        let hb = Some((&ph, ""));
        ph.cmd("c=start&mode=mem");
        assert!(go(&mut app, &ctx, hb, 5000, |a| a.st.state == "Run"));
        assert!(
            !go(&mut app, &ctx, hb, 2500, |a| a.st.state != "Run"),
            "phone there: it runs"
        );
        let t = Instant::now();
        assert!(go(&mut app, &ctx, None, 4000, |a| a.st.state == "Hold"));
        assert!(
            t.elapsed() < Duration::from_millis(2300),
            "{:?}",
            t.elapsed()
        );
        assert!(go(&mut app, &ctx, None, 500, |a| a.start_note.is_some()));
        assert!(!go(&mut app, &ctx, hb, 1500, |a| a.st.state != "Hold"));
        ph.cmd("c=start&mode=mem");
        assert!(
            go(&mut app, &ctx, hb, 3000, |a| a.st.state == "Run"),
            "asked again: resumes"
        );
        app.send(Cmd::Disconnect);
    }

    /// The stop works while the interface is frozen (nobody calls remote_tick here).
    #[test]
    fn arret_avec_interface_gelee() {
        let (mut app, ctx, ph) = remote_app(LONG);
        ph.cmd("c=start&mode=mem");
        assert!(go(&mut app, &ctx, Some((&ph, "")), 5000, |a| a.st.state
            == "Run"));
        std::thread::sleep(Duration::from_millis(2200));
        app.poll_events();
        assert_eq!(app.st.state, "Hold", "phone lost");
        // FEED HOLD of the phone, same
        ph.cmd("c=hold");
        // a start is refused rather than run late
        assert_eq!(ph.post("/cmd", "c=start&mode=mem").0, 503);
        app.send(Cmd::Disconnect);
    }

    /// A program started at the machine does not depend on the phone.
    #[test]
    fn programme_lance_au_pc_continue() {
        let (mut app, ctx, _ph) = remote_app(LONG);
        app.screen = Screen::Memory;
        app.apply(
            Acts {
                ui: vec![UiAct::CycleStart],
                ..Default::default()
            },
            &ctx,
        );
        assert!(go(&mut app, &ctx, None, 5000, |a| a.st.state == "Run"));
        assert!(!go(&mut app, &ctx, None, 2500, |a| a.st.state != "Run"));
        app.send(Cmd::Disconnect);
    }

    /// Held jog: moves while the key is renewed, stops when it is lifted or no longer renewed.
    #[test]
    fn jog_continu_tenu() {
        for lifted in [true, false] {
            let (mut app, ctx, ph) = remote_app(LONG);
            app.settings.jog_feed = 300.0;
            let x0 = app.st.mpos[0];
            ph.cmd("c=jogstart&ax=0&dir=1&id=42&feed=300");
            let held = Some((&ph, "id=42"));
            assert!(go(&mut app, &ctx, held, 3000, |a| a.st.state == "Jog"));
            assert!(!go(&mut app, &ctx, held, 1200, |a| a.st.state != "Jog"));
            if lifted {
                ph.cmd("c=jogstop");
            }
            // the page still talks, the key is no longer held
            assert!(go(&mut app, &ctx, Some((&ph, "")), 1500, |a| a.st.state
                == "Idle"));
            let d = app.st.mpos[0] - x0;
            assert!(d > 2.0 && d < 25.0, "{d}");
            assert!(!app.continuous, "the choice made on the PC is kept");
            app.send(Cmd::Disconnect);
        }
    }

    /// Finger lifted before the interface saw the key: no move at all.
    #[test]
    fn jog_releve_avant_depart() {
        let (mut app, ctx, ph) = remote_app(LONG);
        ph.cmd("c=jogstart&ax=0&dir=1&id=7");
        ph.cmd("c=jogstop");
        assert!(!go(&mut app, &ctx, Some((&ph, "")), 800, |a| a.st.state
            == "Jog"));
        app.send(Cmd::Disconnect);
    }

    #[test]
    fn ce_que_le_telephone_ne_peut_pas_faire() {
        let (mut app, ctx, ph) = remote_app(LONG);
        let hb = Some((&ph, ""));
        // settings of the board
        for t in ["%24100%3D1", "G0+X1%0A+%24RST%3D*", "[ESP444]RESTART"] {
            ph.cmd(&format!("c=start&mode=mdi&text={t}"));
            assert!(!go(&mut app, &ctx, hb, 300, |a| a.streaming), "{t}");
            assert!(app.mdi.is_empty(), "{t}");
        }
        // a file outside the list
        ph.cmd("c=load&name=..%2F..%2Fsecret.nc");
        go(&mut app, &ctx, hb, 100, |_| false);
        assert_eq!(app.prog.as_ref().unwrap().name, "p.nc");
        // questions that are not about running the machine
        app.confirm = Some(Confirm {
            title: "x".into(),
            text: String::new(),
            action: ConfirmAct::ClearHistory,
        });
        let k = ask_key(app.confirm.as_ref().unwrap());
        ph.cmd(&format!("c=confirm&ok=1&k={k}"));
        go(&mut app, &ctx, hb, 100, |_| false);
        assert!(app.confirm.is_some());
        app.confirm = None;
        // a real MDI program runs
        ph.cmd("c=start&mode=mdi&text=G21G91%0AG1X1F600%0AG90");
        assert!(go(&mut app, &ctx, hb, 3000, |a| a.mdi_running));
        app.send(Cmd::Disconnect);
    }

    /// What the page reads is valid JSON (braces, quotes) and holds the positions.
    #[test]
    fn etat_envoye() {
        let (mut app, ctx, ph) = remote_app("(a \"b\" \\)\nM30");
        go(&mut app, &ctx, Some((&ph, "")), 100, |_| false);
        let (_, s) = ph.post("/hb", "");
        assert!(s.contains("\"l\":\"X\",\"w\":\"-60.000\""), "{s}");
        assert_eq!(s.matches('{').count(), s.matches('}').count());
        app.remote = None;
        app.send(Cmd::Disconnect);
    }
}
