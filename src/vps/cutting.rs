//! Starting speeds and feeds from the material and the tool of the TOOL table.
//!
//! shortcut: common starting values for a light machine, not a tool maker's data; read
//! them from a file when the operators want their own.

/// One material: cutting speed (m/min), feed per tooth and depth of a pass as a part of the
/// tool Ø.
pub struct Material {
    pub fr: &'static str,
    pub en: &'static str,
    pub hss: f64,
    pub carbide: f64,
    pub tooth: f64,
    pub pass: f64,
}

pub const MATERIALS: [Material; 8] = [
    m(
        "Bois tendre, MDF",
        "Softwood, MDF",
        [200.0, 450.0, 0.018, 0.75],
    ),
    m(
        "Bois dur, contreplaqué",
        "Hardwood, plywood",
        [150.0, 350.0, 0.014, 0.5],
    ),
    m("Plastique", "Plastic", [90.0, 200.0, 0.014, 0.5]),
    m("Aluminium", "Aluminum", [60.0, 180.0, 0.007, 0.25]),
    m("Laiton", "Brass", [45.0, 130.0, 0.007, 0.25]),
    m("Fonte", "Cast iron", [20.0, 80.0, 0.006, 0.2]),
    m("Acier doux", "Mild steel", [22.0, 80.0, 0.005, 0.15]),
    m("Inox", "Stainless steel", [12.0, 45.0, 0.004, 0.1]),
];

const fn m(fr: &'static str, en: &'static str, v: [f64; 4]) -> Material {
    Material {
        fr,
        en,
        hss: v[0],
        carbide: v[1],
        tooth: v[2],
        pass: v[3],
    }
}

/// Values for one tool, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub rpm: f64,
    pub feed: f64,
    pub plunge: f64,
    pub step_z: f64,
    /// The spindle cannot turn fast enough for the material.
    pub capped: bool,
}

/// Cutting data of a tool of Ø `dia` mm. `drill`: `plunge` is the drilling feed.
pub fn advise(
    mat: &Material,
    dia: f64,
    flutes: u32,
    carbide: bool,
    drill: bool,
    rpm_max: f64,
) -> Option<Cut> {
    if !(dia > 0.0 && rpm_max > 0.0) {
        return None;
    }
    let speed = if carbide { mat.carbide } else { mat.hss };
    // a drill turns slower: its chips stay in the hole
    let want = speed * if drill { 0.6 } else { 1.0 } * 1000.0 / (std::f64::consts::PI * dia);
    let rpm = want.min(rpm_max);
    let feed = rpm * mat.tooth * dia * flutes.max(1) as f64;
    Some(Cut {
        rpm: rpm.round(),
        feed: feed.round(),
        plunge: (feed * if drill { 0.7 } else { 0.3 }).round().max(1.0),
        step_z: (dia * if drill { 1.0 } else { mat.pass } * 100.0).round() / 100.0,
        capped: want > rpm_max * 1.05,
    })
}

/// (Cutting speed in m/min, feed per tooth in mm) of the present settings.
pub fn live(dia: f64, flutes: u32, rpm: f64, feed: f64) -> (f64, f64) {
    (
        std::f64::consts::PI * dia * rpm / 1000.0,
        feed / (rpm * flutes.max(1) as f64).max(1e-9),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_de_coupe() {
        let alu = MATERIALS.iter().find(|m| m.fr == "Aluminium").unwrap();
        let c = advise(alu, 6.0, 2, true, false, 24000.0).unwrap();
        // 180 m/min on Ø 6: 9549 rpm; 0.042 mm per tooth
        assert_eq!((c.rpm, c.capped), (9549.0, false));
        let (vc, fz) = live(6.0, 2, c.rpm, c.feed);
        assert!((vc - 180.0).abs() < 0.1 && (fz - 0.042).abs() < 1e-3);
        // slow spindle: the feed follows, the tooth keeps its chip
        let s = advise(alu, 6.0, 2, true, false, 5000.0).unwrap();
        assert!(s.capped && s.rpm == 5000.0);
        assert!((live(6.0, 2, s.rpm, s.feed).1 - fz).abs() < 1e-3);
        assert!(advise(alu, 0.0, 2, true, false, 5000.0).is_none());
        for m in &MATERIALS {
            assert!(m.hss < m.carbide, "{}", m.en);
        }
    }
}
