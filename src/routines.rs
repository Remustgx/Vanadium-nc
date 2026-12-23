//! Multi-step routines: tool change (M6) and 2-pass probing
//! cycles (fast then slow). All values are in mm and the
//! routine forces G21 (then restores G20 if the program is in inches).

use crate::config::ProbeParams;
use crate::i18n::tr;
use std::collections::{HashMap, VecDeque};

pub type Vals = HashMap<String, [f64; 3]>;
pub type ComputeFn = Box<dyn FnOnce(&Vals) -> Result<Vec<Step>, String>>;

pub enum Step {
    /// G-code line.
    G(String),
    /// Probing: the [PRB] position is kept under `key`.
    Probe {
        gcode: String,
        key: String,
    },
    /// Wait for the end of the moves.
    Sync,
    /// Wait for CYCLE START from the operator.
    Prompt(String),
    /// Computation from the measurements; adds new steps.
    Compute(ComputeFn),
    SetTool(u32),
    /// M6 run by the board (automatic changer, #15).
    Atc(u32),
    ResumeFile,
    Msg(String),
}

pub enum Wait {
    None,
    Sync(u64),
    Probe(u64, String),
    Prompt(String),
}

pub struct Routine {
    pub name: String,
    pub steps: VecDeque<Step>,
    pub vals: Vals,
    pub wait: Wait,
}

impl Routine {
    pub fn new(name: String, steps: Vec<Step>, inch_modal: bool) -> Self {
        let mut v: VecDeque<Step> = VecDeque::new();
        v.push_back(Step::G("G21".into()));
        let mut restored = false;
        for s in steps {
            if inch_modal && matches!(s, Step::ResumeFile) {
                v.push_back(Step::G("G20".into()));
                restored = true;
            }
            v.push_back(s);
        }
        if inch_modal && !restored {
            v.push_back(Step::G("G20".into()));
        }
        Self {
            name,
            steps: v,
            vals: HashMap::new(),
            wait: Wait::None,
        }
    }
}

/// Context of a probing cycle.
pub struct PCtx {
    pub p: ProbeParams,
    pub wcs: usize,      // 1 = G54 ... 6 = G59
    pub g92: [f64; 3],   // active G92 offset
    pub tlo: f64,        // active tool length offset (probe)
    pub start: [f64; 3], // machine position at the start
}

const AX: [char; 3] = ['X', 'Y', 'Z'];

fn g(s: impl Into<String>) -> Step {
    Step::G(s.into())
}

fn f4(v: f64) -> String {
    format!("{v:.4}")
}

fn wcs_line(wcs: usize, parts: &[(char, f64)]) -> String {
    let mut s = format!("G10L2P{wcs}");
    for (a, v) in parts {
        s += &format!("{a}{}", f4(*v));
    }
    s
}

/// Probing parameters that would drive the probe the wrong way (a back-off or a clearance
/// below 0 sends a rapid INTO the part after the touch): the first one, named, or None.
/// `sides`: corner / boss (they go around the part); `dia`: bore / boss.
pub fn probe_problem(p: &ProbeParams, sides: bool, dia: bool) -> Option<String> {
    let mut must: Vec<(f64, &str, &str)> = vec![
        (p.dist, "Distance max de palpage", "Max probing distance"),
        (p.fast, "Avance de palpage rapide", "Fast probing feed"),
        (p.slow, "Avance de palpage lente", "Slow probing feed"),
        (
            p.backoff,
            "Recul entre 2 touches",
            "Back-off between 2 touches",
        ),
        (p.clear, "Dégagement Z", "Z clearance"),
    ];
    if sides {
        must.push((p.depth, "Profondeur des côtés", "Side depth"));
        must.push((p.out, "Dégagement XY", "XY clearance"));
    }
    if dia {
        must.push((p.dia_est, "Diamètre approximatif", "Approximate diameter"));
    }
    let zero_ok = [
        (p.tip_d, "Diamètre de bille", "Tip diameter"),
        (p.plate, "Épaisseur de plaque", "Plate thickness"),
    ];
    let bad = must
        .iter()
        .find(|(v, ..)| !(v.is_finite() && *v > 0.0))
        .or_else(|| zero_ok.iter().find(|(v, ..)| !(v.is_finite() && *v >= 0.0)))?;
    let (v, fr, en) = *bad;
    let need = if must.iter().any(|m| m.1 == fr) {
        "> 0"
    } else {
        "≥ 0"
    };
    Some(t!(
        "{fr} = {v} : doit être {need} (PROBE, réglages)",
        "{en} = {v}: must be {need} (PROBE, settings)"
    ))
}

