//! VPS page, section b) TOOLPATHS: template form, dimensioned sketch,
//! toolpath preview and generation to EDIT or MEMORY.
//! The toolpaths themselves are computed by `crate::vps` (no egui).

use super::*;
use crate::drawing::{self, Imported, Role};
use crate::vps::{Descent, TabShape};
use cavalier_contours::polyline::PlineSource;

const PART: Color32 = Color32::from_rgb(52, 60, 74);
const CUT: Color32 = Color32::from_rgb(0, 84, 135);
const EDGE: Color32 = Color32::from_rgb(0, 168, 255);
const DIMC: Color32 = Color32::from_rgb(200, 206, 216);
const VAL: Color32 = Color32::from_rgb(235, 178, 30);
const TOOLC: Color32 = Color32::from_rgb(255, 110, 110);

/// Color of a contour on the sketch and in the list, by its role (#30).
fn role_color(r: Role) -> Color32 {
    match r {
        Role::Outside => EDGE,
        Role::Inside => Color32::from_rgb(90, 200, 120),
        Role::Pocket => Color32::from_rgb(190, 130, 255),
        Role::OnLine => Color32::from_rgb(255, 150, 60),
        Role::Ignore => Color32::from_rgb(105, 112, 124),
    }
}

const ROLES: [(Role, &str); 5] = [
    (Role::Outside, "OUTSIDE"),
    (Role::Inside, "INSIDE"),
    (Role::Pocket, "POCKET"),
    (Role::OnLine, "ON LINE"),
    (Role::Ignore, "IGNORE"),
];

/// Sketch of an imported drawing: the contours placed, numbered and colored by role,
/// the tabs (red squares), the box dimensions and the X Y reference.
fn drawing_sketch(
    p: &egui::Painter,
    rect: Rect,
    pad: f32,
    t: &Template,
    c: &vps::Common,
    d: Option<&Imported>,
) {
    let Template::Import { anchor, x, y, .. } = *t else {
        return;
    };
    let Some(d) = d else {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            tr("OPEN FILE… : choisir un dessin .dxf ou .svg"),
            FontId::proportional(16.0),
            DIM,
        );
        return;
    };
    let n = |v: f64| vnum(v, c.inch);
    let (cs, bb) = vps::placed(t, c, d);
    let (mut lo, mut hi) = ([bb[0], bb[1]], [bb[2], bb[3]]);
    for e in cs.iter().filter_map(|q| q.extents()) {
        lo = [lo[0].min(e.min_x), lo[1].min(e.min_y)];
        hi = [hi[0].max(e.max_x), hi[1].max(e.max_y)];
    }
    let r = c.tool_dia / 2.0;
    let m = Map::fit(rect, [lo[0] - r, lo[1] - r], [hi[0] + r, hi[1] + r], pad);
    let err = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / 2000.0).max(1e-4);
    for (i, q) in cs.iter().enumerate() {
        let role = d.roles.get(i).copied().unwrap_or(Role::Ignore);
        let col = role_color(role);
        let flat = q.arcs_to_approx_lines(err).unwrap_or_else(|| q.clone());
        let mut pts: Vec<egui::Pos2> = flat.iter_vertexes().map(|v| m.p(v.x, v.y)).collect();
        if q.is_closed() {
            if let Some(f) = pts.first().copied() {
                pts.push(f);
            }
        }
        p.add(egui::Shape::line(
            pts,
            Stroke::new(if role == Role::Ignore { 1.0_f32 } else { 2.0 }, col),
        ));
        if let Some(e) = q.extents() {
            p.text(
                m.p(e.min_x, e.max_y) + vec2(2.0, -2.0),
                Align2::LEFT_BOTTOM,
                format!("{}", i + 1),
                FontId::proportional(13.0),
                col,
            );
        }
    }
    for (tx, ty) in vps::tab_points(t, c, d) {
        p.rect_filled(
            Rect::from_center_size(m.p(tx, ty), vec2(9.0, 9.0)),
            1.0,
            TOOLC,
        );
    }
    if bb[2] > bb[0] || bb[3] > bb[1] {
        let (w, h) = (bb[2] - bb[0], bb[3] - bb[1]);
        // size in the units of the drawing (#121); X Y stay in program units
        let [lw, lh] = d
            .in_drawing_units((w, h), c.inch)
            .map(|v| format!("{} {}", vnum_dec(v, d.unit.decimals()), d.unit.label()));
        dim(
            p,
            m.p(bb[0], lo[1]),
            m.p(bb[2], lo[1]),
            vec2(0.0, 30.0),
            &t!("Longueur {}", "Length {}", lw),
        );
        dim(
            p,
            m.p(lo[0], bb[1]),
            m.p(lo[0], bb[3]),
            vec2(-30.0, 0.0),
            &t!("Largeur {}", "Width {}", lh),
        );
        let (fx, fy) = anchor.frac();
        cross(
            p,
            m.p(bb[0] + fx * w, bb[1] + fy * h),
            &format!("X{} Y{}", n(x), n(y)),
        );
    }
}

/// Displayed dimension: decimals depending on the units, useless zeros removed.
fn vnum(v: f64, inch: bool) -> String {
    vnum_dec(v, if inch { 4 } else { 3 })
}

fn vnum_dec(v: f64, decimals: usize) -> String {
    let mut s = format!("{v:.decimals$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

pub(super) fn row_len(ui: &mut egui::Ui, label: &str, v: &mut f64, inch: bool) {
    ui.label(label);
    let spec = NumSpec::new(label, if inch { 4 } else { 3 })
        .suffix(ulabel(inch))
        .width(150.0);
    tc::num_field(ui, v, &spec);
    ui.end_row();
}

pub(super) fn row_pos(ui: &mut egui::Ui, label: &str, v: &mut f64, inch: bool) {
    ui.label(label);
    pos_field(ui, label, v, inch);
    ui.end_row();
}

fn pos_field(ui: &mut egui::Ui, label: &str, v: &mut f64, inch: bool) {
    let spec = NumSpec::new(label, if inch { 4 } else { 3 })
        .suffix(ulabel(inch))
        .range(0.0, 1e6)
        .width(150.0);
    tc::num_field(ui, v, &spec);
}

fn feed_field(ui: &mut egui::Ui, label: &str, v: &mut f64, inch: bool) {
    let spec = NumSpec::new(label, 1)
        .suffix(if inch { tr("po/min") } else { "mm/min" })
        .range(0.0, 1e6)
        .width(150.0);
    tc::num_field(ui, v, &spec);
}

/// Distance between passes, in % of the tool diameter: 100 % = one diameter (#63).
fn row_stepover(ui: &mut egui::Ui, v: &mut f64) {
    let label = t!("Pas latéral (% du Ø outil)", "Stepover (% of tool Ø)");
    ui.label(&label);
    tc::num_field(
        ui,
        v,
        &NumSpec::new(&label, 0)
            .suffix("%")
            .range(10.0, 95.0)
            .width(150.0),
    );
    ui.end_row();
}

fn row_count(ui: &mut egui::Ui, label: &str, v: &mut u32, max: f64) {
    ui.label(label);
    tc::int_field(ui, v, &NumSpec::new(label, 0).range(1.0, max).width(150.0));
    ui.end_row();
}

/// What is done in the holes, and its own values.
fn row_drill(
    ui: &mut egui::Ui,
    mode: &mut Drill,
    hole_dia: &mut f64,
    finish: &mut vps::HoleFinish,
    c: &mut vps::Common,
    inch: bool,
) {
    ui.label(tr("Perçage"));
    ui.vertical(|ui| {
        choice_field(
            ui,
            mode,
            &[
                (Drill::Simple, "SIMPLE"),
                (Drill::Peck, "PECK"),
                (Drill::Helix, "HELIX"),
            ],
        );
        choice_field(
            ui,
            mode,
            &[(Drill::Thread, "THREAD"), (Drill::Chamfer, "CHAMFER")],
        );
    });
    ui.end_row();
    match mode {
        Drill::Simple | Drill::Peck => {}
        Drill::Helix => {
            row_pos(ui, tr("Ø du trou"), hole_dia, inch);
            row_pos(ui, tr("Profondeur par tour"), &mut c.hole_pitch, inch);
            row_finish(ui, finish, inch);
        }
        Drill::Thread => {
            let d = t!("Ø du filet (M10 = 10)", "Thread Ø (M10 = 10)");
            row_pos(ui, &d, hole_dia, inch);
            let p = t!("Pas du filet", "Thread pitch");
            row_pos(ui, &p, &mut c.thread.pitch, inch);
            let n = t!("Passes (vers le Ø)", "Passes (out to the Ø)");
            row_count(ui, &n, &mut c.thread.passes, 20.0);
            row_choice(
                ui,
                &t!("Sens du filet", "Thread hand"),
                &mut c.thread.left,
                &[(false, "RIGHT"), (true, "LEFT")],
            );
        }
        Drill::Chamfer => row_pos(ui, tr("Ø du trou"), hole_dia, inch),
    }
}

/// Free hole positions: one row each, up to `MAX`.
fn row_points(ui: &mut egui::Ui, pts: &mut Vec<(f64, f64)>, inch: bool) {
    const MAX: usize = 200;
    ui.label(t!("Positions", "Positions"));
    ui.vertical(|ui| {
        let mut del = None;
        let one = pts.len() < 2;
        for (i, p) in pts.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(format!("{:>3}", i + 1))
                        .monospace()
                        .color(VAL),
                );
                for (n, v) in [("X", &mut p.0), ("Y", &mut p.1)] {
                    ui.label(n);
                    let title = t!("Trou {} : {n}", "Hole {}: {n}", i + 1);
                    let spec = NumSpec::new(title, if inch { 4 } else { 3 }).width(96.0);
                    tc::num_field(ui, v, &spec);
                }
                if tc::btn(ui, "✕", vec2(44.0, 40.0), CARD_HI, !one).clicked() && !one {
                    del = Some(i);
                }
            });
        }
        if let Some(i) = del {
            pts.remove(i);
        }
        if tc::btn(ui, "+ HOLE", vec2(150.0, 40.0), CARD_HI, pts.len() < MAX).clicked() {
            pts.push(pts.last().copied().unwrap_or((0.0, 0.0)));
        }
    });
    ui.end_row();
}

pub(super) fn row_choice<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut T,
    opts: &[(T, &str)],
) {
    ui.label(label);
    choice_field(ui, v, opts);
    ui.end_row();
}

fn choice_field<T: PartialEq + Copy>(ui: &mut egui::Ui, v: &mut T, opts: &[(T, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        // 4 choices and more: narrower, they must fit in the form column
        let w = if opts.len() > 3 { 98.0 } else { 120.0 };
        for (val, t) in opts {
            tc::choice(ui, v, *val, t, vec2(w, 40.0));
        }
    });
}

/// Lead-in / lead-out arcs (#55): ON / OFF and radius (0 = the tool radius); greyed out
/// in HELIX descent, where there are none.
/// Finishing pass of a HELIX hole (#67): ON / OFF, then its stock and feed.
fn row_finish(ui: &mut egui::Ui, f: &mut vps::HoleFinish, inch: bool) {
    row_choice(
        ui,
        tr("Passe de finition"),
        &mut f.on,
        &[(false, "OFF"), (true, "ON")],
    );
    if f.on {
        row_pos(ui, tr("Surépaisseur (rayon)"), &mut f.stock, inch);
        let l = tr("Avance de finition");
        ui.label(l);
        feed_field(ui, l, &mut f.feed, inch);
        ui.end_row();
    }
}

fn row_lead(ui: &mut egui::Ui, c: &mut vps::Common, inch: bool, helix: bool) {
    let plasma = c.plasma.is_some();
    let in_label = t!("Entrée (arc)", "Lead-in (arc)");
    let label = if plasma {
        in_label.as_str()
    } else {
        tr("Entrée / sortie (arc)")
    };
    if helix {
        ui.label(RichText::new(label).color(DIM));
        ui.label(
            RichText::new(tr(
                "pas d'arc en HÉLICE : l'hélice entre déjà le long du contour",
            ))
            .color(DIM),
        );
        ui.end_row();
        return;
    }
    row_choice(ui, label, &mut c.lead, &[(true, "ON"), (false, "OFF")]);
    if c.lead {
        let rl = tr("Rayon de l'arc");
        ui.label(rl);
        ui.horizontal(|ui| {
            tc::num_field(
                ui,
                &mut c.lead_r,
                &NumSpec::new(rl, if inch { 4 } else { 3 })
                    .suffix(ulabel(inch))
                    .range(0.0, 1e6)
                    .width(150.0),
            );
            ui.label(
                RichText::new(if c.plasma.is_some() {
                    t!(
                        "0 = 3 saignées ({} {})",
                        "0 = 3 kerfs ({} {})",
                        vnum(c.tool_dia * 3.0, inch),
                        ulabel(inch)
                    )
                } else {
                    t!(
                        "0 = rayon d'outil ({} {})",
                        "0 = tool radius ({} {})",
                        vnum(c.tool_dia / 2.0, inch),
                        ulabel(inch)
                    )
                })
                .color(DIM),
            );
        });
        ui.end_row();
        if plasma {
            let l = t!("Longueur de sortie", "Lead-out length");
            ui.label(&l);
            ui.horizontal(|ui| {
                tc::num_field(
                    ui,
                    &mut c.lead_out,
                    &NumSpec::new(&l, if inch { 4 } else { 3 })
                        .suffix(ulabel(inch))
                        .range(0.0, 1e6)
                        .width(150.0),
                );
                ui.label(RichText::new(t!("0 = aucune sortie", "0 = no lead-out")).color(DIM))
                    .on_hover_text(t!(
                        "La torche s'éteint là où le contour se ferme. Garde la sortie très courte : un arc sans matière abîme la torche.",
                        "The torch goes off where the contour closes. Keep the lead-out very short: an arc with no metal damages the torch."
                    ));
            });
            ui.end_row();
        }
    }
}

