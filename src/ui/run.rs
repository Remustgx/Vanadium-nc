//! Running the MEMORY program: start (CYCLE START, DRY RUN, RESTART), what blocks it,
//! operator pause, FEED HOLD + JOG and the return, tracking of the running block.
//! Everything here makes the machine move: read with care.

use super::*;

/// Lines that would store a wrong origin during a DRY RUN: G38.x, G10, G92; and the
/// subprogram calls (G65, M98) whose content is not known here.
pub(super) fn dry_block_of(clean: &[String]) -> Option<String> {
    let sub = clean.iter().enumerate().find_map(|(i, l)| {
        gcode::words(l).iter().find_map(|(c, v)| {
            let g = (v * 10.0).round() as i32;
            ((*c == 'G' && g == 650) || (*c == 'M' && g == 980))
                .then(|| (i, format!("{c}{}", gcode_num(*v))))
        })
    });
    if let Some((i, code)) = sub {
        return Some(t!(
            "DRY RUN impossible : {code} à la ligne {} (sous-programme pas lu par le logiciel, il pourrait écrire une origine fausse du décalage)",
            "DRY RUN not possible: {code} at line {} (subprogram not read by the software, it could store an origin off by the offset)",
            i + 1
        ));
    }
    let (i, code) = clean.iter().enumerate().find_map(|(i, l)| {
        gcode::words(l).iter().find_map(|(c, v)| {
            let g = (v * 10.0).round() as i32;
            (*c == 'G' && (matches!(g, 382..=385 | 100 | 920 | 921 | 922 | 923)))
                .then(|| (i, format!("G{}", gcode_num(*v))))
        })
    })?;
    Some(t!(
        "DRY RUN impossible : {code} à la ligne {} (origine calculée à partir de la position, elle serait fausse du décalage)",
        "DRY RUN not possible: {code} at line {} (origin computed from the position, it would be off by the offset)",
        i + 1
    ))
}

impl App {
    /// FEED HOLD finished (Hold:0) during the MEMORY program: the first jog turns it
    /// into a pause with a return (GRBL refuses $J in Hold).
    pub(super) fn hold_jog_ready(&self) -> bool {
        self.connected()
            && self.streaming
            && !self.mdi_running
            && self.routine.is_none()
            && self.op_pause.is_none()
            && !self.hold_reset
            && self.prog.is_some()
            && self.st.state == "Hold"
            && self.st.sub == "0"
    }

    /// A jog asked: false if it must not be sent now. In a finished FEED HOLD, the
    /// first jog turns the hold into a pause (the jog itself is not sent: the
    /// controller restarts, jogging works once it is Idle).
    pub(super) fn jog_gate(&mut self) -> bool {
        if !self.hold_jog_ready() {
            return true;
        }
        self.hold_to_pause(false);
        false
    }

    /// FEED HOLD → pause with jog: finds the cut block, keeps the stop point, empties the
    /// controller buffer (reset: no alarm and no position lost once Hold:0, checked in
    /// GRBL 1.1, grblHAL and FluidNC). Refused (CYCLE START goes on normally) when the
    /// block can't be cut or the stop point is not sure. The spindle and the coolant come
    /// back right after the reset: asked first, unless `confirmed` (#76).
    pub(super) fn hold_to_pause(&mut self, confirmed: bool) {
        let Some(p) = &self.prog else { return };
        let dz = self.dry_run.unwrap_or(0.0);
        let w = self.st.wpos;
        let stop = [w[0], w[1], w[2] - dz];
        let line = self.exec_line.filter(|l| {
            // the stop point must be on that block
            p.an.segs
                .iter()
                .filter(|s| s.line as usize == *l)
                .any(|s| dist_seg(stop, s.a.map(|v| v as f64), s.b.map(|v| v as f64)) < 0.05)
        });
        let res = match line {
            _ if self.settings.plasma() => Err(t!(
                "plasma : la torche se rallumerait pendant le jog",
                "plasma: the torch would light again during the jog"
            )),
            _ if self.settings.lathe() => Err(t!(
                "tour : le retour monterait en Z",
                "lathe: the return goes up in Z"
            )),
            None => Err(t!(
                "point d'arrêt pas trouvé sur le parcours",
                "stop point not found on the toolpath"
            )),
            Some(n) if gcode::comp_active_at(&p.clean, n) => Err(t!(
                "compensation G41/G42 active",
                "G41/G42 compensation active"
            )),
            Some(n)
                if p.clean.iter().take(n + 1).any(|l| {
                    gcode::words(l)
                        .iter()
                        .any(|(c, v)| *c == 'G' && (v * 10.0).round() as i32 == 920)
                }) =>
            {
                Err(t!(
                    "G92 dans le programme (perdu au vidage de la carte)",
                    "G92 in the program (lost when the controller is emptied)"
                ))
            }
            Some(n) if dz != 0.0 && !gcode::scan_to(&p.clean, n + 1).abs => {
                Err(t!("DRY RUN en G91", "DRY RUN in G91"))
            }
            Some(n) => gcode::hold_rest(&p.clean, n, stop, dz).map(|r| (n, r)),
        };
        match res {
            Err(why) => {
                if !self.hold_refused {
                    self.hold_refused = true;
                    let m = t!(
                        "FEED HOLD : jog impossible ici ({why}). CYCLE START continue le programme ; refaire FEED HOLD plus loin.",
                        "FEED HOLD: no jog here ({why}). CYCLE START goes on with the program; FEED HOLD again further on."
                    );
                    self.hist("PAUSE", 0, m.clone());
                    self.show_refusal(m);
                }
            }
            Ok((n, _)) if !confirmed && !self.hold_restart(n).is_empty() => {
                // a held key or the handwheel asks many times: one window
                if self.confirm.is_none() {
                    self.confirm = Some(Confirm {
                        title: "FEED HOLD + JOG".into(),
                        text: t!(
                            "Pour permettre le jog, la carte est vidée, puis ceci repart tout de suite :\n\n    {}\n\n⚠ Éloigne les mains de l'outil.\n\nCONFIRM : relancer, puis le jog est permis.\nCANCEL : rien n'est envoyé, le FEED HOLD reste.",
                            "To allow the jog, the controller is emptied, then this restarts at once:\n\n    {}\n\n⚠ Keep your hands away from the tool.\n\nCONFIRM: restart, then the jog is allowed.\nCANCEL: nothing is sent, the FEED HOLD stays.",
                            self.hold_restart(n).join("\n    ")
                        ),
                        action: ConfirmAct::HoldJog,
                    });
                }
            }
            Ok((n, rest)) => {
                self.op_pause = Some(OpPause {
                    next: n + 1,
                    at: Some(self.st.mpos),
                    at_rot: self.st.rm,
                    gc: None,
                    unreliable: None,
                    returning: false,
                    hold: Some(HoldCut {
                        line: n,
                        rest,
                        stop_w: w,
                    }),
                });
                self.hold_reset = true;
                self.hold_ov = self.st.ov;
                self.send_free(Cmd::SoftReset);
                let m = t!(
                    "FEED HOLD + JOG : arrêt dans la ligne {}, point retenu. Mémoire de la carte vidée, broche relancée. CYCLE START = retour et reprise.",
                    "FEED HOLD + JOG: stopped in line {}, point kept. Controller buffer emptied, spindle restarted. CYCLE START = return and resume.",
                    n + 1
                );
                self.log(format!("[{m}]"));
                self.hist("PAUSE", 0, m);
            }
        }
    }

