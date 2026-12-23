//! MACHINE > PARAMETERS of a Mach3 USB board: what Mach3 calls Motor Tuning, Ports & Pins
//! and Homing. The board keeps nothing: it is all in `machine.vcnc` on this computer, so
//! the page works without the board too.

use super::motors::{flag, mark, num, Map};
use super::*;
use crate::mach3::{
    Profile, IN_ESTOP, IN_LIM_NEG, IN_LIM_POS, IN_LOW, IN_PIN, IN_PROBE, OUT_PIN, SPEED_OUT, USE_A,
};

fn pin(ui: &mut egui::Ui, base: &Map, m: &mut Map, n: u32, name: &str, max: u32) {
    let now = m.get(&n).copied();
    let Some(v) = m.get_mut(&n) else { return };
    let text = |p: u32| match p {
        0 => "—".to_string(),
        p => format!("{name}{p}"),
    };
    mark(ui, base.get(&n).copied(), now, |ui| {
        egui::ComboBox::from_id_salt(("m3pin", n))
            .width(90.0)
            .selected_text(RichText::new(text(*v as u32)).strong())
            .show_ui(ui, |ui| {
                for p in 0..=max {
                    ui.selectable_value(v, p as f64, RichText::new(text(p)).size(17.0));
                }
            });
    });
}

fn head(ui: &mut egui::Ui, l: &[&str]) {
    for t in l {
        ui.label(RichText::new(*t).color(DIM));
    }
    ui.end_row();
}

impl App {
    /// The machine is a Mach3 USB board: connected, or chosen in the port list.
    pub(super) fn mach3(&self) -> bool {
        if self.connected() {
            self.caps.variant.starts_with("Mach3")
        } else {
            [MACH3_PORT, MACH3_SIM].contains(&self.port.as_str())
        }
    }

    /// At the connection: the setup page opens when this machine was never set up. The
    /// simulator never counts as set up: its saved file is enough.
    pub(super) fn mach3_first_setup(&mut self) {
        let ready = Profile::load(&self.mach3_file).is_ok_and(|p| p.ready);
        if !(ready || self.port == MACH3_SIM && self.mach3_file.exists()) {
            (self.screen, self.mach_sub) = (Screen::Machine, MachSub::Parameters);
        }
    }

    fn mach3_on(&self) -> bool {
        self.connected() && self.mach3()
    }

    /// The page follows the saved values: those of the board when it is connected, else
    /// those of the file. What was typed and not saved stays.
    pub(super) fn mach3_sync(&mut self) {
        let late = |t: &Instant| t.elapsed() > Duration::from_secs(1);
        if self.mach3_read.as_ref().is_none_or(|(t, _)| late(t)) {
            let p = Profile::load(&self.mach3_file);
            if !self.mach3_on() {
                let p = p.clone().unwrap_or_default();
                self.mach3_follow(p.all().collect());
            }
            self.mach3_read = Some((Instant::now(), p.map(|p| p.ready)));
        }
        if self.mach3_on() {
            let known = Profile::default();
            let now = known
                .all()
                .filter_map(|(n, _)| Some((n, *self.grbl.get(&n)?)));
            self.mach3_follow(now.collect());
        }
    }

    /// $22 is left out: the switches of the page tell whether there is a homing.
    fn mach3_follow(&mut self, mut now: BTreeMap<u32, f64>) {
        now.remove(&22);
        for (n, v) in now {
            let old = self.mach3_base.insert(n, v);
            let e = self.mach3_edit.entry(n).or_insert(v);
            if old.is_some_and(|o| o == *e) {
                *e = v;
            }
        }
    }

    /// Settings of the page that are not saved.
    pub(super) fn mach3_changed(&self) -> Vec<u32> {
        let l = self.mach3_edit.iter();
        l.filter(|(n, v)| {
            self.mach3_base
                .get(n)
                .is_none_or(|b| (b - **v).abs() > 1e-9)
        })
        .filter(|(n, _)| **n != 22)
        .map(|(n, _)| *n)
        .collect()
    }

    /// Page as a profile. Err: the setting that is out of range.
    fn mach3_profile(&self, mut p: Profile) -> Result<Profile, String> {
        for (n, v) in &self.mach3_edit {
            p.set(*n, *v)
                .map_err(|_| t!("${n} = {v} : valeur refusée", "${n} = {v}: value refused"))?;
        }
        // set up in simulation: a real board still asks to check and save
        p.ready |= self.port != MACH3_SIM;
        Ok(p)
    }

