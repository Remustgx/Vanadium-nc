//! Automatic tool changer (#15): RapidChange ATC run by the `m6_macro` of FluidNC. The
//! macro does the change; VANADIUM sends `M6`, follows it, and keeps what the board does
//! not tell: the pockets, and whether the tool in the spindle is known.

use super::*;
use crate::core::{yaml::Entry, Firmware};

/// `M6` running in the board.
pub(super) struct AtcRun {
    from: u32,
    to: u32,
    /// Running time, without the holds of the macro (it waits for the operator).
    spent: Duration,
    last: Instant,
    /// Length offset read after the change.
    pub(super) h: Option<f64>,
    ov: [u32; 3],
}

/// Spindle of the FluidNC config that has an `m6_macro`: (section, macro, can turn in M4).
fn macro_spindle(yaml: &[Entry]) -> Option<(String, String, bool)> {
    let of = |s: &str, k: &str| {
        let p = format!("{s}/{k}");
        yaml.iter()
            .find(|e| e.path.trim_start_matches('/').eq_ignore_ascii_case(&p))
            .map(|e| e.value.trim().trim_matches('"').to_string())
            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("NO_PIN"))
    };
    yaml.iter().find_map(|e| {
        let s = e
            .path
            .trim_start_matches('/')
            .strip_suffix("/m6_macro")?
            .to_string();
        let m = of(&s, "m6_macro")?;
        // same rule as FluidNC (`is_reversable`)
        let rev = match s.to_lowercase().as_str() {
            "nospindle" | "laser" | "plasmaspindle" => false,
            "pwm" | "besc" | "dac" | "relay" | "onoff" => of(&s, "direction_pin").is_some(),
            "hbridge" => of(&s, "output_ccw_pin").is_some(),
            _ => true,
        };
        Some((s, m, rev))
    })
}

impl App {
    /// Changer switched on (number of pockets) and a FluidNC board.
    pub(super) fn atc_on(&self) -> bool {
        self.settings.atc_pockets > 0 && self.caps.firmware == Firmware::FluidNc
    }

    fn in_pocket(&self, t: u32) -> bool {
        (1..=self.settings.atc_pockets).contains(&t)
    }

    /// Length measured by the board for the tool in the spindle.
    pub(super) fn atc_h(&self, t: u32) -> Option<Option<f64>> {
        (self.settings.atc_board_h == Some(true)
            && self.settings.atc_pockets > 0
            && self.in_pocket(t)
            && t == self.settings.current_tool)
            .then_some(self.settings.atc_h)
    }

    /// The board measures this tool at its change: its length in the table is not used.
    pub(super) fn atc_measures(&self, t: u32) -> bool {
        self.atc_on() && self.settings.atc_board_h == Some(true) && self.in_pocket(t)
    }

    /// Why the changer can't be used now.
    fn atc_problem(&self) -> Option<String> {
        let s = &self.settings;
        if s.atc_unknown {
            return Some(self.atc_unknown_text());
        }
        match macro_spindle(&self.yaml) {
            None => {
                return Some(t!(
                    "pas de m6_macro dans la config FluidNC ($CD)",
                    "no m6_macro in the FluidNC config ($CD)"
                ))
            }
            Some((n, _, false)) => {
                return Some(t!(
                    "la broche {n} ne tourne pas à l'envers (M4) : impossible de dévisser",
                    "the spindle {n} can't turn backwards (M4): no way to unscrew"
                ))
            }
            _ => {}
        }
        if s.atc_board_h.is_none() {
            return Some(t!(
                "choisir d'abord qui donne la longueur des outils (page TOOL › ATC)",
                "first choose what gives the tool lengths (page TOOL › ATC)"
            ));
        }
        match self.home_rule() {
            HomeSet::Ok => None,
            HomeSet::Warn(w) | HomeSet::Blocked(w) => Some(w),
        }
    }

    fn atc_unknown_text(&self) -> String {
        t!(
            "OUTIL EN BROCHE INCONNU après un changement interrompu : page TOOL › ATC, indiquer l'outil réellement en broche",
            "TOOL IN THE SPINDLE UNKNOWN after an interrupted change: page TOOL › ATC, tell which tool is really in the spindle"
        )
    }

