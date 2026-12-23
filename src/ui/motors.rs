//! MACHINE > PARAMETERS, motors: steps per mm, speed, acceleration and S-curve of each axis, with the
//! speed curve they give. GRBL, grblHAL and the Mach3 USB board share the numbers: $100
//! steps, $110 speed, $120 acceleration, $130 travel, $2 / $3 / $23 directions.

use super::*;

pub(super) type Map = std::collections::BTreeMap<u32, f64>;

pub(super) fn num(
    ui: &mut egui::Ui,
    base: &Map,
    m: &mut Map,
    n: u32,
    what: &str,
    unit: &str,
    dec: usize,
) {
    num_max(ui, base, m, n, what, unit, dec, 1e6);
}

#[allow(clippy::too_many_arguments)]
fn num_max(
    ui: &mut egui::Ui,
    base: &Map,
    m: &mut Map,
    n: u32,
    what: &str,
    unit: &str,
    dec: usize,
    max: f64,
) {
    let now = m.get(&n).copied();
    if let Some(v) = m.get_mut(&n) {
        let s = NumSpec::new(format!("{what} (${n})"), dec).suffix(unit);
        mark(ui, base.get(&n).copied(), now, |ui| {
            tc::num_field(ui, v, &s.range(0.0, max).width(150.0));
        });
    }
}

/// Frame around a value that is not saved yet, with the saved one in the tooltip.
pub(super) fn mark(
    ui: &mut egui::Ui,
    old: Option<f64>,
    now: Option<f64>,
    add: impl FnOnce(&mut egui::Ui),
) {
    let r = ui.scope(add).response;
    if let (Some(o), Some(n)) = (old, now) {
        if (o - n).abs() > 1e-9 {
            ui.painter()
                .rect_stroke(r.rect.expand(1.0), 4.0, egui::Stroke::new(2.0_f32, AMBER));
            r.on_hover_text(t!("Enregistré : {o}", "Saved: {o}"));
        }
    }
}

/// Switch kept as 0 / 1, or as one bit of a mask.
pub(super) fn flag(ui: &mut egui::Ui, base: &Map, m: &mut Map, n: u32, bit: u32) {
    let b = |v: Option<&f64>| v.map(|v| (*v as u32 & bit) as f64);
    let (old, now) = (b(base.get(&n)), b(m.get(&n)));
    if let Some(v) = m.get_mut(&n) {
        let mut on = *v as u32 & bit != 0;
        let txt = if on { tr("oui") } else { tr("non") };
        mark(ui, old, now, |ui| {
            if ui.checkbox(&mut on, txt).changed() {
                *v = (*v as u32 & !bit | if on { bit } else { 0 }) as f64;
            }
        });
    }
}

/// A move of one axis from stop to stop, in mm (or degrees) and seconds.
struct Motion {
    /// Speed reached, acceleration time, time at that speed, S-curve time.
    v: f64,
    ta: f64,
    tc: f64,
    ts: f64,
}

impl Motion {
    fn new(dist: f64, vmax: f64, acc: f64, ts: f64) -> Self {
        // too short to reach the speed: a triangle
        let v = vmax.min((dist * acc).sqrt());
        let ta = v / acc;
        // `max`: rounding can give -1e-16 for a triangle
        Self {
            v,
            ta,
            tc: (dist / v - ta).max(0.0),
            ts,
        }
    }

    fn time(&self) -> f64 {
        2.0 * self.ta + self.tc + self.ts
    }

    /// Distance done at `t` without S-curve.
    fn pos(&self, t: f64) -> f64 {
        let (v, ta, tc) = (self.v, self.ta, self.tc);
        let t = t.clamp(0.0, 2.0 * ta + tc);
        let up = t.min(ta);
        let flat = (t - ta).clamp(0.0, tc);
        let down = (t - ta - tc).max(0.0);
        v * up * up / (2.0 * ta) + v * flat + v * down * (1.0 - down / (2.0 * ta))
    }

