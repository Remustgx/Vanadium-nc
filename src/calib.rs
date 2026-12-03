//! Calibration math (no egui): motor steps per mm and X/Y squaring.

/// New steps per mm: the machine moved `measured` mm for `commanded` mm requested.
pub fn steps_per_mm(old: f64, commanded: f64, measured: f64) -> Option<f64> {
    (old > 0.0 && commanded > 0.0 && measured > 0.0).then(|| old * commanded / measured)
}

/// 3-point squaring: P1, P2 = P1 + D in X, P3 = P2 + D in Y.
/// Measurements: a = P1–P2, b = P2–P3, c = P1–P3 (diagonal). Returns the angle at P2 (degrees),
/// 90 if perfectly square.
pub fn corner_angle(a: f64, b: f64, c: f64) -> Option<f64> {
    if a <= 0.0 || b <= 0.0 || c <= 0.0 {
        return None;
    }
    let cos = (a * a + b * b - c * c) / (2.0 * a * b);
    (cos.abs() <= 1.0).then(|| cos.acos().to_degrees())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Square {
    /// Angle at P2 (degrees).
    pub angle: f64,
    /// Squareness error: angle − 90°. Positive: the X+ end of the gantry is ahead in Y.
    pub skew: f64,
    /// Offset to correct over the width `width` (mm): how much one side must move.
    pub offset: f64,
    /// Error over the distance D (mm): deviation from square at the end of the measured side.
    pub over_d: f64,
}

/// Squaring result for a gantry of width `width` (distance between the 2 motors).
pub fn square(a: f64, b: f64, c: f64, width: f64) -> Option<Square> {
    let angle = corner_angle(a, b, c)?;
    let skew = angle - 90.0;
    let t = skew.to_radians().tan();
    Some(Square {
        angle,
        skew,
        offset: width * t,
        over_d: b * t,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pas_par_mm() {
        // 100 mm requested, 99.2 measured: more steps are needed
        let n = steps_per_mm(198.342, 100.0, 99.2).unwrap();
        assert!((n - 199.9415).abs() < 1e-3, "{n}");
        assert_eq!(steps_per_mm(200.0, 100.0, 100.0), Some(200.0));
        assert!(steps_per_mm(200.0, 100.0, 0.0).is_none());
    }

    #[test]
    fn equerrage() {
        let d = 200.0;
        // perfect: diagonal = D·√2
        let s = square(d, d, d * 2f64.sqrt(), 500.0).unwrap();
        assert!(s.skew.abs() < 1e-9 && s.offset.abs() < 1e-6);
        // gantry rotated by +0.2°: P2 = D(cos φ, sin φ), P3 = P2 + (0, D)
        let phi = 0.2f64.to_radians();
        let p2 = (d * phi.cos(), d * phi.sin());
        let p3 = (p2.0, p2.1 + d);
        let c = (p3.0 * p3.0 + p3.1 * p3.1).sqrt();
        let s = square(d, d, c, 500.0).unwrap();
        assert!((s.skew - 0.2).abs() < 1e-6, "{s:?}");
        assert!((s.offset - 500.0 * phi.tan()).abs() < 1e-6);
        assert!(s.offset > 1.7 && s.offset < 1.8);
        // impossible measurements (triangle that doesn't close)
        assert!(square(100.0, 100.0, 250.0, 500.0).is_none());
    }
}