/// Cutting data: the material gives starting values, APPLY puts them in the fields below;
/// then what the present values do at the cutting edge.
fn row_cutting(
    ui: &mut egui::Ui,
    mat: &mut Option<usize>,
    c: &mut vps::Common,
    tool: &Tool,
    drill: bool,
    rpm_max: f64,
) {
    use crate::vps::cutting::{advise, live, Material, MATERIALS};
    let k = if c.inch { 25.4 } else { 1.0 };
    let name = |m: &Material| if crate::i18n::en() { m.en } else { m.fr };
    ui.label(t!("Matière", "Material"));
    let cur = mat.map_or(t!("(choisir)", "(pick one)"), |i| {
        name(&MATERIALS[i]).into()
    });
    egui::ComboBox::from_id_salt("vps-mat")
        .width(250.0)
        .selected_text(RichText::new(cur).size(15.0))
        .show_ui(ui, |ui| {
            for (i, m) in MATERIALS.iter().enumerate() {
                ui.selectable_value(mat, Some(i), RichText::new(name(m)).size(17.0));
            }
        });
    ui.end_row();
    let carbide = !tool.material.to_uppercase().starts_with("HSS");
    let cut = mat.and_then(|i| {
        advise(
            &MATERIALS[i],
            tool.dia,
            tool.flutes,
            carbide,
            drill,
            rpm_max,
        )
    });
    if let Some(a) = cut {
        ui.label(t!("Valeurs de départ", "Starting values"));
        ui.horizontal(|ui| {
            if tc::btn(ui, "APPLY", vec2(80.0, 40.0), tc::ACCENT_BG, true)
                .on_hover_text(t!(
                    "Valeurs prudentes pour commencer : le fabricant de la fraise a le dernier mot.",
                    "Careful values to start with: the maker of the cutter has the last word."
                ))
                .clicked()
            {
                (c.rpm, c.plunge) = (a.rpm, a.plunge / k);
                (c.feed, c.finish.feed) = (a.feed / k, a.feed / k);
                c.step_z = a.step_z / k;
            }
            let f = if drill { a.plunge } else { a.feed };
            let txt = format!("S{}  F{}  Z {}", a.rpm, vnum(f / k, c.inch), vnum(a.step_z / k, c.inch));
            let l = ui.label(RichText::new(txt).color(if a.capped { AMBER } else { CYAN }));
            if a.capped {
                l.on_hover_text(t!(
                    "La broche ne tourne pas assez vite pour cette matière : l'avance est réduite d'autant.",
                    "The spindle does not turn fast enough for this material: the feed is reduced to match."
                ));
            }
        });
        ui.end_row();
    }
    let f = if drill { c.plunge } else { c.feed };
    let (vc, fz) = live(tool.dia, tool.flutes, c.rpm, f * k);
    ui.label(t!("À l'arête de coupe", "At the cutting edge"));
    ui.label(
        RichText::new(if c.inch {
            t!(
                "{:.0} sfm · {:.4} po / dent",
                "{:.0} sfm · {:.4} in / tooth",
                vc * 3.2808,
                fz / 25.4
            )
        } else {
            t!(
                "{:.0} m/min · {:.3} mm / dent",
                "{:.0} m/min · {:.3} mm / tooth",
                vc,
                fz
            )
        })
        .color(DIM),
    );
    ui.end_row();
}

/// X Y reference of a rectangle (#27): 9 buttons laid out like the rectangle.
pub(super) fn row_anchor(ui: &mut egui::Ui, v: &mut Anchor) {
    ui.label(tr("Référence X Y"));
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for row in Anchor::ALL.chunks(3) {
            ui.horizontal(|ui| {
                for a in row {
                    // drawn, not a font glyph: a small rectangle with a dot at that point
                    let on = *v == *a;
                    let r = tc::choice_r(ui, v, *a, "", vec2(50.0, 40.0)).rect;
                    let col = if on { Color32::WHITE } else { DIMC };
                    let box_ = Rect::from_center_size(r.center(), vec2(30.0, 20.0));
                    ui.painter()
                        .rect_stroke(box_, 2.0, Stroke::new(1.2_f32, col));
                    let (fx, fy) = a.frac();
                    let dot = pos2(
                        box_.left() + fx as f32 * box_.width(),
                        box_.bottom() - fy as f32 * box_.height(),
                    );
                    ui.painter().circle_filled(dot, 4.0, col);
                }
            });
        }
    });
    ui.end_row();
}

// ---------------------------------------------------------------------------
// Dimensioned sketch
// ---------------------------------------------------------------------------

/// Mapping from template dimensions (Y up) to the screen.
struct Map {
    min: [f64; 2],
    s: f32,
    o: egui::Pos2,
}

impl Map {
    fn fit(rect: Rect, mut min: [f64; 2], mut max: [f64; 2], pad: f32) -> Self {
        for k in 0..2 {
            if max[k] - min[k] < 1e-9 {
                min[k] -= 1.0;
                max[k] += 1.0;
            }
        }
        // a bit more room on the sides for the vertical dimension texts
        let inner = rect.shrink2(vec2(pad + 30.0, pad));
        let w = (max[0] - min[0]) as f32;
        let h = (max[1] - min[1]) as f32;
        let s = (inner.width() / w).min(inner.height() / h);
        let o = pos2(
            inner.center().x - w * s / 2.0,
            inner.center().y + h * s / 2.0,
        );
        Self { min, s, o }
    }
    fn p(&self, x: f64, y: f64) -> egui::Pos2 {
        pos2(
            self.o.x + (x - self.min[0]) as f32 * self.s,
            self.o.y - (y - self.min[1]) as f32 * self.s,
        )
    }
    fn len(&self, v: f64) -> f32 {
        v as f32 * self.s
    }
}

fn arrow(p: &egui::Painter, tip: egui::Pos2, dir: Vec2, col: Color32) {
    let d = dir.normalized() * 9.0;
    let n = vec2(-d.y, d.x) * 0.45;
    p.add(egui::Shape::convex_polygon(
        vec![tip, tip - d + n, tip - d - n],
        col,
        Stroke::NONE,
    ));
}

/// Dimension between a and b, offset by `off` (pixels), with extension lines and text.
fn dim(p: &egui::Painter, a: egui::Pos2, b: egui::Pos2, off: Vec2, text: &str) {
    let (a2, b2) = (a + off, b + off);
    let thin = Stroke::new(1.0_f32, DIMC.gamma_multiply(0.6));
    if off.length() > 0.5 {
        let e = off.normalized() * 5.0;
        p.line_segment([a, a2 + e], thin);
        p.line_segment([b, b2 + e], thin);
    }
    p.line_segment([a2, b2], Stroke::new(1.2_f32, DIMC));
    if (b2 - a2).length() > 22.0 {
        arrow(p, a2, a2 - b2, DIMC);
        arrow(p, b2, b2 - a2, DIMC);
    }
    let mid = a2 + (b2 - a2) / 2.0;
    let n = if off.length() > 0.5 {
        off.normalized()
    } else {
        vec2(0.0, -1.0)
    };
    let align = if n.y > 0.5 {
        Align2::CENTER_TOP
    } else if n.y < -0.5 {
        Align2::CENTER_BOTTOM
    } else if n.x < 0.0 {
        Align2::RIGHT_CENTER
    } else {
        Align2::LEFT_CENTER
    };
    label(p, mid + n * 4.0, align, text);
}

fn label(p: &egui::Painter, at: egui::Pos2, align: Align2, text: &str) {
    let g = p.layout_no_wrap(text.to_string(), FontId::proportional(14.0), VAL);
    let mut r = align.anchor_size(at, g.size()).expand(2.0);
    // keep the text inside the sketch (it was cut on the left for "Width …")
    let clip = p.clip_rect().shrink(4.0);
    let dx = (clip.min.x - r.min.x).max(0.0) - (r.max.x - clip.max.x).max(0.0);
    let dy = (clip.min.y - r.min.y).max(0.0) - (r.max.y - clip.max.y).max(0.0);
    r = r.translate(vec2(dx, dy));
    p.rect_filled(r, 3.0, Color32::from_rgb(12, 15, 20).gamma_multiply(0.85));
    p.galley(r.min + vec2(2.0, 2.0), g, VAL);
}

fn cross(p: &egui::Painter, at: egui::Pos2, text: &str) {
    let st = Stroke::new(1.5_f32, Color32::WHITE);
    p.line_segment([at - vec2(9.0, 0.0), at + vec2(9.0, 0.0)], st);
    p.line_segment([at - vec2(0.0, 9.0), at + vec2(0.0, 9.0)], st);
    p.circle_stroke(at, 4.0, st);
    if !text.is_empty() {
        p.text(
            at + vec2(8.0, 8.0),
            Align2::LEFT_TOP,
            text,
            FontId::proportional(13.0),
            Color32::WHITE,
        );
    }
}

fn rrect(m: &Map, x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
    Rect::from_two_pos(m.p(x0, y0), m.p(x1, y1))
}

fn tool_mark(p: &egui::Painter, c: egui::Pos2, r: f32) {
    p.circle_filled(c, r.max(3.0), TOOLC.gamma_multiply(0.35));
    p.circle_stroke(c, r.max(3.0), Stroke::new(1.5_f32, TOOLC));
}

/// Section of a chamfered edge: the part on the left, the V cutter on it, the values.
fn bevel_section(p: &egui::Painter, rect: Rect, c: &vps::Common) {
    let b = &c.bevel;
    let half = (b.angle / 2.0).to_radians() as f32;
    let u = (rect.width().min(rect.height()) * 0.26).max(20.0); // width of the chamfer on screen
    let h = (u / half.tan()).min(rect.height() * 0.3);
    let edge = rect.center() + vec2(-u * 0.5, rect.height() * 0.08);
    let part = vec![
        pos2(rect.left(), edge.y),
        edge - vec2(u, 0.0),
        edge + vec2(0.0, h),
        pos2(edge.x, rect.bottom() - 34.0),
        pos2(rect.left(), rect.bottom() - 34.0),
    ];
    p.add(egui::Shape::convex_polygon(
        part,
        PART,
        Stroke::new(1.5_f32, DIMC),
    ));
    let (a, z) = (edge - vec2(u, 0.0), edge + vec2(0.0, h));
    p.line_segment([a, z], Stroke::new(3.0_f32, EDGE));
    // the cutter, its flank along the chamfer, its tip a little lower
    let tip = z + (z - a) * 0.35;
    let up = a - (z - a) * 0.35;
    let ax = tip.x + if b.tip > 0.0 { u * 0.2 } else { 0.0 };
    let m = |q: egui::Pos2| pos2(2.0 * ax - q.x, q.y);
    let v = vec![up, tip, m(tip), m(up)];
    p.add(egui::Shape::convex_polygon(
        v,
        TOOLC.gamma_multiply(0.25),
        Stroke::new(1.5_f32, TOOLC),
    ));
    dim(
        p,
        a,
        pos2(edge.x, a.y),
        vec2(0.0, -(a.y - up.y) - 14.0),
        &t!("Chanfrein {}", "Chamfer {}", vnum(b.width, c.inch)),
    );
    p.text(
        pos2(rect.center().x, rect.bottom() - 8.0),
        Align2::CENTER_BOTTOM,
        t!(
            "fraise {}° · bout Ø {}",
            "cutter {}° · tip Ø {}",
            vnum(b.angle, false),
            vnum(b.tip, c.inch)
        ),
        FontId::proportional(13.0),
        TOOLC,
    );
}

/// Common VPS parameter explained in the SKETCH box (#59).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Param {
    Tool,
    Rpm,
    Feed,
    Plunge,
    Depth,
    StepZ,
    SafeZ,
    Wcs,
    Climb,
    Units,
}

/// Name of a common parameter followed by a small « ? »: touching it shows its sketch
/// (touch again: back to the part). Amber while shown.
fn param_label(ui: &mut egui::Ui, text: &str, p: Param, sel: &mut Option<Param>) {
    let on = *sel == Some(p);
    let col = if on { VAL } else { TEXT };
    let r = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let r1 = ui.add(egui::Label::new(RichText::new(text).color(col)).sense(Sense::click()));
            let (rr, r2) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
            let pt = ui.painter();
            pt.circle_stroke(
                rr.center(),
                8.5,
                Stroke::new(1.2_f32, if on { VAL } else { DIM }),
            );
            pt.text(
                rr.center(),
                Align2::CENTER_CENTER,
                "?",
                FontId::proportional(13.0),
                col,
            );
            r1.union(r2)
        })
        .inner
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr("Toucher : voir en image"));
    if r.clicked() {
        *sel = if on { None } else { Some(p) };
    }
}

/// Explanation under a parameter sketch (#59).
pub(super) fn param_text(p: Param, c: &vps::Common, drill: bool) -> String {
    let inch = c.inch;
    let u = ulabel(inch);
    match p {
        Param::Tool if c.tool_dia <= 0.0 => t!("Aucun outil : ajoute ta fraise dans TOOL (numéro, diamètre), puis choisis-la ici.", "No tool: add your cutter in TOOL (number, diameter), then pick it here."),
        Param::Tool => t!(
            "Outil pris dans la table TOOL : VANADIUM reprend son diamètre ({} {u}) pour décaler le parcours. Pour le changer, modifie la table TOOL.",
            "Tool taken from the TOOL table: VANADIUM uses its diameter ({} {u}) to offset the path. To change it, edit the TOOL table.",
            vnum(c.tool_dia, inch)
        ),
        Param::Rpm => t!(
            "Vitesse de rotation de la broche (S), en tours par minute. M3 = sens horaire vu du dessus. Prends la valeur conseillée pour ta fraise et ta matière.",
            "Spindle speed (S), in revolutions per minute. M3 = clockwise seen from above. Use the value advised for your cutter and material."
        ),
        Param::Feed => t!(
            "Vitesse d'avance en X Y pendant la coupe (F), aussi pour l'hélice d'un trou HELIX (sa passe de finition a sa propre avance). Trop vite : l'outil vibre ou casse ; trop lent : il frotte et chauffe.",
            "Feed rate in X Y while cutting (F), also for the helix of a HELIX hole (its finishing pass has its own feed). Too fast: the tool chatters or breaks; too slow: it rubs and heats up."
        ),
        Param::Plunge if drill => t!("Vitesse de descente du foret pendant le perçage (F du cycle).", "Drill feed rate going down (F of the cycle)."),
        Param::Plunge => t!(
            "Vitesse de descente en Z quand l'outil entre dans la matière. Plus lente que l'avance : le bout d'une fraise coupe moins bien que ses côtés.",
            "Z feed rate when the tool enters the material. Slower than the feed: the end of a cutter cuts less well than its sides."
        ),
        Param::Depth => t!(
            "Profondeur finale sous Z0 (le dessus de la pièce). Tape une valeur positive : VANADIUM descend jusqu'à Z-{}.",
            "Final depth below Z0 (the top of the part). Type a positive value: VANADIUM goes down to Z-{}.",
            vnum(c.depth, inch)
        ),
        Param::StepZ if drill => t!(
            "Débourrage : le foret remonte tous les {} {u} pour vider les copeaux (G83). 0 = d'un seul coup.",
            "Peck: the drill comes back up every {} {u} to clear the chips (G83). 0 = in one go.",
            vnum(c.step_z, inch)
        ),
        Param::StepZ => t!(
            "Épaisseur enlevée à chaque passe. Commence petit : la moitié du diamètre de l'outil ou moins, selon la matière. Trou HELIX : l'hélice descend de la « Profondeur par tour » à chaque tour ; au-delà d'une pente de 3° l'outil risque de talonner (avertissement, désactivable dans SETTING).",
            "Thickness removed at each pass. Start small: half the tool diameter or less, depending on the material. HELIX hole: the helix goes down by the « Depth per turn » at each turn; over a 3° slope the tool may rub with its heel (warning, can be turned off in SETTING)."
        ),
        Param::SafeZ => t!(
            "Hauteur des déplacements rapides (G0) au-dessus de Z0. Elle doit passer au-dessus des brides et des vis de bridage.",
            "Height of the rapid moves (G0) above Z0. It must clear the clamps and their bolts."
        ),
        Param::Wcs => t!(
            "Repère pièce G{} : le zéro du programme. Règle-le dans OFFSET (ou avec le palpage VPS) en touchant le coin ou le centre de la pièce.",
            "Work offset G{}: the program zero. Set it in OFFSET (or with VPS probing) by touching the corner or the centre of the part.",
            53 + c.wcs
        ),
        Param::Climb => t!(
            "CLIMB (avalant) : la dent entre dans le copeau épais, meilleur fini ; à préférer sur une machine rigide. CONVENTIONAL (opposition) : machine avec du jeu ou brut avec croûte.",
            "CLIMB: the tooth enters the thick chip, better finish; prefer it on a rigid machine. CONVENTIONAL: machine with backlash or rough stock with scale."
        ),
        Param::Units => t!(
            "Unités du programme créé : G21 = millimètres, G20 = pouces. Les cotes sont converties quand tu changes.",
            "Units of the created program: G21 = millimetres, G20 = inches. The dimensions are converted when you switch."
        ),
    }
}