    /// Speed at `t`; the S-curve is the average over `ts`, like the driver of the board.
    fn speed(&self, t: f64) -> f64 {
        let w = if self.ts > 0.0 {
            self.ts
        } else {
            self.time() / 1e4
        };
        (self.pos(t) - self.pos(t - w)) / w
    }

    fn acc(&self, t: f64) -> f64 {
        let h = self.time() / 1e3;
        (self.speed(t + h) - self.speed(t - h)) / (2.0 * h)
    }
}

/// Steps, speed, acceleration (and jerk of grblHAL) of an axis given to another one.
fn copy_axis(m: &mut Map, from: u32, to: u32) {
    for n in [100, 110, 120, 800] {
        if let (Some(v), true) = (m.get(&(n + from)).copied(), m.contains_key(&(n + to))) {
            m.insert(n + to, v);
        }
    }
}

/// Axes whose steps or speed were just changed: never faster than the board can go.
fn keep_under(m: &mut Map, before: &Map, rate: Option<f64>) {
    let Some(rate) = rate else { return };
    for k in 0..6 {
        let new = |n: u32| m.get(&(n + k)) != before.get(&(n + k));
        if let (Some(s), Some(v), true) =
            (m.get(&(100 + k)), m.get(&(110 + k)), new(100) || new(110))
        {
            let top = (rate * 60.0 / s.max(1e-6)).floor().max(1.0);
            if *v > top {
                m.insert(110 + k, top);
            }
        }
    }
}

/// Round scale (1, 2 or 5 x 10^n) above `v`: it stays still while a value changes a little.
fn scale(v: f64) -> f64 {
    let p = 10f64.powf(v.max(1e-6).log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|k| k * p)
        .find(|s| *s >= v * 1.05)
        .unwrap_or(20.0 * p)
}

impl App {
    /// The Mach3 page is shown: such a board, or its setup asked for without it.
    pub(super) fn mach3_page(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.mach3() || (self.mach3_open && !self.connected());
        #[cfg(target_arch = "wasm32")]
        false
    }

    #[cfg(target_arch = "wasm32")]
    fn mach3(&self) -> bool {
        false
    }

    /// Highest step rate of the board (steps/s). None: not known, it is not made up.
    fn step_rate(&self, m: &Map) -> Option<f64> {
        if self.mach3_page() {
            // the driver keeps 5 % (mach3/ctl.rs `limits`)
            return m.get(&644).map(|k| k * 1000.0 * 0.95);
        }
        // GRBL on an Arduino (its small buffer tells it apart from the 32-bit ports): 30 kHz.
        // shortcut: grblHAL and FluidNC depend on the processor and do not say it
        (self.connected()
            && self.caps.firmware == crate::core::Firmware::Grbl
            && self.caps.rx_buffer <= 256)
            .then_some(30_000.0)
    }

