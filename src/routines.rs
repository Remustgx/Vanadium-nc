//! Routines en plusieurs étapes : changement d'outil (M6) et cycles de
//! palpage inspirés du palpage 2 passes de industrielle. Toutes les valeurs sont en mm et la
//! routine force G21 (puis remet G20 si le programme est en pouces).

use crate::i18n::tr;
use crate::config::ProbeParams;
use std::collections::{HashMap, VecDeque};

pub type Vals = HashMap<String, [f64; 3]>;
pub type ComputeFn = Box<dyn FnOnce(&Vals) -> Result<Vec<Step>, String>>;

pub enum Step {
    /// Ligne G-code.
    G(String),
    /// Palpage : la position [PRB] est gardée sous `key`.
    Probe { gcode: String, key: String },
    /// Attendre la fin des mouvements.
    Sync,
    /// Attendre CYCLE START de l'opérateur.
    Prompt(String),
    /// Calcul à partir des mesures ; ajoute de nouvelles étapes.
    Compute(ComputeFn),
    SetTool(u32),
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
        Self { name, steps: v, vals: HashMap::new(), wait: Wait::None }
    }
}

/// Contexte d'un palpage.
pub struct PCtx {
    pub p: ProbeParams,
    pub wcs: usize,      // 1 = G54 ... 6 = G59
    pub g92: [f64; 3],   // décalage G92 actif
    pub tlo: f64,        // correction d'outil active (palpeur)
    pub start: [f64; 3], // position machine au départ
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

/// Palpage en 2 passes (rapide puis lente) sur un axe, comme le palpage 2 passes.
pub fn probe_axis(axis: usize, dir: f64, dist: f64, p: &ProbeParams, key: &str) -> Vec<Step> {
    let a = AX[axis];
    vec![
        g("G91"),
        Step::Probe { gcode: format!("G38.2{a}{}F{:.0}", f4(dir * dist), p.fast), key: format!("{key}_rapide") },
        g(format!("G0{a}{}", f4(-dir * p.backoff))),
        Step::Probe { gcode: format!("G38.2{a}{}F{:.0}", f4(dir * p.backoff * 2.0), p.slow), key: key.to_string() },
        g(format!("G0{a}{}", f4(-dir * p.backoff))),
        g("G90"),
    ]
}

/// Surface Z : Z0 = dessus de la pièce (moins l'épaisseur de plaque).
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
            Step::Msg(t!("Z0 du G{} = surface (Z machine {:.3})", "Z0 of G{} = surface (machine Z {:.3})", 53 + wcs, z)),
        ])
    })));
    v
}

/// Arête simple en X ou Y, dans la direction `dir` (+1 / -1).
pub fn edge(c: &PCtx, axis: usize, dir: f64) -> Vec<Step> {
    let mut v = probe_axis(axis, dir, c.p.dist, &c.p, "e");
    let (r, wcs, g92) = (c.p.tip_d / 2.0, c.wcs, c.g92);
    v.push(Step::Compute(Box::new(move |vals| {
        let e = vals.get("e").ok_or(tr("aucune mesure"))?[axis] + dir * r;
        Ok(vec![
            g(wcs_line(wcs, &[(AX[axis], e - g92[axis])])),
            Step::Msg(t!("Arête {} à {:.3} (machine) : {}0 du G{}", "Edge {} at {:.3} (machine): {}0 of G{}", AX[axis], e, AX[axis], 53 + wcs)),
        ])
    })));
    v
}

/// Coin extérieur. `dx`, `dy` = sens vers la pièce (+1 : la pièce est du côté +).
/// Départ : au-dessus de la pièce, près du coin.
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
            g(wcs_line(wcs, &[('X', x - g92[0]), ('Y', y - g92[1]), ('Z', z - g92[2] - tlo)])),
            Step::Msg(t!("Coin X{:.3} Y{:.3} Z{:.3} (machine) : XYZ0 du G{}", "Corner X{:.3} Y{:.3} Z{:.3} (machine): XYZ0 of G{}", x, y, z, 53 + wcs)),
        ])
    })));
    v
}

/// Centre d'alésage. Départ : à peu près au centre, sous le dessus.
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

