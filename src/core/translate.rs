//! Traducteur : chaque ligne source du programme donne 0..N lignes envoyées
//! au contrôleur (une `Expansion`), selon les Capabilities.
//!
//! La traduction se fait pendant l'exécution, une ligne source à la fois.
//! Les expansions sont empilées (pile prête pour les sous-programmes et les
//! macros imbriqués) ; l'exécution suit la position (ligne source, sous-ligne).
//!
//! Vérification : `check` passe tout le programme au même crible que
//! `translate` ; la liste des problèmes est générée à partir du registre
//! `FEATURES` (codes au-delà de GRBL 1.1) et du contrôle GRBL de base.

use super::caps::{Capabilities, Firmware};
use super::cycles::{self, Modal};
use crate::gcode::{self, Level};

fn has(w: &[(char, f64)], c: char, code10: i32) -> bool {
    w.iter().any(|(l, v)| *l == c && (v * 10.0).round() as i32 == code10)
}

fn txt(fr: &'static str, en: &'static str) -> &'static str {
    if crate::i18n::en() {
        en
    } else {
        fr
    }
}

/// Fonction G-code au-delà de GRBL 1.1 : native si les capacités le permettent,
/// sinon émulée (si une émulation existe), sinon problème.
pub struct Feature {
    /// Nom affiché : « G76 ».
    pub code: &'static str,
    /// (fr, en) : « cycle de filetage ».
    pub description: (&'static str, &'static str),
    /// La ligne utilise cette fonction.
    pub matches: fn(&[(char, f64)]) -> bool,
    /// Mots de la ligne pris en charge par cette fonction (lettre, code × 10).
    pub consumes: fn(char, i32) -> bool,
    pub native: fn(&Capabilities) -> bool,
    /// (fr, en) : ce qu'il faut pour l'exécuter, ex. « nécessite grblHAL avec synchro broche ».
    pub requires: (&'static str, &'static str),
    /// Émulation possible quand ce n'est pas natif.
    pub emulate: Emu,
}

#[derive(Clone, Copy)]
pub enum Emu {
    /// Pas d'émulation : bloqué si ce n'est pas natif.
    No,
    /// Lignes équivalentes, sans état (prévu pour les prochaines émulations ; utilisé par les tests).
    #[allow(dead_code)]
    Lines(fn(&str) -> Vec<String>),
    /// Cycles de perçage : générés par l'état modal du traducteur (cycles.rs).
    Drill,
}

impl Emu {
    pub fn is_some(&self) -> bool {
        !matches!(self, Emu::No)
    }
}

fn drill(w: &[(char, f64)]) -> bool {
    w.iter().any(|(c, v)| *c == 'G' && cycles::Cyc::from10((v * 10.0).round() as i32).is_some())
}

