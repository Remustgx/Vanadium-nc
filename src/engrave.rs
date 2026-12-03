//! Engraving `G47` like a Haas (#26): `G47 P0 (TEXT) X Y I J R Z F E`, or
//! `G47 P1 (####)` for the serial number. The text is developed into G0 / G1
//! strokes with a single-stroke font (Hershey Simplex), in program units.
//!
//! The Hershey Fonts were originally created by Dr. A. V. Hershey while working
//! at the U. S. National Bureau of Standards. The format of the Font data in this
//! distribution was originally created by James Hurt, Cognition, Inc., 900
//! Technology Park Drive, Billerica, MA 01821.

use crate::core::cycles::num;
use crate::gcode;

/// Letter height of the font (capitals), in font units.
const CAP: f64 = 21.0;

/// Advance and strokes of a character (font units, baseline 0).
pub fn glyph(c: char) -> Option<(f64, Vec<Vec<[f64; 2]>>)> {
    let i = (c as u32).checked_sub(32).filter(|i| *i < 95)? as usize;
    let (adv, s) = GLYPHS[i];
    let strokes = s
        .split('|')
        .filter(|st| !st.is_empty())
        .map(|st| {
            st.split(' ')
                .filter_map(|p| {
                    let (x, y) = p.split_once(',')?;
                    Some([x.parse().ok()?, y.parse().ok()?])
                })
                .collect()
        })
        .collect();
    Some((adv as f64, strokes))
}

/// First character that the font cannot engrave.
pub fn bad_char(text: &str) -> Option<char> {
    text.chars().find(|c| glyph(*c).is_none())
}

/// Width of the text (sum of the character cells) for letters `height` high.
pub fn width(text: &str, height: f64) -> f64 {
    text.chars().filter_map(glyph).map(|g| g.0).sum::<f64>() * height / CAP
}

/// Serial number with at least `digits` digits (zeros in front).
pub fn serial_text(digits: usize, n: u32) -> String {
    format!("{n:0digits$}")
}

/// Strokes of the text in work coordinates: cell corner at (x, y), turned by `angle`° around it.
pub fn strokes(text: &str, x: f64, y: f64, angle: f64, height: f64) -> Vec<Vec<[f64; 2]>> {
    let k = height / CAP;
    let (s, c) = angle.to_radians().sin_cos();
    let mut pen = 0.0;
    let mut out = Vec::new();
    for ch in text.chars() {
        let Some((adv, st)) = glyph(ch) else { continue };
        for stroke in st {
            out.push(
                stroke
                    .iter()
                    .map(|p| {
                        let (u, v) = ((pen + p[0]) * k, p[1] * k);
                        [x + u * c - v * s, y + u * s + v * c]
                    })
                    .collect(),
            );
        }
        pen += adv;
    }
    out
}

/// Program state at the G47 line (program units).
#[derive(Clone, Copy, Debug, Default)]
pub struct Ctx {
    /// Next serial number (`G47 P1`).
    pub serial: u32,
    /// Modal feed of the program.
    pub feed: Option<f64>,
    /// G20.
    pub inch: bool,
    /// G91: put back at the end.
    pub g91: bool,
    /// Modal motion before the G47 (code × 10: 0, 10, 20, 30), put back at the end.
    pub motion: i32,
    /// Current Z (work), if known.
    pub z: Option<f64>,
}

/// A developed G47 line.
#[derive(Debug, PartialEq)]
pub struct Dev {
    /// Text engraved (P1: the serial number).
    pub text: String,
    pub lines: Vec<String>,
    /// Indexes of the lines after which SINGLE BLOCK stops (end of each stroke).
    pub stops: Vec<usize>,
    /// `G47 P1`: the serial number was used.
    pub serial: bool,
}