    pub(super) fn mach3_save(&mut self) {
        let old = Profile::load(&self.mach3_file);
        let p = match self.mach3_profile(old.clone().unwrap_or_default()) {
            Ok(p) => p,
            Err(e) => {
                self.mach3_notes = vec![e];
                return;
            }
        };
        if self.mach3_on() {
            // the driver checks, uses and saves them; steps per mm always sent: they are
            // what allows the first move
            let mut l = self.mach3_changed();
            l.extend((100..103).filter(|n| !self.mach3_changed().contains(n)));
            for n in l {
                self.send(Cmd::Line(format!("${n}={}", p.get(n))));
                if !self.grbl.contains_key(&n) {
                    // axis A not used: the board does not list it
                    self.mach3_base.insert(n, p.get(n));
                }
            }
            self.send(Cmd::Hidden("$$".into()));
        } else if let Err(e) = self.mach3_store(&p, old.is_err()) {
            self.mach3_notes = vec![e];
            return;
        }
        self.mach3_notes.clear();
        self.mach3_read = None;
        self.mach3_sync();
        self.log(t!(
            "[Réglages de la machine enregistrés]",
            "[Machine settings saved]"
        ));
    }

    /// Writes the file; an unreadable one is kept aside.
    fn mach3_store(&self, p: &Profile, bad: bool) -> Result<(), String> {
        let f = &self.mach3_file;
        let go = || -> std::io::Result<()> {
            std::fs::create_dir_all(f.parent().unwrap_or(Path::new(".")))?;
            if bad {
                std::fs::rename(f, f.with_extension("illisible"))?;
            }
            crate::shop::atomic_write(f, &p.to_text())
        };
        go().map_err(|e| t!("PAS enregistré : {e}", "NOT saved: {e}"))
    }

    /// The page in a dated .vcnc file of `dir`.
    pub(super) fn mach3_export(&self, dir: &Path) -> Result<PathBuf, String> {
        let p = self.mach3_profile(Profile::default())?;
        let day = crate::shop::now_local().replace([' ', ':'], "-");
        let f = dir.join(format!("machine-{day}.vcnc"));
        std::fs::create_dir_all(dir)
            .and_then(|()| crate::shop::atomic_write(&f, &p.to_export()))
            .map_err(|e| t!("Export impossible : {e}", "Export failed: {e}"))?;
        Ok(f)
    }

    /// Saved machine, for the export of the whole software. None: never set up.
    pub(super) fn mach3_text(&self) -> Option<String> {
        let p = Profile::load(&self.mach3_file).ok().filter(|p| p.ready)?;
        Some(p.to_export())
    }

    /// Machine of an import of the whole software. Returns what was done.
    pub(super) fn mach3_restore(&mut self, text: &str) -> String {
        let res = Profile::from_text(text).and_then(|mut p| {
            if self.connected() && self.mach3() {
                self.mach3_sync();
                self.mach3_edit.extend(p.all());
                return Ok(t!(
                    "machine Mach3 : à vérifier puis ENREGISTRER dans MACHINE › PARAMETERS",
                    "Mach3 machine: check, then SAVE in MACHINE › PARAMETERS"
                ));
            }
            let old = Profile::load(&self.mach3_file);
            let bad = old.is_err();
            let old = old.unwrap_or_default();
            (p.pos, p.build) = (old.pos, old.build);
            self.mach3_store(&p, bad)?;
            (self.mach3_read, self.mach3_edit) = (None, BTreeMap::new());
            self.mach3_base.clear();
            Ok(t!("machine Mach3", "Mach3 machine"))
        });
        res.unwrap_or_else(|e| t!("machine Mach3 : {e}", "Mach3 machine: {e}"))
    }