    /// After the FEED HOLD + JOG reset: spindle, coolant and overrides as they were.
    pub(super) fn hold_after_reset(&mut self) {
        let Some(cut) = self.op_pause.as_ref().and_then(|o| o.hold.as_ref()) else {
            return;
        };
        let lines = self.hold_restart(cut.line);
        for b in ov_bytes(self.hold_ov) {
            self.send_free(Cmd::Realtime(b));
        }
        for l in lines {
            self.send_free(Cmd::Line(l));
        }
    }

    /// Spindle and coolant on in the program at line `n`: what restarts after the reset.
    fn hold_restart(&self, n: usize) -> Vec<String> {
        let Some(p) = &self.prog else { return vec![] };
        let sc = gcode::scan_to(&p.clean, n + 1);
        let mut lines = vec![];
        if sc.spindle == 3 || sc.spindle == 4 {
            lines.push(format!("S{:.0}M{}", sc.s, sc.spindle));
        }
        if sc.flood {
            lines.push("M8".into());
        }
        if sc.mist {
            lines.push("M7".into());
        }
        lines
    }

    /// Why CYCLE START and resume are blocked (None = program can run).
    pub(super) fn blocked(&self) -> Option<String> {
        blocked_by(&self.problems)
    }

    /// The active line is a threading (lathe, #16).
    pub(super) fn in_thread(&self) -> bool {
        self.prog
            .as_ref()
            .and_then(|p| p.clean.get(self.active_line()))
            .is_some_and(|l| {
                gcode::words(l)
                    .iter()
                    .any(|(c, v)| *c == 'G' && matches!(*v as i32, 32 | 33 | 76))
            })
    }

    /// A program is never streamed to a board on WiFi (dropped packets = ruined part):
    /// only from its SD card. Wired network (Ethernet) and USB are fine.
    pub(super) fn stream_block(&self) -> Option<String> {
        let net = self.port == TCP_PORT;
        (net && self.caps.wifi && !self.caps.ethernet).then(|| {
            t!(
                "Carte en WiFi : pas d'envoi de programme par le réseau sans fil (lancer depuis la carte SD, ou brancher en USB)",
                "Board on WiFi: no program streaming over the air (run it from the SD card, or plug in USB)"
            )
        })
    }

