//! Calculs de calibration (sans egui) : pas par mm des moteurs et équerrage X/Y.

/// Nouveaux pas par mm : la machine a fait `measured` mm pour `commanded` mm demandés.
pub fn steps_per_mm(old: f64, commanded: f64, measured: f64) -> Option<f64> {
    (old > 0.0 && commanded > 0.0 && measured > 0.0).then(|| old * commanded / measured)
}

/// Équerrage par 3 points : P1, P2 = P1 + D en X, P3 = P2 + D en Y.
/// Mesures : a = P1–P2, b = P2–P3, c = P1–P3 (diagonale). Retourne l'angle en P2 (degrés),
/// 90 si l'équerre est parfaite.
pub fn corner_angle(a: f64, b: f64, c: f64) -> Option<f64> {
    if a <= 0.0 || b <= 0.0 || c <= 0.0 {
        return None;
    }
    let cos = (a * a + b * b - c * c) / (2.0 * a * b);
    (cos.abs() <= 1.0).then(|| cos.acos().to_degrees())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Square {
    /// Angle en P2 (degrés).
    pub angle: f64,
    /// Erreur d'équerre : angle − 90°. Positif : le bout X+ du portique est en avance en Y.
    pub skew: f64,
    /// Décalage à corriger sur la largeur `width` (mm) : de combien un côté doit bouger.
    pub offset: f64,
    /// Erreur sur la distance D (mm) : écart à l'équerre au bout du côté mesuré.
    pub over_d: f64,
}

/// Résultat d'équerrage pour un portique de largeur `width` (distance entre les 2 moteurs).
pub fn square(a: f64, b: f64, c: f64, width: f64) -> Option<Square> {
    let angle = corner_angle(a, b, c)?;
    let skew = angle - 90.0;
    let t = skew.to_radians().tan();
    Some(Square { angle, skew, offset: width * t, over_d: b * t })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pas_par_mm() {
        // 100 mm demandés, 99.2 mesurés : il faut plus de pas
        let n = steps_per_mm(198.342, 100.0, 99.2).unwrap();
        assert!((n - 199.9415).abs() < 1e-3, "{n}");
        assert_eq!(steps_per_mm(200.0, 100.0, 100.0), Some(200.0));
        assert!(steps_per_mm(200.0, 100.0, 0.0).is_none());
    }

    #[test]
    fn equerrage() {
        let d = 200.0;
        // parfait : diagonale = D·√2
        let s = square(d, d, d * 2f64.sqrt(), 500.0).unwrap();
        assert!(s.skew.abs() < 1e-9 && s.offset.abs() < 1e-6);
        // portique tourné de +0,2° : P2 = D(cos φ, sin φ), P3 = P2 + (0, D)
        let phi = 0.2f64.to_radians();
        let p2 = (d * phi.cos(), d * phi.sin());
        let p3 = (p2.0, p2.1 + d);
        let c = (p3.0 * p3.0 + p3.1 * p3.1).sqrt();
        let s = square(d, d, c, 500.0).unwrap();
        assert!((s.skew - 0.2).abs() < 1e-6, "{s:?}");
        assert!((s.offset - 500.0 * phi.tan()).abs() < 1e-6);
        assert!(s.offset > 1.7 && s.offset < 1.8);
        // mesures impossibles (triangle qui ne ferme pas)
        assert!(square(100.0, 100.0, 250.0, 500.0).is_none());
    }
}
