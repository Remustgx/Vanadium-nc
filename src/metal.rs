//! The VANADIUM look: machined plates cut on the slant of the V of the logo, slanted
//! gauges, icons of the mode keys, fonts. Everything is a handful of triangles drawn by the
//! painter (no image, no blur): a plate costs less than a rounded rectangle.

use crate::theme;
use eframe::egui::{
    self, epaint::Mesh, pos2, vec2, Color32, FontData, FontDefinitions, FontFamily, FontId,
    Painter, Pos2, Rect, Shape, Stroke,
};
use std::sync::LazyLock;

/// Slant of the arms of the V: horizontal run for one point of height.
pub const SLANT: f32 = 0.58;

static STRONG: LazyLock<FontFamily> = LazyLock::new(|| FontFamily::Name("titre".into()));

/// Barlow for the texts, Barlow SemiCondensed for keys and titles, JetBrains Mono for the
/// values and the G-code. egui's own fonts stay behind for the symbols.
pub fn fonts() -> FontDefinitions {
    let mut d = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        d.font_data.insert(name.into(), FontData::from_static(bytes));
    };
    add(
        "barlow",
        include_bytes!("../assets/polices/Barlow-Medium.ttf"),
    );
    add(
        "barlow-titre",
        include_bytes!("../assets/polices/BarlowSemiCondensed-SemiBold.ttf"),
    );
    add(
        "valeurs",
        include_bytes!("../assets/polices/JetBrainsMono-Medium.ttf"),
    );
    let mut titre = d.families[&FontFamily::Proportional].clone();
    titre.insert(0, "barlow-titre".into());
    d.families.insert(STRONG.clone(), titre);
    for (f, name) in [
        (FontFamily::Proportional, "barlow"),
        (FontFamily::Monospace, "valeurs"),
    ] {
        d.families.entry(f).or_default().insert(0, name.into());
    }
    // Barlow has no ● ▲ ▼: taken from the values font before egui's own
    for f in [FontFamily::Proportional, STRONG.clone()] {
        d.families.entry(f).or_default().insert(1, "valeurs".into());
    }
    d
}

/// Font of keys and titles; the ordinary one while ours are not loaded (first frame).
pub fn strong(ctx: &egui::Context, size: f32) -> FontId {
    let ok = ctx.fonts(|f| {
        f.lock()
            .fonts
            .definitions()
            .families
            .contains_key(&*STRONG)
    });
    if ok {
        FontId::new(size, STRONG.clone())
    } else {
        FontId::proportional(size)
    }
}

/// `k` > 0 towards white, < 0 towards black.
pub fn shade(c: Color32, k: f32) -> Color32 {
    let to = if k > 0.0 { 255.0 } else { 0.0 };
    let f = |v: u8| (v as f32 + (to - v as f32) * k.abs()).round() as u8;
    Color32::from_rgba_premultiplied(f(c.r()), f(c.g()), f(c.b()), c.a())
}

/// Text color readable on `fill`.
pub fn ink(fill: Color32) -> Color32 {
    let l = 0.299 * fill.r() as f32 + 0.587 * fill.g() as f32 + 0.114 * fill.b() as f32;
    if l > 150.0 {
        Color32::from_rgb(14, 18, 22)
    } else {
        Color32::WHITE
    }
}

/// Outline of a plate: top left and bottom right corners cut along the V.
fn outline(r: Rect, cut: f32) -> [Pos2; 6] {
    let c = cut.min(r.height() * 0.5);
    let x = c * SLANT;
    [
        pos2(r.left() + x, r.top()),
        r.right_top(),
        pos2(r.right(), r.bottom() - c),
        pos2(r.right() - x, r.bottom()),
        r.left_bottom(),
        pos2(r.left(), r.top() + c),
    ]
}

/// Convex shape with a vertical gradient (`r`: the height of the gradient).
fn gradient(pts: &[Pos2], r: Rect, top: Color32, bottom: Color32) -> Shape {
    let mut m = Mesh::default();
    for p in pts {
        let t = ((p.y - r.top()) / r.height().max(1.0)).clamp(0.0, 1.0);
        let l = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
        m.colored_vertex(
            *p,
            Color32::from_rgba_premultiplied(
                l(top.r(), bottom.r()),
                l(top.g(), bottom.g()),
                l(top.b(), bottom.b()),
                l(top.a(), bottom.a()),
            ),
        );
    }
    for i in 1..pts.len() as u32 - 1 {
        m.add_triangle(0, i, i + 1);
    }
    Shape::mesh(m)
}