/// 2-pass probing (fast then slow) on one axis.
pub fn probe_axis(axis: usize, dir: f64, dist: f64, p: &ProbeParams, key: &str) -> Vec<Step> {
    let a = AX[axis];
    vec![
        g("G91"),
        Step::Probe {
            gcode: format!("G38.2{a}{}F{:.0}", f4(dir * dist), p.fast),
            key: format!("{key}_rapide"),
        },
        g(format!("G0{a}{}", f4(-dir * p.backoff))),
        Step::Probe {
            gcode: format!("G38.2{a}{}F{:.0}", f4(dir * p.backoff * 2.0), p.slow),
            key: key.to_string(),
        },
        g(format!("G0{a}{}", f4(-dir * p.backoff))),
        g("G90"),
    ]
}

/// Z surface: Z0 = top of the part (minus the plate thickness).
pub fn surface_z(c: &PCtx) -> Vec<Step> {
    let mut v = probe_axis(2, -1.0, c.p.dist, &c.p, "z");
    v.push(g("G91"));
    v.push(g(format!("G0Z{}", f4(c.p.clear))));
    v.push(g("G90"));
    let (wcs, g92, tlo, plate) = (c.wcs, c.g92, c.tlo, c.p.plate);
    v.push(Step::Compute(Box::new(move |vals| {
        let z = vals.get("z").ok_or(tr("mesure Z manquante"))?[2] - plate;
        Ok(vec![
            g(wcs_line(wcs, &[('Z', z - g92[2] - tlo)])),
            Step::Msg(t!(
                "Z0 du G{} = surface (Z machine {:.3})",
                "Z0 of G{} = surface (machine Z {:.3})",
                53 + wcs,
                z
            )),
        ])
    })));
    v
}

/// Single edge in X or Y, in direction `dir` (+1 / -1).
pub fn edge(c: &PCtx, axis: usize, dir: f64) -> Vec<Step> {
    let mut v = probe_axis(axis, dir, c.p.dist, &c.p, "e");
    let (r, wcs, g92) = (c.p.tip_d / 2.0, c.wcs, c.g92);
    v.push(Step::Compute(Box::new(move |vals| {
        let e = vals.get("e").ok_or(tr("aucune mesure"))?[axis] + dir * r;
        Ok(vec![
            g(wcs_line(wcs, &[(AX[axis], e - g92[axis])])),
            Step::Msg(t!(
                "Arête {} à {:.3} (machine) : {}0 du G{}",
                "Edge {} at {:.3} (machine): {}0 of G{}",
                AX[axis],
                e,
                AX[axis],
                53 + wcs
            )),
        ])
    })));
    v
}

