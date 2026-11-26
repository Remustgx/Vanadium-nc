//! Messages GRBL 1.1 : rapports d'état, messages entre crochets,
//! codes temps réel et textes d'alarme / d'erreur en français.

use crate::i18n::tr;
/// Commandes temps réel GRBL 1.1 (un seul octet, hors tampon).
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
}

#[derive(Clone, Debug)]
pub struct Status {
    pub state: String,
    pub sub: String,
    pub mpos: [f64; 3],
    pub wpos: [f64; 3],
    pub wco: [f64; 3],
    pub feed: f64,
    pub spindle: f64,
    pub ov: [u32; 3], // avance, rapides, broche
    pub pins: String,
    pub acc: String,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            state: "Déconnecté".into(),
            sub: String::new(),
            mpos: [0.0; 3],
            wpos: [0.0; 3],
            wco: [0.0; 3],
            feed: 0.0,
            spindle: 0.0,
            ov: [100, 100, 100],
            pins: String::new(),
            acc: String::new(),
        }
    }
}

/// GRBL n'envoie WCO et Ov qu'à l'occasion : on garde la dernière valeur.
pub struct StatusParser {
    wco: [f64; 3],
    ov: [u32; 3],
    acc: String,
}

impl StatusParser {
    pub fn new() -> Self {
        Self { wco: [0.0; 3], ov: [100, 100, 100], acc: String::new() }
    }

    /// `<Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:...|Ov:...|A:SF|Pn:P>`
    pub fn parse(&mut self, line: &str) -> Option<Status> {
        let inner = line.strip_prefix('<')?.strip_suffix('>')?;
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

        for p in parts {
            let Some((k, v)) = p.split_once(':') else { continue };
            match k {
                "MPos" => mpos = parse3(v),
                "WPos" => wpos = parse3(v),
                "WCO" => {
                    if let Some(w) = parse3(v) {
                        self.wco = w;
                    }
                }
                "FS" => {
                    let mut it = v.split(',');
                    feed = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                    spindle = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                }
                "F" => feed = v.parse().unwrap_or(0.0),
                "Ov" => {
                    saw_ov = true;
                    let vals: Vec<u32> = v.split(',').filter_map(|s| s.parse().ok()).collect();
                    if vals.len() == 3 {
                        self.ov = [vals[0], vals[1], vals[2]];
                    }
                }
                "Pn" => pins = v.to_string(),
                "A" => acc = Some(v.to_string()),
                _ => {}
            }
        }

        // « A: » n'accompagne que le rapport « Ov: » (et il est omis quand tout est arrêté)
        if let Some(a) = acc {
            self.acc = a;
        } else if saw_ov {
            self.acc.clear();
        }
        let acc = self.acc.clone();
        let w = self.wco;
        let (m, wp) = match (mpos, wpos) {
            (Some(m), _) => (m, [m[0] - w[0], m[1] - w[1], m[2] - w[2]]),
            (None, Some(p)) => ([p[0] + w[0], p[1] + w[1], p[2] + w[2]], p),
            _ => return None,
        };
        Some(Status { state, sub, mpos: m, wpos: wp, wco: w, feed, spindle, ov: self.ov, pins, acc })
    }
}

pub fn parse3(v: &str) -> Option<[f64; 3]> {
    let vals: Vec<f64> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
    (vals.len() >= 3).then(|| [vals[0], vals[1], vals[2]])
}

#[derive(Clone, Debug)]
pub enum Msg {
    Gc(Vec<String>),
    Offset(String, [f64; 3]),
    Tlo(f64),
    Prb([f64; 3], bool),
    Text(String),
}

/// `[GC:...]`, `[G54:x,y,z]`, `[TLO:z]`, `[PRB:x,y,z:1]`, `[MSG:...]`
pub fn parse_bracket(line: &str) -> Option<Msg> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    let (k, v) = inner.split_once(':')?;
    Some(match k {
        "GC" => Msg::Gc(v.split_whitespace().map(|s| s.to_string()).collect()),
        "G54" | "G55" | "G56" | "G57" | "G58" | "G59" | "G59.1" | "G59.2" | "G59.3" | "G28" | "G30" | "G92" => {
            Msg::Offset(k.to_string(), parse3(v)?)
        }
        "TLO" => Msg::Tlo(v.trim().parse().ok()?),
        "PRB" => {
            let (p, ok) = v.rsplit_once(':')?;
            Msg::Prb(parse3(p)?, ok.trim() == "1")
        }
        _ => Msg::Text(inner.to_string()),
    })
}

/// Description d'un réglage grblHAL (réponse à `$ES`).
#[derive(Clone, Debug, PartialEq)]
pub struct HalSetting {
    pub group: u32,
    pub name: String,
    pub unit: String,
    /// 0 booléen, 1-2 champ de bits, 3 choix, 4 masque d'axes, 5 entier, 6 décimal...
    pub datatype: u32,
}

/// `SETTING:id|groupe|nom|unité|type|format|min|max` (contenu de `[...]`, `$ES` de grblHAL).
pub fn parse_hal_setting(t: &str) -> Option<(u32, HalSetting)> {
    let v = t.strip_prefix("SETTING:")?;
    let f: Vec<&str> = v.split('|').collect();
    let id = f.first()?.trim().parse().ok()?;
    Some((
        id,
        HalSetting {
            group: f.get(1).and_then(|g| g.trim().parse().ok()).unwrap_or(0),
            name: f.get(2).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())?,
            unit: f.get(3).map(|s| s.trim().to_string()).unwrap_or_default(),
            datatype: f.get(4).and_then(|d| d.trim().parse().ok()).unwrap_or(6),
        },
    ))
}

/// `SETTINGGROUP:id|parent|nom` (`$EG` de grblHAL).
pub fn parse_hal_group(t: &str) -> Option<(u32, String)> {
    let v = t.strip_prefix("SETTINGGROUP:")?;
    let f: Vec<&str> = v.split('|').collect();
    Some((f.first()?.trim().parse().ok()?, f.get(2).or(f.get(1))?.trim().to_string()))
}

/// État modal du parseur GRBL (réponse à `$G`).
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

/// (groupe, description) d'un code modal, pour l'écran CURRENT COMMANDS.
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
        "G54" | "G55" | "G56" | "G57" | "G58" | "G59" | "G59.1" | "G59.2" | "G59.3" => ("Repère pièce", "Origine pièce active"),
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

pub fn alarm_text(n: u32) -> &'static str {
    tr(alarm_fr(n))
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
        10 => "Homing : second interrupteur introuvable (axe double).",
        _ => "Alarme inconnue.",
    }
}

pub fn error_text(n: u32) -> &'static str {
    tr(error_fr(n))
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
        _ => "Erreur inconnue.",
    }
}

#[cfg(test)]
mod hal_tests {
    use super::*;

    #[test]
    fn reglages_grblhal() {
        let (id, h) = parse_hal_setting("SETTING:100|19|X-axis travel resolution|step/mm|6|###0.000|0|0").unwrap();
        assert_eq!((id, h.group, h.name.as_str(), h.unit.as_str(), h.datatype), (100, 19, "X-axis travel resolution", "step/mm", 6));
        assert_eq!(parse_hal_group("SETTINGGROUP:19|0|X-axis"), Some((19, "X-axis".to_string())));
        assert!(parse_hal_setting("MSG:x").is_none());
    }
}