/// Schematic label of a HELIX hole, with its finishing pass (#67).
fn helix_label(hole_dia: f64, f: vps::HoleFinish, inch: bool) -> String {
    let n = |v: f64| vnum(v, inch);
    if f.on {
        t!(
            "hélice Ø {} · finition {}",
            "helix Ø {} · finish {}",
            n(hole_dia),
            n(f.stock)
        )
    } else {
        t!("hélice Ø {}", "helix Ø {}", n(hole_dia))
    }
}

/// Side view of a cutter, its tip at `tip` (#59).
fn tool_side(p: &egui::Painter, tip: egui::Pos2, w: f32, h: f32) {
    let r = Rect::from_min_max(tip - vec2(w / 2.0, h), tip + vec2(w / 2.0, 0.0));
    p.rect_filled(r, 2.0, TOOLC.gamma_multiply(0.35));
    p.rect_stroke(r, 2.0, Stroke::new(1.5_f32, TOOLC));
    let st = Stroke::new(1.0_f32, TOOLC.gamma_multiply(0.7));
    let k = (h * 0.6 / w).floor().max(1.0) as i32;
    for i in 0..k {
        let y = tip.y - h * 0.6 * i as f32 / k as f32;
        p.line_segment([pos2(r.left(), y), pos2(r.right(), y - w * 0.6)], st);
    }
}

/// Sketch of one common parameter (#59): its picture with the current value, and the
/// explanation below.
fn param_sketch(ui: &mut egui::Ui, size: Vec2, prm: Param, c: &vps::Common, drill: bool) {
    let (resp, p) = ui.allocate_painter(size, Sense::hover());
    let rect = resp.rect;
    p.add(tc::view_plate(rect));
    p.text(
        rect.left_top() + vec2(12.0, 8.0),
        Align2::LEFT_TOP,
        t!(
            "SCHÉMA · AIDE DU PARAMÈTRE  (SCHÉMA = retour à la pièce)",
            "SKETCH · PARAMETER HELP  (SKETCH = back to the part)"
        ),
        FontId::proportional(12.5),
        DIM,
    );
    let p = p.with_clip_rect(rect.shrink(1.0));
    let inch = c.inch;
    let u = ulabel(inch);
    let fu = if inch { tr("po/min") } else { "mm/min" };
    // the explanation at the bottom
    let g = p.layout(
        param_text(prm, c, drill),
        FontId::proportional(16.0),
        TEXT,
        rect.width() - 40.0,
    );
    let text_top = rect.bottom() - g.size().y - 14.0;
    p.galley(pos2(rect.left() + 20.0, text_top), g, TEXT);
    p.line_segment(
        [
            pos2(rect.left() + 16.0, text_top - 8.0),
            pos2(rect.right() - 16.0, text_top - 8.0),
        ],
        Stroke::new(1.0_f32, LINE),
    );
    let area = Rect::from_min_max(
        rect.min + vec2(20.0, 34.0),
        pos2(rect.right() - 20.0, text_top - 16.0),
    );
    if area.height() < 40.0 {
        return;
    }
    let s = area.height().min(area.width() / 3.0);
    let cx = area.center().x;
    let thin = Stroke::new(1.0_f32, DIMC.gamma_multiply(0.6));
    let dashed = |a: egui::Pos2, b: egui::Pos2, col: Color32| {
        p.extend(egui::Shape::dashed_line(
            &[a, b],
            Stroke::new(1.2_f32, col),
            6.0,
            4.0,
        ));
    };
    // side view: the part, its top Z0 at `y0`
    let y0 = area.top() + area.height() * 0.42;
    let stock = Rect::from_min_max(pos2(cx - 1.4 * s, y0), pos2(cx + 1.4 * s, area.bottom()));
    let side = |p: &egui::Painter| {
        p.rect_filled(stock, 2.0, PART);
        p.line_segment(
            [stock.left_top(), stock.right_top()],
            Stroke::new(2.0_f32, EDGE),
        );
        p.text(
            stock.left_top() + vec2(-6.0, 0.0),
            Align2::RIGHT_CENTER,
            "Z0",
            FontId::proportional(14.0),
            EDGE,
        );
    };
    let tw = (s * 0.22).max(10.0);
    match prm {
        Param::Tool => {
            let tip = pos2(cx, area.bottom() - 24.0);
            let h = (area.height() - 40.0).max(30.0);
            let w = (h * 0.32).max(14.0);
            tool_side(&p, tip, w, h);
            dim(
                &p,
                tip - vec2(w / 2.0, 0.0),
                tip + vec2(w / 2.0, 0.0),
                vec2(0.0, 12.0),
                &format!("Ø {} {u}", vnum(c.tool_dia, inch)),
            );
            if !c.tool_desc.is_empty() {
                label(
                    &p,
                    pos2(cx + w, area.top() + 10.0),
                    Align2::LEFT_TOP,
                    &format!("T{}  {}", c.tool, c.tool_desc),
                );
            }
        }
        Param::Rpm => {
            let ctr = area.center();
            let r = s * 0.32;
            tool_mark(&p, ctr, r);
            // clockwise arrow around the tool (seen from above)
            let rr = r + 18.0;
            let pts: Vec<egui::Pos2> = (0..=40)
                .map(|k| -150.0 + 240.0 * k as f32 / 40.0)
                .map(|a: f32| ctr + rr * vec2(a.to_radians().cos(), a.to_radians().sin()))
                .collect();
            let (a, b) = (pts[pts.len() - 2], pts[pts.len() - 1]);
            p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, VAL)));
            arrow(&p, b, b - a, VAL);
            label(
                &p,
                ctr + vec2(rr + 16.0, 0.0),
                Align2::LEFT_CENTER,
                &t!(
                    "S{} tr/min · M3 horaire",
                    "S{} rpm · M3 clockwise",
                    c.rpm.round()
                ),
            );
            p.text(
                pos2(area.left(), area.top()),
                Align2::LEFT_TOP,
                tr("vue de dessus"),
                FontId::proportional(13.0),
                DIM,
            );
        }
        Param::Feed => {
            let y = area.center().y;
            let (x0, x1) = (cx - 1.4 * s, cx + 1.4 * s);
            let xt = cx - 0.2 * s;
            p.line_segment(
                [pos2(x0, y), pos2(xt, y)],
                Stroke::new(3.0_f32, Color32::from_rgb(80, 200, 120)),
            );
            p.line_segment([pos2(xt, y), pos2(x1, y)], Stroke::new(2.0_f32, EDGE));
            tool_mark(&p, pos2(xt, y), tw);
            let a = pos2(xt + tw + 10.0, y - tw - 14.0);
            let b = a + vec2(s * 0.7, 0.0);
            p.line_segment([a, b], Stroke::new(2.0_f32, VAL));
            arrow(&p, b, vec2(1.0, 0.0), VAL);
            label(
                &p,
                b + vec2(8.0, 0.0),
                Align2::LEFT_CENTER,
                &format!("F{} {fu}", vnum(c.feed, inch)),
            );
            p.text(
                pos2(area.left(), area.top()),
                Align2::LEFT_TOP,
                tr("vue de dessus"),
                FontId::proportional(13.0),
                DIM,
            );
        }
        Param::Plunge => {
            side(&p);
            let tip = pos2(cx, y0 + (stock.height() * 0.35));
            p.rect_filled(
                Rect::from_min_max(pos2(cx - tw / 2.0, y0), tip + vec2(tw / 2.0, 0.0)),
                0.0,
                CUT,
            );
            tool_side(&p, tip, tw, (tip.y - area.top()).max(20.0));
            let a = pos2(cx + tw / 2.0 + 18.0, area.top() + 6.0);
            let b = pos2(a.x, tip.y);
            p.line_segment([a, b], Stroke::new(2.0_f32, VAL));
            arrow(&p, b, vec2(0.0, 1.0), VAL);
            label(
                &p,
                a + vec2(8.0, 10.0),
                Align2::LEFT_TOP,
                &format!("F{} {fu}", vnum(c.plunge, inch)),
            );
        }
        Param::Depth | Param::StepZ => {
            side(&p);
            let bot = y0 + stock.height() * 0.7;
            let pocket = Rect::from_min_max(pos2(cx - 0.7 * s, y0), pos2(cx + 0.7 * s, bot));
            p.rect_filled(pocket, 0.0, CUT);
            p.rect_stroke(pocket, 0.0, Stroke::new(1.2_f32, EDGE));
            if prm == Param::Depth {
                dim(
                    &p,
                    pocket.right_top(),
                    pocket.right_bottom(),
                    vec2(s * 0.35, 0.0),
                    &format!("{} {u}", vnum(c.depth, inch)),
                );
            } else {
                let n = if c.step_z > 1e-9 {
                    (c.depth / c.step_z - 1e-9).ceil().max(1.0) as usize
                } else {
                    1
                };
                let shown = n.min(12);
                for k in 1..shown {
                    let y = y0 + (bot - y0) * k as f32 / shown as f32;
                    dashed(
                        pos2(pocket.left(), y),
                        pos2(pocket.right(), y),
                        DIMC.gamma_multiply(0.7),
                    );
                }
                let y1 = y0 + (bot - y0) / shown as f32;
                dim(
                    &p,
                    pos2(pocket.right(), y0),
                    pos2(pocket.right(), y1),
                    vec2(s * 0.35, 0.0),
                    &format!("{} {u}", vnum(c.step_z, inch)),
                );
                let txt = if drill {
                    t!("{} coups", "{} pecks", n)
                } else {
                    t!("{} passes", "{} passes", n)
                };
                label(
                    &p,
                    pos2(pocket.left() - 12.0, (y0 + bot) / 2.0),
                    Align2::RIGHT_CENTER,
                    &txt,
                );
            }
        }
        Param::SafeZ => {
            side(&p);
            // a clamp on the part
            let cl = Rect::from_min_max(
                pos2(stock.left() + s * 0.2, y0 - s * 0.12),
                pos2(stock.left() + s * 0.7, y0),
            );
            p.rect_filled(cl, 2.0, Color32::from_rgb(110, 118, 130));
            let ys = area.top() + area.height() * 0.12;
            dashed(
                pos2(stock.left(), ys),
                pos2(stock.right(), ys),
                Color32::from_rgb(255, 170, 60),
            );
            tool_side(
                &p,
                pos2(cx + 0.5 * s, ys),
                tw,
                (ys - area.top() + 4.0).max(10.0),
            );
            dim(
                &p,
                pos2(stock.right(), y0),
                pos2(stock.right(), ys),
                vec2(s * 0.25, 0.0),
                &format!("{} {u}", vnum(c.safe_z, inch)),
            );
            p.text(
                pos2(stock.left(), ys - 4.0),
                Align2::LEFT_BOTTOM,
                tr("rapides G0"),
                FontId::proportional(13.0),
                Color32::from_rgb(255, 170, 60),
            );
        }
        Param::Wcs => {
            let table = Rect::from_center_size(
                area.center(),
                vec2((3.2 * s).min(area.width()), area.height()),
            );
            p.rect_filled(table, 4.0, Color32::from_rgb(28, 33, 42));
            p.rect_stroke(table, 4.0, thin);
            let m0 = table.left_bottom() + vec2(14.0, -14.0);
            cross(&p, m0, "");
            label(
                &p,
                m0 + vec2(12.0, -10.0),
                Align2::LEFT_BOTTOM,
                tr("zéro machine"),
            );
            let part = Rect::from_min_size(
                pos2(table.center().x, table.top() + table.height() * 0.2),
                vec2(table.width() * 0.32, table.height() * 0.5),
            );
            p.rect_filled(part, 2.0, PART);
            p.rect_stroke(part, 2.0, Stroke::new(1.5_f32, EDGE));
            let w0 = part.left_bottom();
            dashed(m0, w0, DIMC.gamma_multiply(0.6));
            cross(&p, w0, "");
            label(
                &p,
                w0 + vec2(10.0, 6.0),
                Align2::LEFT_TOP,
                &format!("G{}  X0 Y0", 53 + c.wcs),
            );
            p.text(
                pos2(area.left(), area.top()),
                Align2::LEFT_TOP,
                tr("vue de dessus"),
                FontId::proportional(13.0),
                DIM,
            );
        }
        Param::Climb => {
            // two small views: the material below the edge, the tool above it, M3
            let half = area.width() / 2.0;
            let bh = area.height().min(260.0);
            for (k, climb) in [(0, true), (1, false)] {
                let r = Rect::from_min_size(
                    pos2(area.left() + half * k as f32, area.center().y - bh / 2.0),
                    vec2(half, bh),
                )
                .shrink(10.0);
                let on = c.climb == climb;
                p.rect_stroke(
                    r,
                    6.0,
                    Stroke::new(if on { 2.0_f32 } else { 1.0 }, if on { VAL } else { LINE }),
                );
                let ey = r.center().y + 6.0;
                p.rect_filled(
                    Rect::from_min_max(
                        pos2(r.left() + 10.0, ey),
                        r.right_bottom() - vec2(10.0, 8.0),
                    ),
                    2.0,
                    PART,
                );
                p.line_segment(
                    [pos2(r.left() + 10.0, ey), pos2(r.right() - 10.0, ey)],
                    Stroke::new(2.0_f32, EDGE),
                );
                let rt = (r.height() * 0.22).min(28.0);
                let ctr = pos2(r.center().x, ey - rt + 4.0);
                tool_mark(&p, ctr, rt);
                // clockwise spindle (M3)
                let rr = rt + 8.0;
                let pts: Vec<egui::Pos2> = (0..=20)
                    .map(|i| -160.0 + 100.0 * i as f32 / 20.0)
                    .map(|a: f32| ctr + rr * vec2(a.to_radians().cos(), a.to_radians().sin()))
                    .collect();
                let (a, b) = (pts[pts.len() - 2], pts[pts.len() - 1]);
                p.add(egui::Shape::line(pts, Stroke::new(1.5_f32, DIMC)));
                arrow(&p, b, b - a, DIMC);
                // feed direction: climb = material on the right of the travel
                let d = if climb { 1.0 } else { -1.0 };
                let fa = ctr + vec2(-d * (rt + 50.0), -rt * 0.2);
                let fb = ctr + vec2(-d * (rt + 12.0), -rt * 0.2);
                p.line_segment([fa, fb], Stroke::new(2.5_f32, VAL));
                arrow(&p, fb, vec2(d, 0.0), VAL);
                let name = if climb {
                    t!("CLIMB (avalant)", "CLIMB")
                } else {
                    t!("CONVENTIONAL (opposition)", "CONVENTIONAL")
                };
                p.text(
                    r.left_bottom() + vec2(18.0, -16.0),
                    Align2::LEFT_BOTTOM,
                    name,
                    FontId::proportional(15.0),
                    if on { VAL } else { TEXT },
                );
            }
        }
        Param::Units => {
            let y = area.center().y;
            let l = (2.4 * s).min(area.width() - 40.0);
            let x0 = cx - l / 2.0;
            p.line_segment([pos2(x0, y), pos2(x0 + l, y)], Stroke::new(2.0_f32, DIMC));
            for i in 0..=25 {
                let x = x0 + l * i as f32 / 25.4;
                let h = if i % 5 == 0 { 12.0 } else { 6.0 };
                p.line_segment([pos2(x, y), pos2(x, y + h)], thin);
            }
            p.line_segment(
                [pos2(x0 + l, y - 14.0), pos2(x0 + l, y + 14.0)],
                Stroke::new(2.0_f32, VAL),
            );
            dim(
                &p,
                pos2(x0, y - 14.0),
                pos2(x0 + l, y - 14.0),
                vec2(0.0, -10.0),
                tr("1 po = 25.4 mm"),
            );
            let cur = if inch { "INCH (G20)" } else { "MM (G21)" };
            label(
                &p,
                pos2(cx, y + 30.0),
                Align2::CENTER_TOP,
                &t!("programme en {cur}", "program in {cur}"),
            );
        }
    }
}

