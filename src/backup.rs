//! Export / import of the software parameters in one text file (`.vanadium`):
//! settings and preferences, tool table, edited macros, shop data
//! (counters, tool wear, maintenance) and the work offsets read from the controller.
//!
//! ```text
//! # VANADIUM NC — paramètres du logiciel / software parameters
//! @@@ vanadium 0.1.3 2026-11-28 14:05:00
//! @@@ settings
//! inch=false
//! ...
//! @@@ tools
//! @@@ macro m6
//! @@@ shop
//! @@@ offsets
//! G54=-200,-150,-60;0,0,0
//! @@@ end
//! ```
//! A content line that starts with `@@@` is written with one more `@`.

const MARK: &str = "@@@";
/// File extension of an export.
pub const EXT: &str = "vanadium";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bundle {
    /// VANADIUM NC version and date of the export.
    pub version: String,
    pub date: String,
    /// `settings.txt` / `tools.txt` / `atelier.txt` text.
    pub settings: Option<String>,
    pub tools: Option<String>,
    pub shop: Option<String>,
    /// Settings of the Mach3 USB machine (`machine.vcnc` text).
    pub machine: Option<String>,
    /// Edited macros: (id, text).
    pub macros: Vec<(String, String)>,
    /// Work offsets (G54 ... G59.3): machine X Y Z (mm), A B C (degrees).
    pub offsets: Vec<(String, [f64; 3], [f64; 3])>,
}

fn push_section(out: &mut String, head: &str, body: &str) {
    out.push_str(&format!("{MARK} {head}\n"));
    for l in body.lines() {
        if l.starts_with(MARK) {
            out.push('@');
        }
        out.push_str(l);
        out.push('\n');
    }
}

fn num(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

impl Bundle {
    pub fn to_text(&self) -> String {
        let mut s = String::from("# VANADIUM NC — paramètres du logiciel / software parameters\n");
        s += &format!("{MARK} vanadium {} {}\n", self.version, self.date);
        if let Some(t) = &self.settings {
            push_section(&mut s, "settings", t);
        }
        if let Some(t) = &self.tools {
            push_section(&mut s, "tools", t);
        }
        for (id, t) in &self.macros {
            push_section(&mut s, &format!("macro {id}"), t);
        }
        if let Some(t) = &self.shop {
            push_section(&mut s, "shop", t);
        }
        if let Some(t) = &self.machine {
            push_section(&mut s, "machine", t);
        }
        if !self.offsets.is_empty() {
            let body: String = self
                .offsets
                .iter()
                .map(|(k, l, r)| format!("{k}={};{}\n", l.map(num).join(","), r.map(num).join(",")))
                .collect();
            push_section(&mut s, "offsets", &body);
        }
        s += &format!("{MARK} end\n");
        s
    }

    /// Reads an export. Err: not a VANADIUM NC parameter file, or cut short.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut b = Bundle::default();
        let mut cur: Option<(String, String)> = None;
        let mut started = false;
        let mut ended = false;
        let flush = |b: &mut Bundle, sec: Option<(String, String)>| -> Result<(), String> {
            let Some((head, body)) = sec else {
                return Ok(());
            };
            match head.as_str() {
                "settings" => b.settings = Some(body),
                "tools" => b.tools = Some(body),
                "shop" => b.shop = Some(body),
                "machine" => b.machine = Some(body),
                "offsets" => {
                    for l in body.lines().filter(|l| !l.trim().is_empty()) {
                        let (k, v) = l
                            .split_once('=')
                            .ok_or_else(|| format!("offsets: « {l} »"))?;
                        let (lin, rot) = v.split_once(';').unwrap_or((v, "0,0,0"));
                        let p3 = |s: &str| -> Option<[f64; 3]> {
                            let n: Vec<f64> = s
                                .split(',')
                                .map(|x| x.trim().parse().ok())
                                .collect::<Option<_>>()?;
                            (n.len() == 3).then(|| [n[0], n[1], n[2]])
                        };
                        let (Some(l3), Some(r3)) = (p3(lin), p3(rot)) else {
                            return Err(format!("offsets: « {l} »"));
                        };
                        b.offsets.push((k.trim().to_string(), l3, r3));
                    }
                }
                h => {
                    if let Some(id) = h.strip_prefix("macro ") {
                        b.macros.push((id.trim().to_string(), body));
                    }
                    // unknown section (newer version): ignored
                }
            }
            Ok(())
        };
        for l in text.lines() {
            if let Some(rest) = l.strip_prefix(MARK).filter(|r| !r.starts_with('@')) {
                let rest = rest.trim();
                if let Some(v) = rest.strip_prefix("vanadium") {
                    let mut it = v.split_whitespace();
                    b.version = it.next().unwrap_or("").to_string();
                    b.date = it.collect::<Vec<_>>().join(" ");
                    started = true;
                    continue;
                }
                flush(&mut b, cur.take())?;
                if rest == "end" {
                    ended = true;
                    break;
                }
                cur = Some((rest.to_string(), String::new()));
            } else if let Some((_, body)) = cur.as_mut() {
                // "@@@@..." in a section = a content line that started with "@@@"
                body.push_str(if l.starts_with("@@@@") { &l[1..] } else { l });
                body.push('\n');
            }
        }
        if !started {
            return Err("ce n'est pas un fichier de paramètres VANADIUM NC".into());
        }
        if !ended {
            return Err("fichier incomplet (pas de fin « @@@ end »)".into());
        }
        Ok(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Bundle {
        Bundle {
            version: "0.1.3".into(),
            date: "2026-11-28 14:05:00".into(),
            settings: Some("inch=true\njog_feed=1200\n".into()),
            tools: Some("1;6;0.5;Fraise\n".into()),
            shop: Some("parts=12\n".into()),
            machine: Some("vanadium-mach3=1\n100=400\n".into()),
            macros: vec![("m6".into(), "G53 G0 Z0\n@@@ piège\nM0\n".into())],
            offsets: vec![
                ("G54".into(), [-200.0, -150.5, -60.0], [0.0; 3]),
                ("G55".into(), [1.0, 2.0, 3.0], [90.0, 0.0, -45.5]),
            ],
        }
    }

    #[test]
    fn aller_retour() {
        let b = sample();
        let t = b.to_text();
        assert!(t.contains("\n@@@@ piège\n"), "content line escaped: {t}");
        assert!(t.contains("G55=1,2,3;90,0,-45.5"));
        assert_eq!(Bundle::parse(&t).unwrap(), b);
        // nothing but the header: an empty bundle, still valid
        let e = Bundle {
            version: "0.1.3".into(),
            date: "d".into(),
            ..Default::default()
        };
        assert_eq!(Bundle::parse(&e.to_text()).unwrap(), e);
    }

    #[test]
    fn fichiers_refuses() {
        assert!(Bundle::parse("G0 X0\nM30\n")
            .unwrap_err()
            .contains("pas un fichier"));
        let t = sample().to_text();
        let cut = &t[..t.find("@@@ shop").unwrap()];
        assert!(Bundle::parse(cut).unwrap_err().contains("incomplet"));
        let bad = t.replace("G54=-200,-150.5,-60;0,0,0", "G54=x");
        assert!(Bundle::parse(&bad).is_err());
        // section of a newer version: ignored
        let newer = t.replace("@@@ end", "@@@ future\nstuff\n@@@ end");
        assert_eq!(Bundle::parse(&newer).unwrap(), sample());
    }
}
