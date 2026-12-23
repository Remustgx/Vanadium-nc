//! Touch screen components: palette, big buttons, cards,
//! numeric fields with a keypad (a value is never changed by an accidental
//! drag) and G-code coloring.

use crate::i18n::tr;
use crate::metal;
use crate::theme;
use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align2, Color32, FontId, Id, Order, Rect, RichText, Sense,
    Shape, Stroke, TextFormat, Vec2,
};

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

// VANADIUM NC palette (see theme.rs)
pub const BG: Color32 = theme::FOND;
pub const PANEL: Color32 = theme::PANNEAU;
pub const CARD: Color32 = theme::CARTE;
pub const CARD_HI: Color32 = theme::PANNEAU_HAUT;
pub const FIELD: Color32 = theme::CHAMP;
pub const LINE: Color32 = theme::BORDURE;
pub const DIM: Color32 = theme::TEXTE_DIM;
pub const TEXT: Color32 = theme::TEXTE;
pub const ACCENT: Color32 = theme::VANADIUM;
pub const ACCENT_BG: Color32 = theme::ACIER;
pub const LAMP: Color32 = theme::ETAT_HOLD;

// ---------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------

/// Key: a machined plate (`metal::key`) under the text. egui does the layout, the clicks and
/// the focus of an ordinary button.
#[allow(clippy::too_many_arguments)] // every look of a key goes through here
pub fn key(
    ui: &mut egui::Ui,
    text: &str,
    font: FontId,
    size: Vec2,
    (fill, ink): (Color32, Color32),
    enabled: bool,
    cut: f32,
    on: bool,
    sense: Sense,
) -> egui::Response {
    let under = ui.painter().add(Shape::Noop);
    // two lines: egui would align them on the left, each one is centered here
    let lines = text.contains('\n');
    let (shown, k) = if lines {
        (Color32::TRANSPARENT, 0.85) // only its size counts: the row must not grow
    } else {
        (ink, 1.0)
    };
    let laid = FontId::new(font.size * k, font.family.clone());
    let r = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).font(laid).color(shown))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .sense(sense)
            .min_size(size),
    );
    if ui.is_rect_visible(r.rect) {
        let mut p = ui.painter().clone();
        if !enabled {
            p.multiply_opacity(0.45);
        }
        let hover = r.hovered() || r.has_focus();
        let down = r.is_pointer_button_down_on();
        p.set(under, metal::key(r.rect, cut, fill, hover, down, on));
        if lines {
            let n = text.lines().count() as f32;
            let h = font.size * 1.12;
            for (i, l) in text.lines().enumerate() {
                let y = r.rect.center().y + (i as f32 - (n - 1.0) / 2.0) * h;
                p.text(
                    pos2(r.rect.center().x, y),
                    Align2::CENTER_CENTER,
                    l,
                    font.clone(),
                    ink,
                );
            }
        }
    }
    r
}

/// Solid fixed-size button, centered text.
pub fn btn(
    ui: &mut egui::Ui,
    text: &str,
    size: Vec2,
    fill: Color32,
    enabled: bool,
) -> egui::Response {
    let f = metal::strong(ui.ctx(), 16.5);
    key(
        ui,
        text,
        f,
        size,
        (fill, metal::ink(fill)),
        enabled,
        9.0,
        false,
        Sense::click(),
    )
}

/// Big operator panel button (CYCLE START, FEED HOLD, RESET...).
pub fn big(
    ui: &mut egui::Ui,
    text: &str,
    size: Vec2,
    fill: Color32,
    enabled: bool,
) -> egui::Response {
    let f = metal::strong(ui.ctx(), 20.0);
    key(
        ui,
        text,
        f,
        size,
        (fill, metal::ink(fill)),
        enabled,
        18.0,
        false,
        Sense::click(),
    )
}