/// Draws the template sketch with its dimensions.
/// `serial`: next serial number, shown by the GRAVURE sketch (#26); `d`: the imported drawing (#30).
fn schematic(
    ui: &mut egui::Ui,
    size: Vec2,
    t: &Template,
    c: &vps::Common,
    serial: u32,
    d: Option<&Imported>,
) {
    use crate::engrave;
    let (resp, p) = ui.allocate_painter(size, Sense::hover());
    let rect = resp.rect;
    p.add(tc::view_plate(rect));
    p.text(
        rect.left_top() + vec2(12.0, 8.0),
        Align2::LEFT_TOP,
        t!("SCHÉMA · {}", "SKETCH · {}", tr(t.name()).to_uppercase()),
        FontId::proportional(12.5),
        DIM,
    );
    let p = p.with_clip_rect(rect.shrink(1.0));
    let inch = c.inch;
    let n = |v: f64| vnum(v, inch);
    let r = c.tool_dia / 2.0;
    // room for the dimension texts, smaller when the sketch is small
    let pad = (rect.width().min(rect.height()) * 0.28).clamp(30.0, 70.0);
    match *t {
        Template::Face {
            anchor,
            x,
            y,
            len,
            wid,
            pattern,
            ..
        } => {
            let (x0, y0) = vps::rect_origin(anchor, x, y, len, wid);
            let m = Map::fit(rect, [x0, y0], [x0 + len, y0 + wid], pad);
            let rr = rrect(&m, x0, y0, x0 + len, y0 + wid);
            p.rect_filled(rr, 2.0, CUT.gamma_multiply(0.7));
            p.rect_stroke(rr, 2.0, Stroke::new(1.5_f32, EDGE));
            // indicative toolpath of the chosen pattern
            let line = Stroke::new(1.0_f32, Color32::WHITE.gamma_multiply(0.35));
            let nr = 6;
            let f = |k: usize| k as f64 / nr as f64;
            match pattern {
                FacePattern::Spiral => {
                    for k in 0..3 {
                        let d = f(k) * 0.5;
                        p.rect_stroke(
                            rrect(
                                &m,
                                x0 + len * d * 0.9,
                                y0 + wid * d * 0.9,
                                x0 + len * (1.0 - d * 0.9),
                                y0 + wid * (1.0 - d * 0.9),
                            ),
                            0.0,
                            line,
                        );
                    }
                }
                FacePattern::OneWayX => {
                    for k in 0..=nr {
                        let yy = y0 + wid * f(k);
                        p.line_segment([m.p(x0, yy), m.p(x0 + len, yy)], line);
                        arrow(&p, m.p(x0 + len, yy), vec2(1.0, 0.0), line.color);
                    }
                }
                FacePattern::ZigzagX | FacePattern::ZigzagY => {
                    let along_x = pattern == FacePattern::ZigzagX;
                    let mut pts = vec![];
                    for k in 0..=nr {
                        let (a, b) = if k % 2 == 0 { (0.0, 1.0) } else { (1.0, 0.0) };
                        for t in [a, b] {
                            pts.push(if along_x {
                                m.p(x0 + len * t, y0 + wid * f(k))
                            } else {
                                m.p(x0 + len * f(k), y0 + wid * t)
                            });
                        }
                    }
                    p.add(egui::Shape::line(pts, line));
                }
            }
            dim(
                &p,
                m.p(x0, y0),
                m.p(x0 + len, y0),
                vec2(0.0, 26.0),
                &t!("Longueur {}", "Length {}", n(len)),
            );
            dim(
                &p,
                m.p(x0, y0),
                m.p(x0, y0 + wid),
                vec2(-26.0, 0.0),
                &t!("Largeur {}", "Width {}", n(wid)),
            );
            let (fx, fy) = anchor.frac();
            cross(
                &p,
                m.p(x0 + fx * len, y0 + fy * wid),
                &format!("X{} Y{}", n(x), n(y)),
            );
        }
        Template::RectPocket {
            anchor,
            x,
            y,
            len,
            wid,
            corner_r,
            ..
        }
        | Template::RectContour {
            anchor,
            x,
            y,
            len,
            wid,
            corner_r,
            ..
        } => {
            let (x0, y0) = vps::rect_origin(anchor, x, y, len, wid);
            let contour = matches!(t, Template::RectContour { .. });
            let inside = matches!(
                t,
                Template::RectContour {
                    side: Side::Inside,
                    ..
                }
            );
            let on_line = matches!(
                t,
                Template::RectContour {
                    side: Side::OnLine,
                    ..
                }
            );
            let m = Map::fit(
                rect,
                [x0 - r * 2.0, y0 - r * 2.0],
                [x0 + len + r * 2.0, y0 + wid + r * 2.0],
                pad,
            );
            let rr = rrect(&m, x0, y0, x0 + len, y0 + wid);
            let rad = m.len(corner_r).min(rr.width() / 2.0).min(rr.height() / 2.0);
            if contour {
                if !inside {
                    p.rect_filled(rr, rad, PART);
                } else {
                    p.rect_filled(rr.expand(m.len(r * 2.0)), 4.0, PART);
                    p.rect_filled(rr, rad, Color32::from_rgb(9, 12, 17));
                }
                p.rect_stroke(rr, rad, Stroke::new(2.0_f32, EDGE));
                // tool on the right side, in the middle of the bottom
                let off = if on_line {
                    0.0
                } else if inside {
                    r
                } else {
                    -r
                };
                tool_mark(&p, m.p(x0 + len / 2.0, y0 + off), m.len(r));
            } else {
                p.rect_filled(rr, rad, CUT.gamma_multiply(0.75));
                p.rect_stroke(rr, rad, Stroke::new(1.5_f32, EDGE));
            }
            dim(
                &p,
                m.p(x0, y0),
                m.p(x0 + len, y0),
                vec2(0.0, 30.0),
                &t!("Longueur {}", "Length {}", n(len)),
            );
            dim(
                &p,
                m.p(x0, y0),
                m.p(x0, y0 + wid),
                vec2(-30.0, 0.0),
                &t!("Largeur {}", "Width {}", n(wid)),
            );
            if corner_r > 0.0 {
                let cc = m.p(x0 + len - corner_r, y0 + wid - corner_r);
                let d = vec2(
                    std::f32::consts::FRAC_1_SQRT_2,
                    -std::f32::consts::FRAC_1_SQRT_2,
                ) * m.len(corner_r);
                p.line_segment([cc, cc + d], Stroke::new(1.2_f32, DIMC));
                arrow(&p, cc + d, d, DIMC);
                label(
                    &p,
                    cc + d + vec2(6.0, -4.0),
                    Align2::LEFT_BOTTOM,
                    &format!("R {}", n(corner_r)),
                );
            }
            let (fx, fy) = anchor.frac();
            let at = m.p(x0 + fx * len, y0 + fy * wid);
            cross(&p, at, &format!("X{} Y{}", n(x), n(y)));
        }
        Template::CircPocket { x, y, dia, .. } | Template::CircContour { x, y, dia, .. } => {
            let helix = matches!(t, Template::CircPocket { helix: true, .. });
            let contour = matches!(t, Template::CircContour { .. });
            let inside = matches!(
                t,
                Template::CircContour {
                    side: Side::Inside,
                    ..
                }
            );
            let on_line = matches!(
                t,
                Template::CircContour {
                    side: Side::OnLine,
                    ..
                }
            );
            let rad = dia / 2.0;
            let ext = rad + r * 2.5;
            let m = Map::fit(rect, [x - ext, y - ext], [x + ext, y + ext], pad);
            let cc = m.p(x, y);
            let rs = m.len(rad);
            if contour {
                if !inside {
                    p.circle_filled(cc, rs, PART);
                } else {
                    p.rect_filled(
                        Rect::from_center_size(cc, Vec2::splat(m.len(2.0 * ext - r))),
                        4.0,
                        PART,
                    );
                    p.circle_filled(cc, rs, Color32::from_rgb(9, 12, 17));
                }
                p.circle_stroke(cc, rs, Stroke::new(2.0_f32, EDGE));
                let off = if on_line {
                    rad
                } else if inside {
                    rad - r
                } else {
                    rad + r
                };
                tool_mark(&p, m.p(x + off, y), m.len(r));
            } else {
                p.circle_filled(cc, rs, CUT.gamma_multiply(0.75));
                p.circle_stroke(cc, rs, Stroke::new(1.5_f32, EDGE));
                if helix {
                    let rh = (rad - r).min(0.5 * r).max(0.0);
                    p.circle_stroke(cc, m.len(rh).max(3.0), Stroke::new(1.5_f32, TOOLC));
                    label(
                        &p,
                        cc + vec2(m.len(rh) + 6.0, -6.0),
                        Align2::LEFT_BOTTOM,
                        tr("hélice"),
                    );
                }
            }
            dim(
                &p,
                m.p(x - rad, y),
                m.p(x + rad, y),
                vec2(0.0, rs + 24.0),
                &format!("Ø {}", n(dia)),
            );
            cross(&p, cc, &t!("centre X{} Y{}", "center X{} Y{}", n(x), n(y)));
        }
        Template::Slot {
            ax,
            ay,
            bx,
            by,
            wid,
        } => {
            // half-width of the slot
            let half = r.max(wid / 2.0);
            let m = Map::fit(
                rect,
                [ax.min(bx) - half * 2.0, ay.min(by) - half * 2.0],
                [ax.max(bx) + half * 2.0, ay.max(by) + half * 2.0],
                pad,
            );
            let (a, b) = (m.p(ax, ay), m.p(bx, by));
            p.line_segment(
                [a, b],
                Stroke::new(m.len(half * 2.0).max(4.0), CUT.gamma_multiply(0.85)),
            );
            p.circle_filled(a, m.len(half).max(2.0), CUT.gamma_multiply(0.85));
            p.circle_filled(b, m.len(half).max(2.0), CUT.gamma_multiply(0.85));
            p.line_segment([a, b], Stroke::new(1.0_f32, EDGE));
            cross(&p, a, &format!("A  X{} Y{}", n(ax), n(ay)));
            cross(&p, b, &format!("B  X{} Y{}", n(bx), n(by)));
            let d = b - a;
            let nrm = if d.length() > 1.0 {
                vec2(-d.y, d.x).normalized()
            } else {
                vec2(0.0, -1.0)
            };
            let w = m.len(half);
            let mid = a + d / 2.0;
            dim(&p, mid - nrm * w, mid + nrm * w, Vec2::ZERO, "");
            label(
                &p,
                mid + nrm * (w + 6.0),
                Align2::CENTER_BOTTOM,
                &if wid > c.tool_dia {
                    t!("Largeur {}", "Width {}", n(wid))
                } else {
                    t!("largeur = Ø outil {}", "width = tool Ø {}", n(c.tool_dia))
                },
            );
        }
        Template::DrillGrid {
            anchor,
            x: rx,
            y: ry,
            nx,
            ny,
            dx,
            dy,
            mode,
            hole_dia,
            finish,
        } => {
            let helix = mode == Drill::Helix;
            // box of the hole centers, its reference point at (rx, ry) (#71)
            let (lx, ly) = (dx * (nx.max(1) - 1) as f64, dy * (ny.max(1) - 1) as f64);
            let (x, y) = vps::rect_origin(anchor, rx, ry, lx, ly);
            let (x1, y1) = (x + lx, y + ly);
            let mg = dx.abs().max(dy.abs()).max(1.0) * 0.5;
            let m = Map::fit(
                rect,
                [x.min(x1) - mg, y.min(y1) - mg],
                [x.max(x1) + mg, y.max(y1) + mg],
                pad,
            );
            // HELIX: the holes at their real size (#25)
            let hr = if helix {
                m.len(hole_dia / 2.0).max(3.0)
            } else {
                6.0
            };
            p.rect_filled(
                Rect::from_two_pos(
                    m.p(x.min(x1) - mg, y.min(y1) - mg),
                    m.p(x.max(x1) + mg, y.max(y1) + mg),
                ),
                4.0,
                PART,
            );
            for j in 0..ny.min(60) {
                for i in 0..nx.min(60) {
                    let c = m.p(x + i as f64 * dx, y + j as f64 * dy);
                    p.circle_filled(c, hr, Color32::from_rgb(9, 12, 17));
                    p.circle_stroke(c, hr, Stroke::new(1.5_f32, EDGE));
                }
            }
            if nx > 1 {
                dim(
                    &p,
                    m.p(x, y),
                    m.p(x + dx, y),
                    vec2(0.0, 24.0),
                    &t!("Pas X {}", "Spacing X {}", n(dx)),
                );
            }
            if ny > 1 {
                dim(
                    &p,
                    m.p(x, y),
                    m.p(x, y + dy),
                    vec2(-24.0, 0.0),
                    &t!("Pas Y {}", "Spacing Y {}", n(dy)),
                );
            }
            label(
                &p,
                rect.right_top() + vec2(-12.0, 28.0),
                Align2::RIGHT_TOP,
                &t!("{nx} × {ny} trous", "{nx} × {ny} holes"),
            );
            if helix {
                label(
                    &p,
                    rect.right_top() + vec2(-12.0, 48.0),
                    Align2::RIGHT_TOP,
                    &helix_label(hole_dia, finish, inch),
                );
            }
            // box of the hole centers, dashed, and its reference point like RECT (#71)
            let (b0, b1) = (m.p(x.min(x1), y.min(y1)), m.p(x.max(x1), y.max(y1)));
            let (bl, br) = (pos2(b0.x, b1.y), pos2(b1.x, b0.y));
            p.add(egui::Shape::dashed_line(
                &[b0, br, b1, bl, b0],
                Stroke::new(1.0_f32, DIMC),
                6.0,
                4.0,
            ));
            let (fx, fy) = anchor.frac();
            let rp = m.p(x + fx * lx, y + fy * ly);
            cross(&p, rp, "");
            // label outside the hole there (drawn at its real size in HELIX)
            label(
                &p,
                rp + vec2(-(hr + 4.0), hr + 2.0),
                Align2::RIGHT_TOP,
                &format!("X{} Y{}", n(rx), n(ry)),
            );
        }
        Template::BoltCircle {
            x,
            y,
            dia,
            n: nh,
            start_deg,
            mode,
            hole_dia,
            finish,
        } => {
            let helix = mode == Drill::Helix;
            let rad = dia / 2.0;
            let ext = rad * 1.35;
            let m = Map::fit(rect, [x - ext, y - ext], [x + ext, y + ext], pad);
            let cc = m.p(x, y);
            let hr = if helix {
                m.len(hole_dia / 2.0).max(3.0)
            } else {
                6.0
            };
            p.circle_filled(cc, m.len(ext), PART);
            p.add(egui::Shape::dashed_line(
                &(0..=96)
                    .map(|k| cc + Vec2::angled(k as f32 / 96.0 * TAU) * m.len(rad))
                    .collect::<Vec<_>>(),
                Stroke::new(1.0_f32, DIMC),
                6.0,
                4.0,
            ));
            for k in 0..nh.min(360) {
                let a = (start_deg + 360.0 * k as f64 / nh.max(1) as f64).to_radians();
                let h = m.p(x + rad * a.cos(), y + rad * a.sin());
                p.circle_filled(h, hr, Color32::from_rgb(9, 12, 17));
                p.circle_stroke(h, hr, Stroke::new(1.5_f32, if k == 0 { VAL } else { EDGE }));
            }
            let a0 = start_deg.to_radians();
            let h0 = m.p(x + rad * a0.cos(), y + rad * a0.sin());
            p.line_segment([cc, h0], Stroke::new(1.0_f32, VAL));
            // outside the first hole (drawn at its real size in HELIX), aligned away from the center
            let d = (h0 - cc).normalized();
            let side = if d.x >= 0.0 {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            };
            label(
                &p,
                h0 + d * (hr + 6.0),
                side,
                &t!("1er trou {}°", "1st hole {}°", vnum(start_deg, false)),
            );
            dim(
                &p,
                m.p(x - rad, y),
                m.p(x + rad, y),
                vec2(0.0, m.len(ext) + 8.0),
                &t!("Ø {} · {nh} trous", "Ø {} · {nh} holes", n(dia)),
            );
            if helix {
                label(
                    &p,
                    rect.right_top() + vec2(-12.0, 28.0),
                    Align2::RIGHT_TOP,
                    &helix_label(hole_dia, finish, inch),
                );
            }
            cross(&p, cc, &t!("centre X{} Y{}", "center X{} Y{}", n(x), n(y)));
        }
        Template::Engrave { .. } => {} // drawn below
        Template::Import { .. } => drawing_sketch(&p, rect, pad, t, c, d),
        Template::RectBoss {
            anchor,
            x,
            y,
            len,
            wid,
            corner_r,
            around,
            ..
        } => {
            let (x0, y0) = vps::rect_origin(anchor, x, y, len, wid);
            let (x1, y1) = (x0 + len, y0 + wid);
            let m = Map::fit(
                rect,
                [x0 - around, y0 - around],
                [x1 + around, y1 + around],
                pad,
            );
            let out = rrect(&m, x0 - around, y0 - around, x1 + around, y1 + around);
            p.rect_filled(out, 2.0, CUT.gamma_multiply(0.7));
            let boss = rrect(&m, x0, y0, x1, y1);
            p.rect_filled(boss, m.len(corner_r), PART);
            p.rect_stroke(boss, m.len(corner_r), Stroke::new(2.0_f32, EDGE));
            tool_mark(&p, m.p(x1 + r, y0 + wid * 0.3), m.len(r));
            dim(
                &p,
                m.p(x0, y0),
                m.p(x1, y0),
                vec2(0.0, m.len(around) + 24.0),
                &t!("Longueur {}", "Length {}", n(len)),
            );
            dim(
                &p,
                m.p(x0, y0),
                m.p(x0, y1),
                vec2(-m.len(around) - 24.0, 0.0),
                &t!("Largeur {}", "Width {}", n(wid)),
            );
            let mid = y0 + wid * 0.6;
            dim(
                &p,
                m.p(x1, mid),
                m.p(x1 + around, mid),
                Vec2::ZERO,
                &n(around),
            );
            let (fx, fy) = anchor.frac();
            cross(
                &p,
                m.p(x0 + fx * len, y0 + fy * wid),
                &format!("X{} Y{}", n(x), n(y)),
            );
        }
        Template::CircBoss {
            x, y, dia, around, ..
        } => {
            let (rb, ro) = (dia / 2.0, dia / 2.0 + around);
            let m = Map::fit(rect, [x - ro, y - ro], [x + ro, y + ro], pad);
            let cc = m.p(x, y);
            p.circle_filled(cc, m.len(ro), CUT.gamma_multiply(0.7));
            p.circle_filled(cc, m.len(rb), PART);
            p.circle_stroke(cc, m.len(rb), Stroke::new(2.0_f32, EDGE));
            let a = 0.6f64;
            tool_mark(
                &p,
                m.p(x + (rb + r) * a.cos(), y + (rb + r) * a.sin()),
                m.len(r),
            );
            dim(
                &p,
                m.p(x - rb, y),
                m.p(x + rb, y),
                vec2(0.0, m.len(ro) + 22.0),
                &format!("Ø {}", n(dia)),
            );
            dim(&p, m.p(x - ro, y), m.p(x - rb, y), Vec2::ZERO, &n(around));
            cross(&p, cc, &t!("centre X{} Y{}", "center X{} Y{}", n(x), n(y)));
        }
        Template::HoleList {
            ref pts,
            mode,
            hole_dia,
            ..
        } => {
            // no diameter of their own: the drill makes them
            let rh = match mode {
                Drill::Simple | Drill::Peck => r,
                _ => hole_dia / 2.0,
            };
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for q in pts.iter().chain(&[(0.0, 0.0)]) {
                lo = [lo[0].min(q.0 - rh), lo[1].min(q.1 - rh)];
                hi = [hi[0].max(q.0 + rh), hi[1].max(q.1 + rh)];
            }
            let m = Map::fit(rect, lo, hi, pad);
            let box_ = rrect(&m, lo[0], lo[1], hi[0], hi[1]);
            p.rect_filled(box_.expand(14.0), 4.0, PART);
            cross(&p, m.p(0.0, 0.0), "X0 Y0");
            for (i, q) in pts.iter().enumerate() {
                let (at, rr) = (m.p(q.0, q.1), m.len(rh).max(5.0));
                p.circle_filled(at, rr, Color32::from_rgb(9, 12, 17));
                p.circle_stroke(at, rr, Stroke::new(1.5_f32, EDGE));
                label(
                    &p,
                    at + vec2(rr * 0.7 + 4.0, -rr * 0.7 - 2.0),
                    Align2::LEFT_BOTTOM,
                    &if pts.len() <= 12 {
                        format!("{} · X{} Y{}", i + 1, n(q.0), n(q.1))
                    } else {
                        format!("{}", i + 1)
                    },
                );
            }
        }
        Template::Chamfer {
            circle,
            anchor,
            x,
            y,
            len,
            wid,
            corner_r,
            dia,
            side,
        } => {
            // the edge from above on the left, its section with the cutter on the right
            let (l, s) = rect.split_left_right_at_fraction(0.56);
            let w = c.bevel.width * if side == Side::Outside { -1.0 } else { 1.0 };
            let fill = if side == Side::Outside {
                PART
            } else {
                Color32::from_rgb(9, 12, 17)
            };
            let st = Stroke::new(2.0_f32, EDGE);
            let thin = Stroke::new(1.0_f32, EDGE);
            let pad = pad * 0.8;
            if circle {
                let ra = dia / 2.0;
                let m = Map::fit(l, [x - ra, y - ra], [x + ra, y + ra], pad);
                let cc = m.p(x, y);
                p.circle(cc, m.len(ra), fill, st);
                p.circle_stroke(cc, m.len((ra + w).max(0.0)), thin);
                dim(
                    &p,
                    m.p(x - ra, y),
                    m.p(x + ra, y),
                    vec2(0.0, m.len(ra) + 22.0),
                    &format!("Ø {}", n(dia)),
                );
                cross(&p, cc, &format!("X{} Y{}", n(x), n(y)));
            } else {
                let (x0, y0) = vps::rect_origin(anchor, x, y, len, wid);
                let (x1, y1) = (x0 + len, y0 + wid);
                let m = Map::fit(l, [x0, y0], [x1, y1], pad);
                p.rect(rrect(&m, x0, y0, x1, y1), m.len(corner_r), fill, st);
                let inner = rrect(&m, x0 - w, y0 - w, x1 + w, y1 + w);
                p.rect_stroke(inner, m.len((corner_r + w).max(0.0)), thin);
                dim(
                    &p,
                    m.p(x0, y0),
                    m.p(x1, y0),
                    vec2(0.0, 24.0),
                    &t!("Longueur {}", "Length {}", n(len)),
                );
                dim(
                    &p,
                    m.p(x0, y0),
                    m.p(x0, y1),
                    vec2(-24.0, 0.0),
                    &t!("Largeur {}", "Width {}", n(wid)),
                );
                let (fx, fy) = anchor.frac();
                cross(
                    &p,
                    m.p(x0 + fx * len, y0 + fy * wid),
                    &format!("X{} Y{}", n(x), n(y)),
                );
            }
            bevel_section(&p, s.shrink(16.0), c);
        }
    }
    let serial_no = serial;
    if let Template::Engrave {
        anchor,
        x,
        y,
        ref text,
        serial,
        digits,
        height,
        angle,
    } = *t
    {
        // the text as engraved (serial number: zeros), its frame turned around the reference point
        // same width as the program (VPS frame), the next number drawn in it
        let w = engrave::width(&vps::engrave_text(text, serial, digits), height);
        let shown = if serial {
            engrave::serial_text(digits as usize, serial_no)
        } else {
            text.clone()
        };
        let (hx, hy) = vps::engrave_start(anchor, x, y, w, height, angle);
        let (s, co) = angle.to_radians().sin_cos();
        let at = |u: f64, v: f64| [hx + u * co - v * s, hy + u * s + v * co];
        let frame = [at(0.0, 0.0), at(w, 0.0), at(w, height), at(0.0, height)];
        let strokes = engrave::strokes(&shown, hx, hy, angle, height);
        let all = frame.iter().chain(strokes.iter().flatten());
        let (mut mn, mut mx) = ([f64::MAX; 2], [f64::MIN; 2]);
        for q in all {
            for k in 0..2 {
                mn[k] = mn[k].min(q[k]);
                mx[k] = mx[k].max(q[k]);
            }
        }
        // no dimension lines around the text: it gets most of the sketch
        let m = Map::fit(rect, mn, mx, 44.0);
        p.add(egui::Shape::convex_polygon(
            frame.iter().map(|q| m.p(q[0], q[1])).collect(),
            PART,
            Stroke::new(1.0_f32, DIMC.gamma_multiply(0.6)),
        ));
        for st in &strokes {
            p.add(egui::Shape::line(
                st.iter().map(|q| m.p(q[0], q[1])).collect(),
                Stroke::new(2.0_f32, EDGE),
            ));
        }
        let (fx, fy) = anchor.frac();
        let r = at(fx * w, fy * height);
        cross(&p, m.p(r[0], r[1]), &format!("X{} Y{}", n(x), n(y)));
        let info = t!(
            "hauteur {} · angle {}°",
            "height {} · angle {}°",
            n(height),
            vnum(angle, false)
        );
        let info = if serial {
            t!(
                "{info} · n° {} ({digits} chiffres)",
                "{info} · no. {} ({digits} digits)",
                shown
            )
        } else {
            info
        };
        p.text(
            rect.left_top() + vec2(12.0, 26.0),
            Align2::LEFT_TOP,
            info,
            FontId::proportional(12.5),
            VAL,
        );
    }
    let note = match t {
        Template::RectContour {
            side: Side::Outside,
            ..
        }
        | Template::CircContour {
            side: Side::Outside,
            ..
        } => tr("outil à l'extérieur (rouge)"),
        Template::RectContour {
            side: Side::Inside, ..
        }
        | Template::CircContour {
            side: Side::Inside, ..
        } => tr("outil à l'intérieur (rouge)"),
        Template::RectContour {
            side: Side::OnLine, ..
        }
        | Template::CircContour {
            side: Side::OnLine, ..
        } => tr("outil sur la ligne (rouge)"),
        Template::Import { .. } if d.is_some() => tr("couleur = rôle · rouge = attache"),
        _ => "",
    };
    if !note.is_empty() {
        p.text(
            rect.left_bottom() + vec2(12.0, -8.0),
            Align2::LEFT_BOTTOM,
            note,
            FontId::proportional(12.5),
            DIM,
        );
    }
    p.text(
        rect.right_bottom() + vec2(-12.0, -8.0),
        Align2::RIGHT_BOTTOM,
        t!("cotes en {}", "dimensions in {}", ulabel(inch)),
        FontId::proportional(12.5),
        DIM,
    );
}