/// Outside corner. `dx`, `dy` = direction towards the part (+1: the part is on the + side).
/// Start: above the part, near the corner.
pub fn corner(c: &PCtx, dx: f64, dy: f64) -> Vec<Step> {
    let p = c.p.clone();
    let s = c.start;
    let r = p.tip_d / 2.0;
    let down = p.clear + p.backoff + p.depth;
    let mut v = probe_axis(2, -1.0, p.dist, &p, "z");
    v.push(g("G91"));
    v.push(g(format!("G0Z{}", f4(p.clear))));
    v.push(g("G90"));
    for (axis, d, key) in [(0usize, dx, "x"), (1usize, dy, "y")] {
        let a = AX[axis];
        v.push(g("G91"));
        v.push(g(format!("G0{a}{}", f4(-d * p.out))));
        v.push(g(format!("G0Z{}", f4(-down))));
        v.push(g("G90"));
        v.extend(probe_axis(axis, d, p.out + 5.0, &p, key));
        v.push(g("G91"));
        v.push(g(format!("G0Z{}", f4(down))));
        v.push(g("G90"));
        v.push(g(format!("G53G0X{}Y{}", f4(s[0]), f4(s[1]))));
    }
    let (wcs, g92, tlo, plate) = (c.wcs, c.g92, c.tlo, p.plate);
    v.push(Step::Compute(Box::new(move |vals| {
        let z = vals.get("z").ok_or(tr("mesure Z manquante"))?[2] - plate;
        let x = vals.get("x").ok_or(tr("mesure X manquante"))?[0] + dx * r;
        let y = vals.get("y").ok_or(tr("mesure Y manquante"))?[1] + dy * r;
        Ok(vec![
            g(wcs_line(
                wcs,
                &[
                    ('X', x - g92[0]),
                    ('Y', y - g92[1]),
                    ('Z', z - g92[2] - tlo),
                ],
            )),
            Step::Msg(t!(
                "Coin X{:.3} Y{:.3} Z{:.3} (machine) : XYZ0 du G{}",
                "Corner X{:.3} Y{:.3} Z{:.3} (machine): XYZ0 of G{}",
                x,
                y,
                z,
                53 + wcs
            )),
        ])
    })));
    v
}

/// Bore center. Start: roughly at the center, below the top.
pub fn bore(c: &PCtx) -> Vec<Step> {
    let p = c.p.clone();
    let s = c.start;
    let half = p.dia_est / 2.0 + 5.0;
    let r = p.tip_d / 2.0;
    let (wcs, g92) = (c.wcs, c.g92);
    let mut v = probe_axis(0, 1.0, half, &p, "x1");
    v.push(g(format!("G53G0X{}", f4(s[0]))));
    v.extend(probe_axis(0, -1.0, half, &p, "x2"));
    v.push(Step::Compute(Box::new(move |vals| {
        let x1 = vals.get("x1").ok_or(tr("mesure X+ manquante"))?[0];
        let x2 = vals.get("x2").ok_or(tr("mesure X- manquante"))?[0];
        let cx = (x1 + x2) / 2.0;
        let dia_x = x1 - x2 + 2.0 * r;
        let mut st = vec![g(format!("G53G0X{}", f4(cx)))];
        st.extend(probe_axis(1, 1.0, half, &p, "y1"));
        st.push(g(format!("G53G0Y{}", f4(s[1]))));
        st.extend(probe_axis(1, -1.0, half, &p, "y2"));
        st.push(Step::Compute(Box::new(move |vals| {
            let y1 = vals.get("y1").ok_or(tr("mesure Y+ manquante"))?[1];
            let y2 = vals.get("y2").ok_or(tr("mesure Y- manquante"))?[1];
            let cy = (y1 + y2) / 2.0;
            let dia_y = y1 - y2 + 2.0 * r;
            Ok(vec![
                g(format!("G53G0Y{}", f4(cy))),
                g(wcs_line(wcs, &[('X', cx - g92[0]), ('Y', cy - g92[1])])),
                Step::Msg(t!(
                    "Centre d'alésage X{:.3} Y{:.3} (machine), Ø X {:.3} / Ø Y {:.3} mm : XY0 du G{}", "Bore center X{:.3} Y{:.3} (machine), Ø X {:.3} / Ø Y {:.3} mm: XY0 of G{}",
                    cx, cy, dia_x, dia_y, 53 + wcs
                )),
            ])
        })));
        Ok(st)
    })));
    v
}

