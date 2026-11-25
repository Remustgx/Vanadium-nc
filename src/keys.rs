//! Raccourcis clavier modifiables : chaque action a jusqu'à 2 combinaisons
//! (touche + Ctrl / Alt / Maj). Enregistrés dans settings.txt (`key_<action>=combo1|combo2`).

use eframe::egui::{Key, Modifiers};

/// Nombre d'onglets principaux (EDIT ... MACHINE).
pub const TABS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Action {
    Tab(u8),
    CycleStart,
    FeedHold,
    Reset,
    JogXMinus,
    JogXPlus,
    JogYMinus,
    JogYPlus,
    JogZMinus,
    JogZPlus,
    StepUp,
    StepDown,
    AxisX,
    AxisY,
    AxisZ,
}

/// Toutes les actions, dans l'ordre d'affichage.
pub fn actions() -> Vec<Action> {
    let mut v: Vec<Action> = (0..TABS as u8).map(Action::Tab).collect();
    v.extend([
        Action::CycleStart,
        Action::FeedHold,
        Action::Reset,
        Action::JogXMinus,
        Action::JogXPlus,
        Action::JogYMinus,
        Action::JogYPlus,
        Action::JogZMinus,
        Action::JogZPlus,
        Action::StepUp,
        Action::StepDown,
        Action::AxisX,
        Action::AxisY,
        Action::AxisZ,
    ]);
    v
}

impl Action {
    /// Identifiant dans settings.txt.
    pub fn id(self) -> String {
        match self {
            Action::Tab(i) => format!("tab{}", i + 1),
            Action::CycleStart => "cycle_start".into(),
            Action::FeedHold => "feed_hold".into(),
            Action::Reset => "reset".into(),
            Action::JogXMinus => "jog_x_minus".into(),
            Action::JogXPlus => "jog_x_plus".into(),
            Action::JogYMinus => "jog_y_minus".into(),
            Action::JogYPlus => "jog_y_plus".into(),
            Action::JogZMinus => "jog_z_minus".into(),
            Action::JogZPlus => "jog_z_plus".into(),
            Action::StepUp => "step_up".into(),
            Action::StepDown => "step_down".into(),
            Action::AxisX => "axis_x".into(),
            Action::AxisY => "axis_y".into(),
            Action::AxisZ => "axis_z".into(),
        }
    }

    /// Jog : (axe, sens).
    pub fn jog(self) -> Option<(usize, f64)> {
        match self {
            Action::JogXMinus => Some((0, -1.0)),
            Action::JogXPlus => Some((0, 1.0)),
            Action::JogYMinus => Some((1, -1.0)),
            Action::JogYPlus => Some((1, 1.0)),
            Action::JogZMinus => Some((2, -1.0)),
            Action::JogZPlus => Some((2, 1.0)),
            _ => None,
        }
    }
}

/// Une combinaison de touches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Combo {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Combo {
    pub const fn plain(key: Key) -> Self {
        Self { key, ctrl: false, alt: false, shift: false }
    }

    pub const fn ctrl(key: Key) -> Self {
        Self { key, ctrl: true, alt: false, shift: false }
    }

    pub fn from_event(key: Key, m: Modifiers) -> Self {
        Self { key, ctrl: m.ctrl || m.command, alt: m.alt, shift: m.shift }
    }

    /// Texte affiché et enregistré : « Ctrl+Alt+Shift+1 ».
    pub fn text(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s += "Ctrl+";
        }
        if self.alt {
            s += "Alt+";
        }
        if self.shift {
            s += "Shift+";
        }
        s += self.key.name();
        s
    }

    pub fn parse(t: &str) -> Option<Combo> {
        let t = t.trim();
        if t.is_empty() {
            return None;
        }
        let parts: Vec<&str> = t.split('+').collect();
        // « Ctrl++ » : la touche est le « + »
        let (mods, key) = if t.ends_with("++") { (&parts[..parts.len() - 2], "+") } else { (&parts[..parts.len() - 1], *parts.last()?) };
        let mut c = Combo::plain(Key::from_name(key)?);
        for m in mods {
            match *m {
                "Ctrl" => c.ctrl = true,
                "Alt" => c.alt = true,
                "Shift" => c.shift = true,
                _ => return None,
            }
        }
        Some(c)
    }

    /// Ctrl et Alt doivent correspondre exactement ; Maj seulement si la combinaison l'exige
    /// (« + » se tape souvent avec Maj).
    pub fn matches(&self, key: Key, m: Modifiers) -> bool {
        self.key == key && self.ctrl == (m.ctrl || m.command) && self.alt == m.alt && (!self.shift || m.shift)
    }

}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyMap {
    pub binds: Vec<(Action, [Option<Combo>; 2])>,
}