/// Button to hold for one second, which fills meanwhile: true once, at the end. A touch
/// by accident does nothing.
pub fn hold_big(ui: &mut egui::Ui, text: &str, size: Vec2, fill: Color32, enabled: bool) -> bool {
    const HOLD: f64 = 1.0;
    let r = big(ui, text, size, fill, enabled);
    let id = r.id.with("hold");
    if !enabled || !r.is_pointer_button_down_on() {
        ui.data_mut(|d| d.remove::<f64>(id));
        return false;
    }
    let now = ui.input(|i| i.time);
    let t0 = ui.data_mut(|d| *d.get_temp_mut_or(id, now));
    let f = ((now - t0) / HOLD).clamp(0.0, 1.0) as f32;
    let mut bar = r.rect;
    bar.set_top(bar.bottom() - 8.0);
    bar.set_width(r.rect.width() * f);
    ui.painter().rect_filled(bar, 4.0, LAMP);
    ui.ctx().request_repaint();
    if f < 1.0 {
        return false;
    }
    // done: not again before a release (t0 in the far future)
    ui.data_mut(|d| d.insert_temp(id, f64::MAX));
    true
}

/// Button with a lamp (SINGLE BLOCK, OPTION STOP...): yellow when active.
pub fn lamp(ui: &mut egui::Ui, text: &str, on: bool, size: Vec2) -> egui::Response {
    let f = metal::strong(ui.ctx(), 15.5);
    let col = if on { TEXT } else { DIM };
    let t = format!("      {text}");
    let r = key(
        ui,
        &t,
        f,
        size,
        (CARD_HI, col),
        true,
        9.0,
        false,
        Sense::click(),
    );
    let c = pos2(r.rect.left() + 18.0, r.rect.center().y);
    let led = Rect::from_center_size(c, vec2(16.0, 14.0));
    if on {
        let bar = Rect::from_min_max(
            r.rect.left_bottom() + vec2(0.0, -3.0),
            r.rect.right_bottom() + vec2(-6.0, 0.0),
        );
        ui.painter().rect_filled(bar, 0.0, LAMP);
    }
    metal::slash_fill(ui.painter(), led, if on { LAMP } else { FIELD });
    r
}

/// Round lamp (connection, probe...).
pub fn dot(ui: &mut egui::Ui, col: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 6.0, col);
}

/// Exclusive choice (jog step, axis, units...) as a big button.
pub fn choice<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    cur: &mut T,
    val: T,
    text: &str,
    size: Vec2,
) -> bool {
    let before = *cur;
    choice_r(ui, cur, val, text, size);
    *cur != before
}

/// Same, returns the button (its place, for the layout checks).
pub fn choice_r<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    cur: &mut T,
    val: T,
    text: &str,
    size: Vec2,
) -> egui::Response {
    let on = *cur == val;
    let (fill, col) = if on {
        (ACCENT_BG, Color32::WHITE)
    } else {
        (CARD_HI, TEXT)
    };
    let f = metal::strong(ui.ctx(), 16.5);
    let r = key(
        ui,
        text,
        f,
        size,
        (fill, col),
        true,
        9.0,
        on,
        Sense::click(),
    );
    if r.clicked() && !on {
        *cur = val;
    }
    r
}

/// Navigation bar tab, with its shortcut written small underneath.
pub fn tab(
    ui: &mut egui::Ui,
    text: &str,
    key: &str,
    selected: bool,
    badge: Option<Color32>,
    size: Vec2,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let fill = if selected {
        ACCENT_BG
    } else if r.hovered() {
        CARD_HI
    } else {
        CARD
    };
    p.add(metal::key(rect, 9.0, fill, r.hovered(), false, selected));
    let col = if selected { Color32::WHITE } else { TEXT };
    let big = size.y >= 48.0;
    let (fs, ks) = if big { (17.0, 11.0) } else { (14.0, 10.0) };
    let dy = if key.is_empty() {
        0.0
    } else if big {
        8.0
    } else {
        6.5
    };
    p.text(
        rect.center() - vec2(0.0, dy),
        Align2::CENTER_CENTER,
        text,
        metal::strong(ui.ctx(), fs + 1.0),
        col,
    );
    p.text(
        rect.center() + vec2(0.0, if big { 11.0 } else { 9.0 }),
        Align2::CENTER_CENTER,
        key,
        FontId::proportional(ks),
        if selected {
            Color32::from_rgb(170, 210, 240)
        } else {
            DIM
        },
    );
    if let Some(b) = badge {
        p.circle_filled(rect.right_top() + vec2(-10.0, 10.0), 5.0, b);
    }
    r
}

