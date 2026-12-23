//! Routines: step sequences sent by the software (probing, tool change M6, WARM-UP…)
//! and the M6 of a program.

use super::*;

impl App {
    pub(super) fn start_routine(&mut self, name: String, steps: Vec<Step>, inch: bool) {
        if !self.connected() {
            return;
        }
        if self.settings.lathe() {
            // warm-up, tool change, probing: all go up in Z to be clear of the part
            self.show_refusal(t!(
                "« {name} » n'existe pas encore pour le tour (il monte en Z pour se dégager)",
                "“{name}” is not made for the lathe yet (it goes up in Z to be clear)"
            ));
            return;
        }
        if self.routine.is_some() {
            self.log(tr("[Une routine est déjà en cours]"));
            return;
        }
        if self.op_pause.as_ref().is_some_and(|p| !p.returning) {
            let w = t!(
                "PAUSE : « {name} » interdit pendant la pause (jog seulement)",
                "PAUSE: “{name}” not allowed during the pause (jog only)"
            );
            self.log(format!("[{w}]"));
            self.hist("PAUSE", 0, w);
            return;
        }
        self.log(format!("[Routine : {name}]"));
        self.routine = Some(Routine::new(name, steps, inch));
    }

    /// Tool change, unless its macro moves in machine coordinates without homing.
    pub(super) fn tool_change(&mut self, t: u32, from_file: bool, inch: Option<bool>) {
        match self.atc_route(t).filter(|_| self.connected()) {
            None => {}
            Some(Err(w)) => {
                self.tool_change_refused(t, from_file, &w);
                return;
            }
            // nothing to do: no M6 to the tool already there
            Some(Ok(())) if t == self.settings.current_tool => {
                if from_file {
                    self.send(Cmd::ResumeFile);
                }
                return;
            }
            Some(Ok(())) if !self.atc_seen => {
                self.confirm = Some(Confirm {
                    title: t!("Premier changement automatique T{t}", "First automatic change T{t}"),
                    text: t!(
                        "La machine va aller seule au magasin.\n\nVérifier : zone du changeur libre, couvercle dégagé, T{t} dans la pochette {t}, pochette de l'outil en broche vide.\n\nOK : changer l'outil.\nAnnuler : ne rien bouger (un programme en cours est arrêté).",
                        "The machine is going to the magazine by itself.\n\nCheck: changer area free, cover clear, T{t} in pocket {t}, pocket of the tool in the spindle empty.\n\nOK: change the tool.\nCancel: nothing moves (a running program is stopped)."
                    ),
                    action: ConfirmAct::AtcFirst {
                        tool: t,
                        from_file,
                        inch,
                    },
                });
                return;
            }
            Some(Ok(())) => {
                self.atc_change(t, from_file, inch);
                return;
            }
        }
        if self.connected() && routines::uses_machine_pos(&self.macro_text("m6")) {
            match self.home_rule() {
                HomeSet::Ok => {}
                HomeSet::Warn(w) => {
                    self.confirm = Some(Confirm {
                        title: t!("Changement d'outil T{t}", "Tool change T{t}"),
                        text: t!(
                            "{w}.\nLa macro M6 bouge en coordonnées machine (G53) : Z peut descendre au lieu de monter.\n\nOK : continuer.\nAnnuler : ne rien bouger (un programme en cours est arrêté).",
                            "{w}.\nThe M6 macro moves in machine coordinates (G53): Z can go down instead of up.\n\nOK: go on.\nCancel: nothing moves (a running program is stopped)."
                        ),
                        action: ConfirmAct::ToolChangeNoHome {
                            tool: t,
                            from_file,
                            inch,
                        },
                    });
                    return;
                }
                HomeSet::Blocked(w) => {
                    self.tool_change_refused(t, from_file, &w);
                    return;
                }
            }
        }
        self.tool_change_go(t, from_file, inch);
    }

    /// Program stopped at its M6: the M5 of the macro will not come, sent here.
    pub(super) fn abort_at_m6(&mut self) {
        self.send(Cmd::AbortFile);
        for l in ["M5", "M9"] {
            self.send(Cmd::Line(l.into()));
        }
    }