// ---------------------------------------------------------------------------
// Toolpath preview
// ---------------------------------------------------------------------------

/// `env`: machine travel in work coordinates (framed on it unless PART, drawn dashed).
pub(super) fn preview(
    ui: &mut egui::Ui,
    size: Vec2,
    an: Option<&Analysis>,
    g: &mut Gfx,
    env: Option<([f32; 3], [f32; 3])>,
) {
    let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
    let rect = resp.rect;
    painter.add(tc::view_plate(rect));
    if resp.dragged_by(egui::PointerButton::Primary) {
        g.drag(resp.drag_delta());
    }
    if resp.dragged_by(egui::PointerButton::Secondary) {
        g.pan += resp.drag_delta();
    }
    if let Some(m) = ui
        .input(|i| i.multi_touch())
        .filter(|_| resp.contains_pointer())
    {
        g.zoom = (g.zoom * m.zoom_delta).clamp(0.05, 80.0);
        g.pan += m.translation_delta;
    }
    if resp.hovered() {
        let s = ui.input(|i| i.raw_scroll_delta.y);
        if s != 0.0 {
            g.zoom = (g.zoom * (s * 0.002).exp()).clamp(0.05, 80.0);
        }
    }
    if resp.double_clicked() {
        g.zoom = 1.0;
        g.pan = Vec2::ZERO;
    }
    painter.text(
        rect.left_top() + vec2(12.0, 8.0),
        Align2::LEFT_TOP,
        tr("APERÇU DU PARCOURS"),
        FontId::proportional(12.5),
        DIM,
    );
    let Some(an) = an.filter(|a| a.has_motion) else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            tr("Pas de parcours (voir le message)"),
            FontId::proportional(16.0),
            DIM,
        );
        return;
    };
    let proj = |v: [f32; 3]| g.proj(v);
    let mn = an.min.map(|v| v as f32);
    let mx = an.max.map(|v| v as f32);
    let mut fit: Vec<[f32; 3]> = super::box_corners(mn, mx).to_vec();
    if let Some((lo, hi)) = env.filter(|_| !g.part) {
        fit.extend(super::box_corners(lo, hi));
    }
    let mut bx = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for c in &fit {
        let (x, y) = proj(*c);
        bx = (bx.0.min(x), bx.1.max(x), bx.2.min(y), bx.3.max(y));
    }
    let w = (bx.1 - bx.0).max(1.0);
    let h = (bx.3 - bx.2).max(1.0);
    let scale = ((rect.width() - 30.0) / w).min((rect.height() - 40.0) / h) * 0.9 * g.zoom;
    let mid = ((bx.0 + bx.1) / 2.0, (bx.2 + bx.3) / 2.0);
    let center = rect.center() + vec2(0.0, 8.0) + g.pan;
    let to_s = |v: [f32; 3]| {
        let (x, y) = proj(v);
        pos2(
            center.x + (x - mid.0) * scale,
            center.y - (y - mid.1) * scale,
        )
    };
    let p = painter.with_clip_rect(rect.shrink(1.0));
    // machine travel, dashed
    if let Some((lo, hi)) = env {
        let ec = super::box_corners(lo, hi);
        let st = Stroke::new(1.0_f32, theme::VANADIUM.gamma_multiply(0.55));
        for i in 0..8usize {
            for b in [1usize, 2, 4] {
                if i & b == 0 {
                    p.extend(egui::Shape::dashed_line(
                        &[to_s(ec[i]), to_s(ec[i | b])],
                        st,
                        6.0,
                        5.0,
                    ));
                }
            }
        }
    }
    let zr = (mx[2] - mn[2]).max(1e-3);
    for s in &an.segs {
        let (a, b) = (to_s(s.a), to_s(s.b));
        if s.rapid {
            p.extend(egui::Shape::dashed_line(
                &[a, b],
                Stroke::new(1.0_f32, Color32::from_rgb(210, 160, 40)),
                5.0,
                4.0,
            ));
        } else {
            // deeper = lighter
            let t = ((mx[2] - (s.a[2] + s.b[2]) / 2.0) / zr).clamp(0.0, 1.0);
            let col = Color32::from_rgb((60.0 + 60.0 * t) as u8, (120.0 + 100.0 * t) as u8, 255);
            p.line_segment([a, b], Stroke::new(1.5_f32, col));
        }
    }
    let len = (mx[0] - mn[0]).max(mx[1] - mn[1]).max(1.0) * 0.12;
    let o = to_s([0.0; 3]);
    for &k in g.shown_axes() {
        let mut e = [0.0f32; 3];
        e[k] = len;
        let pe = to_s(e);
        p.line_segment([o, pe], Stroke::new(2.0_f32, AXIS_COL[k]));
        p.text(
            pe,
            Align2::LEFT_BOTTOM,
            AXES[k],
            FontId::proportional(13.0),
            AXIS_COL[k],
        );
    }
    p.text(
        rect.right_bottom() + vec2(-12.0, -8.0),
        Align2::RIGHT_BOTTOM,
        if g.flat {
            tr("pointillé : rapide · bleu : coupe · glisser : déplacer")
        } else {
            tr("pointillé : rapide · bleu : avance (plus clair = plus profond) · glisser : tourner")
        },
        FontId::proportional(11.5),
        DIM,
    );
    g.home_button(ui, rect);
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