    /// Change to T`t` by the changer: None = by hand, as without a changer.
    pub(super) fn atc_route(&self, t: u32) -> Option<Result<(), String>> {
        if !self.atc_on() {
            return None;
        }
        let cur = self.settings.current_tool;
        let (here, there) = (cur == 0 || self.in_pocket(cur), t == 0 || self.in_pocket(t));
        if self.settings.atc_unknown {
            return Some(Err(self.atc_unknown_text()));
        }
        Some(match (here, there) {
            (false, false) => return None,
            (true, false) if cur == 0 => return None,
            (true, false) => Err(t!(
                "T{t} n'a pas de pochette. Ranger d'abord T{cur} (T0 M6), puis monter T{t} à la main",
                "T{t} has no pocket. Put T{cur} back first (T0 M6), then mount T{t} by hand"
            )),
            (false, true) => Err(t!(
                "T{cur} en broche n'a pas de pochette. L'enlever à la main, puis indiquer BROCHE VIDE (page TOOL › ATC)",
                "T{cur} in the spindle has no pocket. Remove it by hand, then choose EMPTY SPINDLE (page TOOL › ATC)"
            )),
            _ if self.settings.atc_empty.contains(&t) => Err(t!(
                "la pochette {t} est vide",
                "pocket {t} is empty"
            )),
            _ => self.atc_problem().map_or(Ok(()), Err),
        })
    }

    /// Starts the change. The current tool is told to the board first (M61): after a
    /// restart it believes the spindle empty and would push it on a tool.
    pub(super) fn atc_change(&mut self, t: u32, from_file: bool, inch: Option<bool>) {
        let g = |s: String| Step::G(s);
        let mut v = vec![
            g("M5".into()),
            g(format!("M61Q{}", self.settings.current_tool)),
            Step::Sync,
            Step::Atc(t),
            Step::Sync,
            g("$#".into()),
            Step::Sync,
        ];
        if !self.atc_measures(t) {
            v.push(g(match self.tool_h(t) {
                Some(h) => format!("G43.1Z{h:.4}"),
                None => "G49".into(),
            }));
        }
        v.push(Step::SetTool(t));
        if from_file {
            v.push(Step::ResumeFile);
        }
        let inch = inch.unwrap_or_else(|| self.modal.inch());
        self.start_routine(t!("Changement d'outil T{t}", "Tool change T{t}"), v, inch);
    }

    /// Step of the routine: M6 leaves, feed and spindle at 100 % for its torque.
    pub(super) fn atc_go(&mut self, t: u32) {
        let ov = self.st.ov;
        for b in [rt::FEED_100, rt::SPINDLE_100] {
            self.send(Cmd::Realtime(b));
        }
        self.atc_run = Some(AtcRun {
            from: self.settings.current_tool,
            to: t,
            spent: Duration::ZERO,
            last: Instant::now(),
            h: None,
            ov,
        });
        self.send(Cmd::Line(format!("T{t}M6")));
    }

    /// The change ended without an error.
    pub(super) fn atc_done(&mut self) {
        let Some(r) = self.atc_run.take() else { return };
        self.settings.atc_h = r.h;
        for b in ov_bytes(r.ov) {
            self.send(Cmd::Realtime(b));
        }
        let m = t!("Changeur : T{} → T{}", "Changer: T{} → T{}", r.from, r.to);
        self.log(format!("[{m}]"));
        self.hist("OUTIL", r.to, m);
    }

    /// The change did not end well: nobody knows which tool is in the spindle. The
    /// program is dropped, never resumed by itself.
    pub(super) fn atc_fail(&mut self, why: &str) {
        let Some(r) = self.atc_run.take() else { return };
        self.settings.atc_unknown = true;
        self.settings.atc_h = None;
        self.routine = None;
        if self.streaming {
            self.send(Cmd::AbortFile);
        }
        let m = t!(
            "Changement d'outil T{} → T{} interrompu (pochettes {} et {}) : {why}",
            "Tool change T{} → T{} interrupted (pockets {} and {}): {why}",
            r.from,
            r.to,
            r.from,
            r.to
        );
        self.hist("OUTIL", r.to, m.clone());
        self.show_refusal(m);
    }

    /// Text of the board during the change: an error of the macro stops everything.
    pub(super) fn atc_rx(&mut self, line: &str) {
        if self.atc_run.is_some() && line.starts_with("[MSG:ERR") {
            self.send(Cmd::Realtime(rt::FEED_HOLD));
            self.held_stop = true;
            self.atc_fail(line);
        }
    }