    pub(super) fn tool_change_refused(&mut self, t: u32, from_file: bool, why: &str) {
        let m = if from_file {
            self.abort_at_m6();
            t!(
                "Programme arrêté au changement d'outil T{t} : {why}",
                "Program stopped at the tool change T{t}: {why}"
            )
        } else {
            t!(
                "Changement d'outil T{t} refusé : {why}",
                "Tool change T{t} refused: {why}"
            )
        };
        self.log(format!("[{m}]"));
        self.hist("OUTIL", t, m.clone());
        self.start_note = Some((m, Instant::now()));
    }

    pub(super) fn tool_change_go(&mut self, t: u32, from_file: bool, inch: Option<bool>) {
        let h = self.tool_h(t);
        let desc = self
            .tools
            .iter()
            .find(|x| x.num == t)
            .map(|x| x.desc.clone())
            .unwrap_or_default();
        // M6 macro: the one from MACHINE > MACROS if it was edited
        let tpl = self.macro_text("m6");
        let v = routines::M6Vars {
            tool: t,
            h,
            desc: &desc,
            tc: self.settings.tc_pos,
            safe_z: self.settings.safe_z,
        };
        let steps = routines::tool_change_macro(&tpl, &v, from_file);
        let inch = inch.unwrap_or_else(|| self.modal.inch());
        self.start_routine(
            t!("Changement d'outil T{t}", "Tool change T{t}"),
            steps,
            inch,
        );
    }

    pub(super) fn on_m6(&mut self, tool: u32, line: usize) {
        if tool != 0 && tool == self.settings.current_tool {
            self.log(t!(
                "[M6 : T{tool} est déjà dans la broche]",
                "[M6: T{tool} is already in the spindle]"
            ));
            self.send(Cmd::ResumeFile);
            return;
        }
        // worn tool: the program is already stopped at the M6, the operator chooses
        if let Some(w) = self
            .shop
            .tools
            .get(&tool)
            .and_then(|t| t.wear())
            .filter(|w| *w >= 1.0)
        {
            let m = t!(
                "Outil T{tool} usé ({:.0} % de sa durée de vie)",
                "Tool T{tool} worn ({:.0} % of its life)",
                w * 100.0
            );
            self.log(format!("[⚠ {m}]"));
            self.hist("OUTIL", tool, m.clone());
            self.confirm = Some(Confirm {
                title: t!("Outil T{tool} usé", "Tool T{tool} worn"),
                text: t!(
                    "{m}\n\nOK : continuer avec cet outil.\nAnnuler : arrêter le programme (changer la fraise, puis RESET de l'usure dans TOOL).",
                    "{m}\n\nOK: go on with this tool.\nCancel: stop the program (change the cutter, then RESET its wear in TOOL)."
                ),
                action: ConfirmAct::WornTool { tool, line },
            });
            return;
        }
        self.on_m6_table(tool, line);
    }

    /// M6 to a tool that is not in the TOOL table: no length is known (G49), the
    /// program is already stopped at the M6, the operator chooses.
    pub(super) fn on_m6_table(&mut self, tool: u32, line: usize) {
        if tool == 0 || self.tool_h(tool).is_some() || self.atc_measures(tool) {
            self.on_m6_go(tool, line);
            return;
        }
        let m = t!(
            "T{tool} n'est pas dans la table d'outils : aucune correction de longueur (G49)",
            "T{tool} is not in the tool table: no length offset (G49)"
        );
        self.log(format!("[⚠ {m}]"));
        self.hist("OUTIL", tool, m.clone());
        self.confirm = Some(Confirm {
            title: t!("Outil T{tool} hors table", "Tool T{tool} not in the table"),
            text: t!(
                "{m}\n\nOK : continuer sans correction de longueur.\nAnnuler : arrêter le programme (ajouter T{tool} dans TOOL, puis RESTART).",
                "{m}\n\nOK: go on without a length offset.\nCancel: stop the program (add T{tool} in TOOL, then RESTART)."
            ),
            action: ConfirmAct::MissingTool { tool, line },
        });
    }

    pub(super) fn on_m6_go(&mut self, tool: u32, line: usize) {
        let inch = if self.mdi_running {
            gcode::scan_to(&self.mdi_lines, line).inch
        } else {
            self.prog
                .as_ref()
                .is_some_and(|p| gcode::scan_to(&p.clean, line).inch)
        };
        self.tool_change(tool, true, Some(inch));
    }

