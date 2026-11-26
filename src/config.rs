//! Réglages et table d'outils, enregistrés dans ~/.config/grbl-sender/.

use crate::keys::KeyMap;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct ProbeParams {
    pub tip_d: f64,   // diamètre de la bille / de la pointe
    pub fast: f64,    // avance du 1er palpage (mm/min)
    pub slow: f64,    // avance du 2e palpage, précis (mm/min)
    pub dist: f64,    // distance max de palpage
    pub backoff: f64, // recul entre les 2 palpages
    pub clear: f64,   // dégagement en Z au-dessus du dessus
    pub depth: f64,   // profondeur sous le dessus pour palper les côtés
    pub out: f64,     // dégagement en XY pour contourner une arête
    pub plate: f64,   // épaisseur de plaque de contact (0 = palpeur 3D)
    pub dia_est: f64, // diamètre approximatif (alésage / bossage)
    pub wcs: usize,   // repère cible : 1 = G54 ... 6 = G59
}

impl Default for ProbeParams {
    fn default() -> Self {
        Self {
            tip_d: 2.0,
            fast: 150.0,
            slow: 25.0,
            dist: 15.0,
            backoff: 1.0,
            clear: 5.0,
            depth: 5.0,
            out: 15.0,
            plate: 0.0,
            dia_est: 20.0,
            wcs: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub inch: bool,
    pub jog_feed: f64,
    pub handle_feed: f64,
    pub tc_pos: [f64; 3], // position de changement d'outil (machine, mm)
    pub safe_z: f64,      // Z machine sécuritaire (G53) pour la reprise
    pub z_ref: Option<f64>, // Z machine de référence pour TOOL OFFSET MEASURE
    pub env_min: [f64; 3],
    pub env_max: [f64; 3],
    pub rapid: f64,
    pub rpm: f64,
    pub restart_clear: f64,
    pub parts: u64,
    pub last_dir: String,
    pub current_tool: u32,
    pub probe: ProbeParams,
    /// Dossier de la machine : programmes de LIST PROG.
    pub prog_dir: String,
    /// Descriptions en anglais (les boutons sont toujours en anglais).
    pub english: bool,
    /// Écrire le raccourci clavier sur les boutons.
    pub show_keys: bool,
    pub keys: KeyMap,
    /// Écran POWER UP (homing) après chaque connexion.
    pub power_up: bool,
    /// Dernier port et vitesse utilisés (repris au démarrage).
    pub port: String,
    pub baud: u32,
    /// Adresse d'une carte grblHAL réseau (port NETWORK (TCP)).
    pub tcp_addr: String,
    /// Course machine lue dans le contrôleur ($130-$132) à chaque connexion.
    pub env_auto: bool,
    /// Plage de la broche (tr/min) ; en AUTO, lue dans le contrôleur ($30 max, $31 min).
    pub spindle_auto: bool,
    pub spindle_min: f64,
    pub spindle_max: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            inch: false,
            jog_feed: 1000.0,
            handle_feed: 600.0,
            tc_pos: [-2.0, -2.0, -2.0],
            safe_z: -2.0,
            z_ref: None,
            env_min: [-300.0, -300.0, -100.0],
            env_max: [0.0, 0.0, 0.0],
            rapid: 3000.0,
            rpm: 12000.0,
            restart_clear: 5.0,
            parts: 0,
            last_dir: std::env::var("HOME").unwrap_or_else(|_| ".".into()),
            current_tool: 0,
            probe: ProbeParams::default(),
            prog_dir: default_prog_dir(),
            english: false,
            show_keys: true,
            keys: KeyMap::default(),
            power_up: true,
            port: String::new(),
            baud: 115200,
            tcp_addr: "192.168.5.1:23".into(),
            env_auto: true,
            spindle_auto: true,
            spindle_min: 0.0,
            spindle_max: 24000.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub num: u32,
    pub desc: String,
    pub dia: f64,
    pub h: f64,
    /// Nombre de dents (goujures).
    pub flutes: u32,
    /// Matériau de l'outil (carbure, HSS...).
    pub material: String,
}

/// Matériaux proposés dans la table TOOL.
pub const TOOL_MATERIALS: [&str; 6] = ["Carbure", "Carbure revêtu", "HSS", "HSS-Co (cobalt)", "Diamant (PCD)", "Autre"];

/// Dossier des programmes par défaut : ~/grbl-programmes
pub fn default_prog_dir() -> String {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join("grbl-programmes").to_string_lossy().to_string()
}

pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config/grbl-sender")
}

fn f3(v: &[f64; 3]) -> String {
    format!("{},{},{}", v[0], v[1], v[2])
}

fn p3(s: &str) -> Option<[f64; 3]> {
    let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

impl Settings {
    pub fn to_text(&self) -> String {
        let p = &self.probe;
        let z_ref = self.z_ref.map(|v| v.to_string()).unwrap_or_default();
        let mut s = format!(
            "inch={}\njog_feed={}\nhandle_feed={}\ntc_pos={}\nsafe_z={}\nz_ref={}\nenv_min={}\nenv_max={}\nrapid={}\nrpm={}\nrestart_clear={}\nparts={}\nlast_dir={}\ncurrent_tool={}\n\
             p_tip_d={}\np_fast={}\np_slow={}\np_dist={}\np_backoff={}\np_clear={}\np_depth={}\np_out={}\np_plate={}\np_dia_est={}\np_wcs={}\n",
            self.inch, self.jog_feed, self.handle_feed, f3(&self.tc_pos), self.safe_z, z_ref,
            f3(&self.env_min), f3(&self.env_max), self.rapid, self.rpm, self.restart_clear, self.parts,
            self.last_dir, self.current_tool, p.tip_d, p.fast, p.slow, p.dist, p.backoff, p.clear,
            p.depth, p.out, p.plate, p.dia_est, p.wcs
        );
        s += &format!("prog_dir={}\nenglish={}\nshow_keys={}\n", self.prog_dir, self.english, self.show_keys);
        s += &format!("power_up={}\nport={}\nbaud={}\ntcp_addr={}\nenv_auto={}\nspindle_auto={}\nspindle_min={}\nspindle_max={}\n", self.power_up, self.port, self.baud, self.tcp_addr, self.env_auto, self.spindle_auto, self.spindle_min, self.spindle_max);
        s += &self.keys.to_text();
        s
    }

    pub fn from_text(t: &str) -> Self {
        let m: HashMap<&str, &str> = t.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim(), v.trim())).collect();
        let d = Self::default();
        let f = |k: &str, def: f64| m.get(k).and_then(|v| v.parse().ok()).unwrap_or(def);
        let v3 = |k: &str, def: [f64; 3]| m.get(k).and_then(|v| p3(v)).unwrap_or(def);
        let dp = ProbeParams::default();
        Self {
            inch: m.get("inch").map(|v| *v == "true").unwrap_or(d.inch),
            jog_feed: f("jog_feed", d.jog_feed),
            handle_feed: f("handle_feed", d.handle_feed),
            tc_pos: v3("tc_pos", d.tc_pos),
            safe_z: f("safe_z", d.safe_z),
            z_ref: m.get("z_ref").and_then(|v| v.parse().ok()),
            env_min: v3("env_min", d.env_min),
            env_max: v3("env_max", d.env_max),
            rapid: f("rapid", d.rapid),
            rpm: f("rpm", d.rpm),
            restart_clear: f("restart_clear", d.restart_clear),
            parts: m.get("parts").and_then(|v| v.parse().ok()).unwrap_or(0),
            last_dir: m.get("last_dir").map(|v| v.to_string()).unwrap_or(d.last_dir),
            current_tool: m.get("current_tool").and_then(|v| v.parse().ok()).unwrap_or(0),
            english: m.get("english").map(|v| *v == "true").unwrap_or(false),
            show_keys: m.get("show_keys").map(|v| *v == "true").unwrap_or(true),
            keys: KeyMap::from_lines(|k| m.get(k).copied()),
            power_up: m.get("power_up").map(|v| *v != "false").unwrap_or(true),
            port: m.get("port").map(|v| v.to_string()).unwrap_or_default(),
            baud: m.get("baud").and_then(|v| v.parse().ok()).unwrap_or(115200),
            env_auto: m.get("env_auto").map(|v| *v != "false").unwrap_or(true),
            spindle_auto: m.get("spindle_auto").map(|v| *v != "false").unwrap_or(true),
            spindle_min: f("spindle_min", d.spindle_min),
            spindle_max: f("spindle_max", d.spindle_max),
            tcp_addr: m.get("tcp_addr").filter(|v| !v.is_empty()).map(|v| v.to_string()).unwrap_or_else(|| "192.168.5.1:23".into()),
            prog_dir: m.get("prog_dir").filter(|v| !v.is_empty()).map(|v| v.to_string()).unwrap_or(d.prog_dir.clone()),
            probe: ProbeParams {
                tip_d: f("p_tip_d", dp.tip_d),
                fast: f("p_fast", dp.fast),
                slow: f("p_slow", dp.slow),
                dist: f("p_dist", dp.dist),
                backoff: f("p_backoff", dp.backoff),
                clear: f("p_clear", dp.clear),
                depth: f("p_depth", dp.depth),
                out: f("p_out", dp.out),
                plate: f("p_plate", dp.plate),
                dia_est: f("p_dia_est", dp.dia_est),
                wcs: m.get("p_wcs").and_then(|v| v.parse().ok()).unwrap_or(1),
            },
        }
    }
}