    pub(super) fn start_file(&mut self, start: usize, preamble: Vec<String>, tool: u32) {
        if let Some(b) = self.blocked() {
            self.log(format!("[{b}]"));
            return;
        }
        if let Some(w) = self.goal_block() {
            self.log(format!("[{w}]"));
            return;
        }
        if let Some(w) = self
            .lathe_block()
            .or_else(|| self.atc_block().filter(|_| !self.mdi_running))
        {
            self.hist("PROGRAMME", 0, w.clone());
            self.show_refusal(w);
            return;
        }
        if let Some(w) = self.stream_block().filter(|_| !self.mdi_running) {
            self.log(format!("[{w}]"));
            self.hist("PROGRAMME", 0, w);
            return;
        }
        if let Some(w) = self
            .prog
            .as_ref()
            .and_then(|p| self.macro_home_block(&p.clean[start.min(p.clean.len())..]))
        {
            self.log(format!("[{w}]"));
            self.hist("PROGRAMME", 0, w);
            return;
        }
        self.sub_at = None;
        self.fault = None;
        self.warm_dry = None;
        let Some(p) = &self.prog else { return };
        let lines = p.clean.clone();
        let first_seg =
            p.an.segs
                .iter()
                .position(|sg| sg.line as usize >= start)
                .unwrap_or(p.an.segs.len());
        self.send_opts();
        // DRY RUN asked (#31): only for a start of the MEMORY program
        let dz = self
            .pending_dry
            .take()
            .filter(|_| start == 0 && preamble.is_empty())
            .unwrap_or(0.0);
        self.send(Cmd::StartFile {
            lines,
            start,
            preamble,
            tool,
            z_shift: dz,
            serial: self.settings.serial,
            tools: self.tool_radii(),
        });
        self.run_serial = self.settings.serial;
        self.sub_tr = None;
        self.sub_cache = None;
        self.dry_run = (dz > 0.0).then_some(dz);
        if dz > 0.0 {
            let m = t!(
                "DRY RUN : Z +{} {} au-dessus du zéro pièce",
                "DRY RUN: Z +{} {} above the work zero",
                fmt_len(dz, self.settings.inch),
                ulabel(self.settings.inch)
            );
            self.log(format!("[{m}]"));
            self.hist("PROGRAMME", 0, m);
        }
        self.streaming = true;
        self.paused = false;
        self.sent = start;
        self.acked = start;
        self.cycle_t = Some(Instant::now());
        self.exec_line = None;
        self.exec_seg = first_seg;
        let w = self.st.wpos;
        let y = if self.settings.lathe() { 0.0 } else { w[1] };
        self.track_prev = [w[0], y, w[2] - dz];
        self.log(t!(
            "[CYCLE START, ligne {}]",
            "[CYCLE START, line {}]",
            start + 1
        ));
    }

    /// Safety door (state Door): what to do, None in any other state. Same sub-states in
    /// GRBL 1.1, grblHAL and FluidNC: 0 closed, 1 open, 2 stopping, 3 and more resuming.
    pub(super) fn door_text(&self) -> Option<String> {
        (self.st.state == "Door").then(|| match self.st.sub.as_str() {
            "" | "0" if self.held_stop => t!(
                "PORTE refermée, mais arrêt sur une erreur : RESET d'abord (puis RESTART pour un programme).",
                "DOOR closed, but stopped on an error: RESET first (then RESTART for a program)."
            ),
            "" | "0" => t!(
                "PORTE refermée : CYCLE START reprend.",
                "DOOR closed: CYCLE START resumes."
            ),
            "1" => t!(
                "PORTE OUVERTE : ferme la porte, puis CYCLE START.",
                "DOOR OPEN: close the door, then CYCLE START."
            ),
            "2" => t!(
                "PORTE OUVERTE : arrêt en cours…",
                "DOOR OPEN: stopping…"
            ),
            _ => t!(
                "PORTE refermée : reprise en cours…",
                "DOOR closed: resuming…"
            ),
        })
    }

    /// Plasma: the resume lights the torch on the spot, without piercing.
    fn ask_torch(&mut self) {
        self.confirm = Some(Confirm {
            title: t!("RALLUMER LA TORCHE", "LIGHT THE TORCH AGAIN"),
            text: t!(
                "Le FEED HOLD a éteint la torche au milieu d'une coupe.\n\nCONFIRM : la torche se rallume ici, sans nouveau perçage, et la coupe continue.\n⚠ L'arc peut ne pas prendre dans la saignée déjà faite. Mains et yeux protégés.\n\nCANCEL : la machine reste arrêtée. Pour refaire ce contour : RESET, puis RESTART avant son allumage (M3).",
                "The FEED HOLD switched the torch off in the middle of a cut.\n\nCONFIRM: the torch lights again here, without piercing, and the cut goes on.\n⚠ The arc may not start in the kerf already cut. Protect hands and eyes.\n\nCANCEL: the machine stays stopped. To cut this contour again: RESET, then RESTART before it lights (M3)."
            ),
            action: ConfirmAct::TorchResume,
        });
    }

    /// Plasma with the laser mode ($32=1): M3 no longer lights the torch when stopped, the
    /// pierce would not happen.
    fn laser_block(&self) -> Option<String> {
        (self.settings.plasma() && self.grbl.get(&32) == Some(&1.0)).then(|| {
            t!(
                "Mode laser actif ($32=1) : la torche ne perce pas à l'arrêt. Mets $32=0 dans MACHINE › PARAMETERS.",
                "Laser mode on ($32=1): the torch does not pierce while stopped. Set $32=0 in MACHINE › PARAMETERS."
            )
        })
    }