/// Boss center. Start: above the center, `clear` above the top.
pub fn boss(c: &PCtx) -> Vec<Step> {
    let p = c.p.clone();
    let s = c.start;
    let r = p.tip_d / 2.0;
    let reach = p.dia_est / 2.0 + p.out;
    let down = p.clear + p.depth;
    let mut v = Vec::new();
    for (axis, side, key) in [
        (0usize, 1.0f64, "xp"),
        (0, -1.0, "xm"),
        (1, 1.0, "yp"),
        (1, -1.0, "ym"),
    ] {
        let a = AX[axis];
        v.push(g("G91"));
        v.push(g(format!("G0{a}{}", f4(side * reach))));
        v.push(g(format!("G0Z{}", f4(-down))));
        v.push(g("G90"));
        v.extend(probe_axis(axis, -side, p.out + 5.0, &p, key));
        v.push(g(format!("G53G0Z{}", f4(s[2]))));
        v.push(g(format!("G53G0X{}Y{}", f4(s[0]), f4(s[1]))));
    }
    let (wcs, g92) = (c.wcs, c.g92);
    v.push(Step::Compute(Box::new(move |vals| {
        let get = |k: &str, i: usize| {
            vals.get(k)
                .map(|v| v[i])
                .ok_or(t!("mesure {k} manquante", "{k} measurement missing"))
        };
        let (xp, xm, yp, ym) = (get("xp", 0)?, get("xm", 0)?, get("yp", 1)?, get("ym", 1)?);
        let (cx, cy) = ((xp + xm) / 2.0, (yp + ym) / 2.0);
        Ok(vec![
            g(wcs_line(wcs, &[('X', cx - g92[0]), ('Y', cy - g92[1])])),
            Step::Msg(t!(
                "Centre de bossage X{:.3} Y{:.3} (machine), Ø X {:.3} / Ø Y {:.3} mm : XY0 du G{}",
                "Boss center X{:.3} Y{:.3} (machine), Ø X {:.3} / Ø Y {:.3} mm: XY0 of G{}",
                cx,
                cy,
                xp - xm - 2.0 * r,
                yp - ym - 2.0 * r,
                53 + wcs
            )),
        ])
    })));
    v
}

/// Default M6 macro (editable in MACHINE > MACROS, saved in macros/m6.nc).
/// Lines: G-code with variables {T} {H} {DESC} {TC_X} {TC_Y} {TC_Z} {SAFE_Z} (mm, machine),
/// `SYNC` = wait for the end of the moves, `PROMPT text` = wait for CYCLE START,
/// `MSG text` = message in the console. After the macro, the software applies
/// the H length (G43.1), records the tool and resumes the program.
pub fn m6_default() -> String {
    t!(
        "(M6 : changement d'outil manuel)\nM5\nM9\nG53 G0 Z{{TC_Z}}\nG53 G0 X{{TC_X}} Y{{TC_Y}}\nSYNC\nPROMPT CHANGEMENT D'OUTIL : installez T{{T}} {{DESC}}, puis CYCLE START\n",
        "(M6: manual tool change)\nM5\nM9\nG53 G0 Z{{TC_Z}}\nG53 G0 X{{TC_X}} Y{{TC_Y}}\nSYNC\nPROMPT TOOL CHANGE: install T{{T}} {{DESC}}, then CYCLE START\n"
    )
}

/// Variables of the M6 macro.
pub struct M6Vars<'a> {
    pub tool: u32,
    pub h: Option<f64>,
    pub desc: &'a str,
    pub tc: [f64; 3],
    pub safe_z: f64,
}

fn subst(l: &str, v: &M6Vars) -> String {
    l.replace("{T}", &v.tool.to_string())
        .replace("{H}", &v.h.map(f4).unwrap_or_default())
        .replace("{DESC}", v.desc)
        .replace("{TC_X}", &f4(v.tc[0]))
        .replace("{TC_Y}", &f4(v.tc[1]))
        .replace("{TC_Z}", &f4(v.tc[2]))
        .replace("{SAFE_Z}", &f4(v.safe_z))
}