pub fn default_tools() -> Vec<Tool> {
    vec![
        Tool { num: 1, desc: "Fraise 1/4 po".into(), dia: 6.35, h: 0.0, flutes: 2, material: "Carbure".into() },
        Tool { num: 2, desc: "Fraise 1/8 po".into(), dia: 3.175, h: 0.0, flutes: 2, material: "Carbure".into() },
        Tool { num: 3, desc: "Foret à centrer 90°".into(), dia: 6.0, h: 0.0, flutes: 2, material: "HSS".into() },
    ]
}

/// Une ligne par outil : `num;dia;h;dents;matériau;description`.
pub fn tools_to_text(tools: &[Tool]) -> String {
    let clean = |t: &str| t.replace([';', '\n'], " ");
    tools
        .iter()
        .map(|t| format!("{};{};{};{};{};{}\n", t.num, t.dia, t.h, t.flutes, clean(&t.material), clean(&t.desc)))
        .collect()
}

/// Lit aussi l'ancien format à 4 champs (`num;dia;h;description`).
pub fn tools_from_text(t: &str) -> Vec<Tool> {
    t.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            let num = f.first()?.trim().parse().ok()?;
            let dia = f.get(1)?.trim().parse().ok()?;
            let h = f.get(2)?.trim().parse().ok()?;
            let new_fmt = f.len() >= 6 && f[3].trim().parse::<u32>().is_ok();
            Some(if new_fmt {
                Tool { num, dia, h, flutes: f[3].trim().parse().unwrap_or(2), material: f[4].trim().to_string(), desc: f[5..].join(" ") }
            } else {
                Tool { num, dia, h, flutes: 2, material: "Carbure".into(), desc: f.get(3..).map(|r| r.join(" ")).unwrap_or_default() }
            })
        })
        .collect()
}

