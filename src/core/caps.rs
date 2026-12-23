//! Controller capabilities, read from the reply to `$I` on connection.
//! All decisions (buffer size, M6, cycles...) are made on these
//! capabilities, never on the version number.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Firmware {
    /// GRBL 1.1 (or a board that doesn't identify itself): safe defaults.
    Grbl,
    GrblHal,
    /// Smoothieware: recognized only to tell the operator it isn't supported.
    Smoothie,
    /// Grbl_ESP32 (ancestor of FluidNC): numbered `$` settings, WiFi, SD card.
    GrblEsp32,
    /// FluidNC (ESP32): settings in a YAML config file (`$CD`, `$/axes/x/...=`).
    FluidNc,
}

/// How the controller settings are read and written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsStyle {
    /// Numbered `$n=value` (`$$`): GRBL 1.1, grbl-Mega, grblHAL, Grbl_ESP32.
    Numbered,
    /// YAML tree (`$CD` to read, `$/path=value` to change, `$CD=file` to save): FluidNC.
    Yaml,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Capabilities {
    pub firmware: Firmware,
    /// Text of `[VER:...]`.
    pub version: String,
    /// Text stored in the board by its owner (`$I=text`), at the end of `[VER:...]`.
    pub build: String,
    /// grblHAL in lathe mode (`LATHE` in NEWOPT).
    pub lathe: bool,
    /// The operator says it is a lathe (#16), whatever the board says: Haas threading.
    pub turning: bool,
    pub axes: u8,
    /// Axis letters (`[AXS:5:XYZXY]`): a repeated letter = 2nd motor of the same axis.
    pub axis_letters: String,
    /// Size of the serial receive buffer (bytes).
    pub rx_buffer: usize,
    /// M6 run by the controller.
    pub native_m6: bool,
    /// Tool table in the controller (G43 Hn, G10 L1, M61).
    pub tool_table: bool,
    /// G73, G81 to G89 run by the controller.
    pub drill_cycles: bool,
    /// Synchronized spindle (threading G33 / G76).
    pub spindle_sync: bool,
    /// SINGLE BLOCK handled by the controller.
    pub single_block: bool,
    /// M1 (OPTION STOP) handled by the controller.
    pub optional_stop: bool,
    /// Work offsets G59.1, G59.2, G59.3 (in addition to G54 to G59).
    pub extra_wcs: bool,
    /// `$$` / `$n=` settings.
    pub dollar_settings: bool,
    /// Variant shown to the operator (grbl-Mega-5X, FluidNC...): never used for decisions.
    pub variant: String,
    pub settings: SettingsStyle,
    /// Settings described by the controller (`$ES` / `$EG`, grblHAL).
    pub setting_descriptions: bool,
    /// Longest line the controller accepts (None = no known limit besides the buffer).
    pub line_max: Option<usize>,
    /// Splines G5 / G5.1 and scaling G50 / G51.
    pub splines_scaling: bool,
    /// SD card (or local file system) on the controller: list, upload, run.
    pub sd_card: bool,
    /// Board on WiFi: a program is never streamed over the air (SD only).
    pub wifi: bool,
    /// Wired network (grblHAL `ETH`): streaming over TCP stays allowed.
    pub ethernet: bool,
    /// G93 (inverse time feed) run by the controller.
    pub inverse_time: bool,
    /// G41 / G42 run by the controller (grblHAL built with CUTTER_COMP_ENABLE, `CCMP`).
    pub cutter_comp: bool,
    /// Reply not recognized but GRBL-like: safe GRBL 1.1 values are used.
    pub warning: Option<String>,
}

impl Default for Capabilities {
    /// GRBL 1.1: nothing beyond the minimum, 128-byte buffer.
    fn default() -> Self {
        Self {
            firmware: Firmware::Grbl,
            version: String::new(),
            build: String::new(),
            lathe: false,
            turning: false,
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
            dollar_settings: true,
            variant: "GRBL".into(),
            settings: SettingsStyle::Numbered,
            setting_descriptions: false,
            line_max: Some(crate::gcode::GRBL_LINE_MAX),
            splines_scaling: false,
            sd_card: false,
            wifi: false,
            ethernet: false,
            inverse_time: true,
            cutter_comp: false,
            warning: None,
        }
    }
}

