//! GRBL 1.1 messages: status reports, bracketed messages,
//! realtime codes and alarm / error texts.

use crate::core::axes::{parse_n, AxisMap};
use crate::core::caps::Firmware;
use crate::i18n::tr;
/// GRBL 1.1 realtime commands (a single byte, outside the buffer).
pub mod rt {
    pub const SOFT_RESET: u8 = 0x18;
    pub const FEED_HOLD: u8 = b'!';
    pub const CYCLE_START: u8 = b'~';
    pub const JOG_CANCEL: u8 = 0x85;
    pub const FEED_100: u8 = 0x90;
    pub const FEED_PLUS_10: u8 = 0x91;
    pub const FEED_MINUS_10: u8 = 0x92;
    pub const RAPID_100: u8 = 0x95;
    pub const RAPID_50: u8 = 0x96;
    pub const RAPID_25: u8 = 0x97;
    pub const SPINDLE_100: u8 = 0x99;
    pub const SPINDLE_PLUS_10: u8 = 0x9A;
    pub const SPINDLE_MINUS_10: u8 = 0x9B;
    /// Spindle output off, only during a FEED HOLD (a second one switches it on again).
    pub const SPINDLE_STOP: u8 = 0x9E;
}

#[derive(Clone, Debug)]
pub struct Status {
    pub state: String,
    pub sub: String,
    pub mpos: [f64; 3],
    pub wpos: [f64; 3],
    pub wco: [f64; 3],
    /// A, B, C (degrees): machine and work position. 0 when the axis is absent.
    pub rm: [f64; 3],
    pub rw: [f64; 3],
    pub feed: f64,
    pub spindle: f64,
    pub ov: [u32; 3], // feed, rapids, spindle
    pub pins: String,
    pub acc: String,
    /// Torch height control in the board (grblHAL plasma plugin): arc voltage and its
    /// letters (A arc ok, T torch, E enabled, R following, V / H locked).
    pub thc: Option<(f64, String)>,
    /// Spindle speed measured by an encoder (grblHAL).
    pub rpm_real: Option<f64>,
    /// Mach3 USB board: raw inputs, inputs that changed since the last report, outputs,
    /// spindle command (0-1000), state of the board, blocks waiting.
    pub board: Option<[u32; 6]>,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            state: "Déconnecté".into(),
            sub: String::new(),
            mpos: [0.0; 3],
            wpos: [0.0; 3],
            wco: [0.0; 3],
            rm: [0.0; 3],
            rw: [0.0; 3],
            feed: 0.0,
            spindle: 0.0,
            ov: [100, 100, 100],
            pins: String::new(),
            acc: String::new(),
            thc: None,
            rpm_real: None,
            board: None,
        }
    }
}

/// GRBL only sends WCO and Ov occasionally: the last value is kept.
/// mm per inch: reports of a board set to inches ($13=1) are turned into mm.
pub const INCH: f64 = 25.4;

impl Status {
    /// Linear positions and feed times `k` (A B C stay in degrees).
    pub fn scale(&mut self, k: f64) {
        for a in [&mut self.mpos, &mut self.wpos, &mut self.wco] {
            for v in a.iter_mut() {
                *v *= k;
            }
        }
        self.feed *= k;
    }
}

impl Msg {
    /// Linear values times `k`: origins, tool length, probe position (A B C unchanged).
    pub fn scale(self, k: f64) -> Msg {
        match self {
            Msg::Offset(n, l, r) => Msg::Offset(n, l.map(|v| v * k), r),
            Msg::Tlo(v) => Msg::Tlo(v * k),
            Msg::Prb(p, ok) => Msg::Prb(p.map(|v| v * k), ok),
            m => m,
        }
    }
}

pub struct StatusParser {
    wco: [f64; 3],
    rwco: [f64; 3],
    /// Report columns → axes (from the capabilities).
    pub map: AxisMap,
    ov: [u32; 3],
    acc: String,
}