/// Registre des fonctions étendues. Les émulations s'ajoutent ici.
pub static FEATURES: &[Feature] = &[
    Feature {
        code: "G76",
        description: ("cycle de filetage", "threading cycle"),
        matches: |w| has(w, 'G', 760),
        consumes: |c, v| (c == 'G' && v == 760) || matches!(c, 'P' | 'Q' | 'R' | 'H' | 'E' | 'L' | 'I' | 'J' | 'K'),
        native: |c| c.spindle_sync,
        requires: ("nécessite grblHAL avec synchro broche", "requires grblHAL with spindle sync"),
        emulate: Emu::No,
    },
    Feature {
        code: "G33",
        description: ("filetage synchronisé", "spindle-synchronized motion"),
        matches: |w| has(w, 'G', 330),
        consumes: |c, v| (c == 'G' && v == 330) || c == 'K',
        native: |c| c.spindle_sync,
        requires: ("nécessite grblHAL avec synchro broche", "requires grblHAL with spindle sync"),
        emulate: Emu::No,
    },
    Feature {
        code: "G73/G81-G83/G85/G86/G89",
        description: ("cycle de perçage", "drilling cycle"),
        matches: drill,
        consumes: |c, v| (c == 'G' && cycles::is_cycle_g(v)) || matches!(c, 'Q' | 'R' | 'L' | 'P'),
        native: |c| c.drill_cycles,
        requires: ("", ""),
        emulate: Emu::Drill,
    },
    Feature {
        code: "G84",
        description: ("taraudage", "tapping"),
        matches: |w| has(w, 'G', 840),
        consumes: |c, v| (c == 'G' && cycles::is_cycle_g(v)) || matches!(c, 'Q' | 'R' | 'L' | 'P'),
        native: |c| c.drill_cycles && c.spindle_sync,
        requires: ("taraudage : nécessite synchro broche (non émulé)", "tapping: requires spindle sync (not emulated)"),
        emulate: Emu::No,
    },
    Feature {
        code: "G87/G88",
        description: ("alésage arrière / arrêt manuel", "back boring / manual stop"),
        matches: |w| has(w, 'G', 870) || has(w, 'G', 880),
        consumes: |c, v| (c == 'G' && cycles::is_cycle_g(v)) || matches!(c, 'Q' | 'R' | 'L' | 'P'),
        native: |c| c.drill_cycles,
        requires: ("non émulé : nécessite un contrôleur avec cycles natifs (grblHAL)", "not emulated: requires a controller with native cycles (grblHAL)"),
        emulate: Emu::No,
    },
    Feature {
        code: "G43 H / G10 L1 / M61",
        description: ("table d'outils du contrôleur", "controller tool table"),
        matches: |w| (has(w, 'G', 430) && w.iter().any(|(c, _)| *c == 'H')) || (has(w, 'G', 100) && has(w, 'L', 10)) || has(w, 'M', 610),
        consumes: |c, v| (c == 'G' && matches!(v, 430 | 100)) || (c == 'M' && v == 610) || matches!(c, 'H' | 'L' | 'P' | 'Q'),
        native: |c| c.tool_table,
        requires: ("nécessite un contrôleur avec table d'outils (grblHAL)", "requires a controller with a tool table (grblHAL)"),
        emulate: Emu::No,
    },
    Feature {
        code: "G59.1/G59.2/G59.3",
        description: ("repères pièce supplémentaires", "extra work offsets"),
        matches: |w| has(w, 'G', 591) || has(w, 'G', 592) || has(w, 'G', 593),
        consumes: |c, v| c == 'G' && matches!(v, 591 | 592 | 593),
        native: |c| c.extra_wcs,
        requires: ("nécessite grblHAL (9 repères)", "requires grblHAL (9 work offsets)"),
        emulate: Emu::No,
    },
    Feature {
        code: "G5/G5.1",
        description: ("spline", "spline"),
        matches: |w| has(w, 'G', 50) || has(w, 'G', 51),
        consumes: |c, v| (c == 'G' && matches!(v, 50 | 51)) || matches!(c, 'I' | 'J' | 'P' | 'Q'),
        native: |c| c.firmware == Firmware::GrblHal,
        requires: ("nécessite grblHAL", "requires grblHAL"),
        emulate: Emu::No,
    },
    Feature {
        code: "G50/G51",
        description: ("mise à l'échelle", "scaling"),
        matches: |w| has(w, 'G', 500) || has(w, 'G', 510),
        consumes: |c, v| (c == 'G' && matches!(v, 500 | 510)) || matches!(c, 'I' | 'J' | 'K' | 'P'),
        native: |c| c.firmware == Firmware::GrblHal,
        requires: ("nécessite grblHAL", "requires grblHAL"),
        emulate: Emu::No,
    },
];

/// Ligne que le contrôleur ne pourra pas exécuter.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// Ligne, à partir de 0.
    pub line: usize,
    /// Code en cause : « G76 ».
    pub code: String,
    /// Raison, ex. « G76 : nécessite grblHAL avec synchro broche ».
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Envoyée telle quelle, exécutée par le contrôleur.
    Native,
    /// Remplacée par des lignes que le contrôleur comprend.
    Emulated,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expansion {
    /// Index (0..) de la ligne du programme.
    pub source: usize,
    /// Ex. « G83 débourrage » ; vide pour une ligne native.
    pub description: String,
    pub mode: Mode,
    pub lines: Vec<String>,
}

impl Expansion {
    pub fn native(source: usize, line: &str) -> Self {
        let lines = if line.trim().is_empty() { vec![] } else { vec![line.to_string()] };
        Self { source, description: String::new(), mode: Mode::Native, lines }
    }
}

fn fmt_code(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v}")
    }
}

/// Où en est l'exécution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    /// Ligne du programme (celle du bas de la pile).
    pub source: usize,
    /// Sous-ligne dans l'expansion du haut de la pile.
    pub sub: usize,
    /// Nombre de sous-lignes de cette expansion.
    pub of: usize,
    /// Profondeur de la pile (1 = expansion d'une ligne du programme).
    pub depth: usize,
    pub mode: Mode,
}

#[derive(Clone)]
struct Frame {
    exp: Expansion,
    next: usize,
}

