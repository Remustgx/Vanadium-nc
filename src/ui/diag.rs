//! MACHINE > DIAGNOSTIC: inputs lit live, outputs switched by hand, state of the board.
//! Mach3 USB board: every INn / OUTn. GRBL family: the letters of `Pn:` and what M codes
//! can switch.

use super::*;
use crate::core::Firmware;

/// Bits of a manual output test on a GRBL board; from AUX on, the user outputs M64 Pn.
const CW: u16 = 1;
const CCW: u16 = 2;
const FLOOD: u16 = 4;
const MIST: u16 = 8;
const AUX: u16 = 4;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) struct Test {
    pub(super) on: u16,
    /// Spindle command, 0 to 1000.
    pub(super) duty: u16,
}

#[derive(Default)]
pub(super) struct Diag {
    /// Changes seen on each input: letter of `Pn:`, or '1' + n for INn.
    seen: BTreeMap<char, u32>,
    /// Arrival of the last reports.
    times: std::collections::VecDeque<Instant>,
    /// Outputs switched by hand. None: test off.
    pub(super) test: Option<Test>,
    sent: Option<Instant>,
    /// Last change of the outputs: the board answers a little later.
    since: Option<Instant>,
    /// User outputs of a grblHAL board (`$I+`); asked once per connection.
    aux: u16,
    asked: bool,
}

/// Key of input n (0 = IN1) in `seen`: out of the letters of GRBL.
fn pin_key(n: u32) -> char {
    char::from_u32(0x100 + n).unwrap_or('?')
}

/// G-code that takes the outputs of a GRBL board from `a` to `b`.
fn grbl_lines(a: Test, b: Test, rpm: f64) -> Vec<String> {
    let mut l = Vec::new();
    let spin = CW | CCW;
    if a.on & spin != b.on & spin || (b.on & spin != 0 && a.duty != b.duty) {
        let s = b.duty as f64 / 1000.0 * rpm;
        // the other direction only after a stop
        if a.on & spin != 0 && a.on & spin != b.on & spin {
            l.push("M5".into());
        }
        match b.on & spin {
            0 => l.push("S0".into()),
            CW => l.push(format!("M3S{s:.0}")),
            _ => l.push(format!("M4S{s:.0}")),
        }
    }
    // M9 switches both off: the one that stays is asked again
    let off = a.on & !b.on & (FLOOD | MIST) != 0;
    if off {
        l.push("M9".into());
    }
    for (bit, m) in [(MIST, "M7"), (FLOOD, "M8")] {
        if b.on & bit != 0 && (off || a.on & bit == 0) {
            l.push(m.into());
        }
    }
    for n in AUX..16 {
        match (a.on >> n & 1, b.on >> n & 1) {
            (0, 1) => l.push(format!("M64P{}", n - AUX)),
            (1, 0) => l.push(format!("M65P{}", n - AUX)),
            _ => {}
        }
    }
    l
}

/// What a letter of `Pn:` means (GRBL, grblHAL and FluidNC reports).
fn letter_name(c: char, fluid: bool) -> String {
    match c {
        'P' => t!("Palpeur", "Probe"),
        'X' | 'Y' | 'Z' | 'A' | 'B' | 'C' | 'U' | 'V' | 'W' => {
            t!("Capteur {c}", "Switch {c}")
        }
        'D' => t!("Porte", "Door"),
        'H' => "FEED HOLD".into(),
        'R' => "RESET".into(),
        'S' => "CYCLE START".into(),
        'E' => t!("Arrêt d'urgence", "Emergency stop"),
        'T' if fluid => t!("Palpeur d'outil", "Tool setter"),
        'T' => "OPTION STOP".into(),
        'L' => "BLOCK DELETE".into(),
        'Q' => "SINGLE BLOCK".into(),
        'O' => t!("Palpeur débranché", "Probe unplugged"),
        'F' => t!("Défaut moteur", "Motor fault"),
        'M' => t!("Alerte moteur", "Motor warning"),
        _ => String::new(),
    }
}