/// Develops a cleaned G47 line. Values in program units (`inch`: G20); `feed` = modal
/// feed of the program, `g91`: the program is in G91 (put back at the end).
/// X Y Z R are absolute (work coordinates), even in G91.
pub fn develop(cl: &str, ctx: &Ctx) -> Result<Dev, String> {
    let Ctx {
        serial,
        feed,
        inch,
        g91,
        motion,
        z: z_now,
    } = *ctx;
    let toks = gcode::tokens(cl);
    let w: Vec<(char, f64)> = toks.iter().map(|(c, v, _, _)| (*c, *v)).collect();
    let get = |c: char| w.iter().find(|(l, _)| *l == c).map(|(_, v)| *v);
    // nothing else may ride on the G47 line: it would not be sent
    for (c, v) in &w {
        let g47 = *c == 'G' && (v * 10.0).round() as i32 == 470;
        if !g47 && !matches!(c, 'N' | 'P' | 'I' | 'J' | 'R' | 'Z' | 'F' | 'E' | 'X' | 'Y') {
            let word = format!("{c}{}", num(*v, 4));
            return Err(t!(
                "G47 : {word} à mettre sur sa propre ligne, avant ou après le G47",
                "G47: put {word} on its own line, before or after the G47"
            ));
        }
    }
    // the text: the parentheses after G47 (a comment may come before it)
    let after = toks
        .iter()
        .find(|(c, v, _, _)| *c == 'G' && (v * 10.0).round() as i32 == 470)
        .map_or(0, |t| t.3);
    let text = cl[after..]
        .find('(')
        .map(|a| a + after)
        .and_then(|a| {
            cl[a + 1..]
                .find(')')
                .map(|b| cl[a + 1..a + 1 + b].to_string())
        })
        .unwrap_or_default();
    let p1 = match get('P').map(|v| v.round() as i32) {
        None | Some(0) => false,
        Some(1) => true,
        Some(p) => {
            return Err(t!(
                "G47 P{p} : P0 (texte) ou P1 (numéro de série) seulement",
                "G47 P{p}: P0 (text) or P1 (serial number) only"
            ))
        }
    };
    let text = if p1 {
        let n = text.chars().filter(|c| *c == '#').count();
        if n == 0 {
            return Err(t!(
                "G47 P1 sans texte (####) : un # par chiffre",
                "G47 P1 without text (####): one # per digit"
            ));
        }
        serial_text(n, serial)
    } else {
        text
    };
    if text.is_empty() {
        return Err(t!(
            "G47 sans texte : le texte va entre parenthèses, G47 P0 (TEXTE)",
            "G47 without text: the text goes in parentheses, G47 P0 (TEXT)"
        ));
    }
    if let Some(c) = bad_char(&text) {
        return Err(t!(
            "G47 : caractère « {c} » non gravable (pas d'accents)",
            "G47: character “{c}” can't be engraved (no accents)"
        ));
    }
    let need = |c: char| {
        get(c).ok_or_else(|| {
            t!(
                "G47 sans {c} : X Y R Z obligatoires",
                "G47 without {c}: X Y R Z required"
            )
        })
    };
    let (x, y, r, z) = (need('X')?, need('Y')?, need('R')?, need('Z')?);
    let height = get('J').unwrap_or(1.0);
    if height <= 0.0 {
        return Err(t!(
            "G47 : hauteur J doit être plus grande que 0",
            "G47: height J must be greater than 0"
        ));
    }
    if z >= r {
        return Err(t!(
            "G47 : Z{} au-dessus du plan de retour R{}",
            "G47: Z{} above the return plane R{}",
            num(z, 4),
            num(r, 4)
        ));
    }
    let f = get('F')
        .or(feed)
        .ok_or_else(|| t!("G47 sans avance F", "G47 without feed F"))?;
    let e = get('E').unwrap_or(f);
    let d = if inch { 4 } else { 3 };
    let n = |v: f64| num(v, d);
    let rz = format!("G0Z{}", n(r));
    let mut lines = vec![];
    let mut stops = Vec::new();
    // above R: X Y first at the current height, then down to R; otherwise (or unknown) up to R first
    let xy_first = z_now.is_some_and(|zn| zn > r + 1e-9);
    if !xy_first {
        lines.push(format!("G90{rz}"));
    }
    for st in strokes(&text, x, y, get('I').unwrap_or(0.0), height) {
        let xy = format!("G0X{}Y{}", n(st[0][0]), n(st[0][1]));
        if lines.is_empty() {
            lines.push(format!("G90{xy}"));
            lines.push(rz.clone());
        } else {
            lines.push(xy);
        }
        lines.push(format!("G1Z{}F{}", n(z), num(e, 3)));
        for (i, p) in st.iter().enumerate().skip(1) {
            let fw = if i == 1 {
                format!("F{}", num(f, 3))
            } else {
                String::new()
            };
            lines.push(format!("G1X{}Y{}{fw}", n(p[0]), n(p[1])));
        }
        stops.push(lines.len());
        lines.push(rz.clone());
    }
    // G47 is not modal: the program's G1, F and G91 are back afterwards
    let mut tail = String::new();
    if motion == 10 {
        tail += "G1";
    }
    if let Some(pf) = feed.filter(|pf| (pf - f).abs() > 1e-9) {
        tail += &format!("F{}", num(pf, 3));
    }
    if g91 {
        tail += "G91";
    }
    if !tail.is_empty() {
        lines.push(tail);
    }
    if let Some(s) = stops.last_mut() {
        *s = lines.len() - 1;
    }
    Ok(Dev {
        text,
        lines,
        stops,
        serial: p1,
    })
}

