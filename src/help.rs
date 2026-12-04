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

/// (id = file name without .md, French, English).
pub const SHEETS: &[(&str, &str, &str)] = sheets!(
    "index",
    "g00",
    "g01",
    "g02",
    "g81",
    "g82",
    "g83",
    "m03",
    "m06",
    "ecran-memory",
    "ecran-edit",
    "ecran-mdi",
    "ecran-jog",
    "ecran-offset",
    "ecran-tool",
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
    let c = norm_code(code)?;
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

/// Sheet of a screen ("ecran-memory"), the index when there is none.
pub fn screen_sheet(name: &str) -> &'static str {
    let id = format!("ecran-{}", name.to_lowercase());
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
                            let errs: Vec<_> = crate::gcode::check(&lines)
                                .into_iter()
                                .filter(|i| i.level == crate::gcode::Level::Error)
                                .collect();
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
        assert_eq!(for_code("G03"), Some("g02"));
        assert_eq!(for_code("M5"), Some("m03"));
        assert_eq!(
            line_codes("G98 G83 X1 Y2 Z-3 R1 Q1 F100")
                .iter()
                .map(|c| c.0.as_str())
                .collect::<Vec<_>>(),
            vec!["G83"]
        );
        assert_eq!(line_codes("G0 X1 (G1 dans un commentaire)").len(), 1);
        assert_eq!(screen_sheet("MEMORY"), "ecran-memory");
        assert_eq!(screen_sheet("VPS"), HOME);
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