impl StatusParser {
    pub fn new() -> Self {
        Self {
            wco: [0.0; 3],
            rwco: [0.0; 3],
            map: AxisMap::default(),
            ov: [100, 100, 100],
            acc: String::new(),
        }
    }

    /// `<Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:...|Ov:...|A:SF|Pn:P>`
    /// (`F:feed` without variable spindle, `WPos:` with $10 set so)
    /// or the old format `<Idle,MPos:0.0000,0.0000,0.0000,WPos:0.0000,0.0000,0.0000>`.
    pub fn parse(&mut self, line: &str) -> Option<Status> {
        let inner = line.strip_prefix('<')?.strip_suffix('>')?;
        let fixed;
        let inner = if inner.contains('|') {
            inner
        } else {
            fixed = old_format(inner);
            fixed.as_str()
        };
        let mut parts = inner.split('|');
        let full_state = parts.next()?;
        let (state, sub) = match full_state.split_once(':') {
            Some((a, b)) => (a.to_string(), b.to_string()),
            None => (full_state.to_string(), String::new()),
        };
        let (mut mpos, mut wpos) = (None, None);
        let (mut feed, mut spindle) = (0.0, 0.0);
        let mut pins = String::new();
        let mut acc: Option<String> = None;
        let mut saw_ov = false;
        let mut thc = None;
        let mut rpm_real = None;
        let mut board = None;

        for p in parts {
            let Some((k, v)) = p.split_once(':') else {
                continue;
            };
            match k {
                "MPos" => mpos = self.map.split(&parse_n(v)),
                "WPos" => wpos = self.map.split(&parse_n(v)),
                "WCO" => {
                    if let Some((w, r)) = self.map.split(&parse_n(v)) {
                        self.wco = w;
                        self.rwco = r;
                    }
                }
                "FS" => {
                    let mut it = v.split(',');
                    feed = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                    spindle = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                    rpm_real = it.next().and_then(|s| s.parse().ok());
                }
                "F" => feed = v.parse().unwrap_or(0.0),
                "Ov" => {
                    saw_ov = true;
                    let vals: Vec<u32> = v.split(',').filter_map(|s| s.parse().ok()).collect();
                    if vals.len() == 3 {
                        self.ov = [vals[0], vals[1], vals[2]];
                    }
                }
                "Bd" => {
                    let l: Vec<u32> = v.split(',').filter_map(|s| s.parse().ok()).collect();
                    board = l.try_into().ok();
                }
                "Pn" => pins = v.to_string(),
                "A" => acc = Some(v.to_string()),
                "THC" => {
                    let (volts, f) = v.split_once(',').unwrap_or((v, ""));
                    thc = volts.parse().ok().map(|x| (x, f.to_string()));
                }
                _ => {}
            }
        }

        // "A:" only comes with the "Ov:" report (and is omitted when everything is off)
        if let Some(a) = acc {
            self.acc = a;
        } else if saw_ov {
            self.acc.clear();
        }
        let acc = self.acc.clone();
        let sub3 = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let add3 = |a: [f64; 3], b: [f64; 3]| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
        // both positions ($10 = 3): the work offset is their difference
        if let (Some(m), Some(p)) = (mpos, wpos) {
            self.wco = sub3(m.0, p.0);
            self.rwco = sub3(m.1, p.1);
        }
        let (w, rw) = (self.wco, self.rwco);
        let ((m, rm), (wp, rwp)) = match (mpos, wpos) {
            (Some(m), _) => (m, (sub3(m.0, w), sub3(m.1, rw))),
            (None, Some(p)) => ((add3(p.0, w), add3(p.1, rw)), p),
            _ => return None,
        };
        Some(Status {
            state,
            sub,
            mpos: m,
            wpos: wp,
            wco: w,
            rm,
            rw: rwp,
            feed,
            spindle,
            ov: self.ov,
            pins,
            acc,
            thc,
            rpm_real,
            board,
        })
    }
}

