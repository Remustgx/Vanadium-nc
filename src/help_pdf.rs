//! The whole HELP as one PDF (A4): cover, contents, bookmarks, links, images. Written by
//! hand: the fonts are the ones every reader has, and a PNG goes into a PDF as it is.

use crate::help::{self, Block, Span};
use std::collections::HashMap;
use std::fmt::Write;

const W: f32 = 595.0;
const H: f32 = 842.0;
const M: f32 = 48.0;
const BOTTOM: f32 = 44.0;
const IMG_W: f32 = 470.0;

type Rgb = (f32, f32, f32);
const INK: Rgb = (0.12, 0.15, 0.19);
const SOFT: Rgb = (0.42, 0.47, 0.53);
const BLUE: Rgb = (0.12, 0.40, 0.62);
const AMBER: Rgb = (0.80, 0.52, 0.0);
const PALE: Rgb = (0.945, 0.955, 0.965);

#[derive(Clone, Copy, PartialEq)]
enum F {
    Text,
    Bold,
    Italic,
    Code,
}

/// Advance of the characters 32 to 126, in 1/1000 of the size (Adobe metrics).
#[rustfmt::skip]
const TEXT_W: [u16; 95] = [278,278,355,556,556,889,667,191,333,333,389,584,278,333,278,278,556,556,556,556,556,556,556,556,556,556,278,278,584,584,584,556,1015,667,667,722,722,667,611,778,722,278,500,667,556,833,722,778,667,778,722,667,611,722,667,944,667,667,611,278,278,278,469,556,333,556,556,500,556,556,278,556,556,222,222,500,222,833,556,556,556,556,333,500,278,556,500,722,500,500,500,334,260,334,584];
#[rustfmt::skip]
const BOLD_W: [u16; 95] = [278,333,474,556,556,889,722,238,333,333,389,584,278,333,278,278,556,556,556,556,556,556,556,556,556,556,333,333,584,584,584,611,975,722,722,722,722,667,611,778,722,278,556,722,611,833,722,778,667,778,722,667,611,722,667,944,667,667,611,333,278,333,584,556,333,556,611,556,611,556,333,611,611,278,278,556,278,889,611,611,611,611,389,556,333,611,556,778,556,556,500,389,280,389,584];

/// Characters of the sheets → bytes of the PDF fonts (Windows-1252). None: not writable.
fn encode(s: &str) -> Vec<(char, Option<u8>)> {
    let s = s
        .replace('→', "->")
        .replace('←', "<-")
        // the same word in both languages
        .replace('⚠', "ATTENTION:")
        .replace(['✔', '▶', '◀'], "")
        .replace('−', "-")
        .replace('≈', "~")
        .replace('≤', "<=")
        .replace('≥', ">=")
        .replace("\u{202f}", " ");
    s.chars()
        .map(|c| {
            let b = match c {
                ' '..='~' | '\u{a0}'..='\u{ff}' => Some(c as u32 as u8),
                '€' => Some(0x80),
                '…' => Some(0x85),
                'Œ' => Some(0x8c),
                '’' => Some(0x92),
                '“' => Some(0x93),
                '”' => Some(0x94),
                '•' => Some(0x95),
                '–' => Some(0x96),
                '—' => Some(0x97),
                '›' => Some(0x9b),
                'œ' => Some(0x9c),
                _ => None,
            };
            (c, b)
        })
        .collect()
}

fn char_w(c: char, f: F) -> f32 {
    if f == F::Code {
        return 600.0;
    }
    // an accented letter is as wide as the letter
    let base = match c {
        'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' | '«' | '»' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'À' | 'Â' => 'A',
        'É' | 'È' | 'Ê' => 'E',
        'Î' => 'I',
        'Ô' | 'Ø' => 'O',
        'Ù' => 'U',
        'Ç' => 'C',
        '×' => '+',
        '·' => '.',
        '›' | '’' => '-',
        '°' => '*',
        '\u{a0}' => ' ',
        '—' | '…' | 'Œ' => return 1000.0,
        'œ' => return 944.0,
        '•' => return 350.0,
        c => c,
    };
    let t = if f == F::Bold { &BOLD_W } else { &TEXT_W };
    let i = (base as usize).wrapping_sub(32);
    t.get(i).copied().unwrap_or(556) as f32
}

