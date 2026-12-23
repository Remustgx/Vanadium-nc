//! Lathe (#16): programs read in diameter, restart, threading assistant of the VPS page.

use super::*;
use crate::core::lathe;

/// Threading assistant: lengths in mm, X in diameter.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ThreadForm {
    external: bool,
    /// Nominal diameter, length and lead.
    dia: f64,
    len: f64,
    lead: f64,
    passes: u32,
    /// Included angle: 60, 55 (Whitworth) or 29 (ACME).
    angle: u32,
    rpm: f64,
    /// One more pass at the final depth.
    spring: bool,
}

impl Default for ThreadForm {
    fn default() -> Self {
        Self {
            external: true,
            dia: 12.0,
            len: 20.0,
            lead: 1.75,
            passes: 10,
            angle: 60,
            rpm: 400.0,
            spring: false,
        }
    }
}

impl ThreadForm {
    /// Height of the thread (radius) for one unit of lead: ISO 68-1 (17/24 H external,
    /// 5/8 H internal), Whitworth 0.6403, ACME 0.5.
    fn height(&self) -> f64 {
        self.lead
            * match (self.angle, self.external) {
                (55, _) => 0.6403,
                (29, _) => 0.5,
                (_, true) => 0.61343,
                (_, false) => 0.54127,
            }
    }

    /// Program in diameter, in the unit of the screen. Err: what is wrong.
    pub(super) fn program(&self, inch: bool) -> Result<Vec<String>, String> {
        let k = self.height();
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if ![self.dia, self.len, self.lead, self.rpm]
            .into_iter()
            .all(ok)
            || self.passes == 0
        {
            return Err(t!(
                "toutes les valeurs doivent être plus grandes que 0",
                "every value must be above 0"
            ));
        }
        if self.dia <= 4.0 * k {
            return Err(t!(
                "pas trop grand pour ce diamètre",
                "lead too large for this diameter"
            ));
        }
        let (u, dec) = if inch { (25.4, 4) } else { (1.0, 3) };
        let n = |mm: f64| crate::core::cycles::num(mm / u, dec);
        let hole = self.dia - 2.0 * k;
        // root diameter, and a start clear of the thread
        let (root, start) = if self.external {
            (hole, self.dia + 4.0)
        } else {
            (self.dia, hole - (hole / 4.0).min(2.0))
        };
        let step = 10f64.powi(dec as i32) / u;
        let up = |mm: f64| (mm * step - 1e-6).ceil() / step;
        // rounded up: never one more pass than asked
        let d = up(k / (self.passes as f64).sqrt()).min(k);
        let g76 = |d: f64| {
            format!(
                "G76 X{} Z{} K{} D{} F{} A{} P1",
                n(root),
                n(-self.len),
                n(k),
                n(d),
                crate::core::cycles::num(self.lead / u, 6),
                self.angle
            )
        };
        let mut v = vec![
            format!("G{} G90 G18", if inch { 20 } else { 21 }),
            format!("S{:.0} M3", self.rpm),
            "G4 P3".into(),
            format!("G0 Z{}", n((3.0 * self.lead).max(3.0))),
            format!("G0 X{}", n(start)),
            g76(d),
        ];
        if self.spring {
            v.push(g76(k));
        }
        v.extend(["M5".into(), "M30".into()]);
        Ok(v)
    }
}

/// Lines before a lathe restart: X away from the part first, then Z, then X.
pub(super) fn restart_lines(sc: &gcode::Scan, x_max: f64) -> Vec<String> {
    let mut v = gcode::restart_preamble(sc, 0.0, None, 0.0);
    v.truncate(v.iter().position(|l| l.starts_with("G0X")).unwrap_or(0));
    v[1] = format!("G53G0X{x_max:.3}");
    let u = if sc.inch { 25.4 } else { 1.0 };
    v.push(format!("G0Z{:.4}", sc.pos_mm[2] / u));
    v.push(format!("G0X{:.4}", sc.pos_mm[0] / u));
    if sc.feed_raw > 0.0 {
        v.push(format!("F{}", sc.feed_raw));
    }
    if !sc.abs {
        v.push("G91".into());
    }
    v
}