/// Old comma format (GRBL 0.9) → `|` format:
/// "Idle,MPos:1,2,3,WPos:4,5,6" → "Idle|MPos:1,2,3|WPos:4,5,6".
fn old_format(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let parts: Vec<&str> = inner.split(',').collect();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            let starts_key = p
                .split_once(':')
                .is_some_and(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic()));
            out.push(if starts_key { '|' } else { ',' });
        }
        out.push_str(p);
    }
    out
}

pub fn parse3(v: &str) -> Option<[f64; 3]> {
    let vals: Vec<f64> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
    (vals.len() >= 3).then(|| [vals[0], vals[1], vals[2]])
}

#[derive(Clone, Debug)]
pub enum Msg {
    Gc(Vec<String>),
    /// X Y Z, then A B C.
    Offset(String, [f64; 3], [f64; 3]),
    Tlo(f64),
    Prb([f64; 3], bool),
    Text(String),
}

/// `[GC:...]`, `[G54:x,y,z]`, `[TLO:z]`, `[PRB:x,y,z:1]`, `[MSG:...]`
#[cfg(test)]
pub fn parse_bracket(line: &str) -> Option<Msg> {
    parse_bracket_axes(line, &AxisMap::default())
}

/// Same, with the axes of the controller (`[G54:x,y,z,a]`).
pub fn parse_bracket_axes(line: &str, map: &AxisMap) -> Option<Msg> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    let (k, v) = inner.split_once(':')?;
    Some(match k {
        "GC" => Msg::Gc(v.split_whitespace().map(|s| s.to_string()).collect()),
        "G54" | "G55" | "G56" | "G57" | "G58" | "G59" | "G59.1" | "G59.2" | "G59.3" | "G28"
        | "G30" | "G92" => {
            let (l, r) = map.split(&parse_n(v))?;
            Msg::Offset(k.to_string(), l, r)
        }
        "TLO" => Msg::Tlo(v.trim().parse().ok()?),
        "PRB" => {
            let (p, ok) = v.rsplit_once(':')?;
            Msg::Prb(parse3(p)?, ok.trim() == "1")
        }
        _ => Msg::Text(inner.to_string()),
    })
}

/// Description of a grblHAL setting (reply to `$ES`).
#[derive(Clone, Debug, PartialEq)]
pub struct HalSetting {
    pub group: u32,
    pub name: String,
    pub unit: String,
    /// 0 boolean, 1-2 bitfield, 3 choice, 4 axis mask, 5 integer, 6 decimal...
    pub datatype: u32,
}

/// `SETTING:id|group|name|unit|type|format|min|max` (content of `[...]`, grblHAL `$ES`).
pub fn parse_hal_setting(t: &str) -> Option<(u32, HalSetting)> {
    let v = t.strip_prefix("SETTING:")?;
    let f: Vec<&str> = v.split('|').collect();
    let id = f.first()?.trim().parse().ok()?;
    Some((
        id,
        HalSetting {
            group: f.get(1).and_then(|g| g.trim().parse().ok()).unwrap_or(0),
            name: f
                .get(2)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())?,
            unit: f.get(3).map(|s| s.trim().to_string()).unwrap_or_default(),
            datatype: f.get(4).and_then(|d| d.trim().parse().ok()).unwrap_or(6),
        },
    ))
}

/// `SETTINGGROUP:id|parent|name` (grblHAL `$EG`).
pub fn parse_hal_group(t: &str) -> Option<(u32, String)> {
    let v = t.strip_prefix("SETTINGGROUP:")?;
    let f: Vec<&str> = v.split('|').collect();
    Some((
        f.first()?.trim().parse().ok()?,
        f.get(2).or(f.get(1))?.trim().to_string(),
    ))
}

/// Modal state of the GRBL parser (reply to `$G`).
#[derive(Clone, Debug, Default)]
pub struct Modal {
    pub words: Vec<String>,
}

