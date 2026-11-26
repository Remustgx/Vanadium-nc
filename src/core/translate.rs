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
    /// Émulation : lignes GRBL 1.1 équivalentes (None = pas encore d'émulation).
    pub emulate: Option<fn(&str) -> Vec<String>>,
}

fn drill(w: &[(char, f64)]) -> bool {
    w.iter().any(|(c, v)| *c == 'G' && matches!((v * 10.0).round() as i32, 730 | 810 | 820 | 830 | 840 | 850 | 860 | 870 | 880 | 890 | 980 | 990))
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
        emulate: None,
    },
    Feature {
        code: "G33",
        description: ("filetage synchronisé", "spindle-synchronized motion"),
        matches: |w| has(w, 'G', 330),
        consumes: |c, v| (c == 'G' && v == 330) || c == 'K',
        native: |c| c.spindle_sync,
        requires: ("nécessite grblHAL avec synchro broche", "requires grblHAL with spindle sync"),
        emulate: None,
    },
    Feature {
        code: "G73/G81-G89",
        description: ("cycle de perçage", "drilling cycle"),
        matches: drill,
        consumes: |c, v| (c == 'G' && matches!(v, 730 | 800 | 810 | 820 | 830 | 840 | 850 | 860 | 870 | 880 | 890 | 980 | 990)) || matches!(c, 'Q' | 'R' | 'L' | 'P'),
        native: |c| c.drill_cycles,
        requires: ("nécessite un contrôleur avec cycles de perçage (grblHAL)", "requires a controller with drilling cycles (grblHAL)"),
        emulate: None,
    },
    Feature {
        code: "G43 H / G10 L1 / M61",
        description: ("table d'outils du contrôleur", "controller tool table"),
        matches: |w| (has(w, 'G', 430) && w.iter().any(|(c, _)| *c == 'H')) || (has(w, 'G', 100) && has(w, 'L', 10)) || has(w, 'M', 610),
        consumes: |c, v| (c == 'G' && matches!(v, 430 | 100)) || (c == 'M' && v == 610) || matches!(c, 'H' | 'L' | 'P' | 'Q'),
        native: |c| c.tool_table,
        requires: ("nécessite un contrôleur avec table d'outils (grblHAL)", "requires a controller with a tool table (grblHAL)"),
        emulate: None,
    },
    Feature {
        code: "G5/G5.1",
        description: ("spline", "spline"),
        matches: |w| has(w, 'G', 50) || has(w, 'G', 51),
        consumes: |c, v| (c == 'G' && matches!(v, 50 | 51)) || matches!(c, 'I' | 'J' | 'P' | 'Q'),
        native: |c| c.firmware == Firmware::GrblHal,
        requires: ("nécessite grblHAL", "requires grblHAL"),
        emulate: None,
    },
    Feature {
        code: "G50/G51",
        description: ("mise à l'échelle", "scaling"),
        matches: |w| has(w, 'G', 500) || has(w, 'G', 510),
        consumes: |c, v| (c == 'G' && matches!(v, 500 | 510)) || matches!(c, 'I' | 'J' | 'K' | 'P'),
        native: |c| c.firmware == Firmware::GrblHal,
        requires: ("nécessite grblHAL", "requires grblHAL"),
        emulate: None,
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

struct Frame {
    exp: Expansion,
    next: usize,
}

pub struct Translator {
    caps: Capabilities,
    features: &'static [Feature],
    stack: Vec<Frame>,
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
        Self { caps, features, stack: Vec::new() }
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

    /// Problèmes d'une ligne source (index `n`).
    pub fn check_line(&self, n: usize, raw: &str) -> Vec<Problem> {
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

    /// Tout le programme : la liste des lignes qui bloquent CYCLE START.
    pub fn check(&self, lines: &[String]) -> Vec<Problem> {
        lines.iter().enumerate().flat_map(|(n, l)| self.check_line(n, l)).collect()
    }

    /// Expansion d'une ligne source (déjà débarrassée de « / », M1 et M6 par l'envoyeur).
    /// Erreur : la ligne est impossible avec ce contrôleur (le filet de sécurité
    /// arrête tout avant de l'envoyer).
    pub fn translate(&self, source: usize, line: &str) -> Result<Expansion, Problem> {
        if let Some(p) = self.check_line(source, line).into_iter().next() {
            return Err(p);
        }
        for u in self.uses(line) {
            if let (Some(Mode::Emulated), Some(emu)) = (u.mode, u.feature.emulate) {
                let f = u.feature;
                return Ok(Expansion { source, description: format!("{} {}", f.code, txt(f.description.0, f.description.1)), mode: Mode::Emulated, lines: emu(line) });
            }
        }
        let mut e = Expansion::native(source, line);
        if let Some(u) = self.uses(line).into_iter().next() {
            e.description = format!("{} {}", u.feature.code, txt(u.feature.description.0, u.feature.description.1));
        }
        Ok(e)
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
        let t = Translator::new(Capabilities::default());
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
            t.push(t.translate(i, l).unwrap());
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
        let t = Translator::new(Capabilities::default());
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
        let t = Translator::new(ss);
        assert!(t.check(&p).is_empty());
        let e = t.translate(1, &p[1]).unwrap();
        assert_eq!((e.mode, e.lines.len()), (Mode::Native, 1));
        assert!(e.description.starts_with("G76"));
        // sur GRBL 1.1 : G76 et G81 bloqués
        assert_eq!(Translator::new(Capabilities::default()).check(&p).len(), 2);
    }
}
