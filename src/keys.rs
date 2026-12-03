//! Editable keyboard shortcuts: each action has up to 2 combinations
//! (key + Ctrl / Alt / Shift). Saved in settings.txt (`key_<action>=combo1|combo2`).

use eframe::egui::{Key, Modifiers};

/// Number of main tabs (EDIT ... MACHINE).
pub const TABS: usize = 9;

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

/// All actions, in display order.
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
    /// Identifier in settings.txt.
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

    /// Jog: (axis, direction).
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

/// A key combination.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Combo {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Combo {
    pub const fn plain(key: Key) -> Self {
        Self {
            key,
            ctrl: false,
            alt: false,
            shift: false,
        }
    }

    pub const fn ctrl(key: Key) -> Self {
        Self {
            key,
            ctrl: true,
            alt: false,
            shift: false,
        }
    }

    pub fn from_event(key: Key, m: Modifiers) -> Self {
        Self {
            key,
            ctrl: m.ctrl || m.command,
            alt: m.alt,
            shift: m.shift,
        }
    }

    /// Displayed and saved text: "Ctrl+Alt+Shift+1".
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
        // "Ctrl++": the key is "+"
        let (mods, key) = if t.ends_with("++") {
            (&parts[..parts.len() - 2], "+")
        } else {
            (&parts[..parts.len() - 1], *parts.last()?)
        };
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

    /// Ctrl and Alt must match exactly; Shift only if the combination requires it
    /// ("+" is often typed with Shift).
    pub fn matches(&self, key: Key, m: Modifiers) -> bool {
        self.key == key
            && self.ctrl == (m.ctrl || m.command)
            && self.alt == m.alt
            && (!self.shift || m.shift)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyMap {
    pub binds: Vec<(Action, [Option<Combo>; 2])>,
}

impl Default for KeyMap {
    fn default() -> Self {
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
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
                    Action::StepUp => [
                        Some(Combo::plain(Key::Plus)),
                        Some(Combo::plain(Key::Equals)),
                    ],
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
        self.binds
            .iter()
            .find(|(x, _)| *x == a)
            .map(|(_, b)| *b)
            .unwrap_or([None, None])
    }

    pub fn set(&mut self, a: Action, slot: usize, c: Option<Combo>) {
        if let Some((_, b)) = self.binds.iter_mut().find(|(x, _)| *x == a) {
            b[slot.min(1)] = c;
        }
    }

    /// Text of the action's 1st shortcut (empty if there is none).
    pub fn label(&self, a: Action) -> String {
        let b = self.get(a);
        b[0].or(b[1]).map(|c| c.text()).unwrap_or_default()
    }

    /// Action triggered by this key.
    pub fn find(&self, key: Key, m: Modifiers) -> Option<Action> {
        // the most specific combination first (with Shift required)
        let mut best: Option<(Action, bool)> = None;
        for (a, b) in &self.binds {
            for c in b.iter().flatten() {
                if c.matches(key, m) && best.is_none_or(|(_, s)| c.shift && !s) {
                    best = Some((*a, c.shift));
                }
            }
        }
        best.map(|(a, _)| a)
    }

    /// Jog released: the key is enough (modifiers may have been released first).
    pub fn find_jog_release(&self, key: Key) -> Option<Action> {
        self.binds
            .iter()
            .find(|(a, b)| a.jog().is_some() && b.iter().flatten().any(|c| c.key == key))
            .map(|(a, _)| *a)
    }

    /// Pairs of actions that use the same combination.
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
                let t: Vec<String> = b
                    .iter()
                    .map(|c| c.map(|c| c.text()).unwrap_or_default())
                    .collect();
                format!("key_{}={}\n", a.id(), t.join("|"))
            })
            .collect()
    }

    /// Reads the `key_...` lines; a missing action keeps its default shortcut.
    /// Saved before the JOG tab existed (8 tabs, no `key_tab9`): the tab shortcuts would
    /// be shifted by one, so they go back to their defaults (Ctrl + 1 to 9).
    pub fn from_lines<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Self {
        let mut m = KeyMap::default();
        let old_tabs = get("key_tab1").is_some() && get(&format!("key_tab{TABS}")).is_none();
        for (a, b) in m.binds.iter_mut() {
            if old_tabs && matches!(a, Action::Tab(_)) {
                continue;
            }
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
    fn anciens_onglets() {
        let old = |k: &str| match k {
            "key_tab1" => Some("Ctrl+1|"),
            "key_tab8" => Some("|"),
            "key_cycle_start" => Some("Ctrl+Enter|"),
            _ => None,
        };
        let m = KeyMap::from_lines(old);
        assert_eq!(m.label(Action::Tab(7)), "Ctrl+8");
        assert_eq!(m.label(Action::Tab(8)), "Ctrl+9");
        // other shortcuts are kept
        assert_eq!(m.label(Action::CycleStart), "Ctrl+Enter");
    }

    #[test]
    fn noms_de_touches() {
        for k in Key::ALL {
            let c = Combo {
                key: *k,
                ctrl: true,
                alt: false,
                shift: true,
            };
            assert_eq!(Combo::parse(&c.text()), Some(c), "{}", c.text());
        }
        assert_eq!(Combo::parse("Ctrl+1"), Some(Combo::ctrl(Key::Num1)));
        assert_eq!(Combo::parse(""), None);
        assert_eq!(Combo::parse("Hyper+1"), None);
    }

    #[test]
    fn par_defaut_et_recherche() {
        let m = KeyMap::default();
        let ctrl = Modifiers {
            ctrl: true,
            ..Default::default()
        };
        let none = Modifiers::default();
        let shift = Modifiers {
            shift: true,
            ..Default::default()
        };
        assert_eq!(m.find(Key::Num3, ctrl), Some(Action::Tab(2)));
        assert_eq!(m.find(Key::Num3, none), None);
        assert_eq!(m.find(Key::Space, none), Some(Action::FeedHold));
        assert_eq!(
            m.find(Key::Plus, shift),
            Some(Action::StepUp),
            "Maj ignoré si non exigé"
        );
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
        m.set(
            Action::CycleStart,
            0,
            Some(Combo {
                key: Key::Enter,
                ctrl: true,
                alt: false,
                shift: false,
            }),
        );
        m.set(Action::AxisX, 1, Some(Combo::plain(Key::Space)));
        let txt = m.to_text();
        let map: std::collections::HashMap<&str, &str> =
            txt.lines().filter_map(|l| l.split_once('=')).collect();
        let back = KeyMap::from_lines(|k| map.get(k).copied());
        assert_eq!(back, m);
        let c = m.conflicts();
        assert_eq!(c.len(), 1);
        assert!(matches!(c[0], (Action::FeedHold, Action::AxisX, _)));
        // old settings.txt without shortcuts: default values
        assert_eq!(KeyMap::from_lines(|_| None), KeyMap::default());
    }
}