    pub(super) fn cycle_start(&mut self) {
        // before everything else (tool change prompt, single block...): the board is
        // suspended, what would be sent now waits in it
        if let Some(m) = self.door_text().filter(|_| self.connected()) {
            if matches!(self.st.sub.as_str(), "" | "0") && !self.held_stop {
                if self.torch_cut {
                    self.ask_torch();
                } else {
                    self.send(Cmd::Realtime(rt::CYCLE_START));
                }
            } else {
                self.log(format!("[{m}]"));
            }
            return;
        }
        if let Some(r) = &mut self.routine {
            if matches!(r.wait, Wait::Prompt(_)) {
                r.wait = Wait::None;
                return;
            }
        }
        if !self.connected() {
            return;
        }
        if self.paused {
            self.paused = false;
            self.send(Cmd::ResumeFile);
            return;
        }
        if self.op_pause.as_ref().is_some_and(|p| !p.returning) {
            self.pause_cycle_start();
            return;
        }
        if self.st.state == "Hold" {
            if self.held_stop {
                let m = t!(
                    "Arrêt sur une erreur : les lignes suivantes sont encore dans la carte. RESET d'abord (puis RESTART pour un programme).",
                    "Stopped on an error: the next lines are still in the controller. RESET first (then RESTART for a program)."
                );
                self.show_refusal(m);
                return;
            }
            if self.torch_cut {
                self.ask_torch();
                return;
            }
            self.send(Cmd::Realtime(rt::CYCLE_START));
            return;
        }
        if let Some(m) = self.laser_block().filter(|_| !self.streaming) {
            self.show_refusal(m);
            return;
        }
        if self.screen == Screen::Mdi {
            if !self.streaming && self.routine.is_none() {
                self.run_mdi();
            }
            return;
        }
        // like on a Haas: a program only starts from MEMORY (or MDI above) (#20)
        if self.screen != Screen::Memory {
            if !self.streaming && self.routine.is_none() {
                let m = t!(
                    "CYCLE START : passe en MEMORY ou MDI pour lancer un programme",
                    "CYCLE START: go to MEMORY or MDI to start a program"
                );
                self.log(format!("[{m}]"));
                self.hist("PROGRAMME", 0, m.clone());
                self.start_note = Some((m, Instant::now()));
            }
            return;
        }
        self.pending_dry = None;
        // DRY RUN stopped by the warm-up window: run it again from line 1 (#61)
        if !self.streaming && self.routine.is_none() && self.st.state == "Idle" {
            if let Some(dz) = self.warm_dry.take() {
                self.start_dry(dz);
                return;
            }
        }
        self.start_memory();
    }

    /// Warm-up window closed (CONFIRM or SKIP) during a DRY RUN start: nothing starts,
    /// the DRY RUN is kept for the next CYCLE START (#61).
    pub(super) fn keep_dry(&mut self) {
        if let Some(dz) = self.pending_dry.take() {
            self.warm_dry = Some(dz);
            let m = t!(
                "DRY RUN gardé : CYCLE START après le réchauffement relance le DRY RUN depuis la ligne 1",
                "DRY RUN kept: CYCLE START after the warm-up runs the DRY RUN again from line 1"
            );
            self.log(format!("[{m}]"));
            self.hist("PROGRAMME", 0, m);
        }
    }

    /// Start of the MEMORY program (CYCLE START or DRY RUN): warm-up proposal, travel
    /// check, then the program. A DRY RUN asked (`pending_dry`) goes with it.
    pub(super) fn start_memory(&mut self) {
        if !self.streaming
            && self.routine.is_none()
            && self.prog.is_some()
            && self.st.state == "Idle"
        {
            if self.warmup_needed() {
                let h = self.settings.warmup_after_h;
                let steps = self.warmup_steps();
                let mut text = t!(
                    "La broche n'a pas tourné depuis plus de {h} h.\nRéchauffer la machine avant d'usiner ?\nMacro WARM-UP (MACHINE › MACROS) :\n\n",
                    "The spindle has not turned for more than {h} h.\nWarm up the machine before machining?\nWARM-UP macro (MACHINE › MACROS):\n\n"
                );
                for st in steps.iter().take(14) {
                    text += &format!("    {}\n", routines::step_text(st));
                }
                if steps.len() > 14 {
                    text += "    …\n";
                }
                if let Some(w) = self.warmup_refusal() {
                    text += &format!("\n⚠ {w}");
                } else if routines::has_axis_move(&steps) {
                    text += &t!(
                        "\n⚠ La macro déplace les axes : zone dégagée, porte fermée.",
                        "\n⚠ The macro moves the axes: area clear, door closed."
                    );
                } else {
                    text += &t!(
                        "\nBroche seulement, aucun mouvement d'axe.\n⚠ Aucun outil en contact, porte fermée.",
                        "\nSpindle only, no axis move.\n⚠ No tool touching anything, door closed."
                    );
                }
                if self.pending_dry.is_some() {
                    text += &t!(
                        "\n\nDRY RUN : rien ne démarre après cette fenêtre.\nCYCLE START ensuite = DRY RUN depuis la ligne 1.",
                        "\n\nDRY RUN: nothing starts after this window.\nCYCLE START afterwards = DRY RUN from line 1."
                    );
                }
                self.confirm = Some(Confirm {
                    title: t!("Réchauffement machine", "Machine warm-up"),
                    text,
                    action: ConfirmAct::Warmup,
                });
                return;
            }
            if let Some(w) = self.limit_check_dz(self.pending_dry.unwrap_or(0.0)) {
                self.confirm = Some(travel_confirm(&w, ConfirmAct::Start));
            } else {
                let t = self.settings.current_tool;
                self.start_file(0, vec![], t);
            }
        }
    }