    /// Maximum time of a change, called at every frame.
    pub(super) fn atc_tick(&mut self) {
        let hold = self.st.state == "Hold";
        let Some(r) = &mut self.atc_run else { return };
        let dt = r.last.elapsed();
        r.last = Instant::now();
        if !hold {
            r.spent += dt;
        }
        if r.spent.as_secs_f64() > self.settings.atc_timeout {
            self.send(Cmd::SoftReset);
            self.reset_sent = true;
            self.atc_fail(&t!(
                "plus long que {:.0} s, RESET envoyé",
                "longer than {:.0} s, RESET sent",
                self.settings.atc_timeout
            ));
        }
    }

    /// FEED HOLD and overrides wait during a change: stopping the spindle or the feed in
    /// the thread of the nut would block it. RESET always goes.
    pub(super) fn atc_blocks(&self, c: &Cmd) -> bool {
        self.atc_run.is_some()
            && matches!(c, Cmd::Realtime(b) if *b == rt::FEED_HOLD || (0x90..=0x9e).contains(b))
    }

    /// Messages of the top bar.
    pub(super) fn atc_note(&self) -> Option<(bool, String)> {
        if let Some(r) = &self.atc_run {
            let m = if self.st.state == "Hold" {
                t!(
                    "la macro attend : lire son message, puis CYCLE START",
                    "the macro is waiting: read its message, then CYCLE START"
                )
            } else {
                t!(
                    "FEED HOLD et corrections bloqués, RESET actif",
                    "FEED HOLD and overrides blocked, RESET active"
                )
            };
            return Some((
                false,
                t!(
                    "CHANGEMENT D'OUTIL T{} → T{} EN COURS ({:.0} s) · {m}",
                    "TOOL CHANGE T{} → T{} RUNNING ({:.0} s) · {m}",
                    r.from,
                    r.to,
                    r.spent.as_secs_f64()
                ),
            ));
        }
        (self.settings.atc_unknown && self.settings.atc_pockets > 0)
            .then(|| (true, self.atc_unknown_text()))
    }

    /// A program does not start with an unknown tool in the spindle, nor without the
    /// length that only the macro can measure.
    pub(super) fn atc_block(&self) -> Option<String> {
        if !self.atc_on() {
            return None;
        }
        if self.settings.atc_unknown {
            return Some(self.atc_unknown_text());
        }
        let t = self.settings.current_tool;
        (self.atc_measures(t) && self.settings.atc_h.is_none()).then(|| {
            t!(
                "Longueur de T{t} inconnue : le ranger puis le recharger (page TOOL › ATC), la macro le mesurera",
                "Length of T{t} unknown: unload it, then load it again (page TOOL › ATC), the macro will measure it"
            )
        })
    }

    /// Tools of a program that the changer will not be able to load (CHECK, warnings).
    pub(super) fn atc_warnings(&self, lines: &[String]) -> Vec<Problem> {
        if !self.atc_on() {
            return vec![];
        }
        let (mut v, mut seen, mut t) = (vec![], vec![], 0);
        for (i, l) in lines.iter().enumerate() {
            t = gcode::t_word(l).unwrap_or(t);
            if !gcode::has_m(l, 6.0) || t == 0 || seen.contains(&t) {
                continue;
            }
            seen.push(t);
            let why = if !self.in_pocket(t) {
                t!(
                    "T{t} sans pochette : changement à la main, broche vide avant (T0 M6)",
                    "T{t} without a pocket: change by hand, empty spindle first (T0 M6)"
                )
            } else if self.settings.atc_empty.contains(&t) {
                t!("T{t} : sa pochette est vide", "T{t}: its pocket is empty")
            } else if !self.tools.iter().any(|x| x.num == t) {
                t!(
                    "T{t} n'est pas dans la table d'outils",
                    "T{t} is not in the tool table"
                )
            } else {
                continue;
            };
            v.push(Problem {
                line: i,
                code: format!("T{t}"),
                reason: why,
            });
        }
        v
    }