/// Texte complet utilisé pour savoir s'il faut réenregistrer.
pub fn snapshot(s: &Settings, tools: &[Tool]) -> String {
    format!("{}\n---\n{}", s.to_text(), tools_to_text(tools))
}

pub fn load() -> (Settings, Vec<Tool>) {
    let d = dir();
    let s = std::fs::read_to_string(d.join("settings.txt")).map(|t| Settings::from_text(&t)).unwrap_or_default();
    let tools = std::fs::read_to_string(d.join("tools.txt"))
        .map(|t| tools_from_text(&t))
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(default_tools);
    (s, tools)
}

pub fn save(s: &Settings, tools: &[Tool]) -> std::io::Result<()> {
    let d = dir();
    std::fs::create_dir_all(&d)?;
    std::fs::write(d.join("settings.txt"), s.to_text())?;
    std::fs::write(d.join("tools.txt"), tools_to_text(tools))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour() {
        let mut s = Settings::default();
        s.inch = true;
        s.z_ref = Some(-12.5);
        s.tc_pos = [-1.0, -2.0, -3.0];
        s.probe.wcs = 3;
        s.prog_dir = "/tmp/progs".into();
        s.english = true;
        s.show_keys = false;
        s.keys.set(crate::keys::Action::CycleStart, 0, crate::keys::Combo::parse("Ctrl+Enter"));
        assert_eq!(Settings::from_text(&s.to_text()), s);
        let t = default_tools();
        assert_eq!(tools_from_text(&tools_to_text(&t)), t);
    }

    #[test]
    fn ancien_format_outils() {
        let v = tools_from_text("1;6.35;0.5;Fraise 1/4 po 2 dents\n2;3;0;\n");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].desc, "Fraise 1/4 po 2 dents");
        assert_eq!((v[0].flutes, v[0].material.as_str()), (2, "Carbure"));
        assert!((v[0].h - 0.5).abs() < 1e-12);
        let mut n = v[0].clone();
        n.flutes = 4;
        n.material = "HSS".into();
        assert_eq!(tools_from_text(&tools_to_text(&[n.clone()])), vec![n]);
    }
}