/// Mode key (MEMORY, MDI, EDIT...): active page in STEEL with a VANADIUM border.
pub fn mode_key(
    ui: &mut egui::Ui,
    text: &str,
    key: &str,
    selected: bool,
    badge: Option<Color32>,
    size: Vec2,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let fill = if selected {
        theme::ACIER
    } else {
        theme::PANNEAU_HAUT
    };
    p.add(metal::key(rect, 14.0, fill, r.hovered(), false, selected));
    if selected {
        // light on the side of the page
        let bar = Rect::from_min_max(
            rect.left_top() + vec2(0.0, 14.0),
            rect.left_bottom() + vec2(4.0, 0.0),
        );
        p.rect_filled(bar, 0.0, theme::VIF);
    }
    let (col, soft) = if selected {
        (Color32::WHITE, theme::VIF)
    } else {
        (TEXT, theme::VANADIUM)
    };
    metal::icon(p, text, pos2(rect.left() + 25.0, rect.center().y), soft);
    let x = rect.left() + 45.0;
    let dy = if key.is_empty() { 0.0 } else { 8.0 };
    p.text(
        pos2(x, rect.center().y - dy),
        Align2::LEFT_CENTER,
        text,
        metal::strong(ui.ctx(), 18.0),
        col,
    );
    p.text(
        pos2(x, rect.center().y + 12.0),
        Align2::LEFT_CENTER,
        key,
        FontId::proportional(11.0),
        if selected { theme::TEXTE_DOUX } else { DIM },
    );
    if let Some(b) = badge {
        p.circle_filled(rect.right_top() + vec2(-10.0, 10.0), 5.0, b);
    }
    r
}

// ---------------------------------------------------------------------------
// Cards
// ---------------------------------------------------------------------------

pub fn card<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let under = ui.painter().add(Shape::Noop);
    let r = egui::Frame::none()
        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
        .show(ui, |ui| {
            if !title.is_empty() {
                title_row(ui, title, 14.5, DIM);
            }
            add(ui)
        });
    ui.painter().set(under, card_plate(r.response.rect));
    r.inner
}

/// Background of a drawing (toolpath, VPS).
pub fn view_plate(r: Rect) -> Shape {
    metal::plate(
        r,
        16.0,
        Color32::from_rgb(20, 30, 39),
        Color32::from_rgb(6, 9, 12),
        Stroke::new(1.0_f32, LINE),
    )
}

/// Background of a card.
pub fn card_plate(r: Rect) -> Shape {
    metal::plate(
        r,
        16.0,
        metal::shade(CARD, 0.03),
        metal::shade(CARD, -0.18),
        Stroke::new(1.0_f32, LINE),
    )
}

/// Title after the two bars of the logo, no higher than its text.
fn title_row(ui: &mut egui::Ui, text: &str, size: f32, col: Color32) {
    let g = ui.painter().layout(
        text.to_string(),
        metal::strong(ui.ctx(), size),
        col,
        (ui.available_width() - size * 1.6).max(size),
    );
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(size * 1.6, 0.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    let mid = r.left_top() + vec2(0.0, size * 0.62);
    metal::title_mark(ui.painter(), mid, size * 0.85);
    ui.painter()
        .galley(r.left_top() + vec2(size * 1.6, 0.0), g, col);
}

/// Section title (settings screens).
pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    title_row(ui, text, 20.0, TEXT);
}

/// Progress bar in slanted segments.
pub fn bar(ui: &mut egui::Ui, frac: f32, h: f32, col: Color32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    paint_bar(ui.painter(), rect, frac, col);
    rect
}

pub fn paint_bar(p: &egui::Painter, rect: Rect, frac: f32, col: Color32) {
    metal::gauge(p, rect, frac, col, None);
}

// ---------------------------------------------------------------------------
// Numeric field + keypad
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct NumSpec {
    pub title: String,
    pub decimals: usize,
    pub suffix: String,
    pub min: f64,
    pub max: f64,
    pub width: f32,
    /// Field height (40 by default).
    pub height: f32,
}

