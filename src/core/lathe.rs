//! Lathe (#16): the board always works in radius (G8). A lathe program gives X in
//! diameter, `to_radius` converts it once, when it is read: everything after (check,
//! preview, positions, limits, sending) is in radius, and GRBL 1.1 (no G7) works too.
//!
//! Threading: Haas G32 and G76 become G33 passes, synchronized by the board. Meaning of
//! the letters checked in two Haas lathe manuals (96-8700 rev L, pages 128 and 148 to
//! 150; "Haas Lathe Programming", 8-2022, pages 113 to 116):
//! - X root diameter and Z at the end of the thread; the start is the position before;
//! - K thread height and I taper, radius values. I goes from the end of the thread to its
//!   start: negative on a conventional external taper;
//! - D depth of the first pass, F lead (tapered: the larger of the two leads);
//! - A included tool angle, infeed at A / 2 (A58 = 29°), 0 = radial;
//! - P1 (default) constant load, depth D × √n; P3 constant depth D × n; P2, P4 two edges.

use super::cycles::{num, Modal};
use crate::gcode;

fn code10(v: f64) -> i32 {
    (v * 10.0).round() as i32
}

fn get(w: &[(char, f64)], c: char) -> Option<f64> {
    w.iter().find(|(l, _)| *l == c).map(|(_, v)| *v)
}

/// A lathe program (cleaned lines) as the board gets it, line for line:
/// - X in radius: programs are in diameter until a G8 (G7 comes back to it);
/// - G98 / G99 (Haas: feed per minute / per turn) as G94 / G95;
/// - G18 when the program gives no plane;
/// - tool words removed: one tool per program (`tools`), zeroed by the operator.
pub fn to_radius<S: AsRef<str>>(lines: &[S]) -> Vec<String> {
    let mut dia = true;
    let mut plane = lines.iter().any(|l| {
        gcode::words(l.as_ref())
            .iter()
            .any(|(c, v)| *c == 'G' && matches!(code10(*v), 170 | 180 | 190))
    });
    lines
        .iter()
        .map(|l| {
            let l = l.as_ref();
            if l.trim().is_empty() || l.starts_with('$') {
                return l.to_string();
            }
            let t = gcode::tokens(l);
            for (c, v, _, _) in &t {
                match (c, code10(*v)) {
                    ('G', 70) => dia = true,
                    ('G', 80) => dia = false,
                    _ => {}
                }
            }
            let (mut out, mut last) = (String::new(), 0);
            for (c, v, s, e) in t {
                let new = match (c, code10(v)) {
                    ('X', _) if dia => format!("X{}", num(v / 2.0, 6)),
                    ('G', 70 | 80) | ('T', _) | ('M', 60) => String::new(),
                    ('G', 980) => "G94".into(),
                    ('G', 990) => "G95".into(),
                    _ => continue,
                };
                out += &l[last..s];
                out += &new;
                last = e;
            }
            out += &l[last..];
            if !plane && !out.is_empty() {
                plane = true;
                let at = usize::from(out.starts_with('/'));
                out.insert_str(at, "G18");
            }
            out
        })
        .collect()
}

/// Different tools of a program, Haas way: T0101, T101 (tool and offset) or T1.
pub fn tools<S: AsRef<str>>(lines: &[S]) -> Vec<u32> {
    let mut v: Vec<u32> = vec![];
    for l in lines {
        for (c, n) in gcode::words(l.as_ref()) {
            let n = n as u32;
            let n = if n >= 100 { n / 100 } else { n };
            if c == 'T' && n > 0 && !v.contains(&n) {
                v.push(n);
            }
        }
    }
    v
}

/// The line is a Haas threading (G32, or G76 with D or F: the G76 of grblHAL has neither).
pub fn threading(w: &[(char, f64)]) -> bool {
    w.iter().any(|(c, v)| {
        *c == 'G'
            && match code10(*v) {
                320 => true,
                760 => w.iter().any(|(c, _)| matches!(c, 'D' | 'F')),
                _ => false,
            }
    })
}

/// Lines of a threading: rapids and G33.
#[derive(Debug, PartialEq)]
pub struct Thread {
    pub lines: Vec<String>,
    /// 0 for a G32.
    pub passes: usize,
    /// Position after it (radius and Z, mm).
    pub end: [f64; 2],
}

