//! Traducteur : chaque ligne source du programme donne 0..N lignes envoyées
//! au contrôleur (une `Expansion`), selon les Capabilities.
//!
//! La traduction se fait pendant l'exécution, une ligne source à la fois.
//! Les expansions sont empilées (pile prête pour les sous-programmes et les
//! macros imbriqués) ; l'exécution suit la position (ligne source, sous-ligne).
//! Pour l'instant tout passe tel quel (natif) : les émulations viendront ici.

use super::caps::Capabilities;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Envoyée telle quelle, exécutée par le contrôleur.
    Native,
    /// Remplacée par des lignes que le contrôleur comprend.
    Emulated,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expansion {
    /// Index (0..) de la ligne du programme.
    pub source: usize,
    /// Ex. « G83 débourrage » ; vide pour une ligne native.
    pub description: String,
    pub mode: Mode,
    pub lines: Vec<String>,
}

impl Expansion {
    pub fn native(source: usize, line: &str) -> Self {
        let lines = if line.trim().is_empty() { vec![] } else { vec![line.to_string()] };
        Self { source, description: String::new(), mode: Mode::Native, lines }
    }
}

/// Où en est l'exécution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    /// Ligne du programme (celle du bas de la pile).
    pub source: usize,
    /// Sous-ligne dans l'expansion du haut de la pile.
    pub sub: usize,
    /// Nombre de sous-lignes de cette expansion.
    pub of: usize,
    /// Profondeur de la pile (1 = expansion d'une ligne du programme).
    pub depth: usize,
    pub mode: Mode,
}

struct Frame {
    exp: Expansion,
    next: usize,
}

pub struct Translator {
    caps: Capabilities,
    stack: Vec<Frame>,
}

impl Translator {
    pub fn new(caps: Capabilities) -> Self {
        Self { caps, stack: Vec::new() }
    }

    pub fn caps(&self) -> &Capabilities {
        &self.caps
    }

    /// Expansion d'une ligne source (déjà débarrassée de « / », M1 et M6 par l'envoyeur).
    pub fn translate(&self, source: usize, line: &str) -> Expansion {
        let _ = &self.caps; // les émulations décideront selon les capacités
        Expansion::native(source, line)
    }

    /// Empile une expansion : ses lignes passent avant le reste.
    pub fn push(&mut self, e: Expansion) {
        self.stack.push(Frame { exp: e, next: 0 });
        self.drop_done();
    }

    /// Plus rien d'empilé : la ligne source est entièrement envoyée.
    pub fn is_idle(&self) -> bool {
        self.stack.is_empty()
    }

    pub fn clear(&mut self) {
        self.stack.clear();
    }

    fn drop_done(&mut self) {
        while self.stack.last().is_some_and(|f| f.next >= f.exp.lines.len()) {
            self.stack.pop();
        }
    }

    /// Prochaine ligne à envoyer et sa position.
    pub fn next_line(&mut self) -> Option<(Pos, String)> {
        self.drop_done();
        let source = self.stack.first()?.exp.source;
        let depth = self.stack.len();
        let f = self.stack.last_mut()?;
        let pos = Pos { source, sub: f.next, of: f.exp.lines.len(), depth, mode: f.exp.mode };
        let l = f.exp.lines[f.next].clone();
        f.next += 1;
        self.drop_done();
        Some((pos, l))
    }

    /// Expansion en cours (haut de la pile) : pour l'affichage du sous-programme.
    pub fn current(&self) -> Option<&Expansion> {
        self.stack.last().map(|f| &f.exp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emulated(source: usize, n: usize) -> Expansion {
        Expansion { source, description: "test".into(), mode: Mode::Emulated, lines: (0..n).map(|i| format!("G1X{i}")).collect() }
    }

    #[test]
    fn natif_passe_tel_quel() {
        let t = Translator::new(Capabilities::default());
        let e = t.translate(4, "G1X10F300");
        assert_eq!(e.mode, Mode::Native);
        assert_eq!(e.lines, vec!["G1X10F300".to_string()]);
        assert!(t.translate(5, "  ").lines.is_empty());
    }

    #[test]
    fn correspondance_des_lignes() {
        let mut t = Translator::new(Capabilities::default());
        let prog = ["G0X0", "G1X1", "", "G1X2"];
        let mut seen = vec![];
        for (i, l) in prog.iter().enumerate() {
            t.push(t.translate(i, l));
            while let Some((p, l)) = t.next_line() {
                seen.push((p.source, p.sub, p.of, l));
            }
            assert!(t.is_idle());
        }
        assert_eq!(seen.iter().map(|s| s.0).collect::<Vec<_>>(), vec![0, 1, 3]);
        assert!(seen.iter().all(|s| s.1 == 0 && s.2 == 1));

        // expansion de 3 lignes, avec un sous-programme de 2 lignes empilé après la 1re
        t.push(emulated(7, 3));
        let (p, _) = t.next_line().unwrap();
        assert_eq!((p.source, p.sub, p.of, p.depth, p.mode), (7, 0, 3, 1, Mode::Emulated));
        t.push(emulated(7, 2));
        let a: Vec<(usize, usize, usize)> = std::iter::from_fn(|| t.next_line()).map(|(p, _)| (p.sub, p.of, p.depth)).collect();
        assert_eq!(a, vec![(0, 2, 2), (1, 2, 2), (1, 3, 1), (2, 3, 1)]);
        assert!(t.is_idle());
    }
}