#[derive(Clone)]
pub struct Translator {
    caps: Capabilities,
    features: &'static [Feature],
    stack: Vec<Frame>,
    /// État modal du programme (cycle actif, position, unités...).
    m: Modal,
}

/// Fonction étendue utilisée par une ligne, et comment elle sera exécutée.
pub struct Use<'a> {
    pub feature: &'a Feature,
    /// None : impossible (ni natif, ni émulation).
    pub mode: Option<Mode>,
}

impl Translator {
    pub fn new(caps: Capabilities) -> Self {
        Self::with_features(caps, FEATURES)
    }

    pub fn with_features(caps: Capabilities, features: &'static [Feature]) -> Self {
        Self { caps, features, stack: Vec::new(), m: Modal::default() }
    }

    /// Même contrôleur, état modal neuf (pour vérifier ou rejouer un programme).
    fn fresh(&self) -> Self {
        Self::with_features(self.caps.clone(), self.features)
    }

    /// Position actuelle de la machine (mm, repère pièce), lue dans le dernier rapport d'état.
    pub fn set_pos(&mut self, p: [f64; 3]) {
        self.m.pos = p.map(Some);
    }

    /// Rejoue des lignes sans rien envoyer : reconstruit l'état modal (reprise de programme).
    pub fn replay<S: AsRef<str>>(&mut self, lines: &[S]) {
        for (i, l) in lines.iter().enumerate() {
            let _ = self.translate(i, l.as_ref());
        }
    }

    /// Expansion de la ligne `n` d'un programme, état modal reconstruit depuis le début.
    pub fn expansion_at<S: AsRef<str>>(&self, lines: &[S], n: usize) -> Option<Result<Expansion, Problem>> {
        let mut t = self.fresh();
        t.replay(&lines[..n.min(lines.len())]);
        Some(t.translate(n, lines.get(n)?.as_ref()))
    }