    pub(super) fn screen_mach3(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        self.mach3_sync();
        let on = self.connected();
        let free = !on || matches!(self.st.state.as_str(), "Idle" | "Alarm");
        let changed = self.mach3_changed().len();
        ui.horizontal(|ui| {
            tc::section(ui, &t!("MACHINE (CARTE MACH3 USB)", "MACHINE (MACH3 USB BOARD)"));
            if tc::btn(
                ui,
                &t!("ENREGISTRER ({changed})", "SAVE ({changed})"),
                vec2(180.0, 42.0),
                if changed > 0 { GREEN } else { GRAY },
                free,
            )
            .clicked()
            {
                a.ui.push(UiAct::Mach3Save);
            }
            if tc::btn(ui, "CANCEL", vec2(110.0, 42.0), CARD_HI, changed > 0).clicked() {
                self.mach3_edit = self.mach3_base.clone();
                self.mach3_notes.clear();
            }
            ui.separator();
            if tc::btn(ui, "IMPORT MACH3", vec2(160.0, 42.0), CARD_HI, free)
                .on_hover_text(t!(
                    "Convertir le profil .xml du dossier de Mach3 (souvent C:\\Mach3\\Mach3Mill.xml). Rien n'est enregistré avant ENREGISTRER.",
                    "Convert the .xml profile of the Mach3 folder (often C:\\Mach3\\Mach3Mill.xml). Nothing is saved before SAVE."
                ))
                .clicked()
            {
                a.ui.push(UiAct::OpenBrowser(BrowseFor::Mach3));
            }
            if tc::btn(ui, "IMPORT", vec2(110.0, 42.0), CARD_HI, free)
                .on_hover_text(t!(
                    "Reprendre une machine exportée par VANADIUM (.vcnc)",
                    "Take a machine exported by VANADIUM (.vcnc)"
                ))
                .clicked()
            {
                a.ui.push(UiAct::OpenBrowser(BrowseFor::Machine));
            }
            if !self.mach3() && tc::btn(ui, "GRBL $$", vec2(110.0, 42.0), CARD_HI, true).clicked() {
                self.mach3_open = false;
            }
            if tc::btn(ui, "EXPORT", vec2(110.0, 42.0), CARD_HI, true)
                .on_hover_text(t!(
                    "Copier les réglages de cette page dans un fichier .vcnc (sauvegarde, autre ordinateur)",
                    "Copy the settings of this page to a .vcnc file (backup, another computer)"
                ))
                .clicked()
            {
                a.ui.push(UiAct::Mach3Export);
            }
        });
        match self.mach3_read.as_ref().map(|r| &r.1) {
            Some(Ok(false)) if self.port == MACH3_SIM => {
                ui.label(t!(
                    "Simulation : tu peux tout essayer et enregistrer. Une vraie carte demandera de vérifier la page et d'ENREGISTRER avant de bouger.",
                    "Simulation: try and save anything. A real board will ask to check the page and SAVE before it moves."
                ));
            }
            Some(Ok(false)) => {
                ui.label(
                    RichText::new(t!(
                        "Machine pas encore réglée : 1. IMPORT MACH3, ou remplis la page à la main. 2. Vérifie chaque valeur. 3. ENREGISTRER.",
                        "Machine not set up yet: 1. IMPORT MACH3, or fill the page in by hand. 2. Check every value. 3. SAVE."
                    ))
                    .size(16.0)
                    .strong(),
                );
            }
            Some(Err(e)) => {
                ui.label(
                    RichText::new(t!(
                        "Fichier de la machine illisible ({e}) : IMPORT, ou remplis la page, puis ENREGISTRER.",
                        "Machine file unreadable ({e}): IMPORT, or fill the page in, then SAVE."
                    ))
                    .color(theme::ETAT_ALARME),
                );
            }
            _ => {}
        }
        ui.label(
            RichText::new(t!(
                "⚠ Une valeur fausse fait bouger la machine de travers : premier essai moteurs coupés, avec un arrêt d'urgence câblé qui coupe leur alimentation.",
                "⚠ A wrong value makes the machine move wrongly: first try with the motors off, with a wired emergency stop that cuts their power."
            ))
            .color(AMBER),
        );
        for n in &self.mach3_notes {
            ui.label(RichText::new(format!("• {n}")).color(AMBER));
        }
        ui.horizontal(|ui| {
            for (n, t) in [
                "MOTORS + S-CURVE",
                "INPUTS",
                "OUTPUTS + SPINDLE",
                "HOMING + LIMITS",
            ]
            .iter()
            .enumerate()
            {
                tc::choice(ui, &mut self.mach3_tab, n, t, vec2(190.0, 42.0));
            }
        });
        let tab = self.mach3_tab;
        if tab == 0 {
            return self.motors_tab(ui);
        }
        let pins = self.st.pins.clone();
        let base = &self.mach3_base;
        let m = &mut self.mach3_edit;
        let na = 3 + m.get(&USE_A).is_some_and(|v| *v != 0.0) as u32;
        let letter = |k: u32| ["X", "Y", "Z", "A"][k as usize];
        ui.separator();
        let grid = |id: &str, n: usize| {
            egui::Grid::new(id)
                .striped(true)
                .num_columns(n)
                .spacing([14.0, 6.0])
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                if tab == 1 {
                tc::section(ui, &t!("ENTRÉES", "INPUTS"));
                ui.label(
                    RichText::new(if !on {
                        t!(
                            "Connecte la carte pour voir ici les entrées actives.",
                            "Connect the board to see the active inputs here."
                        )
                    } else { t!(
                        "Actives maintenant : {} (P palpeur, X Y Z A capteurs, E arrêt d'urgence). Appuie sur chaque capteur à la main pour vérifier.",
                        "Active now: {} (P probe, X Y Z A switches, E emergency stop). Press each switch by hand to check.",
                        if pins.is_empty() { "—" } else { &pins }
                    ) })
                    .color(DIM),
                );
                grid("m3in", 7).show(ui, |ui| {
                    let low = t!("Actif bas", "Active low");
                    head(
                        ui,
                        &["", "Homing", &low, &t!("Limite +", "Limit +"), &low, &t!("Limite -", "Limit -"), &low],
                    );
                    for k in 0..na {
                        ui.label(RichText::new(letter(k)).strong().size(18.0));
                        for i in [k, IN_LIM_POS + k, IN_LIM_NEG + k] {
                            if i == 3 {
                                // homing of A by the board: never seen, not offered
                                ui.label("");
                                ui.label("");
                                continue;
                            }
                            pin(ui, base, m, IN_PIN + i, "IN", 15);
                            flag(ui, base, m, IN_LOW + i, 1);
                        }
                        ui.end_row();
                    }
                    for (i, t) in [
                        (IN_PROBE, t!("Palpeur", "Probe")),
                        (IN_ESTOP, t!("Arrêt d'urgence", "Emergency stop")),
                    ] {
                        ui.label(t);
                        pin(ui, base, m, IN_PIN + i, "IN", 15);
                        flag(ui, base, m, IN_LOW + i, 1);
                        ui.end_row();
                    }
                });
                }
                if tab == 2 {
                tc::section(ui, &t!("SORTIES ET BROCHE", "OUTPUTS AND SPINDLE"));
                grid("m3out", 2).show(ui, |ui| {
                    for (i, t) in [
                        t!("Broche (M3)", "Spindle (M3)"),
                        t!("Broche à l'envers (M4), — = la même", "Spindle reverse (M4), — = the same"),
                        t!("Arrosage (M8)", "Flood (M8)"),
                        t!("Brouillard (M7)", "Mist (M7)"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        ui.label(t);
                        pin(ui, base, m, OUT_PIN + i as u32, "OUT", 4);
                        ui.end_row();
                    }
                    ui.label(t!("Vitesse de la broche (borne AVI)", "Spindle speed (AVI terminal)"));
                    let now = m.get(&SPEED_OUT).copied();
                    if let Some(v) = m.get_mut(&SPEED_OUT) {
                        mark(ui, base.get(&SPEED_OUT).copied(), now, |ui| {
                            ui.horizontal(|ui| {
                                tc::choice(ui, v, 1.0, "0-10 V / PWM", vec2(150.0, 40.0));
                                tc::choice(ui, v, 0.0, "ON / OFF", vec2(110.0, 40.0));
                            });
                        });
                    }
                    ui.end_row();
                    if now == Some(0.0) {
                        return;
                    }
                    let rpm = tr("tr/min");
                    for (n, t) in [
                        (30, t!("Vitesse de broche à 100 % (10 V)", "Spindle speed at 100 % (10 V)")),
                        (31, t!("Vitesse de broche minimum", "Minimum spindle speed")),
                    ] {
                        ui.label(&t);
                        num(ui, base, m, n, &t, rpm, 0);
                        ui.end_row();
                    }
                });
                ui.label(
                    RichText::new(t!(
                        "0-10 V et PWM sortent de la même borne AVI (commun : ACM) et reçoivent la même commande : c'est la carte qui décide du type de signal, pas VANADIUM. Avant de brancher le variateur, mesure AVI au multimètre : 0 V à l'arrêt, environ 5 V à la moitié de la vitesse, 10 V au maximum. ON / OFF : la broche démarre et s'arrête seulement, AVI reste à 0.",
                        "0-10 V and PWM come out of the same AVI terminal (common: ACM) and get the same command: the board decides the kind of signal, not VANADIUM. Before wiring the drive, measure AVI with a multimeter: 0 V when stopped, about 5 V at half speed, 10 V at full speed. ON / OFF: the spindle only starts and stops, AVI stays at 0."
                    ))
                    .color(DIM),
                );
                }
                if tab == 3 {
                tc::section(ui, &t!("HOMING ET LIMITES", "HOMING AND LIMITS"));
                let no: Vec<&str> = (0..3)
                    .filter(|k| m.get(&(IN_PIN + k)).is_none_or(|v| *v == 0.0))
                    .map(letter)
                    .collect();
                if !no.is_empty() {
                    ui.label(
                        RichText::new(t!(
                            "Sans capteur de homing : {}. Pas de zéro machine ni de contrôle de la course sur ces axes : refais le zéro pièce après chaque mise sous tension. Quand tu ajoutes un capteur, choisis son entrée dans l'onglet INPUTS : le homing s'active tout seul.",
                            "Without a homing switch: {}. No machine zero and no travel check on these axes: set the work zero again after each power-up. When you add a switch, choose its input in the INPUTS tab: homing turns on by itself.",
                            no.join(" ")
                        ))
                        .color(AMBER),
                    );
                }
                grid("m3dir", 3).show(ui, |ui| {
                    head(ui, &["", &t!("Le homing va vers", "Homing goes to"), &t!("Capteur", "Switch")]);
                    for k in 0..3 {
                        ui.label(RichText::new(letter(k)).strong().size(18.0));
                        let bit = |v: &f64| (*v as u32 & (1 << k)) as f64;
                        let (old, now) = (base.get(&23).map(bit), m.get(&23).map(bit));
                        if let Some(v) = m.get_mut(&23) {
                            mark(ui, old, now, |ui| {
                                ui.horizontal(|ui| {
                                    let mut minus = bit(v) != 0.0;
                                    let l = letter(k);
                                    if tc::choice(ui, &mut minus, true, &format!("{l} -"), vec2(80.0, 40.0))
                                        | tc::choice(ui, &mut minus, false, &format!("{l} +"), vec2(80.0, 40.0))
                                    {
                                        *v = (*v as u32 & !(1 << k) | (minus as u32) << k) as f64;
                                    }
                                });
                            });
                        }
                        ui.label(match m.get(&(IN_PIN + k)) {
                            Some(p) if *p > 0.0 => format!("IN{p}"),
                            _ => t!("aucun (onglet INPUTS)", "none (INPUTS tab)"),
                        });
                        ui.end_row();
                    }
                });
                ui.label(RichText::new(t!(
                    "Choisis le côté où se trouve le capteur. Premier homing : vitesse lente et main sur l'arrêt d'urgence. Si l'axe s'éloigne du capteur, coupe et change ce côté, ou le « Sens inversé » du moteur si le JOG va aussi à l'envers.",
                    "Choose the side where the switch is. First homing: slow speed and a hand on the emergency stop. If the axis moves away from the switch, stop it and change this side, or \"Reversed\" of the motor if JOG also goes the wrong way."
                )).color(DIM));
                ui.add_space(8.0);
                grid("m3home", 2).show(ui, |ui| {
                    for (n, t, u, dec) in [
                        (25, t!("Vitesse de recherche du capteur", "Switch search speed"), "mm/min", 0),
                        (24, t!("Vitesse lente de mesure", "Slow measuring speed"), "mm/min", 0),
                        (27, t!("Recul après le capteur", "Pull-off from the switch"), "mm", 3),
                    ] {
                        ui.label(&t);
                        num(ui, base, m, n, &t, u, dec);
                        ui.end_row();
                    }
                    for (n, t) in [
                        (20, t!("Refuser les programmes hors course", "Refuse programs beyond the travel")),
                        (21, t!("Arrêt sur les capteurs de limite", "Stop on the limit switches")),
                    ] {
                        ui.label(t);
                        flag(ui, base, m, n, 1);
                        ui.end_row();
                    }
                });
                }
            });
    }

    /// Values of a Mach3 profile (.xml) or of a machine file (.vcnc) put on the page; SAVE
    /// keeps them.
    pub(super) fn mach3_import(&mut self, path: &Path) {
        self.mach3_sync();
        // Mach3 writes in the code page of Windows: only names have accents
        let res = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| {
                let t = String::from_utf8_lossy(&b);
                if t.contains("<profile>") {
                    Profile::from_mach3(&t)
                } else {
                    Profile::from_text(&t).map(|p| (p, vec![]))
                }
            });
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match res {
            Ok((p, notes)) => {
                self.mach3_edit.extend(p.all());
                self.mach3_notes = vec![t!(
                    "{name} lu : {} valeur(s) changent, encadrées en jaune. Vérifie, puis ENREGISTRER.",
                    "{name} read: {} value(s) change, framed in yellow. Check, then SAVE.",
                    self.mach3_changed().len()
                )];
                self.mach3_notes.extend(notes);
            }
            Err(e) => self.mach3_notes = vec![format!("{name} : {e}")],
        }
    }
}