impl Default for KeyMap {
    fn default() -> Self {
        let digits = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8];
        let binds = actions()
            .into_iter()
            .map(|a| {
                let b: [Option<Combo>; 2] = match a {
                    Action::Tab(i) => [Some(Combo::ctrl(digits[i as usize])), None],
                    Action::CycleStart => [Some(Combo::plain(Key::C)), None],
                    Action::FeedHold => [Some(Combo::plain(Key::Space)), None],
                    Action::Reset => [Some(Combo::plain(Key::Escape)), None],
                    Action::JogXMinus => [Some(Combo::plain(Key::ArrowLeft)), None],
                    Action::JogXPlus => [Some(Combo::plain(Key::ArrowRight)), None],
                    Action::JogYMinus => [Some(Combo::plain(Key::ArrowDown)), None],
                    Action::JogYPlus => [Some(Combo::plain(Key::ArrowUp)), None],
                    Action::JogZMinus => [Some(Combo::plain(Key::PageDown)), None],
                    Action::JogZPlus => [Some(Combo::plain(Key::PageUp)), None],
                    Action::StepUp => [Some(Combo::plain(Key::Plus)), Some(Combo::plain(Key::Equals))],
                    Action::StepDown => [Some(Combo::plain(Key::Minus)), None],
                    Action::AxisX => [Some(Combo::plain(Key::X)), None],
                    Action::AxisY => [Some(Combo::plain(Key::Y)), None],
                    Action::AxisZ => [Some(Combo::plain(Key::Z)), None],
                };
                (a, b)
            })
            .collect();
        Self { binds }
    }
}

impl KeyMap {
    pub fn get(&self, a: Action) -> [Option<Combo>; 2] {
        self.binds.iter().find(|(x, _)| *x == a).map(|(_, b)| *b).unwrap_or([None, None])
    }

    pub fn set(&mut self, a: Action, slot: usize, c: Option<Combo>) {
        if let Some((_, b)) = self.binds.iter_mut().find(|(x, _)| *x == a) {
            b[slot.min(1)] = c;
        }
    }

    /// Texte du 1er raccourci de l'action (vide s'il n'y en a pas).
    pub fn label(&self, a: Action) -> String {
        let b = self.get(a);
        b[0].or(b[1]).map(|c| c.text()).unwrap_or_default()
    }

    /// Action déclenchée par cette touche.
    pub fn find(&self, key: Key, m: Modifiers) -> Option<Action> {
        // la combinaison la plus précise d'abord (avec Maj exigé)
        let mut best: Option<(Action, bool)> = None;
        for (a, b) in &self.binds {
            for c in b.iter().flatten() {
                if c.matches(key, m) && best.map_or(true, |(_, s)| c.shift && !s) {
                    best = Some((*a, c.shift));
                }
            }
        }
        best.map(|(a, _)| a)
    }

    /// Jog relâché : la touche suffit (les modificateurs ont pu être relâchés avant).
    pub fn find_jog_release(&self, key: Key) -> Option<Action> {
        self.binds.iter().find(|(a, b)| a.jog().is_some() && b.iter().flatten().any(|c| c.key == key)).map(|(a, _)| *a)
    }

