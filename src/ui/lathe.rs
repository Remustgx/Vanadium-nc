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

/// Drilling on the axis of the part: lengths in mm.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DrillForm {
    dia: f64,
    depth: f64,
    /// The depth is the one of the full diameter: the point (118°) goes further.
    full: bool,
    /// Depth of a peck, the chips are cleared after each. 0: in one go.
    peck: f64,
    rpm: f64,
    /// mm/min
    feed: f64,
}

impl Default for DrillForm {
    fn default() -> Self {
        Self {
            dia: 10.0,
            depth: 20.0,
            full: false,
            peck: 3.0,
            rpm: 800.0,
            feed: 60.0,
        }
    }
}

/// Z in front of the part where the chips are cleared, and gap left before cutting again.
const DRILL_CLEAR: f64 = 2.0;
const DRILL_GAP: f64 = 0.5;

impl DrillForm {
    /// Depth of the point.
    fn bottom(&self) -> f64 {
        // 118°: the point is Ø / 2 / tan 59° long
        self.depth
            + if self.full {
                self.dia / 2.0 / 59f64.to_radians().tan()
            } else {
                0.0
            }
    }

    /// Program in the unit of the screen: plain G0 / G1, the drilling cycles only work in
    /// G17. Err: what is wrong.
    pub(super) fn program(&self, inch: bool) -> Result<Vec<String>, String> {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if ![self.dia, self.depth, self.rpm, self.feed]
            .into_iter()
            .all(ok)
        {
            return Err(t!(
                "diamètre, profondeur, vitesse et avance doivent être plus grands que 0",
                "diameter, depth, speed and feed must be above 0"
            ));
        }
        let bottom = self.bottom();
        let peck = if ok(self.peck) { self.peck } else { bottom };
        if bottom / peck > 200.0 {
            return Err(t!(
                "plus de 200 débourrages : augmente la profondeur par passe",
                "more than 200 pecks: raise the depth per peck"
            ));
        }
        let (u, dec) = if inch { (25.4, 4) } else { (1.0, 3) };
        let n = |mm: f64| crate::core::cycles::num(mm / u, dec);
        let clear = format!("G0 Z{}", n(DRILL_CLEAR));
        let mut v = vec![
            format!("G{} G90 G94 G18", if inch { 20 } else { 21 }),
            format!("S{:.0} M3", self.rpm),
            "G4 P3".into(),
            clear.clone(),
            "G0 X0".into(),
        ];
        let mut z = 0.0;
        loop {
            // a last crumb is taken with the peck before it
            z = if z + peck > bottom - 0.01 {
                bottom
            } else {
                z + peck
            };
            v.push(format!("G1 Z{} F{}", n(-z), n(self.feed)));
            v.push(clear.clone());
            if z >= bottom {
                break;
            }
            v.push(format!("G0 Z{}", n(DRILL_GAP - z)));
        }
        v.extend(["M5".into(), "M30".into()]);
        Ok(v)
    }
}

