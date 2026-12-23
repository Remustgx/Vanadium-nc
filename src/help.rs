//! HELP (#11): help sheets written in Markdown (docs/help/fr, docs/help/en), built into
//! the program, the same files readable on GitHub. A sheet starts with a comment
//! `<!-- codes: G2 G3 | mots: arc cercle -->` (codes it explains, search words).
//! Links between sheets: `[G83](g83.md)`, `[ALARM:1](alarmes.md#alarm1)`.
//! A ```gcode block is the sheet's example: drawn, and COPY TO MDI.

macro_rules! sheets {
    ($($id:literal),* $(,)?) => {
        &[$(($id, include_str!(concat!("../docs/help/fr/", $id, ".md")), include_str!(concat!("../docs/help/en/", $id, ".md")))),*]
    };
}

macro_rules! images {
    ($($id:literal),* $(,)?) => {
        &[$((concat!("fr-", $id), include_bytes!(concat!("../docs/help/img/fr-", $id, ".png"))), (concat!("en-", $id), include_bytes!(concat!("../docs/help/img/en-", $id, ".png")))),*]
    };
}

/// Images of the sheets (docs/help/images.py): file name without .png, PNG.
const IMAGES: &[(&str, &[u8])] = images!(
    "absolu",
    "arc",
    "arrets",
    "calib",
    "calibration",
    "compensation",
    "couleurs",
    "diagnostic",
    "dryrun",
    "edit",
    "etapes",
    "homing",
    "inputs",
    "jog",
    "listprog",
    "longueur",
    "mdi",
    "memory",
    "motors",
    "offset",
    "outputs",
    "palpage",
    "params",
    "percage",
    "plans",
    "plasma",
    "probe",
    "rampes",
    "retour",
    "setting",
    "start",
    "tool",
    "tour",
    "vps",
    "attaches",
    "cotes",
    "cotes-outil",
    "palpage-cotes",
    "vps-boltcircle",
    "vps-chamfer",
    "vps-circboss",
    "vps-circcontour",
    "vps-circpocket",
    "vps-drillgrid",
    "vps-engrave",
    "vps-facing",
    "vps-finition",
    "vps-holelist",
    "vps-import",
    "vps-params",
    "vps-plan",
    "vps-plan-sim",
    "vps-rectboss",
    "vps-rectcontour",
    "vps-rectpocket",
    "vps-slot",
    "vps-trous",
    "zeropiece",
    "zeros"
);

pub fn image(name: &str) -> Option<&'static [u8]> {
    IMAGES.iter().find(|i| i.0 == name).map(|i| i.1)
}

/// Width and height of a PNG (its first chunk).
pub fn png_size(b: &[u8]) -> (u32, u32) {
    let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    (n(16), n(20))
}

/// (id = file name without .md, French, English).
pub const SHEETS: &[(&str, &str, &str)] = sheets!(
    "index",
    "demarrage",
    "interface",
    "g00",
    "g01",
    "g02",
    "g81",
    "g82",
    "g83",
    "g04",
    "g05",
    "g07",
    "g10",
    "g17",
    "g20",
    "g28",
    "g33",
    "g38",
    "g40",
    "g43",
    "g47",
    "g50",
    "g53",
    "g54",
    "g61",
    "g65",
    "g73",
    "g80",
    "g85",
    "g90",
    "g92",
    "g93",
    "g96",
    "g98",
    "non-supportes",
    "m00",
    "m02",
    "m03",
    "m06",
    "m07",
    "m48",
    "m61",
    "m62",
    "m70",
    "m98",
    "m100",
    "ecran-memory",
    "ecran-edit",
    "ecran-mdi",
    "ecran-jog",
    "ecran-offset",
    "ecran-tool",
    "ecran-vps",
    "vps-plan",
    "vps-parcours",
    "ecran-listprog",
    "ecran-machine",
    "reglages",
    "parametres",
    "moteurs",
    "diagnostic",
    "type-plasma",
    "type-tour",
    "type-atc",
    "type-mach3",
    "commandes",
    "securite",
    "alarmes",
);