/// Machined plate: gradient, edge, and the light caught by the top edge.
pub fn plate(r: Rect, cut: f32, top: Color32, bottom: Color32, edge: Stroke) -> Shape {
    let o = outline(r, cut);
    let light = shade(top, 0.22);
    Shape::Vec(vec![
        gradient(&o, r, top, bottom),
        Shape::closed_line(o.to_vec(), edge),
        Shape::line_segment(
            [o[0] + vec2(1.0, 1.0), o[1] + vec2(-1.0, 1.0)],
            Stroke::new(1.0_f32, light),
        ),
    ])
}

/// Plate of a key of color `fill`: raised, or pushed in while pressed.
pub fn key(r: Rect, cut: f32, fill: Color32, hover: bool, down: bool, on: bool) -> Shape {
    let (mut a, mut b) = (shade(fill, 0.09), shade(fill, -0.22));
    if down {
        std::mem::swap(&mut a, &mut b);
    }
    let edge = if on || hover {
        Stroke::new(1.5_f32, theme::VIF)
    } else {
        Stroke::new(1.0_f32, shade(fill, 0.16))
    };
    plate(r, cut, a, b, edge)
}

/// Slanted bar, the module of the logo (gauges, lamps, title marks).
pub fn slash(r: Rect) -> [Pos2; 4] {
    let x = (r.height() * SLANT).min(r.width() * 0.6);
    [
        pos2(r.left() + x, r.top()),
        r.right_top(),
        pos2(r.right() - x, r.bottom()),
        r.left_bottom(),
    ]
}

pub fn slash_fill(p: &Painter, r: Rect, col: Color32) {
    p.add(gradient(&slash(r), r, shade(col, 0.12), shade(col, -0.12)));
}

/// The two bars of a title: silver and vanadium, as on the arms of the V.
pub fn title_mark(p: &Painter, left_center: Pos2, h: f32) {
    for (i, c) in [theme::TEXTE_DOUX, theme::VANADIUM].into_iter().enumerate() {
        let at = left_center + vec2(i as f32 * (h * 0.42), -h / 2.0);
        slash_fill(p, Rect::from_min_size(at, vec2(h * 0.85, h)), c);
    }
}

/// Gauge made of slanted segments, all in one mesh. `mark`: a tick at this fraction.
pub fn gauge(p: &Painter, r: Rect, frac: f32, col: Color32, mark: Option<f32>) {
    let pitch = 9.0;
    let n = (r.width() / pitch).floor().max(1.0) as usize;
    let lit = (frac.clamp(0.0, 1.0) * n as f32).ceil() as usize;
    let mut m = Mesh::default();
    for i in 0..n {
        let seg = Rect::from_min_size(
            pos2(r.left() + i as f32 * pitch, r.top()),
            vec2(pitch + 1.0, r.height()),
        );
        let c = if i < lit { col } else { theme::PANNEAU_HAUT };
        let k = m.vertices.len() as u32;
        for q in slash(seg) {
            m.colored_vertex(q, c);
        }
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k, k + 2, k + 3);
    }
    p.add(Shape::mesh(m));
    if let Some(f) = mark {
        let x = r.left() + f.clamp(0.0, 1.0) * n as f32 * pitch;
        p.line_segment(
            [pos2(x, r.top() - 3.0), pos2(x, r.bottom() + 3.0)],
            Stroke::new(2.0_f32, theme::TEXTE),
        );
    }
}

/// Line of the machine state under the top bar, with the V under the logo.
pub fn state_line(p: &Painter, y: f32, x0: f32, x1: f32, v_at: f32, col: Color32) {
    let (h, d) = (4.0, 9.0);
    p.rect_filled(Rect::from_min_max(pos2(x0, y), pos2(x1, y + h)), 0.0, col);
    let w = (h + d) * SLANT;
    p.add(Shape::convex_polygon(
        vec![
            pos2(v_at - w - 4.0, y),
            pos2(v_at + w + 4.0, y),
            pos2(v_at + 4.0, y + h + d),
            pos2(v_at - 4.0, y + h + d),
        ],
        col,
        Stroke::NONE,
    ));
}

