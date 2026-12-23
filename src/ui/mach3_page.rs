//! MACHINE > PARAMETERS of a Mach3 USB board: what Mach3 calls Motor Tuning, Ports & Pins
//! and Homing. The board keeps nothing, it is all on this computer (config `mach3.txt`).

use super::*;
use crate::mach3::{
    Profile, IN_ESTOP, IN_LIM_NEG, IN_LIM_POS, IN_LOW, IN_PIN, IN_PROBE, OUT_PIN, PULSE_KHZ,
    SMOOTH, USE_A,
};

fn num(ui: &mut egui::Ui, m: &mut BTreeMap<u32, f64>, n: u32, what: &str, unit: &str, dec: usize) {
    if let Some(v) = m.get_mut(&n) {
        let s = NumSpec::new(format!("{what} (${n})"), dec).suffix(unit);
        tc::num_field(ui, v, &s.range(0.0, 1e6).width(150.0));
    }
}

/// Switch kept as 0 / 1, or as one bit of a mask.
fn flag(ui: &mut egui::Ui, m: &mut BTreeMap<u32, f64>, n: u32, bit: u32) {
    if let Some(v) = m.get_mut(&n) {
        let mut on = *v as u32 & bit != 0;
        let txt = if on { tr("oui") } else { tr("non") };
        if ui.checkbox(&mut on, txt).changed() {
            *v = (*v as u32 & !bit | if on { bit } else { 0 }) as f64;
        }
    }
}

fn pin(ui: &mut egui::Ui, m: &mut BTreeMap<u32, f64>, n: u32, name: &str, max: u32) {
    let Some(v) = m.get_mut(&n) else { return };
    let text = |p: u32| match p {
        0 => "—".to_string(),
        p => format!("{name}{p}"),
    };
    egui::ComboBox::from_id_salt(("m3pin", n))
        .width(90.0)
        .selected_text(RichText::new(text(*v as u32)).strong())
        .show_ui(ui, |ui| {
            for p in 0..=max {
                ui.selectable_value(v, p as f64, RichText::new(text(p)).size(17.0));
            }
        });
}

fn head(ui: &mut egui::Ui, l: &[&str]) {
    for t in l {
        ui.label(RichText::new(*t).color(DIM));
    }
    ui.end_row();
}

impl App {
    pub(super) fn mach3(&self) -> bool {
        self.caps.variant.starts_with("Mach3")
    }