impl NumSpec {
    pub fn new(title: impl Into<String>, decimals: usize) -> Self {
        Self {
            title: title.into(),
            decimals,
            suffix: String::new(),
            min: -1e9,
            max: 1e9,
            width: 120.0,
            height: 40.0,
        }
    }
    pub fn suffix(mut self, s: impl Into<String>) -> Self {
        self.suffix = s.into();
        self
    }
    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.min = min;
        self.max = max;
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }
    fn fmt(&self, v: f64) -> String {
        format!("{:.*}", self.decimals, v)
    }
}

#[derive(Clone)]
struct Keypad {
    target: Id,
    spec: NumSpec,
    cur: f64,
    text: String,
    fresh: bool,
}

#[derive(Clone, Copy, Default)]
struct KpResult(f64);

fn kp_id() -> Id {
    Id::new("touch-keypad")
}

pub fn keypad_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Keypad>(kp_id()).is_some())
}

/// Field that shows the value; a touch opens the numeric keypad.
/// Returns true when the value has just been confirmed.
pub fn num_field(ui: &mut egui::Ui, v: &mut f64, spec: &NumSpec) -> bool {
    let txt = if spec.suffix.is_empty() {
        spec.fmt(*v)
    } else {
        format!("{} {}", spec.fmt(*v), spec.suffix)
    };
    let r = key(
        ui,
        &txt,
        FontId::monospace(15.5),
        vec2(spec.width, spec.height),
        (FIELD, TEXT),
        true,
        9.0,
        false,
        Sense::click(),
    );
    let mut changed = false;
    if let Some(KpResult(nv)) = ui.ctx().data_mut(|d| d.remove_temp::<KpResult>(r.id)) {
        *v = nv;
        changed = true;
    }
    if r.clicked() {
        let kp = Keypad {
            target: r.id,
            spec: spec.clone(),
            cur: *v,
            text: spec.fmt(*v),
            fresh: true,
        };
        ui.ctx().data_mut(|d| d.insert_temp(kp_id(), kp));
    }
    changed
}

/// Button with its own label (e.g. "SET") that opens the numeric keypad on `v`.
/// Returns the confirmed value.
pub fn pad_button(
    ui: &mut egui::Ui,
    label: &str,
    v: f64,
    spec: &NumSpec,
    size: Vec2,
    enabled: bool,
) -> Option<f64> {
    let r = btn(ui, label, size, CARD_HI, enabled);
    let res = ui
        .ctx()
        .data_mut(|d| d.remove_temp::<KpResult>(r.id))
        .map(|KpResult(nv)| nv);
    if r.clicked() {
        let kp = Keypad {
            target: r.id,
            spec: spec.clone(),
            cur: v,
            text: spec.fmt(v),
            fresh: true,
        };
        ui.ctx().data_mut(|d| d.insert_temp(kp_id(), kp));
    }
    res
}

/// Integer variant.
pub fn int_field<T: Copy + Into<f64> + TryFrom<i64>>(
    ui: &mut egui::Ui,
    v: &mut T,
    spec: &NumSpec,
) -> bool {
    let mut f: f64 = (*v).into();
    let s = NumSpec {
        decimals: 0,
        ..spec.clone()
    };
    if num_field(ui, &mut f, &s) {
        if let Ok(n) = T::try_from(f.round() as i64) {
            *v = n;
            return true;
        }
    }
    false
}

fn kp_char(kp: &mut Keypad, c: char) {
    if c == '-' {
        kp.fresh = false;
        if kp.text.starts_with('-') {
            kp.text.remove(0);
        } else if kp.spec.min < 0.0 {
            kp.text.insert(0, '-');
        }
        return;
    }
    if kp.fresh {
        kp.text.clear();
        kp.fresh = false;
    }
    match c {
        '0'..='9' if kp.text.len() < 14 => kp.text.push(c),
        '.' | ',' if kp.spec.decimals > 0 && !kp.text.contains('.') => {
            if kp.text.is_empty() || kp.text == "-" {
                kp.text.push('0');
            }
            kp.text.push('.');
        }
        _ => {}
    }
}

fn kp_value(kp: &Keypad) -> f64 {
    let t = kp.text.trim();
    if t.is_empty() || t == "-" {
        0.0
    } else {
        t.parse().unwrap_or(kp.cur)
    }
}