impl Capabilities {
    /// Reads one line of the reply to `$I` (other lines are ignored).
    /// GRBL 1.1: `[VER:1.1h.20190825:]`, `[OPT:V,15,128]`.
    /// grblHAL: additionally `[OPT:VNMSL,35,1024,3,0]` (axes, tool table size),
    /// `[NEWOPT:ENUMS,RT+,TC,SS,...]`, `[FIRMWARE:grblHAL]`, `[AXS:3:XYZ]`.
    pub fn feed(&mut self, line: &str) {
        // Smoothieware reply to `version` (not supported, only recognized):
        // "Build version: edge-3332442, Build date: Jan 1 2020, MCU: LPC1769, System Clock: 120MHz"
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("Build version:") {
            self.firmware = Firmware::Smoothie;
            self.variant = "Smoothieware".into();
            self.version = rest.split(',').next().unwrap_or("").trim().to_string();
            return;
        }
        if self.firmware == Firmware::Smoothie {
            return;
        }
        let Some(inner) = line
            .trim()
            .strip_prefix('[')
            .and_then(|l| l.strip_suffix(']'))
        else {
            return;
        };
        let Some((key, val)) = inner.split_once(':') else {
            return;
        };
        match key {
            "VER" => {
                // FluidNC: "[VER:3.7 FluidNC v3.7.8 (esp32-wifi) :...]"
                // after the first ':', the text of the owner
                let (v, build) = val.split_once(':').unwrap_or((val, ""));
                self.build = build.trim().to_string();
                let (num, rest) = v.split_once(' ').unwrap_or((v, ""));
                self.version = num.to_string();
                if rest.to_ascii_lowercase().contains("fluidnc") {
                    let ver = rest.split_whitespace().nth(1).unwrap_or("").to_string();
                    self.set_fluidnc(ver, rest.to_ascii_lowercase().contains("wifi"));
                } else if self.firmware == Firmware::Grbl
                    && (num.starts_with("1.2") || num.starts_with("1.3"))
                {
                    // Grbl_ESP32 numbers itself 1.2 / 1.3 (GRBL 1.1 stopped at 1.1)
                    self.set_esp32();
                }
            }
            "FIRMWARE" => {
                if val.to_ascii_lowercase().contains("grblhal") {
                    self.set_hal();
                }
            }
            "MSG"
                if self.firmware == Firmware::Grbl
                    && val.to_ascii_lowercase().contains("grbl_esp32") =>
            {
                self.set_esp32()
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
                self.set_hal(); // only grblHAL sends NEWOPT
                for o in val.split(',').map(str::trim) {
                    match o {
                        "TC" | "ATC" => self.native_m6 = true,
                        "SS" => self.spindle_sync = true,
                        "LATHE" => self.lathe = true,
                        "SD" => self.sd_card = true,
                        "WIFI" => self.wifi = true,
                        "ETH" => self.ethernet = true,
                        "CCMP" => self.cutter_comp = true,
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
                if let Some(l) = it
                    .next()
                    .filter(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphabetic()))
                {
                    self.axis_letters = l.to_ascii_uppercase();
                }
            }
            _ => {}
        }
    }

    /// grblHAL always runs drilling cycles, M1 and single block.
    fn set_hal(&mut self) {
        if self.firmware == Firmware::GrblHal {
            return;
        }
        self.firmware = Firmware::GrblHal;
        self.variant = "grblHAL".into();
        self.setting_descriptions = true;
        self.line_max = None;
        self.splines_scaling = true;
        self.drill_cycles = true;
        self.single_block = true;
        self.optional_stop = true;
        self.extra_wcs = true;
    }

    /// Grbl_ESP32: GRBL 1.1 protocol, numbered settings, WiFi and SD card.
    fn set_esp32(&mut self) {
        self.firmware = Firmware::GrblEsp32;
        self.variant = "Grbl_ESP32".into();
        self.wifi = true;
        self.sd_card = true;
        self.line_max = Some(255);
    }

    /// FluidNC: GRBL protocol ($J=, realtime overrides, $#, $G), settings in YAML.
    /// No RX size in [OPT]: the safe 128 bytes stay. M6 and drilling cycles are
    /// left to VANADIUM (they depend on the YAML config, not on $I).
    fn set_fluidnc(&mut self, ver: String, wifi: bool) {
        self.firmware = Firmware::FluidNc;
        self.variant = if ver.is_empty() {
            "FluidNC".into()
        } else {
            format!("FluidNC {ver}")
        };
        self.settings = SettingsStyle::Yaml;
        self.dollar_settings = false;
        self.wifi = wifi;
        self.sd_card = true;
        self.line_max = Some(255);
    }

    /// End of the reply: a GRBL-like board that was not recognized gets a warning.
    pub fn finish(&mut self) {
        // axes announced without their letters ([OPT:...,4,...]): X Y Z then A B C
        if (4..=6).contains(&self.axes) && self.axis_letters.len() < self.axes as usize {
            self.axis_letters = "XYZABC"[..self.axes as usize].to_string();
        }
        if self.firmware == Firmware::Grbl {
            if self.axis_letters.len() >= 5 || self.rx_buffer >= 255 {
                self.variant = if self.axis_letters.len() >= 5 {
                    "grbl-Mega-5X".into()
                } else {
                    "grbl-Mega".into()
                };
            }
            // answered by VANADIUM itself (see `mach3`)
            if self.version.ends_with("MACH3") {
                self.variant = "Mach3 USB (RNR)".into();
                self.line_max = None;
            }
            let known = self.version.is_empty()
                || self.version.starts_with("1.1")
                || self.version.starts_with("0.9");
            if !known {
                self.warning = Some(crate::t!(
                    "Variante GRBL inconnue ({}) : valeurs prudentes de GRBL 1.1",
                    "Unknown GRBL variant ({}): safe GRBL 1.1 values",
                    self.version
                ));
            }
        }
    }

    #[cfg(test)]
    pub fn from_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut c = Self::default();
        for l in lines {
            c.feed(l);
        }
        c.finish();
        c
    }