    /// DRY RUN (#31): the MEMORY program with every absolute Z raised by `dz_mm` above
    /// the work zero. Refused when the program sets an origin from the position.
    pub(super) fn start_dry(&mut self, dz_mm: f64) {
        if let Some(w) = self.dry_block() {
            self.log(format!("[{w}]"));
            self.hist("PROGRAMME", 0, w.clone());
            self.start_note = Some((w, Instant::now()));
            return;
        }
        self.pending_dry = Some(dz_mm);
        self.start_memory();
    }

    /// Why the MEMORY program can't be DRY RUN (cached at load), or a custom macro it
    /// calls (read now: a macro can change after the load).
    pub(super) fn dry_block(&self) -> Option<String> {
        let p = self.prog.as_ref()?;
        if self.settings.lathe() {
            return Some(t!(
                "DRY RUN pas fait pour le tour : il monte Z, la pièce resterait sur le chemin",
                "DRY RUN not made for the lathe: it raises Z, the part would stay in the way"
            ));
        }
        p.dry_no.clone().or_else(|| {
            p.clean.iter().enumerate().find_map(|(i, l)| {
                let n = usermacro::number_of(&gcode::words(l))?;
                let m = self.umacros.get(&n)?;
                let why = dry_block_of(&usermacro::lines(&m.body))?;
                Some(t!(
                    "Macro M{n} (ligne {}) : {why}",
                    "Macro M{n} (line {}): {why}",
                    i + 1
                ))
            })
        })
    }

    /// CYCLE START during an operator pause: return to the pause point (after a
    /// confirmation showing the moves), or, when the position is not reliable,
    /// the program is cancelled and RESTART at line N is prepared.
    pub(super) fn pause_cycle_start(&mut self) {
        let Some(p) = &self.op_pause else { return };
        if self.st.state != "Idle" {
            self.log(t!(
                "[PAUSE : attendre que la machine soit à l'arrêt (Idle)]",
                "[PAUSE: wait for the machine to be stopped (Idle)]"
            ));
            return;
        }
        let next = p.next;
        if let Some(cut) = &p.hold {
            let at_z = p.at.unwrap_or(self.st.mpos)[2];
            self.hold_cycle_start(
                p.unreliable.clone(),
                cut.line,
                cut.stop_w,
                at_z,
                cut.rest.clone(),
            );
            return;
        }
        let why = p
            .unreliable
            .clone()
            .or_else(|| {
                p.at.is_none()
                    .then(|| t!("position de pause inconnue", "pause position unknown"))
            })
            .or_else(|| {
                p.gc.is_none()
                    .then(|| t!("état modal ($G) non lu", "modal state ($G) not read"))
            });
        if let Some(w) = why {
            let t = t!(
                "Retour automatique impossible ({w}) : programme annulé, reprise préparée à la ligne {} (RESTART)",
                "Automatic return impossible ({w}): program cancelled, restart prepared at line {} (RESTART)",
                next + 1
            );
            self.log(format!("[{t}]"));
            self.hist("PAUSE", 0, t);
            self.op_pause = None;
            self.send(Cmd::AbortFile);
            self.restart_line = next;
            return;
        }
        let (Some(at), Some(gc)) = (p.at, p.gc.clone()) else {
            return;
        };
        let feed_raw = self
            .prog
            .as_ref()
            .map_or(0.0, |pr| gcode::scan_to(&pr.clean, next).feed_raw);
        let r = PauseReturn {
            clear: self.settings.pause_clear,
            slow: self.settings.pause_slow,
            dwell: self.settings.pause_dwell,
            z_max: self.settings.env_max[2],
        };
        // rotary axes present: back to their angle at the pause (jogged during the pause or not)
        let rot: Vec<(char, f64)> = self
            .axes()
            .iter()
            .filter_map(|x| x.rot().map(|k| (x.letter, p.at_rot[k])))
            .collect();
        let mut lines = pause_return_lines(at, self.st.mpos, &gc, feed_raw, &r);
        if !rot.is_empty() {
            // right after the Z clearance move (line 1): the part turns with the tool up
            let words: String = rot.iter().map(|(c, v)| format!("{c}{v:.3}")).collect();
            lines.insert(2, format!("G53G0{words}"));
        }
        let mut text = t!(
            "Retour au point de pause, puis reprise à la ligne {} :\n\n",
            "Return to the pause point, then resume at line {}:\n\n",
            next + 1
        );
        for l in &lines {
            text += &format!("    {l}\n");
        }
        text += &t!(
            "\nZ monte d'abord, XY ne passe jamais sous le Z de pause.",
            "\nZ goes up first, XY never goes below the pause Z."
        );
        text += &self.return_warning(at[2]);
        self.confirm = Some(Confirm {
            title: tr("Retour de pause").into(),
            text,
            action: ConfirmAct::PauseReturn(lines),
        });
    }