/// Templates in the order of the buttons: shapes, holes, text, drawings.
const ORDER: [usize; 14] = [0, 1, 2, 3, 4, 10, 11, 5, 13, 6, 7, 12, 8, 9];

pub(super) const KINDS: [&str; 14] = [
    "FACING",
    "RECT POCKET",
    "CIRC POCKET",
    "RECT CONTOUR",
    "CIRC CONTOUR",
    "SLOT",
    "DRILL GRID",
    "BOLT CIRCLE",
    "ENGRAVE",
    "IMPORT DXF/SVG",
    "RECT BOSS",
    "CIRC BOSS",
    "HOLE LIST",
    "CHAMFER",
];

impl App {
    /// Top of the machine Z for the VPS programs (#24), in program units: the homed
    /// position (-$27). None without homing ($22 = 0) or with Z homing downwards ($23):
    /// machine coordinates don't say where the top is then. Settings not read yet
    /// (offline): homing assumed, with the usual 1 mm pull-off.
    pub(super) fn vps_z_top(&self) -> Option<f64> {
        if self.grbl.get(&22).is_some_and(|v| *v == 0.0) {
            return None;
        }
        if self.grbl.get(&23).is_some_and(|v| (*v as u32) & 4 != 0) {
            return None;
        }
        let pull = self
            .grbl
            .get(&27)
            .copied()
            .filter(|v| *v >= 0.0)
            .unwrap_or(1.0);
        Some(-pull / if self.vps_c.inch { 25.4 } else { 1.0 })
    }

    /// Changes the template units (all dimensions and feeds are converted).
    /// MM / INCH changed (top bar, SETTING, imported settings): the VPS page follows (#22).
    pub(super) fn follow_units(&mut self) {
        if self.units_seen != self.settings.inch {
            self.units_seen = self.settings.inch;
            self.vps_set_inch(self.settings.inch);
        }
    }

    pub(super) fn vps_set_inch(&mut self, inch: bool) {
        if self.vps_c.inch == inch {
            return;
        }
        let k = if inch { 1.0 / 25.4 } else { 25.4 };
        self.vps_tpls = self.vps_tpls.iter().map(|t| t.scaled(k)).collect();
        self.plan.plan = self.plan.plan.scaled(k, inch);
        self.plan.made = None;
        self.vps_c = vps::Common {
            inch,
            ..self.vps_c.scaled(k)
        };
        self.vps_cache = None;
    }

    /// Reads a drawing for the IMPORT template and shows that template (#30).
    pub(super) fn vps_load_drawing(&mut self, p: &std::path::Path) {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let res = std::fs::read(p)
            .map_err(|e| t!("{name} : {e}", "{name}: {e}"))
            .and_then(|b| crate::drawing::load(&name, &b));
        match res {
            Ok(d) => {
                if let Some(dir) = p.parent() {
                    self.settings.last_dir = dir.to_string_lossy().to_string();
                }
                let mut d = crate::drawing::Imported::new(name, d);
                if let Some(Template::Import { tabs, .. }) = self
                    .vps_tpls
                    .iter()
                    .find(|t| matches!(t, Template::Import { .. }))
                {
                    d.set_default_tabs(*tabs);
                }
                self.vps_drawing = Some(d);
                self.vps_drawing_rev += 1;
                self.vps_import_err = None;
                if let Some(k) = self
                    .vps_tpls
                    .iter()
                    .position(|t| matches!(t, Template::Import { .. }))
                {
                    self.vps_kind = k;
                }
            }
            Err(e) => self.vps_import_err = Some(e),
        }
    }

    /// Title of the inserted block and proposed file name of a template.
    pub(super) fn vps_names(&self, kind: usize) -> (String, String) {
        let t = &self.vps_tpls[kind];
        match (t, &self.vps_drawing) {
            (Template::Import { .. }, Some(d)) => {
                let stem = d.name.rsplit_once('.').map_or(d.name.as_str(), |(s, _)| s);
                (
                    format!("IMPORT {}", d.name),
                    format!("vps-import-{stem}.nc"),
                )
            }
            _ => (t.name().to_string(), t.file_name().to_string()),
        }
    }