    /// One-line summary for the console.
    pub fn summary(&self) -> String {
        let mut s = format!(
            "{} {} · {} axes · RX {}",
            self.variant, self.version, self.axes, self.rx_buffer
        );
        for (on, name) in [
            (self.native_m6, "M6"),
            (self.tool_table, "TOOLS"),
            (self.drill_cycles, "G81-89"),
            (self.spindle_sync, "SPINDLE SYNC"),
            (self.extra_wcs, "G59.1-G59.3"),
            (self.sd_card, "SD"),
            (self.wifi, "WIFI"),
            (self.settings == SettingsStyle::Yaml, "YAML"),
        ] {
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

    /// Text of the owner (#40): apart from the version, whatever the firmware.
    #[test]
    fn texte_du_proprietaire() {
        for (l, version, build) in [
            ("[VER:1.1h.20190825:]", "1.1h.20190825", ""),
            (
                "[VER:1.1h.20190825:VANADIUM:PLASMA]",
                "1.1h.20190825",
                "VANADIUM:PLASMA",
            ),
            (
                "[VER:1.1f.20240101:MA MACHINE]",
                "1.1f.20240101",
                "MA MACHINE",
            ),
        ] {
            let c = Capabilities::from_lines([l]);
            assert_eq!((c.version.as_str(), c.build.as_str()), (version, build));
        }
        let c = Capabilities::from_lines(["[VER:3.7 FluidNC v3.7.8 (esp32-wifi) :VANADIUM:MILL]"]);
        assert_eq!(
            (c.firmware, c.build.as_str()),
            (Firmware::FluidNc, "VANADIUM:MILL")
        );
        assert_eq!(c.variant, "FluidNC v3.7.8");
        assert!(Capabilities::from_lines(["[NEWOPT:ENUMS,LATHE,SS]"]).lathe);
    }

    #[test]
    fn detection_grbl_11() {
        let c = Capabilities::from_lines(["[VER:1.1h.20190825:]", "[OPT:V,15,128]", "ok"]);
        assert_eq!(c.firmware, Firmware::Grbl);
        assert_eq!(c.rx_buffer, 128);
        assert_eq!(c.axes, 3);
        assert!(!c.native_m6 && !c.drill_cycles && !c.tool_table && !c.spindle_sync);
        assert_eq!(c.version, "1.1h.20190825");
        // silent board: safe defaults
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
        // GRBL Mega 5X of an MPCNC: X and Y doubled
        let m = Capabilities::from_lines([
            "[VER:1.1l.20190605:]",
            "[AXS:5:XYZXY]",
            "[OPT:VNM,35,255,48]",
        ]);
        assert_eq!(
            (m.firmware, m.axes, m.axis_letters.as_str(), m.rx_buffer),
            (Firmware::Grbl, 5, "XYZXY", 255)
        );
        assert!(c.native_m6 && c.drill_cycles && c.single_block && c.optional_stop);
        assert!(
            !c.tool_table && !c.spindle_sync,
            "décidé sur NEWOPT / OPT, pas sur la version"
        );
        let ss = Capabilities::from_lines(["[OPT:VNMSL,35,1024,3,100]", "[NEWOPT:SS]"]);
        assert!(ss.spindle_sync && ss.tool_table && !ss.native_m6);
    }

    #[test]
    fn detection_smoothie() {
        let c = Capabilities::from_lines([
            "Build version: edge-3332442, Build date: Jan  1 2020 12:00:00, MCU: LPC1769, System Clock: 120MHz",
            "  CNC Build ",
            "  5 axis",
            "ok",
        ]);
        // recognized, to be refused (Smoothieware isn't supported)
        assert_eq!(c.firmware, Firmware::Smoothie);
        assert!(c.summary().starts_with("Smoothieware edge-3332442"));
    }

    #[test]
    fn detection_grbl_esp32() {
        let c = Capabilities::from_lines([
            "[VER:1.3a.20210424:]",
            "[OPT:VNMHSL,15,128,0]",
            "[MSG: Machine: Test Drive]",
            "ok",
        ]);
        assert_eq!(c.firmware, Firmware::GrblEsp32);
        assert_eq!((c.settings, c.rx_buffer), (SettingsStyle::Numbered, 128));
        assert!(c.wifi && c.sd_card && c.dollar_settings);
        assert!(c.warning.is_none());
        // identified by its message too
        let m = Capabilities::from_lines(["[VER:1.1f.20200101:]", "[MSG:Grbl_ESP32 Ver 1.1f]"]);
        assert_eq!(m.firmware, Firmware::GrblEsp32);
    }

    #[test]
    fn detection_fluidnc() {
        let c = Capabilities::from_lines([
            "[VER:3.7 FluidNC v3.7.8 (esp32-wifi) :]",
            "[OPT:PHS]",
            "[CLUSTER:16]",
            "[MSG:INFO: Machine: Sim]",
            "ok",
        ]);
        assert_eq!(c.firmware, Firmware::FluidNc);
        assert_eq!(c.version, "3.7");
        assert_eq!(c.variant, "FluidNC v3.7.8");
        assert_eq!(c.settings, SettingsStyle::Yaml);
        assert!(!c.dollar_settings && c.wifi && c.sd_card);
        assert_eq!(
            c.rx_buffer, 128,
            "no RX size in [OPT]: the safe value stays"
        );
        assert!(!c.native_m6 && !c.drill_cycles);
        // FluidNC over USB only (no wifi in the build)
        let u = Capabilities::from_lines(["[VER:3.9 FluidNC v3.9.1 (noradio) :]", "[OPT:PHS]"]);
        assert_eq!(u.firmware, Firmware::FluidNc);
        assert!(!u.wifi);
    }

    #[test]
    fn detection_mega_et_inconnue() {
        let m = Capabilities::from_lines([
            "[VER:1.1l.20190605:]",
            "[AXS:5:XYZXY]",
            "[OPT:VNM,35,255,48]",
        ]);
        assert_eq!(m.variant, "grbl-Mega-5X");
        assert_eq!(m.settings, SettingsStyle::Numbered);
        assert_eq!(
            Capabilities::from_lines(["[VER:1.1h.20190825:]", "[OPT:V,15,255]"]).variant,
            "grbl-Mega"
        );
        // speaks GRBL but unknown version: GRBL 1.1 safe values, with a warning
        let u = Capabilities::from_lines([
            "[VER:4.2x.SOMETHING:]",
            "[OPT:V,15,128]",
            "[WEIRD:1]",
            "[JSON:{\"a\":1}]",
        ]);
        assert_eq!(u.firmware, Firmware::Grbl);
        assert_eq!(u.rx_buffer, 128);
        assert!(
            u.warning.as_deref().is_some_and(|w| w.contains("4.2x")),
            "{:?}",
            u.warning
        );
        // grblHAL: options from NEWOPT, not from the name
        let h = Capabilities::from_lines([
            "[VER:1.1f.20240101:]",
            "[OPT:VNMSL,35,1024,3,0]",
            "[NEWOPT:ENUMS,SD,WIFI]",
            "[FIRMWARE:grblHAL]",
        ]);
        assert!(
            h.sd_card
                && h.wifi
                && h.setting_descriptions
                && h.splines_scaling
                && h.line_max.is_none()
        );
        let e = Capabilities::from_lines([
            "[VER:1.1f.20240101:]",
            "[NEWOPT:ENUMS,ETH]",
            "[FIRMWARE:grblHAL]",
        ]);
        assert!(!e.wifi, "Ethernet is not WiFi");
    }
}
