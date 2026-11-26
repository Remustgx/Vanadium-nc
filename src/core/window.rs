//! Tampon de réception du contrôleur (« character counting ») : on n'envoie
//! une ligne que si elle tient dans ce qui reste du tampon. La taille vient des
//! Capabilities (128 sur GRBL 1.1, souvent 1024 sur grblHAL).

use std::collections::VecDeque;

pub struct RxWindow<K> {
    size: usize,
    q: VecDeque<(K, usize)>,
    used: usize,
}

impl<K: Clone> RxWindow<K> {
    pub fn new(size: usize) -> Self {
        Self { size, q: VecDeque::new(), used: 0 }
    }

    pub fn set_size(&mut self, size: usize) {
        self.size = size;
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// Place utile : un octet de marge (comme 127 sur 128).
    fn room(&self) -> usize {
        self.size.saturating_sub(1)
    }

    /// Ligne (avec son \n) plus longue que le tampon : impossible à envoyer.
    pub fn too_long(&self, n: usize) -> bool {
        n > self.room()
    }

    pub fn fits(&self, n: usize) -> bool {
        self.used + n <= self.room()
    }

    pub fn push(&mut self, k: K, n: usize) {
        self.used += n;
        self.q.push_back((k, n));
    }

    /// Réponse ok / error : la plus ancienne ligne a quitté le tampon.
    pub fn pop(&mut self) -> Option<K> {
        let (k, n) = self.q.pop_front()?;
        self.used -= n;
        Some(k)
    }

    pub fn front(&self) -> Option<&K> {
        self.q.front().map(|(k, _)| k)
    }

    pub fn kinds(&self) -> impl Iterator<Item = &K> {
        self.q.iter().map(|(k, _)| k)
    }

    pub fn clear(&mut self) {
        self.q.clear();
        self.used = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Combien de lignes partent avant la première réponse.
    fn burst(size: usize, lines: &[String]) -> usize {
        let mut w = RxWindow::new(size);
        let mut n = 0;
        for l in lines {
            if !w.fits(l.len() + 1) {
                break;
            }
            w.push(n, l.len() + 1);
            n += 1;
        }
        n
    }

    #[test]
    fn streaming_128_et_1024() {
        let lines: Vec<String> = (0..100).map(|i| format!("G1X{:07.3}Y{:07.3}F1200", i as f64, -(i as f64))).collect();
        let n = lines[0].len() + 1; // 27 octets
        assert_eq!(burst(128, &lines), 127 / n);
        assert_eq!(burst(1024, &lines), 1023 / n);
        assert!(burst(1024, &lines) > 7 * burst(128, &lines));

        // réponses : la place se libère dans l'ordre
        let mut w = RxWindow::new(128);
        w.push('a', 100);
        assert!(!w.fits(28));
        assert_eq!(w.pop(), Some('a'));
        assert!(w.fits(127) && !w.fits(128));

        // ligne de 200 octets : refusée sur 128, acceptée sur 1024
        assert!(RxWindow::<u8>::new(128).too_long(201));
        assert!(!RxWindow::<u8>::new(1024).too_long(201));
    }
}