impl Modal {
    pub fn has(&self, w: &str) -> bool {
        self.words.iter().any(|x| x == w)
    }
    pub fn inch(&self) -> bool {
        self.has("G20")
    }
    pub fn wcs(&self) -> String {
        self.words
            .iter()
            .find(|w| w.starts_with("G5") && (w.len() == 3 || w.starts_with("G59.")) && w != &"G53")
            .cloned()
            .unwrap_or_else(|| "G54".into())
    }
}

/// (group, description) of a modal code, for the CURRENT COMMANDS screen.
pub fn describe(w: &str) -> (&'static str, &'static str) {
    let (g, d) = describe_fr(w);
    (tr(g), tr(d))
}

fn describe_fr(w: &str) -> (&'static str, &'static str) {
    match w {
        "G0" => ("Mouvement", "Rapide"),
        "G1" => ("Mouvement", "Linéaire"),
        "G2" => ("Mouvement", "Arc horaire"),
        "G3" => ("Mouvement", "Arc anti-horaire"),
        "G38.2" | "G38.3" | "G38.4" | "G38.5" => ("Mouvement", "Palpage"),
        "G80" => ("Mouvement", "Annulé"),
        "G54" | "G55" | "G56" | "G57" | "G58" | "G59" | "G59.1" | "G59.2" | "G59.3" => {
            ("Repère pièce", "Origine pièce active")
        }
        "G17" => ("Plan", "XY"),
        "G18" => ("Plan", "XZ"),
        "G19" => ("Plan", "YZ"),
        "G20" => ("Unités", "Pouces"),
        "G21" => ("Unités", "Millimètres"),
        "G90" => ("Distance", "Absolue"),
        "G91" => ("Distance", "Incrémentale"),
        "G91.1" => ("Arcs IJK", "Incrémental"),
        "G93" => ("Mode d'avance", "Inverse du temps"),
        "G94" => ("Mode d'avance", "Unités / minute"),
        "G40" => ("Comp. de rayon", "Annulée"),
        "G43.1" => ("Longueur d'outil", "Dynamique (G43.1)"),
        "G49" => ("Longueur d'outil", "Annulée"),
        "G61" => ("Contrôle", "Arrêt exact"),
        "M0" => ("Programme", "Pause"),
        "M1" => ("Programme", "Arrêt optionnel"),
        "M2" | "M30" => ("Programme", "Fin"),
        "M3" => ("Broche", "Horaire (FWD)"),
        "M4" => ("Broche", "Anti-horaire (REV)"),
        "M5" => ("Broche", "Arrêt"),
        "M7" => ("Arrosage", "Brouillard"),
        "M8" => ("Arrosage", "Liquide"),
        "M9" => ("Arrosage", "Arrêt"),
        _ => match w.chars().next() {
            Some('T') => ("Outil", "Numéro d'outil"),
            Some('F') => ("Avance", "Avance programmée"),
            Some('S') => ("Broche", "Vitesse programmée"),
            _ => ("", ""),
        },
    }
}

/// Alarms where the machine position stays good (#65): soft limit, probe failures.
/// Any other code (hard limit, reset in motion, homing, e-stop, unknown) may lose it.
pub fn alarm_keeps_position(n: u32) -> bool {
    matches!(n, 2 | 4 | 5)
}