    /// CYCLE START after FEED HOLD + JOG: Z up, back over the stop point, spindle and
    /// coolant, down to it (the RESTART preamble), rest of the cut block, then the
    /// program from the next line (after a confirmation showing the moves).
    pub(super) fn hold_cycle_start(
        &mut self,
        unreliable: Option<String>,
        line: usize,
        stop_w: [f64; 3],
        at_z: f64,
        rest: String,
    ) {
        let Some(p) = &self.prog else { return };
        if let Some(w) = unreliable {
            let t = t!(
                "Retour automatique impossible ({w}) : programme annulé, reprise préparée à la ligne {} (RESTART)",
                "Automatic return impossible ({w}): program cancelled, restart prepared at line {} (RESTART)",
                line + 1
            );
            self.log(format!("[{t}]"));
            self.hist("PAUSE", 0, t);
            self.op_pause = None;
            self.streaming = false;
            self.cycle_t = None;
            self.exec_line = None;
            self.restart_line = line;
            return;
        }
        let mut sc = gcode::scan_to(&p.clean, line + 1);
        let abs = sc.abs;
        sc.abs = true;
        sc.pos_mm = stop_w;
        // without homing, the safe Z of the settings may be under the tool
        let safe_z = match self.home_rule() {
            HomeSet::Ok => self.settings.safe_z,
            _ => self.return_z(at_z),
        };
        let mut pre = gcode::restart_preamble(
            &sc,
            safe_z,
            self.tool_h(sc.tool),
            self.settings.restart_clear,
        );
        pre.push(rest);
        if sc.inch {
            pre.push("G20".into());
        }
        if !abs {
            pre.push("G91".into());
        }
        let mut text = t!(
            "Retour au point d'arrêt, fin de la ligne {}, puis reprise à la ligne {} :\n\n",
            "Return to the stop point, end of line {}, then resume at line {}:\n\n",
            line + 1,
            line + 2
        );
        for l in &pre {
            text += &format!("    {l}\n");
        }
        text += &t!(
            "\nZ monte d'abord (Z sûr), puis XY, puis descente au point d'arrêt.",
            "\nZ goes up first (safe Z), then XY, then down to the stop point."
        );
        text += &self.return_warning(at_z);
        let tool = sc.tool;
        self.confirm = Some(Confirm {
            title: tr("Retour de pause").into(),
            text,
            action: ConfirmAct::HoldReturn {
                start: line + 1,
                pre,
                tool,
            },
        });
    }

    /// The program goes on after FEED HOLD + JOG: same cycle (time, part, DRY RUN).
    pub(super) fn hold_resume(&mut self, start: usize, pre: Vec<String>, tool: u32) {
        let Some(p) = &self.prog else { return };
        let lines = p.clean.clone();
        // the tracking starts again on the cut block (its rest is sent first)
        let first_seg =
            p.an.segs
                .iter()
                .position(|sg| sg.line as usize + 1 >= start)
                .unwrap_or(p.an.segs.len());
        self.op_pause = None;
        self.send_opts();
        let dz = self.dry_run.unwrap_or(0.0);
        self.send(Cmd::StartFile {
            lines,
            start,
            preamble: pre,
            tool,
            z_shift: dz,
            serial: self.settings.serial,
            tools: self.tool_radii(),
        });
        self.streaming = true;
        self.paused = false;
        self.sent = start;
        self.acked = start;
        self.exec_line = None;
        self.exec_seg = first_seg;
        let w = self.st.wpos;
        let y = if self.settings.lathe() { 0.0 } else { w[1] };
        self.track_prev = [w[0], y, w[2] - dz];
        let m = t!(
            "Retour de pause lancé : reprise à la ligne {}",
            "Pause return started: resume at line {}",
            start + 1
        );
        self.log(format!("[{m}]"));
        self.hist("PAUSE", 0, m);
    }

    pub(super) fn home_rule(&self) -> HomeSet {
        super::home_rule(self.homed, self.grbl.get(&22).copied())
    }

    /// Machine Z of the way back to a pause point at `at_z`.
    fn return_z(&self, at_z: f64) -> f64 {
        super::return_z(
            at_z,
            self.st.mpos[2],
            self.settings.pause_clear,
            self.settings.env_max[2],
        )
    }

    /// Return from a pause without homing: the real height above the pause point ("" = homed).
    fn return_warning(&self, at_z: f64) -> String {
        let (HomeSet::Warn(w) | HomeSet::Blocked(w)) = self.home_rule() else {
            return String::new();
        };
        let up = fmt_len(self.return_z(at_z) - at_z, self.settings.inch);
        let u = ulabel(self.settings.inch);
        t!(
            "\n⚠ {w}.\nXY revient à {up} {u} au-dessus du point d'arrêt. Si c'est trop bas : CANCEL, monter Z au jog, puis CYCLE START.",
            "\n⚠ {w}.\nXY comes back {up} {u} above the stop point. If that is too low: CANCEL, jog Z up, then CYCLE START."
        )
    }

    /// The RESTART preamble goes to the safe Z in machine coordinates: refused (and said)
    /// without homing.
    pub(super) fn restart_refused(&mut self) -> bool {
        let HomeSet::Blocked(w) = self.home_rule() else {
            return false;
        };
        let m = t!("RESTART refusé : {w}", "RESTART refused: {w}");
        self.log(format!("[{m}]"));
        self.hist("RESTART", 0, m.clone());
        self.start_note = Some((m, Instant::now()));
        true
    }