impl App {
    /// A program as it is checked, drawn and sent: cleaned, and in radius on a lathe.
    pub(super) fn clean(&self, raw: &[String]) -> Vec<String> {
        let v: Vec<String> = raw.iter().map(|l| gcode::clean_line(l)).collect();
        if self.settings.lathe() {
            lathe::to_radius(&v)
        } else {
            v
        }
    }

    /// X shown in diameter.
    pub(super) fn dia(&self) -> bool {
        self.settings.lathe() && self.settings.lathe_dia
    }

    /// Axis and direction of a jog key. Lathe: as on the JOG page, left and right move Z,
    /// up and down move X.
    pub(super) fn key_axis(&self, act: keys::Action) -> Option<(usize, f64)> {
        let (ax, d) = act.jog()?;
        let ax = match ax {
            _ if !self.settings.lathe() => ax,
            1 => 0,
            _ => 2,
        };
        Some((ax, d))
    }

    /// The type of machine changed: MEMORY read again (X in diameter or not).
    pub(super) fn follow_lathe(&mut self) {
        let on = self.settings.lathe();
        if self.caps.turning == on {
            return;
        }
        self.caps.turning = on;
        if let Some(raw) = self.prog.as_ref().map(|p| p.raw.clone()) {
            let clean = self.clean(&raw);
            let an = gcode::analyze_tools(
                &clean,
                self.settings.rapid,
                self.kin(),
                self.settings.serial,
                Some(&self.tool_radii()),
            );
            if let Some(p) = &mut self.prog {
                (p.clean, p.an) = (clean, an);
            }
            self.mem_cache = None;
        }
        self.mdi_an = None;
        self.mdi_run.prog = None;
        self.recheck_mem();
    }

    /// A board left in diameter (G7) reports X doubled: back to radius.
    pub(super) fn keep_radius(&mut self) {
        let g7 = self.modal.words.iter().any(|w| w == "G7");
        if g7 && self.settings.lathe() && !self.streaming && self.st.state == "Idle" {
            self.modal.words.retain(|w| w != "G7");
            self.send(Cmd::Line("G8".into()));
            self.send(Cmd::Hidden("$G".into()));
        }
    }

    /// Why a lathe program can't start.
    pub(super) fn lathe_block(&self) -> Option<String> {
        if !self.settings.lathe() {
            return None;
        }
        if self.modal.words.iter().any(|w| w == "G7") {
            return Some(t!(
                "La carte est en diamètre (G7), VANADIUM la remet en rayon : réessaye",
                "The board is in diameter (G7), VANADIUM sets it back to radius: try again"
            ));
        }
        let t = lathe::tools(&self.prog.as_ref()?.raw);
        (t.len() > 1).then(|| {
            t!(
                "TOUR : un seul outil par programme pour l'instant (ici {}). Faire un programme par outil.",
                "LATHE: one tool per program for now (here {}). Make one program per tool.",
                t.iter().map(|n| format!("T{n}")).collect::<Vec<_>>().join(", ")
            )
        })
    }