    pub(super) fn run_probe(&mut self) {
        let name = match self.probe_kind {
            ProbeKind::SurfaceZ => tr("Palpage surface Z"),
            ProbeKind::Edge(..) => tr("Palpage d'arête"),
            ProbeKind::Corner(..) => tr("Palpage de coin"),
            ProbeKind::Bore => tr("Centre d'alésage"),
            ProbeKind::Boss => tr("Centre de bossage"),
        };
        let k = self.probe_kind;
        let sides = matches!(k, ProbeKind::Corner(..) | ProbeKind::Boss);
        let dia = matches!(k, ProbeKind::Bore | ProbeKind::Boss);
        if let Some(e) = routines::probe_problem(&self.settings.probe, sides, dia) {
            let m = t!("{name} refusé : {e}", "{name} refused: {e}");
            self.log(format!("[{m}]"));
            self.hist("ROUTINE", 0, m);
            return;
        }
        let steps = self.probe_steps(k);
        let inch = self.modal.inch();
        self.start_routine(name.to_string(), steps, inch);
    }

    pub(super) fn tick_routine(&mut self) {
        for _ in 0..64 {
            let Some(mut r) = self.routine.take() else {
                return;
            };
            if !matches!(r.wait, Wait::None) {
                self.routine = Some(r);
                return;
            }
            let Some(step) = r.steps.pop_front() else {
                self.log(t!(
                    "[Routine terminée : {}]",
                    "[Routine finished: {}]",
                    r.name
                ));
                self.send(Cmd::Hidden("$#".into()));
                return;
            };
            let mut keep = true;
            match step {
                Step::G(s) => self.send(Cmd::Line(s)),
                Step::Sync => {
                    let id = self.next_id();
                    self.send(Cmd::Sync(id));
                    r.wait = Wait::Sync(id);
                }
                Step::Probe { gcode, key } => {
                    self.last_prb = None;
                    self.send(Cmd::Line(gcode));
                    let id = self.next_id();
                    self.send(Cmd::Sync(id));
                    r.wait = Wait::Probe(id, key);
                }
                Step::Atc(t) => self.atc_go(t),
                Step::Prompt(m) => r.wait = Wait::Prompt(m),
                Step::Compute(f) => match f(&r.vals) {
                    Ok(st) => {
                        for s in st.into_iter().rev() {
                            r.steps.push_front(s);
                        }
                    }
                    Err(e) => {
                        self.log(t!("[Routine annulée : {e}]", "[Routine cancelled: {e}]"));
                        self.hist("ROUTINE", 0, e);
                        keep = false;
                    }
                },
                Step::SetTool(t) => {
                    self.settings.current_tool = t;
                    self.atc_done();
                    if t != 0 {
                        self.shop.tools.entry(t).or_default().uses += 1;
                        self.shop_dirty = true;
                    }
                }
                Step::ResumeFile => {
                    self.send(Cmd::ResumeFile);
                    if self.op_pause.as_ref().is_some_and(|p| p.returning) {
                        self.op_pause = None;
                    }
                }
                Step::Msg(m) => {
                    self.log(format!("[{m}]"));
                    self.hist("MESURE", 0, m);
                }
            }
            if keep {
                self.routine = Some(r);
            }
        }
    }

    pub(super) fn on_synced(&mut self, id: u64) {
        let mut abort: Option<String> = None;
        if let Some(r) = &mut self.routine {
            match &r.wait {
                Wait::Sync(w) if *w == id => r.wait = Wait::None,
                Wait::Probe(w, key) if *w == id => match self.last_prb {
                    Some((p, true)) => {
                        let k = key.clone();
                        r.vals.insert(k, p);
                        r.wait = Wait::None;
                    }
                    _ => abort = Some(tr("palpage sans contact").into()),
                },
                _ => {}
            }
        }
        if let Some(m) = abort {
            self.routine = None;
            self.log(t!("[Routine annulée : {m}]", "[Routine cancelled: {m}]"));
            self.hist("ROUTINE", 0, m);
        }
    }
}