pub const HOME: &str = "index";

pub fn text(id: &str, en: bool) -> Option<&'static str> {
    SHEETS
        .iter()
        .find(|s| s.0 == id)
        .map(|s| if en { s.2 } else { s.1 })
}

/// Title: the first `# ` line.
pub fn title(id: &str, en: bool) -> String {
    text(id, en)
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("# ")))
        .unwrap_or(id)
        .trim()
        .to_string()
}

/// `codes:` and `mots:` of the first comment.
fn meta(t: &str, key: &str) -> Vec<String> {
    let Some(c) = t
        .lines()
        .next()
        .and_then(|l| l.trim().strip_prefix("<!--"))
        .and_then(|l| l.strip_suffix("-->"))
    else {
        return vec![];
    };
    c.split('|')
        .filter_map(|p| p.trim().strip_prefix(key))
        .flat_map(|v| {
            v.trim_start_matches(':')
                .split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// "G03" → "G3", "g83" → "G83", "M05" → "M5" (None if not a G / M code).
pub fn norm_code(c: &str) -> Option<String> {
    let c = c.trim().to_uppercase();
    let (l, n) = c.split_at(c.char_indices().nth(1).map_or(c.len(), |(i, _)| i));
    if !matches!(l, "G" | "M") {
        return None;
    }
    let v: f64 = n.parse().ok()?;
    let s = format!("{v}");
    Some(format!("{l}{s}"))
}

/// Sheet explaining a code ("G83", "g03"…).
pub fn for_code(code: &str) -> Option<&'static str> {
    let mut c = norm_code(code)?;
    // the VANADIUM macros M100 to M199 share one sheet
    if c.strip_prefix('M')
        .and_then(|n| n.parse::<f64>().ok())
        .is_some_and(|n| (100.0..200.0).contains(&n))
    {
        c = "M100".into();
    }
    SHEETS
        .iter()
        .find(|s| {
            meta(s.1, "codes")
                .iter()
                .any(|k| norm_code(k).as_deref() == Some(c.as_str()))
        })
        .map(|s| s.0)
}

/// G and M codes of a program line that have a sheet, in order, once each.
pub fn line_codes(line: &str) -> Vec<(String, &'static str)> {
    let mut v: Vec<(String, &'static str)> = vec![];
    for (c, n) in crate::gcode::words(&crate::gcode::clean_line(line)) {
        if c != 'G' && c != 'M' {
            continue;
        }
        let code = norm_code(&format!("{c}{n}")).unwrap_or_default();
        if let Some(id) = for_code(&code) {
            if !v.iter().any(|(k, _)| *k == code) {
                v.push((code, id));
            }
        }
    }
    v
}

/// Sheet of a screen ("MEMORY" → "ecran-memory", "LIST PROG" → "ecran-listprog"),
/// the index when there is none.
pub fn screen_sheet(name: &str) -> &'static str {
    let id = format!("ecran-{}", name.to_lowercase().replace(' ', ""));
    SHEETS.iter().find(|s| s.0 == id).map_or(HOME, |s| s.0)
}

/// Lowercase without accents (search).
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Sheets found for `q`, best first: code ("83", "G83"), then title, search words, text.
pub fn search(q: &str, en: bool) -> Vec<&'static str> {
    let q = fold(q.trim());
    if q.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(u8, &'static str)> = vec![];
    for (id, fr, eng) in SHEETS {
        let t = if en { *eng } else { *fr };
        let codes: Vec<String> = meta(fr, "codes")
            .iter()
            .filter_map(|c| norm_code(c))
            .collect();
        let code_hit = codes.iter().any(|c| {
            let c = c.to_lowercase();
            c == q
                || norm_code(&q).is_some_and(|n| n.to_lowercase() == c)
                || (q.chars().all(|ch| ch.is_ascii_digit()) && c[1..] == *q.trim_start_matches('0'))
        });
        let words: Vec<String> = meta(t, "mots")
            .iter()
            .chain(meta(t, "words").iter())
            .map(|w| fold(w))
            .collect();
        let rank = if code_hit {
            0
        } else if fold(&title(id, en)).contains(&q) {
            1
        } else if words.iter().any(|w| w.contains(&q)) {
            2
        } else if fold(t).contains(&q) {
            3
        } else if q.split_whitespace().all(|w| fold(t).contains(w)) {
            4
        } else {
            continue;
        };
        hits.push((rank, id));
    }
    hits.sort_by_key(|h| h.0);
    hits.into_iter().map(|h| h.1).collect()
}

/// Piece of text inside a paragraph.
#[derive(Debug, PartialEq, Clone)]
pub enum Span {
    Text(String),
    Bold(String),
    Italic(String),
    Code(String),
    /// Text, target sheet, heading to show (`#alarm1` → "alarm1").
    Link(String, String, Option<String>),
}

#[derive(Debug, PartialEq, Clone)]
pub enum Block {
    Heading(u8, String),
    Para(Vec<Span>),
    /// Indent level, number (None = bullet), text.
    Item(usize, Option<u32>, Vec<Span>),
    Code(String, String),
    Table(Vec<Vec<Vec<Span>>>),
    /// Description, file name without .png.
    Image(String, String),
    Rule,
}

/// Heading anchor like GitHub: lowercase, letters / digits / - kept, spaces → -.
pub fn anchor(h: &str) -> String {
    h.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

pub fn inline(s: &str) -> Vec<Span> {
    let mut out = vec![];
    let mut cur = String::new();
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    let flush = |cur: &mut String, out: &mut Vec<Span>| {
        if !cur.is_empty() {
            out.push(Span::Text(std::mem::take(cur)));
        }
    };
    let find = |from: usize, pat: &[char]| (from..cs.len()).find(|&k| cs[k..].starts_with(pat));
    while i < cs.len() {
        let rest = &cs[i..];
        if rest.starts_with(&['*', '*']) {
            if let Some(e) = find(i + 2, &['*', '*']) {
                flush(&mut cur, &mut out);
                out.push(Span::Bold(cs[i + 2..e].iter().collect()));
                i = e + 2;
                continue;
            }
        }
        if rest[0] == '*' {
            if let Some(e) = find(i + 1, &['*']) {
                flush(&mut cur, &mut out);
                out.push(Span::Italic(cs[i + 1..e].iter().collect()));
                i = e + 1;
                continue;
            }
        }
        if rest[0] == '`' {
            if let Some(e) = find(i + 1, &['`']) {
                flush(&mut cur, &mut out);
                out.push(Span::Code(cs[i + 1..e].iter().collect()));
                i = e + 1;
                continue;
            }
        }
        if rest[0] == '[' {
            if let Some(m) = find(i + 1, &[']', '(']) {
                if let Some(e) = find(m + 2, &[')']) {
                    flush(&mut cur, &mut out);
                    let label: String = cs[i + 1..m].iter().collect();
                    let target: String = cs[m + 2..e].iter().collect();
                    let (file, anc) = match target.split_once('#') {
                        Some((f, a)) => (f.to_string(), Some(a.to_string())),
                        None => (target, None),
                    };
                    out.push(Span::Link(
                        label,
                        file.trim_end_matches(".md").to_string(),
                        anc,
                    ));
                    i = e + 1;
                    continue;
                }
            }
        }
        cur.push(rest[0]);
        i += 1;
    }
    flush(&mut cur, &mut out);
    out
}

/// Markdown subset of the sheets: headings, paragraphs, lists, code, tables, rules.
pub fn parse(md: &str) -> Vec<Block> {
    let mut out = vec![];
    let mut para = String::new();
    let mut lines = md.lines().peekable();
    let end_para = |para: &mut String, out: &mut Vec<Block>| {
        if !para.trim().is_empty() {
            out.push(Block::Para(inline(para.trim())));
        }
        para.clear();
    };
    while let Some(l) = lines.next() {
        let t = l.trim_end();
        let s = t.trim_start();
        let indent = (t.len() - s.len()) / 2;
        if s.starts_with("<!--") {
            continue;
        }
        if let Some(lang) = s.strip_prefix("```") {
            end_para(&mut para, &mut out);
            let mut code = vec![];
            for c in lines.by_ref() {
                if c.trim_start().starts_with("```") {
                    break;
                }
                code.push(c);
            }
            out.push(Block::Code(lang.trim().to_string(), code.join("\n")));
            continue;
        }
        if s.is_empty() {
            end_para(&mut para, &mut out);
            continue;
        }
        if let Some(h) = s.strip_prefix('#') {
            end_para(&mut para, &mut out);
            let lvl = 1 + h.chars().take_while(|c| *c == '#').count();
            out.push(Block::Heading(
                lvl as u8,
                h.trim_start_matches('#').trim().to_string(),
            ));
            continue;
        }
        if let Some((alt, file)) = s.strip_prefix("![").and_then(|i| i.split_once("](")) {
            end_para(&mut para, &mut out);
            let file = file.trim_end_matches(')').trim_end_matches(".png");
            let name = file.rsplit('/').next().unwrap_or(file);
            out.push(Block::Image(alt.to_string(), name.to_string()));
            continue;
        }
        if s == "---" {
            end_para(&mut para, &mut out);
            out.push(Block::Rule);
            continue;
        }
        if s.starts_with('|') {
            end_para(&mut para, &mut out);
            let mut rows = vec![s.to_string()];
            while let Some(n) = lines
                .peek()
                .map(|n| n.trim())
                .filter(|n| n.starts_with('|'))
            {
                rows.push(n.to_string());
                lines.next();
            }
            let cells = |r: &str| {
                r.trim()
                    .trim_matches('|')
                    .split('|')
                    .map(|c| inline(c.trim()))
                    .collect::<Vec<_>>()
            };
            out.push(Block::Table(
                rows.iter()
                    .filter(|r| !r.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')))
                    .map(|r| cells(r))
                    .collect(),
            ));
            continue;
        }
        if let Some(i) = s.strip_prefix("- ") {
            end_para(&mut para, &mut out);
            out.push(Block::Item(indent, None, inline(i)));
            continue;
        }
        if let Some((n, i)) = s
            .split_once(". ")
            .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        {
            end_para(&mut para, &mut out);
            out.push(Block::Item(indent, n.parse().ok(), inline(i)));
            continue;
        }
        // a line under a list item continues it
        if para.is_empty() && indent > 0 {
            if let Some(Block::Item(_, _, sp)) = out.last_mut() {
                sp.push(Span::Text(" ".into()));
                sp.extend(inline(s));
                continue;
            }
        }
        para.push_str(s);
        para.push(' ');
    }
    end_para(&mut para, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every file of docs/help is in SHEETS, in both languages, with a title.
    #[test]
    fn fiches_completes() {
        for lang in ["fr", "en"] {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("docs/help")
                .join(lang);
            for e in std::fs::read_dir(&dir).unwrap() {
                let n = e.unwrap().file_name().to_string_lossy().to_string();
                let id = n.trim_end_matches(".md");
                assert!(SHEETS.iter().any(|s| s.0 == id), "{lang}/{n} not in SHEETS");
            }
        }
        for (id, fr, en) in SHEETS {
            assert!(
                fr.lines().any(|l| l.starts_with("# ")) && en.lines().any(|l| l.starts_with("# ")),
                "{id}: title"
            );
            assert_eq!(
                meta(fr, "codes"),
                meta(en, "codes"),
                "{id}: same codes in FR and EN"
            );
        }
    }

    /// Every link goes to a sheet (and to a heading of it); every example is a program
    /// that VANADIUM accepts.
    #[test]
    fn liens_et_exemples() {
        for (id, fr, en) in SHEETS {
            for (lang, t) in [("fr", fr), ("en", en)] {
                for b in parse(t) {
                    let spans: Vec<Span> = match &b {
                        Block::Para(s) | Block::Item(_, _, s) => s.clone(),
                        Block::Table(r) => r.iter().flatten().flatten().cloned().collect(),
                        _ => vec![],
                    };
                    for s in spans {
                        if let Span::Link(_, to, anc) = s {
                            let target = text(&to, lang == "en")
                                .unwrap_or_else(|| panic!("{lang}/{id}: link to {to}"));
                            if let Some(a) = anc {
                                assert!(
                                    parse(target).iter().any(
                                        |b| matches!(b, Block::Heading(_, h) if anchor(h) == a)
                                    ),
                                    "{lang}/{id}: {to}#{a}"
                                );
                            }
                        }
                    }
                    if let Block::Code(lang_c, code) = b {
                        if lang_c == "gcode" {
                            let lines: Vec<String> =
                                code.lines().map(crate::gcode::clean_line).collect();
                            // checked against a full grblHAL board: some sheets are
                            // grblHAL codes (their Support table says so)
                            let mut tools = crate::core::comp::ToolRadii::default();
                            tools.dia.insert(1, 6.0);
                            let errs = crate::core::translate::Translator::new(full_hal())
                                .with_tools(tools)
                                .check(&lines);
                            assert!(errs.is_empty(), "{lang}/{id}: {errs:?}");
                            assert!(
                                crate::gcode::analyze_tools(&lines, 3000.0, None, 0, None)
                                    .has_motion,
                                "{lang}/{id}: example draws something"
                            );
                        }
                    }
                }
            }
        }
    }

    fn full_hal() -> crate::core::caps::Capabilities {
        crate::core::caps::Capabilities {
            firmware: crate::core::caps::Firmware::GrblHal,
            tool_table: true,
            spindle_sync: true,
            extra_wcs: true,
            splines_scaling: true,
            drill_cycles: true,
            ..Default::default()
        }
    }

    /// HELP lot 2: every G / M code that GRBL, grblHAL or FluidNC runs, or that VANADIUM
    /// emulates or refuses with a reason, has its sheet, with a Support table.
    #[test]
    fn tous_les_codes() {
        let codes = "G0 G1 G2 G3 G4 G5 G5.1 G7 G8 G10 G17 G18 G19 G20 G21 G28 G28.1 G30 G30.1 G33 \
            G38.2 G38.3 G38.4 G38.5 G40 G41 G42 G41.1 G42.1 G43 G43.1 G43.2 G47 G49 G50 G51 G53 \
            G54 G55 G56 G57 G58 G59 G59.1 G59.2 G59.3 G61 G65 G66 G67 G73 G76 G80 G81 G82 G83 \
            G85 G86 G89 G90 G91 G91.1 G92 G92.1 G93 G94 G95 G96 G97 G98 G99 \
            G84 G87 G88 G12 G13 G15 G16 G52 G64 G68 G69 G74 G90.1 \
            M0 M1 M2 M3 M4 M5 M6 M7 M8 M9 M30 M48 M49 M50 M51 M53 M56 M60 M61 M62 M63 M64 M65 \
            M66 M67 M68 M70 M71 M72 M73 M98 M99 M100 M101 M150 M199";
        for c in codes.split_whitespace() {
            assert!(for_code(c).is_some(), "{c}: no sheet");
        }
        assert_eq!(for_code("M150"), Some("m100"));
        assert_eq!(for_code("M200"), None);
        for (id, fr, en) in SHEETS {
            // g81, m06: a code, not "moteurs"
            if id[1..].starts_with(|c: char| c.is_ascii_digit()) {
                assert!(
                    fr.contains("## Support") && en.contains("## Support"),
                    "{id}: Support"
                );
            }
        }
        assert_eq!(search("G19", false).first(), Some(&"g17"));
        assert_eq!(search("G59.2", false).first(), Some(&"g54"));
        assert_eq!(search("taraudage", false).first(), Some(&"non-supportes"));
    }

    #[test]
    fn recherche() {
        for q in ["83", "G83", "g83", "G083", "débourrage", "debourrage"] {
            assert_eq!(search(q, false).first(), Some(&"g83"), "{q}");
        }
        assert_eq!(search("peck", true).first(), Some(&"g83"));
        // "3": G3 and M3 both first
        let r = search("3", false);
        assert!(r[..2].contains(&"g02") && r[..2].contains(&"m03"), "{r:?}");
        assert!(search("zzzz", false).is_empty());
        // words in any order, not next to each other
        assert!(search("papier zéro", false).contains(&"ecran-offset"));
        assert_eq!(for_code("G03"), Some("g02"));
        assert_eq!(for_code("M5"), Some("m03"));
        assert_eq!(
            line_codes("G98 G83 X1 Y2 Z-3 R1 Q1 F100")
                .iter()
                .map(|c| c.0.as_str())
                .collect::<Vec<_>>(),
            vec!["G98", "G83"]
        );
        assert_eq!(line_codes("G0 X1 (G1 dans un commentaire)").len(), 1);
        assert_eq!(screen_sheet("MEMORY"), "ecran-memory");
        assert_eq!(screen_sheet("LIST PROG"), "ecran-listprog");
        assert_eq!(screen_sheet(""), HOME);
        // lot 3: safety and $ commands
        for q in ["sécurité", "urgence", "e-stop"] {
            assert_eq!(search(q, false).first(), Some(&"securite"), "{q}");
        }
        for q in ["$H", "déblocage"] {
            assert_eq!(search(q, false).first(), Some(&"commandes"), "{q}");
        }
        assert_eq!(search("safety", true).first(), Some(&"securite"));
        for q in ["arrêt", "homing"] {
            assert!(search(q, false).contains(&"securite"), "{q}");
        }
    }

    /// Every image of a sheet exists, in the language of the sheet, and is used.
    #[test]
    fn images_des_fiches() {
        let mut used = std::collections::HashSet::new();
        for (id, fr, en) in SHEETS {
            for (lang, t) in [("fr", fr), ("en", en)] {
                for b in parse(t) {
                    if let Block::Image(alt, name) = b {
                        assert!(image(&name).is_some(), "{lang}/{id}: {name}");
                        assert!(
                            name.starts_with(lang) && !alt.is_empty(),
                            "{lang}/{id}: {name}"
                        );
                        used.insert(name);
                    }
                }
            }
        }
        for (name, png) in IMAGES {
            assert!(used.contains(*name), "{name}: in no sheet");
            assert!(png_size(png).0 > 800, "{name}");
        }
    }

    #[test]
    fn markdown() {
        let b = parse("<!-- codes: G1 -->\n# Titre\n\nUn **gras** et `G1` vers [G83](g83.md#syntaxe).\n\n- a\n  suite\n1. un\n\n| A | B |\n|---|---|\n| x | y |\n\n```gcode\nG0 X1\n```\n---");
        assert_eq!(b[0], Block::Heading(1, "Titre".into()));
        assert_eq!(
            b[1],
            Block::Para(vec![
                Span::Text("Un ".into()),
                Span::Bold("gras".into()),
                Span::Text(" et ".into()),
                Span::Code("G1".into()),
                Span::Text(" vers ".into()),
                Span::Link("G83".into(), "g83".into(), Some("syntaxe".into())),
                Span::Text(".".into())
            ])
        );
        assert_eq!(
            b[2],
            Block::Item(
                0,
                None,
                vec![
                    Span::Text("a".into()),
                    Span::Text(" ".into()),
                    Span::Text("suite".into())
                ]
            )
        );
        assert_eq!(b[3], Block::Item(0, Some(1), vec![Span::Text("un".into())]));
        assert!(matches!(&b[4], Block::Table(r) if r.len() == 2));
        assert_eq!(b[5], Block::Code("gcode".into(), "G0 X1".into()));
        assert_eq!(b[6], Block::Rule);
        assert_eq!(anchor("ALARM:1 — Limite"), "alarm1--limite");
    }
}
