//! FluidNC configuration (YAML): a small reader for what `$CD` prints.
//!
//! Each value is kept with its path (`axes/x/steps_per_mm`), which is also
//! the path used to change it on the board (`$/axes/x/steps_per_mm=80`).
//! Only what FluidNC writes is read: sections (`name:`), values
//! (`name: value`), comments and empty lines. Anything else is an error
//! with its line number, so a broken file is never sent to the board.

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    pub value: String,
    /// Line in the text (0..).
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct YamlError {
    pub line: usize,
    pub msg: String,
}

/// Reads the text. A section without children is kept as an entry with an empty
/// value (so it is not lost when the text is written back).
pub fn parse(text: &str) -> Result<Vec<Entry>, YamlError> {
    let mut out: Vec<Entry> = Vec::new();
    // indent of each entry of `out`
    let mut indents: Vec<usize> = Vec::new();
    // (indent, name) of the open sections
    let mut stack: Vec<(usize, String)> = Vec::new();
    // previous line: (indent, is a value)
    let mut prev: Option<(usize, bool)> = None;
    let err = |line: usize, msg: String| Err(YamlError { line, msg });
    for (n, raw) in text.lines().enumerate() {
        let body = strip_comment(raw);
        if body.trim().is_empty() {
            continue;
        }
        if body.contains('\t') {
            return err(
                n,
                crate::t!("tabulation : utiliser des espaces", "tab: use spaces"),
            );
        }
        let indent = body.len() - body.trim_start().len();
        let t = body.trim();
        if t.starts_with("- ") || t == "-" {
            return err(
                n,
                crate::t!(
                    "les listes YAML ne sont pas gérées",
                    "YAML lists are not handled"
                ),
            );
        }
        let Some((k, v)) = t.split_once(':') else {
            return err(
                n,
                crate::t!("« : » manquant (nom: valeur)", "missing “:” (name: value)"),
            );
        };
        let k = k.trim();
        if k.is_empty() || k.contains(' ') {
            return err(n, crate::t!("nom invalide « {k} »", "invalid name “{k}”"));
        }
        match prev {
            None if indent > 0 => {
                return err(
                    n,
                    crate::t!("indentation inattendue", "unexpected indentation"),
                )
            }
            Some((pi, true)) if indent > pi => {
                return err(
                    n,
                    crate::t!(
                        "une valeur ne peut pas contenir d'autres valeurs",
                        "a value can't contain other values"
                    ),
                );
            }
            Some((pi, false)) if indent > pi => {
                // first child of the previous section: it is not a leaf any more
                if indents.last() == Some(&pi) && out.last().is_some_and(|e| e.value.is_empty()) {
                    out.pop();
                    indents.pop();
                }
            }
            _ => {}
        }
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            stack.pop();
        }
        if let Some((i, _)) = stack.last() {
            if indent <= *i {
                return err(
                    n,
                    crate::t!("indentation incohérente", "inconsistent indentation"),
                );
            }
        }
        let mut path: String = stack.iter().map(|(_, s)| format!("{s}/")).collect();
        path.push_str(k);
        let v = unquote(v.trim());
        if out.iter().any(|e| e.path == path) {
            return err(n, crate::t!("« {path} » en double", "“{path}” twice"));
        }
        let is_value = !v.is_empty();
        if !is_value {
            stack.push((indent, k.to_string()));
        }
        out.push(Entry {
            path,
            value: v,
            line: n,
        });
        indents.push(indent);
        prev = Some((indent, is_value));
    }
    Ok(out)
}

fn strip_comment(l: &str) -> &str {
    let mut q = false;
    for (i, c) in l.char_indices() {
        match c {
            '"' | '\'' => q = !q,
            '#' if !q && (i == 0 || l[..i].ends_with(' ')) => return &l[..i],
            _ => {}
        }
    }
    l
}