    /// Motors tab of the parameters, GRBL or Mach3; the page around it saves.
    pub(super) fn motors_tab(&mut self, ui: &mut egui::Ui) {
        let mach3 = self.mach3_page();
        let (base, mut m) = if mach3 {
            (self.mach3_base.clone(), self.mach3_edit.clone())
        } else {
            (self.grbl.clone(), self.grbl_edit.clone())
        };
        if !m.contains_key(&100) {
            return;
        }
        let rate = self.step_rate(&m);
        let before = m.clone();
        // axis A of a Mach3 board: only when used
        let all: Vec<u32> = (0..6)
            .filter(|k| m.contains_key(&(100 + k)))
            .filter(|k| !mach3 || *k < 3 || m.get(&645).is_some_and(|v| *v != 0.0))
            .collect();
        if !all.contains(&self.motor) {
            self.motor = 0;
        }
        let k = self.motor;
        let l = LETTERS[k as usize];
        let u = if k < 3 { "mm" } else { "°" };
        let get = |m: &Map, n: u32| m.get(&n).copied().unwrap_or(0.0);
        let cap = rate.map(|r| (r * 60.0 / get(&m, 100 + k).max(1e-6)).floor());
        let page = ui.available_rect_before_wrap();
        let (left, right) = page.split_left_right_at_x(page.left() + 480.0);
        let grid = |id: &str| {
            egui::Grid::new(id)
                .striped(true)
                .num_columns(2)
                .spacing([14.0, 6.0])
        };
        ui.allocate_new_ui(UiBuilder::new().max_rect(left), |ui| {
            ui.horizontal(|ui| {
                for k in &all {
                    let l = LETTERS[*k as usize].to_string();
                    tc::choice(ui, &mut self.motor, *k, &l, vec2(52.0, 42.0));
                }
                // millimetres and degrees do not mix
                let from = self.motor;
                let to: Vec<u32> = all.iter().copied().filter(|k| *k != from && (*k < 3) == (from < 3)).collect();
                if !to.is_empty() {
                    ui.add_space(8.0);
                    ui.label(t!("copier {} vers", "copy {} to", LETTERS[from as usize]));
                    for k in to {
                        let tip = t!("Pas, vitesse et accélération. La course et les sens restent ceux de l'axe. Rien n'est enregistré avant ENREGISTRER.", "Steps, speed and acceleration. The travel and the directions stay those of the axis. Nothing is saved before SAVE.");
                        if tc::btn(ui, &LETTERS[k as usize].to_string(), vec2(42.0, 42.0), CARD_HI, true).on_hover_text(tip).clicked() {
                            copy_axis(&mut m, from, k);
                        }
                    }
                }
            });
            egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                grid("motor").show(ui, |ui| {
                    let t = t!("Pas par {u}", "Steps per {u}");
                    ui.label(&t);
                    num(ui, &base, &mut m, 100 + k, &format!("{l} : {t}"), "", 4);
                    ui.end_row();
                    let t = t!("Vitesse max", "Max speed");
                    ui.label(&t);
                    // never above what the board can send
                    num_max(ui, &base, &mut m, 110 + k, &format!("{l} : {t}"), &format!("{u}/min"), 0, cap.unwrap_or(1e6).max(1.0));
                    ui.end_row();
                    let t = t!("Accélération", "Acceleration");
                    ui.label(&t);
                    num(ui, &base, &mut m, 120 + k, &format!("{l} : {t}"), &format!("{u}/s²"), 1);
                    ui.end_row();
                    if let Some(on) = m.get(&646).map(|v| *v > 0.0) {
                        ui.label(t!("Courbe, tous les axes", "Curve, every axis"));
                        ui.horizontal(|ui| {
                            let mut s = on;
                            tc::choice(ui, &mut s, false, "TRAPEZOID", vec2(105.0, 40.0));
                            tc::choice(ui, &mut s, true, "S-CURVE", vec2(95.0, 40.0));
                            if s != on {
                                // the ramp typed last comes back
                                let v = m.insert(646, if s { self.motor_ramp } else { 0.0 });
                                self.motor_ramp = v.filter(|v| *v > 0.0).unwrap_or(self.motor_ramp);
                            }
                        });
                        ui.end_row();
                        if on {
                            let t = t!("Rampe progressive", "Progressive ramp");
                            ui.label(&t);
                            num_max(ui, &base, &mut m, 646, &t, "ms", 0, 500.0);
                            ui.end_row();
                        }
                    } else if !m.contains_key(&(800 + k)) {
                        ui.label(t!("Courbe", "Curve"));
                        ui.label(RichText::new(t!("trapèze seulement", "trapezoid only")).color(DIM));
                        ui.end_row();
                    } else {
                        let t = t!("S-curve : jerk", "S-curve: jerk");
                        ui.label(&t);
                        num(ui, &base, &mut m, 800 + k, &format!("{l} : {t}"), &format!("{u}/s³"), 0);
                        ui.end_row();
                    }
                    let t = t!("Course", "Travel");
                    ui.label(&t);
                    num(ui, &base, &mut m, 130 + k, &format!("{l} : {t}"), u, 2);
                    ui.end_row();
                    for (n, t) in [
                        (3, t!("Sens inversé", "Reversed")),
                        (2, t!("Pas actif bas", "Step active low")),
                        (23, t!("Homing vers -", "Home to -")),
                    ] {
                        // Mach3: the homing direction is in the HOMING tab
                        if m.contains_key(&n) && !(mach3 && n == 23) {
                            ui.label(t);
                            flag(ui, &base, &mut m, n, 1 << k);
                            ui.end_row();
                        }
                    }
                    if mach3 {
                        ui.label(t!("Axe A (4e axe, en degrés)", "A axis (4th axis, degrees)"));
                        flag(ui, &base, &mut m, 645, 1);
                        ui.end_row();
                    }
                    for (n, t, un, dec) in [
                        (11, t!("Écart permis dans les coins", "Deviation allowed in corners"), "mm", 4),
                        (12, t!("Écart permis dans les arcs", "Deviation allowed in arcs"), "mm", 4),
                        (644, t!("Fréquence max des pas (carte)", "Highest step rate (board)"), "kHz", 0),
                    ] {
                        if m.contains_key(&n) {
                            ui.label(&t);
                            num_max(ui, &base, &mut m, n, &t, un, dec, if n == 644 { 100.0 } else { 1e6 });
                            ui.end_row();
                        }
                    }
                });
            });
        });
        keep_under(&mut m, &before, rate);
        ui.allocate_new_ui(
            UiBuilder::new().max_rect(right.with_min_x(right.left() + 12.0)),
            |ui| {
                self.motor_view(ui, &m, k, u, cap);
            },
        );
        if mach3 {
            self.mach3_edit = m;
        } else {
            self.grbl_edit = m;
        }
    }

    /// What the board can do, then the curves of a test move.
    fn motor_view(&mut self, ui: &mut egui::Ui, m: &Map, k: u32, u: &str, cap: Option<f64>) {
        let get = |n: u32| m.get(&n).copied().unwrap_or(0.0);
        let (spm, set, acc) = (get(100 + k), get(110 + k), get(120 + k));
        let kind = if self.caps.variant.is_empty() {
            "GRBL".to_string()
        } else {
            self.caps.variant.clone()
        };
        let khz = set * spm / 60_000.0;
        let (txt, col) = match cap {
            Some(c) if set > c => (
                t!("⚠ {set:.0} {u}/min demande {khz:.1} kHz : la carte ne suit pas au-delà de {c:.0} {u}/min avec {spm} pas/{u}. Baisse la vitesse ou les pas.",
                   "⚠ {set:.0} {u}/min needs {khz:.1} kHz: the board cannot follow above {c:.0} {u}/min with {spm} steps/{u}. Lower the speed or the steps."),
                theme::ETAT_ALARME,
            ),
            Some(c) => (
                t!("Maximum de la carte : {c:.0} {u}/min avec {spm} pas/{u}. Réglé : {set:.0} ({khz:.1} kHz, {:.0} % de la carte).",
                   "Highest speed of the board: {c:.0} {u}/min with {spm} steps/{u}. Set: {set:.0} ({khz:.1} kHz, {:.0} % of the board).", set / c * 100.0),
                TEXT,
            ),
            None => (
                t!("Réglé : {set:.0} {u}/min = {khz:.1} kHz de pas. {kind} n'annonce pas son maximum : vérifie-le dans la fiche de ta carte.",
                   "Set: {set:.0} {u}/min = {khz:.1} kHz of steps. {kind} does not tell its limit: check it in the data sheet of your board."),
                TEXT,
            ),
        };
        ui.label(RichText::new(txt).size(16.0).color(col));
        ui.label(RichText::new(t!(
            "C'est la limite de la carte, pas du moteur : il peut décrocher bien avant. Monte la vitesse et l'accélération par petits pas.",
            "This is the limit of the board, not of the motor: it can lose steps well before. Raise the speed and the acceleration little by little."
        )).color(DIM));
        let v = cap.map_or(set, |c| set.min(c));
        // `!(x > 0)` also refuses NaN
        if !(v > 0.0 && acc > 0.0 && spm > 0.0) {
            return;
        }
        // grblHAL gives the jerk: the time the acceleration takes to come
        let ts = match get(800 + k) {
            j if j > 0.0 => acc / j,
            _ => get(646) / 1000.0,
        };
        let mv = Motion::new(self.motor_dist, v / 60.0, acc, ts);
        let trap = Motion::new(self.motor_dist, v / 60.0, acc, 0.0);
        let reach = mv.ta + mv.ts;
        ui.horizontal(|ui| {
            ui.label(t!("Déplacement d'essai", "Test move"));
            let s = NumSpec::new(t!("Déplacement d'essai", "Test move"), 1).suffix(u);
            tc::num_field(
                ui,
                &mut self.motor_dist,
                &s.range(0.1, 100_000.0).width(130.0),
            );
            let res = if mv.v * 60.0 < v - 0.5 {
                t!(
                    "Trop court pour atteindre {v:.0} {u}/min : maximum {:.0}. Durée {:.2} s.",
                    "Too short to reach {v:.0} {u}/min: {:.0} at most. Time {:.2} s.",
                    mv.v * 60.0,
                    mv.time()
                )
            } else {
                t!(
                    "{v:.0} {u}/min atteint en {reach:.2} s et {:.1} {u}. Durée {:.2} s.",
                    "{v:.0} {u}/min reached in {reach:.2} s and {:.1} {u}. Time {:.2} s.",
                    mv.v * reach / 2.0,
                    mv.time()
                )
            };
            ui.label(RichText::new(res).size(16.0));
        });
        if ts > 0.0 {
            let part = ts / mv.ta * 100.0;
            ui.label(
                RichText::new(t!(
                    "La rampe progressive arrondit {part:.0} % de la montée. S complet : {:.0} ms. FEED HOLD à pleine vitesse : arrêt en {:.1} {u} (trapèze : {:.1}).",
                    "The progressive ramp rounds {part:.0} % of the climb. Full S: {:.0} ms. FEED HOLD at full speed: stops in {:.1} {u} (trapezoid: {:.1}).",
                    mv.ta * 1000.0,
                    mv.v * (mv.ta + ts) / 2.0,
                    mv.v * mv.ta / 2.0
                ))
                .color(DIM),
            );
        }
        let r = ui.available_rect_before_wrap();
        if r.height() < 120.0 {
            return;
        }
        let p = ui.painter().with_clip_rect(r);
        p.add(tc::view_plate(r));
        let (top, bot) = r
            .shrink2(vec2(14.0, 8.0))
            .split_top_bottom_at_fraction(0.55);
        let w = bot.width() / 3.0;
        let cell = |i: usize| {
            Rect::from_min_size(
                bot.min + vec2(w * i as f32, 4.0),
                vec2(w - 8.0, bot.height() - 4.0),
            )
        };
        let blue = theme::ETAT_IDLE;
        let speed = |t: f64| mv.speed(t) * 60.0;
        // middle of the S-curve on the corners of the trapezoid
        let flat = |t: f64| trap.speed(t - ts / 2.0) * 60.0;
        let accel = |t: f64| mv.acc(t);
        // close-up on a corner: twice the ramp, else a piece of the climb
        let near = if ts > 0.0 { ts.min(mv.ta) } else { mv.ta / 5.0 };
        let (t0, t1) = (ts / 2.0, mv.ta + ts / 2.0);
        let vm = mv.v * 60.0;
        let step = acc * near * 60.0;
        let ref_ = (ts > 0.0).then_some(&flat as &dyn Fn(f64) -> f64);
        let title = |fr: &str, en: &str| {
            if crate::i18n::en() {
                en.to_string()
            } else {
                fr.to_string()
            }
        };
        plot(
            ui,
            &p,
            top,
            &title("VITESSE", "SPEED"),
            (0.0, mv.time()),
            (0.0, scale(v.max(1.0))),
            blue,
            &speed,
            ref_,
            cap,
        );
        plot(
            ui,
            &p,
            cell(0),
            &title("DÉPART (loupe)", "START (close-up)"),
            (0.0, t0 + near),
            (0.0, step.min(vm)),
            blue,
            &speed,
            ref_,
            None,
        );
        plot(
            ui,
            &p,
            cell(1),
            &title("ACCÉLÉRATION", "ACCELERATION"),
            (0.0, mv.time()),
            (-scale(acc), scale(acc)),
            AMBER,
            &accel,
            None,
            None,
        );
        plot(
            ui,
            &p,
            cell(2),
            &title("VITESSE MAX (loupe)", "TOP SPEED (close-up)"),
            (t1 - near, t1 + near),
            ((vm - step).max(0.0), vm + step * 0.15),
            blue,
            &speed,
            ref_,
            None,
        );
    }
}