    /// Paires d'actions qui utilisent la même combinaison.
    pub fn conflicts(&self) -> Vec<(Action, Action, Combo)> {
        let mut all: Vec<(Action, Combo)> = Vec::new();
        for (a, b) in &self.binds {
            for c in b.iter().flatten() {
                all.push((*a, *c));
            }
        }
        let mut out = Vec::new();
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                if all[i].1 == all[j].1 && all[i].0 != all[j].0 {
                    out.push((all[i].0, all[j].0, all[i].1));
                }
            }
        }
        out
    }

    pub fn to_text(&self) -> String {
        self.binds
            .iter()
            .map(|(a, b)| {
                let t: Vec<String> = b.iter().map(|c| c.map(|c| c.text()).unwrap_or_default()).collect();
                format!("key_{}={}\n", a.id(), t.join("|"))
            })
            .collect()
    }

    /// Lit les lignes `key_...` ; une action absente garde son raccourci par défaut.
    pub fn from_lines<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Self {
        let mut m = KeyMap::default();
        for (a, b) in m.binds.iter_mut() {
            if let Some(v) = get(&format!("key_{}", a.id())) {
                let mut it = v.split('|');
                let c0 = it.next().and_then(Combo::parse);
                let c1 = it.next().and_then(Combo::parse);
                *b = [c0, c1];
            }
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_de_touches() {
        for k in Key::ALL {
            let c = Combo { key: *k, ctrl: true, alt: false, shift: true };
            assert_eq!(Combo::parse(&c.text()), Some(c), "{}", c.text());
        }
        assert_eq!(Combo::parse("Ctrl+1"), Some(Combo::ctrl(Key::Num1)));
        assert_eq!(Combo::parse(""), None);
        assert_eq!(Combo::parse("Hyper+1"), None);
    }

    #[test]
    fn par_defaut_et_recherche() {
        let m = KeyMap::default();
        let ctrl = Modifiers { ctrl: true, ..Default::default() };
        let none = Modifiers::default();
        let shift = Modifiers { shift: true, ..Default::default() };
        assert_eq!(m.find(Key::Num3, ctrl), Some(Action::Tab(2)));
        assert_eq!(m.find(Key::Num3, none), None);
        assert_eq!(m.find(Key::Space, none), Some(Action::FeedHold));
        assert_eq!(m.find(Key::Plus, shift), Some(Action::StepUp), "Maj ignoré si non exigé");
        assert_eq!(m.find(Key::X, ctrl), None);
        assert_eq!(m.label(Action::Tab(7)), "Ctrl+8");
        assert_eq!(m.label(Action::CycleStart), "C");
        assert_eq!(m.find(Key::C, none), Some(Action::CycleStart));
        assert!(m.conflicts().is_empty());
        assert_eq!(m.find_jog_release(Key::ArrowLeft), Some(Action::JogXMinus));
    }

    #[test]
    fn enregistrement_et_conflits() {
        let mut m = KeyMap::default();
        m.set(Action::CycleStart, 0, Some(Combo { key: Key::Enter, ctrl: true, alt: false, shift: false }));
        m.set(Action::AxisX, 1, Some(Combo::plain(Key::Space)));
        let txt = m.to_text();
        let map: std::collections::HashMap<&str, &str> = txt.lines().filter_map(|l| l.split_once('=')).collect();
        let back = KeyMap::from_lines(|k| map.get(k).copied());
        assert_eq!(back, m);
        let c = m.conflicts();
        assert_eq!(c.len(), 1);
        assert!(matches!(c[0], (Action::FeedHold, Action::AxisX, _)));
        // ancien settings.txt sans raccourcis : valeurs par défaut
        assert_eq!(KeyMap::from_lines(|_| None), KeyMap::default());
    }
}