/// "Foret 10 mm": kind and size of a lathe tool.
pub(super) fn tool_label(t: &config::TurnTool, inch: bool) -> String {
    let size = if t.kind == config::TurnKind::Thread {
        format!("{}°", t.size)
    } else {
        format!("{} {}", fmt_len(t.size, inch), ulabel(inch))
    };
    format!("{} · {} {size}", t.kind.name(), t.kind.size_name())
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

    /// TOOL page of a lathe: its own tools, nothing of the mill's table.
    pub(super) fn screen_turn_tools(&mut self, ui: &mut egui::Ui) {
        use config::{TurnKind, TurnTool};
        let inch = self.settings.inch;
        tc::section(ui, &t!("TOOL : OUTILS DE TOUR", "TOOL: LATHE TOOLS"));
        ui.label(
            RichText::new(t!(
                "Aide-mémoire de tes outils. VANADIUM n'applique ni correcteur ni rayon de bec : refais le zéro X et Z à chaque changement d'outil.",
                "A reminder of your tools. VANADIUM applies no offset and no nose radius: set the X and Z zero again at each tool change."
            ))
            .color(AMBER),
        );
        ui.add_space(8.0);
        let (mut add, mut del) = (false, None);
        let s = &mut self.settings;
        egui::ScrollArea::both()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                egui::Grid::new("turn-tools")
                    .striped(true)
                    .num_columns(7)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        for h in [
                            "",
                            "T",
                            "Type",
                            &t!("Cote", "Size"),
                            tr("Matériau"),
                            tr("Description"),
                            "",
                        ] {
                            ui.label(head(h));
                        }
                        ui.end_row();
                        for (i, t) in s.turn_tools.iter_mut().enumerate() {
                            let on = i == s.turn_sel;
                            let l = if on {
                                t!("EN PLACE", "IN PLACE")
                            } else {
                                t!("UTILISER", "USE")
                            };
                            tc::choice(ui, &mut s.turn_sel, i, &l, vec2(94.0, 42.0));
                            tc::int_field(
                                ui,
                                &mut t.num,
                                &NumSpec::new(tr("Numéro d'outil"), 0)
                                    .range(1.0, 99.0)
                                    .width(56.0),
                            );
                            egui::ComboBox::from_id_salt(("turn-kind", i))
                                .width(190.0)
                                .selected_text(RichText::new(t.kind.name()).size(15.0))
                                .show_ui(ui, |ui| {
                                    for k in TurnKind::ALL {
                                        if ui
                                            .selectable_value(
                                                &mut t.kind,
                                                k,
                                                RichText::new(k.name()).size(17.0),
                                            )
                                            .changed()
                                        {
                                            t.size = k.size();
                                        }
                                    }
                                });
                            ui.horizontal(|ui| {
                                let l = t.kind.size_name();
                                ui.add_sized([100.0, 40.0], egui::Label::new(&l));
                                if t.kind == TurnKind::Thread {
                                    tc::num_field(
                                        ui,
                                        &mut t.size,
                                        &NumSpec::new(&l, 1).suffix("°").range(1.0, 180.0),
                                    );
                                } else {
                                    len_edit(ui, &l, &mut t.size, inch);
                                }
                            });
                            egui::ComboBox::from_id_salt(("turn-mat", i))
                                .width(150.0)
                                .selected_text(RichText::new(tr(&t.material)).size(15.0))
                                .show_ui(ui, |ui| {
                                    for m in config::TOOL_MATERIALS {
                                        ui.selectable_value(
                                            &mut t.material,
                                            m.to_string(),
                                            RichText::new(tr(m)).size(17.0),
                                        );
                                    }
                                });
                            ui.add_sized(
                                [190.0, 40.0],
                                egui::TextEdit::singleline(&mut t.desc)
                                    .vertical_align(egui::Align::Center),
                            );
                            if tc::btn(
                                ui,
                                "🗑",
                                vec2(44.0, 42.0),
                                Color32::from_rgb(90, 40, 40),
                                !on,
                            )
                            .on_hover_text(tr("Supprimer"))
                            .on_disabled_hover_text(t!(
                                "Outil en place : choisis-en un autre avant de le supprimer",
                                "Tool in place: choose another one before deleting it"
                            ))
                            .clicked()
                            {
                                del = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                ui.add_space(4.0);
                add = tc::btn(ui, "+ ADD TOOL", vec2(200.0, 44.0), tc::ACCENT_BG, true).clicked();
            });
        if add {
            let n = s.turn_tools.iter().map(|t| t.num).max().unwrap_or(0) + 1;
            s.turn_tools.push(TurnTool::new(n, TurnKind::Turn));
        }
        if let Some(i) = del.filter(|i| *i != s.turn_sel) {
            s.turn_tools.remove(i);
            s.turn_sel -= usize::from(i < s.turn_sel);
        }
    }

    fn drill_form(&mut self, ui: &mut egui::Ui) {
        let inch = self.settings.inch;
        let f = &mut self.drill;
        egui::Grid::new("drill")
            .striped(true)
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                let drills = || {
                    let t = self.settings.turn_tools.iter();
                    t.filter(|t| t.kind == config::TurnKind::Drill)
                };
                if drills().next().is_some() {
                    ui.label(t!("Foret (page TOOL)", "Drill (TOOL page)"));
                    let name = |t: &config::TurnTool| {
                        format!(
                            "T{}  Ø {} {}  {}",
                            t.num,
                            fmt_len(t.size, inch),
                            ulabel(inch),
                            t.desc
                        )
                    };
                    let cur = drills().find(|t| t.size == f.dia).map_or("—".into(), name);
                    egui::ComboBox::from_id_salt("drill-tool")
                        .width(240.0)
                        .selected_text(cur)
                        .show_ui(ui, |ui| {
                            for t in drills() {
                                ui.selectable_value(
                                    &mut f.dia,
                                    t.size,
                                    RichText::new(name(t)).size(17.0),
                                );
                            }
                        });
                    ui.end_row();
                }
                let l = t!("Diamètre du foret", "Drill diameter");
                ui.label(&l);
                len_edit(ui, &l, &mut f.dia, inch);
                ui.end_row();
                let l = t!("Profondeur", "Depth");
                ui.label(&l);
                len_edit(ui, &l, &mut f.depth, inch);
                ui.end_row();
                ui.label(t!("Mesurée", "Measured"));
                ui.horizontal(|ui| {
                    let sz = vec2(150.0, 44.0);
                    tc::choice(
                        ui,
                        &mut f.full,
                        false,
                        &t!("À LA POINTE", "AT THE POINT"),
                        sz,
                    );
                    tc::choice(
                        ui,
                        &mut f.full,
                        true,
                        &t!("PLEIN DIAMÈTRE", "FULL DIAMETER"),
                        sz,
                    );
                });
                ui.end_row();
                let l = t!("Débourrage tous les (0 = non)", "Peck every (0 = none)");
                ui.label(&l);
                len_edit(ui, &l, &mut f.peck, inch);
                ui.end_row();
                let l = tr("Vitesse de broche");
                ui.label(l);
                tc::num_field(ui, &mut f.rpm, &NumSpec::new(l, 0).range(1.0, 10_000.0));
                ui.end_row();
                let l = t!("Avance", "Feed");
                ui.label(&l);
                ui.horizontal(|ui| {
                    feed_edit(ui, &l, &mut f.feed, inch);
                    let per = f.feed / f.rpm.max(1.0) / unit_f(inch);
                    let l = if inch {
                        t!("po/tr", "in/rev")
                    } else {
                        t!("mm/tr", "mm/rev")
                    };
                    ui.label(RichText::new(format!("= {per:.3} {l}")).color(DIM));
                });
                ui.end_row();
            });
        ui.add_space(6.0);
        for l in [
            t!(
                "X0 = le foret sur l'axe de la broche. Z0 = la pointe sur la face de la pièce.",
                "X0 = drill on the spindle axis. Z0 = the point on the face of the part."
            ),
            t!(
                "La pointe descend à Z {} {} : vérifie la place derrière la pièce (mandrin).",
                "The point goes to Z {} {}: check the room behind the part (chuck).",
                fmt_len(-f.bottom(), inch),
                ulabel(inch)
            ),
        ] {
            ui.label(RichText::new(l).color(AMBER));
        }
    }

    /// VPS page of a lathe: threading and drilling. Nothing goes to the machine from here.
    pub(super) fn screen_turning(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let inch = self.settings.inch;
        let run = self.streaming;
        let top = ui.cursor().min.y;
        ui.horizontal(|ui| {
            let sz = vec2(170.0, 44.0);
            tc::choice(
                ui,
                &mut self.drilling,
                false,
                &t!("FILETAGE", "THREADING"),
                sz,
            );
            tc::choice(ui, &mut self.drilling, true, &t!("PERÇAGE", "DRILLING"), sz);
        });
        ui.add_space(8.0);
        let (title, file, res) = if self.drilling {
            ui.columns(2, |cols| self.drill_form(&mut cols[0]));
            (
                t!("Perçage", "Drilling"),
                "drill.nc",
                self.drill.program(inch),
            )
        } else {
            self.thread_form(ui);
            (
                t!("Filetage", "Threading"),
                "thread.nc",
                self.thread.program(inch),
            )
        };
        let env = self.env_work();
        let ui_right =
            Rect::from_min_max(pos2(ui.max_rect().center().x + 6.0, top), ui.max_rect().max);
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
                if tc::big(ui, "ADD TO PROGRAM", bs, tc::ACCENT_BG, !run).clicked() {
                    a.ui.push(UiAct::VpsPlace(PlaceIn::Edit, title.clone(), lines.clone()));
                }
                if tc::big(ui, "TO MDI", bs, tc::ACCENT_BG, !run).clicked() {
                    a.ui.push(UiAct::VpsPlace(PlaceIn::Mdi, title, lines.clone()));
                }
                if tc::big(ui, "TO LIST PROG", bs, GREEN, !run).clicked() {
                    a.ui.push(UiAct::VpsToListProg(file.into(), lines.join("\n")));
                }
            });
            ui.add_space(6.0);
            // many pecks: the list scrolls, the preview keeps its place
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .max_height((ui.available_height() - 240.0).max(90.0))
                .show(ui, |ui| {
                    for l in &lines {
                        ui.label(RichText::new(l).monospace());
                    }
                });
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

    fn thread_form(&mut self, ui: &mut egui::Ui) {
        let inch = self.settings.inch;
        let f = &mut self.thread;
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drilling: every peck starts from metal already cut, the last one ends at the depth,
    /// and the program passes the check of GRBL 1.1 as of grblHAL.
    #[test]
    fn assistant_percage() {
        let f = DrillForm::default();
        for (f, inch, cuts, bottom) in [
            (f.clone(), false, 7, 20.0),
            (
                DrillForm {
                    peck: 0.0,
                    ..f.clone()
                },
                false,
                1,
                20.0,
            ),
            (
                DrillForm {
                    peck: 5.0,
                    ..f.clone()
                },
                true,
                4,
                20.0,
            ),
            // 10 mm at 118°: 3.004 mm of point
            (
                DrillForm {
                    full: true,
                    peck: 0.0,
                    ..f.clone()
                },
                false,
                1,
                23.004,
            ),
            (
                DrillForm {
                    depth: 6.005,
                    ..f.clone()
                },
                false,
                2,
                6.005,
            ),
        ] {
            let l: Vec<String> = f
                .program(inch)
                .unwrap()
                .iter()
                .map(|l| gcode::clean_line(l))
                .collect();
            let l = lathe::to_radius(&l);
            for info in ["[NEWOPT:LATHE,SS]", "[VER:1.1h.20190825:]"] {
                let mut caps = crate::core::Capabilities::from_lines([info]);
                caps.turning = true;
                let t = Translator::new(caps);
                assert_eq!(t.check(&l), vec![], "{f:?} {info}");
                // the cycles would drill along Y in G18: refused, as the help says
                let g83 = lathe::to_radius(&["G0X0Z2", "G83X0Z-20R2Q3F60", "G80", "M30"]);
                assert!(!t.check(&g83).is_empty(), "{info}: G83 accepted");
            }
            let (mut done, mut n) = (0.0f64, 0);
            for s in &gcode::analyze(&l, 1000.0).segs {
                let z = s.b[2] as f64;
                if s.rapid {
                    assert!(z > done, "{f:?}: rapid into the metal, Z {z}");
                } else {
                    assert_eq!((s.a[0], s.b[0]), (0.0, 0.0), "on the axis");
                    assert!(z < done, "{f:?}: Z {z}");
                    (done, n) = (z, n + 1);
                }
            }
            assert!((done + bottom).abs() < 0.002, "{f:?}: ends at {done}");
            assert_eq!(n, cuts, "{f:?}");
        }
        for bad in [
            DrillForm {
                depth: 0.0,
                ..f.clone()
            },
            DrillForm {
                feed: f64::NAN,
                ..f.clone()
            },
            DrillForm {
                peck: 0.01,
                ..f.clone()
            },
        ] {
            assert!(bad.program(false).is_err(), "{bad:?}");
        }
    }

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