/// One input: lamp, name, what it is used for, changes seen.
fn input(ui: &mut egui::Ui, name: &str, what: &str, on: bool, used: bool, seen: u32) {
    let (r, resp) = ui.allocate_exact_size(vec2(176.0, 52.0), Sense::hover());
    let p = ui.painter().with_clip_rect(r);
    let fill = if on { theme::ETAT_RUN } else { CARD };
    p.add(metal::plate(
        r,
        8.0,
        fill,
        metal::shade(fill, -0.3),
        Stroke::new(1.0_f32, LINE),
    ));
    let ink = if on {
        Color32::WHITE
    } else if used {
        TEXT
    } else {
        DIM
    };
    let lamp = if on {
        Color32::WHITE
    } else {
        Color32::from_gray(50)
    };
    p.circle_filled(r.left_center() + vec2(16.0, 0.0), 6.0, lamp);
    let x = r.left() + 32.0;
    let font = metal::strong(ui.ctx(), 17.0);
    p.text(
        pos2(x, r.top() + 15.0),
        Align2::LEFT_CENTER,
        name,
        font,
        ink,
    );
    let small = FontId::proportional(13.0);
    let ink2 = if on { Color32::WHITE } else { DIM };
    p.text(
        pos2(x, r.top() + 36.0),
        Align2::LEFT_CENTER,
        what,
        small,
        ink2,
    );
    if seen > 0 {
        let at = r.right_top() + vec2(-10.0, 15.0);
        p.text(
            at,
            Align2::RIGHT_CENTER,
            format!("×{seen}"),
            FontId::monospace(13.0),
            ink2,
        );
    }
    let state = if on {
        t!("active", "active")
    } else {
        t!("au repos", "at rest")
    };
    resp.on_hover_text(t!(
        "{name} {what} : {state}, {seen} changement(s) vu(s)",
        "{name} {what}: {state}, {seen} change(s) seen"
    ));
}

impl App {
    /// Every event: what must stop the test, and the inputs that changed.
    pub(super) fn diag_event(&mut self, e: &Event) {
        match e {
            // shortcut: the user outputs (M64) of a grblHAL board may stay on after a RESET,
            // to switch off by hand if a board does it
            Event::Reset | Event::Alarm(_) | Event::Disconnected => self.diag.test = None,
            Event::GrblError { .. } if self.diag.test.is_some() => self.diag_set(None),
            Event::Connected(_) => self.diag = Diag::default(),
            Event::Rx(l) => {
                if let Some(v) = l.strip_prefix("[AUX IO:") {
                    let n = v.split([',', ']']).nth(1).and_then(|n| n.parse().ok());
                    self.diag.aux = n.unwrap_or(0).min(8);
                }
            }
            Event::Status(s) => {
                let d = &mut self.diag;
                d.times.push_back(Instant::now());
                if d.times.len() > 20 {
                    d.times.pop_front();
                }
                if let Some(b) = s.board {
                    // changes between two reports are seen by the driver
                    for n in (0..16).filter(|n| b[1] >> n & 1 == 1) {
                        *d.seen.entry(pin_key(n)).or_default() += 1;
                    }
                }
                let (old, new) = (&self.st.pins, &s.pins);
                let gone = old.chars().filter(|c| !new.contains(*c));
                for c in new.chars().filter(|c| !old.contains(*c)).chain(gone) {
                    *d.seen.entry(c).or_default() += 1;
                }
            }
            _ => {}
        }
    }

    /// Spindle speed at 100 %.
    fn diag_rpm(&self) -> f64 {
        self.grbl.get(&30).copied().unwrap_or(1000.0)
    }