/// ASCII 32 to 126: (advance, strokes). Points as x,y in font units (cap height 21,
/// baseline 0), strokes separated by `|`.
static GLYPHS: [(u8, &str); 95] = [
    (12, ""), // ' '
    (10, "7,21 7,7|7,2 6,1 7,0 8,1 7,2"), // '!'
    (16, "4,21 4,14|12,21 12,14"), // '"'
    (21, "11,25 4,-7|17,25 10,-7|4,12 18,12|3,6 17,6"), // '#'
    (20, "8,25 8,-4|12,25 12,-4|17,18 15,20 12,21 8,21 5,20 3,18 3,16 4,14 5,13 7,12 13,10 15,9 16,8 17,6 17,3 15,1 12,0 8,0 5,1 3,3"), // '$'
    (24, "21,21 3,0|8,21 10,19 10,17 9,15 7,14 5,14 3,16 3,18 4,20 6,21 8,21 10,20 13,19 16,19 19,20 21,21|17,7 15,6 14,4 14,2 16,0 18,0 20,1 21,3 21,5 19,7 17,7"), // '%'
    (26, "23,12 23,13 22,14 21,14 20,13 19,11 17,6 15,3 13,1 11,0 7,0 5,1 4,2 3,4 3,6 4,8 5,9 12,13 13,14 14,16 14,18 13,20 11,21 9,20 8,18 8,16 9,13 11,10 16,3 18,1 20,0 22,0 23,1 23,2"), // '&'
    (10, "5,19 4,20 5,21 6,20 6,18 5,16 4,15"), // "'"
    (14, "11,25 9,23 7,20 5,16 4,11 4,7 5,2 7,-2 9,-5 11,-7"), // '('
    (14, "3,25 5,23 7,20 9,16 10,11 10,7 9,2 7,-2 5,-5 3,-7"), // ')'
    (16, "8,15 8,3|3,12 13,6|13,12 3,6"), // '*'
    (26, "13,18 13,0|4,9 22,9"), // '+'
    (8, "5,4 4,3 3,4 4,5 5,4 5,2 3,0"), // ','
    (26, "4,9 22,9"), // '-'
    (8, "4,5 3,4 4,3 5,4 4,5"), // '.'
    (22, "20,25 2,-7"), // '/'
    (20, "9,21 6,20 4,17 3,12 3,9 4,4 6,1 9,0 11,0 14,1 16,4 17,9 17,12 16,17 14,20 11,21 9,21"), // '0'
    (20, "6,17 8,18 11,21 11,0"), // '1'
    (20, "4,16 4,17 5,19 6,20 8,21 12,21 14,20 15,19 16,17 16,15 15,13 13,10 3,0 17,0"), // '2'
    (20, "5,21 16,21 10,13 13,13 15,12 16,11 17,8 17,6 16,3 14,1 11,0 8,0 5,1 4,2 3,4"), // '3'
    (20, "13,21 3,7 18,7|13,21 13,0"), // '4'
    (20, "15,21 5,21 4,12 5,13 8,14 11,14 14,13 16,11 17,8 17,6 16,3 14,1 11,0 8,0 5,1 4,2 3,4"), // '5'
    (20, "16,18 15,20 12,21 10,21 7,20 5,17 4,12 4,7 5,3 7,1 10,0 11,0 14,1 16,3 17,6 17,7 16,10 14,12 11,13 10,13 7,12 5,10 4,7"), // '6'
    (20, "17,21 7,0|3,21 17,21"), // '7'
    (20, "8,21 5,20 4,18 4,16 5,14 7,13 11,12 14,11 16,9 17,7 17,4 16,2 15,1 12,0 8,0 5,1 4,2 3,4 3,7 4,9 6,11 9,12 13,13 15,14 16,16 16,18 15,20 12,21 8,21"), // '8'
    (20, "16,14 15,11 13,9 10,8 9,8 6,9 4,11 3,14 3,15 4,18 6,20 9,21 10,21 13,20 15,18 16,14 16,9 15,4 13,1 10,0 8,0 5,1 4,3"), // '9'
    (8, "4,12 3,11 4,10 5,11 4,12|4,5 3,4 4,3 5,4 4,5"), // ':'
    (8, "4,12 3,11 4,10 5,11 4,12|5,4 4,3 3,4 4,5 5,4 5,2 3,0"), // ';'
    (24, "20,18 4,9 20,0"), // '<'
    (26, "4,12 22,12|4,6 22,6"), // '='
    (24, "4,18 20,9 4,0"), // '>'
    (18, "3,16 3,17 4,19 5,20 7,21 11,21 13,20 14,19 15,17 15,15 14,13 13,12 9,10 9,7|9,2 8,1 9,0 10,1 9,2"), // '?'
    (27, "18,13 17,15 15,16 12,16 10,15 9,14 8,11 8,8 9,6 11,5 14,5 16,6 17,8|12,16 10,14 9,11 9,8 10,6 11,5|18,16 17,8 17,6 19,5 21,5 23,7 24,10 24,12 23,15 22,17 20,19 18,20 15,21 12,21 9,20 7,19 5,17 4,15 3,12 3,9 4,6 5,4 7,2 9,1 12,0 15,0 18,1 20,2 21,3|19,16 18,8 18,6 19,5"), // '@'
    (18, "9,21 1,0|9,21 17,0|4,7 14,7"), // 'A'
    (21, "4,21 4,0|4,21 13,21 16,20 17,19 18,17 18,15 17,13 16,12 13,11|4,11 13,11 16,10 17,9 18,7 18,4 17,2 16,1 13,0 4,0"), // 'B'
    (21, "18,16 17,18 15,20 13,21 9,21 7,20 5,18 4,16 3,13 3,8 4,5 5,3 7,1 9,0 13,0 15,1 17,3 18,5"), // 'C'
    (21, "4,21 4,0|4,21 11,21 14,20 16,18 17,16 18,13 18,8 17,5 16,3 14,1 11,0 4,0"), // 'D'
    (19, "4,21 4,0|4,21 17,21|4,11 12,11|4,0 17,0"), // 'E'
    (18, "4,21 4,0|4,21 17,21|4,11 12,11"), // 'F'
    (21, "18,16 17,18 15,20 13,21 9,21 7,20 5,18 4,16 3,13 3,8 4,5 5,3 7,1 9,0 13,0 15,1 17,3 18,5 18,8|13,8 18,8"), // 'G'
    (22, "4,21 4,0|18,21 18,0|4,11 18,11"), // 'H'
    (8, "4,21 4,0"), // 'I'
    (16, "12,21 12,5 11,2 10,1 8,0 6,0 4,1 3,2 2,5 2,7"), // 'J'
    (21, "4,21 4,0|18,21 4,7|9,12 18,0"), // 'K'
    (17, "4,21 4,0|4,0 16,0"), // 'L'
    (24, "4,21 4,0|4,21 12,0|20,21 12,0|20,21 20,0"), // 'M'
    (22, "4,21 4,0|4,21 18,0|18,21 18,0"), // 'N'
    (22, "9,21 7,20 5,18 4,16 3,13 3,8 4,5 5,3 7,1 9,0 13,0 15,1 17,3 18,5 19,8 19,13 18,16 17,18 15,20 13,21 9,21"), // 'O'
    (21, "4,21 4,0|4,21 13,21 16,20 17,19 18,17 18,14 17,12 16,11 13,10 4,10"), // 'P'
    (22, "9,21 7,20 5,18 4,16 3,13 3,8 4,5 5,3 7,1 9,0 13,0 15,1 17,3 18,5 19,8 19,13 18,16 17,18 15,20 13,21 9,21|12,4 18,-2"), // 'Q'
    (21, "4,21 4,0|4,21 13,21 16,20 17,19 18,17 18,15 17,13 16,12 13,11 4,11|11,11 18,0"), // 'R'
    (20, "17,18 15,20 12,21 8,21 5,20 3,18 3,16 4,14 5,13 7,12 13,10 15,9 16,8 17,6 17,3 15,1 12,0 8,0 5,1 3,3"), // 'S'
    (16, "8,21 8,0|1,21 15,21"), // 'T'
    (22, "4,21 4,6 5,3 7,1 10,0 12,0 15,1 17,3 18,6 18,21"), // 'U'
    (18, "1,21 9,0|17,21 9,0"), // 'V'
    (24, "2,21 7,0|12,21 7,0|12,21 17,0|22,21 17,0"), // 'W'
    (20, "3,21 17,0|17,21 3,0"), // 'X'
    (18, "1,21 9,11 9,0|17,21 9,11"), // 'Y'
    (20, "17,21 3,0|3,21 17,21|3,0 17,0"), // 'Z'
    (14, "4,25 4,-7|5,25 5,-7|4,25 11,25|4,-7 11,-7"), // '['
    (14, "0,21 14,-3"), // '\\'
    (14, "9,25 9,-7|10,25 10,-7|3,25 10,25|3,-7 10,-7"), // ']'
    (16, "8,23 0,9|8,23 16,9"), // '^'
    (18, "0,-7 18,-7"), // '_'
    (8, "5,16 3,14 3,12 4,11 5,12 4,13 3,12"), // '`'
    (19, "15,14 15,0|15,11 13,13 11,14 8,14 6,13 4,11 3,8 3,6 4,3 6,1 8,0 11,0 13,1 15,3"), // 'a'
    (19, "4,21 4,0|4,11 6,13 8,14 11,14 13,13 15,11 16,8 16,6 15,3 13,1 11,0 8,0 6,1 4,3"), // 'b'
    (18, "15,11 13,13 11,14 8,14 6,13 4,11 3,8 3,6 4,3 6,1 8,0 11,0 13,1 15,3"), // 'c'
    (19, "15,21 15,0|15,11 13,13 11,14 8,14 6,13 4,11 3,8 3,6 4,3 6,1 8,0 11,0 13,1 15,3"), // 'd'
    (18, "3,8 15,8 15,10 14,12 13,13 11,14 8,14 6,13 4,11 3,8 3,6 4,3 6,1 8,0 11,0 13,1 15,3"), // 'e'
    (12, "10,21 8,21 6,20 5,17 5,0|2,14 9,14"), // 'f'
    (19, "15,14 15,-2 14,-5 13,-6 11,-7 8,-7 6,-6|15,11 13,13 11,14 8,14 6,13 4,11 3,8 3,6 4,3 6,1 8,0 11,0 13,1 15,3"), // 'g'
    (19, "4,21 4,0|4,10 7,13 9,14 12,14 14,13 15,10 15,0"), // 'h'
    (8, "3,21 4,20 5,21 4,22 3,21|4,14 4,0"), // 'i'
    (10, "5,21 6,20 7,21 6,22 5,21|6,14 6,-3 5,-6 3,-7 1,-7"), // 'j'
    (17, "4,21 4,0|14,14 4,4|8,8 15,0"), // 'k'
    (8, "4,21 4,0"), // 'l'
    (30, "4,14 4,0|4,10 7,13 9,14 12,14 14,13 15,10 15,0|15,10 18,13 20,14 23,14 25,13 26,10 26,0"), // 'm'
    (19, "4,14 4,0|4,10 7,13 9,14 12,14 14,13 15,10 15,0"), // 'n'
    (19, "8,14 6,13 4,11 3,8 3,6 4,3 6,1 8,0 11,0 13,1 15,3 16,6 16,8 15,11 13,13 11,14 8,14"), // 'o'
    (19, "4,14 4,-7|4,11 6,13 8,14 11,14 13,13 15,11 16,8 16,6 15,3 13,1 11,0 8,0 6,1 4,3"), // 'p'
    (19, "15,14 15,-7|15,11 13,13 11,14 8,14 6,13 4,11 3,8 3,6 4,3 6,1 8,0 11,0 13,1 15,3"), // 'q'
    (13, "4,14 4,0|4,8 5,11 7,13 9,14 12,14"), // 'r'
    (17, "14,11 13,13 10,14 7,14 4,13 3,11 4,9 6,8 11,7 13,6 14,4 14,3 13,1 10,0 7,0 4,1 3,3"), // 's'
    (12, "5,21 5,4 6,1 8,0 10,0|2,14 9,14"), // 't'
    (19, "4,14 4,4 5,1 7,0 10,0 12,1 15,4|15,14 15,0"), // 'u'
    (16, "2,14 8,0|14,14 8,0"), // 'v'
    (22, "3,14 7,0|11,14 7,0|11,14 15,0|19,14 15,0"), // 'w'
    (17, "3,14 14,0|14,14 3,0"), // 'x'
    (16, "2,14 8,0|14,14 8,0 6,-4 4,-6 2,-7 1,-7"), // 'y'
    (17, "14,14 3,0|3,14 14,14|3,0 14,0"), // 'z'
    (14, "9,25 7,24 6,23 5,21 5,19 6,17 7,16 8,14 8,12 6,10|7,24 6,22 6,20 7,18 8,17 9,15 9,13 8,11 4,9 8,7 9,5 9,3 8,1 7,0 6,-2 6,-4 7,-6|6,8 8,6 8,4 7,2 6,1 5,-1 5,-3 6,-5 7,-6 9,-7"), // '{'
    (8, "4,25 4,-7"), // '|'
    (14, "5,25 7,24 8,23 9,21 9,19 8,17 7,16 6,14 6,12 8,10|7,24 8,22 8,20 7,18 6,17 5,15 5,13 6,11 10,9 6,7 5,5 5,3 6,1 7,0 8,-2 8,-4 7,-6|8,8 6,6 6,4 7,2 8,1 9,-1 9,-3 8,-5 7,-6 5,-7"), // '}'
    (24, "3,6 3,8 4,11 6,12 8,12 10,11 14,8 16,7 18,7 20,8 21,10|3,8 4,10 6,11 8,11 10,10 14,7 16,6 18,6 20,7 21,10 21,12"), // '~'
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texte_et_serie() {
        let d = develop(
            "G47P0(Hello 5%)X0Y0J5R2Z-0.2F300E100",
            &Ctx {
                serial: 7,
                feed: None,
                inch: false,
                g91: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!d.serial);
        assert_eq!(d.text, "Hello 5%");
        let d = develop(
            "G47P1(####)X0Y0J5R2Z-0.2F300",
            &Ctx {
                serial: 42,
                feed: None,
                inch: false,
                g91: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(d.serial);
        assert_eq!(d.text, "0042");
        assert_eq!(
            serial_text(2, 1234),
            "1234",
            "more digits than # : the number is not cut"
        );
    }

    #[test]
    fn erreurs() {
        let e = |l: &str| {
            develop(
                l,
                &Ctx {
                    serial: 0,
                    feed: None,
                    inch: false,
                    g91: false,
                    ..Default::default()
                },
            )
            .unwrap_err()
        };
        assert!(
            e("G47P0()X0Y0R2Z-1F100").contains("texte"),
            "{}",
            e("G47P0()X0Y0R2Z-1F100")
        );
        assert!(e("G47P0X0Y0R2Z-1F100").contains("texte"));
        assert!(e("G47P0(A)X0Y0J0R2Z-1F100").contains('J'));
        assert!(e("G47P0(Aé)X0Y0R2Z-1F100").contains('é'));
        assert!(e("G47P0(A)X0Y0R2Z3F100").contains("au-dessus"));
        for w in ['X', 'Y', 'Z', 'R'] {
            let l = "G47P0(A)X0Y0R2Z-1F100".replace(
                &format!(
                    "{w}{}",
                    if w == 'R' {
                        "2"
                    } else if w == 'Z' {
                        "-1"
                    } else {
                        "0"
                    }
                ),
                "",
            );
            assert!(e(&l).contains(w), "{l}: {}", e(&l));
        }
        assert!(e("G47P0(A)X0Y0R2Z-1").contains('F'));
        // modal feed of the program: accepted
        assert!(develop(
            "G47P0(A)X0Y0R2Z-1",
            &Ctx {
                serial: 0,
                feed: Some(250.0),
                inch: false,
                g91: false,
                ..Default::default()
            }
        )
        .is_ok());
    }

    #[test]
    fn developpement() {
        // "I" = one vertical stroke at x 4 of the cell, scale 1 (J = 21)
        let d = develop(
            "G47P0(I)X10Y20J21R5Z-0.5F300E100",
            &Ctx {
                serial: 0,
                feed: Some(500.0),
                inch: false,
                g91: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            d.lines,
            vec![
                "G90G0Z5",
                "G0X14Y41",
                "G1Z-0.5F100",
                "G1X14Y20F300",
                "G0Z5",
                "F500G91"
            ]
        );
        assert_eq!(d.stops, vec![5]);
        // E missing: plunge at F; program feed unknown: nothing restored; G90 program
        let d = develop(
            "G47P0(II)X0Y0J21R5Z-0.5F300",
            &Ctx {
                serial: 0,
                feed: None,
                inch: false,
                g91: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(d.lines[2], "G1Z-0.5F300");
        assert_eq!(d.lines.last().unwrap(), "G0Z5");
        assert_eq!(d.stops, vec![4, 8], "one stop after each stroke");
    }

    #[test]
    fn rotation_et_pouces() {
        // "-" at 90°: the horizontal stroke becomes vertical, X stays the same
        let d = develop(
            "G47P0(-)X0Y0I90J21R5Z-1F100",
            &Ctx {
                serial: 0,
                feed: None,
                inch: false,
                g91: false,
                ..Default::default()
            },
        )
        .unwrap();
        let pts: Vec<&String> = d
            .lines
            .iter()
            .filter(|l| l.starts_with("G0X") || l.starts_with("G1X"))
            .collect();
        assert_eq!(pts.len(), 2);
        assert!(pts.iter().all(|l| l.contains("X-9Y")), "{pts:?}");
        // inches: J in inches, 4 decimals
        let d = develop(
            "G47P0(I)X1Y1J0.21R0.1Z-0.01F10",
            &Ctx {
                serial: 0,
                feed: None,
                inch: true,
                g91: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(d.lines[1], "G0X1.04Y1.21");
        let d = develop(
            "G47P0(I)X1Y1J0.7R0.1Z-0.01F10",
            &Ctx {
                serial: 0,
                feed: None,
                inch: true,
                g91: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(d.lines[1], "G0X1.1333Y1.7");
    }

    /// G47 is not modal: the motion mode of the program is back afterwards (review #1).
    #[test]
    fn retour_au_mode_du_programme() {
        let l = "G47P0(I)X10Y20J21R5Z-0.5F300";
        let last = |motion: i32, feed: Option<f64>| {
            develop(
                l,
                &Ctx {
                    motion,
                    feed,
                    ..Default::default()
                },
            )
            .unwrap()
            .lines
            .last()
            .unwrap()
            .clone()
        };
        assert_eq!(last(10, Some(500.0)), "G1F500");
        assert_eq!(last(10, Some(300.0)), "G1");
        assert_eq!(last(0, Some(500.0)), "F500");
        assert_eq!(last(0, None), "G0Z5");
        let d = develop(
            l,
            &Ctx {
                motion: 10,
                feed: Some(500.0),
                g91: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(d.lines.last().unwrap(), "G1F500G91");
        assert_eq!(d.stops, vec![d.lines.len() - 1]);
    }

    /// X Y first when the tool is above R, then down to R; below R: up first (review #2).
    #[test]
    fn xy_avant_de_descendre_a_r() {
        let l = "G47P0(I)X10Y20J21R2Z-0.5F300";
        let d = develop(
            l,
            &Ctx {
                z: Some(25.0),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            d.lines[..3],
            ["G90G0X14Y41", "G0Z2", "G1Z-0.5F300"].map(String::from)
        );
        let d = develop(
            l,
            &Ctx {
                z: Some(0.5),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(d.lines[..2], ["G90G0Z2", "G0X14Y41"].map(String::from));
        let d = develop(l, &Ctx::default()).unwrap();
        assert_eq!(
            d.lines[..2],
            ["G90G0Z2", "G0X14Y41"].map(String::from),
            "Z unknown: up to R first"
        );
    }

    /// Other words on the G47 line would be lost: refused, put them on their own line (review #3).
    #[test]
    fn mots_en_trop_refuses() {
        for (l, w) in [
            ("G55G47P0(A)X0Y0R2Z-1F100", "G55"),
            ("G20G47P0(A)X0Y0R2Z-1F100", "G20"),
            ("G91G47P0(A)X0Y0R2Z-1F100", "G91"),
            ("G80G47P0(A)X0Y0R2Z-1F100", "G80"),
            ("G47P0(A)X0Y0R2Z-1F100S900M3", "S"),
        ] {
            let e = develop(l, &Ctx::default()).unwrap_err();
            assert!(e.contains(w) && e.contains("propre ligne"), "{l}: {e}");
        }
        assert!(develop("N10G47P0(A)X0Y0R2Z-1F100", &Ctx::default()).is_ok());
    }

    /// A comment before the G47 is not its text.
    #[test]
    fn texte_apres_le_g47() {
        let cl = gcode::clean_line("(note) G47 P0 (ABC) X0 Y0 R2 Z-1 F100");
        assert_eq!(develop(&cl, &Ctx::default()).unwrap().text, "ABC");
    }

    #[test]
    fn largeur() {
        assert!((width("00", 21.0) - 40.0).abs() < 1e-9);
        assert!((width("A", 42.0) - 36.0).abs() < 1e-9);
        assert_eq!(bad_char("Abc 1-2"), None);
        assert_eq!(bad_char("Aé"), Some('é'));
    }
}