/// Lines of a text macro: G-code, `SYNC`, `PROMPT text`, `MSG text`;
/// `sub` replaces the {…} variables. Empty lines and comment-only lines are ignored.
pub fn macro_steps(tpl: &str, sub: &dyn Fn(&str) -> String) -> Vec<Step> {
    let mut out = Vec::new();
    for raw in tpl.lines() {
        let l = raw.trim();
        let up = l.to_ascii_uppercase();
        if l.is_empty() || (l.starts_with('(') && l.ends_with(')')) || l.starts_with(';') {
            continue;
        }
        if up == "SYNC" {
            out.push(Step::Sync);
        } else if up.starts_with("PROMPT") {
            out.push(Step::Prompt(sub(l[6..].trim())));
        } else if up.starts_with("MSG") {
            out.push(Step::Msg(sub(l[3..].trim())));
        } else {
            out.push(g(sub(l).replace(' ', "")));
        }
    }
    out
}

/// Default PROBE START / PROBE END macros (empty: fill in as needed,
/// e.g. "PROMPT Plug in the probe, then CYCLE START").
pub fn probe_start_default() -> String {
    t!(
        "(PROBE START : avant chaque palpage)\n(exemple : PROMPT Branche le palpeur, puis CYCLE START)\n",
        "(PROBE START: before each probing cycle)\n(example: PROMPT Plug in the probe, then CYCLE START)\n"
    )
}

pub fn probe_end_default() -> String {
    t!("(PROBE END : après chaque palpage)\n(exemple : PROMPT Retire le palpeur, puis CYCLE START)\n", "(PROBE END: after each probing cycle)\n(example: PROMPT Remove the probe, then CYCLE START)\n")
}

/// Default WARM-UP macro (#51): the spindle at 25, 50, 75 and 100 % of the max speed,
/// {STEP_S} seconds each, then M5. No axis move: the operator may add some (ZERO RET needed).
pub fn warmup_default() -> String {
    t!(
        "(WARM-UP : réchauffement machine)\n(mouvements d'axes permis : ils exigent ZERO RET ($H) depuis la mise sous tension)\nS{{S25}} M3\nG4 P{{STEP_S}}\nS{{S50}} M3\nG4 P{{STEP_S}}\nS{{S75}} M3\nG4 P{{STEP_S}}\nS{{S100}} M3\nG4 P{{STEP_S}}\nM5\nSYNC\nMSG Réchauffement machine terminé\n",
        "(WARM-UP: machine warm-up)\n(axis moves allowed: they need ZERO RET ($H) since power-up)\nS{{S25}} M3\nG4 P{{STEP_S}}\nS{{S50}} M3\nG4 P{{STEP_S}}\nS{{S75}} M3\nG4 P{{STEP_S}}\nS{{S100}} M3\nG4 P{{STEP_S}}\nM5\nSYNC\nMSG Machine warm-up finished\n"
    )
}

/// Variables of the WARM-UP macro: max spindle speed, seconds per step, safe Z (machine mm).
pub struct WarmupVars {
    pub smax: f64,
    pub step_s: f64,
    pub safe_z: f64,
}

/// Steps of a WARM-UP macro: {S25} {S50} {S75} {S100} {SMAX} (rpm, rounded), {STEP_S}, {SAFE_Z}.
pub fn warmup_macro(tpl: &str, v: &WarmupVars) -> Vec<Step> {
    let s = |p: f64| format!("{:.0}", (v.smax * p).round());
    let sub = |l: &str| {
        l.replace("{S25}", &s(0.25))
            .replace("{S50}", &s(0.5))
            .replace("{S75}", &s(0.75))
            .replace("{S100}", &s(1.0))
            .replace("{SMAX}", &s(1.0))
            .replace("{STEP_S}", &format!("{:.1}", v.step_s))
            .replace("{SAFE_Z}", &f4(v.safe_z))
    };
    macro_steps(tpl, &sub)
}

/// True when a G-code step has an axis word (X Y Z A B C): the machine moves.
pub fn has_axis_move(steps: &[Step]) -> bool {
    steps.iter().any(|s| match s {
        Step::G(l) | Step::Probe { gcode: l, .. } => {
            !l.starts_with('$')
                && crate::gcode::words(&crate::gcode::clean_line(l))
                    .iter()
                    .any(|(c, _)| matches!(c, 'X' | 'Y' | 'Z' | 'A' | 'B' | 'C'))
        }
        _ => false,
    })
}