/// Centre de bossage. Départ : au-dessus du centre, à `clear` au-dessus du dessus.
pub fn boss(c: &PCtx) -> Vec<Step> {
    let p = c.p.clone();
    let s = c.start;
    let r = p.tip_d / 2.0;
    let reach = p.dia_est / 2.0 + p.out;
    let down = p.clear + p.depth;
    let mut v = Vec::new();
    for (axis, side, key) in [(0usize, 1.0f64, "xp"), (0, -1.0, "xm"), (1, 1.0, "yp"), (1, -1.0, "ym")] {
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
        let get = |k: &str, i: usize| vals.get(k).map(|v| v[i]).ok_or(t!("mesure {k} manquante", "{k} measurement missing"));
        let (xp, xm, yp, ym) = (get("xp", 0)?, get("xm", 0)?, get("yp", 1)?, get("ym", 1)?);
        let (cx, cy) = ((xp + xm) / 2.0, (yp + ym) / 2.0);
        Ok(vec![
            g(wcs_line(wcs, &[('X', cx - g92[0]), ('Y', cy - g92[1])])),
            Step::Msg(t!(
                "Centre de bossage X{:.3} Y{:.3} (machine), Ø X {:.3} / Ø Y {:.3} mm : XY0 du G{}", "Boss center X{:.3} Y{:.3} (machine), Ø X {:.3} / Ø Y {:.3} mm: XY0 of G{}",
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

/// Macro M6 par défaut (modifiable dans MACHINE > MACROS, enregistrée dans macros/m6.nc).
/// Lignes : G-code avec variables {T} {H} {DESC} {TC_X} {TC_Y} {TC_Z} {SAFE_Z} (mm, machine),
/// `SYNC` = attendre la fin des mouvements, `PROMPT texte` = attendre CYCLE START,
/// `MSG texte` = message dans la console. Après la macro, le logiciel applique
/// la longueur H (G43.1), note l'outil et reprend le programme.
pub fn m6_default() -> String {
    t!(
        "(M6 : changement d'outil manuel)\nM5\nM9\nG53 G0 Z{{TC_Z}}\nG53 G0 X{{TC_X}} Y{{TC_Y}}\nSYNC\nPROMPT CHANGEMENT D'OUTIL : installez T{{T}} {{DESC}}, puis CYCLE START\n",
        "(M6: manual tool change)\nM5\nM9\nG53 G0 Z{{TC_Z}}\nG53 G0 X{{TC_X}} Y{{TC_Y}}\nSYNC\nPROMPT TOOL CHANGE: install T{{T}} {{DESC}}, then CYCLE START\n"
    )
}

/// Variables de la macro M6.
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

/// Lignes d'une macro texte : G-code, `SYNC`, `PROMPT texte`, `MSG texte` ;
/// `sub` remplace les variables {…}. Lignes vides et commentaires seuls ignorés.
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

/// Macros PROBE START / PROBE END par défaut (rien : à remplir au besoin,
/// ex. « PROMPT Branche le palpeur, puis CYCLE START »).
pub fn probe_start_default() -> String {
    t!(
        "(PROBE START : avant chaque palpage)\n(exemple : PROMPT Branche le palpeur, puis CYCLE START)\n",
        "(PROBE START: before each probing cycle)\n(example: PROMPT Plug in the probe, then CYCLE START)\n"
    )
}

pub fn probe_end_default() -> String {
    t!("(PROBE END : après chaque palpage)\n(exemple : PROMPT Retire le palpeur, puis CYCLE START)\n", "(PROBE END: after each probing cycle)\n(example: PROMPT Remove the probe, then CYCLE START)\n")
}

/// Palpage entouré des macros PROBE START et PROBE END. Variables : {WCS} (1 = G54...),
/// {TIP_D} diamètre de la bille, {CLEAR} dégagement Z (mm).
pub fn probe_with_macros(start: &str, end: &str, steps: Vec<Step>, p: &ProbeParams) -> Vec<Step> {
    let sub = |l: &str| l.replace("{WCS}", &p.wcs.to_string()).replace("{TIP_D}", &f4(p.tip_d)).replace("{CLEAR}", &f4(p.clear));
    let mut v = macro_steps(start, &sub);
    v.extend(steps);
    v.extend(macro_steps(end, &sub));
    v
}

/// Étapes d'une macro M6 (texte), puis longueur H, outil, reprise.
pub fn tool_change_macro(tpl: &str, v: &M6Vars, resume: bool) -> Vec<Step> {
    let mut out = macro_steps(tpl, &|l| subst(l, v));
    match v.h {
        Some(h) => out.push(g(format!("G43.1Z{}", f4(h)))),
        None => {
            let tool = v.tool;
            out.push(g("G49"));
            out.push(Step::Msg(t!("T{tool} n'est pas dans la table : aucune correction de longueur (G49)", "T{tool} is not in the table: no length offset (G49)")));
        }
    }
    out.push(Step::SetTool(v.tool));
    if resume {
        out.push(Step::ResumeFile);
    }
    out
}

/// Changement d'outil manuel (pas de magasin), macro par défaut.
#[cfg(test)]
pub fn tool_change(tool: u32, h: Option<f64>, desc: &str, tc: [f64; 3], resume: bool) -> Vec<Step> {
    tool_change_macro(&m6_default(), &M6Vars { tool, h, desc, tc, safe_z: tc[2] }, resume)
}

/// Texte d'une étape, pour l'affichage (MACROS, SOUS-PROGRAMME).
pub fn step_text(s: &Step) -> String {
    match s {
        Step::G(g) => g.clone(),
        Step::Probe { gcode, key } => format!("{gcode}  (PROBE → {key})"),
        Step::Sync => "SYNC".into(),
        Step::Prompt(m) => format!("PROMPT {m}"),
        Step::Compute(_) => t!("(calcul à partir des mesures)", "(compute from the measurements)"),
        Step::SetTool(t) => t!("(outil actif : T{t})", "(active tool: T{t})"),
        Step::ResumeFile => t!("(reprise du programme)", "(resume program)"),
        Step::Msg(m) => format!("MSG {m}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> PCtx {
        PCtx { p: ProbeParams::default(), wcs: 1, g92: [0.0; 3], tlo: 0.0, start: [-100.0, -100.0, -20.0] }
    }

    /// Exécute les Compute avec des mesures fictives et retourne les lignes G10.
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
        assert_eq!(g10, vec!["G10L2P1X-110.0000Y-120.0000Z-30.0000".to_string()]);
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
        let r = Routine::new("t".into(), tool_change(2, Some(1.0), "", [0.0; 3], true), true);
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
        let v = M6Vars { tool: 3, h: Some(12.5), desc: "fraise 6", tc: [-10.0, -20.0, -2.0], safe_z: -2.0 };
        let s: Vec<String> = tool_change_macro(tpl, &v, true).iter().map(step_text).collect();
        assert_eq!(s[0], "M5");
        assert_eq!(s[1], "G53G0Z-2.0000");
        assert_eq!(s[2], "SYNC");
        assert_eq!(s[3], "PROMPT Mets T3 (fraise 6) H=12.5000");
        assert_eq!(s[4], "G4P1");
        assert_eq!(s[5], "G43.1Z12.5000");
        assert!(s[7].contains("reprise"));
        // la macro par défaut donne les mêmes étapes qu'avant
        let d: Vec<String> = tool_change(2, None, "", [0.0; 3], false).iter().map(step_text).collect();
        assert_eq!(&d[..4], &["M5", "M9", "G53G0Z0.0000", "G53G0X0.0000Y0.0000"]);
        assert!(d.contains(&"G49".to_string()));
    }

    #[test]
    fn macros_palpage() {
        let p = ProbeParams::default();
        let v = probe_with_macros("PROMPT Branche le palpeur (G5{WCS})\n(note)\n", "", vec![Step::Sync], &p);
        let t: Vec<String> = v.iter().map(step_text).collect();
        assert_eq!(t, vec![format!("PROMPT Branche le palpeur (G5{})", p.wcs), "SYNC".to_string()]);
        // macros par défaut : seulement des commentaires, le palpage ne change pas
        assert_eq!(probe_with_macros(&probe_start_default(), &probe_end_default(), vec![Step::Sync], &p).len(), 1);
    }
}