    pub(super) fn diag_set(&mut self, t: Option<Test>) {
        let old = self.diag.test.unwrap_or_default();
        self.diag.test = t;
        let new = t.unwrap_or_default();
        self.diag.since = Some(Instant::now());
        self.diag.sent = self.diag.since;
        if self.st.board.is_some() {
            self.send(Cmd::Hidden(format!("$OUT={},{}", new.on, new.duty)));
        } else {
            for l in grbl_lines(old, new, self.diag_rpm()) {
                self.send(Cmd::Line(l));
            }
        }
    }

    /// The test may go on: page shown, machine at rest, nobody else at work.
    fn diag_allowed(&self) -> bool {
        let mach3 = self.st.board.is_some();
        self.connected()
            && !self.silent
            && !self.streaming
            && self.routine.is_none()
            && self.op_pause.is_none()
            && !self.st.pins.contains('E')
            && (self.st.state == "Idle" || mach3 && self.st.state == "Alarm")
            // spindle or coolant switched on by something else than the test
            && (self.st.acc.is_empty() || !mach3 && self.diag.test.is_some())
    }

    /// The board does not have the outputs of the test any more (STOP key, other command,
    /// frozen window): the test is over, nothing is switched on again by itself.
    fn diag_lost(&self, t: Test) -> bool {
        let late = self
            .diag
            .since
            .is_none_or(|s| s.elapsed() > Duration::from_secs(1));
        late && match self.st.board {
            Some(b) => (b[2], b[3]) != (t.on as u32, t.duty as u32),
            None => [(CW, 'S'), (CCW, 'C'), (FLOOD, 'F'), (MIST, 'M')]
                .into_iter()
                // GRBL may call a spindle at speed 0 stopped
                .filter(|(b, _)| t.duty > 0 || b & (CW | CCW) & t.on == 0)
                .any(|(b, c)| (t.on & b != 0) != self.st.acc.contains(c)),
        }
    }