    /// Lathe: a restart only from in front of the part, where the way in X is free.
    pub(super) fn lathe_restart(&mut self) {
        let Some(p) = &self.prog else { return };
        let n = self.restart_line.min(p.clean.len().saturating_sub(1));
        let sc = gcode::scan_to(&p.clean, n);
        let front =
            p.an.segs
                .iter()
                .filter(|s| !s.rapid)
                .map(|s| {
                    let l = s.line as usize;
                    if lathe::threading(&gcode::words(&p.clean[l])) {
                        // the passes start around the Z given before the cycle
                        gcode::scan_to(&p.clean, l).pos_mm[2]
                    } else {
                        // both ends: a cut starts in front of the part
                        s.a[2].max(s.b[2]) as f64
                    }
                })
                .fold(f64::MIN, f64::max);
        let lost = sc.lost[0] || sc.lost[2];
        // no move before the line: its position is not known
        let moved = p.an.segs.iter().any(|s| (s.line as usize) < n);
        let why = if n > 0 && (lost || !moved) {
            Some(t!("position de départ inconnue", "start position unknown"))
        } else if n > 0 && sc.pos_mm[2] < front - 1e-6 {
            Some(t!(
                "l'outil doit être devant la pièce (Z {} ou plus)",
                "the tool must be in front of the part (Z {} or more)",
                fmt_len(front, self.settings.inch)
            ))
        } else if self.goto_limit(0, true).is_none() || !self.homed {
            Some(t!(
                "ZERO RET ($H) et course X nécessaires pour dégager X",
                "ZERO RET ($H) and the X travel are needed to clear X"
            ))
        } else {
            None
        };
        if let Some(why) = why {
            let w = t!(
                "RESTART impossible à la ligne {} : {why}.",
                "RESTART not possible at line {}: {why}.",
                n + 1
            );
            self.hist("RESTART", 0, w.clone());
            self.show_refusal(w);
            return;
        }
        let pre = if n == 0 {
            vec![]
        } else {
            restart_lines(&sc, self.goto_limit(0, true).unwrap_or(0.0))
        };
        let mut text = t!(
            "Reprise à la ligne {} :\n    {}\n\nEnvoyé avant (X au rayon) :\n",
            "Restart at line {}:\n    {}\n\nSent first (X in radius):\n",
            n + 1,
            p.raw[n].trim()
        );
        for l in &pre {
            text += &format!("    {l}\n");
        }
        text += &t!(
            "\nX+ doit éloigner l'outil de la pièce.",
            "\nX+ must move the tool away from the part."
        );
        self.confirm = Some(Confirm {
            title: tr("Reprise de programme").into(),
            text,
            action: ConfirmAct::Restart {
                start: n,
                pre,
                tool: 0,
            },
        });
    }