    pub(super) fn screen_vps_paths(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let plasma = self.settings.plasma();
        self.vps_c.plasma = None;
        // Tool: diameter and description taken from the TOOL table
        if plasma {
            // #40: the kerf and the cut settings of the TOOL page
            ui.horizontal(|ui| {
                ui.label(t!("Tôle (charte TOOL)", "Sheet (TOOL chart)"));
                let s = &mut self.settings;
                egui::ComboBox::from_id_salt("cut-row")
                    .width(280.0)
                    .selected_text(RichText::new(cut_label(s.cut(), s.inch)).strong())
                    .show_ui(ui, |ui| {
                        for (i, r) in s.chart.iter().enumerate() {
                            let l = RichText::new(cut_label(r, s.inch)).size(17.0);
                            ui.selectable_value(&mut s.cut_sel, i, l);
                        }
                    });
            });
            ui.add_space(6.0);
            let (s, k) = (
                &self.settings.cut().p,
                if self.vps_c.inch { 25.4 } else { 1.0 },
            );
            self.vps_c.tool_dia = s.kerf / k;
            self.vps_c.plasma = Some(vps::Plasma {
                feed: s.feed / k,
                rpm: self.settings.spindle_max.max(1.0),
                pierce_h: s.pierce_h / k,
                pierce_s: s.pierce_s,
                cut_h: s.cut_h / k,
            });
            if !self
                .vps_tpls
                .get(self.vps_kind)
                .is_some_and(|t| t.for_plasma())
            {
                self.vps_kind = self
                    .vps_tpls
                    .iter()
                    .position(|t| t.for_plasma())
                    .unwrap_or(0);
            }
        } else if let Some(t) = self.tools.iter().find(|t| t.num == self.vps_c.tool) {
            self.vps_c.tool_dia = t.dia / if self.vps_c.inch { 25.4 } else { 1.0 };
            self.vps_c.tool_desc = t.desc.clone();
        } else {
            self.vps_c.tool = self.tools.first().map_or(0, |t| t.num);
        }

        // --- Template choice
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            // 14 templates on one row down to the 1260 px minimum: same width when there is
            // room, else as wide as their text (narrower padding)
            ui.spacing_mut().button_padding.x = 5.0;
            let room = ui.available_width() - 6.0 * (KINDS.len() - 1) as f32;
            let w = if room >= 134.0 * KINDS.len() as f32 {
                134.0
            } else {
                0.0
            };
            for i in ORDER {
                let k = KINDS[i];
                if plasma && !self.vps_tpls[i].for_plasma() {
                    continue;
                }
                tc::choice(ui, &mut self.vps_kind, i, k, vec2(w, 42.0));
            }
        });
        ui.add_space(4.0);

        let rest = ui.available_rect_before_wrap();
        // the form as wide as its rows, measured on the previous frame, its scroll bar right
        // against them (#57); the rest for the sketch / preview
        const BAR: f32 = 18.0;
        let kind_w = self.vps_kind.min(self.vps_tpls.len() - 1);
        let measured = self.vps_form_w.get(&kind_w).copied().unwrap_or(300.0);
        let lw = (measured + BAR).clamp(300.0, (rest.width() * 0.5).floor());
        let left = Rect::from_min_size(rest.min, vec2(lw, rest.height()));
        let right = Rect::from_min_max(pos2(left.max.x + 10.0, rest.min.y), rest.max);
        let mut new_inch = self.vps_c.inch;
        let mut form_w = 0.0f32;
        let param_before = self.vps_param;

        // --- Form
        ui.allocate_new_ui(UiBuilder::new().max_rect(left), |ui| {
            egui::ScrollArea::vertical().id_salt("vps-form").auto_shrink([false; 2]).show(ui, |ui| {
                let inch = self.vps_c.inch;
                let tools: Vec<(u32, String)> = self.tools.iter().map(|t| (t.num, format!("T{}  Ø{} {}  {}", t.num, fmt_len(t.dia, self.settings.inch), ulabel(self.settings.inch), t.desc))).collect();
                let kind = self.vps_kind.min(self.vps_tpls.len() - 1);
                let (table, mat, rpm_max) = (&self.tools, &mut self.vps_mat, self.settings.spindle_max);
                let t = &mut self.vps_tpls[kind];
                let c = &mut self.vps_c;
                let next_serial = &mut self.settings.serial;
                let drawing = &mut self.vps_drawing;
                let sel = &mut self.vps_param;
                let groups = &mut self.vps_groups_open;
                let gtabs = &mut self.vps_group_tabs;
                let box_size = drawing.as_ref().map(|d| vps::placed(t, c, d).1).map(|b| (b[2] - b[0], b[3] - b[1]));
                let has = |d: &Option<Imported>, r: Role| d.as_ref().is_some_and(|d| d.roles.contains(&r));
                tc::section(ui, &t!("COTES · {}", "DIMENSIONS · {}", tr(t.name()).to_uppercase()));
                egui::Grid::new(("vps-cotes", kind)).num_columns(2).striped(true).spacing([12.0, 6.0]).show(ui, |ui| match t {
                    Template::Face { anchor, x, y, len, wid, stepover, pattern } => {
                        row_anchor(ui, anchor);
                        row_len(ui, "X", x, inch);
                        row_len(ui, "Y", y, inch);
                        row_pos(ui, tr("Longueur (X)"), len, inch);
                        row_pos(ui, tr("Largeur (Y)"), wid, inch);
                        row_stepover(ui, stepover);
                        row_choice(ui, tr("Parcours"), pattern, &[(FacePattern::ZigzagX, "ZIGZAG X"), (FacePattern::ZigzagY, "ZIGZAG Y"), (FacePattern::OneWayX, "ONE WAY"), (FacePattern::Spiral, "SPIRAL")]);
                    }
                    Template::RectPocket { anchor, x, y, len, wid, corner_r, stepover } => {
                        row_anchor(ui, anchor);
                        row_len(ui, "X", x, inch);
                        row_len(ui, "Y", y, inch);
                        row_pos(ui, tr("Longueur (X)"), len, inch);
                        row_pos(ui, tr("Largeur (Y)"), wid, inch);
                        row_pos(ui, tr("Rayon de coin"), corner_r, inch);
                        row_choice(ui, tr("Entrée"), &mut c.helix_in, &[(true, "HELIX"), (false, "PLUNGE")]);
                        row_stepover(ui, stepover);
                    }
                    Template::CircPocket { x, y, dia, helix, stepover } => {
                        row_len(ui, tr("X du centre"), x, inch);
                        row_len(ui, tr("Y du centre"), y, inch);
                        row_pos(ui, tr("Diamètre"), dia, inch);
                        row_choice(ui, tr("Entrée"), helix, &[(true, "HELIX"), (false, "PLUNGE")]);
                        row_stepover(ui, stepover);
                    }
                    Template::RectContour { anchor, x, y, len, wid, corner_r, side } => {
                        row_anchor(ui, anchor);
                        row_len(ui, "X", x, inch);
                        row_len(ui, "Y", y, inch);
                        row_pos(ui, tr("Longueur (X)"), len, inch);
                        row_pos(ui, tr("Largeur (Y)"), wid, inch);
                        row_pos(ui, tr("Rayon de coin"), corner_r, inch);
                        row_choice(ui, tr("Outil"), side, &[(Side::Outside, "OUTSIDE"), (Side::Inside, "INSIDE"), (Side::OnLine, "ON LINE")]);
                        if *side != Side::OnLine {
                            row_lead(ui, c, inch, false);
                        }
                    }
                    Template::CircContour { x, y, dia, side } => {
                        row_len(ui, tr("X du centre"), x, inch);
                        row_len(ui, tr("Y du centre"), y, inch);
                        row_pos(ui, tr("Diamètre"), dia, inch);
                        row_choice(ui, tr("Outil"), side, &[(Side::Outside, "OUTSIDE"), (Side::Inside, "INSIDE"), (Side::OnLine, "ON LINE")]);
                        if *side != Side::OnLine {
                            row_lead(ui, c, inch, false);
                        }
                    }
                    Template::Slot { ax, ay, bx, by, wid } => {
                        row_len(ui, tr("Point A : X"), ax, inch);
                        row_len(ui, tr("Point A : Y"), ay, inch);
                        row_len(ui, tr("Point B : X"), bx, inch);
                        row_len(ui, tr("Point B : Y"), by, inch);
                        ui.label(tr("Largeur"));
                        ui.horizontal(|ui| {
                            pos_field(ui, tr("Largeur"), wid, inch);
                            ui.label(RichText::new(t!("0 = Ø de l'outil ({})", "0 = tool Ø ({})", vnum(c.tool_dia, inch))).color(DIM));
                        });
                        ui.end_row();
                    }
                    Template::DrillGrid { anchor, x, y, nx, ny, dx, dy, mode, hole_dia, finish } => {
                        row_anchor(ui, anchor);
                        row_len(ui, "X", x, inch);
                        row_len(ui, "Y", y, inch);
                        row_count(ui, tr("Trous en X"), nx, 200.0);
                        row_count(ui, tr("Trous en Y"), ny, 200.0);
                        row_len(ui, &t!("Pas en X", "Spacing in X"), dx, inch);
                        row_len(ui, &t!("Pas en Y", "Spacing in Y"), dy, inch);
                        row_drill(ui, mode, hole_dia, finish, c, inch);
                    }
                    Template::Engrave { anchor, x, y, text, serial, digits, height, angle } => {
                        row_anchor(ui, anchor);
                        row_len(ui, "X", x, inch);
                        row_len(ui, "Y", y, inch);
                        row_choice(ui, tr("Graver"), serial, &[(false, "TEXT"), (true, "SERIAL NO.")]);
                        if *serial {
                            row_count(ui, tr("Nombre de chiffres"), digits, 9.0);
                            ui.label(tr("Prochain numéro"));
                            tc::int_field(ui, next_serial, &NumSpec::new(tr("Prochain numéro"), 0).range(0.0, 999_999_999.0).width(150.0));
                            ui.end_row();
                        } else {
                            ui.label(tr("Texte"));
                            ui.add(egui::TextEdit::singleline(text).font(FontId::monospace(16.0)).min_size(vec2(0.0, 40.0)).vertical_align(egui::Align::Center).desired_width(250.0));
                            ui.end_row();
                        }
                        row_pos(ui, tr("Hauteur des lettres"), height, inch);
                        ui.label(tr("Angle"));
                        tc::num_field(ui, angle, &NumSpec::new(tr("Angle"), 2).suffix("°").range(-360.0, 360.0).width(150.0));
                        ui.end_row();
                    }
                    Template::BoltCircle { x, y, dia, n, start_deg, mode, hole_dia, finish } => {
                        row_len(ui, tr("X du centre"), x, inch);
                        row_len(ui, tr("Y du centre"), y, inch);
                        row_pos(ui, tr("Diamètre du cercle"), dia, inch);
                        row_count(ui, tr("Nombre de trous"), n, 360.0);
                        ui.label(tr("Angle du 1er trou"));
                        tc::num_field(ui, start_deg, &NumSpec::new(tr("Angle du 1er trou"), 2).suffix("°").range(-360.0, 360.0).width(150.0));
                        ui.end_row();
                        row_drill(ui, mode, hole_dia, finish, c, inch);
                    }
                    Template::RectBoss { anchor, x, y, len, wid, corner_r, around, stepover } => {
                        row_anchor(ui, anchor);
                        row_len(ui, "X", x, inch);
                        row_len(ui, "Y", y, inch);
                        row_pos(ui, tr("Longueur (X)"), len, inch);
                        row_pos(ui, tr("Largeur (Y)"), wid, inch);
                        row_pos(ui, tr("Rayon de coin"), corner_r, inch);
                        row_pos(ui, &t!("Matière autour", "Material around"), around, inch);
                        row_stepover(ui, stepover);
                    }
                    Template::CircBoss { x, y, dia, around, stepover } => {
                        row_len(ui, tr("X du centre"), x, inch);
                        row_len(ui, tr("Y du centre"), y, inch);
                        row_pos(ui, tr("Diamètre"), dia, inch);
                        row_pos(ui, &t!("Matière autour", "Material around"), around, inch);
                        row_stepover(ui, stepover);
                    }
                    Template::HoleList { pts, mode, hole_dia, finish } => {
                        row_drill(ui, mode, hole_dia, finish, c, inch);
                        row_points(ui, pts, inch);
                    }
                    Template::Chamfer { circle, anchor, x, y, len, wid, corner_r, dia, side } => {
                        row_choice(ui, &t!("Forme", "Shape"), circle, &[(false, "RECT"), (true, "CIRCLE")]);
                        row_choice(ui, &t!("Arête", "Edge"), side, &[(Side::Outside, "OUTSIDE"), (Side::Inside, "INSIDE")]);
                        if *circle {
                            row_len(ui, tr("X du centre"), x, inch);
                            row_len(ui, tr("Y du centre"), y, inch);
                            row_pos(ui, tr("Diamètre"), dia, inch);
                        } else {
                            row_anchor(ui, anchor);
                            row_len(ui, "X", x, inch);
                            row_len(ui, "Y", y, inch);
                            row_pos(ui, tr("Longueur (X)"), len, inch);
                            row_pos(ui, tr("Largeur (Y)"), wid, inch);
                            row_pos(ui, tr("Rayon de coin"), corner_r, inch);
                        }
                    }
                    Template::Import { anchor, x, y, stepover, tabs, tab_w, tab_h, tab_shape, on_line, on_line_depth, descent } => {
                        ui.label(tr("Dessin"));
                        ui.horizontal(|ui| {
                            if tc::btn(ui, "OPEN FILE…", vec2(150.0, 40.0), CARD_HI, true).on_hover_text(tr("Choisir un dessin .dxf ou .svg")).clicked() {
                                a.ui.push(UiAct::OpenBrowser(BrowseFor::Drawing));
                            }
                            ui.label(RichText::new(drawing.as_ref().map_or(tr("aucun fichier"), |d| d.name.as_str())).strong().color(CYAN));
                        });
                        ui.end_row();
                        if let Some(d) = drawing.as_mut() {
                            ui.label(tr("Unités du dessin"));
                            egui::ComboBox::from_id_salt("vps-unit").width(150.0).selected_text(RichText::new(d.unit.label()).size(15.0)).show_ui(ui, |ui| {
                                for u in drawing::Unit::ALL {
                                    ui.selectable_value(&mut d.unit, u, RichText::new(u.label()).size(17.0));
                                }
                            });
                            ui.end_row();
                        }
                        if let (Some(size), Some(d)) = (box_size, drawing.as_mut()) {
                            // shown and typed in the units of the drawing, not of the program (#121)
                            let [w, h] = d.in_drawing_units(size, inch);
                            for (axis, size, l) in [(0, w, tr("Hors tout X")), (1, h, tr("Hors tout Y"))] {
                                let mut v = size;
                                ui.label(l);
                                tc::num_field(ui, &mut v, &NumSpec::new(l, d.unit.decimals()).suffix(d.unit.label()).range(0.0, 1e6).width(150.0));
                                ui.end_row();
                                if v != size {
                                    d.resize(axis, size, v);
                                }
                            }
                            row_choice(ui, tr("Proportions"), &mut d.keep_ratio, &[(true, "LOCKED"), (false, "FREE")]);
                            ui.label(tr("Échelle"));
                            ui.horizontal(|ui| {
                                let [x, y] = d.scale.map(|s| vnum((s * 1e4).round() / 100.0, false));
                                let txt = if x == y { format!("{x} %") } else { format!("X {x} %  Y {y} %") };
                                if tc::btn(ui, "1:1", vec2(60.0, 40.0), CARD_HI, d.scale != [1.0; 2]).on_hover_text(tr("Reprendre la taille du fichier")).clicked() {
                                    d.scale = [1.0; 2];
                                }
                                ui.label(RichText::new(txt).color(CYAN));
                            });
                            ui.end_row();
                        }
                        row_anchor(ui, anchor);
                        row_len(ui, "X", x, inch);
                        row_len(ui, "Y", y, inch);
                        if has(drawing, Role::Pocket) {
                            row_stepover(ui, stepover);
                        }
                        if !plasma && has(drawing, Role::Outside) {
                            ui.label(tr("Attaches par défaut (OUTSIDE)"));
                            let old = *tabs;
                            if tc::int_field(ui, tabs, &NumSpec::new(tr("Attaches par défaut (OUTSIDE)"), 0).range(0.0, 20.0).width(150.0)) {
                                // the OUTSIDE contours still at the old default follow it
                                if let Some(d) = drawing.as_mut() {
                                    for (n, r) in d.tabs.iter_mut().zip(&d.roles) {
                                        if *r == Role::Outside && *n == old {
                                            *n = *tabs;
                                        }
                                    }
                                }
                            }
                            ui.end_row();
                        }
                        if has(drawing, Role::Outside) || has(drawing, Role::Inside) {
                            if !plasma {
                                row_choice(ui, tr("Descente"), descent, &[(Descent::Passes, "PASSES"), (Descent::Helix, "HELIX")]);
                            }
                            row_lead(ui, c, inch, !plasma && *descent == Descent::Helix);
                        }
                        // tab size and shape: the same for all the contours (#46)
                        if !plasma && drawing.as_ref().is_some_and(|d| d.tabs.iter().zip(&d.roles).any(|(n, r)| *n > 0 && matches!(r, Role::Outside | Role::Inside))) {
                            row_pos(ui, tr("Largeur d'attache"), tab_w, inch);
                            row_pos(ui, tr("Hauteur d'attache"), tab_h, inch);
                            row_choice(ui, tr("Forme d'attache"), tab_shape, &[(TabShape::Trapezoid, "TRAPEZOID"), (TabShape::Rect, "RECT")]);
                        }
                        if has(drawing, Role::OnLine) {
                            ui.label("ON LINE");
                            ui.checkbox(on_line, tr("usiner les contours ON LINE"));
                            ui.end_row();
                            if *on_line && !plasma {
                                row_pos(ui, tr("Profondeur ON LINE"), on_line_depth, inch);
                            }
                        }
                    }
                });
                if let (Template::Import { .. }, Some(d)) = (&*t, drawing.as_mut()) {
                    for note in &d.drawing.notes {
                        ui.label(RichText::new(format!("• {note}")).color(AMBER));
                    }
                }
                if let (Template::Import { .. }, Some(e)) = (&*t, &self.vps_import_err) {
                    ui.label(RichText::new(format!("⚠ {e}")).strong().color(Color32::from_rgb(255, 110, 90)));
                }
                let drill = t.is_drill();
                let engrave = matches!(t, Template::Engrave { .. });
                let contour = matches!(t, Template::RectContour { .. } | Template::CircContour { .. });
                // facing: only SPIRAL has a cutting direction to choose (#66)
                let dir_matters = !matches!(t, Template::Face { pattern: FacePattern::ZigzagX | FacePattern::ZigzagY | FacePattern::OneWayX, .. } | Template::Slot { .. }) && !drill && !engrave || matches!(t, Template::Slot { wid, .. } if *wid > c.tool_dia);
                let (bevel, thread) = (t.chamfers(), t.hole_mode() == Some(Drill::Thread));
                let (can_finish, can_low) = (t.can_finish(), t.can_start_low());

                ui.add_space(8.0);
                tc::section(ui, tr("PARAMÈTRES COMMUNS"));
                egui::Grid::new("vps-common").num_columns(2).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
                    if plasma {
                        ui.label(t!("Saignée, avance, hauteurs", "Kerf, feed, heights"));
                        ui.label(RichText::new(t!("réglées dans TOOL", "set in TOOL")).color(CYAN));
                        ui.end_row();
                    } else {
                    param_label(ui, tr("Outil (table TOOL)"), Param::Tool, sel);
                    let cur = tools.iter().find(|(n, _)| *n == c.tool).map_or(tr("(aucun outil)").to_string(), |(_, d)| d.clone());
                    egui::ComboBox::from_id_salt("vps-tool").width(250.0).selected_text(RichText::new(cur).size(15.0)).show_ui(ui, |ui| {
                        for (n, d) in &tools {
                            ui.selectable_value(&mut c.tool, *n, RichText::new(d).size(17.0));
                        }
                    });
                    ui.end_row();
                    if !drill {
                        ui.label(tr("Diamètre d'outil"));
                        ui.label(RichText::new(t!("{} {}  (repris de TOOL)", "{} {}  (from TOOL)", vnum(c.tool_dia, inch), ulabel(inch))).color(CYAN));
                        ui.end_row();
                    }
                    if let Some(tool) = table.iter().find(|x| x.num == c.tool) {
                        row_cutting(ui, mat, c, tool, drill, rpm_max);
                    }
                    param_label(ui, tr("Vitesse de broche"), Param::Rpm, sel);
                    tc::num_field(ui, &mut c.rpm, &NumSpec::new(tr("Vitesse de broche"), 0).suffix(tr("tr/min")).range(1.0, 100000.0).width(150.0));
                    ui.end_row();
                    if !drill {
                        param_label(ui, tr("Avance"), Param::Feed, sel);
                        feed_field(ui, tr("Avance"), &mut c.feed, inch);
                        ui.end_row();
                    }
                    let pl = if drill { tr("Avance de perçage") } else { tr("Avance de plongée") };
                    param_label(ui, pl, Param::Plunge, sel);
                    feed_field(ui, pl, &mut c.plunge, inch);
                    ui.end_row();
                    if can_low {
                        let l = t!("Départ (sous Z0)", "Start (below Z0)");
                        ui.label(&l).on_hover_text(t!(
                            "0 = le dessus de la pièce. Pour usiner au fond d'une poche déjà faite : sa profondeur.",
                            "0 = the top of the part. To machine the floor of a pocket already cut: its depth."
                        ));
                        pos_field(ui, &l, &mut c.from, inch);
                        ui.end_row();
                    }
                    if !bevel {
                        param_label(ui, tr("Profondeur totale"), Param::Depth, sel);
                        pos_field(ui, tr("Profondeur totale"), &mut c.depth, inch);
                        ui.end_row();
                    }
                    // engraving: one pass at the depth
                    if !engrave && !bevel && !thread {
                        let sl = if drill { tr("Débourrage (par coup)") } else { tr("Passe en Z") };
                        param_label(ui, sl, Param::StepZ, sel);
                        pos_field(ui, sl, &mut c.step_z, inch);
                        ui.end_row();
                    }
                    if bevel {
                        row_pos(ui, &t!("Largeur du chanfrein", "Chamfer width"), &mut c.bevel.width, inch);
                        let l = t!("Angle de la fraise", "Cutter angle");
                        ui.label(&l);
                        tc::num_field(ui, &mut c.bevel.angle, &NumSpec::new(&l, 1).suffix("°").range(10.0, 170.0).width(150.0));
                        ui.end_row();
                        row_pos(ui, &t!("Ø du bout (0 = pointue)", "Tip Ø (0 = sharp)"), &mut c.bevel.tip, inch);
                    }
                    if can_finish {
                        row_choice(ui, &t!("Ébauche + finition", "Rough + finish"), &mut c.finish.on, &[(false, "OFF"), (true, "ON")]);
                        if c.finish.on {
                            row_pos(ui, &t!("Laissé sur les parois", "Left on the walls"), &mut c.finish.side, inch);
                            if !contour {
                                row_pos(ui, &t!("Laissé au fond", "Left on the floor"), &mut c.finish.floor, inch);
                            }
                            let l = tr("Avance de finition");
                            ui.label(l);
                            feed_field(ui, l, &mut c.finish.feed, inch);
                            ui.end_row();
                        }
                    }
                    row_choice(ui, &t!("Arrosage", "Coolant"), &mut c.coolant, &[(vps::Coolant::Off, "OFF"), (vps::Coolant::Mist, "MIST M7"), (vps::Coolant::Flood, "FLOOD M8")]);
                    }
                    param_label(ui, tr("Z sécuritaire"), Param::SafeZ, sel);
                    pos_field(ui, tr("Z sécuritaire"), &mut c.safe_z, inch);
                    ui.end_row();
                    param_label(ui, tr("Repère pièce"), Param::Wcs, sel);
                    // one row: it sets the form width (#57)
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for n in 1..=6usize {
                            tc::choice(ui, &mut c.wcs, n, &format!("G{}", 53 + n), vec2(54.0, 40.0));
                        }
                    });
                    ui.end_row();
                    if dir_matters {
                        param_label(ui, tr("Sens d'usinage"), Param::Climb, sel);
                        choice_field(ui, &mut c.climb, &[(true, "CLIMB"), (false, "CONVENTIONAL")]);
                        ui.end_row();
                    }
                    param_label(ui, tr("Unités du programme"), Param::Units, sel);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        tc::choice(ui, &mut new_inch, false, "MM (G21)", vec2(120.0, 40.0));
                        tc::choice(ui, &mut new_inch, true, "INCH (G20)", vec2(120.0, 40.0));
                    });
                    ui.end_row();
                });
                // contours grouped by role (#60), after the tool parameters; each group
                // folds, changes all at once, and each contour still changes on its own
                if let (Template::Import { tabs: def_tabs, .. }, Some(d)) = (&*t, drawing.as_mut()) {
                    let def_tabs = *def_tabs;
                    ui.add_space(8.0);
                    tc::section(ui, tr("CONTOURS"));
                    // sizes in the units of the drawing, like the overall size (#121)
                    let k = d.scale;
                    let n = d.drawing.contours.len();
                    d.tabs.resize(n, 0);
                    let mut regroup = None;
                    for (g, (grole, gtxt)) in ROLES.iter().enumerate() {
                        let members: Vec<usize> = (0..n).filter(|i| d.roles[*i] == *grole).collect();
                        if members.is_empty() {
                            continue;
                        }
                        let open = &mut groups[g];
                        ui.horizontal(|ui| {
                            let txt = format!("{}   {}  ({})", if *open { "−" } else { "+" }, gtxt, members.len());
                            if tc::btn(ui, &txt, vec2(230.0, 38.0), CARD_HI, true).clicked() {
                                *open = !*open;
                            }
                            tc::dot(ui, role_color(*grole));
                        });
                        if !*open {
                            continue;
                        }
                        ui.indent(("vps-group", g), |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(RichText::new(tr("Tout le groupe :")).color(DIM));
                                for (role, txt) in ROLES {
                                    if role != *grole && !(plasma && role == Role::Pocket) && tc::btn(ui, txt, vec2(86.0, 34.0), CARD_HI, true).clicked() {
                                        regroup = Some((*grole, role));
                                    }
                                }
                            });
                            if !plasma && matches!(grole, Role::Outside | Role::Inside) {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(tr("Attaches de tous")).color(DIM));
                                    tc::int_field(ui, &mut gtabs[g], &NumSpec::new(tr("Attaches de tous"), 0).range(0.0, 20.0).width(110.0));
                                    if tc::btn(ui, tr("TOUS"), vec2(80.0, 34.0), CARD_HI, true).clicked() {
                                        d.set_group_tabs(*grole, gtabs[g]);
                                    }
                                });
                            }
                            ui.add_space(4.0);
                            for &i in &members {
                                let q = &d.drawing.contours[i];
                                let closed = q.is_closed();
                                let (w, h) = q.extents().map_or((0.0, 0.0), |e| ((e.max_x - e.min_x) * k[0], (e.max_y - e.min_y) * k[1]));
                                ui.horizontal(|ui| {
                                    tc::dot(ui, role_color(d.roles[i]));
                                    let kind = if closed { tr("fermé") } else { tr("ouvert") };
                                    ui.label(RichText::new(format!("{}  ·  {kind}  ·  {} × {} {}", i + 1, vnum_dec(w, d.unit.decimals()), vnum_dec(h, d.unit.decimals()), d.unit.label())).strong());
                                });
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for (role, txt) in ROLES {
                                        // an open contour has no inside: ON LINE or IGNORE only
                                        let ok = (closed || matches!(role, Role::OnLine | Role::Ignore)) && !(plasma && role == Role::Pocket);
                                        let changed = ui.add_enabled_ui(ok, |ui| tc::choice(ui, &mut d.roles[i], role, txt, vec2(86.0, 36.0))).inner;
                                        if changed && role == Role::Outside && d.tabs[i] == 0 {
                                            d.tabs[i] = def_tabs;
                                        }
                                    }
                                });
                                // tabs per closed OUTSIDE / INSIDE contour (#46)
                                if !plasma && closed && matches!(d.roles[i], Role::Outside | Role::Inside) {
                                    ui.horizontal(|ui| {
                                        ui.label(tr("Attaches"));
                                        tc::int_field(ui, &mut d.tabs[i], &NumSpec::new(&t!("Attaches du contour {}", "Tabs of contour {}", i + 1), 0).range(0.0, 20.0).width(110.0));
                                    });
                                }
                                ui.add_space(4.0);
                            }
                        });
                    }
                    if let Some((from, to)) = regroup {
                        d.set_group_role(from, to, def_tabs);
                    }
                }
                // width of the rows (the note below wraps to it)
                form_w = ui.min_rect().width();
                let note = if plasma {
                    tr("Z0 = dessus de la tôle. La torche s'allume à la hauteur de perçage et s'éteint avant la remontée.")
                } else {
                    tr("Z0 = dessus de la pièce. Broche horaire (M3) : avalant = poche/intérieur en G3, extérieur et surfaçage SPIRAL en G2.")
                };
                ui.label(RichText::new(note).color(DIM));
            });
        });
        // a parameter name touched (#59): its sketch in the big box
        if self.vps_param.is_some() && self.vps_param != param_before {
            self.vps_show_sketch = true;
        }
        // grows to the widest row (a row wider than the column pushes it out once)
        let prev = self.vps_form_w.get(&kind_w).copied().unwrap_or(300.0);
        if form_w > prev + 0.5 {
            self.vps_form_w.insert(kind_w, form_w.ceil());
        }
        if new_inch != self.vps_c.inch {
            self.vps_set_inch(new_inch);
        }

        // --- Generation (cached as long as nothing changes)
        self.vps_c.z_top = self.vps_z_top();
        self.vps_c.helix_warn = self.settings.vps_helix_warn;
        let kind = self.vps_kind.min(self.vps_tpls.len() - 1);
        let mut key = format!(
            "{:?}|{:?}|{}",
            self.vps_tpls[kind], self.vps_c, self.settings.serial
        );
        if let (Template::Import { .. }, Some(d)) = (&self.vps_tpls[kind], &self.vps_drawing) {
            // the drawing by its load count, not its (long) text
            key += &format!(
                "|{}|{:?}|{:?}|{:?}|{:?}",
                self.vps_drawing_rev, d.unit, d.roles, d.tabs, d.scale
            );
        }
        if self.vps_cache.as_ref().is_none_or(|(k, _, _)| *k != key) {
            let res =
                vps::generate_with(&self.vps_tpls[kind], &self.vps_c, self.vps_drawing.as_ref());
            let an = res.as_ref().ok().map(|g| {
                let clean: Vec<String> = g.lines.iter().map(|l| gcode::clean_line(l)).collect();
                gcode::analyze_tools(
                    &clean,
                    self.settings.rapid,
                    self.kin(),
                    self.settings.serial,
                    Some(&self.tool_radii()),
                )
            });
            self.vps_cache = Some((key, res, an));
        }

        // --- Sketch, preview, buttons
        let run = self.streaming;
        let env = self.env_work();
        ui.allocate_new_ui(UiBuilder::new().max_rect(right), |ui| {
            // nothing may push the column past the window
            ui.set_max_width(right.width());
            ui.set_clip_rect(right.intersect(ui.clip_rect()));
            let Some((_, res, an)) = &self.vps_cache else { return };
            // bottom of the column (#52): lines · time, the notes (3 rows at most, they
            // scroll), one thin row of buttons
            let nwarn = match res {
                Ok(g) => g.warnings.len(),
                Err(_) => 1,
            };
            const NOTE_H: f32 = 24.0;
            let notes_h = NOTE_H * nwarn.min(3) as f32;
            let foot = 26.0 + notes_h + 46.0 + 24.0 + if run { 24.0 } else { 0.0 };
            // one big box (#57): the sketch OR the toolpath preview, picked above it
            let h = (ui.available_height() - foot).max(220.0);
            let w = ui.available_width();
            let top = ui.cursor().min.y;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                let a = tc::choice_r(ui, &mut self.vps_show_sketch, true, &t!("SCHÉMA", "SKETCH"), vec2(110.0, 32.0));
                let b = tc::choice_r(ui, &mut self.vps_show_sketch, false, &t!("APERÇU", "PREVIEW"), vec2(110.0, 32.0));
                if a.clicked() || b.clicked() {
                    self.vps_param = None; // back to the part sketch
                }
                if !self.vps_show_sketch {
                    ui.add_space(10.0);
                    let bw = ((w - 240.0 - 112.0) / 5.25).clamp(46.0, 58.0);
                    App::view_buttons(ui, &mut self.vps_gfx, vec2(bw, 32.0));
                }
            });
            let used = ui.cursor().min.y - top;
            let bh = (h - used).max(160.0);
            if let (true, Some(prm)) = (self.vps_show_sketch, self.vps_param) {
                param_sketch(ui, vec2(w, bh), prm, &self.vps_c, self.vps_tpls[kind].is_drill());
            } else if self.vps_show_sketch {
                schematic(ui, vec2(w, bh), &self.vps_tpls[kind], &self.vps_c, self.settings.serial, self.vps_drawing.as_ref());
            } else {
                preview(ui, vec2(w, bh), an.as_ref(), &mut self.vps_gfx, env);
            }
            if let Some(an) = an {
                ui.label(RichText::new(t!("{} lignes · durée ≈ {}", "{} lines · time ≈ {}", res.as_ref().map_or(0, |g| g.lines.len()), fmt_secs(an.total))).color(DIM));
            }
            match res {
                Err(e) => {
                    ui.label(RichText::new(format!("⚠ {e}")).strong().size(17.0).color(Color32::from_rgb(255, 110, 90)));
                }
                Ok(g) if !g.warnings.is_empty() => {
                    egui::ScrollArea::vertical().id_salt("vps-notes").max_height(notes_h).auto_shrink([false, true]).show(ui, |ui| {
                        for wn in &g.warnings {
                            ui.label(RichText::new(format!("• {wn}")).color(AMBER));
                        }
                    });
                }
                Ok(_) => {}
            }
            let ok = res.is_ok() && !run;
            // the buttons on one thin row, width from the column (nothing goes off screen)
            let nb = if plasma { 3.0 } else { 4.0 };
            let bw = ((ui.available_width() - 8.0 * (nb - 1.0)) / nb).floor().max(100.0);
            let bs = vec2(bw, 44.0);
            let (title, name) = self.vps_names(kind);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if !plasma {
                    let (txt, tip) = match self.plan.edit {
                        Some(k) => (format!("UPDATE OP {}", k + 1), t!("Remplacer l'opération {} du plan", "Replace operation {} of the plan", k + 1)),
                        None => ("ADD TO PLAN".to_string(), t!("Ajouter cette opération au plan (onglet c) : plusieurs outils, un seul programme", "Add this operation to the plan (tab c): several tools, one program")),
                    };
                    if tc::btn(ui, &txt, bs, GREEN, res.is_ok()).on_hover_text(tip).clicked() && res.is_ok() {
                        a.ui.push(UiAct::PlanPut);
                    }
                }
                if tc::btn(ui, "ADD TO PROGRAM", bs, tc::ACCENT_BG, ok)
                    .on_hover_text(t!("Placer ce parcours dans le programme « {} » (EDIT = MEMORY) : flèches ou clic, ENTRÉE pour accepter", "Place this toolpath in the program “{}” (EDIT = MEMORY): arrows or click, ENTER to accept", self.edit.name))
                    .clicked()
                {
                    if let Ok(g) = res {
                        a.ui.push(UiAct::VpsPlace(super::PlaceIn::Edit, title.clone(), g.lines.clone()));
                    }
                }
                if tc::btn(ui, "TO MDI", bs, tc::ACCENT_BG, ok)
                    .on_hover_text(t!("Remplacer le programme MDI par ce parcours (CYCLE START en MDI pour l'exécuter)", "Replace the MDI program with this toolpath (CYCLE START in MDI to run it)"))
                    .clicked()
                {
                    if let Ok(g) = res {
                        a.ui.push(UiAct::VpsPlace(super::PlaceIn::Mdi, title.clone(), g.lines.clone()));
                    }
                }
                if tc::btn(ui, "TO LIST PROG", bs, tc::ACCENT_BG, ok)
                    .on_hover_text(t!("Enregistrer le programme dans le dossier machine (LIST PROG), puis le charger de là", "Save the program to the machine folder (LIST PROG), then load it from there"))
                    .clicked()
                {
                    if let Ok(g) = res {
                        a.ui.push(UiAct::VpsToListProg(name, g.text()));
                    }
                }
            });
            if run {
                ui.label(RichText::new(tr("Programme en cours")).color(AMBER));
            }
        });
        ui.allocate_rect(rest, Sense::hover());
    }
}