    /// Every frame: leaving the page switches everything off. The Mach3 driver also does it
    /// by itself when it is not told to go on for 1 s (frozen window).
    pub(super) fn diag_tick(&mut self, ctx: &egui::Context) {
        let Some(t) = self.diag.test else { return };
        let here = self.screen == Screen::Machine && self.mach_sub == MachSub::Diagnostic;
        if !here || !self.diag_allowed() || self.diag_lost(t) {
            self.diag_set(None);
        } else if self.st.board.is_some() {
            if self
                .diag
                .sent
                .is_none_or(|s| s.elapsed() > Duration::from_millis(300))
            {
                self.diag.sent = Some(Instant::now());
                self.send(Cmd::Hidden("$OUT".into()));
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Functions given to input or output n of a Mach3 board ($600.. / $640..).
    fn diag_uses(&self, n: u32) -> Vec<(u32, String)> {
        let l = |i: u32| ["X", "Y", "Z", "A"][(i % 4) as usize];
        (0..14)
            .filter(|i| {
                self.grbl
                    .get(&(600 + i))
                    .is_some_and(|p| *p == (n + 1) as f64)
            })
            .map(|i| {
                let t = match i {
                    0..=3 => format!("home {}", l(i)),
                    4..=7 => format!("{}+", l(i)),
                    8..=11 => format!("{}-", l(i)),
                    12 => t!("palpeur", "probe"),
                    _ => t!("arrêt d'urgence", "e-stop"),
                };
                (i, t)
            })
            .collect()
    }

    pub(super) fn screen_diag(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            tc::section(ui, "DIAGNOSTIC");
            if tc::btn(
                ui,
                "CLEAR ×N",
                vec2(110.0, 42.0),
                CARD_HI,
                !self.diag.seen.is_empty(),
            )
            .on_hover_text(t!(
                "Remettre à zéro les compteurs de changements",
                "Reset the counters of changes"
            ))
            .clicked()
            {
                self.diag.seen.clear();
            }
        });
        if !self.connected() || !self.grbl_ready {
            ui.label(t!(
                "Connecte la machine (ou une SIMULATION) pour voir ses entrées et ses sorties.",
                "Connect the machine (or a SIMULATION) to see its inputs and outputs."
            ));
            return;
        }
        // at rest only: a refusal would stop a tool change going on
        if self.caps.firmware == Firmware::GrblHal
            && self.st.state == "Idle"
            && !self.streaming
            && self.routine.is_none()
            && !std::mem::replace(&mut self.diag.asked, true)
        {
            self.send(Cmd::Line("$I+".into()));
        }
        ui.ctx().request_repaint_after(Duration::from_millis(100));
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let r = ui.available_rect_before_wrap();
                let (a, b) = (r.left() + 556.0, r.left() + 950.0);
                let col = |x0: f32, x1: f32| {
                    Rect::from_min_max(pos2(x0, r.top()), pos2(x1 - 12.0, r.bottom()))
                };
                let mut low = r.top();
                for (c, n) in [
                    (col(r.left(), a), 0),
                    (col(a, b), 1),
                    (col(b, r.right() + 12.0), 2),
                ] {
                    let u = ui.allocate_new_ui(UiBuilder::new().max_rect(c), |ui| match n {
                        0 => self.diag_inputs(ui),
                        1 => self.diag_outputs(ui),
                        _ => self.diag_board(ui),
                    });
                    low = low.max(u.response.rect.bottom());
                }
                ui.allocate_rect(
                    Rect::from_min_max(r.min, pos2(r.right(), low)),
                    Sense::hover(),
                );
            });
    }

    fn diag_inputs(&self, ui: &mut egui::Ui) {
        let seen = |c: char| self.diag.seen.get(&c).copied().unwrap_or(0);
        tc::section(ui, &t!("ENTRÉES", "INPUTS"));
        egui::Grid::new("diag-in")
            .spacing([6.0, 6.0])
            .show(ui, |ui| {
                if let Some(b) = self.st.board {
                    for n in 0..15 {
                        let raw = b[0] >> n & 1 == 1;
                        let uses = self.diag_uses(n);
                        let low = |i: u32| self.grbl.get(&(620 + i)).is_some_and(|v| *v != 0.0);
                        let on = if uses.is_empty() {
                            raw
                        } else {
                            uses.iter().any(|(i, _)| raw != low(*i))
                        };
                        let mut what: Vec<String> = uses.into_iter().map(|u| u.1).collect();
                        let used = !what.is_empty();
                        if !used {
                            what.push(t!("libre", "free"));
                        }
                        input(
                            ui,
                            &format!("IN{}", n + 1),
                            &what.join(", "),
                            on,
                            used,
                            seen(pin_key(n)),
                        );
                        if n % 3 == 2 {
                            ui.end_row();
                        }
                    }
                    return;
                }
                // GRBL only tells the active ones: the usual letters, then any other one seen
                let mut l: Vec<char> = vec!['P'];
                l.extend(self.caps.axis_list().iter().map(|a| a.letter));
                l.extend(['D', 'H', 'R', 'S']);
                let more = self.st.pins.chars().chain(self.diag.seen.keys().copied());
                for c in more {
                    if !l.contains(&c) {
                        l.push(c);
                    }
                }
                for (i, c) in l.into_iter().enumerate() {
                    let fluid = self.caps.firmware == Firmware::FluidNc;
                    let what = letter_name(c, fluid);
                    input(
                        ui,
                        &c.to_string(),
                        &what,
                        self.st.pins.contains(c),
                        true,
                        seen(c),
                    );
                    if i % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
        ui.add_space(4.0);
        ui.label(RichText::new(if self.st.board.is_some() {
            t!("Vert = active, selon le « Actif bas » réglé. ×N = changements vus. Appuie sur chaque capteur à la main : si le compteur monte tout seul, le câble capte des parasites. Un contact de moins de 50 ms peut passer inaperçu.",
               "Green = active, following the \"Active low\" setting. ×N = changes seen. Press each switch by hand: if the counter goes up by itself, the cable picks up noise. A contact under 50 ms can go unseen.")
        } else {
            t!("Vert = active. ×N = changements vus. GRBL dit quelles fonctions sont actives, pas le numéro de la broche. Une fonction que ta carte n'a pas reste éteinte. Un contact de moins de 150 ms peut passer inaperçu.",
               "Green = active. ×N = changes seen. GRBL tells which functions are active, not the pin number. A function your board does not have stays off. A contact under 150 ms can go unseen.")
        }).color(DIM));
    }

    fn diag_outputs(&mut self, ui: &mut egui::Ui) {
        let mach3 = self.st.board.is_some();
        tc::section(ui, &t!("SORTIES", "OUTPUTS"));
        let ok = self.diag_allowed();
        let was = self.diag.test;
        let mut test = was;
        let txt = if was.is_some() {
            t!("ARRÊTER LE TEST", "STOP THE TEST")
        } else {
            t!("TESTER LES SORTIES", "TEST THE OUTPUTS")
        };
        let col = if was.is_some() {
            theme::ETAT_ALARME
        } else {
            AMBER
        };
        if tc::btn(ui, &txt, vec2(380.0, 46.0), col, ok).clicked() {
            test = if was.is_some() {
                None
            } else {
                Some(Test::default())
            };
        }
        let warn = if self.settings.plasma() {
            t!("⚠ Une sortie peut allumer la torche ou faire bouger un accessoire. Reste à côté de l'arrêt d'urgence.",
               "⚠ An output can light the torch or move an accessory. Stay next to the emergency stop.")
        } else {
            t!("⚠ La broche peut démarrer, un laser s'allumer : retire l'outil et reste à côté de l'arrêt d'urgence.",
               "⚠ The spindle can start, a laser can light: remove the tool and stay next to the emergency stop.")
        };
        ui.label(RichText::new(warn).color(AMBER));
        if !ok && was.is_none() {
            ui.label(
                RichText::new(t!(
                    "Possible seulement machine au repos, broche et arrosage éteints.",
                    "Only with the machine at rest, spindle and coolant off."
                ))
                .color(DIM),
            );
        }
        // bit, name, what it does
        let mut outs: Vec<(u16, String, String)> = Vec::new();
        if mach3 {
            for n in 0..4u16 {
                let used = [
                    t!("broche M3", "spindle M3"),
                    t!("broche M4", "spindle M4"),
                    t!("arrosage M8", "flood M8"),
                    t!("brouillard M7", "mist M7"),
                ];
                let what: Vec<String> = used
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| {
                        self.grbl
                            .get(&(640 + *i as u32))
                            .is_some_and(|v| *v == (n + 1) as f64)
                    })
                    .map(|u| u.1)
                    .collect();
                let what = if what.is_empty() {
                    t!("libre", "free")
                } else {
                    what.join(", ")
                };
                outs.push((1 << n, format!("OUT{}", n + 1), what));
            }
        } else {
            // plasma: M3 is the torch, never lit from here
            if !self.settings.plasma() {
                outs.push((CW, "M3".into(), t!("broche horaire", "spindle CW")));
                outs.push((CCW, "M4".into(), t!("broche antihoraire", "spindle CCW")));
            }
            outs.push((FLOOD, "M8".into(), t!("arrosage", "flood")));
            outs.push((
                MIST,
                "M7".into(),
                t!("brouillard (si la carte l'a)", "mist (if the board has it)"),
            ));
            // FluidNC does not tell how many user outputs it has
            let aux = if self.caps.firmware == Firmware::FluidNc {
                4
            } else {
                self.diag.aux
            };
            for n in 0..aux {
                outs.push((
                    1 << (AUX + n),
                    format!("M64 P{n}"),
                    t!("sortie utilisateur", "user output"),
                ));
            }
        }
        for (bit, name, what) in outs {
            ui.horizontal(|ui| {
                let on = was.is_some_and(|t| t.on & bit != 0);
                let r = ui
                    .add_enabled_ui(was.is_some(), |ui| {
                        tc::lamp(ui, &name, on, vec2(150.0, 42.0))
                    })
                    .inner;
                if r.clicked() {
                    if let Some(t) = &mut test {
                        t.on ^= bit;
                        // one direction at a time
                        if !mach3 && bit & (CW | CCW) != 0 {
                            t.on &= !((CW | CCW) & !bit);
                        }
                    }
                }
                ui.label(
                    RichText::new(if on { "ON" } else { "OFF" })
                        .strong()
                        .color(if on { theme::ETAT_RUN } else { DIM }),
                );
                ui.label(RichText::new(what).color(DIM));
            });
        }
        if mach3 || !self.settings.plasma() {
            ui.add_space(6.0);
            ui.label(if mach3 {
                t!(
                    "Commande de vitesse (borne AVI)",
                    "Speed command (AVI terminal)"
                )
            } else {
                t!("Vitesse de broche (S)", "Spindle speed (S)")
            });
            let duty = was.map_or(0, |t| t.duty);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for p in [0u16, 25, 50, 75, 100] {
                    let mut d = duty;
                    let hit = ui
                        .add_enabled_ui(was.is_some(), |ui| {
                            tc::choice(ui, &mut d, p * 10, &format!("{p} %"), vec2(70.0, 42.0))
                        })
                        .inner;
                    if let (true, Some(t)) = (hit, &mut test) {
                        t.duty = d;
                    }
                }
            });
            let f = duty as f64 / 1000.0;
            ui.label(
                RichText::new(t!(
                    "{:.0} tr/min demandés, environ {:.1} V si la sortie est en 0-10 V",
                    "{:.0} rpm asked for, about {:.1} V if the output is 0-10 V",
                    f * self.diag_rpm(),
                    f * 10.0
                ))
                .color(DIM),
            );
        }
        ui.label(RichText::new(if mach3 {
            t!("Tout s'éteint si tu quittes la page, au RESET, ou si le logiciel ne répond plus pendant 1 s.",
               "Everything goes off when you leave the page, at RESET, or when the software stops answering for 1 s.")
        } else {
            t!("Tout s'éteint si tu quittes la page. Si le logiciel ou le câble lâche, une carte GRBL garde ses sorties : utilise l'arrêt d'urgence.",
               "Everything goes off when you leave the page. If the software or the cable fails, a GRBL board keeps its outputs: use the emergency stop.")
        }).color(DIM));
        if test != was {
            self.diag_set(test);
        }
    }

    fn diag_board(&self, ui: &mut egui::Ui) {
        tc::section(ui, &t!("CARTE", "BOARD"));
        let s = &self.st;
        let d = &self.diag;
        let mut l: Vec<(String, String)> = Vec::new();
        let mut row = |a: String, b: String| l.push((a, b));
        let kind = if self.caps.variant.is_empty() {
            "GRBL"
        } else {
            &self.caps.variant
        };
        row(
            t!("Contrôleur", "Controller"),
            format!("{kind} {}", self.caps.version),
        );
        row("Port".into(), self.port.clone());
        let sub = if s.sub.is_empty() {
            String::new()
        } else {
            format!(":{}", s.sub)
        };
        row(t!("État", "State"), format!("{}{sub}", s.state));
        if let Some(b) = s.board {
            let t = match b[4] {
                0 => t!("désarmée", "disarmed"),
                1 => t!("prête", "ready"),
                2 => "jog".into(),
                4 => "homing".into(),
                5 => t!("palpage", "probing"),
                6 | 7 => t!("programme", "program"),
                n => format!("{n}"),
            };
            row(t!("État de la carte", "Board state"), t);
            row(
                t!("Sorties 4 3 2 1", "Outputs 4 3 2 1"),
                format!("{:04b}", b[2] & 15),
            );
            row(
                t!("Commande de broche", "Spindle command"),
                format!("{:.1} %", b[3] as f64 / 10.0),
            );
            row(t!("Blocs en attente", "Blocks waiting"), b[5].to_string());
        } else {
            let on: Vec<&str> = [('S', "M3"), ('C', "M4"), ('F', "M8"), ('M', "M7")]
                .into_iter()
                .filter(|(c, _)| s.acc.contains(*c))
                .map(|x| x.1)
                .collect();
            let on = if on.is_empty() {
                "—".into()
            } else {
                on.join(" ")
            };
            row(t!("Sorties actives", "Outputs on"), on);
        }
        row(
            t!("Broche", "Spindle"),
            match s.rpm_real {
                Some(r) => t!(
                    "{:.0} tr/min, mesuré {r:.0}",
                    "{:.0} rpm, measured {r:.0}",
                    s.spindle
                ),
                None => t!("{:.0} tr/min demandés", "{:.0} rpm asked for", s.spindle),
            },
        );
        if let (Some(a), Some(b)) = (d.times.front(), d.times.back()) {
            let n = (d.times.len() - 1) as f64 / (*b - *a).as_secs_f64().max(1e-3);
            row(
                t!("Réponses", "Answers"),
                t!(
                    "{n:.0} /s, il y a {} ms",
                    "{n:.0} /s, {} ms ago",
                    b.elapsed().as_millis()
                ),
            );
        }
        row(t!("Avance", "Feed"), format!("{:.0} mm/min", s.feed));
        row(
            "Overrides F / R / S".into(),
            format!("{} / {} / {} %", s.ov[0], s.ov[1], s.ov[2]),
        );
        for (k, ax) in self.caps.axis_list().iter().enumerate().take(6) {
            let v = if k < 3 { s.mpos[k] } else { s.rm[k - 3] };
            let steps = self
                .grbl
                .get(&(100 + k as u32))
                .map(|n| format!("   {:.0} {}", v * n, t!("pas", "steps")));
            row(
                format!("{} machine", ax.letter),
                format!("{v:.3}{}", steps.unwrap_or_default()),
            );
        }
        row(
            t!("Dernière alarme", "Last alarm"),
            self.alarm.map_or("—".into(), |n| format!("ALARM:{n}")),
        );
        egui::Grid::new("diag-board")
            .striped(true)
            .num_columns(2)
            .spacing([12.0, 7.0])
            .show(ui, |ui| {
                for (a, b) in l {
                    ui.label(RichText::new(a).color(DIM));
                    ui.monospace(b);
                    ui.end_row();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{act, pump, test_app};
    use super::*;

    #[test]
    fn lignes_de_test_grbl() {
        let t = |on, duty| Test { on, duty };
        let go = |a, b| grbl_lines(a, b, 10000.0).join(" ");
        assert_eq!(go(t(0, 0), t(CW, 500)), "M3S5000");
        assert_eq!(go(t(CW, 500), t(CCW, 500)), "M5 M4S5000");
        assert_eq!(go(t(FLOOD | MIST, 0), t(MIST, 0)), "M9 M7");
        assert_eq!(go(t(0, 0), t(1 << (AUX + 2), 0)), "M64P2");
        // the speed alone starts nothing
        assert_eq!(go(t(0, 0), t(0, 1000)), "");
        // the end of the test switches everything off
        assert_eq!(go(t(CW | FLOOD | 1 << AUX, 800), t(0, 0)), "M5 S0 M9 M65P0");
    }

    /// Outputs of a board: on by hand, off when the page is left, never after a RESET.
    #[test]
    fn test_des_sorties() {
        for port in [MACH3_SIM, SIM_PORT] {
            let ctx = egui::Context::default();
            let mut app = test_app();
            app.port = port.into();
            app.connect(&ctx);
            assert!(pump(&mut app, &ctx, 10, |a| a.grbl_ready
                && a.grbl.contains_key(&30)
                && a.st.state != "Déconnecté"));
            app.send(Cmd::Line("$X".into()));
            assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
            let on = |a: &App| {
                a.st.board
                    .map_or(a.st.acc.contains('S'), |b| b[2] == 1 && b[3] == 500)
            };
            (app.splash_done, app.screen, app.mach_sub) =
                (true, Screen::Machine, MachSub::Diagnostic);
            assert!(app.diag_allowed(), "{port}");
            app.diag_set(Some(Test { on: 1, duty: 500 }));
            assert!(pump(&mut app, &ctx, 5, on), "{port}: on");
            // the last output off: the test itself goes on, even if the report comes later
            app.diag_set(Some(Test::default()));
            app.diag_tick(&ctx);
            assert!(app.diag.test.is_some(), "{port}");
            app.diag_set(Some(Test { on: 1, duty: 500 }));
            assert!(pump(&mut app, &ctx, 5, on), "{port}: on");
            app.ask_close();
            assert!(app.closing.is_none(), "not closed with an output on");
            app.screen = Screen::Memory;
            app.diag_tick(&ctx);
            assert!(app.diag.test.is_none());
            assert!(pump(&mut app, &ctx, 5, |a| !on(a)), "{port}: off");
            app.screen = Screen::Machine;
            app.diag_set(Some(Test { on: 1, duty: 500 }));
            assert!(pump(&mut app, &ctx, 5, on), "{port}: on again");
            act(&mut app, &ctx, UiAct::Reset);
            assert!(app.diag.test.is_none());
            assert!(
                pump(&mut app, &ctx, 5, |a| !on(a)),
                "{port}: off after RESET"
            );
            app.send(Cmd::Disconnect);
        }
    }

    /// Test on, then `what`: the outputs seen afterwards while the page goes on.
    fn after(port: &str, what: impl FnOnce(&mut App)) -> (Vec<bool>, App) {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.port = port.into();
        app.connect(&ctx);
        assert!(pump(&mut app, &ctx, 10, |a| a.grbl_ready
            && a.grbl.contains_key(&30)
            && a.st.state != "Déconnecté"));
        app.send(Cmd::Line("$X".into()));
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
        (app.splash_done, app.screen, app.mach_sub) = (true, Screen::Machine, MachSub::Diagnostic);
        let on = |a: &App| a.st.board.map_or(a.st.acc.contains('S'), |b| b[2] == 1);
        app.diag_set(Some(Test { on: 1, duty: 500 }));
        assert!(pump(&mut app, &ctx, 5, on), "{port}: on");
        what(&mut app);
        let (mut seen, t) = (vec![], Instant::now());
        while t.elapsed() < Duration::from_secs(2) {
            app.poll_events();
            app.diag_tick(&ctx);
            if seen.last() != Some(&on(&app)) {
                seen.push(on(&app));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        (seen, app)
    }

    /// Once off, the outputs never come back by themselves, and the page says so.
    #[test]
    fn rien_ne_se_rallume_seul() {
        let line = |l: &'static str| move |a: &mut App| a.send(Cmd::Line(l.into()));
        let (seen, app) = after(MACH3_SIM, |_| {
            std::thread::sleep(Duration::from_millis(1700))
        });
        assert!(
            !seen.windows(2).any(|w| w == [false, true]),
            "frozen: {seen:?}"
        );
        assert!(app.diag.test.is_none());
        let (seen, app) = after(MACH3_SIM, line("$X"));
        assert_eq!(seen, [true, false], "UNLOCK");
        assert!(app.diag.test.is_none());
        let (seen, app) = after(SIM_PORT, line("M5"));
        assert_eq!(seen, [true, false], "STOP");
        assert!(app.diag.test.is_none());
        // nothing happens: the test goes on
        for port in [MACH3_SIM, SIM_PORT] {
            let (seen, mut app) = after(port, |_| {});
            assert_eq!(seen, [true], "{port}");
            assert!(app.diag.test.is_some());
            act(&mut app, &egui::Context::default(), UiAct::Disconnect);
            assert!(app.start_note.take().is_some(), "{port}: not disconnected");
            assert!(!pump(&mut app, &egui::Context::default(), 1, |a| !a.connected()));
        }
    }
}