/// Alarms from 10 on: each firmware has its own list.
fn alarm_board(n: u32, fw: Firmware) -> Option<String> {
    Some(match (fw, n) {
        (Firmware::GrblHal, 10) => crate::t!(
            "Arrêt d'urgence actif : relâche le bouton, puis RESET.",
            "Emergency stop active: release the button, then RESET."
        ),
        (Firmware::GrblHal, 11) => crate::t!(
            "Homing obligatoire : fais ZERO RET.",
            "Homing required: do ZERO RET."
        ),
        (Firmware::GrblHal, 12) => crate::t!(
            "Un fin de course est appuyé : dégage l'axe.",
            "A limit switch is pressed: move the axis off it."
        ),
        (Firmware::GrblHal, 13) => crate::t!(
            "Protection du palpeur : contact pendant un mouvement.",
            "Probe protection: contact during a move."
        ),
        (Firmware::GrblHal, 14) => crate::t!(
            "La broche n'a pas atteint sa vitesse à temps.",
            "The spindle did not reach its speed in time."
        ),
        (Firmware::GrblHal, 15) => crate::t!(
            "Homing : second interrupteur introuvable (axe double).",
            "Homing: second switch not found (dual axis)."
        ),
        (Firmware::GrblHal, 16) => crate::t!(
            "L'autotest de la carte a échoué.",
            "The self-test of the board failed."
        ),
        (Firmware::GrblHal, 17) => crate::t!(
            "Défaut d'un moteur ou de son pilote.",
            "Fault of a motor or its driver."
        ),
        (Firmware::GrblHal, 18) => crate::t!(
            "Homing mal configuré dans la carte.",
            "Homing badly configured in the board."
        ),
        (Firmware::GrblHal, 19) => crate::t!(
            "Pas de réponse du variateur (Modbus).",
            "No answer from the spindle drive (Modbus)."
        ),
        (Firmware::GrblHal, 20) => crate::t!(
            "Module d'entrées / sorties sans réponse.",
            "Input / output expander does not answer."
        ),
        (Firmware::GrblHal, 21) => crate::t!(
            "Mémoire des réglages en défaut.",
            "Settings memory failure."
        ),
        (Firmware::GrblHal, 22) => crate::t!(
            "Tampon de réception plein : des lignes ont été perdues.",
            "Receive buffer full: lines were lost."
        ),
        (Firmware::FluidNc, 10) => {
            crate::t!("Commande de broche en échec.", "Spindle control failed.")
        }
        (Firmware::FluidNc, 11) => crate::t!(
            "Une entrée est déjà active au démarrage : regarde MACHINE › DIAGNOSTIC.",
            "An input is already active at start-up: see MACHINE › DIAGNOSTIC."
        ),
        (Firmware::FluidNc, 12) => crate::t!(
            "Fin de course ambigu : la carte ne sait pas quel côté est touché.",
            "Ambiguous limit switch: the board cannot tell which side is touched."
        ),
        (Firmware::FluidNc, 13) => crate::t!("Arrêt immédiat demandé.", "Hard stop asked for."),
        (Firmware::FluidNc, 14) => crate::t!(
            "Homing pas fait : fais ZERO RET.",
            "Not homed: do ZERO RET."
        ),
        (Firmware::FluidNc, 15) => crate::t!("Démarrage de la carte.", "The board is starting."),
        (Firmware::FluidNc, 16) => crate::t!(
            "Le module d'entrées / sorties a redémarré.",
            "The input / output expander restarted."
        ),
        (Firmware::FluidNc, 17) => crate::t!("Erreur dans le G-code.", "Error in the G-code."),
        (Firmware::FluidNc, 18) => crate::t!(
            "Fin de course touché pendant un palpage.",
            "Limit switch hit while probing."
        ),
        // only GRBL 1.1 gives this meaning to 10
        (Firmware::GrblHal | Firmware::FluidNc, 10..=89) => crate::t!(
            "Alarme {n} inconnue (code propre à ce contrôleur).",
            "Unknown alarm {n} (code specific to this controller)."
        ),
        _ => return None,
    })
}

/// Text of an alarm; an unknown code is shown with its number.
pub fn alarm_text(n: u32, fw: Firmware) -> String {
    if let Some(t) = alarm_board(n, fw) {
        return t;
    }
    match alarm_fr(n) {
        "" => crate::t!(
            "Alarme {n} inconnue (code propre à ce contrôleur).",
            "Unknown alarm {n} (code specific to this controller)."
        ),
        f => tr(f).to_string(),
    }
}