/// The macro text moves in machine coordinates (G53, G28, G30).
pub fn uses_machine_pos(tpl: &str) -> bool {
    macro_steps(tpl, &str::to_string).iter().any(|s| {
        matches!(s, Step::G(l) if crate::gcode::words(&crate::gcode::clean_line(l))
            .iter()
            .any(|(c, v)| *c == 'G' && matches!((v * 10.0).round() as i32, 530 | 280 | 300)))
    })
}

/// Axes X Y Z A B C moved by a macro text (the Z of G43.1 is a length, not a move).
pub fn axes_moved(tpl: &str) -> [bool; 6] {
    let mut out = [false; 6];
    for s in macro_steps(tpl, &str::to_string) {
        let (Step::G(l) | Step::Probe { gcode: l, .. }) = s else {
            continue;
        };
        let w = crate::gcode::words(&crate::gcode::clean_line(&l));
        if l.starts_with('$') || w.iter().any(|(c, v)| *c == 'G' && *v == 43.1) {
            continue;
        }
        for (c, _) in w {
            if let Some(k) = "XYZABC".find(c) {
                out[k] = true;
            }
        }
    }
    out
}

/// Sum of the G4 P dwells (s): the known part of the duration of a macro.
pub fn dwell_total(steps: &[Step]) -> f64 {
    steps
        .iter()
        .filter_map(|s| match s {
            Step::G(l) => {
                let w = crate::gcode::words(&crate::gcode::clean_line(l));
                w.iter()
                    .any(|(c, v)| *c == 'G' && (*v - 4.0).abs() < 1e-6)
                    .then(|| w.iter().find(|(c, _)| *c == 'P').map_or(0.0, |p| p.1))
            }
            _ => None,
        })
        .sum()
}

/// Probing wrapped in the PROBE START and PROBE END macros. Variables: {WCS} (1 = G54...),
/// {TIP_D} ball diameter, {CLEAR} Z clearance (mm).
pub fn probe_with_macros(start: &str, end: &str, steps: Vec<Step>, p: &ProbeParams) -> Vec<Step> {
    let sub = |l: &str| {
        l.replace("{WCS}", &p.wcs.to_string())
            .replace("{TIP_D}", &f4(p.tip_d))
            .replace("{CLEAR}", &f4(p.clear))
    };
    let mut v = macro_steps(start, &sub);
    v.extend(steps);
    v.extend(macro_steps(end, &sub));
    v
}

/// Steps of an M6 macro (text), then H length, tool, resume.
pub fn tool_change_macro(tpl: &str, v: &M6Vars, resume: bool) -> Vec<Step> {
    let mut out = macro_steps(tpl, &|l| subst(l, v));
    match v.h {
        Some(h) => out.push(g(format!("G43.1Z{}", f4(h)))),
        None => {
            let tool = v.tool;
            out.push(g("G49"));
            out.push(Step::Msg(t!(
                "T{tool} n'est pas dans la table : aucune correction de longueur (G49)",
                "T{tool} is not in the table: no length offset (G49)"
            )));
        }
    }
    out.push(Step::SetTool(v.tool));
    if resume {
        out.push(Step::ResumeFile);
    }
    out
}

/// Manual tool change (no magazine), default macro.
#[cfg(test)]
pub fn tool_change(tool: u32, h: Option<f64>, desc: &str, tc: [f64; 3], resume: bool) -> Vec<Step> {
    tool_change_macro(
        &m6_default(),
        &M6Vars {
            tool,
            h,
            desc,
            tc,
            safe_z: tc[2],
        },
        resume,
    )
}