/// Develops a Haas G32 / G76 (X already in radius) from the position before it.
pub fn develop(w: &[(char, f64)], m: &Modal) -> Result<Thread, String> {
    let g76 = w.iter().any(|(c, v)| *c == 'G' && code10(*v) == 760);
    let ok = |c: char| "NGXZF".contains(c) || (g76 && "KDAIP".contains(c));
    if let Some((c, v)) = w.iter().find(|(c, v)| {
        !ok(*c) || (*c == 'G' && !matches!(code10(*v), 320 | 760 | 900)) || !v.is_finite()
    }) {
        return Err(t!(
            "{c}{} pas accepté sur la ligne du filetage",
            "{c}{} not accepted on the threading line",
            num(*v, 4)
        ));
    }
    if !m.abs {
        return Err(t!("filetage en G90 seulement", "threading in G90 only"));
    }
    if m.spindle == 5 || m.s <= 0.0 {
        return Err(t!(
            "broche arrêtée : M3 ou M4 avec S avant le filetage",
            "spindle stopped: M3 or M4 with S before the threading"
        ));
    }
    let u = if m.inch { 25.4 } else { 1.0 };
    let pos = |c: char| get(w, c).filter(|v| *v > 0.0).map(|v| v * u);
    let need = |c: char| {
        pos(c).ok_or_else(|| {
            t!(
                "{c} manquant ou pas plus grand que 0",
                "{c} missing or not above 0"
            )
        })
    };
    let (Some(xs), Some(zs)) = (m.pos[0], m.pos[2]) else {
        return Err(t!(
            "point de départ inconnu : écrire un G0 X Z avant",
            "start point unknown: write a G0 X Z before"
        ));
    };
    let lead = need('F')?;
    let n = |mm: f64| num(mm / u, 5);
    // lead along the path (what the board follows) from the larger of the two leads
    let g33 = |a: [f64; 2], b: [f64; 2]| {
        let (dx, dz) = ((b[0] - a[0]).abs(), (b[1] - a[1]).abs());
        let k = lead * dx.hypot(dz) / dx.max(dz);
        format!("G33X{}Z{}K{}", n(b[0]), n(b[1]), num(k / u, 6))
    };
    if !g76 {
        let end = [
            get(w, 'X').map_or(xs, |v| v * u),
            get(w, 'Z').map_or(zs, |v| v * u),
        ];
        if (end[0] - xs).hypot(end[1] - zs) < 1e-6 {
            return Err(t!("G32 sans déplacement", "G32 without a move"));
        }
        return Ok(Thread {
            lines: vec![g33([xs, zs], end)],
            passes: 0,
            end,
        });
    }

    let (Some(x), Some(z)) = (get(w, 'X').map(|v| v * u), get(w, 'Z').map(|v| v * u)) else {
        return Err(t!("X et Z obligatoires", "X and Z are required"));
    };
    let (k, d) = (need('K')?, need('D')?);
    if d > k + 1e-9 {
        return Err(t!(
            "D ({}) plus grand que la hauteur K ({})",
            "D ({}) larger than the height K ({})",
            n(d),
            n(k)
        ));
    }
    let half = get(w, 'A').unwrap_or(0.0) / 2.0;
    if !(0.0..=60.0).contains(&half) {
        return Err(t!("A : de 0 à 120°", "A: 0 to 120°"));
    }
    let by_depth = match get(w, 'P').unwrap_or(1.0) {
        1.0 => false,
        3.0 => true,
        p => {
            return Err(t!(
                "P{p} pas encore fait : P1 ou P3 (une seule arête)",
                "P{p} not made yet: P1 or P3 (single edge)"
            ))
        }
    };
    let taper = get(w, 'I').unwrap_or(0.0) * u;
    if (zs - z).abs() < 1e-6 {
        return Err(t!(
            "le départ est déjà au Z de fin",
            "the start is already at the end Z"
        ));
    }
    // external: the tool starts outside of the thread and goes down towards the axis
    let out = if xs > x { 1.0 } else { -1.0 };
    let crest = |r: f64| r + out * k;
    let clear = |r: f64| (xs - crest(r)) * out >= -1e-9;
    if !clear(x) || !clear(x + taper) {
        return Err(t!(
            "départ X{} pas dégagé du filet (sommet X{}, au rayon)",
            "start X{} not clear of the thread (crest X{}, radius)",
            n(xs),
            n(crest(if clear(x) { x + taper } else { x }))
        ));
    }
    let count = if by_depth { k / d } else { (k / d) * (k / d) };
    let count = (count - 1e-6).ceil().max(1.0);
    if count > 200.0 {
        return Err(t!(
            "D trop petit : {count:.0} passes",
            "D too small: {count:.0} passes"
        ));
    }
    let passes = count as usize;
    let dir = (z - zs).signum();
    let mut lines = vec![];
    for i in 1..=passes {
        let deep = if i == passes {
            k
        } else if by_depth {
            d * i as f64
        } else {
            d * (i as f64).sqrt()
        };
        let left = k - deep;
        // along the trailing flank: the last pass starts at the programmed Z
        let z0 = zs - dir * left * half.to_radians().tan();
        let r = x + out * left;
        let a = [r + taper * (z0 - z) / (zs - z), z0];
        lines.push(format!("G0Z{}", n(z0)));
        lines.push(format!("G0X{}", n(a[0])));
        lines.push(format!("{}(PASSE {i}/{passes})", g33(a, [r, z])));
        lines.push(format!("G0X{}", n(xs)));
    }
    lines.push(format!("G0Z{}", n(zs)));
    Ok(Thread {
        lines,
        passes,
        end: [xs, zs],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::caps::Capabilities;
    use crate::core::translate::Translator;

    fn caps(sync: bool, turning: bool) -> Capabilities {
        let mut c = Capabilities::from_lines(["[NEWOPT:ENUMS,LATHE,SS]"]);
        c.spindle_sync = sync;
        c.turning = turning;
        c
    }

    const M12: &str = "G21 G18 G7\nM3 S400\nG0 X14 Z3\nG76 X9.85 Z-20 K1.07 D0.35 F1.75 A60 P1\nG0 X30 Z30\nM5\nM30";

    fn prog(t: &str) -> Vec<String> {
        to_radius(&t.lines().map(gcode::clean_line).collect::<Vec<_>>())
    }

    /// Lines sent for the G76 / G32 of the program.
    fn expand(t: &str) -> Vec<String> {
        let p = prog(t);
        let tr = Translator::new(caps(true, true));
        let bad = tr.check(&p);
        assert!(bad.is_empty(), "{bad:?}");
        let i = p.iter().position(|l| threading(&gcode::words(l))).unwrap();
        tr.expansion_at(&p, i).unwrap().unwrap().lines
    }

    fn cuts(l: &[String]) -> Vec<Vec<(char, f64)>> {
        let g33 = l.iter().filter(|x| x.starts_with("G33"));
        g33.map(|x| gcode::words(x)).collect()
    }

    fn why(t: &str, c: Capabilities) -> String {
        Translator::new(c)
            .check(&prog(t))
            .first()
            .map_or(String::new(), |p| p.reason.clone())
    }

    #[test]
    fn diametre_vers_rayon() {
        assert_eq!(
            prog("T101\nG0 X20 Z2\nG99 G1 X10.5 F0.2\nG8 G0 X5\nG7 X8\n/G0 X4\n$H\nG4 P1"),
            [
                "",
                "G18G0X10Z2",
                "G95G1X5.25F0.2",
                "G0X5",
                "X4",
                "/G0X2",
                "$H",
                "G4P1"
            ]
        );
        assert_eq!(prog("G17 G0 X2"), ["G17G0X1"]);
        assert_eq!(tools(&["T0101", "T101 M6", "T1", "T0100"]), [1]);
        assert_eq!(tools(&["T0101", "T202"]), [1, 2]);
    }

    /// M12 x 1.75 of #16, by hand: (1.07 / 0.35)² = 9.35, 10 passes at 0.35 × √n; radius
    /// of pass 1 = 4.925 + 1.07 - 0.35 = 5.645; Z shifted by 0.72 × tan 30° = 0.41569.
    #[test]
    fn g76_m12() {
        let l = expand(M12);
        assert_eq!(
            l[..4],
            [
                "G0Z3.41569",
                "G0X5.645",
                "G33X5.645Z-20K1.75(PASSE 1/10)",
                "G0X7"
            ]
        );
        let c = cuts(&l);
        assert_eq!(c.len(), 10);
        for (i, w) in c.iter().enumerate() {
            let deep = (0.35 * ((i + 1) as f64).sqrt()).min(1.07);
            assert!(
                (get(w, 'X').unwrap() - (5.995 - deep)).abs() < 1e-4,
                "{w:?}"
            );
        }
        assert_eq!(get(&c[9], 'X'), Some(4.925), "last pass exactly at K");
        assert_eq!(l[l.len() - 4..][..1], ["G0X4.925"]);
        assert_eq!(l.last().unwrap(), "G0Z3", "back to the start");
    }

    #[test]
    fn g76_constant_interieur_conique_pouces() {
        // P3, radial: 0.3 0.6 0.9 1.0
        let l = expand("M3 S400\nG0 X8 Z3\nG76 X12 Z-20 K1 D0.3 F1.5 P3");
        let x: Vec<f64> = cuts(&l).iter().map(|w| get(w, 'X').unwrap()).collect();
        assert_eq!(x, [5.3, 5.6, 5.9, 6.0], "internal: towards the outside");
        assert!(!l.iter().any(|x| x.starts_with("G0Z") && x != "G0Z3"));
        // external taper: I negative, smaller at the start; lead along the path
        let l = expand("M3 S400\nG0 X30 Z0\nG76 X20 Z-16 K1 D1 I-1 F2");
        assert_eq!(l[1], "G0X9");
        let w = &cuts(&l)[0];
        assert_eq!((get(w, 'X'), get(w, 'Z')), (Some(10.0), Some(-16.0)));
        let k = 2.0 * 257f64.sqrt() / 16.0;
        assert!((get(w, 'K').unwrap() - k).abs() < 1e-5);
        // inches: the values stay in inches
        let l = expand("G20\nM3 S400\nG0 X1.1 Z.3\nG76 X.913 Z-.85 K.042 D.0115 F.0714");
        assert_eq!(cuts(&l).len(), 14);
        assert!(l[2].starts_with("G33X0.487Z-0.85K0.0714"), "{l:?}");
    }

    #[test]
    fn g32_vers_g33() {
        let l = expand("G21\nM3 S400\nG0 X10 Z3\nG32 Z-20 F1.5\nG0 X14");
        assert_eq!(l, ["G33X5Z-20K1.5"]);
        let l = expand("G20\nM3 S400\nG0 X.5 Z.1\nG32 X.5 Z-1 F.05\nG0 X1");
        assert_eq!(l, ["G33X0.25Z-1K0.05"]);
    }

    #[test]
    fn filetages_refuses() {
        let ok = caps(true, true);
        assert_eq!(why(M12, ok.clone()), "");
        assert!(why(M12, Capabilities::default()).contains("TOUR"));
        assert!(why(M12, caps(true, false)).contains("TOUR"));
        assert!(why(M12, caps(false, true)).contains("synchro broche"));
        for (from, to, msg) in [
            ("M3 S400", "M5", "broche"),
            ("D0.35", "D1.2", "D (1.2)"),
            ("D0.35", "D0.01", "passes"),
            ("P1", "P2", "P2"),
            ("P1", "P4", "P4"),
            ("F1.75", "F0", "F "),
            ("K1.07", "", "K "),
            ("X14 Z3", "X11 Z3", "dégagé"),
            ("G0 X14 Z3", "G28", "départ"),
            ("P1\nG0 X30 Z30", "P1\nX30 Z30", "G0 ou G1"),
        ] {
            let w = why(&M12.replace(from, to), ok.clone());
            assert!(w.contains(msg), "{to}: {w}");
        }
        let two = "M3 S400\nG0 X10 Z3\nG32 Z-5 F1\nG32 X12 Z-6 F1";
        assert!(why(two, ok.clone()).contains("G0 ou G1"));
        assert!(why("G50 S2000", ok).contains("G50"));
    }

    /// Preview: the passes are drawn; the F of a thread is not a feed for the restart.
    #[test]
    fn apercu_et_reprise() {
        let p = prog(&M12.replace("M3 S400", "M3 S400 F200"));
        let an = gcode::analyze(&p, 1000.0);
        let deep = an.segs.iter().map(|s| s.b[0]).fold(f32::MAX, f32::min);
        assert!((deep - 4.925).abs() < 1e-4);
        let sc = gcode::scan_to(&p, 4);
        assert_eq!((sc.feed_raw, sc.pos_mm[0], sc.pos_mm[2]), (200.0, 7.0, 3.0));
        assert_eq!(sc.plane, 18);
    }
}