fn alarm_fr(n: u32) -> &'static str {
    match n {
        1 => "Limite matérielle déclenchée. Position probablement perdue : refaire le homing.",
        2 => "Limite logicielle : la cible dépasse la course machine. Position conservée.",
        3 => "Reset pendant un mouvement. Position probablement perdue : refaire le homing.",
        4 => "Palpage : le palpeur était déjà déclenché au départ.",
        5 => "Palpage : aucun contact dans la distance programmée.",
        6 => "Homing : reset pendant le cycle de homing.",
        7 => "Homing : porte de sécurité ouverte pendant le homing.",
        8 => "Homing : impossible de dégager l'interrupteur (augmenter $27).",
        9 => "Homing : interrupteur introuvable dans la course de recherche.",
        90 => "Arrêt d'urgence de la carte Mach3.",
        91 => "La carte Mach3 s'est arrêtée ou a perdu des pas : refais le homing.",
        10 => "Homing : second interrupteur introuvable (axe double).",
        _ => "",
    }
}

/// Text of an error; an unknown code is shown with its number.
pub fn error_text(n: u32) -> String {
    match error_fr(n) {
        "" => crate::t!(
            "Code {n} inconnu (erreur propre à ce contrôleur).",
            "Unknown code {n} (error specific to this controller)."
        ),
        f => tr(f).to_string(),
    }
}

fn error_fr(n: u32) -> &'static str {
    match n {
        1 => "Mot G-code sans lettre.",
        2 => "Valeur numérique manquante ou invalide.",
        3 => "Commande $ inconnue.",
        4 => "Valeur négative non permise.",
        5 => "Homing désactivé ($22=0).",
        6 => "Impulsion de pas trop courte (minimum 3 µs).",
        7 => "Lecture EEPROM échouée : valeurs par défaut restaurées.",
        8 => "Commande $ permise seulement à l'arrêt (Idle).",
        9 => "G-code bloqué en alarme ou en jog : faire $X ou $H.",
        10 => "Limites logicielles impossibles sans homing.",
        11 => "Ligne trop longue.",
        12 => "Réglage au-delà de la fréquence de pas maximale.",
        13 => "Porte de sécurité ouverte.",
        14 => "Ligne trop longue pour l'EEPROM.",
        15 => "Jog hors de la course machine.",
        16 => "Commande de jog invalide.",
        17 => "Mode laser : sortie PWM requise.",
        20 => "Commande G-code non supportée par GRBL.",
        21 => "Deux commandes du même groupe modal dans le bloc.",
        22 => "Avance F non définie.",
        23 => "Valeur entière requise.",
        24 => "Deux commandes utilisent les axes dans le même bloc.",
        25 => "Mot répété dans le bloc.",
        26 => "Axes manquants pour cette commande.",
        27 => "Numéro de ligne N invalide.",
        28 => "Mot P ou L manquant.",
        29 => "Repère non supporté (G54 à G59 seulement).",
        30 => "G53 exige G0 ou G1.",
        31 => "Axes inutilisés avec G80 actif.",
        32 => "Arc sans axes dans le plan choisi.",
        33 => "Cible invalide (arc impossible ou palpage sur place).",
        34 => "Erreur de géométrie d'arc (rayon R).",
        35 => "Arc sans I, J ou K dans le plan.",
        36 => "Mots inutilisés dans le bloc.",
        37 => "G43.1 permis seulement sur l'axe Z.",
        38 => "Numéro d'outil trop grand.",
        _ => "",
    }
}

#[cfg(test)]
mod format_tests {
    use super::*;