    /// TOOL › ATC.
    pub(super) fn screen_atc(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let free = self.can_move() && self.st.state == "Idle";
        let cur = self.settings.current_tool;
        let red = Color32::from_rgb(255, 110, 90);
        tc::section(
            ui,
            &t!(
                "CHANGEUR D'OUTILS (RapidChange, FluidNC)",
                "TOOL CHANGER (RapidChange, FluidNC)"
            ),
        );
        match macro_spindle(&self.yaml) {
            Some((s, m, _)) => ui.label(t!(
                "Le changement est fait par la macro de la carte ({s}/m6_macro : {m}). Positions, vitesses, couvercle et capteur : réglés dans cette macro, la carte ne permet pas de les lire ici.",
                "The change is done by the macro of the board ({s}/m6_macro: {m}). Positions, speeds, cover and sensor: set in this macro, the board does not let them be read here."
            )),
            None => ui.label(RichText::new(t!(
                "Aucune m6_macro dans la config FluidNC : rien à lancer. Elle se crée avec les outils de RapidChange.",
                "No m6_macro in the FluidNC config: nothing to run. It is made with the RapidChange tools."
            )).color(AMBER)),
        };
        ui.label(
            RichText::new(t!(
            "Expérimental, pas essayé sur une machine. L'outil n va toujours dans la pochette n.",
            "Experimental, not tried on a machine. Tool n always goes in pocket n."
        ))
            .color(AMBER),
        );
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            if self.settings.atc_unknown {
                ui.label(RichText::new(self.atc_unknown_text()).strong().size(17.0).color(red));
                for l in [
                    t!("1. Fermer l'alarme (UNLOCK), sans relancer le programme.", "1. Clear the alarm (UNLOCK), without starting the program again."),
                    t!("2. Vérifier que la broche est arrêtée, puis monter Z au jog jusqu'à dégager le magasin.", "2. Make sure the spindle is stopped, then jog Z up until clear of the magazine."),
                    t!("3. Regarder la broche et les deux pochettes, serrer ou enlever l'outil à la main.", "3. Look at the spindle and both pockets, tighten or remove the tool by hand."),
                    t!("4. Toucher ci-dessous l'outil réellement en broche.", "4. Touch below the tool that is really in the spindle."),
                    t!("5. ZERO RET ($H), corriger les pochettes, puis RESTART du programme si voulu.", "5. ZERO RET ($H), correct the pockets, then RESTART the program if wanted."),
                ] {
                    ui.label(l);
                }
                ui.add_space(6.0);
            }
            let s = &mut self.settings;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t!("En broche : {}", "In the spindle: {}", if s.atc_unknown { "?".into() } else if cur == 0 { t!("vide", "empty") } else { format!("T{cur}") })).strong().size(19.0));
                ui.label(t!("Changer ici sans bouger la machine :", "Change here without moving the machine:"));
                if tc::btn(ui, &t!("BROCHE VIDE", "EMPTY SPINDLE"), vec2(150.0, 46.0), CARD_HI, free).clicked() {
                    a.ui.push(UiAct::AtcTell(0));
                }
                for n in 1..=s.atc_pockets {
                    if tc::btn(ui, &format!("T{n}"), vec2(56.0, 46.0), CARD_HI, free).clicked() {
                        a.ui.push(UiAct::AtcTell(n));
                    }
                }
            });
            ui.separator();
            egui::Grid::new("atc-set").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                let l = t!("Nombre de pochettes (0 = pas de changeur)", "Number of pockets (0 = no changer)");
                ui.label(&l);
                if tc::int_field(ui, &mut s.atc_pockets, &NumSpec::new(&l, 0).range(0.0, 32.0)) {
                    a.ui.push(UiAct::ToolsChanged);
                }
                ui.end_row();
                ui.label(t!("Longueur des outils", "Tool lengths"));
                ui.horizontal(|ui| {
                    let sz = vec2(210.0, 44.0);
                    tc::choice(ui, &mut s.atc_board_h, Some(true), &t!("MESURÉE PAR LA MACRO", "MEASURED BY THE MACRO"), sz);
                    tc::choice(ui, &mut s.atc_board_h, Some(false), &t!("TABLE TOOL (H)", "TOOL TABLE (H)"), sz);
                });
                ui.end_row();
                let l = t!("Durée maximum d'un changement (s)", "Maximum time of a change (s)");
                ui.label(&l);
                tc::num_field(ui, &mut s.atc_timeout, &NumSpec::new(&l, 0).range(10.0, 900.0));
                ui.end_row();
            });
            if s.atc_pockets == 0 {
                return;
            }
            ui.add_space(8.0);
            if let Some(w) = self.atc_problem().filter(|_| !self.settings.atc_unknown) {
                ui.label(RichText::new(format!("⚠ {w}")).color(red));
            }
            tc::section(ui, &t!("POCHETTES", "POCKETS"));
            egui::Grid::new("atc-pockets").striped(true).num_columns(4).spacing([14.0, 8.0]).show(ui, |ui| {
                for n in 1..=self.settings.atc_pockets {
                    let desc = self.tools.iter().find(|x| x.num == n).map(|x| x.desc.clone());
                    ui.label(RichText::new(format!("{n}")).strong().size(18.0));
                    ui.label(desc.unwrap_or_else(|| t!("(pas dans la table)", "(not in the table)")));
                    let empty = self.settings.atc_empty.contains(&n);
                    if n == cur && !self.settings.atc_unknown {
                        ui.label(RichText::new(t!("EN BROCHE", "IN SPINDLE")).strong().color(CYAN));
                        if tc::btn(ui, &t!("RANGER", "UNLOAD"), vec2(130.0, 44.0), CARD_HI, free).clicked() {
                            a.ui.push(UiAct::ToolChange(0));
                        }
                    } else {
                        let l = if empty { t!("VIDE", "EMPTY") } else { t!("OCCUPÉE", "FULL") };
                        if tc::btn(ui, &l, vec2(130.0, 44.0), if empty { CARD_HI } else { tc::ACCENT_BG }, true).clicked() {
                            a.ui.push(UiAct::AtcPocket(n));
                        }
                        if tc::btn(ui, &t!("CHARGER T{n}", "LOAD T{n}"), vec2(130.0, 44.0), CARD_HI, free && !empty).clicked() {
                            a.ui.push(UiAct::ToolChange(n));
                        }
                    }
                    ui.end_row();
                }
            });
        });
    }

    /// The operator says which tool is in the spindle. Nothing moves.
    pub(super) fn atc_tell(&mut self, t: u32) {
        let s = &mut self.settings;
        s.current_tool = t;
        s.atc_unknown = false;
        s.atc_h = None;
        s.atc_empty.retain(|n| *n != t);
        // the length of the tool before must not stay: G49, or its H of the table
        let l = match self.tool_h(t) {
            Some(h) => format!("G21G43.1Z{h:.4}"),
            None => "G49".into(),
        };
        self.send_free(Cmd::Line(l));
        let m = t!(
            "Outil en broche indiqué par l'opérateur : T{t}",
            "Tool in the spindle told by the operator: T{t}"
        );
        self.log(format!("[{m}]"));
        self.hist("OUTIL", t, m);
        self.recheck_mem();
    }

    pub(super) fn atc_pocket(&mut self, n: u32) {
        let e = &mut self.settings.atc_empty;
        if e.contains(&n) {
            e.retain(|x| *x != n);
        } else {
            e.push(n);
        }
        self.recheck_mem();
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{act, pump, refusal, test_app};
    use super::*;

    fn fluid(ctx: &egui::Context) -> App {
        egui_extras::install_image_loaders(ctx);
        style_ctx(ctx);
        let mut app = test_app();
        app.port = link::SIM_FAMILY
            .iter()
            .find(|(_, k)| *k == crate::sim::SimKind::Fluid)
            .unwrap()
            .0
            .to_string();
        app.know_mill();
        app.connect(ctx);
        assert!(pump(&mut app, ctx, 10, |a| a.grbl_ready
            && !a.yaml.is_empty()
            && a.st.state != "Déconnecté"));
        app.splash_done = true;
        app.send(Cmd::Line("$X".into()));
        assert!(pump(&mut app, ctx, 5, |a| a.st.state == "Idle"));
        app.homed = true;
        app.settings.atc_pockets = 8;
        app.settings.atc_board_h = Some(true);
        app.atc_seen = true;
        app
    }

    fn draw(app: &mut App, ctx: &egui::Context) {
        app.screen = Screen::Tool;
        app.atc_page = true;
        let _ = ctx.run(crate::capture::input(1400.0, 900.0, 0.2), |c| app.frame(c));
    }

    /// Program with two changes on the FluidNC simulator: followed, length read again,
    /// FEED HOLD and overrides blocked, RESET not; then the refusals.
    #[test]
    fn changeur_programme() {
        let ctx = egui::Context::default();
        let mut app = fluid(&ctx);
        app.load_text(
            "p.nc".into(),
            None,
            "T3 M6\nG0 X-1 Y-1\nT5 M6\nG0 X-2 Y-2\nM30",
        );
        app.start_file(0, vec![], 0);
        assert!(pump(&mut app, &ctx, 10, |a| a.atc_run.is_some()));
        assert!(app.atc_note().unwrap().1.contains("T0 → T3"));
        assert!(app.atc_blocks(&Cmd::Realtime(rt::FEED_HOLD)));
        assert!(app.atc_blocks(&Cmd::Realtime(rt::FEED_PLUS_10)));
        assert!(!app.atc_blocks(&Cmd::Realtime(rt::CYCLE_START)));
        assert!(!app.atc_blocks(&Cmd::SoftReset) && !app.can_move());
        draw(&mut app, &ctx);
        let mut mid = None;
        assert!(pump(&mut app, &ctx, 25, |a| {
            if a.settings.current_tool == 3 {
                mid.get_or_insert(a.tool_h(3));
            }
            !a.streaming && a.st.state == "Idle"
        }));
        assert_eq!(mid, Some(Some(-3.0)), "length measured by the board");
        assert_eq!(app.settings.current_tool, 5);
        assert_eq!(app.tool_h(5), Some(-5.0));
        assert!(!app.settings.atc_unknown && app.atc_run.is_none());
        // the last status report may be older than the end of the program
        assert!(pump(&mut app, &ctx, 3, |a| {
            (a.st.mpos[0] - a.st.wco[0] + 2.0).abs() < 1e-3
        }));

        // refusals: nothing is sent
        let no = |app: &mut App, t: u32, why: &str| {
            app.start_note = None;
            app.tool_change(t, false, None);
            assert!(
                app.routine.is_none() && refusal(app).contains(why),
                "{why}: {}",
                refusal(app)
            );
        };
        no(&mut app, 12, "pas de pochette");
        act(&mut app, &ctx, UiAct::AtcPocket(2));
        no(&mut app, 2, "vide");
        app.homed = false;
        no(&mut app, 4, "homing");
        app.homed = true;
        app.settings.atc_board_h = None;
        no(&mut app, 4, "longueur");
        app.settings.atc_board_h = Some(true);
        let y = std::mem::replace(
            &mut app.yaml,
            crate::core::yaml::parse("PWM:\n  m6_macro: $SD/Run=t.nc\n  direction_pin: NO_PIN\n")
                .unwrap(),
        );
        no(&mut app, 4, "à l'envers");
        app.yaml = y;
        // warnings when the program is loaded
        app.load_text("p.nc".into(), None, "T2 M6\nT12 M6\nM30");
        let w: Vec<_> = app.warnings.iter().map(|w| w.code.clone()).collect();
        assert!(w.contains(&"T2".to_string()) && w.contains(&"T12".to_string()));
        // no changer: by hand as before
        app.settings.atc_pockets = 0;
        assert!(app.atc_route(4).is_none() && app.tool_h(5).is_none());
    }

    /// Sensor failure (T8 of the simulator) and change too long: the program is dropped,
    /// nothing starts again before the operator says which tool is there.
    #[test]
    fn changeur_echec() {
        for late in [false, true] {
            let ctx = egui::Context::default();
            let mut app = fluid(&ctx);
            if late {
                app.settings.atc_timeout = 0.5;
            }
            app.load_text("p.nc".into(), None, "T8 M6\nG0 X-1 Y-1\nM30");
            app.start_file(0, vec![], 0);
            assert!(pump(&mut app, &ctx, 15, |a| a.settings.atc_unknown));
            assert!(pump(&mut app, &ctx, 5, |a| !a.streaming));
            assert!(app.atc_run.is_none() && app.routine.is_none());
            assert!(app
                .history
                .iter()
                .any(|h| h.kind == "OUTIL" && h.text.contains("interrompu")));
            draw(&mut app, &ctx);
            app.send(Cmd::Line("$X".into()));
            assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
            app.homed = true;
            app.start_file(0, vec![], 0);
            assert!(!app.streaming && refusal(&app).contains("INCONNU"));
            app.tool_change(3, false, None);
            assert!(app.routine.is_none());
            // told by hand: its length is not known, only the macro measures it
            act(&mut app, &ctx, UiAct::AtcTell(3));
            assert_eq!(app.tool_h(3), None);
            app.start_file(0, vec![], 0);
            assert!(!app.streaming && refusal(&app).contains("Longueur de T3"));
            act(&mut app, &ctx, UiAct::AtcTell(0));
            assert!(!app.settings.atc_unknown && app.settings.current_tool == 0);
            let s = config::Settings::from_text(&app.settings.to_text());
            assert_eq!((s.atc_pockets, s.atc_board_h), (8, Some(true)));
        }
    }
}