/// The V of the logo (assets/vanadium-logo-sombre.svg) at any size, `k` = its strength over
/// the background. `at`: top left corner; it is 250 x 190 units of `scale` points.
pub fn logo_v(p: &Painter, at: Pos2, scale: f32, k: f32) {
    #[allow(clippy::type_complexity)] // facet, color
    const LEFT: [(&[(f32, f32)], [u8; 3]); 5] = [
        (
            &[(44., 10.), (50., 0.), (125., 140.), (125., 158.)],
            [0xE6, 0xE9, 0xEC],
        ),
        (
            &[(0., 0.), (44., 10.), (66.7, 51.4), (31.4, 53.2)],
            [0xC9, 0xCD, 0xD1],
        ),
        (
            &[(31.4, 53.2), (66.7, 51.4), (102.3, 116.6), (80.6, 136.8)],
            [0x6F, 0x93, 0xA8],
        ),
        (
            &[(80.6, 136.8), (102.3, 116.6), (125., 158.), (112., 190.)],
            [0x3A, 0x4A, 0x57],
        ),
        (
            &[(125., 158.), (125., 190.), (112., 190.)],
            [0x3A, 0x4A, 0x57],
        ),
    ];
    for right in [false, true] {
        for (pts, c) in LEFT {
            let mix = |i: usize| {
                let bg = theme::FOND.to_array()[i] as f32;
                (bg + (c[i] as f32 - bg) * k) as u8
            };
            let col = Color32::from_rgb(mix(0), mix(1), mix(2));
            let pts: Vec<Pos2> = pts
                .iter()
                .map(|(x, y)| at + vec2(if right { 250. - x } else { *x }, *y) * scale)
                .collect();
            p.add(gradient(
                &pts,
                Rect::from_min_size(at, vec2(250., 190.) * scale),
                shade(col, 0.05),
                shade(col, -0.25),
            ));
        }
    }
}

/// Icon of a mode key, 20 x 20 around `c`.
pub fn icon(p: &Painter, name: &str, c: Pos2, col: Color32) {
    let s = Stroke::new(1.8_f32, col);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(
            pts.iter().map(|(x, y)| c + vec2(*x, *y)).collect(),
            s,
        ));
    };
    let dot = |x: f32, y: f32, r: f32| {
        p.circle_filled(c + vec2(x, y), r, col);
    };
    match name {
        // pencil
        "EDIT" => {
            line(&[(-8., 8.), (-6., 2.), (4., -8.), (8., -4.), (-2., 6.), (-8., 8.)]);
            line(&[(1., -5.), (5., -1.)]);
        }
        // play inside the program
        "MEMORY" => {
            line(&[(-8., -9.), (8., -9.), (8., 9.), (-8., 9.), (-8., -9.)]);
            p.add(Shape::convex_polygon(
                vec![c + vec2(-3., -5.), c + vec2(5., 0.), c + vec2(-3., 5.)],
                col,
                Stroke::NONE,
            ));
        }
        // prompt
        "MDI" => {
            line(&[(-8., -6.), (-2., 0.), (-8., 6.)]);
            line(&[(0., 7.), (9., 7.)]);
        }
        // four arrows
        "JOG" => {
            line(&[(-9., 0.), (9., 0.)]);
            line(&[(0., -9.), (0., 9.)]);
            line(&[(-3., -6.), (0., -9.), (3., -6.)]);
            line(&[(-3., 6.), (0., 9.), (3., 6.)]);
            line(&[(-6., -3.), (-9., 0.), (-6., 3.)]);
            line(&[(6., -3.), (9., 0.), (6., 3.)]);
        }
        // work zero target
        "OFFSET" => {
            p.circle_stroke(c, 6.0, s);
            line(&[(-9., 0.), (9., 0.)]);
            line(&[(0., -9.), (0., 9.)]);
        }
        // end mill
        "TOOL" => {
            line(&[(-4., -9.), (4., -9.), (4., 9.), (-4., 9.), (-4., -9.)]);
            line(&[(-4., 3.), (4., -2.)]);
            line(&[(-4., 8.), (4., 3.)]);
        }
        // contour with its nodes
        "VPS" => {
            line(&[(-7., 6.), (-7., -5.), (2., -5.), (7., 6.), (-7., 6.)]);
            for (x, y) in [(-7., 6.), (-7., -5.), (2., -5.), (7., 6.)] {
                dot(x, y, 2.6);
            }
        }
        "LIST PROG" => {
            for y in [-6., 0., 6.] {
                dot(-7., y, 1.8);
                line(&[(-3., y), (9., y)]);
            }
        }
        // sliders
        "MACHINE" => {
            for (y, x) in [(-6., 3.), (0., -4.), (6., 5.)] {
                line(&[(-9., y), (9., y)]);
                dot(x, y, 3.2);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encre_lisible_sur_chaque_couleur_d_etat() {
        assert_ne!(ink(theme::ETAT_HOLD), Color32::WHITE);
        for c in [theme::ETAT_RUN, theme::ETAT_ALARME, theme::ACIER] {
            assert_eq!(ink(c), Color32::WHITE);
        }
    }

    #[test]
    fn plaque_reste_dans_son_rectangle() {
        let r = Rect::from_min_size(pos2(5.0, 7.0), vec2(40.0, 12.0));
        // a cut bigger than the key never crosses itself
        for p in outline(r, 100.0) {
            assert!(r.contains(p), "{p:?}");
        }
    }
}