fn width(s: &str, f: F, size: f32) -> f32 {
    encode(s).iter().map(|(c, _)| char_w(*c, f)).sum::<f32>() * size / 1000.0
}

/// One word on a line, with its style and link (sheet, heading).
#[derive(Clone)]
struct Word {
    s: String,
    f: F,
    col: Rgb,
    link: Option<(String, Option<String>)>,
    /// A space before it (not in "**G0**,").
    space: bool,
}

fn words(sp: &[Span], bold: bool) -> Vec<Word> {
    let mut out: Vec<Word> = vec![];
    let mut space = false;
    for s in sp {
        let (t, f, col, link) = match s {
            Span::Text(t) => (t, if bold { F::Bold } else { F::Text }, INK, None),
            Span::Bold(t) => (t, F::Bold, INK, None),
            Span::Italic(t) => (t, F::Italic, SOFT, None),
            Span::Code(t) => (t, F::Code, BLUE, None),
            Span::Link(t, id, a) => (t, F::Text, BLUE, Some((id.clone(), a.clone()))),
        };
        for (i, w) in t.split(' ').enumerate() {
            space |= i > 0;
            if !w.is_empty() {
                out.push(Word {
                    s: w.to_string(),
                    f,
                    col,
                    link: link.clone(),
                    space,
                });
                space = false;
            }
        }
    }
    out
}

/// Lines of at most `w` points. A word longer than a line stays whole.
fn wrap(ws: &[Word], size: f32, w: f32) -> Vec<Vec<Word>> {
    let mut lines: Vec<Vec<Word>> = vec![vec![]];
    let mut x = 0.0;
    for word in ws {
        let ww = width(&word.s, word.f, size);
        let gap = if word.space { size * 0.278 } else { 0.0 };
        if word.space && x > 0.0 && x + gap + ww > w {
            lines.push(vec![]);
            x = 0.0;
        }
        x += if x > 0.0 { gap } else { 0.0 } + ww;
        lines.last_mut().unwrap().push(word.clone());
    }
    lines
}

#[derive(Default)]
struct Page {
    ops: String,
    /// x0, y0, x1, y1, target.
    links: Vec<([f32; 4], String, Option<String>)>,
    images: Vec<String>,
}

struct Pdf {
    pages: Vec<Page>,
    /// Next free height (from the top of the page).
    y: f32,
    /// (sheet, heading) → page and height.
    dests: HashMap<(String, String), (usize, f32)>,
    id: String,
    /// Images that are not in the HELP (setup sheet of a plan).
    own: HashMap<String, Vec<u8>>,
    /// Characters the fonts do not have (the test wants none).
    missing: Vec<char>,
}

impl Pdf {
    fn new() -> Self {
        Self {
            pages: vec![],
            y: 0.0,
            dests: HashMap::new(),
            id: String::new(),
            own: HashMap::new(),
            missing: vec![],
        }
    }

    fn page(&mut self) -> &mut Page {
        self.pages.last_mut().unwrap()
    }

    fn new_page(&mut self) {
        self.pages.push(Page::default());
        self.y = M;
    }

    /// New page when `h` points do not fit.
    fn need(&mut self, h: f32) {
        if self.y + h > H - BOTTOM {
            self.new_page();
        }
    }

    /// Text with its base line at `y` from the top.
    fn text(&mut self, x: f32, y: f32, s: &str, f: F, size: f32, col: Rgb) {
        let mut hex = String::new();
        for (c, b) in encode(s) {
            match b {
                Some(b) => write!(hex, "{b:02x}").unwrap(),
                None => self.missing.push(c),
            }
        }
        let n = match f {
            F::Text => 1,
            F::Bold => 2,
            F::Italic => 3,
            F::Code => 4,
        };
        let _ = writeln!(
            self.page().ops,
            "BT /F{n} {size} Tf {} {} {} rg {x:.1} {:.1} Td <{hex}> Tj ET",
            col.0,
            col.1,
            col.2,
            H - y
        );
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: Rgb) {
        let _ = writeln!(
            self.page().ops,
            "{} {} {} rg {x:.1} {:.1} {w:.1} {h:.1} re f",
            col.0,
            col.1,
            col.2,
            H - y - h
        );
    }

