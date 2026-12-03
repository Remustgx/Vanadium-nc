//! Custom macros M100 to M199 (#19): G-code written by the operator in MACHINE > MACROS,
//! called by "M101" in a program, in MDI or with the RUN button. The translator
//! replaces the line by the lines of the macro; the graphics draw them too.
//!
//! The set of macros is shared through `global()` (like the language): set by the
//! interface each time a macro is saved, read by every new translator and analysis.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock, RwLock};

pub const FIRST: u32 = 100;
pub const LAST: u32 = 199;

#[derive(Clone, Debug, PartialEq)]
pub struct UserMacro {
    pub num: u32,
    pub title: String,
    /// G-code, one block per line (comments allowed).
    pub body: String,
}

pub type UserMacros = Arc<BTreeMap<u32, UserMacro>>;

fn cell() -> &'static RwLock<UserMacros> {
    static C: OnceLock<RwLock<UserMacros>> = OnceLock::new();
    C.get_or_init(|| RwLock::new(Arc::new(BTreeMap::new())))
}

/// The macros known now.
pub fn global() -> UserMacros {
    cell().read().map(|g| g.clone()).unwrap_or_default()
}

pub fn set_global(m: BTreeMap<u32, UserMacro>) {
    if let Ok(mut g) = cell().write() {
        *g = Arc::new(m);
    }
}

/// Adds one macro to the global set, in one step (tests running side by side).
#[cfg(test)]
pub fn insert_global(m: UserMacro) {
    if let Ok(mut g) = cell().write() {
        let mut map = g.as_ref().clone();
        map.insert(m.num, m);
        *g = Arc::new(map);
    }
}

/// M100 to M199 of a line (words already parsed).
pub fn number_of(w: &[(char, f64)]) -> Option<u32> {
    w.iter().find_map(|(c, v)| {
        (*c == 'M' && v.fract() == 0.0 && (FIRST as f64..=LAST as f64).contains(v))
            .then_some(*v as u32)
    })
}

/// The lines sent for a macro: its non-empty blocks, comments removed.
pub fn lines(body: &str) -> Vec<String> {
    body.lines()
        .map(crate::gcode::clean_line)
        .filter(|l| !l.is_empty())
        .collect()
}

/// What a macro may not contain: another custom macro (no nesting), M6 (the tool
/// change is a routine of its own), program ends and subprogram calls.
pub fn validate(body: &str) -> Result<(), String> {
    for (i, l) in body.lines().enumerate() {
        let w = crate::gcode::words(&crate::gcode::clean_line(l));
        if let Some(n) = number_of(&w) {
            return Err(t!(
                "ligne {} : M{n} — une macro ne peut pas en appeler une autre",
                "line {}: M{n} — a macro cannot call another one",
                i + 1
            ));
        }
        for m in [6.0, 2.0, 30.0, 98.0, 99.0] {
            if w.iter().any(|(c, v)| *c == 'M' && (*v - m).abs() < 1e-9) {
                return Err(t!(
                    "ligne {} : M{m} interdit dans une macro",
                    "line {}: M{m} not allowed in a macro",
                    i + 1
                ));
            }
        }
    }
    Ok(())
}

/// The macro moves an axis (X Y Z A B C): it then needs ZERO RET ($H), like WARM-UP.
pub fn moves_axes(body: &str) -> bool {
    lines(body).iter().any(|l| {
        !l.starts_with('$')
            && crate::gcode::words(l)
                .iter()
                .any(|(c, _)| matches!(c, 'X' | 'Y' | 'Z' | 'A' | 'B' | 'C'))
    })
}

/// File text: the title as a first comment line, then the body.
pub fn to_file(m: &UserMacro) -> String {
    let title = m.title.replace(['(', ')', '\n'], " ");
    let mut s = format!("({})\n{}", title.trim(), m.body);
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

pub fn from_file(num: u32, text: &str) -> UserMacro {
    let mut it = text.splitn(2, '\n');
    let first = it.next().unwrap_or("").trim();
    match first.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(t) => UserMacro {
            num,
            title: t.trim().to_string(),
            body: it.next().unwrap_or("").to_string(),
        },
        None => UserMacro {
            num,
            title: String::new(),
            body: text.to_string(),
        },
    }
}

/// File name (without .nc) of macro `num` in the macros folder.
pub fn file_id(num: u32) -> String {
    format!("m{num}")
}

/// Number of a macro file name ("m101" → 101).
pub fn num_of_id(id: &str) -> Option<u32> {
    id.strip_prefix('m')
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|n| (FIRST..=LAST).contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numero_et_validation() {
        let w = |l: &str| crate::gcode::words(l);
        assert_eq!(number_of(&w("M101")), Some(101));
        assert_eq!(number_of(&w("G0 X1 M199")), Some(199));
        assert_eq!(number_of(&w("M99")), None);
        assert_eq!(number_of(&w("M200")), None);
        assert!(validate("M8\nG4 P2\nM9\n").is_ok());
        assert!(validate("M8\nM102\n").unwrap_err().contains("M102"));
        assert!(validate("T2 M6").is_err());
        assert!(
            validate("(M101 en commentaire)\nM8").is_ok(),
            "comments are not calls"
        );
        assert_eq!(
            lines("(titre)\nM8 (arrosage)\n\nG4 P2\n"),
            vec!["M8", "G4P2"]
        );
        assert!(!moves_axes("M8\nG4 P2\n(X10 en commentaire)\n"));
        assert!(moves_axes("M8\nG53 G0 Z0\n"));
    }

    #[test]
    fn fichier_aller_retour() {
        let m = UserMacro {
            num: 101,
            title: "Graissage (glissières)".into(),
            body: "M8\nG4 P5\nM9\n".into(),
        };
        let f = to_file(&m);
        assert!(f.starts_with("(Graissage  glissières)\n"), "{f}");
        let back = from_file(101, &f);
        assert_eq!(back.body, m.body);
        assert_eq!(back.title, "Graissage  glissières");
        assert_eq!(from_file(102, "M8\n").title, "");
        assert_eq!(num_of_id("m150"), Some(150));
        assert_eq!(num_of_id("m6"), None);
        assert_eq!(num_of_id("warmup"), None);
    }
}