    pub(super) fn prepare_restart(&mut self) {
        if self.restart_refused() {
            return;
        }
        let Some(p) = &self.prog else { return };
        if p.clean.is_empty() {
            return;
        }
        if self.settings.lathe() {
            self.lathe_restart();
            return;
        }
        let n = self.restart_line.min(p.clean.len() - 1);
        let m6 = routines::axes_moved(&self.macro_text("m6"));
        let mut sc = gcode::scan_m6(&p.clean, n, m6);
        let lost = sc.lost_axes();
        if !lost.is_empty() {
            let mut m = t!(
                "RESTART refusé à la ligne {} : position {lost} inconnue (G53, G28, G30, palpage ou changement d'outil avant).",
                "RESTART refused at line {}: {lost} position unknown (G53, G28, G30, probing or tool change before).",
                n + 1
            );
            if let Some(k) = gcode::next_known(&p.clean, n, m6) {
                m += &t!(
                    " Première ligne possible ensuite : ligne {}.",
                    " Next possible line: line {}.",
                    k + 1
                );
            }
            self.log(format!("[{m}]"));
            self.hist("RESTART", 0, m.clone());
            self.start_note = Some((m, Instant::now()));
            return;
        }
        if self.settings.plasma() && sc.spindle != 5 {
            // the preamble would light the torch before the approach, above the sheet
            let w = t!(
                "RESTART impossible à la ligne {} : torche allumée à cet endroit. Reprendre avant l'allumage (M3) de ce contour.",
                "RESTART not possible at line {}: torch on there. Restart before this contour lights it (M3).",
                n + 1
            );
            self.hist("RESTART", 0, w.clone());
            self.show_refusal(w);
            return;
        }
        // inside G41 / G42 (#32): approach the compensated path, not the programmed point
        if gcode::comp_active_at(&p.clean, n) {
            if self.caps.cutter_comp {
                // the controller compensates itself: it would not know it is in G41 / G42
                let w = t!(
                    "RESTART impossible à la ligne {} : compensation G41/G42 faite par la carte. Reprendre avant le G41/G42.",
                    "RESTART not possible at line {}: G41/G42 compensation done by the controller. Restart before the G41/G42.",
                    n + 1
                );
                self.hist("RESTART", 0, w.clone());
                self.show_refusal(w);
                return;
            }
            if let Some(s) = gcode::path_start(&p.an, n) {
                sc.pos_mm[0] = s[0];
                sc.pos_mm[1] = s[1];
            }
        }
        let h = self.tool_h(sc.tool);
        let pre =
            gcode::restart_preamble(&sc, self.settings.safe_z, h, self.settings.restart_clear);
        let mut text = t!(
            "Reprise à la ligne {} :\n    {}\n\nPréambule envoyé avant :\n",
            "Restart at line {}:\n    {}\n\nPreamble sent first:\n",
            n + 1,
            p.raw[n].trim()
        );
        for l in &pre {
            text += &format!("    {l}\n");
        }
        if sc.tool != self.settings.current_tool {
            text += &t!(
                "\n⚠ Le programme utilise T{} à cet endroit, l'outil dans la broche est T{}.",
                "\n⚠ The program uses T{} here, the tool in the spindle is T{}.",
                sc.tool,
                self.settings.current_tool
            );
        }
        if !sc.abs {
            text += tr("\n⚠ Mode incrémental (G91) actif à cet endroit : reprise risquée.");
        }
        if let HomeSet::Warn(w) = self.home_rule() {
            text += &t!(
                "\n⚠ {w} : G53 G0 Z peut descendre au lieu de monter.",
                "\n⚠ {w}: G53 G0 Z can go down instead of up."
            );
        }
        let tool = sc.tool;
        self.confirm = Some(Confirm {
            title: tr("Reprise de programme").into(),
            text,
            action: ConfirmAct::Restart {
                start: n,
                pre,
                tool,
            },
        });
    }