    fn line(&mut self, x: f32, y: f32, ws: &[Word], size: f32) {
        let mut x = x;
        for (i, w) in ws.iter().enumerate() {
            if w.space && i > 0 {
                x += size * 0.278;
            }
            let ww = width(&w.s, w.f, size);
            self.text(x, y, &w.s, w.f, size, w.col);
            if let Some((id, a)) = &w.link {
                self.page().links.push((
                    [x, H - y - 3.0, x + ww, H - y + size],
                    id.clone(),
                    a.clone(),
                ));
            }
            x += ww;
        }
    }

    fn para(&mut self, x: f32, ws: &[Word], size: f32) {
        let lh = size * 1.38;
        for l in wrap(ws, size, W - M - x) {
            self.need(lh);
            self.y += lh;
            self.line(x, self.y - size * 0.3, &l, size);
        }
    }

    fn table(&mut self, rows: &[Vec<Vec<Span>>]) {
        let size = 9.0;
        let (lh, pad) = (size * 1.35, 10.0);
        let n = rows.iter().map(Vec::len).max().unwrap_or(0);
        if n == 0 {
            return;
        }
        let cells: Vec<Vec<Vec<Word>>> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| r.iter().map(|c| words(c, i == 0)).collect())
            .collect();
        let mut col = vec![20.0_f32; n];
        for r in &cells {
            for (k, c) in r.iter().enumerate() {
                let l = c.iter().map(|w| width(&w.s, w.f, size) + size * 0.3).sum();
                col[k] = col[k].max(l);
            }
        }
        // too wide: the widest columns share what the narrow ones leave
        let total = W - 2.0 * M - pad * (n as f32 + 1.0);
        let mut cap = total;
        while col.iter().map(|c| c.min(cap)).sum::<f32>() > total {
            cap -= 2.0;
        }
        for c in &mut col {
            *c = c.min(cap);
        }
        for (i, r) in cells.iter().enumerate() {
            let lines: Vec<_> = r
                .iter()
                .zip(&col)
                .map(|(c, w)| wrap(c, size, *w + 0.5))
                .collect();
            let h = lines.iter().map(Vec::len).max().unwrap_or(1) as f32 * lh + 6.0;
            // the head stays with the first row
            self.need(if i == 0 { h * 2.5 } else { h });
            if i % 2 == 0 {
                let c = if i == 0 { (0.86, 0.89, 0.92) } else { PALE };
                self.rect(M, self.y, W - 2.0 * M, h, c);
            }
            let mut x = M + pad;
            for (c, w) in lines.iter().zip(&col) {
                for (k, l) in c.iter().enumerate() {
                    self.line(x, self.y + 2.0 + lh * (k as f32 + 0.78), l, size);
                }
                x += w + pad;
            }
            self.y += h;
        }
        self.y += 8.0;
    }

    fn code(&mut self, code: &str) {
        let (size, lh) = (9.5, 13.0);
        let n = code.lines().count() as f32;
        self.need(n * lh + 12.0);
        self.rect(M, self.y, W - 2.0 * M, n * lh + 12.0, PALE);
        for (i, l) in code.lines().enumerate() {
            let y = self.y + 6.0 + lh * (i as f32 + 0.75);
            self.text(M + 10.0, y, l, F::Code, size, INK);
        }
        self.y += n * lh + 20.0;
    }

    /// The example and its toolpath side by side, seen like ISO in the program.
    fn example(&mut self, code: &str) {
        let h = (code.lines().count() as f32 * 13.0 + 12.0).max(108.0);
        self.need(h + 8.0);
        let top = self.y;
        self.code(code);
        let lines: Vec<String> = code.lines().map(crate::gcode::clean_line).collect();
        let an = crate::gcode::analyze_tools(&lines, 3000.0, None, 0, None);
        let iso = |p: [f32; 3]| {
            let (x, y, z) = (p[0], p[1], p[2]);
            (0.82 * x + 0.57 * y, 0.33 * x - 0.47 * y - 0.82 * z)
        };
        let pts: Vec<_> = an.segs.iter().flat_map(|s| [iso(s.a), iso(s.b)]).collect();
        let lim = |g: fn(&(f32, f32)) -> f32| {
            pts.iter()
                .map(g)
                .fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v), a.1.max(v)))
        };
        let ((x0, x1), (y0, y1)) = (lim(|p| p.0), lim(|p| p.1));
        let (bx, bw) = (330.0, W - M - 330.0);
        self.rect(bx, top, bw, h, (0.05, 0.07, 0.09));
        let k = ((bw - 24.0) / (x1 - x0).max(0.1)).min((h - 24.0) / (y1 - y0).max(0.1));
        let at = |p: (f32, f32)| {
            (
                bx + bw / 2.0 + (p.0 - (x0 + x1) / 2.0) * k,
                H - (top + h / 2.0 + (p.1 - (y0 + y1) / 2.0) * k),
            )
        };
        for s in &an.segs {
            let (a, b) = (at(iso(s.a)), at(iso(s.b)));
            let st = if s.rapid {
                "0.94 0.70 0.16 RG [3 2] 0 d 0.7 w"
            } else {
                "0.31 0.65 0.88 RG [] 0 d 1.3 w"
            };
            let _ = writeln!(
                self.page().ops,
                "{st} {:.1} {:.1} m {:.1} {:.1} l S",
                a.0,
                a.1,
                b.0,
                b.1
            );
        }
        self.y = self.y.max(top + h + 8.0);
    }

    fn png(&self, name: &str) -> Option<&[u8]> {
        self.own.get(name).map(Vec::as_slice).or(help::image(name))
    }

    fn image_h(&self, name: &str) -> f32 {
        self.png(name).map_or(0.0, |p| {
            let (w, h) = help::png_size(p);
            IMG_W * h as f32 / w as f32
        })
    }

    fn sheet(&mut self, id: &str, en: bool) {
        self.blocks(id, &help::parse(help::text(id, en).unwrap_or_default()));
    }

    fn blocks(&mut self, id: &str, blocks: &[Block]) {
        self.new_page();
        self.id = id.to_string();
        self.dests
            .insert((id.into(), String::new()), (self.pages.len() - 1, 0.0));
        for (i, b) in blocks.iter().enumerate() {
            match b {
                Block::Heading(l, h) => {
                    let size = [20.0, 14.0, 11.5][(*l as usize).clamp(1, 3) - 1];
                    // a heading stays with what follows
                    let next = match blocks.get(i + 1) {
                        Some(Block::Image(_, n)) => self.image_h(n),
                        _ => 40.0,
                    };
                    self.need(size * 2.0 + next);
                    if self.y > M {
                        self.y += 8.0;
                    }
                    let at = (self.pages.len() - 1, self.y);
                    self.dests.insert((id.into(), help::anchor(h)), at);
                    let ws = words(&[Span::Bold(h.clone())], true);
                    let ws: Vec<Word> = ws
                        .into_iter()
                        .map(|w| Word {
                            col: if *l == 2 { BLUE } else { INK },
                            ..w
                        })
                        .collect();
                    self.para(M, &ws, size);
                    self.y += 4.0;
                    if *l == 1 {
                        self.rect(M, self.y, W - 2.0 * M, 1.5, AMBER);
                        self.y += 8.0;
                    }
                }
                Block::Para(sp) => {
                    self.para(M, &words(sp, false), 10.5);
                    self.y += 5.0;
                }
                Block::Item(ind, n, sp) => {
                    let x = M + 8.0 + 16.0 * *ind as f32;
                    self.need(15.0);
                    let mark = n.map_or("•".to_string(), |n| format!("{n}."));
                    self.text(x, self.y + 11.3, &mark, F::Bold, 10.5, AMBER);
                    self.para(x + 17.0, &words(sp, false), 10.5);
                    self.y += 2.5;
                }
                Block::Table(rows) => self.table(rows),
                Block::Code(l, c) if l == "gcode" => self.example(c),
                Block::Code(_, c) => self.code(c),
                Block::Image(_, n) => {
                    let h = self.image_h(n);
                    self.need(h);
                    let y = H - self.y - h;
                    let p = self.page();
                    let _ = writeln!(p.ops, "q {IMG_W} 0 0 {h:.1} {M} {y:.1} cm /{n} Do Q");
                    p.images.push(n.clone());
                    self.y += h + 9.0;
                }
                Block::Rule => {
                    self.need(12.0);
                    self.rect(M, self.y + 4.0, W - 2.0 * M, 0.7, SOFT);
                    self.y += 12.0;
                }
            }
        }
    }
}

