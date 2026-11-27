//! Controller receive buffer ("character counting"): a line is only sent
//! if it fits in what is left of the buffer. The size comes from the
//! Capabilities (128 on GRBL 1.1, often 1024 on grblHAL).

use std::collections::VecDeque;

pub struct RxWindow<K> {
    size: usize,
    /// Max lines waiting for their reply (1 = ping-pong, for Smoothieware).
    max_lines: Option<usize>,
    q: VecDeque<(K, usize)>,
    used: usize,
}

impl<K: Clone> RxWindow<K> {
    pub fn new(size: usize) -> Self {
        Self { size, max_lines: None, q: VecDeque::new(), used: 0 }
    }

    pub fn set_size(&mut self, size: usize) {
        self.size = size;
    }

    pub fn set_max_lines(&mut self, n: Option<usize>) {
        self.max_lines = n;
    }

    /// Usable space: one byte of margin (like 127 out of 128).
    fn room(&self) -> usize {
        self.size.saturating_sub(1)
    }

    /// Line (with its \n) longer than the buffer: impossible to send.
    pub fn too_long(&self, n: usize) -> bool {
        n > self.room()
    }

    pub fn fits(&self, n: usize) -> bool {
        self.used + n <= self.room() && self.max_lines.map_or(true, |m| self.q.len() < m)
    }

    pub fn is_empty(&self) -> bool {
        self.q.is_empty()
    }

    pub fn push(&mut self, k: K, n: usize) {
        self.used += n;
        self.q.push_back((k, n));
    }

    /// ok / error reply: the oldest line has left the buffer.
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

    /// How many lines go out before the first reply.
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
        let n = lines[0].len() + 1; // 27 bytes
        assert_eq!(burst(128, &lines), 127 / n);
        assert_eq!(burst(1024, &lines), 1023 / n);
        assert!(burst(1024, &lines) > 7 * burst(128, &lines));

        // replies: space is freed in order
        let mut w = RxWindow::new(128);
        w.push('a', 100);
        assert!(!w.fits(28));
        assert_eq!(w.pop(), Some('a'));
        assert!(w.fits(127) && !w.fits(128));

        // 200-byte line: rejected on 128, accepted on 1024
        assert!(RxWindow::<u8>::new(128).too_long(201));
        assert!(!RxWindow::<u8>::new(1024).too_long(201));
    }
}