    /// GRBL doesn't say which line it is running (the buffer is ~15 blocks ahead):
    /// we find the toolpath segment the tool is on,
    /// moving forward only, among the lines already accepted.
    pub(super) fn track_exec(&mut self) {
        let Some(p) = &self.prog else { return };
        let segs = &p.an.segs;
        if self.exec_seg >= segs.len() {
            return;
        }
        // DRY RUN: the toolpath is the program's, the machine is dz higher (#62)
        let pos = self.prog_pos();
        let prev = self.track_prev;
        let mv = [pos[0] - prev[0], pos[1] - prev[1], pos[2] - prev[2]];
        let moving = norm(mv) > 0.002;
        // Near window: current block + next motion block
        let cur_line = segs[self.exec_seg].line;
        let next_line = segs[self.exec_seg..]
            .iter()
            .map(|sg| sg.line)
            .find(|l| *l > cur_line)
            .unwrap_or(cur_line);
        let near_end = segs[self.exec_seg..]
            .iter()
            .position(|sg| sg.line > next_line)
            .map_or(segs.len(), |k| self.exec_seg + k);
        // Wide window: everything GRBL has already accepted
        let limit = self.acked as u32;
        let far_end = segs[self.exec_seg..]
            .iter()
            .take(20_000)
            .position(|sg| sg.line > limit)
            .map_or((self.exec_seg + 20_000).min(segs.len()), |k| {
                self.exec_seg + k
            });
        let score = |j: usize| -> f64 {
            let sg = &segs[j];
            let a = sg.a.map(|v| v as f64);
            let b = sg.b.map(|v| v as f64);
            let mut d = dist_seg(pos, a, b);
            // a segment travelled backwards can't be the right one (back and forth)
            if moving && dot(mv, [b[0] - a[0], b[1] - a[1], b[2] - a[2]]) < 0.0 {
                d += 5.0;
            }
            d
        };
        // 1) on the path, near the current block; 2) on the path, further on;
        // 3) otherwise the closest to the current / next block, if reasonable.
        let found = (self.exec_seg..near_end.max(self.exec_seg + 1).min(segs.len()))
            .find(|&j| score(j) < 0.1)
            .or_else(|| (near_end..far_end).find(|&j| score(j) < 0.1))
            .or_else(|| {
                (self.exec_seg..near_end.max(self.exec_seg + 1).min(segs.len()))
                    .map(|j| (j, score(j)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .filter(|(_, d)| *d < 3.0)
                    .map(|(j, _)| j)
            });
        if let Some(j) = found {
            self.exec_seg = j;
            self.exec_line = Some(segs[j].line as usize);
        }
        if moving {
            self.track_prev = pos;
        }
    }

    /// Work position on the program's toolpath: DRY RUN offset taken off Z.
    pub(super) fn prog_pos(&self) -> [f64; 3] {
        let w = self.st.wpos;
        // lathe: no Y, whatever the board says of it
        let y = if self.settings.lathe() { 0.0 } else { w[1] };
        [w[0], y, w[2] - self.dry_run.unwrap_or(0.0)]
    }

    /// Line shown as active: the one the machine is running, otherwise the first move of the run.
    pub(super) fn active_line(&self) -> usize {
        self.exec_line.unwrap_or_else(|| {
            // not found on the path yet (first move from a point the program doesn't
            // know): the first move of the run, not the last line accepted. The buffer
            // is ~15 lines ahead: a RESTART from there after a RESET skipped the lines
            // in between (vérifs 2026-12-04)
            self.prog
                .as_ref()
                .and_then(|p| p.an.segs.get(self.exec_seg))
                .map_or(self.acked, |s| (s.line as usize).min(self.acked))
        })
    }

    /// (start, end) of the active block in mm, work coordinates.
    pub(super) fn active_move(&self) -> Option<([f64; 3], [f64; 3])> {
        let p = self.prog.as_ref()?;
        let line = self.exec_line? as u32;
        let segs = &p.an.segs;
        let mut i = self.exec_seg.min(segs.len().checked_sub(1)?);
        if segs[i].line != line {
            return None;
        }
        // G47 (#43): one line = many strokes, the active move is the stroke itself
        if p.clean.get(line as usize).is_some_and(|l| {
            gcode::words(l)
                .iter()
                .any(|(c, v)| *c == 'G' && (v * 10.0).round() as i32 == 470)
        }) {
            return Some((segs[i].a.map(|v| v as f64), segs[i].b.map(|v| v as f64)));
        }
        while i > 0 && segs[i - 1].line == line {
            i -= 1;
        }
        let start = segs[i].a.map(|v| v as f64);
        let mut k = self.exec_seg;
        while k + 1 < segs.len() && segs[k + 1].line == line {
            k += 1;
        }
        Some((start, segs[k].b.map(|v| v as f64)))
    }

    pub(super) fn mem_info(&mut self, line: usize) -> Option<&MemInfo> {
        let p = self.prog.as_ref()?;
        if self.mem_cache.as_ref().is_none_or(|(l, _)| *l != line) {
            let n = (line + 1).min(p.clean.len());
            let sc = gcode::scan_to(&p.clean, n);
            let next_tool = p
                .clean
                .iter()
                .skip(n)
                .take(200_000)
                .find_map(|l| gcode::t_word(l).filter(|t| *t != sc.tool));
            let u = if sc.inch { 25.4 } else { 1.0 };
            let info = MemInfo {
                feed_mm: sc.feed_raw * u,
                s: sc.s,
                spindle: sc.spindle,
                tool: sc.tool,
                next_tool,
            };
            self.mem_cache = Some((line, info));
        }
        self.mem_cache.as_ref().map(|(_, i)| i)
    }
}

/// Why a program with these problems can't start (None = it can).
pub(super) fn blocked_by(problems: &[Problem]) -> Option<String> {
    if problems.is_empty() {
        return None;
    }
    let n = problems
        .iter()
        .map(|p| p.line)
        .collect::<HashSet<_>>()
        .len();
    Some(t!(
        "PROGRAMME BLOQUÉ — {n} lignes incompatibles",
        "PROGRAM BLOCKED — {n} incompatible lines"
    ))
}

/// Travel exceeded (`w`): asked before the start (MEMORY or MDI).
pub(super) fn travel_confirm(w: &str, action: ConfirmAct) -> Confirm {
    Confirm {
        title: tr("Attention : course machine").into(),
        text: t!("{w}\n\nLe programme dépasse la course définie dans SETTING\n(calcul fait avec l'origine pièce active).\n\nDémarrer quand même ?", "{w}\n\nThe program exceeds the travel set in SETTING\n(computed with the active work offset).\n\nStart anyway?"),
        action,
    }
}