    #[test]
    fn statut_wpos_et_ancien_format() {
        // both positions ($10 = 3): the work offset is their difference
        let mut p = StatusParser::new();
        let s = p
            .parse("<Idle|MPos:10.000,20.000,-5.000|WPos:0.000,5.000,1.000|F:1200>")
            .unwrap();
        assert_eq!(
            (s.state.as_str(), s.mpos, s.wpos),
            ("Idle", [10.0, 20.0, -5.0], [0.0, 5.0, 1.0])
        );
        assert_eq!(s.wco, [10.0, 15.0, -6.0]);
        assert_eq!(s.feed, 1200.0);
        // old comma format
        let o = p
            .parse("<Run,MPos:1.0000,2.0000,3.0000,WPos:0.5000,1.5000,2.5000>")
            .unwrap();
        assert_eq!(
            (o.state.as_str(), o.mpos, o.wpos),
            ("Run", [1.0, 2.0, 3.0], [0.5, 1.5, 2.5])
        );
        // GRBL format unchanged
        let g = StatusParser::new()
            .parse("<Jog|MPos:1.000,2.000,3.000|FS:500,0|WCO:1.000,1.000,1.000>")
            .unwrap();
        assert_eq!(
            (g.state.as_str(), g.wpos, g.feed),
            ("Jog", [0.0, 1.0, 2.0], 500.0)
        );
    }
}

#[cfg(test)]
mod hal_tests {
    use super::*;

    #[test]
    fn reglages_grblhal() {
        let (id, h) =
            parse_hal_setting("SETTING:100|19|X-axis travel resolution|step/mm|6|###0.000|0|0")
                .unwrap();
        assert_eq!(
            (id, h.group, h.name.as_str(), h.unit.as_str(), h.datatype),
            (100, 19, "X-axis travel resolution", "step/mm", 6)
        );
        assert_eq!(
            parse_hal_group("SETTINGGROUP:19|0|X-axis"),
            Some((19, "X-axis".to_string()))
        );
        assert!(parse_hal_setting("MSG:x").is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3, 4 and 5 axes in the status report: the first three are read, nothing breaks;
    /// unknown fields are ignored.
    #[test]
    fn rapport_3_4_5_axes_et_champs_inconnus() {
        let mut p = StatusParser::new();
        for (line, want) in [
            ("<Idle|MPos:1.000,2.000,3.000|FS:0,0>", [1.0, 2.0, 3.0]),
            (
                "<Run|MPos:1.000,2.000,3.000,90.000|FS:500,0|Bf:15,128>",
                [1.0, 2.0, 3.0],
            ),
            (
                "<Jog|MPos:4.000,5.000,6.000,4.000,5.000|Bf:15,255|Ln:12|XX:what|FS:300,0>",
                [4.0, 5.0, 6.0],
            ),
        ] {
            let st = p.parse(line).unwrap_or_else(|| panic!("{line}"));
            assert_eq!(st.mpos, want, "{line}");
        }
        // malformed: no panic, position not invented
        for bad in ["<Idle|MPos:1,2>", "<>", "<Idle|MPos:a,b,c|FS:x>"] {
            if let Some(st) = p.parse(bad) {
                assert_ne!(st.mpos, [1.0, 2.0, 0.0], "{bad}");
            }
        }
        assert!(p.parse("garbage").is_none());
    }

    #[test]
    fn messages_et_codes_inconnus() {
        assert!(matches!(
            parse_bracket("[JSON:{\"a\":1}]"),
            Some(Msg::Text(_))
        ));
        assert!(matches!(parse_bracket("[CLUSTER:16]"), Some(Msg::Text(_))));
        assert!(error_text(250).contains("250"));
        assert!(alarm_text(99, Firmware::Grbl).contains("99"));
        // the same number does not mean the same thing on every board
        assert!(alarm_text(10, Firmware::Grbl).contains("second"));
        assert!(alarm_text(10, Firmware::GrblHal).contains("urgence"));
        assert!(alarm_text(10, Firmware::FluidNc).contains("roche"));
        assert!(alarm_text(40, Firmware::GrblHal).contains("40"));
        assert_eq!(
            alarm_text(1, Firmware::GrblHal),
            alarm_text(1, Firmware::Grbl)
        );
        assert!(
            !error_text(9).contains("inconnu"),
            "known code keeps its text"
        );
    }
}