    /// VPS page of a lathe: threading assistant. Nothing goes to the machine from here.
    pub(super) fn screen_thread(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let inch = self.settings.inch;
        let run = self.streaming;
        let f = &mut self.thread;
        tc::section(ui, &t!("FILETAGE (G76)", "THREADING (G76)"));
        let mut tpi = 25.4 / f.lead.max(1e-6);
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            egui::Grid::new("thread")
                .striped(true)
                .num_columns(2)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    let sz = vec2(130.0, 44.0);
                    ui.label(t!("Filet", "Thread"));
                    ui.horizontal(|ui| {
                        tc::choice(ui, &mut f.external, true, &t!("EXTÉRIEUR", "EXTERNAL"), sz);
                        tc::choice(ui, &mut f.external, false, &t!("INTÉRIEUR", "INTERNAL"), sz);
                    });
                    ui.end_row();
                    ui.label(t!("Angle de l'outil", "Tool angle"));
                    ui.horizontal(|ui| {
                        for v in [60, 55, 29] {
                            tc::choice(ui, &mut f.angle, v, &format!("{v}°"), vec2(84.0, 44.0));
                        }
                    });
                    ui.end_row();
                    let l = t!("Diamètre nominal", "Nominal diameter");
                    ui.label(&l);
                    len_edit(ui, &l, &mut f.dia, inch);
                    ui.end_row();
                    let l = t!("Longueur", "Length");
                    ui.label(&l);
                    len_edit(ui, &l, &mut f.len, inch);
                    ui.end_row();
                    let l = t!("Pas", "Lead");
                    ui.label(&l);
                    len_edit(ui, &l, &mut f.lead, inch);
                    ui.end_row();
                    let l = t!("Filets par pouce", "Threads per inch");
                    ui.label(&l);
                    if tc::num_field(ui, &mut tpi, &NumSpec::new(&l, 2).range(0.5, 200.0)) {
                        f.lead = 25.4 / tpi;
                    }
                    ui.end_row();
                    let l = t!("Nombre de passes", "Number of passes");
                    ui.label(&l);
                    tc::int_field(ui, &mut f.passes, &NumSpec::new(&l, 0).range(1.0, 100.0));
                    ui.end_row();
                    let l = tr("Vitesse de broche");
                    ui.label(l);
                    tc::num_field(ui, &mut f.rpm, &NumSpec::new(l, 0).range(1.0, 10_000.0));
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut f.spring, t!("une passe à vide à la fin", "one spring pass at the end"));
                    ui.end_row();
                });
            ui.add_space(6.0);
            for l in [
                t!("Le filet finit sans dégagement : prévoir une gorge au bout.", "The thread ends without a pull-out: a relief groove is needed."),
                t!("FEED HOLD attend la fin de la passe. Arrêt immédiat : RESET ou arrêt d'urgence.", "FEED HOLD waits for the end of the pass. Immediate stop: RESET or E-stop."),
            ] {
                ui.label(RichText::new(l).color(AMBER));
            }
        });
        let res = self.thread.program(inch);
        let env = self.env_work();
        let ui_right = Rect::from_min_max(
            pos2(ui.max_rect().center().x + 6.0, ui.min_rect().min.y + 40.0),
            ui.max_rect().max,
        );
        ui.allocate_new_ui(UiBuilder::new().max_rect(ui_right), |ui| {
            let lines = match res {
                Ok(l) => l,
                Err(e) => {
                    ui.label(
                        RichText::new(format!("⚠ {e}"))
                            .strong()
                            .size(17.0)
                            .color(Color32::from_rgb(255, 110, 90)),
                    );
                    return;
                }
            };
            let bs = vec2(
                ((ui.available_width() - 16.0) / 3.0).floor().max(100.0),
                48.0,
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let title = t!("Filetage", "Threading");
                if tc::big(ui, "ADD TO PROGRAM", bs, tc::ACCENT_BG, !run).clicked() {
                    a.ui.push(UiAct::VpsPlace(PlaceIn::Edit, title.clone(), lines.clone()));
                }
                if tc::big(ui, "TO MDI", bs, tc::ACCENT_BG, !run).clicked() {
                    a.ui.push(UiAct::VpsPlace(PlaceIn::Mdi, title, lines.clone()));
                }
                if tc::big(ui, "TO LIST PROG", bs, GREEN, !run).clicked() {
                    a.ui.push(UiAct::VpsToListProg("thread.nc".into(), lines.join("\n")));
                }
            });
            ui.add_space(6.0);
            for l in &lines {
                ui.label(RichText::new(l).monospace());
            }
            ui.add_space(6.0);
            // shortcut: computed at every frame (a few dozen moves), cache it if it grows
            let an = gcode::analyze(
                &lathe::to_radius(
                    &lines
                        .iter()
                        .map(|l| gcode::clean_line(l))
                        .collect::<Vec<_>>(),
                ),
                self.settings.rapid,
            );
            let size = vec2(ui.available_width(), ui.available_height().max(180.0));
            vps_page::preview(ui, size, Some(&an), &mut self.vps_gfx, env);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The assistant gives back the M12 x 1.75 of #16, and every program it makes passes
    /// the check of a lathe with an encoder.
    #[test]
    fn assistant_filetage() {
        let f = ThreadForm::default();
        let v = f.program(false).unwrap();
        assert_eq!(v[5], "G76 X9.853 Z-20 K1.074 D0.34 F1.75 A60 P1");
        let mut caps = crate::core::Capabilities::from_lines(["[NEWOPT:LATHE,SS]"]);
        caps.turning = true;
        for external in [true, false] {
            for (angle, inch) in [(60, false), (55, true), (29, false)] {
                let f = ThreadForm {
                    external,
                    angle,
                    spring: true,
                    ..f.clone()
                };
                let l: Vec<String> = f
                    .program(inch)
                    .unwrap()
                    .iter()
                    .map(|l| gcode::clean_line(l))
                    .collect();
                let l = lathe::to_radius(&l);
                let t = Translator::new(caps.clone());
                assert_eq!(t.check(&l), vec![], "{f:?}");
                let cuts = |i: usize| {
                    let e = t.expansion_at(&l, i).unwrap().unwrap();
                    e.lines.iter().filter(|x| x.starts_with("G33")).count()
                };
                assert_eq!((cuts(5), cuts(6)), (10, 1), "{f:?}");
            }
        }
        let bad = ThreadForm {
            dia: 2.0,
            ..f.clone()
        };
        assert!(bad.program(false).is_err());
    }
}
