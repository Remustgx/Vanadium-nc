//! Controller capabilities, read from the reply to `$I` on connection.
//! All decisions (buffer size, M6, cycles...) are made on these
//! capabilities, never on the version number.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Firmware {
    /// GRBL 1.1 (or a board that doesn't identify itself): safe defaults.
    Grbl,
    GrblHal,
    /// Smoothieware (CNC build, `grbl_mode`): GRBL-like, settings in config.txt.
    Smoothie,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Capabilities {
    pub firmware: Firmware,
    /// Text of `[VER:...]`.
    pub version: String,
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
    /// One line at a time ("ok" before the next one) instead of character counting.
    pub ping_pong: bool,
    /// Realtime override bytes (0x90 and up) and jog cancel (0x85).
    pub realtime_ov: bool,
    /// `$$` / `$n=` settings.
    pub dollar_settings: bool,
    /// `$J=` jogging.
    pub dollar_jog: bool,
}

impl Default for Capabilities {
    /// GRBL 1.1: nothing beyond the minimum, 128-byte buffer.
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
            ping_pong: false,
            realtime_ov: true,
            dollar_settings: true,
            dollar_jog: true,
        }
    }
}

impl Capabilities {
    /// Reads one line of the reply to `$I` (other lines are ignored).
    /// GRBL 1.1: `[VER:1.1h.20190825:]`, `[OPT:V,15,128]`.
    /// grblHAL: additionally `[OPT:VNMSL,35,1024,3,0]` (axes, tool table size),
    /// `[NEWOPT:ENUMS,RT+,TC,SS,...]`, `[FIRMWARE:grblHAL]`, `[AXS:3:XYZ]`.
    pub fn feed(&mut self, line: &str) {
        // Smoothieware reply to `version`:
        // "Build version: edge-3332442, Build date: Jan 1 2020, MCU: LPC1769, System Clock: 120MHz"
        // then "  CNC Build " and "  5 axis".
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("Build version:") {
            let v = rest.split(',').next().unwrap_or("").trim();
            self.set_smoothie();
            self.version = v.to_string();
            return;
        }
        if self.firmware == Firmware::Smoothie {
            if let Some(n) = t.strip_suffix("axis").map(str::trim).and_then(|n| n.parse::<u8>().ok()) {
                if (3..=6).contains(&n) {
                    self.axes = n;
                    self.axis_letters = "XYZABC"[..n as usize].to_string();
                }
            }
            return;
        }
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
                self.set_hal(); // only grblHAL sends NEWOPT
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

    /// grblHAL always runs drilling cycles, M1 and single block.
    fn set_hal(&mut self) {
        self.firmware = Firmware::GrblHal;
        self.drill_cycles = true;
        self.single_block = true;
        self.optional_stop = true;
        self.extra_wcs = true;
    }

    /// Smoothieware: one line at a time, no realtime overrides, no `$$`, no `$J=`.
    /// Drilling cycles stay emulated (its drillingcycles module is optional).
    fn set_smoothie(&mut self) {
        *self = Self {
            firmware: Firmware::Smoothie,
            ping_pong: true,
            realtime_ov: false,
            dollar_settings: false,
            dollar_jog: false,
            ..Self::default()
        };
    }

    #[cfg(test)]
    pub fn from_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut c = Self::default();
        for l in lines {
            c.feed(l);
        }
        c
    }

    /// One-line summary for the console.
    pub fn summary(&self) -> String {
        let fw = match self.firmware {
            Firmware::Grbl => "GRBL",
            Firmware::GrblHal => "grblHAL",
            Firmware::Smoothie => "Smoothieware",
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
        let m = Capabilities::from_lines(["[VER:1.1l.20190605:]", "[AXS:5:XYZXY]", "[OPT:VNM,35,255,48]"]);
        assert_eq!((m.firmware, m.axes, m.axis_letters.as_str(), m.rx_buffer), (Firmware::Grbl, 5, "XYZXY", 255));
        assert!(c.native_m6 && c.drill_cycles && c.single_block && c.optional_stop);
        assert!(!c.tool_table && !c.spindle_sync, "décidé sur NEWOPT / OPT, pas sur la version");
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
        assert_eq!(c.firmware, Firmware::Smoothie);
        assert_eq!(c.version, "edge-3332442");
        assert_eq!((c.axes, c.axis_letters.as_str()), (5, "XYZAB"));
        assert!(c.ping_pong && !c.realtime_ov && !c.dollar_settings && !c.dollar_jog && !c.drill_cycles);
        assert!(c.summary().starts_with("Smoothieware edge-3332442"));
        assert!(Capabilities::default().realtime_ov && !Capabilities::default().ping_pong);
    }
}