/// Sheets in the order of the index, under its headings.
fn order(en: bool) -> Vec<(String, Vec<&'static str>)> {
    let mut out: Vec<(String, Vec<&'static str>)> = vec![];
    let mut seen = std::collections::HashSet::from([help::HOME]);
    for b in help::parse(help::text(help::HOME, en).unwrap_or_default()) {
        let spans: Vec<Span> = match b {
            Block::Heading(_, h) => {
                out.push((h, vec![]));
                continue;
            }
            Block::Para(s) | Block::Item(_, _, s) => s,
            Block::Table(r) => r.into_iter().flatten().flatten().collect(),
            _ => continue,
        };
        for s in spans {
            // a link to a heading ("I want to...") does not place the sheet
            let Span::Link(_, to, None) = s else {
                continue;
            };
            let id = help::SHEETS.iter().find(|s| s.0 == to).map(|s| s.0);
            if let (Some(id), Some(g)) = (id.filter(|i| seen.insert(i)), out.last_mut()) {
                g.1.push(id);
            }
        }
    }
    out.retain(|g| !g.1.is_empty());
    out
}

/// Text string of the PDF structure (titles of the bookmarks).
fn utf16(s: &str) -> String {
    let mut o = "<feff".to_string();
    for u in s.encode_utf16() {
        let _ = write!(o, "{u:04x}");
    }
    o + ">"
}

/// Dictionary and data of a PNG (8 bits, no transparency, not interlaced) as a PDF image.
fn png_object(png: &[u8]) -> (String, Vec<u8>) {
    let (w, h) = help::png_size(png);
    let (bits, kind) = (png[24], png[25]);
    let (mut data, mut pal) = (vec![], String::new());
    let mut i = 8;
    while i + 8 <= png.len() {
        let n = u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]) as usize;
        let body = &png[i + 8..i + 8 + n];
        match &png[i + 4..i + 8] {
            b"PLTE" => pal = body.iter().map(|b| format!("{b:02x}")).collect(),
            b"IDAT" => data.extend_from_slice(body),
            _ => {}
        }
        i += n + 12;
    }
    let (cs, colors) = if kind == 3 {
        let last = pal.len() / 6 - 1;
        (format!("[/Indexed /DeviceRGB {last} <{pal}>]"), 1)
    } else {
        ("/DeviceRGB".to_string(), 3)
    };
    let d = format!("/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace {cs} /BitsPerComponent {bits} /Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors {colors} /BitsPerComponent {bits} /Columns {w} >>");
    (d, data)
}