/// Call once per frame: draws the keypad if it is open.
pub fn keypad_window(ctx: &egui::Context) {
    let Some(mut kp) = ctx.data(|d| d.get_temp::<Keypad>(kp_id())) else {
        return;
    };
    // None = nothing, Some(None) = cancel, Some(Some(v)) = confirm v
    let mut res: Option<Option<f64>> = None;

    // Physical keyboard
    let events = ctx.input(|i| i.events.clone());
    for e in events {
        match e {
            egui::Event::Text(t) => t.chars().for_each(|c| kp_char(&mut kp, c)),
            egui::Event::Key {
                key, pressed: true, ..
            } => match key {
                egui::Key::Backspace => {
                    kp.fresh = false;
                    kp.text.pop();
                }
                egui::Key::Enter => res = Some(Some(kp_value(&kp))),
                egui::Key::Escape => res = Some(None),
                _ => {}
            },
            _ => {}
        }
    }

    // Backdrop: touching outside cancels
    let screen = ctx.screen_rect();
    egui::Area::new(Id::new("touch-keypad-dim"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let r = ui.allocate_rect(screen, Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha(160));
            if r.clicked() {
                res = Some(None);
            }
        });

    let key = vec2(78.0, 60.0);
    egui::Window::new(RichText::new(&kp.spec.title).size(18.0).strong())
        .id(Id::new("touch-keypad-win"))
        .order(Order::Tooltip)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let w = key.x * 4.0 + 8.0 * 3.0;
            egui::Frame::none()
                .fill(FIELD)
                .stroke(Stroke::new(1.0_f32, if kp.fresh { ACCENT } else { LINE }))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        vec2(w - 24.0, 42.0),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.set_min_size(vec2(w - 24.0, 42.0));
                            if !kp.spec.suffix.is_empty() {
                                ui.label(RichText::new(&kp.spec.suffix).size(16.0).color(DIM));
                            }
                            let shown = if kp.text.is_empty() {
                                "0".to_string()
                            } else {
                                kp.text.clone()
                            };
                            ui.label(
                                RichText::new(shown)
                                    .monospace()
                                    .size(32.0)
                                    .color(Color32::WHITE),
                            );
                        },
                    );
                });
            let lim = if kp.spec.min > -1e8 || kp.spec.max < 1e8 {
                t!(
                    "   limites {} à {}",
                    "   limits {} to {}",
                    kp.spec.fmt(kp.spec.min),
                    kp.spec.fmt(kp.spec.max)
                )
            } else {
                String::new()
            };
            ui.label(
                RichText::new(t!(
                    "Actuel : {}{lim}",
                    "Current: {}{lim}",
                    kp.spec.fmt(kp.cur)
                ))
                .color(DIM),
            );

            let rows: [[&str; 4]; 4] = [
                ["7", "8", "9", "⬅"],
                ["4", "5", "6", "C"],
                ["1", "2", "3", "±"],
                ["0", ".", "", ""],
            ];
            egui::Grid::new("kp-grid")
                .spacing(vec2(8.0, 8.0))
                .show(ui, |ui| {
                    for row in rows {
                        for k in row {
                            if k.is_empty() {
                                ui.allocate_exact_size(key, Sense::hover());
                                continue;
                            }
                            let enabled = match k {
                                "." => kp.spec.decimals > 0,
                                "±" => kp.spec.min < 0.0,
                                _ => true,
                            };
                            let fill = if k.chars().all(|c| c.is_ascii_digit() || c == '.') {
                                CARD_HI
                            } else {
                                Color32::from_rgb(60, 52, 40)
                            };
                            if self::key(
                                ui,
                                k,
                                metal::strong(ui.ctx(), 26.0),
                                key,
                                (fill, TEXT),
                                enabled,
                                12.0,
                                false,
                                Sense::click(),
                            )
                            .clicked()
                            {
                                match k {
                                    "⬅" => {
                                        kp.fresh = false;
                                        kp.text.pop();
                                    }
                                    "C" => {
                                        kp.fresh = false;
                                        kp.text.clear();
                                    }
                                    "±" => kp_char(&mut kp, '-'),
                                    _ => k.chars().for_each(|c| kp_char(&mut kp, c)),
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
            ui.horizontal(|ui| {
                let third = (w - 16.0) / 3.0;
                if btn(
                    ui,
                    "CANCEL",
                    vec2(third, 54.0),
                    Color32::from_rgb(90, 40, 40),
                    true,
                )
                .clicked()
                {
                    res = Some(None);
                }
                if btn(ui, "+ ADD", vec2(third, 54.0), CARD_HI, true)
                    .on_hover_text(tr("Ajoute la saisie à la valeur actuelle"))
                    .clicked()
                {
                    res = Some(Some(kp.cur + kp_value(&kp)));
                }
                if btn(
                    ui,
                    "OK",
                    vec2(third, 54.0),
                    Color32::from_rgb(28, 135, 60),
                    true,
                )
                .clicked()
                {
                    res = Some(Some(kp_value(&kp)));
                }
            });
        });

    match res {
        None => ctx.data_mut(|d| d.insert_temp(kp_id(), kp)),
        Some(r) => {
            ctx.data_mut(|d| d.remove::<Keypad>(kp_id()));
            if let Some(v) = r {
                let v = v.clamp(kp.spec.min, kp.spec.max);
                ctx.data_mut(|d| d.insert_temp(kp.target, KpResult(v)));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// G-code coloring
// ---------------------------------------------------------------------------

fn word_color(c: char) -> Color32 {
    match c {
        'G' => Color32::from_rgb(110, 185, 255),
        'M' => Color32::from_rgb(255, 178, 70),
        'T' => Color32::from_rgb(225, 135, 255),
        'F' => Color32::from_rgb(120, 220, 140),
        'S' => Color32::from_rgb(90, 215, 205),
        'N' | 'O' => DIM,
        'X' | 'Y' | 'Z' => Color32::from_rgb(240, 242, 246),
        _ => Color32::from_rgb(200, 205, 215),
    }
}

/// Colored G-code line: G blue, M orange, T purple, F green, S teal,
/// comments gray, "/" lines purple.
pub fn gcode_job(raw: &str, font: FontId, dim: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    append_gcode(&mut job, raw, &font, dim);
    job
}

/// Colored multi-line text (EDIT editor), without automatic wrapping.
pub fn gcode_text_job(text: &str, font: FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            job.append(
                "\n",
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color: TEXT,
                    ..Default::default()
                },
            );
        }
        append_gcode(&mut job, line, &font, false);
    }
    job.wrap.max_width = f32::INFINITY;
    job
}

fn append_gcode(job: &mut LayoutJob, raw: &str, font: &FontId, dim: bool) {
    let fade = |c: Color32| if dim { c.gamma_multiply(0.42) } else { c };
    let fmt = |c: Color32, italics: bool| TextFormat {
        font_id: font.clone(),
        color: fade(c),
        italics,
        ..Default::default()
    };
    let ch: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        if c == '(' {
            let j = ch[i..]
                .iter()
                .position(|&x| x == ')')
                .map_or(ch.len(), |p| i + p + 1);
            job.append(
                &ch[i..j].iter().collect::<String>(),
                0.0,
                fmt(Color32::from_rgb(120, 130, 145), true),
            );
            i = j;
        } else if c == ';' {
            job.append(
                &ch[i..].iter().collect::<String>(),
                0.0,
                fmt(Color32::from_rgb(120, 130, 145), true),
            );
            break;
        } else if c.is_ascii_alphabetic() {
            let mut j = i + 1;
            while j < ch.len() && (ch[j].is_ascii_digit() || matches!(ch[j], '.' | '-' | '+')) {
                j += 1;
            }
            job.append(
                &ch[i..j].iter().collect::<String>(),
                0.0,
                fmt(word_color(c.to_ascii_uppercase()), false),
            );
            i = j;
        } else {
            let mut j = i + 1;
            while j < ch.len() && !(ch[j].is_ascii_alphabetic() || ch[j] == '(' || ch[j] == ';') {
                j += 1;
            }
            let s: String = ch[i..j].iter().collect();
            let col = if s.contains('/') {
                Color32::from_rgb(185, 145, 255)
            } else {
                DIM
            };
            job.append(&s, 0.0, fmt(col, false));
            i = j;
        }
    }
}
