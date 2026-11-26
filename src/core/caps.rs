//! Capacités du contrôleur, lues dans la réponse à `$I` au branchement.
//! Toutes les décisions (taille du tampon, M6, cycles...) se prennent sur ces
//! capacités, jamais sur le numéro de version.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Firmware {
    /// GRBL 1.1 (ou carte qui ne s'identifie pas) : valeurs prudentes.
    Grbl,
    GrblHal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Capabilities {
    pub firmware: Firmware,
    /// Texte de `[VER:...]`.
    pub version: String,
    pub axes: u8,
    /// Lettres des axes (`[AXS:5:XYZXY]`) : une lettre répétée = 2e moteur du même axe.
    pub axis_letters: String,
    /// Taille du tampon de réception série (octets).
    pub rx_buffer: usize,
    /// M6 exécuté par le contrôleur.
    pub native_m6: bool,
    /// Table d'outils dans le contrôleur (G43 Hn, G10 L1, M61).
    pub tool_table: bool,
    /// G73, G81 à G89 exécutés par le contrôleur.
    pub drill_cycles: bool,
    /// Broche synchronisée (filetage G33 / G76).
    pub spindle_sync: bool,
    /// SINGLE BLOCK géré par le contrôleur.
    pub single_block: bool,
    /// M1 (OPTION STOP) géré par le contrôleur.
    pub optional_stop: bool,
    /// Repères G59.1, G59.2, G59.3 (en plus de G54 à G59).
    pub extra_wcs: bool,
}

impl Default for Capabilities {
    /// GRBL 1.1 : rien de plus que le minimum, tampon de 128 octets.
    fn default() -> Self {
        Self {
            firmware: Firmware::Grbl,
            version: String::new(),
            axes: 3,
            axis_letters: "XYZ".into(),
            rx_buffer: 128,
            native_m6: false,
            tool_table: false,
            drill_cycles: false,
            spindle_sync: false,
            single_block: false,
            optional_stop: false,
            extra_wcs: false,
        }
    }
}

impl Capabilities {
    /// Lit une ligne de la réponse à `$I` (les autres lignes sont ignorées).
    /// GRBL 1.1 : `[VER:1.1h.20190825:]`, `[OPT:V,15,128]`.
    /// grblHAL : en plus `[OPT:VNMSL,35,1024,3,0]` (axes, taille de la table d'outils),
    /// `[NEWOPT:ENUMS,RT+,TC,SS,...]`, `[FIRMWARE:grblHAL]`, `[AXS:3:XYZ]`.
    pub fn feed(&mut self, line: &str) {
        let Some(inner) = line.trim().strip_prefix('[').and_then(|l| l.strip_suffix(']')) else { return };
        let Some((key, val)) = inner.split_once(':') else { return };
        match key {
            "VER" => self.version = val.trim_end_matches(':').to_string(),
            "FIRMWARE" => {
                if val.to_ascii_lowercase().contains("grblhal") {
                    self.set_hal();
                }
            }
            "OPT" => {
                let f: Vec<&str> = val.split(',').collect();
                if let Some(rx) = f.get(2).and_then(|v| v.trim().parse::<usize>().ok()) {
                    if rx >= 64 {
                        self.rx_buffer = rx;
                    }
                }
                if let Some(ax) = f.get(3).and_then(|v| v.trim().parse::<u8>().ok()) {
                    if (1..=9).contains(&ax) {
                        self.axes = ax;
                    }
                }
                if let Some(tt) = f.get(4).and_then(|v| v.trim().parse::<u32>().ok()) {
                    self.tool_table = tt > 0;
                }
            }
            "NEWOPT" => {
                self.set_hal(); // seul grblHAL envoie NEWOPT
                for o in val.split(',').map(str::trim) {
                    match o {
                        "TC" | "ATC" => self.native_m6 = true,
                        "SS" => self.spindle_sync = true,
                        _ => {}
                    }
                }
            }
            "AXS" => {
                let mut it = val.split(':');
                if let Some(n) = it.next().and_then(|v| v.parse::<u8>().ok()) {
                    if (1..=9).contains(&n) {
                        self.axes = n;
                    }
                }
                if let Some(l) = it.next().filter(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphabetic())) {
                    self.axis_letters = l.to_ascii_uppercase();
                }
            }
            _ => {}
        }
    }

    /// grblHAL exécute toujours les cycles de perçage, M1 et le bloc à bloc.
    fn set_hal(&mut self) {
        self.firmware = Firmware::GrblHal;
        self.drill_cycles = true;
        self.single_block = true;
        self.optional_stop = true;
        self.extra_wcs = true;
    }

    #[cfg(test)]
    pub fn from_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut c = Self::default();
        for l in lines {
            c.feed(l);
        }
        c
    }

    /// Résumé d'une ligne pour la console.
    pub fn summary(&self) -> String {
        let fw = match self.firmware {
            Firmware::Grbl => "GRBL",
            Firmware::GrblHal => "grblHAL",
        };
        let mut s = format!("{fw} {} · {} axes · RX {}", self.version, self.axes, self.rx_buffer);
        for (on, name) in [(self.native_m6, "M6"), (self.tool_table, "TOOLS"), (self.drill_cycles, "G81-89"), (self.spindle_sync, "SPINDLE SYNC"), (self.extra_wcs, "G59.1-G59.3")] {
            if on {
                s += " · ";
                s += name;
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_grbl_11() {
        let c = Capabilities::from_lines(["[VER:1.1h.20190825:]", "[OPT:V,15,128]", "ok"]);
        assert_eq!(c.firmware, Firmware::Grbl);
        assert_eq!(c.rx_buffer, 128);
        assert_eq!(c.axes, 3);
        assert!(!c.native_m6 && !c.drill_cycles && !c.tool_table && !c.spindle_sync);
        assert_eq!(c.version, "1.1h.20190825");
        // carte muette : valeurs prudentes
        assert_eq!(Capabilities::from_lines([]), Capabilities::default());
    }

    #[test]
    fn detection_grblhal() {
        let c = Capabilities::from_lines([
            "[VER:1.1f.20240101:]",
            "[OPT:VNMSL,35,1024,4,0]",
            "[AXS:4:XYZA]",
            "[NEWOPT:ENUMS,RT+,HOME,TC,SED]",
            "[FIRMWARE:grblHAL]",
        ]);
        assert_eq!(c.firmware, Firmware::GrblHal);
        assert_eq!(c.rx_buffer, 1024);
        assert_eq!(c.axes, 4);
        assert_eq!(c.axis_letters, "XYZA");
        // GRBL Mega 5X d'une MPCNC : X et Y doubles
        let m = Capabilities::from_lines(["[VER:1.1l.20190605:]", "[AXS:5:XYZXY]", "[OPT:VNM,35,255,48]"]);
        assert_eq!((m.firmware, m.axes, m.axis_letters.as_str(), m.rx_buffer), (Firmware::Grbl, 5, "XYZXY", 255));
        assert!(c.native_m6 && c.drill_cycles && c.single_block && c.optional_stop);
        assert!(!c.tool_table && !c.spindle_sync, "décidé sur NEWOPT / OPT, pas sur la version");
        let ss = Capabilities::from_lines(["[OPT:VNMSL,35,1024,3,100]", "[NEWOPT:SS]"]);
        assert!(ss.spindle_sync && ss.tool_table && !ss.native_m6);
    }
}