fn unquote(v: &str) -> String {
    let b = v.as_bytes();
    if b.len() >= 2 && (b[0] == b'"' || b[0] == b'\'') && b[b.len() - 1] == b[0] {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

/// Writes entries back as YAML (2 spaces per level), sections in their order.
pub fn render(entries: &[Entry]) -> String {
    let mut out = String::new();
    let mut open: Vec<&str> = Vec::new();
    for e in entries {
        let parts: Vec<&str> = e.path.split('/').collect();
        let (dirs, name) = parts.split_at(parts.len() - 1);
        let common = open.iter().zip(dirs).take_while(|(a, b)| a == b).count();
        open.truncate(common);
        for d in &dirs[common..] {
            if open.is_empty() && !out.is_empty() {
                out.push('\n');
            }
            out += &format!("{}{d}:\n", "  ".repeat(open.len()));
            open.push(d);
        }
        if e.value.is_empty() {
            out += &format!("{}{}:\n", "  ".repeat(open.len()), name[0]);
        } else {
            out += &format!("{}{}: {}\n", "  ".repeat(open.len()), name[0], e.value);
        }
    }
    out
}

/// What the editor changed compared with the configuration read from the board.
#[derive(Debug, Default, PartialEq)]
pub struct Diff {
    /// Values to send (`$/path=value`).
    pub changed: Vec<(String, String)>,
    /// Paths that are not in the board configuration (unknown field or typo).
    pub unknown: Vec<String>,
    /// Paths of the board configuration missing from the text (can't be removed this way).
    pub missing: Vec<String>,
}

pub fn diff(board: &[Entry], edited: &[Entry]) -> Diff {
    let mut d = Diff::default();
    for e in edited {
        match board.iter().find(|b| b.path.eq_ignore_ascii_case(&e.path)) {
            Some(b) if b.value != e.value => d.changed.push((b.path.clone(), e.value.clone())),
            Some(_) => {}
            None => d.unknown.push(e.path.clone()),
        }
    }
    for b in board {
        // a section that disappears with its values counts once per value
        if !b.value.is_empty() && !edited.iter().any(|e| e.path.eq_ignore_ascii_case(&b.path)) {
            d.missing.push(b.path.clone());
        }
    }
    d
}

/// Command that changes one value on the board.
pub fn set_command(path: &str, value: &str) -> String {
    format!("$/{path}={value}")
}

/// Kinematics of the YAML as numbered GRBL settings, for the analysis, the travel
/// and the calibration: steps/mm ($100), max rate ($110), acceleration ($120), travel ($130);
/// and whether the machine can home ($22): an axis with a homing cycle from 1.
pub fn as_grbl_settings(entries: &[Entry]) -> Vec<(u32, f64)> {
    let mut v = Vec::new();
    for (i, ax) in ["x", "y", "z", "a", "b", "c"].iter().enumerate() {
        for (base, key) in [
            (100, "steps_per_mm"),
            (110, "max_rate_mm_per_min"),
            (120, "acceleration_mm_per_sec2"),
            (130, "max_travel_mm"),
        ] {
            let path = format!("axes/{ax}/{key}");
            if let Some(x) = entries
                .iter()
                .find(|e| e.path.eq_ignore_ascii_case(&path))
                .and_then(|e| e.value.parse::<f64>().ok())
            {
                v.push((base + i as u32, x));
            }
        }
    }
    let cycles: Vec<&str> = entries
        .iter()
        .filter(|e| e.path.starts_with("axes/") && e.path.ends_with("/homing/cycle"))
        .map(|e| e.value.as_str())
        .collect();
    let homing = entries.iter().any(|e| e.path.contains("/homing"));
    // a homing section without its cycle says nothing: left unknown, the strict case
    if cycles.iter().any(|c| c.parse::<i32>().is_ok_and(|c| c > 0)) {
        v.push((22, 1.0));
    } else if v.iter().any(|(n, _)| *n == 100) && homing == !cycles.is_empty() {
        v.push((22, 0.0));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const SAMPLE: &str = "board: Simulation
name: VANADIUM sim

stepping:
  engine: RMT
  idle_ms: 255

axes:
  shared_stepper_disable_pin: NO_PIN
  x:
    steps_per_mm: 80.000
    max_rate_mm_per_min: 5000.000
    acceleration_mm_per_sec2: 100.000
    max_travel_mm: 300.000
    homing:
      cycle: 2
      mpos_mm: 0.000
  z:
    steps_per_mm: 400.000 # lead screw
    max_rate_mm_per_min: 1000.000
probe:
";

    #[test]
    fn lecture_valide() {
        let e = parse(SAMPLE).unwrap();
        let get = |p: &str| e.iter().find(|x| x.path == p).map(|x| x.value.as_str());
        assert_eq!(get("board"), Some("Simulation"));
        assert_eq!(get("name"), Some("VANADIUM sim"));
        assert_eq!(get("axes/x/steps_per_mm"), Some("80.000"));
        assert_eq!(get("axes/x/homing/cycle"), Some("2"));
        assert_eq!(
            get("axes/z/steps_per_mm"),
            Some("400.000"),
            "comment removed"
        );
        assert_eq!(get("axes/shared_stepper_disable_pin"), Some("NO_PIN"));
        // empty section kept, sections with children are not entries
        assert_eq!(get("probe"), Some(""));
        assert_eq!(get("axes"), None);
        assert_eq!(get("axes/x"), None);
        // written back and read again: same values
        assert_eq!(
            parse(&render(&e))
                .unwrap()
                .iter()
                .map(|x| (&x.path, &x.value))
                .collect::<Vec<_>>(),
            e.iter().map(|x| (&x.path, &x.value)).collect::<Vec<_>>()
        );
        let g = as_grbl_settings(&e);
        assert!(
            g.contains(&(100, 80.0))
                && g.contains(&(110, 5000.0))
                && g.contains(&(120, 100.0))
                && g.contains(&(130, 300.0))
                && g.contains(&(102, 400.0))
                && g.contains(&(22, 1.0))
        );
        let s22 = |t: &str| {
            let g = as_grbl_settings(&parse(t).unwrap());
            g.iter().find(|x| x.0 == 22).map(|x| x.1)
        };
        assert_eq!(s22(&SAMPLE.replace("cycle: 2", "cycle: 0")), Some(0.0));
        assert_eq!(s22("axes:\n  x:\n    steps_per_mm: 80\n"), Some(0.0));
        assert_eq!(s22(&SAMPLE.replace("      cycle: 2\n", "")), None);
    }

    #[test]
    fn erreurs_avec_ligne() {
        assert_eq!(parse("axes:\n  x\n").unwrap_err().line, 1);
        assert_eq!(parse("a: 1\n\tb: 2\n").unwrap_err().line, 1);
        assert_eq!(parse("pins:\n  - 1\n").unwrap_err().line, 1);
        assert_eq!(parse("a: 1\na: 2\n").unwrap_err().line, 1);
        assert!(parse("  a: 1\n").is_err());
    }

    #[test]
    fn differences_champ_inconnu_incomplet() {
        let board = parse(SAMPLE).unwrap();
        // one value changed
        let t = SAMPLE.replace("steps_per_mm: 80.000", "steps_per_mm: 81.5");
        let d = diff(&board, &parse(&t).unwrap());
        assert_eq!(
            d.changed,
            vec![("axes/x/steps_per_mm".to_string(), "81.5".to_string())]
        );
        assert!(d.unknown.is_empty() && d.missing.is_empty());
        assert_eq!(
            set_command(&d.changed[0].0, &d.changed[0].1),
            "$/axes/x/steps_per_mm=81.5"
        );
        // unknown field (typo)
        let t = SAMPLE.replace("idle_ms: 255", "idle_ms: 255\n  idel_ms: 10");
        assert_eq!(
            diff(&board, &parse(&t).unwrap()).unknown,
            vec!["stepping/idel_ms"]
        );
        // incomplete: a value removed
        let t = SAMPLE.replace("    max_travel_mm: 300.000\n", "");
        assert_eq!(
            diff(&board, &parse(&t).unwrap()).missing,
            vec!["axes/x/max_travel_mm"]
        );
    }
}