    /// Fonctions étendues utilisées par la ligne.
    pub fn uses(&self, line: &str) -> Vec<Use<'static>> {
        let cl = gcode::clean_line(line);
        let w = gcode::words(cl.strip_prefix('/').unwrap_or(&cl));
        self.features
            .iter()
            .filter(|f| (f.matches)(&w))
            .map(|f| {
                let mode = if (f.native)(&self.caps) {
                    Some(Mode::Native)
                } else if f.emulate.is_some() {
                    Some(Mode::Emulated)
                } else {
                    None
                };
                Use { feature: f, mode }
            })
            .collect()
    }

    /// Problèmes d'une ligne source (index `n`), sans l'état modal.
    /// `in_cycle` : un cycle de perçage est actif (R, Q, P, L sont alors des mots du cycle).
    fn check_line(&self, n: usize, raw: &str, in_cycle: bool) -> Vec<Problem> {
        let mut out: Vec<Problem> = Vec::new();
        let mut push = |code: String, reason: String| {
            if !out.iter().any(|p| p.reason == reason) {
                out.push(Problem { line: n, code, reason });
            }
        };
        let cl = gcode::clean_line(raw);
        let cl = cl.strip_prefix('/').unwrap_or(&cl).to_string();
        if cl.is_empty() || cl.starts_with('$') {
            return out;
        }
        if cl.len() > gcode::GRBL_LINE_MAX && self.caps.firmware == Firmware::Grbl {
            push("N".into(), t!("ligne trop longue ({} caractères, maximum {})", "line too long ({} characters, maximum {})", cl.len(), gcode::GRBL_LINE_MAX));
        }
        if cl.contains('#') || cl.contains('[') {
            push("#".into(), txt("variables et expressions (#, [ ]) : macros pas encore prises en charge", "variables and expressions (#, [ ]): macros not supported yet").into());
            return out;
        }
        let w = gcode::words(&cl);
        let uses = self.uses(&cl);
        for u in &uses {
            if u.mode.is_none() {
                let f = u.feature;
                push(f.code.into(), format!("{} ({}) : {}", f.code, txt(f.description.0, f.description.1), txt(f.requires.0, f.requires.1)));
            }
        }
        // le reste : contrôle GRBL 1.1 de base, mot par mot
        for (c, v) in w {
            let code = (v * 10.0).round() as i32;
            if uses.iter().any(|u| (u.feature.consumes)(c, code)) {
                continue;
            }
            if in_cycle && (matches!(c, 'R' | 'Q' | 'P' | 'L') || (c == 'G' && cycles::is_cycle_g(code))) {
                continue;
            }
            let issue = match c {
                'G' => gcode::g_issue(code, &cl),
                'M' if code % 10 != 0 => Some((Level::Error, t!("M{v} non supporté", "M{v} not supported"))),
                'M' => gcode::m_issue(code / 10),
                c => gcode::letter_issue(c).map(|m| (Level::Error, m)),
            };
            if let Some((Level::Error, m)) = issue {
                let name = if c == 'G' || c == 'M' { format!("{c}{}", fmt_code(v)) } else { c.to_string() };
                push(name, m);
            }
        }
        out
    }

    /// Tout le programme : la liste des lignes qui bloquent CYCLE START
    /// (avec l'état modal : cycles actifs, validation de R, Z, Q, F, plan).
    pub fn check<S: AsRef<str>>(&self, lines: &[S]) -> Vec<Problem> {
        let mut t = self.fresh();
        lines.iter().enumerate().filter_map(|(n, l)| t.translate(n, l.as_ref()).err()).collect()
    }

    /// Expansion d'une ligne source (déjà débarrassée de « / », M1 et M6 par l'envoyeur).
    /// Met à jour l'état modal. Erreur : la ligne est impossible avec ce contrôleur
    /// (le filet de sécurité arrête tout avant de l'envoyer).
    pub fn translate(&mut self, source: usize, line: &str) -> Result<Expansion, Problem> {
        let cl = gcode::clean_line(line);
        let cl = cl.strip_prefix('/').unwrap_or(&cl).to_string();
        if cl.is_empty() || cl.starts_with('$') {
            return Ok(Expansion::native(source, line));
        }
        let w = gcode::words(&cl);
        let in_cycle = self.m.cycle_active() || drill(&w);
        let emulate = !self.caps.drill_cycles;
        if let Some(p) = self.check_line(source, &cl, in_cycle).into_iter().next() {
            let _ = self.m.line(&w, &cl, emulate); // l'état suit quand même
            return Err(p);
        }
        let desc = |m: &Modal| m.cycle.as_ref().map(|c| format!("{} {}", c.kind.name(), txt(c.kind.label().0, c.kind.label().1)));
        match self.m.line(&w, &cl, emulate) {
            Err(reason) => {
                let code = self.m.cycle.as_ref().map_or("G8x", |c| c.kind.name()).to_string();
                Err(Problem { line: source, code, reason })
            }
            Ok(Some(lines)) => Ok(Expansion { source, description: desc(&self.m).unwrap_or_else(|| "G80".into()), mode: Mode::Emulated, lines }),
            Ok(None) => {
                for u in self.uses(&cl) {
                    if let (Some(Mode::Emulated), Emu::Lines(emu)) = (u.mode, u.feature.emulate) {
                        let f = u.feature;
                        return Ok(Expansion { source, description: format!("{} {}", f.code, txt(f.description.0, f.description.1)), mode: Mode::Emulated, lines: emu(line) });
                    }
                }
                let mut e = Expansion::native(source, line);
                if let Some(d) = desc(&self.m).filter(|_| in_cycle) {
                    e.description = d; // cycle natif (grblHAL)
                } else if let Some(u) = self.uses(&cl).into_iter().next() {
                    e.description = format!("{} {}", u.feature.code, txt(u.feature.description.0, u.feature.description.1));
                }
                Ok(e)
            }
        }
    }

    /// Empile une expansion : ses lignes passent avant le reste.
    pub fn push(&mut self, e: Expansion) {
        self.stack.push(Frame { exp: e, next: 0 });
        self.drop_done();
    }

    /// Plus rien d'empilé : la ligne source est entièrement envoyée.
    pub fn is_idle(&self) -> bool {
        self.stack.is_empty()
    }

    fn drop_done(&mut self) {
        while self.stack.last().is_some_and(|f| f.next >= f.exp.lines.len()) {
            self.stack.pop();
        }
    }

    /// Prochaine ligne à envoyer et sa position.
    pub fn next_line(&mut self) -> Option<(Pos, String)> {
        self.drop_done();
        let source = self.stack.first()?.exp.source;
        let depth = self.stack.len();
        let f = self.stack.last_mut()?;
        let pos = Pos { source, sub: f.next, of: f.exp.lines.len(), depth, mode: f.exp.mode };
        let l = f.exp.lines[f.next].clone();
        f.next += 1;
        self.drop_done();
        Some((pos, l))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emulated(source: usize, n: usize) -> Expansion {
        Expansion { source, description: "test".into(), mode: Mode::Emulated, lines: (0..n).map(|i| format!("G1X{i}")).collect() }
    }

    #[test]
    fn natif_passe_tel_quel() {
        let mut t = Translator::new(Capabilities::default());
        let e = t.translate(4, "G1X10F300").unwrap();
        assert_eq!(e.mode, Mode::Native);
        assert_eq!(e.lines, vec!["G1X10F300".to_string()]);
        assert!(t.translate(5, "  ").unwrap().lines.is_empty());
    }

    #[test]
    fn correspondance_des_lignes() {
        let mut t = Translator::new(Capabilities::default());
        let prog = ["G0X0", "G1X1", "", "G1X2"];
        let mut seen = vec![];
        for (i, l) in prog.iter().enumerate() {
            let e = t.translate(i, l).unwrap();
            t.push(e);
            while let Some((p, l)) = t.next_line() {
                seen.push((p.source, p.sub, p.of, l));
            }
            assert!(t.is_idle());
        }
        assert_eq!(seen.iter().map(|s| s.0).collect::<Vec<_>>(), vec![0, 1, 3]);
        assert!(seen.iter().all(|s| s.1 == 0 && s.2 == 1));

        // expansion de 3 lignes, avec un sous-programme de 2 lignes empilé après la 1re
        t.push(emulated(7, 3));
        let (p, _) = t.next_line().unwrap();
        assert_eq!((p.source, p.sub, p.of, p.depth, p.mode), (7, 0, 3, 1, Mode::Emulated));
        t.push(emulated(7, 2));
        let a: Vec<(usize, usize, usize)> = std::iter::from_fn(|| t.next_line()).map(|(p, _)| (p.sub, p.of, p.depth)).collect();
        assert_eq!(a, vec![(0, 2, 2), (1, 2, 2), (1, 3, 1), (2, 3, 1)]);
        assert!(t.is_idle());
    }

    fn prog(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn g76_bloque_sur_grbl_11() {
        let p = prog(&["G21G90", "G0X0Z2", "G76X-10Z-20P1.5K0.9", "M30"]);
        let mut t = Translator::new(Capabilities::default());
        let pb = t.check(&p);
        assert_eq!(pb.len(), 1, "{pb:?}");
        assert_eq!((pb[0].line, pb[0].code.as_str()), (2, "G76"));
        assert!(pb[0].reason.contains("synchro broche"), "{}", pb[0].reason);
        assert!(t.translate(2, &p[2]).is_err(), "filet : refusé avant l'envoi");

        // ligne commentée : débloqué
        let mut c = p.clone();
        c[2] = "(G76X-10Z-20P1.5K0.9 - désactivé)".into();
        assert!(t.check(&c).is_empty());
    }

    #[test]
    fn g76_sur_faux_grblhal() {
        let p = prog(&["G0X0Z2", "G76X-10Z-20P1.5K0.9", "G81X5Z-3R1F100", "M30"]);
        // faux grblHAL du simulateur : cycles de perçage oui, synchro broche non
        let hal = Capabilities::from_lines(["[OPT:VNMSL,35,1024,3,0]", "[NEWOPT:ENUMS,RT+,HOME,TC]", "[FIRMWARE:grblHAL]"]);
        let pb = Translator::new(hal.clone()).check(&p);
        assert_eq!(pb.iter().map(|p| p.line).collect::<Vec<_>>(), vec![1]);
        // les capacités le permettent : autorisé, envoyé en natif
        let mut ss = hal;
        ss.spindle_sync = true;
        let mut t = Translator::new(ss);
        assert!(t.check(&p).is_empty());
        let e = t.translate(1, &p[1]).unwrap();
        assert_eq!((e.mode, e.lines.len()), (Mode::Native, 1));
        assert!(e.description.starts_with("G76"));
        // sur GRBL 1.1 : G76 bloqué, G81 émulé
        assert_eq!(Translator::new(Capabilities::default()).check(&p).len(), 1);
    }

    #[test]
    fn g59_1_selon_les_capacites() {
        let p = prog(&["G59.1", "G10L2P7X0Y0Z0", "G0X0"]);
        assert_eq!(Translator::new(Capabilities::default()).check(&p).len(), 1, "GRBL 1.1 : G59.1 bloqué");
        let hal = Capabilities::from_lines(["[OPT:VNMSL,35,1024,3,0]", "[FIRMWARE:grblHAL]"]);
        assert!(hal.extra_wcs);
        assert!(Translator::new(hal).check(&p).is_empty());
    }
}