/// One curve `y(t)`, with the trapezoid in grey behind it and the limit of the board.
#[allow(clippy::too_many_arguments)]
fn plot(
    ui: &egui::Ui,
    p: &egui::Painter,
    r: Rect,
    name: &str,
    (t0, t1): (f64, f64),
    (low, high): (f64, f64),
    col: Color32,
    y: &dyn Fn(f64) -> f64,
    trapezoid: Option<&dyn Fn(f64) -> f64>,
    cap: Option<f64>,
) {
    let font = FontId::monospace(12.0);
    let strong = metal::strong(ui.ctx(), 14.0);
    let name = p.text(r.left_top(), Align2::LEFT_TOP, name, strong.clone(), DIM);
    let g = Rect::from_min_max(r.min + vec2(48.0, 24.0), r.max - vec2(22.0, 18.0));
    let at = |t: f64, y: f64| {
        pos2(
            g.left() + ((t - t0) / (t1 - t0)) as f32 * g.width(),
            g.bottom() - ((y - low) / (high - low)) as f32 * g.height(),
        )
    };
    let thin = Stroke::new(1.0_f32, LINE);
    for i in 0..=4 {
        let f = i as f64 / 4.0;
        let (y, t) = (low + (high - low) * f, t0 + (t1 - t0) * f);
        p.line_segment([at(t0, y), at(t1, y)], thin);
        p.line_segment([at(t, low), at(t, high)], thin);
        if i % 2 == 0 {
            p.text(
                at(t0, y) - vec2(5.0, 0.0),
                Align2::RIGHT_CENTER,
                format!("{y:.0}"),
                font.clone(),
                DIM,
            );
            p.text(
                at(t, low) + vec2(0.0, 3.0),
                Align2::CENTER_TOP,
                format!("{t:.2}s"),
                font.clone(),
                DIM,
            );
        }
    }
    const N: usize = 240;
    let line = |y: &dyn Fn(f64) -> f64| -> Vec<egui::Pos2> {
        (0..=N)
            .map(|i| {
                let t = t0 + (t1 - t0) * i as f64 / N as f64;
                at(t, y(t).clamp(low, high))
            })
            .collect()
    };
    if let Some(f) = trapezoid {
        p.add(egui::Shape::line(line(f), Stroke::new(1.5_f32, DIM)));
        if name.right() + 200.0 < r.right() {
            p.text(
                name.right_center() + vec2(16.0, 0.0),
                Align2::LEFT_CENTER,
                t!("gris : trapèze", "grey: trapezoid"),
                strong,
                DIM,
            );
        }
    }
    if let Some(c) = cap.filter(|c| *c <= high) {
        let red = theme::ETAT_ALARME;
        p.line_segment([at(t0, c), at(t1, c)], Stroke::new(2.0_f32, red));
        p.text(
            at(t1, c) - vec2(4.0, 3.0),
            Align2::RIGHT_BOTTOM,
            t!("maximum de la carte", "limit of the board"),
            font,
            red,
        );
    }
    p.add(egui::Shape::line(line(y), Stroke::new(2.5_f32, col)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn courbe_de_vitesse() {
        // 100 mm at 50 mm/s, 100 mm/s²: 0.5 s up, 1.5 s flat, 0.5 s down
        for ts in [0.0, 0.1] {
            let m = Motion::new(100.0, 50.0, 100.0, ts);
            assert!((m.time() - 2.5 - ts).abs() < 1e-9);
            assert!((m.pos(9.0) - 100.0).abs() < 1e-9);
            assert!((m.speed(1.2) - 50.0).abs() < 1e-6);
            let peak = (0..1000)
                .map(|i| m.acc(m.time() * i as f64 / 1000.0))
                .fold(0.0, f64::max);
            assert!((peak - 100.0).abs() < 1.0, "{peak}");
        }
        // the S-curve: half of the acceleration in the middle of its time
        let m = Motion::new(100.0, 50.0, 100.0, 0.1);
        assert!((m.acc(0.05) - 50.0).abs() < 1.0, "{}", m.acc(0.05));
        // too short: the speed is not reached
        assert!((Motion::new(1.0, 50.0, 100.0, 0.0).v - 10.0).abs() < 1e-9);
        // never a negative time, whatever the rounding (it stopped the software)
        for i in 1..2000 {
            let m = Motion::new(i as f64 * 0.37, 1e4, 50.0 + i as f64 * 0.73, 0.08);
            assert!(m.tc >= 0.0 && m.speed(m.time() / 2.0).is_finite());
        }
        assert_eq!(
            (scale(1000.0), scale(900.0), scale(3000.0)),
            (2000.0, 1000.0, 5000.0)
        );
    }

    #[test]
    fn copie_d_un_axe() {
        let mut m: Map = [
            (100, 640.0),
            (110, 3000.0),
            (120, 90.0),
            (130, 400.0),
            (800, 5.0),
        ]
        .into();
        m.extend([
            (102, 200.0),
            (112, 1000.0),
            (122, 50.0),
            (132, 80.0),
            (3, 1.0),
        ]);
        copy_axis(&mut m, 0, 2);
        assert_eq!((m[&102], m[&112], m[&122]), (640.0, 3000.0, 90.0));
        // travel and directions kept, no setting the board does not have
        assert_eq!((m[&132], m[&3], m.contains_key(&802)), (80.0, 1.0, false));
    }

    #[test]
    fn vitesse_sous_le_maximum_de_la_carte() {
        let old: Map = [(100, 80.0), (110, 6000.0), (101, 800.0), (111, 9000.0)].into();
        let mut m = old.clone();
        m.insert(100, 800.0);
        keep_under(&mut m, &old, Some(30_000.0));
        // X changed: 30 kHz / 800 = 2250 mm/min; Y was not touched
        assert_eq!((m[&110], m[&111]), (2250.0, 9000.0));
        m.insert(110, 6000.0);
        let same = m.clone();
        keep_under(&mut m, &same, Some(30_000.0));
        keep_under(&mut m, &old, None);
        assert_eq!(m[&110], 6000.0, "nothing typed, or limit not known");
    }

    #[test]
    fn limite_de_pas_selon_la_carte() {
        let mut app = tests_app();
        let m: Map = [(100, 400.0), (644, 100.0)].into();
        // no board: nothing made up
        assert_eq!(app.step_rate(&m), None);
        app.mach3_open = true;
        assert_eq!(app.step_rate(&m), Some(95_000.0));
    }

    fn tests_app() -> App {
        super::super::tests::test_app()
    }
}