    pub(super) fn screen_mach3(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let idle = self.connected() && matches!(self.st.state.as_str(), "Idle" | "Alarm");
        let changed = self
            .grbl_edit
            .iter()
            .filter(|(k, v)| self.grbl.get(*k).is_some_and(|g| (*g - **v).abs() > 1e-9))
            .count();
        ui.horizontal(|ui| {
            tc::section(ui, &t!("CARTE MACH3 USB", "MACH3 USB BOARD"));
            if tc::btn(
                ui,
                &t!("ÉCRIRE ({changed})", "WRITE ({changed})"),
                vec2(140.0, 42.0),
                if changed > 0 { AMBER } else { GRAY },
                idle,
            )
            .clicked()
            {
                a.ui.push(UiAct::WriteGrbl);
            }
            if tc::btn(ui, "CANCEL", vec2(110.0, 42.0), CARD_HI, changed > 0).clicked() {
                a.ui.push(UiAct::RevertGrbl);
            }
            if tc::btn(ui, "IMPORT MACH3", vec2(170.0, 42.0), CARD_HI, idle)
                .on_hover_text(t!(
                    "Reprendre les réglages du profil .xml du dossier de Mach3. Rien n'est écrit avant ÉCRIRE.",
                    "Take the settings of the .xml profile of the Mach3 folder. Nothing is written before WRITE."
                ))
                .clicked()
            {
                a.ui.push(UiAct::OpenBrowser(BrowseFor::Mach3));
            }
        });
        ui.label(
            RichText::new(t!(
                "La carte ne garde rien : ces réglages sont sur cet ordinateur. ⚠ Une valeur fausse fait bouger la machine de travers : premier essai moteurs coupés, avec un arrêt d'urgence câblé qui coupe leur alimentation.",
                "The board keeps nothing: these settings are on this computer. ⚠ A wrong value makes the machine move wrongly: first try with the motors off, with a wired emergency stop that cuts their power."
            ))
            .color(AMBER),
        );
        for n in &self.mach3_notes {
            ui.label(RichText::new(format!("• {n}")).color(AMBER));
        }
        if self.grbl.is_empty() {
            return;
        }
        let pins = self.st.pins.clone();
        let m = &mut self.grbl_edit;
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
                tc::section(ui, &t!("AXES", "AXES"));
                grid("m3axes", 8).show(ui, |ui| {
                    head(
                        ui,
                        &[
                            "",
                            &t!("Pas par mm", "Steps per mm"),
                            &t!("Vitesse max", "Max speed"),
                            &t!("Accélération", "Acceleration"),
                            &t!("Course", "Travel"),
                            &t!("Sens inversé", "Reversed"),
                            &t!("Pas actif bas", "Step active low"),
                            &t!("Homing vers -", "Home to -"),
                        ],
                    );
                    for k in 0..na {
                        let (l, u) = (letter(k), if k < 3 { "mm" } else { "°" });
                        ui.label(RichText::new(l).strong().size(18.0));
                        num(ui, m, 100 + k, &t!("{l} : pas par mm", "{l}: steps per mm"), "", 4);
                        num(ui, m, 110 + k, &t!("{l} : vitesse max", "{l}: max speed"), &format!("{u}/min"), 0);
                        num(ui, m, 120 + k, &t!("{l} : accélération", "{l}: acceleration"), &format!("{u}/s²"), 1);
                        num(ui, m, 130 + k, &t!("{l} : course", "{l}: travel"), u, 2);
                        flag(ui, m, 3, 1 << k);
                        flag(ui, m, 2, 1 << k);
                        if k < 3 {
                            flag(ui, m, 23, 1 << k);
                        }
                        ui.end_row();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(t!("Axe A (4e axe, en degrés)", "A axis (4th axis, degrees)"));
                    flag(ui, m, USE_A, 1);
                });
                ui.add_space(8.0);
                tc::section(ui, &t!("ENTRÉES", "INPUTS"));
                ui.label(
                    RichText::new(t!(
                        "Actives maintenant : {} (P palpeur, X Y Z A capteurs, E arrêt d'urgence). Appuie sur chaque capteur à la main pour vérifier.",
                        "Active now: {} (P probe, X Y Z A switches, E emergency stop). Press each switch by hand to check.",
                        if pins.is_empty() { "—" } else { &pins }
                    ))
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
                            pin(ui, m, IN_PIN + i, "IN", 15);
                            flag(ui, m, IN_LOW + i, 1);
                        }
                        ui.end_row();
                    }
                    for (i, t) in [
                        (IN_PROBE, t!("Palpeur", "Probe")),
                        (IN_ESTOP, t!("Arrêt d'urgence", "Emergency stop")),
                    ] {
                        ui.label(t);
                        pin(ui, m, IN_PIN + i, "IN", 15);
                        flag(ui, m, IN_LOW + i, 1);
                        ui.end_row();
                    }
                });
                ui.add_space(8.0);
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
                        pin(ui, m, OUT_PIN + i as u32, "OUT", 4);
                        ui.end_row();
                    }
                    let rpm = tr("tr/min");
                    for (n, t) in [
                        (30, t!("Vitesse de broche à 100 % (10 V)", "Spindle speed at 100 % (10 V)")),
                        (31, t!("Vitesse de broche minimum", "Minimum spindle speed")),
                    ] {
                        ui.label(&t);
                        num(ui, m, n, &t, rpm, 0);
                        ui.end_row();
                    }
                });
                ui.add_space(8.0);
                tc::section(ui, &t!("HOMING ET LIMITES", "HOMING AND LIMITS"));
                grid("m3home", 2).show(ui, |ui| {
                    for (n, t, u, dec) in [
                        (25, t!("Vitesse de recherche du capteur", "Switch search speed"), "mm/min", 0),
                        (24, t!("Vitesse lente de mesure", "Slow measuring speed"), "mm/min", 0),
                        (27, t!("Recul après le capteur", "Pull-off from the switch"), "mm", 3),
                        (11, t!("Écart permis dans les coins", "Deviation allowed in corners"), "mm", 4),
                        (12, t!("Écart permis dans les arcs", "Deviation allowed in arcs"), "mm", 4),
                        (SMOOTH, t!("S-curve : temps d'adoucissement (0 = sans)", "S-curve: smoothing time (0 = off)"), "ms", 0),
                        (PULSE_KHZ, t!("Fréquence maximum des pas", "Highest step rate"), "kHz", 0),
                    ] {
                        ui.label(&t);
                        num(ui, m, n, &t, u, dec);
                        ui.end_row();
                    }
                    for (n, t) in [
                        (22, t!("Homing demandé à la connexion", "Homing asked at the connection")),
                        (20, t!("Refuser les programmes hors course", "Refuse programs beyond the travel")),
                        (21, t!("Arrêt sur les capteurs de limite", "Stop on the limit switches")),
                    ] {
                        ui.label(t);
                        flag(ui, m, n, 1);
                        ui.end_row();
                    }
                });
            });
    }

    /// Values of a Mach3 profile put on the page; WRITE sends them.
    pub(super) fn mach3_import(&mut self, path: &Path) {
        // Mach3 writes in the code page of Windows: only names have accents
        let res = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| Profile::from_mach3(&String::from_utf8_lossy(&b)));
        match res {
            Ok((p, notes)) => {
                for (n, v) in p.all() {
                    if self.grbl.contains_key(&n) || n % 10 == 3 {
                        self.grbl_edit.insert(n, v);
                    }
                }
                self.mach3_notes = notes;
                self.mach3_notes.push(t!(
                    "profil lu : vérifie, puis ÉCRIRE",
                    "profile read: check, then WRITE"
                ));
            }
            Err(e) => self.mach3_notes = vec![e],
        }
    }
}