/// Text of a step, for display (MACROS, SUB-PROGRAM).
pub fn step_text(s: &Step) -> String {
    match s {
        Step::G(g) => g.clone(),
        Step::Probe { gcode, key } => format!("{gcode}  (PROBE → {key})"),
        Step::Sync => "SYNC".into(),
        Step::Prompt(m) => format!("PROMPT {m}"),
        Step::Compute(_) => t!(
            "(calcul à partir des mesures)",
            "(compute from the measurements)"
        ),
        Step::SetTool(t) => t!("(outil actif : T{t})", "(active tool: T{t})"),
        Step::Atc(t) => format!("T{t}M6"),
        Step::ResumeFile => t!("(reprise du programme)", "(resume program)"),
        Step::Msg(m) => format!("MSG {m}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> PCtx {
        PCtx {
            p: ProbeParams::default(),
            wcs: 1,
            g92: [0.0; 3],
            tlo: 0.0,
            start: [-100.0, -100.0, -20.0],
        }
    }

    /// Runs the Compute steps with fake measurements and returns the G10 lines.
    fn resolve(mut steps: VecDeque<Step>, vals: &Vals) -> Vec<String> {
        let mut out = Vec::new();
        while let Some(s) = steps.pop_front() {
            match s {
                Step::G(l) if l.starts_with("G10") => out.push(l),
                Step::Compute(f) => {
                    for n in f(vals).unwrap().into_iter().rev() {
                        steps.push_front(n);
                    }
                }
                _ => {}
            }
        }
        out
    }

    #[test]
    fn coin_avant_gauche() {
        let c = ctx();
        let mut vals = Vals::new();
        vals.insert("z".into(), [0.0, 0.0, -30.0]);
        vals.insert("x".into(), [-111.0, 0.0, 0.0]);
        vals.insert("y".into(), [0.0, -121.0, 0.0]);
        let g10 = resolve(corner(&c, 1.0, 1.0).into(), &vals);
        assert_eq!(
            g10,
            vec!["G10L2P1X-110.0000Y-120.0000Z-30.0000".to_string()]
        );
    }

    #[test]
    fn alesage() {
        let c = ctx();
        let mut vals = Vals::new();
        vals.insert("x1".into(), [-90.0, 0.0, 0.0]);
        vals.insert("x2".into(), [-110.0, 0.0, 0.0]);
        vals.insert("y1".into(), [0.0, -95.0, 0.0]);
        vals.insert("y2".into(), [0.0, -105.0, 0.0]);
        let g10 = resolve(bore(&c).into(), &vals);
        assert_eq!(g10, vec!["G10L2P1X-100.0000Y-100.0000".to_string()]);
    }

    #[test]
    fn routine_pouces() {
        let r = Routine::new(
            "t".into(),
            tool_change(2, Some(1.0), "", [0.0; 3], true),
            true,
        );
        let names: Vec<String> = r
            .steps
            .iter()
            .map(|s| match s {
                Step::G(l) => l.clone(),
                Step::ResumeFile => "RESUME".into(),
                _ => "-".into(),
            })
            .collect();
        assert_eq!(names.first().unwrap(), "G21");
        let i = names.iter().position(|n| n == "RESUME").unwrap();
        assert_eq!(names[i - 1], "G20");
    }

    #[test]
    fn macro_m6_modifiee() {
        let tpl = "(ma macro)\nM5\nG53 G0 Z{TC_Z}\nSYNC\nPROMPT Mets T{T} ({DESC}) H={H}\nG4 P1\n";
        let v = M6Vars {
            tool: 3,
            h: Some(12.5),
            desc: "fraise 6",
            tc: [-10.0, -20.0, -2.0],
            safe_z: -2.0,
        };
        let s: Vec<String> = tool_change_macro(tpl, &v, true)
            .iter()
            .map(step_text)
            .collect();
        assert_eq!(s[0], "M5");
        assert_eq!(s[1], "G53G0Z-2.0000");
        assert_eq!(s[2], "SYNC");
        assert_eq!(s[3], "PROMPT Mets T3 (fraise 6) H=12.5000");
        assert_eq!(s[4], "G4P1");
        assert_eq!(s[5], "G43.1Z12.5000");
        assert!(s[7].contains("reprise"));
        // the default macro gives the same steps as before
        let d: Vec<String> = tool_change(2, None, "", [0.0; 3], false)
            .iter()
            .map(step_text)
            .collect();
        assert_eq!(
            &d[..4],
            &["M5", "M9", "G53G0Z0.0000", "G53G0X0.0000Y0.0000"]
        );
        assert!(d.contains(&"G49".to_string()));
    }

    /// Default WARM-UP macro: the same lines as the old fixed warm-up, spindle only.
    #[test]
    fn macro_rechauffement_defaut() {
        let v = WarmupVars {
            smax: 24000.0,
            step_s: 120.0,
            safe_z: -2.0,
        };
        let s: Vec<String> = warmup_macro(&warmup_default(), &v)
            .iter()
            .map(step_text)
            .collect();
        let g: Vec<&str> = s
            .iter()
            .map(|x| x.as_str())
            .filter(|x| !x.starts_with("MSG") && *x != "SYNC")
            .collect();
        assert_eq!(
            g,
            [
                "S6000M3", "G4P120.0", "S12000M3", "G4P120.0", "S18000M3", "G4P120.0", "S24000M3",
                "G4P120.0", "M5"
            ]
        );
        assert!(s.last().unwrap().starts_with("MSG"));
        assert!(
            !has_axis_move(&warmup_macro(&warmup_default(), &v)),
            "no axis move by default"
        );
        assert!((dwell_total(&warmup_macro(&warmup_default(), &v)) - 480.0).abs() < 1e-9);
        // edited macro: variables and axis words
        let e = warmup_macro(
            "S{SMAX} M3\nG0 X10 (graisse)\nG53 G0 Z{SAFE_Z}\nG4 P{STEP_S}\n",
            &v,
        );
        let t: Vec<String> = e.iter().map(step_text).collect();
        assert_eq!(
            t,
            ["S24000M3", "G0X10(graisse)", "G53G0Z-2.0000", "G4P120.0"]
        );
        assert!(has_axis_move(&e));
        assert!(
            !has_axis_move(&warmup_macro("S1000 M3 (X axis note)\nG4 P2\n", &v)),
            "words in comments ignored"
        );
    }

    #[test]
    fn macros_palpage() {
        let p = ProbeParams::default();
        let v = probe_with_macros(
            "PROMPT Branche le palpeur (G5{WCS})\n(note)\n",
            "",
            vec![Step::Sync],
            &p,
        );
        let t: Vec<String> = v.iter().map(step_text).collect();
        assert_eq!(
            t,
            vec![
                format!("PROMPT Branche le palpeur (G5{})", p.wcs),
                "SYNC".to_string()
            ]
        );
        // default macros: only comments, probing doesn't change
        assert_eq!(
            probe_with_macros(
                &probe_start_default(),
                &probe_end_default(),
                vec![Step::Sync],
                &p
            )
            .len(),
            1
        );
    }

    /// A back-off or a clearance below 0 sent a rapid into the part after the touch
    /// (broken probe): refused before anything moves. The defaults pass.
    #[test]
    fn reglages_de_palpage_refuses() {
        let d = ProbeParams::default();
        for (s, dia) in [(false, false), (true, false), (false, true), (true, true)] {
            assert_eq!(probe_problem(&d, s, dia), None);
        }
        let p = ProbeParams {
            backoff: -2.0,
            ..d.clone()
        };
        assert!(probe_problem(&p, false, false).unwrap().contains("Recul"));
        let p = ProbeParams {
            out: -5.0,
            ..d.clone()
        };
        assert_eq!(
            probe_problem(&p, false, false),
            None,
            "XY clearance: corner / boss only"
        );
        assert!(probe_problem(&p, true, false).is_some());
        let p = ProbeParams {
            clear: 0.0,
            ..d.clone()
        };
        assert!(probe_problem(&p, false, false).is_some());
        let p = ProbeParams {
            tip_d: f64::NAN,
            ..d.clone()
        };
        assert!(probe_problem(&p, false, false).is_some());
        let p = ProbeParams {
            plate: 0.0,
            tip_d: 0.0,
            ..d
        };
        assert_eq!(probe_problem(&p, true, true), None);
    }
}