/// Une note de la liste BUGS (bandeau du haut).
#[derive(Clone, Debug, PartialEq)]
pub struct Bug {
    pub done: bool,
    pub text: String,
}

/// bugs.txt : une note par ligne, « [ ] texte » ou « [x] texte ».
pub fn bugs_from_text(t: &str) -> Vec<Bug> {
    t.lines()
        .filter_map(|l| {
            let l = l.trim_end();
            if let Some(r) = l.strip_prefix("[x] ").or_else(|| l.strip_prefix("[X] ")) {
                Some(Bug { done: true, text: r.to_string() })
            } else if let Some(r) = l.strip_prefix("[ ] ") {
                Some(Bug { done: false, text: r.to_string() })
            } else {
                (!l.trim().is_empty()).then(|| Bug { done: false, text: l.trim().to_string() })
            }
        })
        .collect()
}

pub fn bugs_to_text(b: &[Bug]) -> String {
    b.iter().map(|b| format!("[{}] {}\n", if b.done { 'x' } else { ' ' }, b.text.replace('\n', " "))).collect()
}

pub fn load_bugs() -> Vec<Bug> {
    std::fs::read_to_string(dir().join("bugs.txt")).map(|t| bugs_from_text(&t)).unwrap_or_default()
}

pub fn save_bugs(b: &[Bug]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir())?;
    std::fs::write(dir().join("bugs.txt"), bugs_to_text(b))
}

#[cfg(test)]
mod bug_tests {
    use super::*;

    #[test]
    fn liste_bugs() {
        let b = vec![Bug { done: false, text: "HOME ALL grisé".into() }, Bug { done: true, text: "icône".into() }];
        assert_eq!(bugs_from_text(&bugs_to_text(&b)), b);
        assert_eq!(bugs_from_text("note libre\n\n")[0].text, "note libre");
    }
}

/// Macro modifiée par l'utilisateur (~/.config/grbl-sender/macros/<nom>.nc), ou None.
pub fn load_macro(name: &str) -> Option<String> {
    std::fs::read_to_string(dir().join("macros").join(format!("{name}.nc"))).ok()
}

pub fn save_macro(name: &str, text: &str) -> std::io::Result<()> {
    let d = dir().join("macros");
    std::fs::create_dir_all(&d)?;
    std::fs::write(d.join(format!("{name}.nc")), text)
}

/// Revient à la macro par défaut.
pub fn delete_macro(name: &str) -> std::io::Result<()> {
    let p = dir().join("macros").join(format!("{name}.nc"));
    if p.exists() {
        std::fs::remove_file(p)?;
    }
    Ok(())
}
