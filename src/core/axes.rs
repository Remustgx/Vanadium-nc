//! Axes of the machine: X, Y, Z (linear) always, A, B, C (rotary around
//! X, Y, Z) when the controller has them. Read from `Capabilities`
//! (`[AXS:n:letters]`, `[OPT:...,n,...]`), never hard-coded.
//!
//! XYZ keep their own `[f64; 3]` everywhere (analysis, preview, VPS);
//! A, B, C live next to them in a second `[f64; 3]` (index 0 = A).

use super::caps::Capabilities;

/// All the axes VANADIUM knows, in report order.
pub const LETTERS: [char; 6] = ['X', 'Y', 'Z', 'A', 'B', 'C'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// mm or inch.
    Linear,
    /// Degrees, never converted with G20.
    Rotary,
}

/// One axis present on the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    pub letter: char,
    /// 0..6 in `LETTERS` (3 = A).
    pub id: usize,
    pub kind: Kind,
}

impl Axis {
    pub fn rotary(&self) -> bool {
        self.kind == Kind::Rotary
    }
    /// Index in the A/B/C array (None for X, Y, Z).
    pub fn rot(&self) -> Option<usize> {
        self.id.checked_sub(3)
    }
}

pub fn axis(id: usize) -> Axis {
    Axis {
        letter: LETTERS[id],
        id,
        kind: if id < 3 { Kind::Linear } else { Kind::Rotary },
    }
}

/// Index 0..6 of an axis letter.
pub fn id_of(c: char) -> Option<usize> {
    LETTERS.iter().position(|l| *l == c.to_ascii_uppercase())
}

/// Columns of a position report (`MPos:`, `[G54:...]`) → axis.
/// `None` = second motor of an axis already seen (grbl-Mega-5X `XYZXY`)
/// or an unknown letter: the value is ignored.
#[derive(Clone, Debug, PartialEq)]
pub struct AxisMap {
    cols: Vec<Option<usize>>,
}

impl Default for AxisMap {
    fn default() -> Self {
        Self {
            cols: vec![Some(0), Some(1), Some(2)],
        }
    }
}

impl AxisMap {
    pub fn from_letters(letters: &str) -> Self {
        let mut seen = [false; 6];
        let cols = letters
            .chars()
            .map(|c| match id_of(c) {
                Some(i) if !seen[i] => {
                    seen[i] = true;
                    Some(i)
                }
                _ => None,
            })
            .collect();
        Self { cols }
    }

    /// Report values → (X Y Z, A B C). `None` if X, Y or Z is missing.
    pub fn split(&self, vals: &[f64]) -> Option<([f64; 3], [f64; 3])> {
        if vals.len() < 3 {
            return None;
        }
        let (mut l, mut r) = ([0.0; 3], [0.0; 3]);
        // the first three columns are X, Y, Z on every GRBL
        l.copy_from_slice(&vals[..3]);
        for (k, v) in vals.iter().enumerate().skip(3) {
            if let Some(Some(i)) = self.cols.get(k) {
                if *i >= 3 {
                    r[i - 3] = *v;
                }
            }
        }
        Some((l, r))
    }
}

/// Values of a report field: "1.0,2.0,3.0,90.0".
pub fn parse_n(v: &str) -> Vec<f64> {
    v.split(',').map_while(|s| s.trim().parse().ok()).collect()
}

impl Capabilities {
    /// Axes present, X Y Z first then A B C (2nd motors are not axes).
    pub fn axis_list(&self) -> Vec<Axis> {
        let mut ids: Vec<usize> = vec![0, 1, 2];
        for c in self.axis_letters.chars() {
            if let Some(i) = id_of(c).filter(|i| *i >= 3 && !ids.contains(i)) {
                ids.push(i);
            }
        }
        ids.sort_unstable();
        ids.into_iter().map(axis).collect()
    }

    /// Rotary axes present: [A, B, C].
    pub fn rotary(&self) -> [bool; 3] {
        let mut r = [false; 3];
        for a in self.axis_list() {
            if let Some(k) = a.rot() {
                r[k] = true;
            }
        }
        r
    }

    pub fn has_axis(&self, c: char) -> bool {
        id_of(c).is_some_and(|i| i < 3 || self.rotary()[i - 3])
    }

    pub fn axis_map(&self) -> AxisMap {
        AxisMap::from_letters(&self.axis_letters)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(l: &[&str]) -> Capabilities {
        Capabilities::from_lines(l.iter().copied())
    }

    #[test]
    fn detection_3_4_5_6() {
        let list = |c: &Capabilities| c.axis_list().iter().map(|a| a.letter).collect::<String>();
        assert_eq!(list(&Capabilities::default()), "XYZ");
        assert_eq!(
            list(&caps(&[
                "[OPT:VNMSL,35,1024,4,0]",
                "[AXS:4:XYZA]",
                "[FIRMWARE:grblHAL]"
            ])),
            "XYZA"
        );
        assert_eq!(
            list(&caps(&[
                "[OPT:VNMSL,35,1024,5,0]",
                "[AXS:5:XYZAC]",
                "[FIRMWARE:grblHAL]"
            ])),
            "XYZAC"
        );
        assert_eq!(
            list(&caps(&[
                "[OPT:VNMSL,35,1024,6,0]",
                "[AXS:6:XYZABC]",
                "[FIRMWARE:grblHAL]"
            ])),
            "XYZABC"
        );
        // 4 axes announced without letters: A
        assert_eq!(
            list(&caps(&["[OPT:VNMSL,35,1024,4,0]", "[FIRMWARE:grblHAL]"])),
            "XYZA"
        );
        // grbl-Mega-5X of an MPCNC: X and Y doubled = 3 axes
        let m = caps(&[
            "[VER:1.1l.20190605:]",
            "[AXS:5:XYZXY]",
            "[OPT:VNM,35,255,48]",
        ]);
        assert_eq!(list(&m), "XYZ");
        assert_eq!(m.rotary(), [false; 3]);
        assert!(m.has_axis('Z') && !m.has_axis('A'));
    }

    #[test]
    fn report_columns() {
        let m = AxisMap::from_letters("XYZXY");
        assert_eq!(
            m.split(&[1.0, 2.0, 3.0, 1.0, 2.0]),
            Some(([1.0, 2.0, 3.0], [0.0; 3]))
        );
        let c = AxisMap::from_letters("XYZAC");
        assert_eq!(
            c.split(&[1.0, 2.0, 3.0, 90.0, 45.0]),
            Some(([1.0, 2.0, 3.0], [90.0, 0.0, 45.0]))
        );
        // more values than letters: ignored
        assert_eq!(
            AxisMap::default().split(&[1.0, 2.0, 3.0, 4.0]),
            Some(([1.0, 2.0, 3.0], [0.0; 3]))
        );
        assert_eq!(AxisMap::default().split(&[1.0, 2.0]), None);
        assert_eq!(parse_n("1.5,-2,3,90.000"), vec![1.5, -2.0, 3.0, 90.0]);
    }
}