pub fn make(en: bool) -> Vec<u8> {
    let title = if en {
        "VANADIUM NC - Help"
    } else {
        "VANADIUM NC - Aide"
    };
    write_file(build(en), &order(en), title, en)
}

/// Another document in the same style: Markdown with one image, `part.png`.
pub fn sheet(md: &str, title: &str, png: Vec<u8>, en: bool) -> Vec<u8> {
    let mut p = Pdf::new();
    p.own.insert("part".into(), png);
    p.blocks("sheet", &help::parse(md));
    page_numbers(&mut p, 0);
    write_file(p, &[], title, en)
}

fn build(en: bool) -> Pdf {
    let mut p = Pdf::new();
    let groups = order(en);
    // cover
    p.new_page();
    p.rect(0.0, 0.0, W, H, (0.047, 0.067, 0.09));
    let states = [
        (0.55, 0.44, 0.84),
        (0.17, 0.62, 0.36),
        (0.18, 0.52, 0.74),
        (0.94, 0.71, 0.16),
    ];
    for (i, c) in states.into_iter().enumerate() {
        p.rect(i as f32 * W / 4.0, H - 14.0, W / 4.0, 14.0, c);
    }
    let white = (0.93, 0.95, 0.96);
    p.text(M, 300.0, "VANADIUM NC", F::Bold, 44.0, white);
    p.text(
        M,
        340.0,
        if en {
            "Illustrated help"
        } else {
            "Aide illustrée"
        },
        F::Text,
        24.0,
        (0.31, 0.65, 0.88),
    );
    p.text(
        M,
        372.0,
        &format!("Version {} (BETA)", env!("CARGO_PKG_VERSION")),
        F::Text,
        13.0,
        (0.64, 0.69, 0.75),
    );
    // contents: the page numbers are known at the end
    p.new_page();
    p.dests.insert((help::HOME.into(), String::new()), (1, 0.0));
    p.text(
        M,
        p.y + 18.0,
        if en { "Contents" } else { "Sommaire" },
        F::Bold,
        20.0,
        INK,
    );
    p.y += 32.0;
    let mut toc: Vec<(usize, f32, &'static str)> = vec![];
    for (g, ids) in &groups {
        p.need(40.0);
        p.y += 19.0;
        p.text(M, p.y, g, F::Bold, 11.0, BLUE);
        for id in ids {
            p.need(14.0);
            p.y += 13.5;
            let y = p.y;
            p.text(M + 10.0, y, &help::title(id, en), F::Text, 10.0, INK);
            toc.push((p.pages.len() - 1, y, id));
            p.page()
                .links
                .push(([M, H - y - 3.0, W - M, H - y + 10.0], id.to_string(), None));
        }
    }
    for (_, ids) in &groups {
        for id in ids {
            p.sheet(id, en);
        }
    }
    for (page, y, id) in toc {
        let t = (p.dests[&(id.to_string(), String::new())].0 + 1).to_string();
        let _ = writeln!(
            p.pages[page].ops,
            "BT /F1 10 Tf 0.42 0.47 0.53 rg {:.1} {:.1} Td ({t}) Tj ET",
            W - M - width(&t, F::Text, 10.0),
            H - y
        );
    }
    page_numbers(&mut p, 1);
    p
}

/// Foot of the pages, from this one.
fn page_numbers(p: &mut Pdf, from: usize) {
    let n = p.pages.len();
    for i in from..n {
        let t = format!(
            "VANADIUM NC {}   -   {} / {n}",
            env!("CARGO_PKG_VERSION"),
            i + 1
        );
        let x = (W - width(&t, F::Text, 8.0)) / 2.0;
        let _ = writeln!(
            p.pages[i].ops,
            "BT /F1 8 Tf 0.42 0.47 0.53 rg {x:.1} 26 Td ({t}) Tj ET"
        );
    }
}

/// `groups`: bookmarks of the HELP sheets (none: no outline).
fn write_file(p: Pdf, groups: &[(String, Vec<&'static str>)], title: &str, en: bool) -> Vec<u8> {
    let n = p.pages.len();
    // objects: 1 catalog, 2 pages, 3-6 fonts, 7 outline root, then page + content,
    // then images, then bookmarks
    let page_obj = |i: usize| 8 + 2 * i;
    let mut names: Vec<&String> = p.pages.iter().flat_map(|g| &g.images).collect();
    names.sort();
    names.dedup();
    let img0 = 8 + 2 * n;
    let mark0 = img0 + names.len();
    let mut objs: Vec<(String, Option<Vec<u8>>)> = vec![];
    objs.push((
        format!(
            "/Type /Catalog /Pages 2 0 R{} /Lang ({})",
            if groups.is_empty() {
                ""
            } else {
                " /Outlines 7 0 R /PageMode /UseOutlines"
            },
            if en { "en" } else { "fr" }
        ),
        None,
    ));
    let kids: String = (0..n).map(|i| format!("{} 0 R ", page_obj(i))).collect();
    objs.push((format!("/Type /Pages /Count {n} /Kids [{kids}] /MediaBox [0 0 {W} {H}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >> >>"), None));
    for f in [
        "Helvetica",
        "Helvetica-Bold",
        "Helvetica-Oblique",
        "Courier",
    ] {
        objs.push((
            format!("/Type /Font /Subtype /Type1 /BaseFont /{f} /Encoding /WinAnsiEncoding"),
            None,
        ));
    }
    let dest = |id: &str, a: &str| -> String {
        let k = |a: &str| p.dests.get(&(id.to_string(), a.to_string())).copied();
        let (i, y) = k(a).or_else(|| k("")).unwrap_or((1, 0.0));
        format!("[{} 0 R /XYZ 0 {:.0} null]", page_obj(i), H - y)
    };
    // bookmarks: one per group, its sheets under it
    let total: usize = groups.iter().map(|g| 1 + g.1.len()).sum();
    let mut marks = vec![];
    let mut at = mark0;
    let last_group = (mark0 + total).saturating_sub(1) - groups.last().map_or(0, |g| g.1.len());
    let mut prev = None;
    for (g, ids) in groups {
        let next = at + 1 + ids.len();
        let mut d = format!(
            "/Title {} /Parent 7 0 R /Dest {} /First {} 0 R /Last {} 0 R /Count -{}",
            utf16(g),
            dest(ids[0], ""),
            at + 1,
            next - 1,
            ids.len()
        );
        if let Some(q) = prev {
            let _ = write!(d, " /Prev {q} 0 R");
        }
        if next < mark0 + total {
            let _ = write!(d, " /Next {next} 0 R");
        }
        marks.push((d, None));
        for (k, id) in ids.iter().enumerate() {
            let me = at + 1 + k;
            let mut d = format!(
                "/Title {} /Parent {at} 0 R /Dest {}",
                utf16(&help::title(id, en)),
                dest(id, "")
            );
            if k > 0 {
                let _ = write!(d, " /Prev {} 0 R", me - 1);
            }
            if me + 1 < next {
                let _ = write!(d, " /Next {} 0 R", me + 1);
            }
            marks.push((d, None));
        }
        prev = Some(at);
        at = next;
    }
    objs.push((
        if groups.is_empty() {
            "/Type /Outlines".into()
        } else {
            format!(
                "/Type /Outlines /First {mark0} 0 R /Last {last_group} 0 R /Count {}",
                groups.len()
            )
        },
        None,
    ));
    for (i, g) in p.pages.iter().enumerate() {
        let im: String = g
            .images
            .iter()
            .map(|m| {
                format!(
                    "/{m} {} 0 R ",
                    img0 + names.iter().position(|x| *x == m).unwrap()
                )
            })
            .collect();
        let an: String = g.links.iter().map(|(r, id, a)| format!("<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [{:.1} {:.1} {:.1} {:.1}] /Dest {} >> ", r[0], r[1], r[2], r[3], dest(id, a.as_deref().unwrap_or("")))).collect();
        objs.push((format!("/Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >> /XObject << {im}>> >> /Annots [{an}]", page_obj(i) + 1), None));
        objs.push((String::new(), Some(g.ops.clone().into_bytes())));
    }
    for m in &names {
        let (d, data) = png_object(p.png(m).unwrap_or_default());
        objs.push((d, Some(data)));
    }
    objs.extend(marks);

    let mut out = b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut xref = String::new();
    for (i, (d, data)) in objs.iter().enumerate() {
        let _ = writeln!(xref, "{:010} 00000 n ", out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        match data {
            None => out.extend(format!("<< {d} >>\nendobj\n").bytes()),
            Some(b) => {
                out.extend(format!("<< {d} /Length {} >>\nstream\n", b.len()).bytes());
                out.extend(b);
                out.extend(b"\nendstream\nendobj\n");
            }
        }
    }
    let (start, size) = (out.len(), objs.len() + 1);
    let title = utf16(title);
    out.extend(format!("xref\n0 {size}\n0000000000 65535 f \n{xref}trailer\n<< /Size {size} /Root 1 0 R /Info << /Title {title} >> >>\nstartxref\n{start}\n%%EOF\n").bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sheet is in the PDF, every character can be written, nothing leaves the page
    /// and every object is where the table says.
    #[test]
    fn pdf_complet() {
        for en in [false, true] {
            let ids: Vec<_> = order(en).into_iter().flat_map(|g| g.1).collect();
            for (id, _, _) in help::SHEETS {
                assert!(
                    *id == help::HOME || ids.contains(id),
                    "{id}: not in the index"
                );
            }
            let p = build(en);
            assert!(p.missing.is_empty(), "{:?}", p.missing);
            for (i, g) in p.pages.iter().enumerate() {
                for (r, id, _) in &g.links {
                    assert!(
                        r[2] < W - M + 12.0 && r[1] > 30.0,
                        "page {}: {id} {r:?}",
                        i + 1
                    );
                }
            }
            let f = write_file(p, &order(en), "x", en);
            let text = String::from_utf8_lossy(&f[f.len() - 40..]).to_string();
            let start: usize = text.lines().rev().nth(1).unwrap().parse().unwrap();
            let table = String::from_utf8_lossy(&f[start..]).to_string();
            for (i, l) in table
                .lines()
                .skip(3)
                .take_while(|l| l.ends_with("n "))
                .enumerate()
            {
                let at: usize = l[..10].parse().unwrap();
                let want = format!("{} 0 obj", i + 1);
                assert!(f[at..].starts_with(want.as_bytes()), "{want}");
            }
            if let Some(d) = std::env::var_os("VANADIUM_PDF") {
                let n = if en {
                    "vanadium-help.pdf"
                } else {
                    "aide-vanadium.pdf"
                };
                std::fs::write(std::path::Path::new(&d).join(n), f).unwrap();
            }
        }
    }
}
