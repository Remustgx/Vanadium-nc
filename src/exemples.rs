//! Test files shipped inside the program: a G-code that shows the machinist codes
//! VANADIUM emulates (M6, G47, drilling cycles, M01, block delete), and a part with
//! "VANADIUM NC" in block letters to pocket with a 1/4 in tool, as DXF and as SVG, for
//! VPS IMPORT (assets/exemples/lettres.py makes them). Written once into the programs
//! folder, at the first start that has them; never again after that (the operator may
//! change or delete them).

use std::path::Path;

pub const FILES: [(&str, &[u8]); 3] = [
    (
        "essai-vanadium.nc",
        include_bytes!("../assets/exemples/essai-vanadium.nc"),
    ),
    (
        "essai-vanadium.dxf",
        include_bytes!("../assets/exemples/essai-vanadium.dxf"),
    ),
    (
        "essai-vanadium.svg",
        include_bytes!("../assets/exemples/essai-vanadium.svg"),
    ),
];

/// Present once the files were written: no more writing.
const MARK: &str = ".vanadium-exemples";

/// First time only: writes the files missing in `dir` (never replaces one), then the mark.
pub fn install(dir: &Path) -> std::io::Result<()> {
    let mark = dir.join(MARK);
    if mark.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    for (name, bytes) in FILES {
        let p = dir.join(name);
        if !p.exists() {
            std::fs::write(&p, bytes)?;
        }
    }
    std::fs::write(mark, "exemples écrits / samples written\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exemples_ecrits_une_seule_fois() {
        let dir = std::env::temp_dir().join(format!("vanadium-exemples-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // a file of the operator with the same name is never replaced
        let svg = dir.join(FILES[2].0);
        std::fs::write(&svg, "mine").unwrap();
        install(&dir).unwrap();
        let nc = dir.join(FILES[0].0);
        assert_eq!(std::fs::read(&nc).unwrap(), FILES[0].1);
        assert_eq!(std::fs::read(dir.join(FILES[1].0)).unwrap(), FILES[1].1);
        assert_eq!(std::fs::read_to_string(&svg).unwrap(), "mine");
        // later starts and updates: nothing written again, even if deleted
        std::fs::remove_file(&nc).unwrap();
        install(&dir).unwrap();
        assert!(!nc.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The DXF and the SVG: the plate contour around the letters, "DXF" / "SVG" in each.
    #[test]
    fn exemples_dxf_svg_lus() {
        use crate::drawing::{classify, load, Role, Unit};
        for (name, bytes) in &FILES[1..] {
            let d = load(name, bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(d.unit, Some(Unit::Mm), "{name}");
            let roles = classify(&d.contours);
            let n = |r: Role| roles.iter().filter(|x| **x == r).count();
            assert!(
                d.contours.len() >= 14,
                "{name}: {} contours",
                d.contours.len()
            );
            assert!(d.contours.iter().all(|c| c.is_closed), "{name}: all closed");
            assert_eq!(roles[0], Role::Outside, "{name}: the plate first");
            assert!(
                roles[1..].iter().all(|r| *r != Role::OnLine),
                "{name}: {roles:?}"
            );
            let _ = n;
        }
    }

    /// With a 1/4 in tool, letters as POCKET (holes of D kept as islands), the plate
    /// OUTSIDE: a toolpath comes out, and the program loads in the check.
    #[test]
    fn exemples_lettres_poche_quart_de_pouce() {
        use crate::drawing::{load, Imported, Role};
        use crate::vps::{generate_with, Common, Template};
        for (name, bytes) in &FILES[1..] {
            let mut d = Imported::new(name.to_string(), load(name, bytes).unwrap());
            for r in d.roles.iter_mut() {
                if *r == Role::Inside {
                    *r = Role::Pocket;
                }
            }
            let t = Template::defaults()
                .into_iter()
                .find(|t| matches!(t, Template::Import { .. }))
                .unwrap();
            let c = Common {
                tool_dia: 6.35,
                ..Default::default()
            };
            let g = generate_with(&t, &c, Some(&d)).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(g.lines.len() > 200, "{name}: {} lines", g.lines.len());
        }
    }
}
