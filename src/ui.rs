//! Industrial-style CNC control interface, designed for touch screens.
//! Mode keys: EDIT, MEMORY, MDI, OFFSET, TOOL, VPS (Ctrl + 1 to 6);
//! secondary screens: GRAPHICS, CURRENT COMMANDS, ALARMS, SOFTWARE SETTING,
//! MACHINE PARAMETERS (Alt + 1 to 5); operator panel and handwheel.

use crate::backup;
use crate::calib;
use crate::config::{self, Settings, Tool};
use crate::core::translate::{Expansion, Mode, Pos, Problem, Translator};
use crate::core::usermacro::{self, UserMacro};
use crate::core::Capabilities;
use crate::gcode::{self, Analysis};
use crate::i18n::tr;
use crate::keys;
use crate::link::{
    self, Cmd, Event, Pause, Target, MACH3_PORT, MACH3_SIM, SIM_HAL_PORT, SIM_PORT, TCP_PORT,
};
use crate::protocol::{self, rt, Modal, Msg, Status};
use crate::report;
use crate::routines::{self, PCtx, Routine, Step, Wait};
use crate::touch::{self as tc, NumSpec, ACCENT, CARD, CARD_HI, DIM, FIELD, LINE, TEXT};
use crate::update;
use crate::vps::{self, Anchor, Drill, FacePattern, Side, Template};
use crate::{metal, theme};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, UiBuilder, Vec2,
};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::f32::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;
use web_time::Instant;

mod atc;
mod diag;
mod help_win;
mod lathe;
mod listprog;
#[cfg(not(target_arch = "wasm32"))]
mod mach3_page;
mod motors;
mod plan_page;
#[cfg(not(target_arch = "wasm32"))]
mod remote_ctl;
mod routine_run;
mod run;
mod vps_page;

use run::{blocked_by, dry_block_of, travel_confirm};

const GREEN: Color32 = theme::CYCLE_START;
const AMBER: Color32 = theme::FEED_HOLD;
const RED: Color32 = theme::RESET;
const GRAY: Color32 = Color32::from_rgb(68, 74, 84);
const CYAN: Color32 = theme::VIF;
/// Toolpath: feed moves to do, and done.
const FEED_TODO: Color32 = Color32::from_rgb(112, 178, 222);
const FEED_DONE: Color32 = Color32::from_rgb(70, 214, 130);
const MAX_CONSOLE: usize = 800;
/// Markdown links `[text](url)` shown as their text only (release notes, #50).
fn md_links(l: &str) -> String {
    let mut out = String::new();
    let mut rest = l;
    while let Some(a) = rest.find('[') {
        let Some(b) = rest[a..].find("](").map(|b| a + b) else {
            break;
        };
        let Some(c) = rest[b..].find(')').map(|c| b + c) else {
            break;
        };
        out += &rest[..a];
        out += &rest[a + 1..b];
        rest = &rest[c + 1..];
    }
    out + rest
}

/// "Acier 3 mm · 45 A": line of the plasma cut chart, only what is filled in.
fn cut_label(r: &config::CutRow, inch: bool) -> String {
    let mut l = r.name.trim().to_string();
    if r.thick > 0.0 {
        let t = (r.thick / unit_f(inch) * 1000.0).round() / 1000.0;
        l += &format!(" {t} {}", ulabel(inch));
    }
    if r.amps > 0.0 {
        l += &format!(" · {} A", r.amps);
    }
    match l.trim() {
        "" => t!("(épaisseur non indiquée)", "(thickness not given)"),
        l => l.to_string(),
    }
}

/// Machine type in use, right of the logo: never moves, the homing lamp comes after it.
fn machine_badge(ui: &mut egui::Ui, m: config::MachineType) {
    let g = ui.painter().layout_no_wrap(
        m.name().to_string(),
        metal::strong(ui.ctx(), 16.0),
        theme::VIF,
    );
    let (rect, r) = ui.allocate_exact_size(g.size() + vec2(24.0, 8.0), Sense::hover());
    ui.painter().add(metal::plate(
        rect,
        12.0,
        CARD_HI,
        CARD,
        Stroke::new(1.0_f32, theme::VANADIUM),
    ));
    ui.painter()
        .galley(rect.center() - g.size() / 2.0, g, theme::VIF);
    r.on_hover_text(t!(
        "Type de machine utilisé. Se change dans MACHINE › SETTING.",
        "Machine type in use. Changed in MACHINE › SETTING."
    ));
}

/// What BETA means (#44), shown under the logo and over the version.
fn beta_hint() -> String {
    t!(
        "BETA : logiciel nouveau, pas encore testé sur toutes les machines. Vérifie chaque programme en simulation et avec DRY RUN avant d'usiner.",
        "BETA: new software, not tested on every machine yet. Check each program in simulation and with DRY RUN before cutting."
    )
}
/// Size the interface needs (points): the bottom bar is ~1550 wide; 5 and 6 axes
/// need 800 high for the A B C jog row (#37).
const UI_W: f32 = 1550.0;
const UI_H: [f32; 2] = [740.0, 800.0];

/// Zoom so the whole interface fills a window of `size` points (at zoom 1): smaller on a
/// small screen (#37), bigger on a large one.
fn fit_zoom(size: Vec2, axes: usize) -> f32 {
    let h = UI_H[usize::from(axes > 4)];
    (size.x / UI_W).min(size.y / h).min(3.0)
}
const AXES: [&str; 3] = ["X", "Y", "Z"];
use crate::core::axes::{Axis, LETTERS};

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

/// Always the dark VANADIUM theme, even if the system (or the browser) is in light mode.
pub fn style_ctx(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    theme::appliquer(ctx);
    ctx.set_fonts(crate::metal::fonts());
    ctx.set_style(touch_style((*ctx.style()).clone()));
}

fn unit_f(inch: bool) -> f64 {
    if inch {
        25.4
    } else {
        1.0
    }
}

fn fmt_len(mm: f64, inch: bool) -> String {
    if inch {
        format!("{:.4}", mm / 25.4)
    } else {
        format!("{:.3}", mm)
    }
}

fn ulabel(inch: bool) -> &'static str {
    if inch {
        tr("po")
    } else {
        "mm"
    }
}

fn fmt_secs(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn step_mm(idx: usize, inch: bool) -> f64 {
    let mm = [0.001, 0.01, 0.1, 1.0, 10.0];
    let inc = [0.0001, 0.001, 0.01, 0.1, 1.0];
    if inch {
        inc[idx.min(4)] * 25.4
    } else {
        mm[idx.min(4)]
    }
}

fn step_label(idx: usize, inch: bool) -> String {
    if inch {
        ["0.0001", "0.001", "0.01", "0.1", "1.0"][idx.min(4)].to_string()
    } else {
        ["0.001", "0.01", "0.1", "1", "10"][idx.min(4)].to_string()
    }
}

/// Jog of axis `axis` (0..6, X..C): mm, or degrees for A B C (G21: never scaled by G20).
/// Realtime bytes that give the overrides (feed, rapids, spindle, %) back after a reset.
fn ov_bytes(ov: [u32; 3]) -> Vec<u8> {
    let steps = |from100: i64, b10: [u8; 2], b1: [u8; 2]| {
        let mut v = vec![];
        let (n10, n1) = (from100 / 10, from100 % 10);
        v.extend(std::iter::repeat_n(
            if n10 > 0 { b10[0] } else { b10[1] },
            n10.unsigned_abs() as usize,
        ));
        v.extend(std::iter::repeat_n(
            if n1 > 0 { b1[0] } else { b1[1] },
            n1.unsigned_abs() as usize,
        ));
        v
    };
    let mut v = vec![];
    if ov[0] != 100 {
        v.push(rt::FEED_100);
        v.extend(steps(
            ov[0] as i64 - 100,
            [rt::FEED_PLUS_10, rt::FEED_MINUS_10],
            [0x93, 0x94],
        ));
    }
    match ov[1] {
        50 => v.push(rt::RAPID_50),
        25 => v.push(rt::RAPID_25),
        _ => {}
    }
    if ov[2] != 100 {
        v.push(rt::SPINDLE_100);
        v.extend(steps(
            ov[2] as i64 - 100,
            [rt::SPINDLE_PLUS_10, rt::SPINDLE_MINUS_10],
            [0x9C, 0x9D],
        ));
    }
    v
}

fn jog_cmd(axis: usize, dist_mm: f64, feed_mm: f64) -> Cmd {
    Cmd::Line(format!(
        "$J=G91G21{}{:.4}F{:.0}",
        LETTERS[axis], dist_mm, feed_mm
    ))
}

/// Rotary jog steps (degrees), same index as the linear steps.
const ROT_STEPS: [f64; 5] = [0.1, 1.0, 10.0, 45.0, 90.0];

fn rot_step_label(idx: usize) -> String {
    format!("{}°", fmt_param(ROT_STEPS[idx.min(4)]))
}

/// Angle shown to the operator: modulo 360° on a continuous axis.
fn fmt_deg(v: f64, continuous: bool) -> String {
    let v = if continuous { v.rem_euclid(360.0) } else { v };
    // -0.000 / 360.000 after the modulo read as 0.000
    let v = if v.abs() < 5e-4 || (continuous && (360.0 - v) < 5e-4) {
        0.0
    } else {
        v
    };
    format!("{v:.3}°")
}

/// How the POSITIONS table is laid out for `n` axes in `w` x `h` points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PosLayout {
    /// 1, or 2 (X Y Z | A B C).
    pub cols: usize,
    pub row_h: f32,
    /// Size of the values (monospace).
    pub font: f32,
}

/// Width of a monospace digit, per point of font size.
const MONO_W: f32 = 0.62;
/// Characters of a value: "-0000.000°".
const VAL_CHARS: f32 = 10.0;
/// Width of the axis letter cell and space between the cells.
const LETTER_W: f32 = 40.0;
const CELL_GAP: f32 = 8.0;
const GROUP_GAP: f32 = 16.0;

/// One column while the rows fit in `h` (rows 30 to 42 points high); otherwise
/// two (X Y Z | A B C, 5-6 axes). Font from the row height, reduced to fit the width.
/// `buttons_w`: width of the ZERO / SET buttons of one row.
pub fn pos_layout(n: usize, w: f32, h: f32, buttons_w: f32) -> PosLayout {
    let font_for = |cols: usize, row_h: f32| {
        let gw = (w - GROUP_GAP * (cols - 1) as f32) / cols as f32;
        let by_w = (gw - LETTER_W - buttons_w - 4.0 * CELL_GAP) / (3.0 * VAL_CHARS * MONO_W);
        (row_h * 0.72).min(by_w)
    };
    // header row + axis rows (2 points apart), card margins 20
    let row_for = |rows: usize| ((h - 20.0) / (rows + 1) as f32 - 2.0).clamp(30.0, 42.0);
    let one = n <= 3 || 20.0 + (n + 1) as f32 * 32.0 <= h;
    let (cols, row_h) = if one {
        (1, row_for(n))
    } else {
        (2, row_for(3))
    };
    let font = font_for(cols, row_h);
    // two columns too narrow: one column (the page scrolls rather than shrinking the digits)
    if cols == 2 && font < 15.0 {
        let r = row_for(n);
        return PosLayout {
            cols: 1,
            row_h: r,
            font: font_for(1, r).clamp(15.0, 30.0),
        };
    }
    PosLayout {
        cols,
        row_h,
        font: font.clamp(15.0, 30.0),
    }
}

/// Length field in display units, stored in mm (numeric keypad).
fn len_edit(ui: &mut egui::Ui, title: &str, v: &mut f64, inch: bool) -> bool {
    let u = unit_f(inch);
    let mut d = *v / u;
    let spec = NumSpec::new(title, if inch { 4 } else { 3 }).suffix(ulabel(inch));
    if tc::num_field(ui, &mut d, &spec) {
        *v = d * u;
        true
    } else {
        false
    }
}

fn feed_edit(ui: &mut egui::Ui, title: &str, v: &mut f64, inch: bool) {
    let u = unit_f(inch);
    let mut d = *v / u;
    let spec = NumSpec::new(title, if inch { 1 } else { 0 })
        .suffix(if inch { tr("po/min") } else { "mm/min" })
        .range(0.1, 100000.0)
        .width(140.0);
    if tc::num_field(ui, &mut d, &spec) {
        *v = d * u;
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// Distance from a point to a segment.
fn dist_seg(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let l2 = dot(ab, ab);
    let t = if l2 < 1e-12 {
        0.0
    } else {
        (dot(ap, ab) / l2).clamp(0.0, 1.0)
    };
    norm([ap[0] - ab[0] * t, ap[1] - ab[1] * t, ap[2] - ab[2] * t])
}

/// Fonts and spacing for the touch screen (colors come from theme.rs):
/// 40 px minimum targets, larger text, wide scroll bars.
fn touch_style(mut style: egui::Style) -> egui::Style {
    use egui::TextStyle as T;
    style
        .text_styles
        .insert(T::Body, FontId::proportional(16.0));
    style
        .text_styles
        .insert(T::Button, FontId::proportional(16.0));
    style
        .text_styles
        .insert(T::Monospace, FontId::monospace(15.0));
    style
        .text_styles
        .insert(T::Heading, FontId::proportional(21.0));
    style
        .text_styles
        .insert(T::Small, FontId::proportional(13.0));
    let sp = &mut style.spacing;
    sp.item_spacing = vec2(8.0, 8.0);
    sp.button_padding = vec2(12.0, 8.0);
    sp.interact_size = vec2(44.0, 40.0);
    sp.icon_width = 26.0;
    sp.icon_width_inner = 14.0;
    sp.icon_spacing = 8.0;
    sp.combo_height = 420.0;
    sp.scroll = egui::style::ScrollStyle {
        bar_width: 16.0,
        handle_min_length: 48.0,
        ..egui::style::ScrollStyle::solid()
    };
    style.interaction.tooltip_delay = 0.6;
    style
}

/// SUB-PROGRAM panel.
struct SubInfo {
    title: String,
    lines: Vec<String>,
    cur: Option<usize>,
    progress: String,
    note: Option<String>,
}

fn routine_step_label(s: &Step) -> String {
    match s {
        Step::G(g) => g.clone(),
        Step::Probe { gcode, .. } => format!("{gcode}  (PROBE)"),
        Step::Sync => t!(
            "(attendre la fin des mouvements)",
            "(wait for motion to finish)"
        ),
        Step::Prompt(m) => format!("▶ CYCLE START : {m}"),
        Step::Compute(_) => t!("(calcul)", "(compute)"),
        Step::Atc(t) => format!("T{t}M6"),
        Step::SetTool(t) => format!("T{t}"),
        Step::ResumeFile => t!("(reprise du programme)", "(resume program)"),
        Step::Msg(m) => format!("({m})"),
    }
}

/// Colored background on lines `lines` (index 0..) of a formatted text.
fn mark_lines(job: &mut egui::text::LayoutJob, text: &str, lines: &HashSet<usize>, bg: Color32) {
    if lines.is_empty() {
        return;
    }
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let line_of = |b: usize| starts.partition_point(|&s| s <= b).saturating_sub(1);
    for sec in &mut job.sections {
        if lines.contains(&line_of(sec.byte_range.start)) {
            sec.format.background = bg;
        }
    }
}

/// Color of a message of the zone (the colors of the former banners).
fn note_fill(level: NoteLevel) -> Color32 {
    match level {
        NoteLevel::Error => Color32::from_rgb(120, 25, 25),
        NoteLevel::Warn => Color32::from_rgb(110, 75, 10),
        NoteLevel::Info => Color32::from_rgb(20, 90, 45),
    }
}

fn banner_frame(ui: &mut egui::Ui, fill: Color32, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(fill)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    ui.add_space(4.0);
}

/// Display name of a shortcut action.
fn action_name(a: keys::Action) -> String {
    use keys::Action as A;
    match a {
        A::Tab(i) => t!("Onglet {}", "Tab {}", MAIN_SCREENS[i as usize].1),
        A::CycleStart => "CYCLE START".into(),
        A::FeedHold => "FEED HOLD".into(),
        A::Reset => "RESET".into(),
        A::JogXMinus => "Jog X−".into(),
        A::JogXPlus => "Jog X+".into(),
        A::JogYMinus => "Jog Y−".into(),
        A::JogYPlus => "Jog Y+".into(),
        A::JogZMinus => "Jog Z−".into(),
        A::JogZPlus => "Jog Z+".into(),
        A::StepUp => tr("Pas de jog plus grand").into(),
        A::StepDown => tr("Pas de jog plus petit").into(),
        A::AxisX => tr("Manivelle sur X").into(),
        A::AxisY => tr("Manivelle sur Y").into(),
        A::AxisZ => tr("Manivelle sur Z").into(),
    }
}

fn wcs_index(k: &str) -> Option<usize> {
    match k {
        "G54" => Some(0),
        "G55" => Some(1),
        "G56" => Some(2),
        "G57" => Some(3),
        "G58" => Some(4),
        "G59" => Some(5),
        "G59.1" => Some(6),
        "G59.2" => Some(7),
        "G59.3" => Some(8),
        _ => None,
    }
}

/// Name of a work offset row: G54…G59, G59.1…G59.3.
fn wcs_name(n: usize) -> String {
    if n < 6 {
        format!("G{}", 54 + n)
    } else {
        format!("G59.{}", n - 5)
    }
}

/// G10 L2 lines of a program (#64): (line, row, X Y Z in mm, A B C in degrees), and the
/// lines of the G10 L20 (they depend on the position at run time). `inch` / `active`: the
/// controller units and work offset before the program.
#[allow(clippy::type_complexity)]
fn prog_offsets(
    clean: &[String],
    mut inch: bool,
    mut active: usize,
) -> (Vec<(usize, usize, [Option<f64>; 6])>, Vec<usize>) {
    let (mut l2, mut l20) = (vec![], vec![]);
    for (i, line) in clean.iter().enumerate() {
        let w = gcode::words(line);
        let g10 = w
            .iter()
            .any(|(c, v)| *c == 'G' && (v * 10.0).round() as i32 == 100);
        // units and offset select of the same block act before G10
        for (c, v) in &w {
            match (*c, (v * 10.0).round() as i32) {
                ('G', 200) => inch = true,
                ('G', 210) => inch = false,
                ('G', g @ (540 | 550 | 560 | 570 | 580 | 590)) => active = (g / 10 - 54) as usize,
                ('G', g @ 591..=593) => active = (g - 585) as usize,
                _ => {}
            }
        }
        if !g10 {
            continue;
        }
        let get = |k: char| w.iter().find(|(c, _)| *c == k).map(|(_, v)| *v);
        match get('L').map(|v| v.round() as i32) {
            Some(2) => {}
            Some(20) => {
                l20.push(i);
                continue;
            }
            _ => continue,
        }
        let row = match get('P').map(|v| v.round() as i32) {
            Some(0) => active,
            Some(p @ 1..=9) => p as usize - 1,
            _ => continue,
        };
        let k = if inch { protocol::INCH } else { 1.0 };
        let mut v = [None; 6];
        for (j, c) in ['X', 'Y', 'Z', 'A', 'B', 'C'].iter().enumerate() {
            v[j] = get(*c).map(|x| if j < 3 { x * k } else { x });
        }
        l2.push((i, row, v));
    }
    (l2, l20)
}

// ---------------------------------------------------------------------------
// Interface types
// ---------------------------------------------------------------------------

/// Pages: mode keys of an industrial control + LIST PROG + MACHINE.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Screen {
    Edit,
    Memory,
    Mdi,
    Jog,
    Offset,
    Tool,
    Vps,
    ListProg,
    Machine,
}

/// Main tabs, in order (default shortcuts Ctrl + 1 to 9).
const MAIN_SCREENS: [(Screen, &str); 9] = [
    (Screen::Edit, "EDIT"),
    (Screen::Memory, "MEMORY"),
    (Screen::Mdi, "MDI"),
    (Screen::Jog, "JOG"),
    (Screen::Offset, "OFFSET"),
    (Screen::Tool, "TOOL"),
    (Screen::Vps, "VPS"),
    (Screen::ListProg, "LIST PROG"),
    (Screen::Machine, "MACHINE"),
];

/// Sub-pages of the MACHINE tab.
#[derive(Clone, Copy, PartialEq)]
enum MachSub {
    Parameters,
    Setting,
    Alarms,
    Current,
    Macros,
    Calibration,
    Maintenance,
    Diagnostic,
}

const MACH_SUBS: [(MachSub, &str); 8] = [
    (MachSub::Parameters, "PARAMETERS"),
    (MachSub::Setting, "SETTING"),
    (MachSub::Alarms, "ALARMS"),
    (MachSub::Current, "CURRENT COMMANDS"),
    (MachSub::Macros, "MACROS"),
    (MachSub::Calibration, "CALIBRATION"),
    (MachSub::Maintenance, "MAINTENANCE"),
    (MachSub::Diagnostic, "DIAGNOSTIC"),
];

/// State of the CALIBRATION page.
struct Calib {
    /// Calibrated axis (letter) and commanded distance (mm).
    axis: char,
    dist: f64,
    feed: f64,
    /// Measured distance for each motor (GRBL axis index 0..9).
    measured: [f64; 9],
    /// Squaring: side D, gantry width, measurements P1-P2, P2-P3, P1-P3.
    sq_d: f64,
    sq_w: f64,
    sq: [f64; 3],
}

impl Default for Calib {
    fn default() -> Self {
        Self {
            axis: 'X',
            dist: 100.0,
            feed: 500.0,
            measured: [100.0; 9],
            sq_d: 200.0,
            sq_w: 500.0,
            sq: [200.0, 200.0, 200.0 * std::f64::consts::SQRT_2],
        }
    }
}

/// Macro shown in MACHINE > MACROS.
#[derive(Clone, Copy, PartialEq)]
enum MacroSel {
    /// Editable text macro: "m6", "probe_start", "probe_end", "warmup".
    Edit(&'static str),
    Probe(ProbeKind),
    /// Custom macro M100-M199 (#19); 0 = new, not saved yet.
    User(u32),
}

/// Custom macro being edited (#19).
#[derive(Clone)]
struct MacroDraft {
    /// Number it was saved under (None: new).
    orig: Option<u32>,
    m: UserMacro,
    /// Why SAVE was refused, or what CHECK found.
    note: Option<(bool, String)>,
}

/// Editable text macros: (id = file name, title, default text).
#[allow(clippy::type_complexity)] // a plain table: a type alias would only hide it
const EDIT_MACROS: [(&str, &str, fn() -> String); 4] = [
    ("m6", "M6  TOOL CHANGE", routines::m6_default),
    ("probe_start", "PROBE START", routines::probe_start_default),
    ("probe_end", "PROBE END", routines::probe_end_default),
    ("warmup", "WARM-UP", routines::warmup_default),
];

fn macro_default(id: &str) -> String {
    EDIT_MACROS
        .iter()
        .find(|m| m.0 == id)
        .map_or_else(String::new, |m| (m.2)())
}

/// MEMORY views.
#[derive(Clone, Copy, PartialEq)]
enum MemView {
    Program,
    Graphics,
    Check,
}

/// Graphic to draw: MEMORY full screen, PROGRAM CHECK view or MDI program.
#[derive(Clone, Copy, PartialEq)]
enum GView {
    Full,
    Check,
    Mdi,
}

/// Sections of the VPS page.
#[derive(Clone, Copy, PartialEq)]
enum VpsTab {
    Probe,
    Paths,
    Plan,
}

/// Editor type for a GRBL setting.
#[derive(Clone, Copy, PartialEq)]
enum PK {
    Num,
    Int,
    Bool,
    Mask,
}

/// GRBL 1.1 settings ($$), grouped like the PARAMETERS pages of an industrial control.
#[allow(clippy::type_complexity)] // a plain table: a type alias would only hide it
const GRBL_PARAMS: &[(&str, &[(u32, &str, PK, &str)])] = &[
    (
        "Moteurs et signaux",
        &[
            (0, "Durée d'impulsion de pas", PK::Int, "µs"),
            (
                1,
                "Délai avant mise en veille des moteurs (255 = toujours actifs)",
                PK::Int,
                "ms",
            ),
            (2, "Inverser le signal de pas", PK::Mask, ""),
            (3, "Inverser la direction", PK::Mask, ""),
            (
                4,
                "Inverser le signal d'activation des pilotes",
                PK::Bool,
                "",
            ),
            (5, "Inverser les fins de course", PK::Bool, ""),
            (6, "Inverser le palpeur", PK::Bool, ""),
        ],
    ),
    (
        "Rapports et trajectoire",
        &[
            (
                10,
                "Masque du rapport d'état (1 = MPos, 2 = tampon)",
                PK::Int,
                "",
            ),
            (
                11,
                "Déviation de jonction (vitesse dans les coins)",
                PK::Num,
                "mm",
            ),
            (12, "Tolérance des arcs", PK::Num, "mm"),
            (
                13,
                "Rapports en pouces (laisser à 0 pour ce logiciel)",
                PK::Bool,
                "",
            ),
        ],
    ),
    (
        "Limites et homing",
        &[
            (20, "Limites logicielles (exige le homing)", PK::Bool, ""),
            (21, "Limites matérielles (interrupteurs)", PK::Bool, ""),
            (22, "Cycle de homing", PK::Bool, ""),
            (
                23,
                "Direction du homing (coché = vers le négatif)",
                PK::Mask,
                "",
            ),
            (24, "Avance de homing fine", PK::Num, "mm/min"),
            (25, "Avance de recherche du homing", PK::Num, "mm/min"),
            (26, "Anti-rebond des interrupteurs", PK::Int, "ms"),
            (27, "Dégagement après homing", PK::Num, "mm"),
        ],
    ),
    (
        "Broche",
        &[
            (
                30,
                "Vitesse de broche maximale (PWM 100 %)",
                PK::Num,
                "tr/min",
            ),
            (31, "Vitesse de broche minimale", PK::Num, "tr/min"),
            (
                32,
                "Mode laser (garder à 0 pour une fraiseuse)",
                PK::Bool,
                "",
            ),
        ],
    ),
    (
        "Axes : pas par mm",
        &[
            (100, "X", PK::Num, "pas/mm"),
            (101, "Y", PK::Num, "pas/mm"),
            (102, "Z", PK::Num, "pas/mm"),
        ],
    ),
    (
        "Axes : vitesse maximale",
        &[
            (110, "X", PK::Num, "mm/min"),
            (111, "Y", PK::Num, "mm/min"),
            (112, "Z", PK::Num, "mm/min"),
        ],
    ),
    (
        "Axes : accélération",
        &[
            (120, "X", PK::Num, "mm/s²"),
            (121, "Y", PK::Num, "mm/s²"),
            (122, "Z", PK::Num, "mm/s²"),
        ],
    ),
    (
        "Axes : course maximale",
        &[
            (130, "X", PK::Num, "mm"),
            (131, "Y", PK::Num, "mm"),
            (132, "Z", PK::Num, "mm"),
        ],
    ),
];

fn known_param(n: u32) -> bool {
    GRBL_PARAMS.iter().any(|(_, l)| l.iter().any(|p| p.0 == n))
        || GRBLHAL_PARAMS.iter().any(|p| p.0 == n)
        || (100..140).contains(&n)
}

/// Common grblHAL settings (shown only if the board sends them).
const GRBLHAL_PARAMS: &[(u32, &str, PK, &str)] = &[
    (
        14,
        "Inverser les entrées de commande (cycle start, feed hold, reset)",
        PK::Int,
        "",
    ),
    (15, "Inverser les sorties d'arrosage", PK::Int, ""),
    (16, "Inverser les sorties de broche", PK::Int, ""),
    (
        17,
        "Désactiver le pull-up des entrées de commande",
        PK::Int,
        "",
    ),
    (18, "Désactiver le pull-up des fins de course", PK::Mask, ""),
    (19, "Désactiver le pull-up du palpeur", PK::Bool, ""),
    (28, "Retrait du cycle G73", PK::Num, "mm"),
    (33, "Fréquence PWM de la broche", PK::Num, "Hz"),
    (34, "PWM broche : valeur arrêt", PK::Num, "%"),
    (35, "PWM broche : valeur minimale", PK::Num, "%"),
    (36, "PWM broche : valeur maximale", PK::Num, "%"),
    (37, "Moteurs gardés actifs (masque)", PK::Mask, ""),
    (
        39,
        "Commandes temps réel imprimables (?, !, ~)",
        PK::Bool,
        "",
    ),
    (40, "Jog limité par les limites logicielles", PK::Bool, ""),
    (43, "Nombre de passes de homing", PK::Int, ""),
    (44, "Homing : axes du cycle 1", PK::Mask, ""),
    (45, "Homing : axes du cycle 2", PK::Mask, ""),
    (46, "Homing : axes du cycle 3", PK::Mask, ""),
    (62, "Mise en veille activée", PK::Bool, ""),
    (63, "Feed hold : arrêter broche et arrosage", PK::Int, ""),
    (64, "Alarme forcée au démarrage", PK::Bool, ""),
];

/// Axis name (index 0..) from `[AXS:...]`: "Y (2nd motor)" if the letter repeats.
fn axis_name(letters: &str, k: usize) -> String {
    let l: Vec<char> = letters.chars().collect();
    match l.get(k) {
        Some(c) if l[..k].contains(c) => t!("{c} (2e moteur)", "{c} (2nd motor)"),
        Some(c) => c.to_string(),
        None => format!("#{}", k + 1),
    }
}

/// Notes on the settings read from the board (for SETTING / PARAMETERS).
fn param_notes(g: &BTreeMap<u32, f64>, letters: &str, rpm: f64) -> Vec<String> {
    let mut v = Vec::new();
    let l: Vec<char> = letters.chars().collect();
    let names = [
        "pas par mm ($10x)",
        "vitesse max ($11x)",
        "accélération ($12x)",
        "course ($13x)",
    ];
    // 2nd motor of an axis (MPCNC, Mega 5X): same settings as the 1st, otherwise the axis racks
    for k in 0..l.len() {
        if let Some(j) = l[..k].iter().position(|c| *c == l[k]) {
            for (gi, base) in [100u32, 110, 120, 130].into_iter().enumerate() {
                if let (Some(a), Some(b)) = (g.get(&(base + j as u32)), g.get(&(base + k as u32))) {
                    if (a - b).abs() > 1e-6 {
                        v.push(t!(
                            "{} : ${} = {} et ${} = {} ({} du 2e moteur). Normal si chaque moteur a été calibré séparément (CALIBRATION) ; sinon un côté avance plus que l'autre.",
                            "{}: ${} = {} and ${} = {} ({} of the 2nd motor). Normal if each motor was calibrated separately (CALIBRATION); otherwise one side moves more than the other.",
                            l[k],
                            base + j as u32,
                            fmt_param(*a),
                            base + k as u32,
                            fmt_param(*b),
                            names[gi]
                        ));
                    }
                }
            }
        }
    }
    if g.get(&20) == Some(&1.0) && g.get(&22) != Some(&1.0) {
        v.push(t!(
            "$20=1 (limites logicielles) exige le homing ($22=1).",
            "$20=1 (soft limits) requires homing ($22=1)."
        ));
    }
    if g.get(&13) == Some(&1.0) {
        v.push(t!(
            "$13=1 : la carte donne ses positions en pouces. VANADIUM les convertit en mm (affichage, palpage, M6).",
            "$13=1: the board reports in inches. VANADIUM turns them into mm (display, probing, M6)."
        ));
    }
    if let Some(m) = g.get(&30) {
        if rpm > *m + 0.5 {
            v.push(t!("Vitesse de broche de SETTING ({} tr/min) au-dessus de $30 = {} : GRBL plafonne S à {}.", "Spindle speed in SETTING ({} rpm) above $30 = {}: GRBL caps S at {}.", fmt_param(rpm), fmt_param(*m), fmt_param(*m)));
        }
    }
    v
}

fn fmt_param(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{:.0}", v)
    } else {
        format!("{:.3}", v)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ProbeKind {
    SurfaceZ,
    Edge(u8, i8),
    Corner(i8, i8),
    Bore,
    Boss,
}

struct Prog {
    name: String,
    path: Option<PathBuf>,
    raw: Vec<String>,
    clean: Vec<String>,
    an: Analysis,
    /// Why a DRY RUN is refused (G38 / G10 / G92), computed once at load (#31).
    dry_no: Option<String>,
}

#[derive(Clone, Copy)]
struct Gfx {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pan: Vec2,
    /// Framed on the toolpath (PART) instead of the whole machine travel (default).
    part: bool,
    /// 2D view only (plasma from the top, lathe from the side): dragging moves it.
    flat: bool,
    /// Lathe (#16): Z to the right, X up.
    side: bool,
}

impl Gfx {
    /// ISO view, the whole toolpath framed (a flat view keeps its angle).
    fn home(&mut self) {
        if !self.flat {
            (self.yaw, self.pitch) = ((-35f32).to_radians(), 35f32.to_radians());
        }
        (self.zoom, self.pan, self.part) = (1.0, Vec2::ZERO, true);
    }

    /// RESET ISO in the corner of a view: called once it is drawn, takes no room in the page.
    fn home_button(&mut self, ui: &mut egui::Ui, view: Rect) {
        let size = vec2(108.0, 40.0);
        let at = Rect::from_min_size(view.right_top() + vec2(-size.x - 8.0, 8.0), size);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(at));
        let (label, tip) = if self.flat {
            (
                "ZOOM ALL",
                t!("Voir tout le parcours", "Show the whole toolpath"),
            )
        } else {
            (
                "RESET ISO",
                t!(
                    "Remet la vue ISO et cadre tout le parcours",
                    "Back to the ISO view, the whole toolpath framed"
                ),
            )
        };
        if tc::btn(&mut ui, label, size, CARD_HI, true)
            .on_hover_text(tip)
            .clicked()
        {
            self.home();
            ui.ctx().request_repaint();
        }
    }

    /// Called every frame; leaving the plasma type gives the ISO view back.
    fn lock_top(&mut self, on: bool) {
        if on {
            (self.yaw, self.pitch) = (0.0, std::f32::consts::FRAC_PI_2);
        } else if self.flat {
            (self.yaw, self.pitch) = ((-35f32).to_radians(), 35f32.to_radians());
        }
        self.flat = on;
    }

    fn shown_axes(&self) -> &'static [usize] {
        match (self.side, self.flat) {
            (true, _) => &[0, 2],
            (_, true) => &[0, 1],
            _ => &[0, 1, 2],
        }
    }

    /// Point of the machine on the screen, before the scale.
    fn proj(&self, v: [f32; 3]) -> (f32, f32) {
        if self.side {
            return (v[2], v[0]);
        }
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let yy = sy * v[0] + cy * v[1];
        (cy * v[0] - sy * v[1], sp * yy + cp * v[2])
    }

    /// One finger / left click: turns the view (or moves it when flat).
    fn drag(&mut self, d: Vec2) {
        if self.flat {
            self.pan += d;
        } else {
            self.yaw += d.x * 0.01;
            self.pitch = (self.pitch + d.y * 0.01)
                .clamp(-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2);
        }
    }
}

/// The 8 corners of a box.
fn box_corners(lo: [f32; 3], hi: [f32; 3]) -> [[f32; 3]; 8] {
    std::array::from_fn(|i| {
        [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ]
    })
}

/// Lamp next to the logo (#56).
#[derive(Clone, Copy, PartialEq, Debug)]
enum HomeLamp {
    Needed,
    Running,
    Unlock,
}

/// What the file window is used for.
#[derive(Clone, Copy, PartialEq)]
enum BrowseFor {
    /// Copy a file into the machine folder (LIST PROG)
    Import,
    /// Copy program `src` to the chosen folder
    Export,
    /// Save as (EDIT)
    SaveAs,
    /// File attached to a REPORT (any file)
    Attach,
    /// Software parameters to import (.vanadium)
    Params,
    /// Drawing for the VPS IMPORT template (.dxf, .svg) (#30)
    Drawing,
    /// Mach3 profile (.xml)
    Mach3,
    /// Settings of a machine (.vcnc)
    Machine,
    /// VPS work plan (.vps)
    PlanOpen,
    PlanSave,
}

/// In-app updates (GitHub releases).
/// Linux refused the serial port: window with AUTORISER (port_access).
#[derive(Default)]
struct PortAccess {
    port: String,
    asking: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    failed: Option<String>,
}

#[derive(Default)]
struct UpdateState {
    started: bool,
    checking: Option<std::sync::mpsc::Receiver<Result<update::Latest, String>>>,
    /// The operator accepted to lose the changes of EDIT.
    edit_lost: bool,
    installing: Option<std::sync::mpsc::Receiver<update::Progress>>,
    /// Latest release seen on GitHub.
    latest: Option<update::Latest>,
    status: String,
    /// Step of the install being done (text, download part 0-1).
    step: Option<(String, Option<f32>)>,
    /// Failed install: the error and what to do, shown until OK.
    failed: Option<String>,
}

impl UpdateState {
    /// A newer version than this one is available.
    fn available(&self) -> Option<&update::Latest> {
        self.latest
            .as_ref()
            .filter(|l| update::newer(update::VERSION, &l.version))
    }
}

/// Where a VPS toolpath is being placed (#34).
#[derive(Clone, Copy, PartialEq, Debug)]
enum PlaceIn {
    Edit,
    Mdi,
}

/// VPS toolpath shown in EDIT / MDI until ENTER (accept) or RESET (cancel) (#34).
struct Placing {
    target: PlaceIn,
    title: String,
    lines: Vec<String>,
    /// The block goes before this line (0 ..= number of lines).
    at: usize,
}

/// Result of a report shown after the REPORT window closed (#28).
struct ReportNote {
    text: String,
    /// Issue address (empty: browser form).
    url: String,
}

/// Severity of a message of the top bar zone (#36): the zone takes the color of the first one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum NoteLevel {
    Error,
    Warn,
    Info,
}

/// What a message is about: picks its buttons in the MESSAGES window.
#[derive(Clone, Copy, PartialEq, Debug)]
enum NoteKind {
    Fault,
    Alarm,
    Blocked,
    Routine,
    OpPause,
    PauseAsked,
    SingleBlock,
    DryRun,
    StartRefused,
    Maintenance,
    Locked,
    Report,
    Firmware,
    /// The program runs, with something added by the software (G80 before a G47).
    Warnings,
}

/// One message of the top bar zone, computed every frame from the state (#36).
struct Note {
    level: NoteLevel,
    kind: NoteKind,
    text: String,
}

/// State of the REPORT window.
struct ReportForm {
    open: bool,
    kind: report::Kind,
    title: String,
    /// What happens (bug) / what would you like (request).
    text: String,
    /// Bug: steps to reproduce, expected result. Request: why / in which case.
    steps: String,
    expected: String,
    why: String,
    files: Vec<PathBuf>,
    /// Include the last console lines (bugs).
    console: bool,
    rx: Option<std::sync::mpsc::Receiver<report::Progress>>,
    /// Current step of the send.
    step: String,
    /// Last result: (issue address, files not sent) or the error.
    /// Empty address: the browser form was opened (the issue is created there).
    done: Option<Result<(String, Vec<PathBuf>), String>>,
}

impl Default for ReportForm {
    fn default() -> Self {
        Self {
            open: false,
            kind: report::Kind::Bug,
            title: String::new(),
            text: String::new(),
            steps: String::new(),
            expected: String::new(),
            why: String::new(),
            files: Vec::new(),
            console: false,
            rx: None,
            step: String::new(),
            done: None,
        }
    }
}

/// Parameter file read for IMPORT, and what the operator takes from it.
struct ImportPlan {
    path: PathBuf,
    bundle: backup::Bundle,
    /// Settings, tools, macros, shop data, work offsets, Mach3 machine.
    take: [bool; 6],
}

impl ImportPlan {
    fn new(path: PathBuf, bundle: backup::Bundle) -> Self {
        let b = &bundle;
        // work offsets go into the controller: only when asked
        let take = [
            b.settings.is_some(),
            b.tools.is_some(),
            !b.macros.is_empty(),
            b.shop.is_some(),
            false,
            b.machine.is_some(),
        ];
        Self { path, bundle, take }
    }
}

struct Browser {
    dir: PathBuf,
    entries: Vec<(String, bool)>,
    purpose: BrowseFor,
    name: String,
    src: Option<PathBuf>,
    /// Folders visited before, for BACK (#45).
    back: Vec<PathBuf>,
}

impl Browser {
    fn new(dir: PathBuf, purpose: BrowseFor, name: String) -> Self {
        // absolute, so PARENT never ends on "" (#45)
        let dir = std::path::absolute(&dir).unwrap_or(dir);
        let gcode = [
            ".nc", ".ngc", ".gcode", ".tap", ".cnc", ".txt", ".gc", ".nci",
        ];
        let params = [".vanadium"];
        let drawings = [".dxf", ".svg"];
        let exts: &[&str] = match purpose {
            BrowseFor::Params => &params,
            BrowseFor::Drawing => &drawings,
            BrowseFor::Mach3 => &[".xml"],
            BrowseFor::Machine => &[".vcnc"],
            BrowseFor::PlanOpen | BrowseFor::PlanSave => &[".vps"],
            _ => &gcode,
        };
        let mut entries: Vec<(String, bool)> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        if name.starts_with('.') {
                            return None;
                        }
                        let is_dir = e.path().is_dir();
                        let low = name.to_lowercase();
                        (is_dir
                            || purpose == BrowseFor::Attach
                            || exts.iter().any(|x| low.ends_with(x)))
                        .then_some((name, is_dir))
                    })
                    .collect()
            })
            .unwrap_or_default();
        entries.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then(a.0.to_lowercase().cmp(&b.0.to_lowercase()))
        });
        Self {
            dir,
            entries,
            purpose,
            name,
            src: None,
            back: vec![],
        }
    }

    /// Opens `dir`, the current folder goes on the BACK history.
    fn go(&mut self, dir: PathBuf) {
        let mut back = std::mem::take(&mut self.back);
        back.push(self.dir.clone());
        self.open(dir, back);
    }

    /// Returns to the previous folder (does not stack).
    fn go_back(&mut self) {
        let mut back = std::mem::take(&mut self.back);
        match back.pop() {
            Some(d) => self.open(d, back),
            None => self.back = back,
        }
    }

    fn open(&mut self, dir: PathBuf, back: Vec<PathBuf>) {
        let src = self.src.take();
        *self = Browser::new(dir, self.purpose, std::mem::take(&mut self.name));
        self.src = src;
        self.back = back;
    }
}

// ---------------------------------------------------------------------------
// Editor (EDIT page)
// ---------------------------------------------------------------------------

const UNDO_MAX: usize = 200;

struct Editor {
    text: String,
    /// Text at the end of the previous frame (for the undo history).
    shadow: String,
    /// Text as saved / opened.
    saved: String,
    name: String,
    path: Option<PathBuf>,
    dirty: bool,
    undo: Vec<String>,
    redo: Vec<String>,
    last_change: Instant,
    find: String,
    repl: String,
    goto: u32,
    /// Current selection (characters, start <= end).
    cursor: (usize, usize),
    pending_sel: Option<(usize, usize)>,
    /// The search came from the find field (↑ ↓, #54): the field keeps the keyboard.
    keep_focus: bool,
    /// Line of the last occurrence found, highlighted (#54).
    hit: Option<usize>,
    scroll_to: Option<usize>,
    issues: Option<Vec<gcode::Issue>>,
    status: String,
    /// Incremented on every change (new check).
    rev: u64,
}

impl Editor {
    fn new() -> Self {
        Self {
            text: String::new(),
            shadow: String::new(),
            saved: String::new(),
            name: "nouveau.nc".into(),
            path: None,
            dirty: false,
            undo: vec![],
            redo: vec![],
            last_change: Instant::now(),
            find: String::new(),
            repl: String::new(),
            goto: 1,
            cursor: (0, 0),
            pending_sel: None,
            keep_focus: false,
            hit: None,
            scroll_to: None,
            issues: None,
            status: String::new(),
            rev: 0,
        }
    }

    /// New document (opened, new, generated).
    fn set_doc(&mut self, name: String, path: Option<PathBuf>, text: String, saved: bool) {
        self.saved = if saved { text.clone() } else { String::new() };
        self.shadow = text.clone();
        self.text = text;
        self.name = name;
        self.path = path;
        self.dirty = !saved;
        self.undo.clear();
        self.redo.clear();
        self.issues = None;
        self.rev += 1;
        self.cursor = (0, 0);
        self.pending_sel = Some((0, 0));
        self.scroll_to = Some(0);
    }

    fn changed(&mut self) {
        self.dirty = self.text != self.saved;
        self.issues = None;
        self.rev += 1;
    }

    /// Change made by a button (replace...): always undoable.
    fn replace_text(&mut self, new: String) {
        if new == self.text {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.text, new));
        if self.undo.len() > UNDO_MAX {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.shadow = self.text.clone();
        self.last_change = Instant::now() - Duration::from_secs(10);
        self.changed();
    }

    /// Typing: changes close together form a single undo step.
    fn typed(&mut self) {
        self.hit = None;
        if self.undo.is_empty() || self.last_change.elapsed() > Duration::from_millis(900) {
            self.undo.push(self.shadow.clone());
            if self.undo.len() > UNDO_MAX {
                self.undo.remove(0);
            }
        }
        self.last_change = Instant::now();
        self.redo.clear();
        self.shadow = self.text.clone();
        self.changed();
    }

    fn undo(&mut self) {
        if let Some(t) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.text, t));
            self.shadow = self.text.clone();
            self.last_change = Instant::now() - Duration::from_secs(10);
            self.changed();
        }
    }

    fn redo(&mut self) {
        if let Some(t) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.text, t));
            self.shadow = self.text.clone();
            self.last_change = Instant::now() - Duration::from_secs(10);
            self.changed();
        }
    }

    fn select(&mut self, a: usize, b: usize) {
        self.pending_sel = Some((a, b));
        self.scroll_to = Some(line_of_char(&self.text, a));
        self.hit = self.scroll_to;
    }

    /// Next occurrence (case-insensitive), wrapping to the start.
    fn find_next(&mut self) -> bool {
        if self.find.is_empty() {
            return false;
        }
        match find_ci(&self.text, &self.find, self.cursor.1)
            .or_else(|| find_ci(&self.text, &self.find, 0))
        {
            Some((a, b)) => {
                self.select(a, b);
                self.status = t!(
                    "Trouvé ligne {}",
                    "Found at line {}",
                    line_of_char(&self.text, a) + 1
                );
                true
            }
            None => {
                self.status = t!("« {} » introuvable", "“{}” not found", self.find);
                false
            }
        }
    }

    /// Previous occurrence (#54), wrapping to the end.
    fn find_prev(&mut self) -> bool {
        if self.find.is_empty() {
            return false;
        }
        let end = self.text.chars().count();
        match rfind_ci(&self.text, &self.find, self.cursor.0)
            .or_else(|| rfind_ci(&self.text, &self.find, end))
        {
            Some((a, b)) => {
                self.select(a, b);
                self.status = t!(
                    "Trouvé ligne {}",
                    "Found at line {}",
                    line_of_char(&self.text, a) + 1
                );
                true
            }
            None => {
                self.status = t!("« {} » introuvable", "“{}” not found", self.find);
                false
            }
        }
    }

    fn replace_one(&mut self) {
        let (a, b) = self.cursor;
        let sel: String = self.text.chars().skip(a).take(b - a).collect();
        if !self.find.is_empty() && sel.eq_ignore_ascii_case(&self.find) {
            let (ba, bb) = (char_to_byte(&self.text, a), char_to_byte(&self.text, b));
            let mut t = self.text.clone();
            t.replace_range(ba..bb, &self.repl);
            self.replace_text(t);
            let end = a + self.repl.chars().count();
            self.cursor = (end, end);
        }
        self.find_next();
    }

    fn replace_all(&mut self) {
        if self.find.is_empty() {
            return;
        }
        let (t, n) = replace_all_ci(&self.text, &self.find, &self.repl);
        self.replace_text(t);
        self.status = t!("{n} remplacement(s)", "{n} replacement(s)");
    }

    fn goto_line(&mut self, n: usize) {
        let c = line_start_char(&self.text, n);
        self.select(c, c);
        self.scroll_to = Some(n);
    }
}

fn char_to_byte(s: &str, c: usize) -> usize {
    s.char_indices().nth(c).map_or(s.len(), |(b, _)| b)
}

fn byte_to_char(s: &str, b: usize) -> usize {
    s[..b.min(s.len())].chars().count()
}

fn line_of_char(s: &str, c: usize) -> usize {
    s.chars().take(c).filter(|&ch| ch == '\n').count()
}

/// Start character of line n (0 = first); end of text if n is too large.
fn line_start_char(s: &str, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let mut line = 0;
    for (i, ch) in s.chars().enumerate() {
        if ch == '\n' {
            line += 1;
            if line == n {
                return i + 1;
            }
        }
    }
    s.chars().count()
}

/// Case-insensitive (ASCII) search, starting at character `from`.
/// Returns (start, end) in characters.
/// Byte positions of `pat` in `s`, case-insensitive (#54). A code ending with a digit is
/// a whole word: T6 finds "T6" and "T6 M6", not "T60" nor "T6.5"; a code starting with a
/// letter is not found inside another word (M01 is not in "XM01").
fn word_hits(s: &str, pat: &str) -> Vec<usize> {
    if pat.is_empty() {
        return vec![];
    }
    let hay = s.to_ascii_lowercase();
    let p = pat.to_ascii_lowercase();
    let num_end = p.ends_with(|c: char| c.is_ascii_digit() || c == '.');
    let alpha_start = p.starts_with(|c: char| c.is_ascii_alphabetic());
    hay.match_indices(&p)
        .map(|(i, _)| i)
        .filter(|&i| {
            !num_end || !hay[i + p.len()..].starts_with(|c: char| c.is_ascii_digit() || c == '.')
        })
        .filter(|&i| !alpha_start || !hay[..i].ends_with(|c: char| c.is_ascii_alphabetic()))
        .collect()
}

/// Next occurrence of `pat` from char `from` (see `word_hits`), as a char range.
fn find_ci(s: &str, pat: &str, from: usize) -> Option<(usize, usize)> {
    let start = char_to_byte(s, from);
    let b = word_hits(s, pat).into_iter().find(|&b| b >= start)?;
    let a = byte_to_char(s, b);
    Some((a, a + pat.chars().count()))
}

/// Previous occurrence of `pat` starting before char `before`, as a char range.
fn rfind_ci(s: &str, pat: &str, before: usize) -> Option<(usize, usize)> {
    let end = char_to_byte(s, before);
    let b = word_hits(s, pat).into_iter().rev().find(|&b| b < end)?;
    let a = byte_to_char(s, b);
    Some((a, a + pat.chars().count()))
}

/// Line of the next (`down`) or previous occurrence of `pat` after / before line `from`,
/// wrapping around (#54, MEMORY).
fn find_line(lines: &[String], pat: &str, from: usize, down: bool) -> Option<usize> {
    let n = lines.len();
    if pat.is_empty() || n == 0 {
        return None;
    }
    (1..=n)
        .map(|k| {
            if down {
                (from + k) % n
            } else {
                (from + n * 2 - k) % n
            }
        })
        .find(|&i| !word_hits(&lines[i], pat).is_empty())
}

fn replace_all_ci(s: &str, pat: &str, repl: &str) -> (String, usize) {
    let hits = word_hits(s, pat);
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    for &i in &hits {
        out.push_str(&s[last..i]);
        out.push_str(repl);
        last = i + pat.len();
    }
    out.push_str(&s[last..]);
    (out, hits.len())
}

enum ConfirmAct {
    /// Save the machine settings, then close the software.
    Close,
    Start,
    /// Start this checked MDI program: clean lines, text for the history (travel exceeded, #72)
    StartMdi(Vec<String>, String),
    /// Replace the MDI program with this VPS block (title, lines), #72
    MdiReplace(String, Vec<String>),
    /// Discard the EDIT changes, then: new program
    EditNew,
    /// ... or open this file in EDIT
    EditOpen(PathBuf),
    /// Replace an existing file (SAVE AS)
    Overwrite(PathBuf),
    /// A message to read.
    Nothing,
    /// VPS plan: empty it, open this one, replace this file, write its program (name, text)
    PlanNew,
    PlanOpen(PathBuf),
    PlanSave(PathBuf),
    PlanOut(String, String),
    /// Copy this file into LIST PROG, replacing the one with the same name
    Import(PathBuf),
    /// Delete this program from LIST PROG
    Delete(PathBuf),
    /// Delete the programs ticked in LIST PROG (#29)
    DeleteMany(Vec<PathBuf>),
    Restart {
        start: usize,
        pre: Vec<String>,
        tool: u32,
    },
    /// GO TO lines (G53, mm) that need a confirmation (Z down).
    Goto(Vec<String>),
    /// Install the latest version and restart.
    Update,
    /// G28.1 / G30.1: the current machine position becomes G28 / G30 (28 or 30).
    SetHomePos(u32),
    /// Return from an operator pause (these lines), then resume the program.
    PauseReturn(Vec<String>),
    /// First jog in a FEED HOLD: empties the controller, the spindle / coolant restart (#76).
    HoldJog,
    /// Plasma: resume a cut, the torch lights again on the spot.
    TorchResume,
    /// FEED HOLD + JOG: preamble (return + rest of the cut block), then the program from `start`.
    HoldReturn {
        start: usize,
        pre: Vec<String>,
        tool: u32,
    },
    ResetCounter(Counter),
    ClearHistory,
    /// RUN of custom macro M1xx (#19).
    RunMacro(u32),
    /// DELETE of custom macro M1xx (#19).
    DeleteMacro(u32),
    /// Machine warm-up (WARM-UP macro): CONFIRM = run it, SKIP = noted (not asked again), CANCEL = nothing;
    /// the program never starts by itself: CYCLE START again (#42).
    Warmup,
    /// M6 to a worn tool: OK = go on, cancel = stop the program.
    WornTool {
        tool: u32,
        line: usize,
    },
    /// M6 to a tool that is not in the TOOL table: OK = go on without a length (G49),
    /// cancel = stop the program.
    MissingTool {
        tool: u32,
        line: usize,
    },
    /// Tool change with moves in machine coordinates, homing disabled ($22=0): OK = go on,
    /// cancel = nothing moves (program stopped if it asked for the M6).
    ToolChangeNoHome {
        tool: u32,
        from_file: bool,
        inch: Option<bool>,
    },
    /// First change of the session by the automatic changer (#15).
    AtcFirst {
        tool: u32,
        from_file: bool,
        inch: Option<bool>,
    },
    /// RESET of the wear of a tool (new cutter).
    ResetWear(u32),
    /// FluidNC: these $/path=value lines, then the config is read again.
    YamlApply(Vec<String>),
    /// FluidNC: $CD=file.
    YamlSave(String),
}

/// Operator pause at the end of a block: jog allowed, automatic return on CYCLE START.
struct OpPause {
    /// First source line not sent (the program goes on from there).
    next: usize,
    /// Machine position where the program stopped (first Idle report after the pause).
    at: Option<[f64; 3]>,
    /// A, B, C (machine, degrees) at the same moment.
    at_rot: [f64; 3],
    /// Controller modal state at the pause ($G).
    gc: Option<Vec<String>>,
    /// The position is no longer reliable (alarm, homing): no automatic return.
    unreliable: Option<String>,
    /// Return routine running.
    returning: bool,
    /// FEED HOLD + JOG: the controller buffer was emptied (reset), the program goes on
    /// with a new start after the cut block.
    hold: Option<HoldCut>,
}

/// Block cut by a FEED HOLD followed by a jog.
struct HoldCut {
    /// Source line of the cut block.
    line: usize,
    /// Rest of that block from the stop point (`gcode::hold_rest`).
    rest: String,
    /// Stop point, work coordinates (mm, DRY RUN Z included).
    stop_w: [f64; 3],
}

/// Lines that may not be sent during an operator pause (the return would not
/// bring the program back to the same state): offsets, G92, tool length, tool change.
fn pause_forbidden(line: &str) -> Option<String> {
    let c = gcode::clean_line(line);
    if c.starts_with('$') {
        return None; // $J jog, $# / $G queries, $X
    }
    for (k, v) in gcode::words(&c) {
        let g = (v * 10.0).round() as i32;
        let why = match (k, g) {
            ('G', 100) => Some(t!("G10 change un offset", "G10 changes an offset")),
            ('G', 920..=923) => Some(t!("G92 change l'origine", "G92 changes the origin")),
            ('G', 430..=439 | 490) => Some(t!(
                "la longueur d'outil (TLO) ne doit pas changer",
                "the tool length (TLO) must not change"
            )),
            ('M', 60) | ('T', _) => Some(t!("pas de changement d'outil", "no tool change")),
            _ => None,
        };
        if let Some(w) = why {
            return Some(t!(
                "PAUSE : « {} » bloqué, {w}",
                "PAUSE: “{}” blocked, {w}",
                line.trim()
            ));
        }
    }
    None
}

/// Settings of the return from a pause.
struct PauseReturn {
    clear: f64,
    slow: f64,
    dwell: f64,
    /// Highest machine Z allowed (top of the travel).
    z_max: f64,
}

/// Machine Z of the way back to a pause point: above it by `clear`, limited to the top of
/// the travel, never under the tool or the pause point. Holds without homing (positions
/// compared with each other), but the limit can then remove the clearance.
fn return_z(at: f64, cur: f64, clear: f64, z_max: f64) -> f64 {
    cur.max(at + clear).min(z_max.max(at).max(cur))
}

/// Return from an operator pause (machine mm), in this order:
/// 1. Z up to the safe height (highest of the current Z and pause Z + clearance),
/// 2. rapid XY to the pause point, never below the pause Z,
/// 3. spindle and coolant as at the pause, dwell for the spindle to spin up,
/// 4. rapid Z down to the clearance, slow feed to the exact point,
/// 5. full modal state of the program restored (G91 included), F of the program.
fn pause_return_lines(
    at: [f64; 3],
    cur: [f64; 3],
    gc: &[String],
    feed_raw: f64,
    r: &PauseReturn,
) -> Vec<String> {
    let has = |w: &str| gc.iter().any(|x| x == w);
    let mut v = vec!["G94G21".to_string()];
    let zc = at[2] + r.clear;
    let zs = return_z(at[2], cur[2], r.clear, r.z_max);
    v.push(format!("G53G0Z{zs:.3}"));
    v.push(format!("G53G0X{:.3}Y{:.3}", at[0], at[1]));
    let s = gc
        .iter()
        .find_map(|w| w.strip_prefix('S').and_then(|x| x.parse::<f64>().ok()))
        .unwrap_or(0.0);
    if has("M3") || has("M4") {
        v.push(format!("S{s:.0}{}", if has("M4") { "M4" } else { "M3" }));
        if r.dwell > 0.0 {
            v.push(format!("G4P{:.1}", r.dwell));
        }
    } else {
        v.push("M5".into());
    }
    match (has("M7"), has("M8")) {
        (false, false) => v.push("M9".into()),
        (m, f) => {
            if m {
                v.push("M7".into());
            }
            if f {
                v.push("M8".into());
            }
        }
    }
    if zs > zc + 1e-6 {
        v.push(format!("G53G0Z{zc:.3}"));
    }
    v.push(format!("G53G1Z{:.3}F{:.0}", at[2], r.slow));
    // modal state of the program: motion, plane, units, distance, feed mode, work offset
    let keep = |w: &str| {
        matches!(
            w,
            "G0" | "G1"
                | "G2"
                | "G3"
                | "G80"
                | "G17"
                | "G18"
                | "G19"
                | "G20"
                | "G21"
                | "G90"
                | "G91"
                | "G93"
                | "G94"
        ) || (w.starts_with("G5") && w != "G53")
    };
    let mut m: String = gc.iter().filter(|w| keep(w)).map(String::as_str).collect();
    if feed_raw > 0.0 && !has("G93") {
        m += &format!("F{}", gcode_num(feed_raw));
    }
    if !m.is_empty() {
        v.push(m);
    }
    v
}

fn gcode_num(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// SET G28 / SET G30: allowed or not, and why.
#[derive(Debug, PartialEq)]
enum HomeSet {
    Ok,
    /// Allowed with a warning (homing disabled, $22=0).
    Warn(String),
    Blocked(String),
}

/// Same rule for both buttons: machine Idle, homing done since the connection
/// (GRBL already refuses most commands without homing when $22=1; this is the
/// safety net). Homing disabled ($22=0): a warning instead of a block.
fn home_set_rule(
    connected: bool,
    streaming: bool,
    state: &str,
    homed: bool,
    s22: Option<f64>,
) -> HomeSet {
    if !connected {
        return HomeSet::Blocked(t!("Non connecté", "Not connected"));
    }
    if streaming || state != "Idle" {
        return HomeSet::Blocked(t!(
            "Machine pas en Idle ({state})",
            "Machine not Idle ({state})"
        ));
    }
    home_rule(homed, s22)
}

/// Is the machine position (G53) known? Without homing, its zero is where the axes were
/// at power-up: `G53 G0 Z-2` can go down instead of up.
fn home_rule(homed: bool, s22: Option<f64>) -> HomeSet {
    if s22 == Some(0.0) {
        return HomeSet::Warn(t!(
            "Homing désactivé ($22=0) : la position machine n'est pas une référence fiable",
            "Homing disabled ($22=0): the machine position is not a reliable reference"
        ));
    }
    if !homed {
        return HomeSet::Blocked(t!(
            "Faire le homing d'abord (pas de homing depuis la connexion)",
            "Home the machine first (no homing since the connection)"
        ));
    }
    HomeSet::Ok
}

/// #69: dialogs that answer Enter / Escape.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Dlg {
    Confirm,
    DryRun,
    Import,
    Port,
    Update,
    WhatsNew,
    /// FRAISEUSE / PLASMA / TOUR, at the first connection (#40)
    Machine,
}

struct Confirm {
    title: String,
    text: String,
    action: ConfirmAct,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Counter {
    Batch,
    Prog,
    Total,
}

enum UiAct {
    /// Changer: tool really in the spindle; pocket full or empty.
    AtcTell(u32),
    AtcPocket(u32),
    Connect,
    Disconnect,
    CycleStart,
    Reset,
    ToggleSB,
    ToggleOpt,
    ToggleBD,
    OpenBrowser(BrowseFor),
    /// Drawing chosen for the VPS IMPORT template (#30).
    DrawingFile(PathBuf),
    /// File chosen for the REPORT window.
    AttachFile(PathBuf),
    /// GO TO (JOG page): G53 lines in mm.
    Goto(Vec<String>),
    /// RAPIDS 5 % on (feed mm/min) or off.
    SlowRapid(Option<f64>),
    /// Check GitHub for a newer version.
    CheckUpdate,
    /// Confirm, then install the newer version.
    AskUpdate,
    OpenFile(PathBuf),
    EditNew,
    EditOpen(PathBuf),
    EditSave,
    SaveAsPath(PathBuf),
    /// VPS program: text to MDI, or (name, text) to MEMORY
    /// Clears alarms and rewinds the program to line 1 (no motor reset)
    Rewind,
    /// VPS program saved in the machine folder (name, text), then shown in LIST PROG.
    /// ADD TO PLAN / UPDATE of the VPS toolpath shown
    PlanPut,
    PlanFile(PathBuf),
    PlanSaveAs(PathBuf),
    /// Setup sheet of the plan (PDF)
    PlanSheet,
    VpsToListProg(String, String),
    GotoListProg,
    /// Unit changed in SETTING: send G20 / G21 as soon as possible.
    SyncUnits,
    /// VPS toolpath into the EDIT program: (title, lines, before M30 otherwise at the cursor).
    /// PAUSE (end of block): jog allowed, automatic return on CYCLE START.
    /// Button removed from the bottom bar (#37); to be merged into FEED HOLD later.
    #[allow(dead_code)]
    OpPause,
    /// FluidNC: send the editor changes / write the config file (after a confirmation).
    AskYamlApply,
    AskYamlSave,
    /// SET G28 / G30 HERE: confirmation with the machine position.
    AskSetHome(u32),
    /// VPS toolpath into the program: where (None = EDIT cursor line).
    /// DRY RUN with this Z offset (mm) (#31).
    DryRun(f64),
    /// VPS toolpath to place in EDIT or MDI (title, lines): ENTER accepts (#34).
    VpsPlace(PlaceIn, String, Vec<String>),
    /// Move the block being placed by n lines.
    PlaceMove(i64),
    /// Put the block being placed before this line.
    PlaceAt(usize),
    PlaceAccept,
    PlaceCancel,
    ImportFile(PathBuf),
    ExportBrowser(PathBuf),
    ExportHere(PathBuf, PathBuf),
    Reload,
    PrepareRestart,
    Confirm(bool),
    Mm(String),
    ToolChange(u32),
    NextTool,
    Measure(usize),
    AddTool,
    RemoveTool(usize),
    /// Diameter or Ø wear changed: G41 / G42 computed again (#32).
    ToolsChanged,
    RunProbe,
    AbortRoutine,
    ReadEnvelope,
    TakeTc,
    Jog(usize, f64),
    ResetZref,
    /// RESET of the wear of a tool (after a confirmation).
    AskResetWear(u32),
    /// RESET of a counter (after a confirmation): batch, this program, or total.
    ResetParts(Counter),
    ClearHistory,
    ExportHistory,
    /// Maintenance reminder done: counter from now, noted in the history.
    MaintDone(usize),
    /// Warm-up proposal: skip it (noted); CYCLE START again starts the program.
    WarmupSkip,
    WriteGrbl,
    Close,
    Fullscreen,
    Mach3File(PathBuf),
    Mach3Save,
    Mach3Export,
    RevertGrbl,
    ExportGrbl,
    /// Software parameters: export to a file, choose a file to import, apply the import.
    ExportParams,
    ImportParams,
    ParamsFile(PathBuf),
    ApplyImport,
    /// Opens EDIT at this line of the MEMORY program (compatibility problem).
    GotoProblem(usize),
    /// EDIT: comments out the line under the cursor.
    CommentLine,
    /// EDIT: shows the expansion of the line under the cursor (nothing is sent).
    ViewEmulation,
}

/// Info about the current block for the MEM screen (recomputed when the line changes).
struct MemInfo {
    feed_mm: f64,
    s: f64,
    spindle: i32,
    tool: u32,
    next_tool: Option<u32>,
}

/// MDI program and its run tracking, kept apart from MEMORY's: swapped in with
/// `in_mdi` to reuse the PROGRAM CHECK view and the tracking (#72).
#[derive(Default)]
struct MdiRun {
    prog: Option<Prog>,
    exec_line: Option<usize>,
    exec_seg: usize,
    sent: usize,
    acked: usize,
    track_prev: [f64; 3],
    mem_cache: Option<(usize, MemInfo)>,
    restart_line: usize,
}

#[derive(Default)]
struct Acts {
    cmds: Vec<Cmd>,
    ui: Vec<UiAct>,
}

// ---------------------------------------------------------------------------
// Application
// ---------------------------------------------------------------------------

pub struct App {
    ports: Vec<String>,
    /// OPERATOR position: machine position where it reads 0 (mm), set on the JOG page.
    /// OPERATOR zero of X Y Z A B C (machine position where OPERATOR reads 0).
    op_zero: [f64; 6],
    /// Homing done since the connection (machine position known): GO TO allowed.
    homed: bool,
    homing_sent: bool,
    /// Last alarm keeps the position (#65): the Alarm state doesn't drop `homed`.
    alarm_kept: bool,
    /// RESET sent by us: the next greeting is not a board restart.
    reset_sent: bool,
    /// RAPIDS 5 % active (software).
    rapid5: bool,
    /// Boards detected on USB (port path) and their names.
    boards: Vec<(String, String)>,
    /// Simulators and network shown in the port list (always when no board is plugged in).
    show_more: bool,
    /// The port was chosen by hand this session: no automatic choice anymore.
    port_user_pick: bool,
    ports_t: Instant,
    port: String,
    baud: u32,
    tx: Option<Sender<Cmd>>,
    rx: Option<Receiver<Event>>,
    conn_name: String,

    st: Status,
    modal: Modal,
    offsets: HashMap<String, [f64; 3]>,
    /// A, B, C of the same offsets (degrees).
    rot_offsets: HashMap<String, [f64; 3]>,
    tlo: f64,
    last_prb: Option<([f64; 3], bool)>,
    grbl: BTreeMap<u32, f64>,
    grbl_edit: BTreeMap<u32, f64>,
    /// FluidNC: config read from the board ($CD), text of the editor, values being
    /// changed in the tree, editor or tree view, config file name, editor check.
    yaml: Vec<crate::core::yaml::Entry>,
    yaml_raw: String,
    yaml_text: String,
    yaml_edit: HashMap<String, String>,
    yaml_editor: bool,
    yaml_file: String,
    yaml_note: Option<String>,
    alarm: Option<u32>,

    console: VecDeque<String>,
    mdi: String,
    /// MDI programs already run (most recent last).
    mdi_hist: Vec<String>,
    /// An MDI program is being sent (instead of MEMORY).
    mdi_running: bool,
    /// Overrides (%) and coolant shown right after a click, while waiting for
    /// the controller report ("Ov:" / "A:" only come once every 10 reports).
    ov_guess: Option<([u32; 3], Instant)>,
    /// The startup screen (logo + Connect) has been left.
    splash_done: bool,
    /// Error that ended the connection (port, unsupported board...), shown on the
    /// startup screen; until then, the last error and when it came.
    conn_error: Option<String>,
    /// The board stopped answering: state and position shown are old.
    silent: bool,
    last_error: Option<(String, Instant)>,
    /// POWER UP screen passed: homing done ($H) or machine unlocked ($X).
    powered_up: bool,
    /// GRBL answered (greeting + $I): commands will no longer be lost when the board restarts.
    grbl_ready: bool,
    /// Capture mode: nothing is written to disk (settings, shop data, history).
    pub dry: bool,
    /// Touch targets of this frame (layout checks, capture mode).
    pub probes: Vec<Probe>,
    /// Page area of this frame (between the bars).
    pub page_rect: Rect,
    /// Width drawn past the room of the page (points), checked by the layout tests (#112).
    page_over: f32,
    /// Remote screen (#115): the server when it is on, and what it shares with the link.
    #[cfg(not(target_arch = "wasm32"))]
    remote: Option<crate::remote::Server>,
    #[cfg(not(target_arch = "wasm32"))]
    remote_sh: std::sync::Arc<crate::remote::Shared>,
    /// The actions being applied come from the remote.
    #[cfg(not(target_arch = "wasm32"))]
    remote_acts: bool,
    /// G20 / G21 to send as soon as the machine is idle (MM / INCH button, connection).
    units_pending: bool,
    /// Display unit last applied to the pages that keep their own (VPS) (#22).
    units_seen: bool,
    /// Recompute the estimated time (controller kinematics received or changed).
    reanalyze: bool,
    /// REPORT window (GitHub issues, no local list).
    report: ReportForm,
    /// Updates from GitHub.
    upd: UpdateState,
    /// Serial port refused by Linux (window), and whether AUTORISER already worked.
    port_access: Option<PortAccess>,
    /// What to check after the import of a Mach3 profile.
    mach3_notes: Vec<String>,
    /// Mach3 page asked for without choosing the board as port, and its tab.
    mach3_open: bool,
    mach3_tab: usize,
    /// GRBL parameters: the motors instead of the $$ list.
    grbl_motors: bool,
    diag: diag::Diag,
    /// Motors: axis shown, length of the test move.
    motor: u32,
    motor_dist: f64,
    /// Progressive ramp put back when S-CURVE is chosen again (ms).
    motor_ramp: f64,
    /// Full screen of the last time put back.
    window_ready: bool,
    /// Closing asked: waits for the board to take its settings.
    closing: Option<Instant>,
    /// Said that something would be lost: the next closing, soon after, goes through.
    close_warned: Option<Instant>,
    /// Mach3 setup page already proposed since the connection.
    setup_shown: bool,
    closed: bool,
    /// Mach3 USB board: its settings file, the values it had when last read, and those
    /// of the page.
    mach3_file: PathBuf,
    mach3_base: BTreeMap<u32, f64>,
    mach3_edit: BTreeMap<u32, f64>,
    /// Last reading of the file: when, and whether the machine is set up.
    mach3_read: Option<(Instant, Result<bool, String>)>,
    port_granted: bool,
    /// M6 macro: text being edited and saved version (None = default macro).
    /// Setting descriptions provided by a grblHAL board ($ES / $EG).
    hal_settings: BTreeMap<u32, protocol::HalSetting>,
    hal_groups: BTreeMap<u32, String>,
    /// Text macros: id → (text being edited, saved version; None = default).
    macros: BTreeMap<&'static str, (String, Option<String>)>,
    macro_sel: MacroSel,
    /// Custom macros M100-M199 as saved (#19), and the one being edited.
    umacros: BTreeMap<u32, UserMacro>,
    udraft: Option<MacroDraft>,
    calib: Calib,
    /// What the connected controller can do (reply to $I).
    caps: Capabilities,
    /// Lines of the MEMORY program this controller cannot run: CYCLE START blocked.
    problems: Vec<Problem>,
    /// MEMORY program: runs, but the operator should know before starting (G80 added before a G47).
    warnings: Vec<Problem>,
    /// Same problems for the EDIT text (lines highlighted in red).
    edit_problems: Vec<Problem>,
    edit_checked: Option<(u64, u64)>,
    /// EDIT revision that MEMORY holds (EDIT and MEMORY are one program).
    mem_rev: u64,
    /// Changes on every new check of MEMORY (connection, loading).
    caps_gen: u64,
    /// Last finished position (source line, sub-line) of the program.
    sub_at: Option<Pos>,
    /// EDIT: expansion shown by VIEW EMULATION.
    emu_view: Option<(usize, Result<Expansion, Problem>)>,
    /// Impossible line met while machining (safety net).
    fault: Option<String>,
    /// Program stopped by a FEED HOLD on an error (link::HELD): its next lines are
    /// still in the controller buffer, CYCLE START must not run them (RESET first).
    held_stop: bool,
    /// Number of steps of the current routine (SUB-PROGRAM panel).
    routine_total: usize,
    /// (line, caps_gen, expansion) of the current line, for the SUB-PROGRAM panel.
    sub_cache: Option<(usize, u64, Option<Expansion>)>,
    /// Serial number at CYCLE START: the sub-line panel replays the program from it.
    run_serial: u32,
    /// Translator advanced up to a line (next line, caps_gen): avoids replaying
    /// the whole program on every line for the SUB-PROGRAM panel.
    sub_tr: Option<(usize, u64, Translator)>,
    cool_guess: Option<((bool, bool), Instant)>,
    mdi_lines: Vec<String>,
    /// History of alarms, errors, stops... (historique.csv), and its filter / selection.
    history: Vec<crate::shop::HistEntry>,
    hist_dirty: bool,
    hist_filter: Option<&'static str>,
    hist_old_first: bool,
    hist_sel: Option<usize>,
    /// Maintenance banner closed by the operator (shown again after the next program).
    maint_hidden: bool,
    /// Machine warm-up running: start and the total of its dwells (s); skipped this session.
    warmup: Option<(Instant, f64)>,
    warmup_skipped: bool,
    /// LATER on the machine type question (#40).
    machine_later: bool,
    /// Plasma: torch switched off by the hold (or the door) in the middle of a cut.
    torch_cut: bool,
    /// Boards already seen (#40).
    machines: config::Machines,

    prog: Option<Prog>,
    edit: Editor,
    lp: listprog::ListProg,
    /// HELP window (#11).
    help: help_win::HelpWin,
    streaming: bool,
    paused: bool,
    sent: usize,
    acked: usize,
    follow: bool,
    restart_line: usize,
    /// MEMORY search (#54): code typed, line to scroll to.
    mem_find: String,
    mem_scroll: Option<usize>,
    /// The last MEMORY search found nothing.
    mem_miss: bool,
    cycle_t: Option<Instant>,
    last_cycle: Option<Duration>,

    sb: bool,
    opt: bool,
    bd: bool,

    screen: Screen,
    mach_sub: MachSub,
    vps_tab: VpsTab,
    plan: plan_page::PlanUi,
    /// Material picked in the cutting data (index in cutting::MATERIALS).
    vps_mat: Option<usize>,
    /// Shortcut being set (action, slot 0 or 1).
    key_capture: Option<(keys::Action, usize)>,
    /// Chosen template (index in vps_tpls), one editable template per type.
    vps_kind: usize,
    vps_tpls: Vec<Template>,
    vps_c: vps::Common,
    vps_cache: Option<(String, Result<vps::Generated, String>, Option<Analysis>)>,
    vps_gfx: Gfx,
    /// VPS (#57): the big box shows the sketch (true) or the toolpath preview.
    vps_show_sketch: bool,
    /// VPS (#59): common parameter whose sketch is shown (its name touched).
    vps_param: Option<vps_page::Param>,
    /// VPS IMPORT (#60): contour groups unfolded, in the order of the roles.
    vps_groups_open: [bool; 5],
    /// VPS IMPORT (#60): tabs typed for a whole group.
    vps_group_tabs: [u32; 5],
    /// VPS (#57): width of the form rows, per template (measured).
    vps_form_w: HashMap<usize, f32>,
    /// Drawing of the IMPORT template (#30), its load count (cache key) and the last read error.
    vps_drawing: Option<crate::drawing::Imported>,
    vps_drawing_rev: u64,
    vps_import_err: Option<String>,
    step_idx: usize,
    h_axis: usize,
    h_acc: f32,
    h_rot: f32,
    /// Operator pause (end of block) and pause asked but not reached yet.
    op_pause: Option<OpPause>,
    thread: lathe::ThreadForm,
    drill: lathe::DrillForm,
    /// VPS page of a lathe: DRILLING chosen, THREADING otherwise.
    drilling: bool,
    /// Measure of a lathe tool: diameter touched, Z of the face touched (mm).
    turn_touch: [f64; 2],
    /// Automatic changer (#15): M6 running, area checked once by the operator, ATC page.
    atc_run: Option<atc::AtcRun>,
    atc_seen: bool,
    atc_page: bool,
    pause_asked: bool,
    /// FEED HOLD + JOG: reset sent to empty the controller buffer, its end of program
    /// and its restart are not a stop of the program.
    hold_reset: bool,
    /// Overrides (feed, rapids, spindle) before that reset, given back after it.
    hold_ov: [u32; 3],
    /// Jog refused in this FEED HOLD (said once).
    hold_refused: bool,
    /// Lines refused by `send` during a pause (logged at the next frame).
    refused: std::cell::RefCell<Vec<String>>,
    /// Handwheel turned recently: (page, axis) at that time, and when.
    wheel_live: Option<(Screen, usize, Instant)>,
    h_angle: f32,
    continuous: bool,
    gfx: Gfx,
    mem_gfx: Gfx,
    mdi_gfx: Gfx,
    mem_view: MemView,
    mdi_graphics: bool,
    /// MDI program toolpath (analyzed text, analysis)
    mdi_an: Option<(String, Analysis)>,
    /// MDI program and its tracking (swapped with MEMORY's by `in_mdi`, #72)
    mdi_run: MdiRun,
    /// true while `in_mdi` has swapped the MDI program in
    mdi_view: bool,
    /// MDI screen shows the PROGRAM CHECK view (#72)
    mdi_check: bool,
    jog_held: Option<(usize, f64)>,
    /// Rotary axis of the jog pad (3 = A) at 5-6 axes.
    rot_sel: usize,
    /// Jog refused (rotary software stop), shown on the JOG card for a few seconds.
    jog_note: Option<(String, Instant)>,
    /// Something refused or failed (#20): message of the top zone, until RESET or its button.
    start_note: Option<(String, Instant)>,
    report_note: Option<ReportNote>,
    /// Release notes of this version, shown once at its first start (#50).
    whats_new: Option<String>,
    /// Firmware [MSG:…] lines still to read (newest last, at most 5), cleared by RESET (#36).
    fw_msgs: Vec<String>,
    /// MESSAGES window open, and where the zone is (the window opens under it).
    notes_open: bool,
    notes_rect: Rect,
    /// VPS toolpath being placed in EDIT / MDI (#34).
    placing: Option<Placing>,
    /// DRY RUN running: Z offset above the work zero (mm) (#31).
    dry_run: Option<f64>,
    /// DRY RUN asked, waiting for the start checks (travel confirmation...).
    pending_dry: Option<f64>,
    /// DRY RUN stopped by the warm-up window: the next CYCLE START runs it again (#61).
    warm_dry: Option<f64>,
    /// DRY RUN window open: offset being typed (display unit).
    dry_ask: Option<f64>,
    /// The rotary axes have their own row under the jog pad (this frame).
    jog_rot_row: bool,

    // Tracking of the block actually running (from the tool position)
    exec_seg: usize,
    exec_line: Option<usize>,
    track_prev: [f64; 3],
    mem_cache: Option<(usize, MemInfo)>,

    wcs_edit: [[f64; 3]; 9],
    wcs_rot_edit: [[f64; 3]; 9],
    wcs_rot_dirty: [bool; 9],
    /// Axes of the ZERO buttons of the work offsets: 0..6 one axis, 6 = X Y Z, 7 = all.
    wcs_zero_sel: usize,
    wcs_dirty: [bool; 9],

    tools: Vec<Tool>,
    settings: Settings,
    saved: String,
    last_save: Instant,
    /// Shop data (counters, timers...), time of the last timer tick, unsaved change, last save.
    shop: crate::shop::Shop,
    shop_t: Instant,
    shop_dirty: bool,
    shop_saved: Instant,

    routine: Option<Routine>,
    sync_id: u64,
    need_tlo: bool,
    probe_kind: ProbeKind,
    browser: Option<Browser>,
    /// Parameter file read, waiting for the operator's choices (IMPORT).
    import_plan: Option<ImportPlan>,
    confirm: Option<Confirm>,
    /// #69: Enter (true) / Escape (false) for this dialog, this frame only.
    dlg_key: Option<(Dlg, bool)>,
    /// #69: dialog on top when the windows were last drawn (kind, title).
    dlg_seen: Option<(Dlg, String)>,
    last_offsets_req: Instant,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        style_ctx(&cc.egui_ctx);
        let (settings, tools, lost) = config::load();
        // test files (G-code, DXF, SVG), also brought by each update
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(e) = crate::exemples::install(std::path::Path::new(&settings.prog_dir)) {
            eprintln!("exemples : {e}");
        }
        let mut app = Self::build(settings, tools);
        if lost {
            let m = t!(
                "⚠ Table d'outils illisible : table par défaut chargée. L'ancienne est gardée dans {} : vérifie les longueurs H avant d'usiner.",
                "⚠ Tool table unreadable: default table loaded. The old one is kept in {}: check the H lengths before machining.",
                config::dir().join(config::UNREADABLE_TOOLS).display()
            );
            app.log(m.clone());
            app.hist("SYSTÈME", 0, m.clone());
            app.report_note = Some(ReportNote {
                text: m,
                url: String::new(),
            });
        }
        app
    }

    /// The application without its window (the tests build it with default settings).
    fn build(settings: config::Settings, tools: Vec<config::Tool>) -> Self {
        crate::i18n::set_english(settings.english);
        let saved = config::snapshot(&settings, &tools);
        let mut app = Self {
            ports: vec![],
            op_zero: [0.0; 6],
            homed: false,
            homing_sent: false,
            alarm_kept: false,
            reset_sent: false,
            rapid5: false,
            boards: vec![],
            show_more: false,
            port_user_pick: false,
            ports_t: Instant::now(),
            port: String::new(),
            baud: 115200,
            tx: None,
            rx: None,
            conn_name: String::new(),
            st: Status::default(),
            modal: Modal::default(),
            offsets: HashMap::new(),
            rot_offsets: HashMap::new(),
            tlo: 0.0,
            last_prb: None,
            grbl: BTreeMap::new(),
            grbl_edit: BTreeMap::new(),
            yaml: vec![],
            yaml_raw: String::new(),
            yaml_text: String::new(),
            yaml_edit: HashMap::new(),
            yaml_editor: false,
            yaml_file: "config.yaml".into(),
            yaml_note: None,
            alarm: None,
            console: VecDeque::new(),
            mdi: String::new(),
            mdi_hist: vec![],
            mdi_running: false,
            ov_guess: None,
            splash_done: false,
            conn_error: None,
            silent: false,
            last_error: None,
            powered_up: false,
            grbl_ready: false,
            dry: false,
            probes: Vec::new(),
            page_rect: Rect::NOTHING,
            page_over: 0.0,
            #[cfg(not(target_arch = "wasm32"))]
            remote: None,
            #[cfg(not(target_arch = "wasm32"))]
            remote_sh: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            remote_acts: false,
            units_pending: false,
            units_seen: false,
            reanalyze: false,
            report: ReportForm::default(),
            upd: UpdateState::default(),
            port_access: None,
            mach3_notes: Vec::new(),
            mach3_open: false,
            mach3_tab: 0,
            grbl_motors: false,
            diag: Default::default(),
            motor: 0,
            motor_dist: 100.0,
            motor_ramp: 150.0,
            window_ready: false,
            closing: None,
            close_warned: None,
            setup_shown: false,
            closed: false,
            // the tests never see the machine of the user
            mach3_file: if cfg!(test) {
                std::env::temp_dir()
                    .join("vnc-aucune")
                    .join(config::MACHINE_FILE)
            } else {
                config::dir().join(config::MACHINE_FILE)
            },
            mach3_base: BTreeMap::new(),
            mach3_edit: BTreeMap::new(),
            mach3_read: None,
            port_granted: false,
            hal_settings: BTreeMap::new(),
            hal_groups: BTreeMap::new(),
            macros: EDIT_MACROS
                .iter()
                .map(|(id, _, d)| {
                    let saved = config::load_macro(id);
                    (*id, (saved.clone().unwrap_or_else(d), saved))
                })
                .collect(),
            macro_sel: MacroSel::Edit("m6"),
            // the tests never read the operator's macros (and the set is global)
            umacros: if cfg!(test) {
                BTreeMap::new()
            } else {
                config::load_user_macros()
            },
            udraft: None,
            calib: Calib::default(),
            caps: Capabilities::default(),
            problems: vec![],
            warnings: vec![],
            edit_problems: vec![],
            edit_checked: None,
            mem_rev: 0,
            caps_gen: 0,
            sub_at: None,
            emu_view: None,
            fault: None,
            held_stop: false,
            routine_total: 0,
            sub_cache: None,
            run_serial: 0,
            sub_tr: None,
            cool_guess: None,
            mdi_lines: vec![],
            history: vec![],
            hist_dirty: false,
            hist_filter: None,
            hist_old_first: false,
            hist_sel: None,
            maint_hidden: false,
            warmup: None,
            warmup_skipped: false,
            machine_later: false,
            torch_cut: false,
            machines: config::Machines::new(),
            prog: None,
            edit: Editor::new(),
            lp: listprog::ListProg::new(),
            help: help_win::HelpWin::new(),
            streaming: false,
            paused: false,
            sent: 0,
            acked: 0,
            follow: true,
            restart_line: 0,
            mem_find: String::new(),
            mem_scroll: None,
            mem_miss: false,
            cycle_t: None,
            last_cycle: None,
            sb: false,
            opt: false,
            bd: false,
            screen: Screen::Memory,
            mach_sub: MachSub::Current,
            vps_tab: VpsTab::Probe,
            plan: Default::default(),
            vps_mat: None,
            key_capture: None,
            vps_kind: 1,
            vps_tpls: Template::defaults(),
            vps_c: vps::Common::default(),
            vps_cache: None,
            // VPS: framed on the part (MACHINE shows the whole travel)
            vps_show_sketch: false,
            vps_param: None,
            vps_groups_open: [false; 5],
            vps_group_tabs: [4; 5],
            vps_form_w: HashMap::new(),
            vps_gfx: Gfx {
                yaw: 0.0,
                pitch: 90f32.to_radians(),
                zoom: 1.0,
                pan: Vec2::ZERO,
                part: true,
                flat: false,
                side: false,
            },
            vps_drawing: None,
            vps_drawing_rev: 0,
            vps_import_err: None,
            step_idx: 2,
            h_axis: 0,
            h_acc: 0.0,
            h_rot: 0.0,
            wheel_live: None,
            op_pause: None,
            thread: Default::default(),
            drill: Default::default(),
            drilling: false,
            turn_touch: [0.0; 2],
            atc_run: None,
            atc_seen: false,
            atc_page: false,
            pause_asked: false,
            hold_reset: false,
            hold_ov: [100; 3],
            hold_refused: false,
            refused: Default::default(),
            h_angle: 0.0,
            continuous: false,
            gfx: Gfx {
                yaw: (-35f32).to_radians(),
                pitch: 35f32.to_radians(),
                zoom: 1.0,
                pan: Vec2::ZERO,
                part: false,
                flat: false,
                side: false,
            },
            mem_gfx: Gfx {
                yaw: (-35f32).to_radians(),
                pitch: 35f32.to_radians(),
                zoom: 1.0,
                pan: Vec2::ZERO,
                part: false,
                flat: false,
                side: false,
            },
            mdi_gfx: Gfx {
                yaw: 0.0,
                pitch: 90f32.to_radians(),
                zoom: 1.0,
                pan: Vec2::ZERO,
                part: false,
                flat: false,
                side: false,
            },
            mem_view: MemView::Program,
            mdi_graphics: false,
            mdi_an: None,
            mdi_run: MdiRun::default(),
            mdi_view: false,
            mdi_check: false,
            jog_held: None,
            rot_sel: 3,
            jog_note: None,
            start_note: None,
            report_note: None,
            whats_new: None,
            fw_msgs: Vec::new(),
            notes_open: false,
            notes_rect: Rect::NOTHING,
            placing: None,
            dry_run: None,
            pending_dry: None,
            warm_dry: None,
            dry_ask: None,
            jog_rot_row: false,
            exec_seg: 0,
            exec_line: None,
            track_prev: [0.0; 3],
            mem_cache: None,
            wcs_edit: [[0.0; 3]; 9],
            wcs_rot_edit: [[0.0; 3]; 9],
            wcs_rot_dirty: [false; 9],
            wcs_zero_sel: 6,
            wcs_dirty: [false; 9],
            tools,
            settings,
            saved,
            last_save: Instant::now(),
            shop: Default::default(),
            shop_t: Instant::now(),
            shop_dirty: false,
            shop_saved: Instant::now(),
            routine: None,
            sync_id: 0,
            need_tlo: false,
            probe_kind: ProbeKind::SurfaceZ,
            browser: None,
            import_plan: None,
            confirm: None,
            dlg_key: None,
            dlg_seen: None,
            last_offsets_req: Instant::now(),
        };
        // VPS: tool in the spindle (or the first in the table), display units
        app.vps_c.tool = if app.tools.iter().any(|t| t.num == app.settings.current_tool) {
            app.settings.current_tool
        } else {
            app.tools.first().map_or(0, |t| t.num)
        };
        app.vps_c.rpm = app.settings.rpm;
        if app.settings.inch {
            app.vps_set_inch(true);
        }
        app.units_seen = app.settings.inch;
        // started by an update: say it worked (console line shown on the startup screen too)
        if let Some(m) = update::updated_note(std::env::var(update::UPDATED_FROM).ok().as_deref()) {
            app.log(m.clone());
            app.hist("SYSTÈME", 0, m.clone());
            app.report_note = Some(ReportNote {
                text: m,
                url: String::new(),
            });
        }
        if !app.settings.port.is_empty() {
            app.port = app.settings.port.clone();
        }
        app.baud = app.settings.baud;
        if cfg!(target_arch = "wasm32") {
            // web test version: a demo program in MEMORY and the simulator selected
            app.port = SIM_PORT.to_string();
            if let Ok(g) = vps::generate(&app.vps_tpls[1], &app.vps_c) {
                app.load_text("demo-pocket.nc".into(), None, &g.lines.join("\n"));
            }
            app.log(t!(
                "[Version web : essai avec les simulateurs seulement (pas de port série, rien n'est enregistré)]",
                "[Web version: try-out with the simulators only (no serial port, nothing is saved)]"
            ));
        }
        // shop data (not in the tests: they never touch the real files)
        if !cfg!(test) && !cfg!(target_arch = "wasm32") {
            let dir = crate::shop::data_dir(&app.settings.data_dir);
            let (shop, shop_lost) = crate::shop::Shop::load(&dir);
            app.shop = shop.unwrap_or_else(|| {
                // first start: the old part counter of settings.txt is kept
                crate::shop::Shop {
                    parts: app.settings.parts,
                    ..Default::default()
                }
            });
            let (history, hist_lost) = crate::shop::hist_load(&dir);
            app.history = history;
            let lost: Vec<PathBuf> = [
                (shop_lost, crate::shop::SHOP_FILE),
                (hist_lost, crate::shop::HIST_FILE),
            ]
            .iter()
            .filter(|(lost, _)| *lost)
            .map(|(_, f)| dir.join(f))
            .collect();
            app.show_unreadable(&lost);
            app.machines = config::load_machines(&dir);
            // VPS plan left the last time
            let f = config::dir().join(plan_page::FILE);
            match config::read_lossy(&f).map(|t| vps::plan::Plan::load(&t)) {
                Some(Ok(p)) => {
                    app.plan_set(p);
                    app.plan.saved = app.plan.plan.save();
                }
                Some(Err(_)) => {
                    let _ = std::fs::rename(&f, crate::shop::unreadable_of(&f));
                    app.show_unreadable(&[f]);
                }
                None => {}
            }
            app.shop.maint_defaults(crate::shop::unix_now());
            let due = app.shop.maint_due(crate::shop::unix_now());
            if !due.is_empty() {
                app.log(t!(
                    "[Entretien dû : {}]",
                    "[Maintenance due: {}]",
                    due.join(", ")
                ));
            }
        }
        if !cfg!(test) {
            usermacro::set_global(app.umacros.clone());
        }
        app.refresh_ports();
        app.log(tr("Bienvenue. Branche la carte : elle apparaît dans la liste. CONNECT pour te connecter (MORE… : réseau et simulateurs)."));
        app
    }

    // ---- Basics ------------------------------------------------------------

    fn connected(&self) -> bool {
        self.tx.is_some()
    }

    /// Predicts the effect of an override / coolant command to show it without waiting.
    fn guess_from(&mut self, c: &Cmd) {
        let mut ov = self.st.ov;
        let bump = |v: &mut u32, d: i32| *v = (*v as i32 + d).clamp(10, 200) as u32;
        match c {
            Cmd::Realtime(b) => {
                match *b {
                    rt::FEED_100 => ov[0] = 100,
                    rt::FEED_PLUS_10 => bump(&mut ov[0], 10),
                    rt::FEED_MINUS_10 => bump(&mut ov[0], -10),
                    rt::RAPID_100 => ov[1] = 100,
                    rt::RAPID_50 => ov[1] = 50,
                    rt::RAPID_25 => ov[1] = 25,
                    rt::SPINDLE_100 => ov[2] = 100,
                    rt::SPINDLE_PLUS_10 => bump(&mut ov[2], 10),
                    rt::SPINDLE_MINUS_10 => bump(&mut ov[2], -10),
                    _ => return,
                }
                self.ov_guess = Some((ov, Instant::now()));
            }
            Cmd::Line(l) => {
                let (mut f, mut m) = (self.st.acc.contains('F'), self.st.acc.contains('M'));
                match l.trim().to_ascii_uppercase().as_str() {
                    "M8" => f = true,
                    "M7" => m = true,
                    "M9" => (f, m) = (false, false),
                    _ => return,
                }
                self.cool_guess = Some(((f, m), Instant::now()));
            }
            _ => return,
        }
        self.apply_guesses();
    }

    /// Replaces the values of the last report with the prediction, until the
    /// controller confirms it (or 3 s without confirmation).
    fn apply_guesses(&mut self) {
        let live = |t: &Instant| t.elapsed() < Duration::from_secs(3);
        if let Some((ov, t)) = self.ov_guess {
            if self.st.ov == ov || !live(&t) {
                self.ov_guess = None;
            } else {
                self.st.ov = ov;
            }
        }
        if let Some(((f, m), t)) = self.cool_guess {
            let acc = &self.st.acc;
            if (acc.contains('F'), acc.contains('M')) == (f, m) || !live(&t) {
                self.cool_guess = None;
            } else {
                let mut a: String = acc.chars().filter(|c| *c != 'F' && *c != 'M').collect();
                if f {
                    a.push('F');
                }
                if m {
                    a.push('M');
                }
                self.st.acc = a;
            }
        }
    }

    /// Sent even during a pause (the software's own lines: TLO back after a reset…).
    fn send_free(&self, c: Cmd) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(c);
        }
    }

    fn send(&self, c: Cmd) {
        // operator pause: no change of offset, G92, TLO or tool (the return routine itself may)
        if let (Some(p), Cmd::Line(l) | Cmd::Hidden(l)) = (&self.op_pause, &c) {
            if !p.returning {
                if let Some(w) = pause_forbidden(l) {
                    self.refused.borrow_mut().push(w);
                    return;
                }
            }
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(c);
        }
    }

    /// Command with values in mm: forces G21, then restores G20 if needed.
    fn send_mm(&self, s: String) {
        if self.modal.inch() {
            self.send(Cmd::Line("G21".into()));
            self.send(Cmd::Line(s));
            self.send(Cmd::Line("G20".into()));
        } else {
            self.send(Cmd::Line(s));
        }
    }

    fn send_opts(&self) {
        self.send(Cmd::SetOpts {
            sb: self.sb,
            opt: self.opt,
            bd: self.bd,
            m6_native: self.settings.m6_native,
            torch: self.settings.plasma(),
            turning: self.settings.lathe(),
        });
    }

    /// Refusal or failure: in the console, and in the top zone whatever the page.
    fn show_refusal(&mut self, m: String) {
        self.log(format!("[{m}]"));
        self.start_note = Some((m, Instant::now()));
    }

    /// Data files that could not be read at start-up: one message for all.
    fn show_unreadable(&mut self, files: &[PathBuf]) {
        let m: Vec<String> = files
            .iter()
            .map(|f| {
                t!(
                    "⚠ {} illisible : remis à zéro. L'ancien est gardé dans {}",
                    "⚠ {} unreadable: started again from zero. The old one is kept in {}",
                    f.file_name().unwrap_or_default().to_string_lossy(),
                    crate::shop::unreadable_of(f).display()
                )
            })
            .collect();
        if !m.is_empty() {
            self.show_refusal(m.join("  ·  "));
        }
    }

    fn log(&mut self, s: impl Into<String>) {
        self.console.push_back(s.into());
        while self.console.len() > MAX_CONSOLE {
            self.console.pop_front();
        }
    }

    fn hist(&mut self, kind: &'static str, code: u32, text: String) {
        let (prog, line) = match &self.prog {
            Some(p) if self.streaming && !self.mdi_running => {
                (p.name.clone(), Some(self.active_line() + 1))
            }
            Some(p) => (p.name.clone(), None),
            None => (String::new(), None),
        };
        self.history.push(crate::shop::HistEntry {
            date: crate::shop::now_local(),
            kind: kind.to_string(),
            code,
            text,
            prog,
            line,
            mpos: self.st.mpos,
        });
        crate::shop::trim_hist(&mut self.history);
        self.hist_dirty = true;
    }

    fn next_id(&mut self) -> u64 {
        self.sync_id += 1;
        self.sync_id
    }

    /// Length applied with G43.1: H + length wear (#32).
    fn tool_h(&self, t: u32) -> Option<f64> {
        self.atc_h(t)
            .unwrap_or_else(|| self.tools.iter().find(|x| x.num == t).map(|x| x.length()))
    }

    /// TOOL table diameters (Ø + Ø wear) and the tool in the spindle, for G41 / G42 (#32).
    fn tool_radii(&self) -> crate::core::comp::ToolRadii {
        crate::core::comp::ToolRadii {
            dia: self
                .tools
                .iter()
                .map(|t| (t.num, t.dia + t.dia_wear))
                .collect(),
            current: self.settings.current_tool,
        }
    }

    fn can_move(&self) -> bool {
        // operator pause: the program is stopped (Idle), jogging is allowed
        let paused = self
            .op_pause
            .as_ref()
            .is_some_and(|p| p.at.is_some() && !p.returning);
        self.connected()
            && !self.silent
            && (!self.streaming || paused || self.hold_jog_ready())
            && self.routine.is_none()
    }

    /// Boards plugged in (USB), then network and simulators. Called every 2 s while
    /// disconnected: a board shows up as soon as it is plugged in.
    fn refresh_ports(&mut self) {
        self.ports_t = Instant::now();
        self.boards = link::board_ports();
        let mut v: Vec<String> = self.boards.iter().map(|(p, _)| p.clone()).collect();
        v.extend([TCP_PORT, SIM_PORT, SIM_HAL_PORT, MACH3_SIM].map(String::from));
        v.extend(link::SIM_FAMILY.iter().map(|(n, _)| n.to_string()));
        if cfg!(target_arch = "wasm32") {
            v.retain(|p| p != MACH3_SIM);
        }
        self.ports = v;
        let is_board = |p: &str| self.boards.iter().any(|(b, _)| b == p);
        // a single board plugged in: chosen (not connected: CONNECT stays a manual step)
        if !self.port_user_pick && self.boards.len() == 1 && !is_board(&self.port) {
            self.port = self.boards[0].0.clone();
        }
        if !self.ports.contains(&self.port) {
            self.port = self
                .boards
                .first()
                .map(|(p, _)| p.clone())
                .unwrap_or_else(|| SIM_PORT.to_string());
        }
    }

    /// Name shown for a port: board name, or the port itself.
    fn port_label(&self, p: &str) -> String {
        self.boards
            .iter()
            .find(|(b, _)| b == p)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| p.to_string())
    }

    fn connect(&mut self, ctx: &egui::Context) {
        let target = match self.port.as_str() {
            SIM_PORT => Target::Sim,
            SIM_HAL_PORT => Target::SimHal,
            p if link::SIM_FAMILY.iter().any(|(n, _)| *n == p) => Target::SimKind(
                link::SIM_FAMILY
                    .iter()
                    .find(|(n, _)| *n == p)
                    .map(|(_, k)| *k)
                    .unwrap_or(crate::sim::SimKind::Mega5x),
            ),
            TCP_PORT => Target::Tcp(self.settings.tcp_addr.trim().to_string()),
            MACH3_PORT => Target::Mach3(false),
            MACH3_SIM => Target::Mach3(true),
            _ => Target::Serial(self.port.clone(), self.baud),
        };
        self.caps = Capabilities::default();
        self.settings.port = self.port.clone();
        self.settings.baud = self.baud;
        self.recheck_mem();
        let (tx, rx) = link::spawn(target, ctx.clone());
        #[cfg(not(target_arch = "wasm32"))]
        self.remote_sh.connected(tx.clone());
        self.tx = Some(tx);
        self.rx = Some(rx);
        self.send_opts();
    }

    // ---- Program --------------------------------------------------------

    fn load_file(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if let Some(d) = path.parent() {
                    self.settings.last_dir = d.to_string_lossy().to_string();
                }
                self.load_text(name, Some(path.to_path_buf()), &text);
            }
            Err(e) => self.log(t!(
                "[Impossible d'ouvrir {} : {e}]",
                "[Cannot open {}: {e}]",
                path.display()
            )),
        }
    }

    /// Puts a program in MEMORY, and in EDIT (one program, like a real control).
    /// The callers ask first when EDIT has unsaved changes (`discard_confirm`).
    fn load_text(&mut self, name: String, path: Option<PathBuf>, text: &str) {
        if self.streaming {
            self.log(tr("[Programme en cours : MEMORY ne peut pas être changé]"));
            return;
        }
        let raw: Vec<String> = text.lines().map(|l| l.trim_end().to_string()).collect();
        let clean = self.clean(&raw);
        let an = gcode::analyze_tools(
            &clean,
            self.settings.rapid,
            self.kin(),
            self.settings.serial,
            Some(&self.tool_radii()),
        );
        let how = if an.with_accel {
            t!(
                " (vitesses et accélérations du contrôleur)",
                " (controller speeds and accelerations)"
            )
        } else {
            String::new()
        };
        self.log(t!(
            "[MEMORY : {name}, {} lignes, durée estimée {}{how}]",
            "[MEMORY: {name}, {} lines, estimated time {}{how}]",
            raw.len(),
            fmt_secs(an.total)
        ));
        self.edit
            .set_doc(name.clone(), path.clone(), text.to_string(), path.is_some());
        self.mem_rev = self.edit.rev;
        let dry_no = dry_block_of(&clean);
        self.take_prog_offsets(&clean);
        self.prog = Some(Prog {
            name,
            path,
            raw,
            clean,
            an,
            dry_no,
        });
        self.recheck_mem();
        self.restart_line = 0;
        self.mem_cache = None;
        self.exec_line = None;
        // a DRY RUN kept after the warm-up was for the old program (#61)
        self.warm_dry = None;
        self.acked = 0;
        self.sent = 0;
    }

    /// LIST PROG › EDIT: the program goes into MEMORY and EDIT (one program).
    fn edit_open(&mut self, path: &Path) {
        if self.streaming {
            self.edit.status = t!(
                "Programme en cours : MEMORY ne peut pas être changé",
                "Program running: MEMORY cannot be changed"
            );
            return;
        }
        self.load_file(path);
        if self.edit.path.as_deref() == Some(path) {
            self.edit.status = t!(
                "Ouvert dans EDIT et MEMORY : {}",
                "Open in EDIT and MEMORY: {}",
                self.edit.name
            );
        }
    }

    /// EDIT changed: MEMORY follows right away (once typing pauses for large
    /// programs). Not while machining: EDIT is read-only then.
    fn sync_mem_from_edit(&mut self) {
        if self.streaming || self.edit.rev == self.mem_rev {
            return;
        }
        if self.edit.last_change.elapsed() < Duration::from_millis(300) {
            return;
        }
        self.mem_rev = self.edit.rev;
        let e = &self.edit;
        let raw: Vec<String> = e.text.lines().map(|l| l.trim_end().to_string()).collect();
        if self.prog.is_none() && raw.iter().all(|l| l.trim().is_empty()) {
            return;
        }
        let clean = self.clean(&raw);
        let an = gcode::analyze_tools(
            &clean,
            self.settings.rapid,
            self.kin(),
            self.settings.serial,
            Some(&self.tool_radii()),
        );
        let n = raw.len();
        let dry_no = dry_block_of(&clean);
        self.prog = Some(Prog {
            name: e.name.clone(),
            path: e.path.clone(),
            raw,
            clean,
            an,
            dry_no,
        });
        self.recheck_mem();
        // the start line stays if it still exists (RESTART after a correction)
        if self.restart_line >= n {
            self.restart_line = 0;
        }
        self.mem_cache = None;
        self.exec_line = None;
        // a DRY RUN kept after the warm-up was for the old program (#61)
        self.warm_dry = None;
        self.acked = 0;
        self.sent = 0;
    }

    /// Saves EDIT (= the MEMORY program) to `path`.
    fn edit_write(&mut self, path: &Path) {
        if self.streaming {
            self.edit.status = tr("Programme en cours : enregistrement impossible").into();
            return;
        }
        let mut text = self.edit.text.clone();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        match crate::shop::atomic_write(path, &text) {
            Ok(()) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if let Some(d) = path.parent() {
                    self.settings.last_dir = d.to_string_lossy().to_string();
                }
                self.edit.saved = self.edit.text.clone();
                self.edit.dirty = false;
                self.edit.name = name.clone();
                self.edit.path = Some(path.to_path_buf());
                // MEMORY is the same program: only its name / file follow (no new analysis)
                self.edit.last_change = Instant::now() - Duration::from_secs(10);
                self.sync_mem_from_edit();
                if let Some(p) = self.prog.as_mut() {
                    p.name = name;
                    p.path = Some(path.to_path_buf());
                }
                self.edit.status = t!("Enregistré : {}", "Saved: {}", path.display());
            }
            Err(e) => self.edit.status = t!("Enregistrement impossible : {e}", "Save failed: {e}"),
        }
    }

    /// Writes a VPS program under a free name in the machine folder: part.nc, part-2.nc, ...
    fn vps_to_list_prog(&mut self, name: &str, text: &str) {
        if cfg!(target_arch = "wasm32") {
            // no folder in a browser: straight to MEMORY, to try it on the simulator
            self.load_text(name.to_string(), None, text);
            self.screen = Screen::Memory;
            return;
        }
        let dir = PathBuf::from(&self.settings.prog_dir);
        let (stem, ext) = name
            .rsplit_once('.')
            .map_or((name.to_string(), "nc".to_string()), |(a, b)| {
                (a.to_string(), b.to_string())
            });
        let mut file = format!("{stem}.{ext}");
        let mut k = 2;
        while dir.join(&file).exists() {
            file = format!("{stem}-{k}.{ext}");
            k += 1;
        }
        let _ = std::fs::create_dir_all(&dir);
        match std::fs::write(dir.join(&file), text) {
            Ok(()) => {
                self.log(t!(
                    "[VPS : {file} enregistré dans LIST PROG]",
                    "[VPS: {file} saved to LIST PROG]"
                ));
                self.lp_scan();
                self.lp_select(file);
                self.screen = Screen::ListProg;
            }
            Err(e) => self.log(t!(
                "[VPS : impossible d'enregistrer {file} : {e}]",
                "[VPS: cannot save {file}: {e}]"
            )),
        }
    }

    fn browse(&mut self, purpose: BrowseFor) {
        let last = PathBuf::from(&self.settings.last_dir);
        let d = match purpose {
            BrowseFor::Import
            | BrowseFor::Export
            | BrowseFor::Params
            | BrowseFor::Drawing
            | BrowseFor::Mach3
            | BrowseFor::PlanOpen
            | BrowseFor::PlanSave
            | BrowseFor::Machine => last,
            BrowseFor::SaveAs => self
                .edit
                .path
                .as_ref()
                .and_then(|p| p.parent().map(|x| x.to_path_buf()))
                .unwrap_or_else(|| self.prog_dir()),
            // screenshots are in ~/Pictures/Screenshots on Ubuntu
            BrowseFor::Attach => {
                let home = config::home();
                [
                    "Pictures/Screenshots",
                    "Images/Captures d’écran",
                    "Pictures",
                    "Images",
                ]
                .iter()
                .map(|d| home.join(d))
                .find(|d| d.is_dir())
                .unwrap_or(home)
            }
        };
        let d = if d.is_dir() { d } else { config::home() };
        let name = match purpose {
            BrowseFor::SaveAs => self.edit.name.clone(),
            BrowseFor::PlanSave => format!("{}.vps", self.plan.name),
            _ => String::new(),
        };
        self.browser = Some(Browser::new(d, purpose, name));
    }

    fn discard_confirm(&mut self, action: ConfirmAct) {
        self.confirm = Some(Confirm {
            title: tr("Modifications non enregistrées").into(),
            text: t!(
                "« {} » a été modifié dans EDIT.\n\nAbandonner les modifications ?",
                "“{}” was modified in EDIT.\n\nDiscard the changes?",
                self.edit.name
            ),
            action,
        });
    }

    fn limit_check(&self) -> Option<String> {
        self.limit_check_dz(0.0)
    }

    /// Travel check with the program raised by `dz_mm` in Z (DRY RUN).
    fn limit_check_dz(&self, dz_mm: f64) -> Option<String> {
        self.travel_check(&self.prog.as_ref()?.an, dz_mm)
    }

    /// Travel check of a program analysis (MEMORY or MDI), raised by `dz_mm` in Z.
    fn travel_check(&self, an: &Analysis, dz_mm: f64) -> Option<String> {
        if !an.has_motion {
            return None;
        }
        let inch = self.settings.inch;
        let mut v = Vec::new();
        let active = self
            .modal
            .words
            .iter()
            .find(|w| wcs_index(w).is_some())
            .cloned()
            .unwrap_or_default();
        for (b, k) in an.boxes.iter().flat_map(|b| (0..3).map(move |k| (b, k))) {
            if b.min[k] > b.max[k] {
                continue; // axis not moved in this work offset
            }
            let name = b.wcs.map_or(active.clone(), |g| {
                if g % 10 == 0 {
                    format!("G{}", g / 10)
                } else {
                    format!("G{}.{}", g / 10, g % 10)
                }
            });
            // the active offset is in WCO (with G92 and the tool length): replaced by the
            // one of this box; not read yet: the active one
            let other = match (self.offsets.get(&active), self.offsets.get(&name)) {
                (Some(a), Some(o)) => o[k] - a[k],
                _ => 0.0,
            };
            let dz = if k == 2 { dz_mm } else { 0.0 };
            let lo = b.min[k] + self.st.wco[k] + other + dz;
            let hi = b.max[k] + self.st.wco[k] + other + dz;
            if lo < self.settings.env_min[k] - 0.001 || hi > self.settings.env_max[k] + 0.001 {
                let axis = if name == active {
                    AXES[k].to_string()
                } else {
                    format!("{} ({name})", AXES[k])
                };
                v.push(t!(
                    "{} : programme de {} à {} (machine), course de {} à {}",
                    "{}: program from {} to {} (machine), travel from {} to {}",
                    axis,
                    fmt_len(lo, inch),
                    fmt_len(hi, inch),
                    fmt_len(self.settings.env_min[k], inch),
                    fmt_len(self.settings.env_max[k], inch)
                ));
            }
        }
        (!v.is_empty()).then(|| v.join("\n"))
    }

    /// AUTO: travel ($130-$132) and spindle ($30-$31) follow the controller values
    /// (also when switching back from MANUAL to AUTO).
    fn apply_auto_limits(&mut self) {
        let st = &mut self.settings;
        if st.spindle_auto {
            if let Some(v) = self.grbl.get(&30).copied().filter(|v| *v > 0.0) {
                st.spindle_max = v;
            }
            if let Some(v) = self.grbl.get(&31).copied() {
                st.spindle_min = v.max(0.0).min(st.spindle_max);
            }
            if st.rpm > st.spindle_max {
                st.rpm = st.spindle_max;
            }
        }
        if st.env_auto {
            for k in 0..3 {
                if let Some(v) = self
                    .grbl
                    .get(&(130 + k as u32))
                    .copied()
                    .filter(|v| *v > 0.0)
                {
                    st.env_min[k] = -v;
                    st.env_max[k] = 0.0;
                }
            }
        }
    }

    /// Kinematics read from the controller ($110-$112, $120-$122, $11), if complete.
    fn kin(&self) -> Option<gcode::Kin> {
        let g = |k: u32| self.grbl.get(&k).copied().filter(|v| *v > 0.0);
        let mut vmax = [g(110)?, g(111)?, g(112)?];
        let mut accel = [g(120)?, g(121)?, g(122)?];
        // 2nd motor of an axis (Mega 5X: AXS XYZXY): the slower of the two limits the axis
        let letters: Vec<char> = self.caps.axis_letters.chars().collect();
        for (k, c) in letters.iter().enumerate().skip(3) {
            if let Some(i) = ['X', 'Y', 'Z'].iter().position(|x| x == c) {
                if let Some(v) = g(110 + k as u32) {
                    vmax[i] = vmax[i].min(v);
                }
                if let Some(v) = g(120 + k as u32) {
                    accel[i] = accel[i].min(v);
                }
            }
        }
        Some(gcode::Kin {
            vmax,
            accel,
            junction: self.grbl.get(&11).copied().unwrap_or(0.01),
        })
    }

    /// Sends G20 / G21 per the MM / INCH button, only with the machine idle and
    /// no program or routine (the mode of a running program is never touched).
    fn sync_units(&mut self) {
        if !self.units_pending || !self.connected() || !self.grbl_ready {
            return;
        }
        if self.streaming || self.routine.is_some() || self.st.state != "Idle" {
            return;
        }
        self.units_pending = false;
        if self.modal.inch() != self.settings.inch || self.modal.words.is_empty() {
            let g = if self.settings.inch { "G20" } else { "G21" };
            self.send(Cmd::Line(g.into()));
            self.send(Cmd::Hidden("$G".into()));
        }
    }

    /// Checks the MEMORY program against the controller capabilities.
    fn recheck_mem(&mut self) {
        let t = Translator::new(self.caps.clone()).with_tools(self.tool_radii());
        (self.problems, self.warnings) = match &self.prog {
            Some(p) => (t.check(&p.clean), t.warnings(&p.clean)),
            None => (vec![], vec![]),
        };
        if let Some(p) = &self.prog {
            let w = self.atc_warnings(&p.clean);
            self.warnings.extend(w);
        }
        self.caps_gen += 1;
    }

    /// Checks EDIT after every change (and when the capabilities change).
    fn recheck_edit(&mut self) {
        let key = (self.edit.rev, self.caps_gen);
        // while typing: check 0.3 s after the last key (large programs)
        let typing = self.edit.last_change.elapsed() < Duration::from_millis(300)
            && self.edit_checked.is_some_and(|(_, g)| g == self.caps_gen);
        if self.edit_checked != Some(key) && !typing {
            let lines: Vec<String> = self.edit.text.split('\n').map(str::to_string).collect();
            let lines = self.clean(&lines);
            self.edit_problems = Translator::new(self.caps.clone())
                .with_tools(self.tool_radii())
                .check(&lines);
            self.edit_checked = Some(key);
        }
    }

    /// EDIT CHECK: what GRBL does not support, and what the software adds (G80 before a G47).
    fn edit_check(caps: &Capabilities, lines: &[String]) -> Vec<gcode::Issue> {
        // errors: those of the connected controller (grblHAL runs more codes than GRBL
        // 1.1); the notes (emulated, to check) from the line by line check
        let mut v: Vec<gcode::Issue> = gcode::check_axes(lines, caps.rotary())
            .into_iter()
            .filter(|i| i.level != gcode::Level::Error)
            .collect();
        v.extend(
            Translator::new(caps.clone())
                .check(lines)
                .into_iter()
                .map(|p| gcode::Issue {
                    line: p.line,
                    level: gcode::Level::Error,
                    msg: p.reason,
                }),
        );
        v.extend(
            Translator::new(caps.clone())
                .warnings(lines)
                .into_iter()
                .map(|p| gcode::Issue {
                    line: p.line,
                    level: gcode::Level::Warn,
                    msg: p.reason,
                }),
        );
        v.sort_by_key(|i| i.line);
        v
    }

    // ---- Tools -------------------------------------------------------------

    fn measure_tool(&mut self, i: usize) {
        if i >= self.tools.len() {
            return;
        }
        let z = self.st.mpos[2];
        let num = self.tools[i].num;
        let h = match self.settings.z_ref {
            None => {
                self.settings.z_ref = Some(z);
                self.log(t!(
                    "[Référence Z fixée à {z:.3} (machine) avec T{num}]",
                    "[Z reference set to {z:.3} (machine) with T{num}]"
                ));
                0.0
            }
            Some(r) => z - r,
        };
        self.tools[i].h = h;
        self.log(format!("[TOOL OFFSET MEASURE : T{num} H = {h:.4} mm]"));
        if num == self.settings.current_tool {
            let h = self.tools[i].length();
            self.send_mm(format!("G43.1Z{h:.4}"));
            self.send(Cmd::Hidden("$#".into()));
        }
    }

    /// CYCLE START in MDI: the small program is sent like a file
    /// (SINGLE BLOCK, M6 and end of motion handled), without touching MEMORY.
    /// System commands ($) are sent directly.
    /// `$H` from a button or the MDI: `homed` once the machine is idle again.
    fn note_homing(&mut self, l: &str) {
        if !l.eq_ignore_ascii_case("$H") {
            return;
        }
        self.homing_sent = true;
        if let Some(p) = self.op_pause.as_mut() {
            p.unreliable.get_or_insert_with(|| {
                t!(
                    "homing refait pendant la pause",
                    "homing done again during the pause"
                )
            });
        }
    }

    fn run_mdi(&mut self) {
        let raw: Vec<String> = self
            .mdi
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if raw.is_empty() {
            return;
        }
        let text = raw.join("\n");
        let sys = raw.iter().filter(|l| l.starts_with('$')).count();
        if sys == raw.len() {
            self.mdi_hist_push(text);
            for l in raw {
                self.note_homing(&l);
                self.send(Cmd::Line(l));
            }
            return;
        }
        if sys > 0 {
            self.log(tr(
                "[MDI : les commandes $ doivent être seules (sans G-code dans le même programme)]",
            ));
            return;
        }
        if self.st.state != "Idle" {
            self.log(t!(
                "[MDI : la machine doit être au repos (Idle), état actuel : {}]",
                "[MDI: the machine must be Idle, current state: {}]",
                self.st.state
            ));
            return;
        }
        let lines = self.clean(&raw);
        if let Some(w) = self.macro_home_block(&lines) {
            self.log(format!("[MDI : {w}]"));
            return;
        }
        // same PROGRAM CHECK as MEMORY (#72): incompatible lines refused, warnings
        // shown, travel exceeded asked first
        let t = Translator::new(self.caps.clone()).with_tools(self.tool_radii());
        let problems = t.check(&lines);
        if let Some(b) = blocked_by(&problems) {
            self.log(format!("[MDI : {b}]"));
            for p in &problems {
                let l = raw.get(p.line).map_or("", String::as_str);
                self.log(format!("[MDI : {l} : {}]", p.reason));
            }
            self.start_note = Some((b, Instant::now()));
            return;
        }
        for w in t.warnings(&lines) {
            self.log(format!("[⚠ MDI : {}]", w.reason));
        }
        let an = gcode::analyze_tools(
            &lines,
            self.settings.rapid,
            self.kin(),
            self.settings.serial,
            Some(&self.tool_radii()),
        );
        if let Some(w) = self.travel_check(&an, 0.0) {
            self.confirm = Some(travel_confirm(&w, ConfirmAct::StartMdi(lines, text)));
            return;
        }
        self.start_mdi(lines, text);
    }

    /// The MDI program as a MEMORY-like program, tracking from the start (#72).
    fn mdi_run_of(&self, text: &str, clean: &[String]) -> MdiRun {
        let an = gcode::analyze_tools(
            clean,
            self.settings.rapid,
            self.kin(),
            self.settings.serial,
            Some(&self.tool_radii()),
        );
        MdiRun {
            prog: Some(Prog {
                name: "MDI".into(),
                path: None,
                raw: text.lines().map(str::to_string).collect(),
                clean: clean.to_vec(),
                an,
                dry_no: None,
            }),
            track_prev: self.st.wpos,
            ..Default::default()
        }
    }

    /// Runs `f` with the MDI program and its tracking in place of MEMORY's
    /// (program, active line, start line), then puts MEMORY's back (#72).
    fn in_mdi<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.swap_mdi();
        let r = f(self);
        self.swap_mdi();
        r
    }

    fn swap_mdi(&mut self) {
        let m = &mut self.mdi_run;
        std::mem::swap(&mut self.prog, &mut m.prog);
        std::mem::swap(&mut self.exec_line, &mut m.exec_line);
        std::mem::swap(&mut self.exec_seg, &mut m.exec_seg);
        std::mem::swap(&mut self.sent, &mut m.sent);
        std::mem::swap(&mut self.acked, &mut m.acked);
        std::mem::swap(&mut self.track_prev, &mut m.track_prev);
        std::mem::swap(&mut self.mem_cache, &mut m.mem_cache);
        std::mem::swap(&mut self.restart_line, &mut m.restart_line);
        self.mdi_view = !self.mdi_view;
    }

    /// Only a program really sent goes into the MDI history (#72).
    fn mdi_hist_push(&mut self, text: String) {
        if self.mdi_hist.last() != Some(&text) {
            self.mdi_hist.push(text);
            if self.mdi_hist.len() > 60 {
                self.mdi_hist.remove(0);
            }
        }
    }

    /// Sends the checked MDI program (CYCLE START or CONFIRM of the travel window).
    fn start_mdi(&mut self, lines: Vec<String>, text: String) {
        if !self.connected() || self.streaming || self.routine.is_some() || self.st.state != "Idle"
        {
            return;
        }
        let n = lines.len();
        self.mdi_run = self.mdi_run_of(&text, &lines);
        self.mdi_hist_push(text);
        self.mdi_lines = lines.clone();
        self.send_opts();
        let tool = self.settings.current_tool;
        self.send(Cmd::StartFile {
            lines,
            start: 0,
            preamble: vec![],
            tool,
            z_shift: 0.0,
            serial: self.settings.serial,
            tools: self.tool_radii(),
        });
        self.streaming = true;
        self.paused = false;
        self.mdi_running = true;
        self.log(t!(
            "[MDI : CYCLE START, {} ligne(s)]",
            "[MDI: CYCLE START, {} line(s)]",
            n
        ));
    }

    fn key_jog(&mut self, axis: usize, dir: f64) {
        if !self.can_move() || !self.jog_gate() || !self.axes().iter().any(|x| x.id == axis) {
            return;
        }
        let feed = self.settings.jog_feed;
        if self.continuous {
            let m = self.ax_m(axis);
            let room = if axis < 3 {
                (if dir > 0.0 {
                    self.settings.env_max[axis] - m
                } else {
                    m - self.settings.env_min[axis]
                }) - 0.5
            } else if self.ax_cont(axis) {
                3600.0 // continuous rotation: 10 turns, stopped when the button is released
            } else {
                let k = axis - 3;
                (if dir > 0.0 {
                    self.settings.rot_max[k] - m
                } else {
                    m - self.settings.rot_min[k]
                }) - 0.01
            };
            if room > 0.05 {
                self.send(jog_cmd(axis, dir * room, feed));
            }
        } else {
            let dist = dir * self.ax_step(axis);
            match self.rot_stop(axis, self.ax_m(axis) + dist) {
                Ok(()) => self.send(jog_cmd(axis, dist, feed)),
                Err(w) => self.jog_note = Some((w, Instant::now())),
            }
        }
    }

    /// Shop timers (spindle, powered, machining, tool cutting time) and saving:
    /// right away after a change, every minute for the timers.
    fn shop_tick(&mut self) {
        let dt = self.shop_t.elapsed().as_secs_f64().min(1.0);
        self.shop_t = Instant::now();
        let st = &self.st;
        let spindle =
            self.connected() && (st.acc.contains('S') || st.acc.contains('C') || st.spindle > 0.0);
        if self.connected() {
            self.shop.power_s += dt;
        }
        if spindle {
            self.shop.spindle_s += dt;
            self.shop.last_spindle = crate::shop::unix_now();
        }
        if self.streaming && !self.mdi_running && st.state == "Run" {
            self.shop.cut_s += dt;
        }
        // tool cutting time: spindle on and feeding (program or MDI)
        let tool = self.settings.current_tool;
        if spindle && st.state == "Run" && st.feed > 0.0 && tool != 0 {
            let t = self.shop.tools.entry(tool).or_default();
            let before = t.wear();
            t.cut_s += dt;
            if let (Some(b), Some(w)) = (before, t.wear()) {
                if b < crate::shop::WEAR_WARN && w >= crate::shop::WEAR_WARN {
                    let m = t!(
                        "Outil T{tool} à {:.0} % de sa durée de vie",
                        "Tool T{tool} at {:.0} % of its life",
                        w * 100.0
                    );
                    self.log(format!("[⚠ {m}]"));
                    self.hist("OUTIL", tool, m);
                }
            }
        }
        if self.hist_dirty && !cfg!(target_arch = "wasm32") && !cfg!(test) && !self.dry {
            self.hist_dirty = false;
            if let Err(e) = crate::shop::hist_save(
                &crate::shop::data_dir(&self.settings.data_dir),
                &self.history,
            ) {
                self.log(t!(
                    "[Historique : sauvegarde impossible : {e}]",
                    "[History: save failed: {e}]"
                ));
            }
        }
        let due = self.shop_dirty || self.shop_saved.elapsed() >= Duration::from_secs(60);
        if due && !cfg!(target_arch = "wasm32") && !cfg!(test) && !self.dry {
            self.shop_saved = Instant::now();
            self.shop_dirty = false;
            if let Err(e) = self
                .shop
                .save(&crate::shop::data_dir(&self.settings.data_dir))
            {
                self.log(t!(
                    "[Données d'atelier : sauvegarde impossible : {e}]",
                    "[Shop data: save failed: {e}]"
                ));
            }
        }
    }

    /// Warm-up proposed before CYCLE START when on, after `warmup_after_h` hours without spindle.
    fn warmup_needed(&self) -> bool {
        let h = self.settings.warmup_after_h;
        let idle = (crate::shop::unix_now() - self.shop.last_spindle) as f64;
        self.settings.warmup_on
            && !self.settings.plasma()
            && !self.settings.lathe()
            && h > 0.0
            && !self.warmup_skipped
            && self.settings.spindle_max > 0.0
            && idle > h * 3600.0
    }

    /// Steps of the WARM-UP macro (MACHINE > MACROS) with today's settings.
    fn warmup_steps(&self) -> Vec<Step> {
        let v = routines::WarmupVars {
            smax: self.settings.spindle_max,
            step_s: self.settings.warmup_step_min * 60.0,
            safe_z: self.settings.safe_z,
        };
        routines::warmup_macro(&self.macro_text("warmup"), &v)
    }

    /// Why the warm-up can't run: an axis move without ZERO RET ($H) since power-up, like GO TO.
    fn warmup_refusal(&self) -> Option<String> {
        (!self.homed && routines::has_axis_move(&self.warmup_steps())).then(|| {
            t!(
                "La macro WARM-UP déplace les axes : fais ZERO RET ($H) d'abord (position machine inconnue). CONFIRM refusé ; SKIP pour usiner sans réchauffement.",
                "The WARM-UP macro moves the axes: do ZERO RET ($H) first (machine position unknown). CONFIRM refused; SKIP to machine without warm-up."
            )
        })
    }

    /// Maintenance due to show: never while a program runs, not after LATER
    /// (until the next program ends).
    fn maint_banner(&self) -> Option<Vec<String>> {
        if self.streaming || self.maint_hidden {
            return None;
        }
        Some(self.shop.maint_due(crate::shop::unix_now())).filter(|d| !d.is_empty())
    }

    /// Text the block being placed goes into.
    fn place_src(&self, target: PlaceIn) -> &str {
        match target {
            PlaceIn::Edit => &self.edit.text,
            PlaceIn::Mdi => &self.mdi,
        }
    }

    /// Puts the block being placed before line `l` (bounded to the text).
    fn place_at(&mut self, l: usize) {
        if let Some(t) = self.placing.as_ref().map(|p| p.target) {
            let n = self.place_src(t).split('\n').count();
            if let Some(p) = &mut self.placing {
                p.at = l.min(n);
            }
        }
    }

    /// Text with one marker line where the block will go, and that line (#34, #41):
    /// the block itself can be big, it is written only on ACCEPT.
    fn placing_preview(&self) -> Option<(String, std::ops::Range<usize>)> {
        let p = self.placing.as_ref()?;
        let src = self.place_src(p.target);
        let mut lines: Vec<String> = if src.is_empty() {
            vec![]
        } else {
            src.split('\n').map(str::to_string).collect()
        };
        let n = p.at.min(lines.len());
        lines.insert(n, t!("INSERTION ICI", "INSERT HERE"));
        Some((lines.join("\n"), n..n + 1))
    }

    /// ENTER: the block goes where the marker is (#34).
    fn place_accept(&mut self) {
        let Some(p) = self.placing.take() else { return };
        let at = p.at;
        match p.target {
            PlaceIn::Edit => {
                // EDIT is the MEMORY program
                let (text, n) = vps::insert_block(&self.edit.text, &p.lines, &p.title, at);
                self.edit.replace_text(text);
                self.edit.goto_line(n);
                self.edit.status = t!("Parcours VPS inséré ligne {} (déjà dans MEMORY ; SAVE pour l'écrire dans le fichier)", "VPS toolpath inserted at line {} (already in MEMORY; SAVE to write it to the file)", n + 1);
                self.log(t!(
                    "[VPS : {} inséré dans {} ligne {}]",
                    "[VPS: {} inserted into {} at line {}]",
                    p.title,
                    self.edit.name,
                    n + 1
                ));
            }
            PlaceIn::Mdi => self.mdi = vps::insert_block(&self.mdi, &p.lines, &p.title, at).0,
        }
    }

    /// The MDI program becomes this VPS block (never while a program runs).
    fn mdi_replace(&mut self, title: &str, lines: &[String]) {
        if self.streaming {
            return;
        }
        self.mdi = vps::insert_block("", lines, title, 0).0;
    }

    /// Messages of the top bar zone (#36), most serious first.
    fn notes(&self) -> Vec<Note> {
        use NoteKind as K;
        use NoteLevel as L;
        let mut v = Vec::new();
        let mut add = |level, kind, text: String| v.push(Note { level, kind, text });
        if self.silent {
            add(
                L::Error,
                K::Fault,
                t!(
                    "LA CARTE NE RÉPOND PLUS : l'état et la position affichés sont anciens, la machine bouge peut-être encore. Danger : arrêt d'urgence de la machine. Sinon, vérifie le câble et l'alimentation.",
                    "THE CONTROLLER STOPPED ANSWERING: the state and position shown are old, the machine may still be moving. Danger: use the machine E-stop. Otherwise, check the cable and the power."
                ),
            );
        }
        if let Some(f) = &self.fault {
            add(L::Error, K::Fault, t!("ALARME : {f}", "ALARM: {f}"));
        }
        if let Some((bad, m)) = self.atc_note() {
            add(if bad { L::Error } else { L::Warn }, K::Fault, m);
        }
        if let Some(n) = self.alarm {
            add(
                L::Error,
                K::Alarm,
                format!("ALARM:{n}  {}", protocol::alarm_text(n, self.caps.firmware)),
            );
        }
        if let Some(b) = self.blocked().filter(|_| {
            matches!(
                self.screen,
                Screen::Memory | Screen::Edit | Screen::ListProg
            )
        }) {
            add(L::Error, K::Blocked, b);
        }
        if !self.warnings.is_empty()
            && matches!(
                self.screen,
                Screen::Memory | Screen::Edit | Screen::ListProg
            )
        {
            add(
                L::Warn,
                K::Warnings,
                self.warnings
                    .iter()
                    .map(|w| w.reason.as_str())
                    .collect::<Vec<_>>()
                    .join("  ·  "),
            );
        }
        if let Some(r) = &self.routine {
            let text = match &r.wait {
                Wait::Prompt(m) => format!("{m} — {}", tr("Appuie sur CYCLE START pour continuer")),
                _ => t!("ROUTINE : {}", "ROUTINE: {}", r.name),
            };
            add(L::Warn, K::Routine, text);
        }
        if let Some(p) = &self.op_pause {
            let level = if p.unreliable.is_some() {
                L::Error
            } else {
                L::Warn
            };
            let text = if p.returning {
                t!(
                    "RETOUR DE PAUSE en cours (RESET = arrêt et annulation)",
                    "PAUSE RETURN running (RESET = stop and cancel)"
                )
            } else if p.hold.is_some() {
                t!("FEED HOLD + JOG : jog permis, CYCLE START = retour au point d'arrêt et reprise", "FEED HOLD + JOG: jog allowed, CYCLE START = back to the stop point and resume")
            } else {
                t!(
                    "PAUSE : jog permis, retour automatique au Cycle Start",
                    "PAUSE: jog allowed, automatic return on Cycle Start"
                )
            };
            add(level, K::OpPause, text);
        }
        if let Some(m) = self.door_text() {
            add(L::Warn, K::PauseAsked, m);
        }
        if self.hold_jog_ready() && !self.hold_refused {
            add(
                L::Warn,
                K::PauseAsked,
                t!("FEED HOLD : CYCLE START reprend. Un jog passe en pause avec retour au point d'arrêt.", "FEED HOLD: CYCLE START resumes. A jog turns it into a pause with a return to the stop point."),
            );
        }
        if self.pause_asked {
            add(
                L::Warn,
                K::PauseAsked,
                t!(
                    "PAUSE demandée : arrêt à la fin du bloc en cours…",
                    "PAUSE asked: stopping at the end of the current block…"
                ),
            );
        }
        if self.paused {
            add(
                L::Warn,
                K::SingleBlock,
                tr("SINGLE BLOCK : CYCLE START pour la ligne suivante").into(),
            );
        }
        if let Some(dz) = self.dry_run {
            let inch = self.settings.inch;
            add(
                L::Warn,
                K::DryRun,
                t!(
                    "DRY RUN : Z +{} {} au-dessus du zéro pièce",
                    "DRY RUN: Z +{} {} above the work zero",
                    fmt_len(dz, inch),
                    ulabel(inch)
                ),
            );
        }
        if self.streaming && self.in_thread() {
            add(
                L::Warn,
                K::DryRun,
                t!(
                    "FILETAGE : FEED HOLD attend la fin de la passe (une pause au milieu gâche le filet)",
                    "THREADING: FEED HOLD waits for the end of the pass (a pause inside ruins the thread)"
                ),
            );
        }
        if let Some((m, _)) = &self.start_note {
            add(L::Warn, K::StartRefused, m.clone());
        }
        if let Some(due) = self.maint_banner() {
            add(
                L::Warn,
                K::Maintenance,
                t!("ENTRETIEN DÛ : {}", "MAINTENANCE DUE: {}", due.join(", ")),
            );
        }
        let locked_page = matches!(self.screen, Screen::Offset | Screen::Tool | Screen::Vps)
            || (self.screen == Screen::Machine && self.mach_sub != MachSub::Alarms);
        if self.streaming && locked_page {
            add(
                L::Warn,
                K::Locked,
                tr("🔒 Programme en cours : modifications bloquées").into(),
            );
        }
        if let Some(n) = &self.report_note {
            add(L::Info, K::Report, n.text.clone());
        }
        for m in &self.fw_msgs {
            add(
                L::Info,
                K::Firmware,
                format!("MSG : {}", m.replace("'|'", "' | '")),
            );
        }
        // a routine waiting for the operator (insert the tool...) comes first: it is what to do now
        let prompt = self
            .routine
            .as_ref()
            .is_some_and(|r| matches!(r.wait, Wait::Prompt(_)));
        v.sort_by_key(|n| (!(prompt && n.kind == K::Routine), n.level));
        v
    }

    /// Batch goal reached: CYCLE START (MEMORY) blocked until RESET BATCH.
    fn goal_block(&self) -> Option<String> {
        self.shop.goal_reached().then(|| {
            t!(
                "Objectif atteint ({} / {} pièces) : RESET LOT pour continuer",
                "Goal reached ({} / {} parts): RESET BATCH to go on",
                self.shop.batch,
                self.shop.goal
            )
        })
    }

    fn autosave(&mut self) {
        // web version: nothing is saved (no files in the browser); capture mode and tests neither
        if self.last_save.elapsed() < Duration::from_secs(3) {
            return;
        }
        self.save_settings();
    }

    /// Writes the settings now if they changed (not on the web, in capture mode or in tests).
    fn save_settings(&mut self) {
        if cfg!(target_arch = "wasm32") || cfg!(test) || self.dry {
            return;
        }
        self.last_save = Instant::now();
        let plan = self.plan.plan.save();
        if plan != self.plan.saved {
            match crate::shop::atomic_write(&config::dir().join(plan_page::FILE), &plan) {
                Err(e) => self.log(t!("[Sauvegarde impossible : {e}]", "[Save failed: {e}]")),
                Ok(()) => self.plan.saved = plan,
            }
        }
        let snap = config::snapshot(&self.settings, &self.tools);
        if snap != self.saved {
            match config::save(&self.settings, &self.tools) {
                // not marked saved: tried again 3 s later
                Err(e) => self.log(t!("[Sauvegarde impossible : {e}]", "[Save failed: {e}]")),
                Ok(()) => self.saved = snap,
            }
        }
    }

    // ---- Events -----------------------------------------------------------

    fn poll_events(&mut self) {
        let mut evs = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(e) = rx.try_recv() {
                evs.push(e);
            }
        }
        for e in evs {
            self.on_event(e);
        }
    }

    fn on_event(&mut self, e: Event) {
        self.diag_event(&e);
        match e {
            Event::Connected(n) => {
                self.conn_error = None;
                self.setup_shown = false;
                self.log(t!("[Connecté : {n}]", "[Connected: {n}]"));
                self.conn_name = n;
            }
            Event::Caps(c) => {
                self.log(t!("[Contrôleur : {}]", "[Controller: {}]", c.summary()));
                if let Some(w) = &c.warning {
                    self.log(format!("[⚠ {w}]"));
                    self.hist("SYSTÈME", 0, w.clone());
                }
                if c.setting_descriptions && self.hal_settings.is_empty() {
                    // grblHAL describes its settings: names, units, groups
                    self.send(Cmd::Hidden("$EG".into()));
                    self.send(Cmd::Hidden("$ES".into()));
                }
                self.caps = c;
                self.identify_machine();
                self.follow_lathe();
                #[cfg(not(target_arch = "wasm32"))]
                // once: a RESET also comes here
                if self.mach3() && !std::mem::replace(&mut self.setup_shown, true) {
                    self.mach3_first_setup();
                }
                self.send_opts();
                self.grbl_ready = true;
                self.units_pending = true; // screen unit = default mode of the machine
                self.reanalyze = true; // doubled motors (AXS): estimated time must be recomputed
                self.recheck_mem();
            }
            Event::Rx(l) => {
                self.atc_rx(&l);
                if let Some(f) = l.strip_prefix("$Config/Filename=") {
                    self.yaml_file = f.trim().to_string();
                }
                self.log(l)
            }
            Event::Yaml(text) => self.on_yaml(text),
            Event::Tx(l) => self.log(format!("> {l}")),
            Event::Silent(s) => {
                self.silent = s;
                let m = if s {
                    t!(
                        "La carte ne répond plus",
                        "The controller stopped answering"
                    )
                } else {
                    t!("La carte répond de nouveau", "The controller answers again")
                };
                self.log(format!("[{m}]"));
                self.hist("SYSTÈME", 0, m);
            }
            Event::TorchCut => {
                self.torch_cut = true;
                self.log(t!(
                    "[FEED HOLD : torche éteinte]",
                    "[FEED HOLD: torch switched off]"
                ));
            }
            Event::Status(s) => {
                if s.state == "Door" {
                    // the board switches it off itself, and on again at the resume
                    self.torch_cut |= self.settings.plasma() && self.torch_on();
                } else if s.state != "Hold" {
                    self.torch_cut = false;
                }
                if s.state != "Alarm" {
                    self.alarm = None;
                    self.alarm_kept = false;
                }
                if s.state.starts_with("Door") && !self.st.state.starts_with("Door") {
                    self.hist(
                        "PORTE",
                        0,
                        t!(
                            "Porte de sécurité ouverte ({})",
                            "Safety door open ({})",
                            s.state
                        ),
                    );
                }
                if let Some(p) = self.op_pause.as_mut() {
                    if p.at.is_none() && s.state == "Idle" {
                        p.at = Some(s.mpos);
                        p.at_rot = s.rm;
                    }
                    if s.state == "Alarm" && p.unreliable.is_none() {
                        p.unreliable =
                            Some(t!("alarme pendant la pause", "alarm during the pause"));
                    }
                }
                let idle = s.state == "Idle";
                // homed: $H sent and the machine is idle again after moving (GO TO needs it)
                if s.state == "Alarm" && !self.alarm_kept {
                    self.homed = false;
                } else if idle && self.homing_sent && self.st.state != "Idle" {
                    self.homed = true;
                    self.homing_sent = false;
                }
                if idle && self.st.state == "Home" && !self.powered_up {
                    self.powered_up = true;
                    self.log(t!(
                        "[ZERO RETURN terminé : machine prête]",
                        "[ZERO RETURN done: machine ready]"
                    ));
                }
                // "no jog here" is over with the hold
                if s.state != "Hold" && std::mem::take(&mut self.hold_refused) {
                    self.start_note = None;
                }
                self.st = s;
                self.apply_guesses();
                self.flush_wcs();
                if self.streaming && !self.mdi_running && self.op_pause.is_none() {
                    self.track_exec();
                } else if self.streaming && self.mdi_running {
                    self.in_mdi(|a| a.track_exec());
                }
                if idle && self.need_tlo {
                    self.need_tlo = false;
                    let t = self.settings.current_tool;
                    if let Some(h) = self.tool_h(t) {
                        self.send_free(Cmd::Line(format!("G21G43.1Z{h:.4}")));
                        self.log(t!(
                            "[Correction de T{t} réappliquée : H {h:.4} mm]",
                            "[T{t} offset reapplied: H {h:.4} mm]"
                        ));
                    }
                }
            }
            Event::Msg(m) => match m {
                Msg::Gc(w) => {
                    if let Some(p) = self.op_pause.as_mut() {
                        if p.gc.is_none() {
                            p.gc = Some(w.clone());
                        }
                    }
                    self.modal = Modal { words: w };
                }
                Msg::Offset(k, v, r) => {
                    if let Some(n) = wcs_index(&k) {
                        if !self.wcs_dirty[n] {
                            self.wcs_edit[n] = v;
                        }
                        if !self.wcs_rot_dirty[n] {
                            self.wcs_rot_edit[n] = r;
                        }
                    }
                    self.rot_offsets.insert(k.clone(), r);
                    self.turn_track(&k, v);
                    self.offsets.insert(k, v);
                }
                Msg::Tlo(v) => {
                    self.tlo = v;
                    if let Some(r) = &mut self.atc_run {
                        r.h = Some(v);
                    }
                }
                Msg::Prb(p, ok) => self.last_prb = Some((p, ok)),
                Msg::Text(t) => {
                    if let Some(m) = t.strip_prefix("MSG:") {
                        self.hist("MSG", 0, m.replace("'|'", "' | '"));
                        // end of program: not a message to read
                        if m.trim() != "Pgm End" && !self.fw_msgs.iter().any(|x| x == m.trim()) {
                            self.fw_msgs.push(m.trim().to_string());
                            if self.fw_msgs.len() > 5 {
                                self.fw_msgs.remove(0);
                            }
                        }
                    } else if let Some((id, h)) = protocol::parse_hal_setting(&t) {
                        self.hal_settings.insert(id, h);
                    } else if let Some((id, g)) = protocol::parse_hal_group(&t) {
                        self.hal_groups.insert(id, g);
                    }
                }
            },
            Event::Setting(k, v) => {
                if matches!(k, 11 | 110..=112 | 120..=122) && self.grbl.get(&k) != Some(&v) {
                    self.reanalyze = true; // estimated time: new speeds / accelerations
                }
                if (130..=132).contains(&k) && self.settings.env_auto && v > 0.0 {
                    // controller machine travel (GRBL: from -$13x to 0 in machine coordinates)
                    self.settings.env_min[(k - 130) as usize] = -v;
                    self.settings.env_max[(k - 130) as usize] = 0.0;
                }
                // Don't overwrite a value the user is currently editing.
                let old = self.grbl.insert(k, v);
                let e = self.grbl_edit.entry(k).or_insert(v);
                if old.is_none_or(|o| (*e - o).abs() < 1e-9) {
                    *e = v;
                }
            }
            Event::Synced(id) => self.on_synced(id),
            Event::Progress { sent, acked, at } => {
                if !self.mdi_running {
                    self.sent = sent;
                    self.acked = acked;
                    self.sub_at = Some(at);
                } else {
                    self.mdi_run.sent = sent;
                    self.mdi_run.acked = acked;
                }
            }
            Event::Fault { line, msg } => {
                let m = t!("Ligne {} impossible avec ce contrôleur : {msg}. FEED HOLD envoyé, la ligne n'a pas été envoyée.", "Line {} impossible with this controller: {msg}. FEED HOLD sent, the line was not sent.", line + 1);
                self.log(format!("[{m}]"));
                self.fault = Some(m);
            }
            Event::Serial(n) => {
                // saved at once: a power cut must not engrave the same number again
                self.settings.serial = n;
                self.save_settings();
            }
            Event::Paused(p) => match p {
                Pause::SingleBlock => self.paused = true,
                Pause::ToolChange { tool, line } => self.on_m6(tool, line),
                Pause::Operator { next } => {
                    self.pause_asked = false;
                    self.op_pause = Some(OpPause {
                        next,
                        at: None,
                        at_rot: [0.0; 3],
                        gc: None,
                        unreliable: None,
                        returning: false,
                        hold: None,
                    });
                    // modal state of the controller now (all lines are parsed)
                    self.send(Cmd::Hidden("$G".into()));
                    let t = t!(
                        "Pause en fin de bloc : arrêt avant la ligne {}",
                        "End-of-block pause: stopped before line {}",
                        next + 1
                    );
                    self.log(format!("[{t}]"));
                    self.hist("PAUSE", 0, t);
                }
            },
            // FEED HOLD + JOG: the stream ended by our own reset, the program goes on
            Event::FileEnd { .. } if self.hold_reset => {}
            Event::FileEnd { ok, msg } if self.mdi_running => {
                self.held_stop = !ok && msg.contains(link::HELD);
                self.streaming = false;
                self.paused = false;
                self.mdi_running = false;
                self.log(format!("[MDI : {msg}]"));
                if !ok {
                    self.hist("MDI", 0, msg);
                }
            }
            Event::FileEnd { ok, msg } => {
                self.held_stop = !ok && msg.contains(link::HELD);
                self.streaming = false;
                self.paused = false;
                self.op_pause = None;
                self.pause_asked = false;
                self.log(format!("[{msg}]"));
                // a DRY RUN is not a part (#31)
                let dry = self.dry_run.take().is_some();
                if dry && ok {
                    self.hist(
                        "PROGRAMME",
                        0,
                        t!(
                            "DRY RUN terminé (pas compté comme pièce)",
                            "DRY RUN finished (not counted as a part)"
                        ),
                    );
                }
                if ok {
                    // one part only if the program really ends on M30 / M2
                    if let Some(p) = self.prog.as_ref().filter(|p| {
                        !dry && p
                            .clean
                            .iter()
                            .any(|l| gcode::has_m(l, 30.0) || gcode::has_m(l, 2.0))
                    }) {
                        let name = p.name.clone();
                        self.shop.part_done(&name);
                        self.settings.parts = self.shop.parts;
                        self.shop_dirty = true;
                        if self.shop.goal_reached() {
                            let w = t!(
                                "Objectif atteint : {} pièces",
                                "Goal reached: {} parts",
                                self.shop.batch
                            );
                            self.log(format!("[{w}]"));
                            self.hist("COMPTEUR", 0, w);
                        }
                    }
                    if let Some(t) = self.cycle_t {
                        self.last_cycle = Some(t.elapsed());
                    }
                    self.acked = self.prog.as_ref().map_or(0, |p| p.raw.len());
                } else {
                    self.hist("PROGRAMME", 0, msg);
                }
                self.cycle_t = None;
                self.exec_line = None;
                // between two programs: maintenance due is shown again (never during a program)
                self.maint_hidden = false;
                let due = self.shop.maint_due(crate::shop::unix_now());
                if !due.is_empty() {
                    self.log(t!(
                        "[Entretien dû : {}]",
                        "[Maintenance due: {}]",
                        due.join(", ")
                    ));
                }
            }
            Event::Alarm(n) => {
                self.alarm = Some(n);
                // homing failed. Not done on the Alarm state: $H is often sent from it
                self.homing_sent = false;
                self.alarm_kept = protocol::alarm_keeps_position(n);
                if !self.alarm_kept {
                    self.homed = false;
                }
                if let Some(p) = self.op_pause.as_mut() {
                    p.unreliable.get_or_insert_with(|| {
                        t!("alarme pendant la pause", "alarm during the pause")
                    });
                }
                self.hist("ALARME", n, protocol::alarm_text(n, self.caps.firmware));
                self.atc_fail(&format!("ALARM:{n}"));
                if self.routine.take().is_some() {
                    self.log(tr("[Routine annulée par l'alarme]"));
                }
            }
            Event::GrblError { code, line, cmd } => {
                let mut t = protocol::error_text(code).to_string();
                if let Some(l) = line {
                    t = t!("{t} (ligne {} : {cmd})", "{t} (line {}: {cmd})", l + 1);
                }
                self.log(format!("error:{code} : {t}"));
                self.hist("ERREUR", code, t);
                // maybe the $H itself (error:5, homing disabled): the board doesn't say which line
                if line.is_none() {
                    self.homing_sent = false;
                }
                // a refused line of a routine (macro M6, PROBE START...): the next lines are
                // already in the board and would run without it: stop them, like a program
                if line.is_none() && self.routine.take().is_some() {
                    self.send(Cmd::Realtime(rt::FEED_HOLD));
                    self.held_stop = true;
                    self.atc_fail(&format!("error:{code}"));
                    let m = t!(
                        "Routine arrêtée (FEED HOLD) : error:{code}. RESET vide la carte.",
                        "Routine stopped (FEED HOLD): error:{code}. RESET clears the controller."
                    );
                    self.log(format!("[{m}]"));
                    self.hist("ROUTINE", code, m);
                }
            }
            Event::Reset if self.hold_reset => {
                self.held_stop = false;
                self.hold_reset = false;
                self.homing_sent = false;
                self.need_tlo = self.settings.current_tool != 0;
                self.hold_after_reset();
            }
            Event::Reset => {
                self.atc_fail("RESET");
                // restart not asked by us (power cut, board reset): position unknown
                if !std::mem::take(&mut self.reset_sent) {
                    self.alarm_kept = false;
                }
                self.homing_sent = false;
                self.held_stop = false;
                self.dry_run = None;
                self.pending_dry = None;
                self.warm_dry = None;
                self.op_pause = None;
                self.pause_asked = false;
                self.exec_line = None;
                self.mdi_running = false;
                self.streaming = false;
                self.paused = false;
                self.cycle_t = None;
                if self.routine.take().is_some() {
                    self.log(tr("[Routine annulée (reset)]"));
                }
                self.need_tlo = self.settings.current_tool != 0;
            }
            Event::Error(s) => {
                if let Some(port) = crate::port_access::denied_port(&s) {
                    self.port_access = Some(PortAccess {
                        port,
                        ..Default::default()
                    });
                }
                self.last_error = Some((s.clone(), Instant::now()));
                self.log(format!("[ERREUR] {s}"));
                self.hist("SYSTÈME", 0, s);
            }
            Event::Disconnected => {
                self.atc_fail(&t!("connexion perdue", "connection lost"));
                self.silent = false;
                self.held_stop = false;
                self.op_pause = None;
                self.pause_asked = false;
                self.hold_reset = false;
                self.rapid5 = false;
                self.homed = false;
                self.homing_sent = false;
                self.alarm_kept = false;
                self.reset_sent = false;
                self.hal_settings.clear();
                self.hal_groups.clear();
                // back to the startup screen; on the next CONNECT, the POWER UP screen comes back
                self.splash_done = false;
                self.powered_up = false;
                self.grbl_ready = false;
                self.tx = None;
                self.rx = None;
                self.mdi_running = false;
                self.streaming = false;
                self.paused = false;
                self.routine = None;
                self.st = Status::default();
                self.conn_name.clear();
                self.dry_run = None;
                self.pending_dry = None;
                self.warm_dry = None;
                // the error that caused it (just before), not an old one of the session
                self.conn_error = self
                    .last_error
                    .take()
                    .filter(|(_, t)| t.elapsed() < Duration::from_secs(2))
                    .map(|(e, _)| e);
                self.log(tr("[Déconnecté]"));
            }
        }
    }

    // ---- Keyboard ---------------------------------------------------------------

    /// #69: the dialog on top (the one Enter / Escape go to), with its title.
    fn top_dialog(&self) -> Option<(Dlg, String)> {
        if let Some(c) = &self.confirm {
            Some((Dlg::Confirm, format!("{}\n{}", c.title, c.text)))
        } else if self.dry_ask.is_some() {
            Some((Dlg::DryRun, String::new()))
        } else if self.import_plan.is_some() {
            Some((Dlg::Import, String::new()))
        } else if self.port_access.is_some() {
            Some((Dlg::Port, String::new()))
        } else if self.upd.failed.is_some() {
            Some((Dlg::Update, String::new()))
        } else {
            let d = if self.whats_new.is_some() {
                Some(Dlg::WhatsNew)
            } else {
                self.ask_machine().then_some(Dlg::Machine)
            };
            d.map(|d| (d, String::new()))
        }
    }

    /// #69: with a dialog open, Enter / Escape are taken out of the input before anything
    /// is drawn: nothing behind (CYCLE START, RESET, MDI, a focused button) sees them.
    /// Only a plain, non-repeated press counts, and only for a dialog already drawn.
    fn dialog_keys(&mut self, ctx: &egui::Context) {
        self.dlg_key = None;
        let Some(top) = self.top_dialog() else {
            return;
        };
        if tc::keypad_open(ctx) {
            return; // the numeric keypad has its own Enter / Escape
        }
        // an info window (OK only) left open must not steal the keys of a field in use
        if matches!(top.0, Dlg::Update | Dlg::WhatsNew | Dlg::Machine) && ctx.wants_keyboard_input()
        {
            return;
        }
        // the other dialogs have no text field: a field focused behind them lets go
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        let mut k = None;
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key {
                    key: key @ (egui::Key::Enter | egui::Key::Escape),
                    pressed,
                    repeat,
                    modifiers,
                    ..
                } => {
                    if *pressed && !*repeat && modifiers.is_none() && k.is_none() {
                        k = Some(*key == egui::Key::Enter);
                    }
                    false
                }
                _ => true,
            })
        });
        if self.dlg_seen.as_ref() == Some(&top) {
            self.dlg_key = k.map(|k| (top.0, k));
        }
    }

    /// #69: Enter (true) / Escape (false) pressed for this dialog.
    fn dlg_key(&self, d: Dlg) -> Option<bool> {
        self.dlg_key.filter(|x| x.0 == d).map(|x| x.1)
    }

    fn keys(&mut self, ctx: &egui::Context, a: &mut Acts) {
        if tc::keypad_open(ctx) || self.confirm.is_some() {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        // Setting a shortcut (SETTING): the next key is recorded.
        if let Some((act, slot)) = self.key_capture {
            for e in &events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = e
                {
                    self.settings.keys.set(
                        act,
                        slot,
                        Some(keys::Combo::from_event(*key, *modifiers)),
                    );
                    self.key_capture = None;
                    break;
                }
            }
            return;
        }
        let typing = ctx.wants_keyboard_input();
        for e in events {
            let egui::Event::Key {
                key,
                pressed,
                repeat,
                modifiers,
                ..
            } = e
            else {
                continue;
            };
            // placing a VPS block (#34): these keys move / accept / cancel it, nothing else
            if self.placing.is_some() && pressed {
                let k = match key {
                    egui::Key::ArrowUp => Some(UiAct::PlaceMove(-1)),
                    egui::Key::ArrowDown => Some(UiAct::PlaceMove(1)),
                    egui::Key::PageUp => Some(UiAct::PlaceMove(-10)),
                    egui::Key::PageDown => Some(UiAct::PlaceMove(10)),
                    // Ctrl+Enter is CYCLE START; Escape stays RESET (which also cancels)
                    egui::Key::Enter if !repeat && modifiers.is_none() => Some(UiAct::PlaceAccept),
                    _ => None,
                };
                if let Some(k) = k {
                    a.ui.push(k);
                    continue;
                }
            }
            if repeat {
                continue;
            }
            if !pressed {
                // end of the "dead man" continuous jog
                if self.continuous && !typing && self.settings.keys.find_jog_release(key).is_some()
                {
                    a.cmds.push(Cmd::Realtime(rt::JOG_CANCEL));
                }
                continue;
            }
            let Some(act) = self.settings.keys.find(key, modifiers) else {
                continue;
            };
            // While typing, only shortcuts with Ctrl or Alt work.
            if typing && !(modifiers.ctrl || modifiers.command || modifiers.alt) {
                continue;
            }
            if let Some((ax, d)) = self.key_axis(act) {
                a.ui.push(UiAct::Jog(ax, d));
                continue;
            }
            match act {
                keys::Action::Tab(i) => self.screen = MAIN_SCREENS[i as usize].0,
                keys::Action::CycleStart => a.ui.push(UiAct::CycleStart),
                keys::Action::FeedHold => a.cmds.push(Cmd::Realtime(rt::FEED_HOLD)),
                keys::Action::Reset => a.ui.push(UiAct::Reset),
                keys::Action::StepUp => self.step_idx = (self.step_idx + 1).min(4),
                keys::Action::StepDown => self.step_idx = self.step_idx.saturating_sub(1),
                keys::Action::AxisX => self.h_axis = 0,
                keys::Action::AxisY if !self.settings.lathe() => self.h_axis = 1,
                keys::Action::AxisZ => self.h_axis = 2,
                _ => {}
            }
        }
    }

    /// Shortcut to write on a button (empty if the option is off or there is none).
    fn key_label(&self, act: keys::Action) -> String {
        if self.settings.show_keys {
            self.settings.keys.label(act)
        } else {
            String::new()
        }
    }

    /// Writes the shortcut in small text at the bottom of a button.
    fn key_hint(&self, ui: &egui::Ui, r: &egui::Response, act: keys::Action) {
        let k = self.key_label(act);
        if !k.is_empty() {
            ui.painter().text(
                r.rect.center_bottom() - vec2(0.0, 4.0),
                Align2::CENTER_BOTTOM,
                k,
                FontId::proportional(10.5),
                Color32::from_rgb(215, 222, 232),
            );
        }
    }

    // ---- Actions ----------------------------------------------------------------

    fn apply(&mut self, a: Acts, ctx: &egui::Context) {
        // started again from here: the machine no longer depends on the remote (#115)
        #[cfg(not(target_arch = "wasm32"))]
        if !self.remote_acts
            && a.ui
                .iter()
                .any(|u| matches!(u, UiAct::CycleStart | UiAct::Confirm(true)))
        {
            self.remote_sh.local_takes_over();
        }
        for u in a.ui {
            match u {
                UiAct::Connect => self.connect(ctx),
                UiAct::Disconnect if self.working() => self.say_working(),
                UiAct::Disconnect => self.send(Cmd::Disconnect),
                // what is sent now could start later, when the board wakes up
                UiAct::CycleStart if self.silent => self.log(t!(
                    "[CYCLE START refusé : la carte ne répond plus]",
                    "[CYCLE START refused: the controller stopped answering]"
                )),
                UiAct::CycleStart => self.cycle_start(),
                UiAct::DryRun(mm) => {
                    self.settings.dry_z = mm;
                    self.start_dry(mm);
                }
                UiAct::Reset => {
                    if self.streaming {
                        let what = if self.mdi_running { "MDI" } else { "MEMORY" };
                        self.hist(
                            "ARRÊT",
                            0,
                            t!(
                                "RESET pendant le programme ({what})",
                                "RESET while running ({what})"
                            ),
                        );
                    }
                    self.send(Cmd::SoftReset);
                    self.diag.test = None;
                    self.reset_sent = true;
                    self.placing = None;
                    // RESET clears the messages to read (#36); state messages stay while their state lasts
                    self.fault = None;
                    self.start_note = None;
                    self.report_note = None;
                    self.fw_msgs.clear();
                    self.maint_hidden = true;
                    self.atc_fail("RESET");
                    self.routine = None;
                    self.paused = false;
                    // RESET during a pause or its return: stop and cancel, no resume
                    if self.op_pause.take().is_some() {
                        self.hist(
                            "PAUSE",
                            0,
                            t!(
                                "RESET : pause annulée, pas de reprise",
                                "RESET: pause cancelled, no resume"
                            ),
                        );
                    }
                    self.pause_asked = false;
                    self.hold_reset = false;
                }
                UiAct::ToggleSB => {
                    self.sb = !self.sb;
                    self.send_opts();
                }
                UiAct::ToggleOpt => {
                    self.opt = !self.opt;
                    self.send_opts();
                }
                UiAct::ToggleBD => {
                    self.bd = !self.bd;
                    self.send_opts();
                }
                UiAct::OpenBrowser(f) => self.browse(f),
                UiAct::DrawingFile(p) => {
                    self.browser = None;
                    self.vps_load_drawing(&p);
                }
                UiAct::AttachFile(p) => {
                    if !self.report.files.contains(&p) {
                        self.report.files.push(p);
                    }
                    self.browser = None;
                }
                UiAct::OpenFile(p) => {
                    self.browser = None;
                    if self.edit.dirty && self.edit.path.as_ref() != Some(&p) {
                        self.discard_confirm(ConfirmAct::EditOpen(p));
                    } else if self.edit.dirty {
                        // same file, changed in EDIT: MEMORY already holds these changes
                        self.screen = Screen::Memory;
                    } else {
                        self.load_file(&p);
                    }
                }
                UiAct::EditNew => {
                    if self.edit.dirty {
                        self.discard_confirm(ConfirmAct::EditNew);
                    } else {
                        self.edit
                            .set_doc("nouveau.nc".into(), None, String::new(), true);
                    }
                }
                UiAct::EditOpen(p) => {
                    self.browser = None;
                    if self.edit.dirty {
                        self.discard_confirm(ConfirmAct::EditOpen(p));
                    } else {
                        self.edit_open(&p);
                    }
                }
                UiAct::EditSave => match self.edit.path.clone() {
                    Some(p) => self.edit_write(&p),
                    None => self.browse(BrowseFor::SaveAs),
                },
                UiAct::ImportFile(p) => {
                    self.browser = None;
                    self.lp_import(&p, false);
                }
                UiAct::ExportBrowser(src) => {
                    self.browse(BrowseFor::Export);
                    if let Some(b) = &mut self.browser {
                        b.src = Some(src);
                    }
                }
                UiAct::ExportHere(src, dir) => {
                    self.browser = None;
                    self.lp_export(&src, &dir);
                }
                UiAct::GotoProblem(l) => {
                    // EDIT is the MEMORY program
                    self.screen = Screen::Edit;
                    self.edit.goto_line(l);
                }
                UiAct::CommentLine => {
                    if self.streaming {
                        continue;
                    }
                    let e = &mut self.edit;
                    let n = line_of_char(&e.text, e.cursor.1);
                    let mut lines: Vec<String> = e.text.split('\n').map(str::to_string).collect();
                    if let Some(l) = lines.get(n) {
                        let t = l.trim();
                        let already =
                            t.starts_with('(') && t.ends_with(')') && t.matches('(').count() == 1;
                        if !t.is_empty() && !already {
                            // GRBL doesn't accept nested parentheses in a comment
                            let body: String =
                                t.chars().filter(|c| *c != '(' && *c != ')').collect();
                            lines[n] = t!("({body} — désactivé)", "({body} — disabled)");
                            e.replace_text(lines.join("\n"));
                            e.goto_line(n);
                            e.status = t!(
                                "Ligne {} mise en commentaire",
                                "Line {} commented out",
                                n + 1
                            );
                        }
                    }
                }
                UiAct::ViewEmulation => {
                    // modal state rebuilt from the start (active cycle, R, Q, Z...)
                    let e = &self.edit;
                    let n = line_of_char(&e.text, e.cursor.1);
                    let lines: Vec<&str> = e.text.split('\n').collect();
                    let mut t = Translator::new(self.caps.clone()).with_tools(self.tool_radii());
                    t.set_serial(self.settings.serial);
                    if let Some(r) = t.expansion_at(&lines, n) {
                        self.emu_view = Some((n, r));
                    }
                }
                UiAct::Rewind => {
                    if self.streaming || self.routine.is_some() {
                        continue;
                    }
                    // No GRBL reset: motors stay enabled, origins are kept.
                    if self.alarm.is_some() || self.st.state == "Alarm" {
                        self.send(Cmd::Line("$X".into()));
                    }
                    self.alarm = None;
                    self.fault = None;
                    self.paused = false;
                    self.restart_line = 0;
                    self.sent = 0;
                    self.acked = 0;
                    self.exec_line = None;
                    self.exec_seg = 0;
                    self.mem_cache = None;
                    self.log(tr("[Alarmes effacées, programme à la ligne 1]"));
                }
                UiAct::GotoListProg => self.screen = Screen::ListProg,
                UiAct::AskYamlApply => {
                    use crate::core::yaml;
                    match yaml::parse(&self.yaml_text) {
                        Err(e) => {
                            self.yaml_note = Some(t!(
                                "Rien envoyé : ligne {} : {}",
                                "Nothing sent: line {}: {}",
                                e.line + 1,
                                e.msg
                            ))
                        }
                        Ok(ed) => {
                            let d = yaml::diff(&self.yaml, &ed);
                            if !d.unknown.is_empty() {
                                // never sent: a typo would be refused by the board, or worse
                                self.yaml_note = Some(t!(
                                    "Rien envoyé : champ(s) inconnu(s) de la carte : {}",
                                    "Nothing sent: field(s) unknown to the board: {}",
                                    d.unknown.join(", ")
                                ));
                            } else if d.changed.is_empty() {
                                self.yaml_note =
                                    Some(t!("Aucune valeur changée", "No value changed"));
                            } else {
                                let lines: Vec<String> = d
                                    .changed
                                    .iter()
                                    .map(|(p, v)| yaml::set_command(p, v))
                                    .collect();
                                let mut text = t!(
                                    "Envoyer ces {} valeur(s) à la carte ?\n\n",
                                    "Send these {} value(s) to the board?\n\n",
                                    lines.len()
                                );
                                for l in &lines {
                                    text += &format!("    {l}\n");
                                }
                                if !d.missing.is_empty() {
                                    text += &t!(
                                        "\nAbsentes du texte, NON supprimées sur la carte :\n    {}\n",
                                        "\nMissing from the text, NOT removed on the board:\n    {}\n",
                                        d.missing.join("\n    ")
                                    );
                                }
                                text += &t!(
                                    "\nPuis SAVE TO BOARD pour les garder.",
                                    "\nThen SAVE TO BOARD to keep them."
                                );
                                self.confirm = Some(Confirm {
                                    title: t!("Config FluidNC", "FluidNC config"),
                                    text,
                                    action: ConfirmAct::YamlApply(lines),
                                });
                            }
                        }
                    }
                }
                UiAct::AskYamlSave => {
                    let f = self.yaml_file.clone();
                    self.confirm = Some(Confirm {
                        title: t!("Écrire la config sur la carte", "Write the config to the board"),
                        text: t!(
                            "Écrire la configuration en cours dans « {f} » sur la carte ?\n\nEnvoie $CD={f} : le fichier est remplacé, la carte l'utilisera au prochain démarrage.",
                            "Write the running configuration to “{f}” on the board?\n\nSends $CD={f}: the file is replaced, the board will use it at the next start."
                        ),
                        action: ConfirmAct::YamlSave(f),
                    });
                }
                UiAct::OpPause if self.settings.lathe() => self.show_refusal(t!(
                    "PAUSE pas faite pour le tour (le retour monterait en Z) : utiliser SINGLE BLOCK ou FEED HOLD",
                    "PAUSE not made for the lathe (its return goes up in Z): use SINGLE BLOCK or FEED HOLD"
                )),
                UiAct::OpPause => {
                    let can = self.streaming
                        && !self.mdi_running
                        && self.routine.is_none()
                        && self.op_pause.is_none()
                        && !self.paused
                        && !self.pause_asked;
                    if can && matches!(self.st.state.as_str(), "Run" | "Idle") {
                        self.send(Cmd::PauseFile);
                        self.pause_asked = true;
                        let line = self.active_line() + 1;
                        self.log(t!(
                            "[PAUSE demandée (ligne {line}) : arrêt à la fin du bloc]",
                            "[PAUSE asked (line {line}): stop at the end of the block]"
                        ));
                        self.hist(
                            "PAUSE",
                            0,
                            t!(
                                "Pause demandée à la ligne {line}",
                                "Pause asked at line {line}"
                            ),
                        );
                    }
                }
                UiAct::AskSetHome(n) => {
                    // the rule again: the state may have changed since the frame
                    if let HomeSet::Blocked(w) = home_set_rule(
                        self.connected(),
                        self.streaming,
                        &self.st.state,
                        self.homed,
                        self.grbl.get(&22).copied(),
                    ) {
                        self.log(format!("[SET G{n} : {w}]"));
                        continue;
                    }
                    let inch = self.settings.inch;
                    let m = self.st.mpos;
                    self.confirm = Some(Confirm {
                        title: format!("SET G{n} HERE"),
                        text: t!(
                            "Mémoriser la position actuelle comme G{n} ?\n\nPosition machine :\nX {}   Y {}   Z {}\n\nEnvoie G{n}.1 (enregistré dans l'EEPROM du contrôleur).",
                            "Store the current position as G{n}?\n\nMachine position:\nX {}   Y {}   Z {}\n\nSends G{n}.1 (stored in the controller EEPROM).",
                            fmt_len(m[0], inch),
                            fmt_len(m[1], inch),
                            fmt_len(m[2], inch)
                        ),
                        action: ConfirmAct::SetHomePos(n),
                    });
                }
                UiAct::SyncUnits => self.units_pending = true,
                UiAct::VpsPlace(target, title, lines) => {
                    if self.streaming {
                        continue;
                    }
                    // MDI: the VPS block replaces the MDI program (#72), asked first
                    // when its lines were never run
                    if target == PlaceIn::Mdi {
                        self.screen = Screen::Mdi;
                        let cur: Vec<&str> = self
                            .mdi
                            .lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .collect();
                        let run = self.mdi_hist.last().map(String::as_str);
                        if cur.is_empty() || run == Some(cur.join("\n").as_str()) {
                            self.mdi_replace(&title, &lines);
                        } else {
                            self.confirm = Some(Confirm {
                                title: tr("Remplacer le programme MDI ?").into(),
                                text: t!(
                                    "Le programme MDI contient des lignes pas encore exécutées.\n\nLes remplacer par « {title} » ?",
                                    "The MDI program has lines not run yet.\n\nReplace them with “{title}”?"
                                ),
                                action: ConfirmAct::MdiReplace(title, lines),
                            });
                        }
                        continue;
                    }
                    let (empty, at) = match target {
                        PlaceIn::Edit => (
                            self.edit.text.trim().is_empty(),
                            line_of_char(&self.edit.text, self.edit.cursor.1),
                        ),
                        PlaceIn::Mdi => (
                            self.mdi.trim().is_empty(),
                            self.mdi.trim_end_matches('\n').split('\n').count(),
                        ),
                    };
                    self.screen = if target == PlaceIn::Edit {
                        Screen::Edit
                    } else {
                        Screen::Mdi
                    };
                    self.placing = Some(Placing {
                        target,
                        title,
                        lines,
                        at,
                    });
                    // nothing to place it among: inserted right away
                    if empty {
                        self.place_accept();
                    }
                }
                UiAct::PlaceMove(d) => {
                    if let Some(at) = self.placing.as_ref().map(|p| p.at as i64 + d) {
                        self.place_at(at.max(0) as usize);
                    }
                }
                UiAct::PlaceAt(l) => self.place_at(l),
                UiAct::PlaceAccept => self.place_accept(),
                UiAct::PlaceCancel => self.placing = None,
                UiAct::VpsToListProg(name, text) => self.vps_to_list_prog(&name, &text),
                UiAct::PlanPut => self.plan_put(),
                UiAct::PlanFile(p) => {
                    self.browser = None;
                    if let Some(d) = p.parent() {
                        self.settings.last_dir = d.to_string_lossy().to_string();
                    }
                    if self.plan.plan.ops.is_empty() {
                        self.plan_open(&p);
                    } else {
                        self.confirm = Some(Confirm {
                            title: t!("Ouvrir ce plan ?", "Open this plan?"),
                            text: t!(
                                "{}\n\nIl remplace les {} opérations du plan à l'écran.",
                                "{}\n\nIt replaces the {} operations of the plan on screen.",
                                p.display(),
                                self.plan.plan.ops.len()
                            ),
                            action: ConfirmAct::PlanOpen(p),
                        });
                    }
                }
                UiAct::PlanSaveAs(p) => {
                    self.browser = None;
                    if let Some(d) = p.parent() {
                        self.settings.last_dir = d.to_string_lossy().to_string();
                    }
                    if p.exists() {
                        self.confirm = Some(Confirm {
                            title: tr("Remplacer le fichier ?").into(),
                            text: t!(
                                "{}\nexiste déjà.\n\nLe remplacer par le plan à l'écran ?",
                                "{}\nalready exists.\n\nReplace it with the plan on screen?",
                                p.display()
                            ),
                            action: ConfirmAct::PlanSave(p),
                        });
                    } else {
                        self.plan_write(&p);
                    }
                }
                UiAct::PlanSheet => {
                    if let Some(pdf) = self.plan_sheet() {
                        let f = config::dir().join(format!("{}.pdf", self.plan.name));
                        match std::fs::write(&f, pdf) {
                            Ok(()) => {
                                self.browse(BrowseFor::Export);
                                if let Some(b) = &mut self.browser {
                                    b.src = Some(f);
                                }
                            }
                            Err(e) => {
                                self.log(t!("[Export impossible : {e}]", "[Export failed: {e}]"))
                            }
                        }
                    }
                }
                UiAct::SaveAsPath(p) => {
                    self.browser = None;
                    if p.exists() && Some(&p) != self.edit.path.as_ref() {
                        self.confirm = Some(Confirm {
                            title: tr("Remplacer le fichier ?").into(),
                            text: t!(
                                "{}\nexiste déjà.\n\nLe remplacer par le programme d'EDIT ?",
                                "{}\nalready exists.\n\nReplace it with the EDIT program?",
                                p.display()
                            ),
                            action: ConfirmAct::Overwrite(p),
                        });
                    } else {
                        self.edit_write(&p);
                    }
                }
                UiAct::Reload => {
                    if let Some(path) = self.prog.as_ref().and_then(|p| p.path.clone()) {
                        if self.edit.dirty {
                            self.discard_confirm(ConfirmAct::EditOpen(path));
                        } else {
                            self.load_file(&path);
                        }
                    }
                }
                UiAct::PrepareRestart => self.prepare_restart(),
                UiAct::Confirm(false)
                    if matches!(
                        self.confirm.as_ref().map(|c| &c.action),
                        Some(ConfirmAct::WornTool { .. } | ConfirmAct::MissingTool { .. })
                    ) =>
                {
                    if let Some(Confirm { action, .. }) = self.confirm.take() {
                        let (ConfirmAct::WornTool { tool, .. }
                        | ConfirmAct::MissingTool { tool, .. }) = action
                        else {
                            continue;
                        };
                        let worn = matches!(action, ConfirmAct::WornTool { .. });
                        self.abort_at_m6();
                        let m = if worn {
                            t!(
                                "Programme arrêté : outil T{tool} usé",
                                "Program stopped: tool T{tool} worn"
                            )
                        } else {
                            t!(
                                "Programme arrêté : T{tool} n'est pas dans la table d'outils",
                                "Program stopped: T{tool} is not in the tool table"
                            )
                        };
                        self.log(format!("[{m}]"));
                        self.hist("OUTIL", tool, m);
                    }
                }
                UiAct::Confirm(false)
                    if matches!(
                        self.confirm.as_ref().map(|c| &c.action),
                        Some(ConfirmAct::ToolChangeNoHome { .. } | ConfirmAct::AtcFirst { .. })
                    ) =>
                {
                    if let Some(
                        ConfirmAct::ToolChangeNoHome {
                            tool, from_file, ..
                        }
                        | ConfirmAct::AtcFirst {
                            tool, from_file, ..
                        },
                    ) = self.confirm.take().map(|c| c.action)
                    {
                        let w = t!("annulé par l'opérateur", "cancelled by the operator");
                        self.tool_change_refused(tool, from_file, &w);
                    }
                }
                UiAct::Confirm(ok) => {
                    if !ok {
                        // a cancelled start forgets the DRY RUN
                        self.pending_dry = None;
                        self.warm_dry = None;
                    }
                    if let Some(cf) = self.confirm.take() {
                        if ok {
                            match cf.action {
                                ConfirmAct::Close => {
                                    let grbl = self.unsaved().1;
                                    #[cfg(not(target_arch = "wasm32"))]
                                    if self.unsaved().0 > 0 {
                                        self.mach3_save();
                                    }
                                    if grbl > 0 {
                                        self.write_grbl();
                                    }
                                    self.closing = Some(Instant::now());
                                }
                                ConfirmAct::Start => {
                                    let t = self.settings.current_tool;
                                    self.start_file(0, vec![], t);
                                }
                                ConfirmAct::Restart { start, pre, tool } => {
                                    // again: an alarm may have come while the window was open
                                    if !self.restart_refused() {
                                        self.start_file(start, pre, tool)
                                    }
                                }
                                ConfirmAct::StartMdi(lines, text) => self.start_mdi(lines, text),
                                ConfirmAct::MdiReplace(title, lines) => {
                                    self.mdi_replace(&title, &lines)
                                }
                                ConfirmAct::EditNew => self.edit.set_doc(
                                    "nouveau.nc".into(),
                                    None,
                                    String::new(),
                                    true,
                                ),
                                ConfirmAct::EditOpen(p) => self.edit_open(&p),
                                ConfirmAct::Overwrite(p) => self.edit_write(&p),
                                ConfirmAct::Nothing => {}
                                ConfirmAct::PlanNew => {
                                    self.plan.plan.ops.clear();
                                    self.plan.edit = None;
                                    self.plan.name = "plan".into();
                                }
                                ConfirmAct::PlanOpen(p) => self.plan_open(&p),
                                ConfirmAct::PlanSave(p) => self.plan_write(&p),
                                ConfirmAct::PlanOut(n, t) => self.vps_to_list_prog(&n, &t),
                                ConfirmAct::Import(p) => self.lp_import(&p, true),
                                ConfirmAct::Delete(p) => self.lp_delete(&p),
                                ConfirmAct::DeleteMany(v) => self.lp_delete_many(&v),
                                ConfirmAct::Update => self.start_update_install(),
                                ConfirmAct::TorchResume => {
                                    // RESET, or resumed another way, while the window was open
                                    if self.torch_cut {
                                        self.send(Cmd::Realtime(rt::CYCLE_START));
                                    }
                                }
                                ConfirmAct::HoldJog => {
                                    // the hold may have ended while the window was open
                                    if self.hold_jog_ready() {
                                        self.hold_to_pause(true);
                                    }
                                }
                                ConfirmAct::HoldReturn { start, pre, tool } => {
                                    self.hold_resume(start, pre, tool)
                                }
                                ConfirmAct::PauseReturn(lines) => {
                                    if let Some(p) = self.op_pause.as_mut() {
                                        p.returning = true;
                                        let mut steps: Vec<Step> =
                                            lines.into_iter().map(Step::G).collect();
                                        steps.push(Step::Sync);
                                        steps.push(Step::Msg(t!(
                                            "Retour de pause terminé : reprise du programme",
                                            "Pause return done: program resumed"
                                        )));
                                        steps.push(Step::ResumeFile);
                                        self.hist(
                                            "PAUSE",
                                            0,
                                            t!("Retour de pause lancé", "Pause return started"),
                                        );
                                        self.start_routine(
                                            tr("RETOUR DE PAUSE").into(),
                                            steps,
                                            false,
                                        );
                                    }
                                }
                                ConfirmAct::Warmup => {
                                    // the DRY RUN waits for the next CYCLE START (#61)
                                    self.keep_dry();
                                    if let Some(w) = self.warmup_refusal() {
                                        self.log(format!("[{w}]"));
                                        self.hist("MACHINE", 0, w);
                                    } else {
                                        let steps = self.warmup_steps();
                                        let total = routines::dwell_total(&steps);
                                        self.hist(
                                            "MACHINE",
                                            0,
                                            t!(
                                                "Réchauffement machine lancé",
                                                "Machine warm-up started"
                                            ),
                                        );
                                        self.start_routine(
                                            t!("RÉCHAUFFEMENT MACHINE", "MACHINE WARM-UP"),
                                            steps,
                                            false,
                                        );
                                        if self.routine.is_some() {
                                            self.warmup = Some((Instant::now(), total));
                                        }
                                    }
                                }
                                ConfirmAct::WornTool { tool, line } => {
                                    self.hist(
                                        "OUTIL",
                                        tool,
                                        t!(
                                            "T{tool} usé : continué par l'opérateur",
                                            "T{tool} worn: continued by the operator"
                                        ),
                                    );
                                    self.on_m6_table(tool, line);
                                }
                                ConfirmAct::AtcFirst {
                                    tool,
                                    from_file,
                                    inch,
                                } => {
                                    self.atc_seen = true;
                                    self.tool_change(tool, from_file, inch);
                                }
                                ConfirmAct::ToolChangeNoHome {
                                    tool,
                                    from_file,
                                    inch,
                                } => {
                                    self.hist(
                                        "OUTIL",
                                        tool,
                                        t!(
                                            "Changement d'outil T{tool} sans homing : continué par l'opérateur",
                                            "Tool change T{tool} without homing: continued by the operator"
                                        ),
                                    );
                                    self.tool_change_go(tool, from_file, inch);
                                }
                                ConfirmAct::MissingTool { tool, line } => {
                                    self.hist(
                                        "OUTIL",
                                        tool,
                                        t!(
                                            "T{tool} hors table : continué sans correction de longueur par l'opérateur",
                                            "T{tool} not in the table: continued without length offset by the operator"
                                        ),
                                    );
                                    self.on_m6_go(tool, line);
                                }
                                ConfirmAct::ResetWear(t) => {
                                    if let Some(l) = self.shop.tools.get_mut(&t) {
                                        l.cut_s = 0.0;
                                        l.uses = 0;
                                    }
                                    self.shop_dirty = true;
                                    self.hist(
                                        "OUTIL",
                                        t,
                                        t!("Usure de T{t} remise à zéro", "Wear of T{t} reset"),
                                    );
                                }
                                ConfirmAct::RunMacro(n) => self.run_user_macro(n),
                                ConfirmAct::DeleteMacro(n) => self.delete_user_macro(n),
                                ConfirmAct::ClearHistory => {
                                    self.history.clear();
                                    self.hist_sel = None;
                                    self.hist_dirty = true;
                                }
                                ConfirmAct::ResetCounter(c) => {
                                    match c {
                                        Counter::Batch => self.shop.batch = 0,
                                        Counter::Prog => {
                                            if let Some(p) = &self.prog {
                                                self.shop.by_prog.remove(&p.name);
                                            }
                                        }
                                        Counter::Total => {
                                            self.shop.parts = 0;
                                            self.settings.parts = 0;
                                        }
                                    }
                                    self.shop_dirty = true;
                                    self.hist(
                                        "COMPTEUR",
                                        0,
                                        t!("Remise à zéro : {c:?}", "Reset: {c:?}"),
                                    );
                                }
                                ConfirmAct::YamlApply(lines) => {
                                    for l in lines {
                                        self.send(Cmd::Line(l));
                                    }
                                    self.send(Cmd::YamlRead);
                                    self.yaml_note = None;
                                    self.hist(
                                        "RÉGLAGE",
                                        0,
                                        t!(
                                            "Config FluidNC modifiée (éditeur)",
                                            "FluidNC config changed (editor)"
                                        ),
                                    );
                                }
                                ConfirmAct::YamlSave(f) => {
                                    self.send(Cmd::Line(format!("$CD={f}")));
                                    self.log(t!(
                                        "[Config FluidNC écrite dans {f}]",
                                        "[FluidNC config written to {f}]"
                                    ));
                                    self.hist(
                                        "RÉGLAGE",
                                        0,
                                        t!(
                                            "Config FluidNC écrite dans {f}",
                                            "FluidNC config written to {f}"
                                        ),
                                    );
                                }
                                ConfirmAct::SetHomePos(n) => {
                                    self.send(Cmd::Line(format!("G{n}.1")));
                                    // read $# again: the G28 / G30 line is updated
                                    self.send(Cmd::Hidden("$#".into()));
                                    self.log(t!(
                                        "[G{n} mémorisé à la position machine actuelle]",
                                        "[G{n} stored at the current machine position]"
                                    ));
                                }
                                ConfirmAct::Goto(lines) => {
                                    for l in lines {
                                        self.send_mm(l);
                                    }
                                }
                            }
                        }
                    }
                }
                UiAct::Mm(s) => self.send_mm(s),
                UiAct::CheckUpdate => self.start_update_check(),
                UiAct::AskUpdate => {
                    if let Some(l) = self.upd.available().cloned() {
                        if self.working() {
                            self.say_working();
                        } else {
                            let mut lost = String::new();
                            if self.edit.dirty {
                                lost += &t!(
                                    "\n\n⚠ EDIT : le programme n'est pas enregistré, ses changements seront PERDUS.",
                                    "\n\n⚠ EDIT: the program is not saved, its changes will be LOST."
                                );
                            }
                            if self.unsaved() != (0, 0) {
                                lost += &t!(
                                    "\n\n⚠ MACHINE › PARAMETERS : des valeurs ne sont pas enregistrées, elles seront PERDUES.",
                                    "\n\n⚠ MACHINE › PARAMETERS: some values are not saved, they will be LOST."
                                );
                            }
                            self.confirm = Some(Confirm {
                                title: format!("UPDATE {}", l.version),
                                text: t!(
                                    "Installer VANADIUM NC {} (version actuelle {}) et redémarrer ?\n\nLa machine sera déconnectée ; les réglages sont gardés.{lost}",
                                    "Install VANADIUM NC {} (current version {}) and restart?\n\nThe machine will be disconnected; settings are kept.{lost}",
                                    l.version,
                                    update::VERSION
                                ),
                                action: ConfirmAct::Update,
                            });
                        }
                    }
                }
                UiAct::SlowRapid(v) => {
                    self.rapid5 = v.is_some();
                    self.send(Cmd::SlowRapid(v));
                }
                UiAct::Goto(lines) => {
                    for l in lines {
                        self.send_mm(l);
                    }
                }
                UiAct::AtcTell(t) => self.atc_tell(t),
                UiAct::AtcPocket(n) => self.atc_pocket(n),
                UiAct::ToolChange(t) => self.tool_change(t, false, None),
                UiAct::NextTool => {
                    let mut nums: Vec<u32> = self.tools.iter().map(|t| t.num).collect();
                    nums.sort();
                    nums.dedup();
                    let cur = self.settings.current_tool;
                    if let Some(n) = nums.iter().find(|&&n| n > cur).or(nums.first()).copied() {
                        self.tool_change(n, false, None);
                    }
                }
                UiAct::Measure(i) => self.measure_tool(i),
                UiAct::ToolsChanged => {
                    self.recheck_mem();
                    self.edit_checked = None;
                    self.sub_cache = None;
                    self.sub_tr = None;
                    let (rapid, serial, k, tools) = (
                        self.settings.rapid,
                        self.settings.serial,
                        self.kin(),
                        self.tool_radii(),
                    );
                    if let Some(p) = self.prog.as_mut() {
                        p.an = gcode::analyze_tools(&p.clean, rapid, k, serial, Some(&tools));
                    }
                    self.mem_cache = None;
                    self.mdi_an = None;
                    (self.vps_cache, self.plan.made) = (None, None);
                }
                UiAct::AddTool => {
                    let n = self.tools.iter().map(|t| t.num).max().unwrap_or(0) + 1;
                    self.tools.push(Tool {
                        num: n,
                        desc: String::new(),
                        dia: 6.0,
                        h: 0.0,
                        flutes: 2,
                        material: "Carbure".into(),
                        dia_wear: 0.0,
                        h_wear: 0.0,
                        cut_len: 0.0,
                        stick: 0.0,
                    });
                }
                UiAct::RemoveTool(i) => {
                    if i < self.tools.len() {
                        self.tools.remove(i);
                    }
                }
                UiAct::RunProbe => self.run_probe(),
                UiAct::AbortRoutine => {
                    self.routine = None;
                    self.send(Cmd::SoftReset);
                    self.reset_sent = true;
                    self.log(tr("[Routine annulée : RESET]"));
                }
                UiAct::ReadEnvelope => {
                    let mut ok = false;
                    for k in 0..3 {
                        if let Some(v) = self.grbl.get(&(130 + k as u32)) {
                            self.settings.env_min[k] = -v;
                            self.settings.env_max[k] = 0.0;
                            ok = true;
                        }
                    }
                    self.log(if ok {
                        tr("[Course machine lue de $130 à $132]")
                    } else {
                        tr("[Réglages $130 à $132 pas encore reçus]")
                    });
                }
                UiAct::TakeTc => self.settings.tc_pos = self.st.mpos,
                UiAct::Jog(ax, d) => self.key_jog(ax, d),
                UiAct::ResetZref => self.settings.z_ref = None,
                UiAct::AskResetWear(t) => {
                    self.confirm = Some(Confirm {
                        title: t!("Usure de T{t}", "Wear of T{t}"),
                        text: t!("Remettre à zéro l'usure de T{t} (temps de coupe et utilisations) ?\nÀ faire après avoir changé la fraise.", "Reset the wear of T{t} (cutting time and uses)?\nDo it after changing the cutter."),
                        action: ConfirmAct::ResetWear(t),
                    });
                }
                UiAct::ResetParts(c) => {
                    let what = match c {
                        Counter::Batch => t!(
                            "le lot ({} pièces)",
                            "the batch ({} parts)",
                            self.shop.batch
                        ),
                        Counter::Prog => t!(
                            "le compteur du programme « {} »",
                            "the counter of “{}”",
                            self.prog.as_ref().map_or(String::new(), |p| p.name.clone())
                        ),
                        Counter::Total => t!(
                            "le compteur total ({} pièces)",
                            "the total counter ({} parts)",
                            self.shop.parts
                        ),
                    };
                    self.confirm = Some(Confirm {
                        title: t!("Remise à zéro", "Reset"),
                        text: t!("Remettre à zéro {what} ?", "Reset {what}?"),
                        action: ConfirmAct::ResetCounter(c),
                    });
                }
                UiAct::ClearHistory => {
                    self.confirm = Some(Confirm {
                        title: t!("Effacer l'historique", "Clear the history"),
                        text: t!("Effacer les {} entrées de l'historique ?\n(EXPORT CSV d'abord pour les garder.)", "Clear the {} history entries?\n(EXPORT CSV first to keep them.)", self.history.len()),
                        action: ConfirmAct::ClearHistory,
                    });
                }
                UiAct::WarmupSkip => {
                    self.confirm = None;
                    self.warmup_skipped = true;
                    self.hist(
                        "MACHINE",
                        0,
                        t!(
                            "Réchauffement machine ignoré par l'opérateur",
                            "Machine warm-up skipped by the operator"
                        ),
                    );
                    // like after the warm-up: CYCLE START again starts the program (#42),
                    // a DRY RUN stays a DRY RUN (#61)
                    self.keep_dry();
                }
                UiAct::MaintDone(i) => {
                    if let Some(name) = self.shop.maint.get(i).map(|m| m.name.clone()) {
                        self.shop.maint_done(i, crate::shop::unix_now());
                        self.shop_dirty = true;
                        self.hist("ENTRETIEN", 0, t!("Fait : {name}", "Done: {name}"));
                    }
                }
                UiAct::ExportHistory => {
                    // dated copy in the data folder, then the export browser (USB key...)
                    let dir = crate::shop::data_dir(&self.settings.data_dir);
                    let f = dir.join(format!(
                        "historique-{}.csv",
                        crate::shop::now_local().replace([' ', ':'], "-")
                    ));
                    match crate::shop::atomic_write(&f, &crate::shop::hist_to_csv(&self.history)) {
                        Ok(()) => {
                            self.lp.msg =
                                t!("Historique écrit : {}", "History written: {}", f.display());
                            self.browse(BrowseFor::Export);
                            if let Some(b) = &mut self.browser {
                                b.src = Some(f);
                            }
                        }
                        Err(e) => self.log(t!("[Export impossible : {e}]", "[Export failed: {e}]")),
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                UiAct::Mach3File(p) => {
                    self.browser = None;
                    self.mach3_import(&p);
                }
                #[cfg(not(target_arch = "wasm32"))]
                UiAct::Mach3Save => self.mach3_save(),
                #[cfg(not(target_arch = "wasm32"))]
                UiAct::Mach3Export => match self.mach3_export(&config::dir()) {
                    Ok(f) => {
                        self.browse(BrowseFor::Export);
                        if let Some(b) = &mut self.browser {
                            b.src = Some(f);
                        }
                    }
                    Err(e) => self.mach3_notes = vec![e],
                },
                #[cfg(target_arch = "wasm32")]
                UiAct::Mach3File(_) | UiAct::Mach3Save | UiAct::Mach3Export => {}
                UiAct::Close => self.ask_close(),
                UiAct::Fullscreen => self.fullscreen(ctx),
                UiAct::WriteGrbl => self.write_grbl(),
                UiAct::RevertGrbl => self.grbl_edit = self.grbl.clone(),
                UiAct::ExportParams => {
                    match self.write_params(&config::dir(), "vanadium-parametres") {
                        // dated file in the settings folder, then COPY OUT (USB key...)
                        Ok(f) => {
                            self.log(t!(
                                "[Paramètres exportés : {}]",
                                "[Parameters exported: {}]",
                                f.display()
                            ));
                            self.browse(BrowseFor::Export);
                            if let Some(b) = &mut self.browser {
                                b.src = Some(f);
                            }
                        }
                        Err(e) => self.log(t!("[Export impossible : {e}]", "[Export failed: {e}]")),
                    }
                }
                UiAct::ImportParams => self.browse(BrowseFor::Params),
                UiAct::ParamsFile(p) => {
                    self.browser = None;
                    match std::fs::read_to_string(&p)
                        .map_err(|e| e.to_string())
                        .and_then(|t| backup::Bundle::parse(&t))
                    {
                        Ok(bundle) => self.import_plan = Some(ImportPlan::new(p, bundle)),
                        Err(e) => self.log(t!(
                            "[Import impossible ({}) : {e}]",
                            "[Import failed ({}): {e}]",
                            p.display()
                        )),
                    }
                }
                UiAct::ApplyImport => {
                    if let Some(plan) = self.import_plan.take() {
                        let done = self.apply_import(&plan, &config::dir());
                        for l in &done {
                            self.log(format!("[{l}]"));
                        }
                        self.hist(
                            "SYSTÈME",
                            0,
                            t!(
                                "Paramètres importés depuis {} : {}",
                                "Parameters imported from {}: {}",
                                plan.path.display(),
                                done.join(" · ")
                            ),
                        );
                    }
                }
                UiAct::ExportGrbl => {
                    let secs = web_time::SystemTime::now()
                        .duration_since(web_time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let path = config::dir().join(format!("grbl-parametres-{secs}.txt"));
                    let text: String = self
                        .grbl
                        .iter()
                        .map(|(k, v)| format!("${k}={}\n", fmt_param(*v)))
                        .collect();
                    let res = std::fs::create_dir_all(config::dir())
                        .and_then(|_| std::fs::write(&path, text));
                    match res {
                        Ok(()) => self.log(t!(
                            "[Copie des paramètres : {}]",
                            "[Parameter copy: {}]",
                            path.display()
                        )),
                        Err(e) => self.log(t!("[Copie impossible : {e}]", "[Copy failed: {e}]")),
                    }
                }
            }
        }
        for c in a.cmds {
            let jog = matches!(&c, Cmd::Wheel { .. })
                || matches!(&c, Cmd::Line(l) if l.starts_with("$J"));
            if jog && !self.jog_gate() {
                continue;
            }
            if self.atc_blocks(&c) {
                self.show_refusal(t!(
                    "Changement d'outil en cours : FEED HOLD et corrections bloqués. Danger : RESET ou arrêt d'urgence.",
                    "Tool change running: FEED HOLD and overrides blocked. Danger: RESET or E-stop."
                ));
                continue;
            }
            if let Cmd::Line(l) = &c {
                self.note_homing(l);
            }
            self.guess_from(&c);
            self.send(c);
        }
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

const AXIS_COL: [Color32; 6] = [
    Color32::from_rgb(240, 95, 95),
    Color32::from_rgb(95, 215, 115),
    Color32::from_rgb(95, 155, 255),
    // A, B, C
    Color32::from_rgb(245, 170, 60),
    Color32::from_rgb(215, 125, 235),
    Color32::from_rgb(80, 210, 200),
];

fn head(t: &str) -> RichText {
    RichText::new(t).size(13.0).strong().color(DIM)
}

/// Small statistic: label above, value below.
fn stat(ui: &mut egui::Ui, label: &str, value: String, col: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(egui::Label::new(head(label)).extend());
        ui.add(egui::Label::new(RichText::new(value).monospace().size(18.0).color(col)).extend());
    });
}

/// Letter of an axis on a plate of its color.
fn axis_tile(p: &egui::Painter, r: Rect, name: &str, axis: usize) {
    let col = metal::shade(AXIS_COL[axis], -0.45);
    p.add(metal::key(r, 9.0, col, false, false, false));
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        name,
        metal::strong(p.ctx(), r.height() * 0.7),
        Color32::WHITE,
    );
}

fn vsep(ui: &mut egui::Ui, h: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(9.0, h), Sense::hover());
    ui.painter().line_segment(
        [r.center_top(), r.center_bottom()],
        Stroke::new(1.0_f32, LINE),
    );
}

/// MEM screen tile: big value, gauge, detail lines.
/// Torch height control of the board: arc voltage and what it does.
fn thc_text(volts: f64, flags: &str) -> String {
    let what = if flags.contains('R') {
        t!("suit la tôle", "following the sheet")
    } else if flags.contains(['V', 'H']) {
        t!("bloqué", "locked")
    } else if flags.contains('E') {
        t!("prêt", "ready")
    } else {
        t!("arrêté", "off")
    };
    t!("THC : {volts:.1} V · {what}", "THC: {volts:.1} V · {what}")
}

fn tile(
    ui: &mut egui::Ui,
    title: &str,
    value: &str,
    unit: &str,
    vcol: Color32,
    gauge: Option<(f32, Color32)>,
    lines: &[(String, Color32)],
) {
    tc::card(ui, title, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(value)
                    .monospace()
                    .size(30.0)
                    .strong()
                    .color(vcol),
            );
            ui.label(RichText::new(unit).size(14.0).color(DIM));
        });
        match gauge {
            Some((f, c)) => {
                tc::bar(ui, f, 6.0, c);
            }
            None => {
                ui.allocate_exact_size(vec2(1.0, 6.0), Sense::hover());
            }
        }
        for (l, c) in lines {
            ui.label(RichText::new(l).size(14.5).color(*c));
        }
    });
}

fn chip(ui: &mut egui::Ui, text: &str, col: Color32) {
    egui::Frame::none()
        .fill(CARD_HI)
        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .monospace()
                    .size(15.0)
                    .strong()
                    .color(col),
            );
        });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame(ctx);
    }
}

impl App {
    /// One frame of the interface (also drawn off-screen by the capture mode).
    pub fn frame(&mut self, ctx: &egui::Context) {
        crate::i18n::set_english(self.settings.english);
        // #37: a smaller window shrinks the whole interface instead of cutting it
        let size = ctx.screen_rect().size() * ctx.zoom_factor();
        let z = if self.splash_done || self.connected() {
            fit_zoom(size, self.caps.axis_list().len())
        } else {
            // the start screen has little to show: bigger
            (size.x / 1000.0).min(size.y / 640.0).min(3.0)
        };
        if (z - ctx.zoom_factor()).abs() > 0.002 {
            ctx.set_zoom_factor(z);
        }
        self.poll_events();
        #[cfg(not(target_arch = "wasm32"))]
        self.remote_tick(ctx);
        self.window_tick(ctx);
        self.diag_tick(ctx);
        self.tick_routine();
        self.atc_tick();

        self.wheel_guard(ctx);
        self.follow_units();
        if self.routine.is_none() {
            self.warmup = None;
        }
        for w in self.refused.take() {
            self.log(format!("[{w}]"));
            self.hist("PAUSE", 0, w);
        }
        self.recheck_edit();
        self.sync_mem_from_edit();
        self.refresh_sub_cache();
        self.sync_units();
        self.poll_report(ctx);
        self.poll_update(ctx);
        self.apply_auto_limits();
        if self.reanalyze && self.kin().is_some() {
            self.reanalyze = false;
            let k = self.kin();
            let (rapid, serial, tools) =
                (self.settings.rapid, self.settings.serial, self.tool_radii());
            if let Some(p) = self.prog.as_mut() {
                p.an = gcode::analyze_tools(&p.clean, rapid, k, serial, Some(&tools));
                self.mem_cache = None;
            }
            self.mdi_an = None;
            (self.vps_cache, self.plan.made) = (None, None);
        }
        match &self.routine {
            Some(r) => self.routine_total = self.routine_total.max(r.steps.len()),
            None => self.routine_total = 0,
        }
        let (plasma, lathe) = (self.settings.plasma(), self.settings.lathe());
        self.keep_radius();
        for g in [
            &mut self.gfx,
            &mut self.mem_gfx,
            &mut self.mdi_gfx,
            &mut self.vps_gfx,
            &mut self.lp.gfx,
            &mut self.help.gfx,
        ] {
            g.lock_top(plasma || lathe);
            g.side = lathe;
        }
        let mut a = Acts::default();
        self.dialog_keys(ctx);
        if !self.splash_done {
            if self.connected() {
                self.splash_done = true;
            } else {
                self.splash(ctx, &mut a);
                self.help_window(ctx);
                // CONNECT is on this screen: a port refused by Linux comes back here
                self.port_access_window(ctx);
                // only this window is drawn here
                self.dlg_seen = self.top_dialog().filter(|d| d.0 == Dlg::Port);
                self.apply(a, ctx);
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
        }
        self.keys(ctx, &mut a);
        if self.home_lamp().is_some() {
            ctx.request_repaint_after(Duration::from_millis(250)); // the lamp flashes
        }
        let bar_y = self.top_bar(ctx, &mut a);
        self.bottom_panel(ctx, &mut a);
        // after the bottom panel: the column of mode keys sits between the top bar and the panel
        self.nav_bar(ctx);
        self.probes.clear();
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(tc::BG).inner_margin(10.0))
            .show(ctx, |ui| {
                self.page_rect = ui.max_rect();
                self.page_over = 0.0;
                // Program running (CYCLE START): nothing can be changed, only viewed (message in the zone, #36).
                let lock = self.streaming;
                match self.screen {
                    // the width these pages need for themselves (tool bar, keyboard)
                    Screen::Edit => {
                        self.beside_cockpit(ui, 975.0, |s, ui| s.screen_edit(ui, &mut a))
                    }
                    Screen::Memory => self.screen_memory(ui, &mut a),
                    Screen::Mdi => {
                        self.beside_cockpit(ui, 1130.0, |s, ui| s.screen_mdi(ui, &mut a))
                    }
                    Screen::Jog => self.screen_jog(ui, &mut a),
                    Screen::Offset => {
                        ui.add_enabled_ui(!lock, |ui| self.screen_offset(ui, &mut a));
                    }
                    Screen::Tool => {
                        ui.add_enabled_ui(!lock, |ui| self.screen_tools(ui, &mut a));
                    }
                    Screen::Vps => {
                        ui.add_enabled_ui(!lock, |ui| self.screen_vps(ui, &mut a));
                    }
                    Screen::ListProg => self.screen_listprog(ui, &mut a),
                    Screen::Machine => self.screen_machine_tab(ui, &mut a),
                }
                let over = ui.min_rect().right() - self.page_rect.right();
                self.page_over = self.page_over.max(over);
            });
        // over the panels: the state of the machine, read from the other end of the shop
        let scr = ctx.screen_rect();
        metal::state_line(
            &ctx.layer_painter(egui::LayerId::background()),
            bar_y - 2.0,
            scr.left(),
            scr.right(),
            scr.left() + 28.0,
            self.state_color(),
        );
        self.windows(ctx, &mut a);
        tc::keypad_window(ctx);
        self.apply(a, ctx);
        // placing a VPS block: cancelled when leaving its page or when a program runs (#34)
        if let Some(p) = &self.placing {
            let page = if p.target == PlaceIn::Edit {
                Screen::Edit
            } else {
                Screen::Mdi
            };
            if self.screen != page || self.streaming {
                self.placing = None;
            }
        }

        // regular $# on the screens that show offsets
        let idle = self.st.state == "Idle" || self.st.state == "Alarm";
        if self.connected()
            && idle
            && (self.screen == Screen::Offset
                || (self.screen == Screen::Machine && self.mach_sub == MachSub::Current)
                || (self.screen == Screen::Vps && self.vps_tab == VpsTab::Probe))
            && self.last_offsets_req.elapsed() > Duration::from_secs(2)
        {
            self.send(Cmd::Hidden("$#".into()));
            self.last_offsets_req = Instant::now();
        }
        self.autosave();
        self.shop_tick();
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

impl App {
    // ---- Bars and panels ---------------------------------------------------------

    /// Machine state block, in the state color (Idle, Run, Hold, Alarm...).
    fn state_block(&self, ui: &mut egui::Ui) {
        let state = if self.st.sub.is_empty() {
            self.st.state.clone()
        } else {
            format!("{}:{}", self.st.state, self.st.sub)
        };
        let state = if !self.connected() {
            "OFFLINE".to_string()
        } else if self.silent {
            "NO REPLY".to_string()
        } else {
            state
        };
        let col = self.state_color();
        let (rect, _) = ui.allocate_exact_size(vec2(170.0, 36.0), Sense::hover());
        let p = ui.painter();
        p.add(metal::plate(
            rect,
            18.0,
            metal::shade(col, 0.12),
            metal::shade(col, -0.12),
            Stroke::new(1.0_f32, metal::shade(col, 0.35)),
        ));
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            state.to_uppercase(),
            metal::strong(ui.ctx(), 21.0),
            metal::ink(col),
        );
    }

    /// Color of the machine state: the badge and the line under the top bar.
    fn state_color(&self) -> Color32 {
        if !self.connected() {
            theme::GRIS
        } else if self.silent {
            theme::ETAT_ALARME
        } else {
            theme::couleur_etat(&self.st.state)
        }
    }

    /// Name of the active page, shown in the middle of the top bar.
    fn page_title(&self) -> String {
        let name = MAIN_SCREENS
            .iter()
            .find(|(s, _)| *s == self.screen)
            .map_or("", |(_, l)| l);
        if self.screen == Screen::Machine {
            let sub = MACH_SUBS
                .iter()
                .find(|(s, _)| *s == self.mach_sub)
                .map_or("", |(_, l)| l);
            format!("{name}  ›  {sub}")
        } else {
            name.to_string()
        }
    }

    /// Top bar. Row 1: logo · active page · state and unit.
    /// Row 2: RESET ALARM, connection, SINGLE BLOCK / OPTION STOP / BLOCK DELETE.
    /// Lamp next to the logo (#56): homing needed (flashes, touch = $H), homing running
    /// (steady), or $22=0 in alarm (touch = $X). None: nothing to show.
    fn home_lamp(&self) -> Option<HomeLamp> {
        if !self.connected() || !self.grbl_ready || !self.settings.power_up {
            return None;
        }
        if self.st.state == "Home" {
            return Some(HomeLamp::Running);
        }
        if self.grbl.get(&22).is_some_and(|v| *v == 0.0) {
            return (self.st.state == "Alarm").then_some(HomeLamp::Unlock);
        }
        (!self.homed).then_some(HomeLamp::Needed)
    }

    fn home_lamp_button(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let Some(l) = self.home_lamp() else { return };
        ui.add_space(10.0);
        let on = (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0;
        let (label, fill, tip) = match l {
            HomeLamp::Needed => (
                "ZERO RET",
                if on { AMBER } else { CARD_HI },
                t!("Homing requis : touche pour faire le retour machine ($H). Dégage la zone d'abord.", "Homing needed: touch to home the machine ($H). Clear the area first."),
            ),
            HomeLamp::Running => ("ZERO RET", AMBER, t!("Retour machine en cours…", "Homing in progress…")),
            HomeLamp::Unlock => (
                "UNLOCK",
                if on { AMBER } else { CARD_HI },
                t!("Homing désactivé ($22=0) : vérifie la position, puis touche pour déverrouiller ($X).", "Homing disabled ($22=0): check the position, then touch to unlock ($X)."),
            ),
        };
        let r =
            tc::btn(ui, label, vec2(120.0, 36.0), fill, l != HomeLamp::Running).on_hover_text(tip);
        if r.clicked() {
            let cmd = if l == HomeLamp::Unlock { "$X" } else { "$H" };
            a.cmds.push(Cmd::Line(cmd.into()));
            self.log(t!("[{label} : {cmd} envoyé]", "[{label}: {cmd} sent]"));
        }
    }

    /// Returns the y of its bottom edge.
    fn top_bar(&mut self, ctx: &egui::Context, a: &mut Acts) -> f32 {
        let c = self.connected();
        let frame = egui::Frame::none()
            .fill(tc::PANEL)
            .inner_margin(egui::Margin::symmetric(10.0, 8.0));
        let bar = egui::TopBottomPanel::top("top").frame(frame).show_separator_line(false).show(ctx, |ui| {
            // the font before `fonts`: both lock the context
            let title_font = metal::strong(ui.ctx(), 26.0);
            let title_w = ui.fonts(|f| f.layout_no_wrap(self.page_title().to_string(), title_font, TEXT).size().x);
            let mut keys_left = f32::MAX;
            let row = ui.horizontal(|ui| {
                ui.add(egui::Image::new(egui::include_image!("../assets/vanadium-bandeau-sombre.png")).fit_to_exact_size(vec2(36.0 * 1040.0 / 200.0, 36.0)));
                if let Some(m) = self.settings.machine {
                    machine_badge(ui, m);
                }
                self.home_lamp_button(ui, a);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    self.window_keys(ui, a);
                    ui.add_space(8.0);
                    // display + machine mode (G20 / G21, sent as soon as it is idle)
                    if tc::choice(ui, &mut self.settings.inch, true, "INCH", vec2(74.0, 36.0)) | tc::choice(ui, &mut self.settings.inch, false, "MM", vec2(54.0, 36.0)) {
                        self.units_pending = true;
                    }
                    ui.add_space(8.0);
                    self.state_block(ui);
                    ui.add_space(8.0);
                    if let Some(l) = self.upd.available().cloned() {
                        if tc::btn(ui, &format!("UPDATE {}", l.version), vec2(140.0, 36.0), GREEN, self.upd.installing.is_none())
                            .on_hover_text(t!("Nouvelle version disponible : l'installer et redémarrer", "New version available: install it and restart"))
                            .clicked()
                        {
                            a.ui.push(UiAct::AskUpdate);
                        }
                        ui.add_space(6.0);
                    }
                    let fill = if self.help.open { tc::ACCENT_BG } else { CARD_HI };
                    if tc::btn(ui, "HELP", vec2(92.0, 36.0), fill, true)
                        .on_hover_text(t!("Aide de cet écran, ou du code de la ligne du curseur (EDIT, MEMORY)", "Help on this screen, or on the code of the cursor line (EDIT, MEMORY)"))
                        .clicked()
                    {
                        if self.help.open {
                            self.help.open = false;
                        } else {
                            self.help_here();
                        }
                    }
                    ui.add_space(6.0);
                    let fill = if self.report.open { tc::ACCENT_BG } else { CARD_HI };
                    if tc::btn(ui, "🐞 REPORT", vec2(118.0, 36.0), fill, true)
                        .on_hover_text(t!("Signaler un bug ou demander une fonction sur GitHub", "Report a bug or request a feature on GitHub"))
                        .clicked()
                    {
                        self.report.open = !self.report.open;
                    }
                    keys_left = ui.min_rect().left();
                    // version of the software, left of REPORT (#35), only if it stays clear
                    // of the page title drawn at the center of the bar
                    // BETA (#44): new software, not tested on every machine yet
                    let ver = format!("v{}", update::VERSION);
                    let ver_w = ui.fonts(|f| f.layout_no_wrap(format!("{ver} BETA"), FontId::proportional(14.0), DIM).size().x);
                    let title_right = ui.ctx().screen_rect().center().x + title_w / 2.0;
                    if ui.available_rect_before_wrap().right() - ver_w - 16.0 > title_right {
                        ui.label(RichText::new("BETA").size(14.0).strong().color(tc::LAMP)).on_hover_text(beta_hint());
                        ui.label(RichText::new(ver).size(14.0).color(DIM));
                    }
                });
            });
            let r = row.response.rect;
            // a long title moves left of the keys
            let x = r.center().x.min(keys_left - 14.0 - title_w / 2.0);
            ui.painter().text(pos2(x, r.center().y), Align2::CENTER_CENTER, self.page_title(), metal::strong(ui.ctx(), 26.0), TEXT);
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let can_rw = c && !self.streaming && self.routine.is_none();
                if tc::btn(ui, "↺ RESET\nALARM + LINE 1", vec2(150.0, 40.0), theme::ACIER, can_rw)
                    .on_hover_text(tr("Efface les alarmes ($X) et remet le programme à la ligne 1, sans couper les moteurs (les origines sont gardées)"))
                    .clicked()
                {
                    a.ui.push(UiAct::Rewind);
                }
                vsep(ui, 40.0);
                if c {
                    tc::dot(ui, theme::ETAT_RUN);
                    ui.label(RichText::new(&self.port).strong().size(16.0).color(TEXT));
                    if tc::btn(ui, "DISCONNECT", vec2(140.0, 40.0), CARD_HI, !self.streaming).clicked() {
                        a.ui.push(UiAct::Disconnect);
                    }
                } else {
                    self.port_picker(ui, a);
                }
                vsep(ui, 40.0);
                let (sb, opt, bd) = (self.sb, self.opt, self.bd);
                if tc::lamp(ui, "SINGLE BLOCK", sb, vec2(148.0, 40.0)).on_hover_text(tr("Une ligne à la fois")).clicked() {
                    a.ui.push(UiAct::ToggleSB);
                }
                if tc::lamp(ui, "OPTION STOP", opt, vec2(142.0, 40.0)).on_hover_text(tr("Arrêt aux M01")).clicked() {
                    a.ui.push(UiAct::ToggleOpt);
                }
                if tc::lamp(ui, "BLOCK DELETE", bd, vec2(148.0, 40.0)).on_hover_text(tr("Saute les lignes /")).clicked() {
                    a.ui.push(UiAct::ToggleBD);
                }
                ui.add_space(8.0);
                self.notes_zone(ui);
            });
        });
        bar.response.rect.bottom()
    }

    /// Close and full screen, right to left. The browser has its own.
    fn window_keys(&self, ui: &mut egui::Ui, a: &mut Acts) {
        if cfg!(target_arch = "wasm32") {
            return;
        }
        for (icon, act, tip) in [
            (
                "CLOSE",
                UiAct::Close,
                t!(
                    "Fermer VANADIUM : tous les réglages sont enregistrés",
                    "Close VANADIUM: every setting is saved"
                ),
            ),
            (
                "FULL",
                UiAct::Fullscreen,
                t!("Plein écran (F11)", "Full screen (F11)"),
            ),
        ] {
            let r = tc::btn(ui, "", vec2(46.0, 36.0), CARD_HI, true).on_hover_text(tip);
            metal::icon(ui.painter(), icon, r.rect.center(), TEXT);
            if r.clicked() {
                a.ui.push(act);
            }
        }
    }

    fn fullscreen(&mut self, ctx: &egui::Context) {
        // the window manager can also leave the full screen
        let now = ctx.input(|i| i.viewport().fullscreen);
        self.settings.fullscreen = !now.unwrap_or(self.settings.fullscreen);
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.settings.fullscreen));
    }

    /// Full screen of the last time, F11, and the closing of the window (its own button too).
    fn window_tick(&mut self, ctx: &egui::Context) {
        if cfg!(target_arch = "wasm32") || self.dry {
            return;
        }
        if !std::mem::replace(&mut self.window_ready, true) && self.settings.fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        if self.key_capture.is_none() && ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.fullscreen(ctx);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.closed {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.ask_close();
        }
        self.close_tick();
        if self.closed {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.closing.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    /// Machine settings typed and not saved: (Mach3, GRBL).
    fn unsaved(&self) -> (usize, usize) {
        #[cfg(target_arch = "wasm32")]
        return (
            0,
            if self.connected() {
                self.grbl_changed()
            } else {
                0
            },
        );
        #[cfg(not(target_arch = "wasm32"))]
        let mach3 = self.mach3_changed().len();
        // a Mach3 board also lists its settings as $n: counted once
        #[cfg(not(target_arch = "wasm32"))]
        let grbl = if self.mach3() { 0 } else { self.grbl_changed() };
        #[cfg(not(target_arch = "wasm32"))]
        (mach3, if self.connected() { grbl } else { 0 })
    }

    fn grbl_changed(&self) -> usize {
        self.grbl_edit
            .iter()
            .filter(|(k, v)| self.grbl.get(*k).is_some_and(|g| (*g - **v).abs() > 1e-9))
            .count()
    }

    fn write_grbl(&mut self) {
        let changes: Vec<(u32, f64)> = self
            .grbl_edit
            .iter()
            .filter(|(k, v)| self.grbl.get(*k).is_some_and(|g| (*g - **v).abs() > 1e-9))
            .map(|(k, v)| (*k, *v))
            .collect();
        // homing first: GRBL refuses $20=1 without it
        let (first, rest): (Vec<_>, Vec<_>) =
            changes.iter().partition(|(k, v)| *k == 22 && *v != 0.0);
        for (k, v) in first.into_iter().chain(rest) {
            self.send(Cmd::Line(format!("${k}={}", fmt_param(v))));
        }
        self.send(Cmd::Hidden("$$".into()));
        self.log(t!(
            "[{} paramètre(s) machine écrit(s)]",
            "[{} machine parameter(s) written]",
            changes.len()
        ));
    }

    /// The machine moves or something is on: the board would go on without the software.
    /// One that stopped answering must not keep the window open.
    fn working(&self) -> bool {
        let st = &self.st;
        self.connected()
            && !self.silent
            && (self.streaming
                || self.routine.is_some()
                || ["Run", "Jog", "Home", "Hold"]
                    .iter()
                    .any(|s| st.state.starts_with(s))
                || self.diag.test.is_some()
                || st.acc.contains(['S', 'C', 'F', 'M']))
    }

    fn say_working(&mut self) {
        self.show_refusal(t!(
            "Refusé : la machine travaille, ou la broche ou l'arrosage est en marche. Arrête-les d'abord (RESET).",
            "Refused: the machine is working, or the spindle or the coolant is on. Stop them first (RESET)."
        ));
    }

    /// Close: refused while the machine works, asked when something is not saved.
    fn ask_close(&mut self) {
        if self.working() {
            return self.say_working();
        }
        if self.confirm.is_some() || self.closing.is_some() {
            return;
        }
        let (mach3, grbl) = self.unsaved();
        let mut l = Vec::new();
        if mach3 > 0 {
            l.push(t!(
                "- Machine Mach3 : {mach3} valeur(s) modifiée(s) seront ENREGISTRÉES",
                "- Mach3 machine: {mach3} changed value(s) will be SAVED"
            ));
        }
        if grbl > 0 {
            l.push(t!(
                "- Carte GRBL : {grbl} paramètre(s) modifié(s) seront ÉCRITS dans la carte",
                "- GRBL board: {grbl} changed parameter(s) will be WRITTEN to the board"
            ));
        }
        if self.edit.dirty {
            l.push(t!(
                "- EDIT : le programme n'est pas enregistré, ses changements seront PERDUS",
                "- EDIT: the program is not saved, its changes will be LOST"
            ));
        }
        if l.is_empty() {
            self.closing = Some(Instant::now());
        } else {
            self.confirm = Some(Confirm {
                title: t!("FERMER VANADIUM", "CLOSE VANADIUM"),
                text: l.join("\n"),
                action: ConfirmAct::Close,
            });
        }
    }

    /// First warning that something would be lost; a second closing within a minute knows.
    fn close_first(&mut self) -> bool {
        let old = self.close_warned.replace(Instant::now());
        old.is_none_or(|t| t.elapsed() > Duration::from_secs(60))
    }

    /// Closes once the board has taken its settings and the files are written.
    fn close_tick(&mut self) {
        let Some(t) = self.closing else { return };
        // started while waiting for the board
        if self.working() {
            self.closing = None;
            return self.say_working();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.unsaved().0 > 0 {
            self.mach3_sync();
        }
        let mut stay = None;
        if self.unsaved() != (0, 0) {
            if t.elapsed() < Duration::from_secs(4) {
                return;
            }
            // said once: a board that refuses a value must not keep the window open for ever
            if self.close_first() {
                stay = Some(t!("Fermeture annulée : la machine n'a pas pris tous ses réglages (MACHINE › PARAMETERS). Fermer encore une fois : ils seront perdus.", "Close cancelled: the machine did not take all its settings (MACHINE › PARAMETERS). Close once more: they will be lost."));
            }
        }
        if stay.is_none() {
            self.save_settings();
            (self.shop_dirty, self.hist_dirty) = (true, true);
            self.shop_tick();
            let lost = !cfg!(test) && config::snapshot(&self.settings, &self.tools) != self.saved;
            // a full disk neither
            if lost && self.close_first() {
                stay = Some(t!("Réglages PAS enregistrés (disque plein ou protégé ?). Fermer encore une fois : ils seront perdus.", "Settings NOT saved (disk full or protected?). Close once more: they will be lost."));
            }
        }
        self.closing = None;
        match stay {
            Some(m) => self.start_note = Some((m, Instant::now())),
            None => {
                self.send(Cmd::Disconnect);
                self.closed = true;
            }
        }
    }

    /// Startup screen: logo, version, port choice and Connect.
    fn splash(&mut self, ctx: &egui::Context, a: &mut Acts) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::FOND))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                // the four colors of vanadium, the ones of the machine states
                let states = [
                    theme::ETAT_MANUEL,
                    theme::ETAT_RUN,
                    theme::ETAT_IDLE,
                    theme::ETAT_HOLD,
                ];
                let w = r.width() / states.len() as f32;
                for (i, c) in states.into_iter().enumerate() {
                    let at = pos2(r.left() + i as f32 * w, r.bottom() - 6.0);
                    ui.painter()
                        .rect_filled(Rect::from_min_size(at, vec2(w, 6.0)), 0.0, c);
                }
                let corner =
                    Rect::from_min_size(r.right_top() + vec2(-260.0, 8.0), vec2(250.0, 40.0));
                ui.allocate_new_ui(
                    UiBuilder::new()
                        .max_rect(corner)
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                    |ui| {
                        self.window_keys(ui, a);
                        if tc::btn(ui, "HELP", vec2(92.0, 36.0), CARD_HI, true)
                            .on_hover_text(t!(
                                "Le premier démarrage, pas à pas",
                                "The first start, step by step"
                            ))
                            .clicked()
                        {
                            self.help_open("demarrage", None);
                        }
                    },
                );
                // the logo above the connection
                let logo = vec2(240.0, 240.0 * 660.0 / 1020.0);
                let cw = 600.0_f32.min(r.width() - 32.0);
                let c = r.center();
                let y = (c.y - 220.0).max(r.top() + 8.0);
                let at = pos2(c.x - logo.x / 2.0, y);
                let top = pos2(c.x - cw / 2.0, y + logo.y + 16.0);
                egui::Image::new(egui::include_image!("../assets/vanadium-logo-sombre.png"))
                    .paint_at(ui, Rect::from_min_size(at, logo));
                let col = Rect::from_min_max(top, pos2(top.x + cw, r.bottom() - 8.0));
                ui.allocate_new_ui(UiBuilder::new().max_rect(col), |ui| {
                    ui.horizontal(|ui| {
                        let ver = format!("Version {}", env!("CARGO_PKG_VERSION"));
                        ui.label(RichText::new(ver).size(17.0).color(theme::TEXTE_DOUX));
                        ui.label(RichText::new("BETA").size(17.0).strong().color(tc::LAMP))
                            .on_hover_text(beta_hint());
                    });
                    ui.label(
                        RichText::new(beta_hint())
                            .size(14.0)
                            .color(theme::TEXTE_DOUX),
                    );
                    ui.add_space(14.0);
                    tc::card(
                        ui,
                        &t!("CONNEXION À LA MACHINE", "MACHINE CONNECTION"),
                        |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| self.port_picker(ui, a));
                            ui.add_space(8.0);
                            if tc::btn(ui, "CONTINUE OFFLINE", vec2(200.0, 40.0), CARD_HI, true)
                                .on_hover_text(tr(
                                    "Ouvrir l'interface sans machine (éditer, VPS, LIST PROG)",
                                ))
                                .clicked()
                            {
                                self.splash_done = true;
                            }
                        },
                    );
                    if let Some(e) = &self.conn_error {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(format!("⚠ {e}"))
                                .size(16.0)
                                .strong()
                                .color(AMBER),
                        );
                    } else if let Some(l) = self.console.back() {
                        ui.add_space(10.0);
                        ui.label(RichText::new(l).size(14.0).color(DIM));
                    }
                });
            });
    }

    /// Keyboard on the POWER UP screen: RESET, FEED HOLD, and CYCLE START = HOME ALL.
    /// Port, baud rate, refresh, CONNECT (top bar and startup screen).
    fn port_picker(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        if self.ports_t.elapsed() > Duration::from_secs(2) {
            self.refresh_ports();
        }
        ui.ctx().request_repaint_after(Duration::from_secs(2));
        let no_board = self.boards.is_empty();
        let on_extra = !self.boards.iter().any(|(b, _)| *b == self.port);
        let extras = no_board || self.show_more || on_extra;
        let shown = self.port_label(&self.port);
        let before = self.port.clone();
        egui::ComboBox::from_id_salt("port")
            .width(230.0)
            .selected_text(RichText::new(shown).strong())
            .show_ui(ui, |ui| {
                if no_board {
                    ui.label(
                        RichText::new(t!("Aucune carte branchée", "No board plugged in"))
                            .color(DIM),
                    );
                }
                for (p, label) in self.boards.clone() {
                    ui.selectable_value(&mut self.port, p, RichText::new(label).size(17.0));
                }
                if extras {
                    ui.separator();
                    for p in [TCP_PORT, SIM_PORT, SIM_HAL_PORT, MACH3_SIM]
                        .into_iter()
                        .chain(link::SIM_FAMILY.iter().map(|(n, _)| *n))
                        .filter(|p| !cfg!(target_arch = "wasm32") || *p != MACH3_SIM)
                    {
                        ui.selectable_value(
                            &mut self.port,
                            p.to_string(),
                            RichText::new(p).size(17.0).color(if p == TCP_PORT {
                                TEXT
                            } else {
                                DIM
                            }),
                        );
                    }
                }
            });
        if self.port != before {
            self.port_user_pick = true;
        }
        if !no_board {
            let label = if self.show_more { "LESS" } else { "MORE…" };
            if tc::btn(ui, label, vec2(80.0, 40.0), CARD_HI, true)
                .on_hover_text(t!(
                    "Montrer aussi le réseau et les simulateurs",
                    "Also show the network and the simulators"
                ))
                .clicked()
            {
                self.show_more = !self.show_more;
            }
        }
        if self.port == TCP_PORT {
            // networked grblHAL board: address instead of baud rate
            ui.add(
                egui::TextEdit::singleline(&mut self.settings.tcp_addr)
                    .hint_text("192.168.5.1:23")
                    .desired_width(170.0)
                    .min_size(vec2(0.0, 40.0))
                    .vertical_align(egui::Align::Center),
            )
            .on_hover_text(t!(
                "Adresse IP de la carte grblHAL (port 23 si absent)",
                "IP address of the grblHAL board (port 23 if omitted)"
            ));
        } else {
            egui::ComboBox::from_id_salt("baud")
                .width(86.0)
                .selected_text(self.baud.to_string())
                .show_ui(ui, |ui| {
                    for b in [115200u32, 250000, 57600] {
                        ui.selectable_value(
                            &mut self.baud,
                            b,
                            RichText::new(b.to_string()).size(17.0),
                        );
                    }
                });
        }
        if tc::btn(ui, "CONNECT", vec2(130.0, 40.0), GREEN, true).clicked() {
            a.ui.push(UiAct::Connect);
        }
    }

    /// Column of mode keys (EDIT, MEMORY...) on the left, or on the right (SETTING).
    fn nav_bar(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::none()
            .fill(tc::PANEL)
            // under the V of the state line
            .inner_margin(egui::Margin {
                top: 15.0,
                ..egui::Margin::same(8.0)
            });
        let panel = if self.settings.nav_right {
            egui::SidePanel::right("nav")
        } else {
            egui::SidePanel::left("nav")
        };
        panel
            .resizable(false)
            .exact_width(150.0)
            .frame(frame)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let n = MAIN_SCREENS.len() as f32;
                let h = ((ui.available_height() - 6.0 * (n - 1.0)) / n)
                    .floor()
                    .clamp(44.0, 80.0);
                let w = ui.available_width();
                for (i, (s, label)) in MAIN_SCREENS.into_iter().enumerate() {
                    let badge = self.tab_badge(s);
                    let key = self.key_label(keys::Action::Tab(i as u8));
                    if tc::mode_key(ui, label, &key, self.screen == s, badge, vec2(w, h)).clicked()
                    {
                        self.screen = s;
                    }
                }
            });
    }

    fn tab_badge(&self, s: Screen) -> Option<Color32> {
        let run_col = if self.paused || matches!(self.st.state.as_str(), "Hold" | "Door") {
            tc::LAMP
        } else {
            theme::ETAT_RUN
        };
        match s {
            Screen::Machine if self.alarm.is_some() => Some(theme::ETAT_ALARME),
            Screen::Memory if self.streaming && !self.mdi_running => Some(run_col),
            Screen::Mdi if self.mdi_running => Some(run_col),
            Screen::Edit if self.edit.dirty => Some(tc::LAMP),
            _ => None,
        }
    }

    /// MACHINE tab: PARAMETERS, SETTING, ALARMS, CURRENT COMMANDS, MACROS, CALIBRATION, MAINTENANCE.
    fn screen_machine_tab(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        // wraps on a small screen (Pi 800x480) instead of going off the edge
        let maint_due = !self.shop.maint_due(crate::shop::unix_now()).is_empty();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (sub, label) in MACH_SUBS {
                let badge = match sub {
                    MachSub::Alarms if self.alarm.is_some() => Some(theme::ETAT_ALARME),
                    MachSub::Maintenance if maint_due => Some(AMBER),
                    _ => None,
                };
                if tc::tab(
                    ui,
                    label,
                    "",
                    self.mach_sub == sub,
                    badge,
                    vec2(160.0, 40.0),
                )
                .clicked()
                {
                    self.mach_sub = sub;
                }
            }
        });
        ui.add_space(4.0);
        match self.mach_sub {
            MachSub::Parameters if self.caps.settings == crate::core::SettingsStyle::Yaml => {
                ui.add_enabled_ui(!self.streaming, |ui| self.screen_yaml_params(ui, a));
            }
            #[cfg(not(target_arch = "wasm32"))]
            MachSub::Parameters if self.mach3_page() => {
                ui.add_enabled_ui(!self.streaming, |ui| self.screen_mach3(ui, a));
            }
            MachSub::Parameters => {
                ui.add_enabled_ui(!self.streaming, |ui| self.screen_params(ui, a));
            }
            MachSub::Setting => {
                ui.add_enabled_ui(!self.streaming, |ui| self.screen_setting(ui, a));
            }
            MachSub::Alarms => self.screen_alarms(ui, a),
            MachSub::Current => {
                ui.add_enabled_ui(!self.streaming, |ui| self.screen_current(ui, a));
            }
            MachSub::Macros => self.screen_macros(ui),
            MachSub::Maintenance => self.screen_maintenance(ui, a),
            MachSub::Diagnostic => self.screen_diag(ui),
            MachSub::Calibration => {
                ui.add_enabled_ui(!self.streaming, |ui| self.screen_calibration(ui, a));
            }
        }
    }

    fn ov_group(ui: &mut egui::Ui, a: &mut Acts, name: &str, val: u32, codes: [u8; 3], c: bool) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.label(head(name));
                ui.label(
                    RichText::new(format!("{val} %"))
                        .size(19.0)
                        .strong()
                        .color(if val == 100 { TEXT } else { tc::LAMP }),
                );
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (t, code) in [("−10", codes[0]), ("100", codes[1]), ("+10", codes[2])] {
                    if tc::btn(ui, t, vec2(48.0, 42.0), CARD_HI, c).clicked() {
                        a.cmds.push(Cmd::Realtime(code));
                    }
                }
            });
        });
    }

    fn bottom_panel(&mut self, ctx: &egui::Context, a: &mut Acts) {
        let c = self.connected();
        let free = self.can_move();
        let ov = self.st.ov;
        let plasma = self.settings.plasma();
        let frame = egui::Frame::none()
            .fill(tc::PANEL)
            .inner_margin(egui::Margin::symmetric(10.0, 10.0));
        egui::TopBottomPanel::bottom("panel").frame(frame).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let bh = 78.0;
                // Program blocked: CYCLE START can only resume / continue, not start MEMORY
                let starts_mem = !self.streaming && !self.paused && self.routine.is_none() && self.screen != Screen::Mdi && !matches!(self.st.state.as_str(), "Hold" | "Door");
                let why = self.blocked().or_else(|| self.stream_block()).or_else(|| self.goal_block()).filter(|_| starts_mem);
                let blocked = why.is_some();
                let r = tc::big(ui, "▶ CYCLE\nSTART", vec2(140.0, bh), GREEN, c && why.is_none());
                let r = match why {
                    Some(w) => r.on_disabled_hover_text(t!("{w} : corrige ou commente ces lignes dans EDIT", "{w}: fix or comment out these lines in EDIT")),
                    None => r,
                };
                self.key_hint(ui, &r, keys::Action::CycleStart);
                if r.clicked() {
                    a.ui.push(UiAct::CycleStart);
                }
                // DRY RUN (#31): MEMORY program raised in Z, offset asked first
                let dry_ok = c && !blocked && starts_mem && self.screen == Screen::Memory && self.prog.is_some();
                let r = tc::big(ui, "DRY\nRUN", vec2(100.0, bh), CARD_HI, dry_ok && self.dry_block().is_none());
                let r = match self.dry_block().filter(|_| dry_ok) {
                    Some(w) => r.on_disabled_hover_text(w),
                    None => r.on_hover_text(tr("Passe à vide : le programme tourne normalement, remonté en Z au-dessus du zéro pièce")),
                };
                if r.clicked() {
                    self.dry_ask = Some(self.settings.dry_z / if self.settings.inch { 25.4 } else { 1.0 });
                }
                let r = tc::big(ui, "⏸ FEED\nHOLD", vec2(120.0, bh), AMBER, c);
                self.key_hint(ui, &r, keys::Action::FeedHold);
                if r.clicked() {
                    a.cmds.push(Cmd::Realtime(rt::FEED_HOLD));
                }
                let r = tc::big(ui, "⏹ RESET", vec2(104.0, bh), RED, c);
                self.key_hint(ui, &r, keys::Action::Reset);
                if r.clicked() {
                    a.ui.push(UiAct::Reset);
                }
                vsep(ui, bh);
                Self::ov_group(ui, a, tr("AVANCE"), ov[0], [rt::FEED_MINUS_10, rt::FEED_100, rt::FEED_PLUS_10], c);
                if !plasma {
                    Self::ov_group(ui, a, tr("BROCHE"), ov[2], [rt::SPINDLE_MINUS_10, rt::SPINDLE_100, rt::SPINDLE_PLUS_10], c);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    // RAPIDS 5 %: done by the software (GRBL stops at 25 %)
                    let shown = if self.rapid5 { 5 } else { ov[1] };
                    ui.horizontal(|ui| {
                        ui.label(head(tr("RAPIDES")));
                        ui.label(RichText::new(format!("{shown} %")).size(19.0).strong().color(if shown == 100 { TEXT } else { tc::LAMP }));
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (t, v, code) in [("5", 5u32, rt::RAPID_25), ("25", 25, rt::RAPID_25), ("50", 50, rt::RAPID_50), ("100", 100, rt::RAPID_100)] {
                            let fill = if shown == v { tc::ACCENT_BG } else { CARD_HI };
                            let mut r = tc::btn(ui, t, vec2(42.0, 42.0), fill, c);
                            if v == 5 {
                                r = r.on_hover_text(t!(
                                    "Rapides à 5 % : fait par le logiciel (les G0 partent en G1 lents), à partir des lignes pas encore envoyées",
                                    "Rapids at 5 %: done by the software (G0 moves sent as slow G1), from the lines not sent yet"
                                ));
                            }
                            if r.clicked() {
                                if v == 5 {
                                    let vmax = self.kin().map(|k| k.vmax.iter().take(3).cloned().fold(f64::MAX, f64::min)).unwrap_or(self.settings.rapid);
                                    a.ui.push(UiAct::SlowRapid(Some((vmax * 0.05).max(1.0))));
                                    // the rapids already in the board slow down at once to 25 % (its minimum)
                                    a.cmds.push(Cmd::Realtime(rt::RAPID_25));
                                } else {
                                    a.ui.push(UiAct::SlowRapid(None));
                                    a.cmds.push(Cmd::Realtime(code));
                                }
                            }
                        }
                    });
                });
                vsep(ui, bh);
                if plasma {
                    // S at the maximum: with M3 S0, GRBL keeps the output off
                    let on = if self.torch_on() { AMBER } else { CARD_HI };
                    if tc::hold_big(ui, &t!("TORCHE\nON (1 s)", "TORCH\nON (1 s)"), vec2(130.0, bh), on, free) {
                        a.cmds.push(Cmd::Line(format!("M3S{:.0}", self.settings.spindle_max.max(1.0))));
                    }
                    if tc::big(ui, &t!("TORCHE\nOFF", "TORCH\nOFF"), vec2(130.0, bh), CARD_HI, c).on_hover_text(t!("M5 ; pendant un programme : FEED HOLD, qui éteint la torche", "M5; during a program: FEED HOLD, which switches the torch off")).clicked() {
                        // a M5 sent now would wait behind the moves already in the board
                        a.cmds.push(if free { Cmd::Line("M5".into()) } else { Cmd::Realtime(rt::FEED_HOLD) });
                    }
                    return;
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        ui.label(head(tr("BROCHE")));
                        ui.add_enabled_ui(!self.streaming, |ui| {
                            let hi = self.settings.spindle_max.max(1.0);
                            tc::num_field(ui, &mut self.settings.rpm, &NumSpec::new(tr("Vitesse de broche"), 0).suffix(tr("tr/min")).range(0.0, hi).width(130.0));
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let rpm = self.settings.rpm;
                        let sz = vec2(50.0, 40.0);
                        if tc::btn(ui, "FWD", sz, CARD_HI, free).on_hover_text(tr("M3 : broche horaire")).clicked() {
                            a.cmds.push(Cmd::Line(format!("M3S{rpm:.0}")));
                        }
                        if tc::btn(ui, "STOP", sz, CARD_HI, free).on_hover_text("M5").clicked() {
                            a.cmds.push(Cmd::Line("M5".into()));
                        }
                        if tc::btn(ui, "REV", sz, CARD_HI, free).on_hover_text(tr("M4 : broche anti-horaire")).clicked() {
                            a.cmds.push(Cmd::Line(format!("M4S{rpm:.0}")));
                        }
                        ui.add_space(6.0);
                        // on = color, off = gray
                        let (flood, mist) = (self.st.acc.contains('F'), self.st.acc.contains('M'));
                        let csz = vec2(84.0, 40.0);
                        let on = |b: bool| if b { Color32::from_rgb(25, 120, 190) } else { CARD_HI };
                        if tc::btn(ui, "COOLANT\nON", csz, on(flood), free).on_hover_text(tr("M8 : arrosage liquide")).clicked() {
                            a.cmds.push(Cmd::Line("M8".into()));
                        }
                        if tc::btn(ui, "MIST\nON", csz, on(mist), free).on_hover_text(tr("M7 : brouillard")).clicked() {
                            a.cmds.push(Cmd::Line("M7".into()));
                        }
                        if tc::btn(ui, "COOLANT\nOFF", csz, CARD_HI, free).on_hover_text(tr("M9 : arrosage arrêté")).clicked() {
                            a.cmds.push(Cmd::Line("M9".into()));
                        }
                    });
                });
            });
        });
    }

    /// GO TO target on one axis (mm, machine coordinates): travel limit minus the margin.
    /// None if the travel is unknown or smaller than twice the margin.
    fn goto_limit(&self, axis: usize, plus: bool) -> Option<f64> {
        let m = self.settings.goto_margin.max(0.0);
        let (lo, hi) = (
            self.settings.env_min[axis] + m,
            self.settings.env_max[axis] - m,
        );
        (hi > lo).then_some(if plus { hi } else { lo })
    }

    /// GO TO lines (G53 G0, mm): Z up first, then X / Y. `z_only`: only Z moves (to `z_plus`).
    fn goto_lines(
        &self,
        x: Option<bool>,
        y: Option<bool>,
        z_plus: bool,
        z_only: bool,
    ) -> Option<Vec<String>> {
        let z = self.goto_limit(2, z_plus)?;
        let mut v = vec![format!("G53G0Z{z:.3}")];
        if z_only {
            return Some(v);
        }
        let mut xy = String::from("G53G0");
        if let Some(p) = x {
            xy += &format!("X{:.3}", self.goto_limit(0, p)?);
        }
        if let Some(p) = y {
            xy += &format!("Y{:.3}", self.goto_limit(1, p)?);
        }
        v.push(xy);
        Some(v)
    }

    /// Axes present on the controller (X Y Z, then A B C).
    fn axes(&self) -> Vec<Axis> {
        let mut v = self.caps.axis_list();
        if self.settings.lathe() {
            v.retain(|x| x.id != 1);
        }
        v
    }

    /// Shown value of X on a lathe: twice the radius the board knows.
    fn ax_k(&self, id: usize) -> f64 {
        if id == 0 && self.dia() {
            2.0
        } else {
            1.0
        }
    }

    /// Letter of an axis; X of a lathe says if it is a diameter or a radius.
    fn ax_name(&self, id: usize) -> String {
        match (self.settings.lathe() && id == 0, self.dia()) {
            (true, true) => "XØ".to_string(),
            (true, false) => "XR".to_string(),
            _ => LETTERS[id].to_string(),
        }
    }

    /// Machine position of an axis (mm, or degrees for A B C).
    fn ax_m(&self, id: usize) -> f64 {
        if id < 3 {
            self.st.mpos[id]
        } else {
            self.st.rm[id - 3]
        }
    }

    /// Work position of an axis.
    fn ax_w(&self, id: usize) -> f64 {
        if id < 3 {
            self.st.wpos[id]
        } else {
            self.st.rw[id - 3]
        }
    }

    /// Continuous rotation (display modulo 360°) for a rotary axis.
    fn ax_cont(&self, id: usize) -> bool {
        id >= 3 && self.settings.rot_cont[id - 3]
    }

    /// Value as shown: mm / inch, or degrees (never converted with G20).
    fn ax_fmt(&self, id: usize, v: f64) -> String {
        if id < 3 {
            fmt_len(v * self.ax_k(id), self.settings.inch)
        } else {
            fmt_deg(v, self.ax_cont(id))
        }
    }

    /// Unit of an axis on screen.
    fn ax_unit(&self, id: usize) -> &'static str {
        if id < 3 {
            ulabel(self.settings.inch)
        } else {
            "°"
        }
    }

    /// Display unit → mm or degrees.
    fn ax_u(&self, id: usize) -> f64 {
        if id < 3 {
            unit_f(self.settings.inch) / self.ax_k(id)
        } else {
            1.0
        }
    }

    /// Current jog step of an axis: mm, or degrees for A B C.
    fn ax_step(&self, id: usize) -> f64 {
        if id < 3 {
            step_mm(self.step_idx, self.settings.inch) / self.ax_k(id)
        } else {
            ROT_STEPS[self.step_idx.min(4)]
        }
    }

    fn ax_step_label(&self, id: usize) -> String {
        if id < 3 {
            step_label(self.step_idx, self.settings.inch)
        } else {
            rot_step_label(self.step_idx)
        }
    }

    /// Limited rotary axis: a move to machine angle `to` must stay between its
    /// software stops. Err = reason shown to the operator.
    fn rot_stop(&self, id: usize, to: f64) -> Result<(), String> {
        if id < 3 || self.ax_cont(id) {
            return Ok(());
        }
        let (lo, hi) = (self.settings.rot_min[id - 3], self.settings.rot_max[id - 3]);
        if to < lo - 1e-6 || to > hi + 1e-6 {
            return Err(t!(
                "{} : butée logicielle ({} à {}°), mouvement refusé",
                "{}: software stop ({} to {}°), move refused",
                LETTERS[id],
                fmt_param(lo),
                fmt_param(hi)
            ));
        }
        Ok(())
    }

    /// POSITIONS table: OPERATOR (display only, ZERO / SET), WORK (active offset;
    /// ZERO / SET with G10 L20 when `edit_work`, on the OFFSET page) and MACHINE (read-only).
    /// Only the axes present; A B C in degrees. One column, or two (X Y Z | A B C)
    /// at 5-6 axes when `max_h` is too small for one.
    fn positions_table(&mut self, ui: &mut egui::Ui, a: &mut Acts, edit_work: bool, max_h: f32) {
        let free = self.can_move();
        let c = self.connected();
        let wcs = self.modal.wcs();
        let axes = self.axes();
        // ZERO (66) + SET (56) + spacing, on OPERATOR and (OFFSET page) on WORK
        let btn_w = 66.0 + 56.0 + 2.0 * 4.0;
        let buttons_w = if edit_work { 2.0 * btn_w } else { btn_w };
        let lay = pos_layout(axes.len(), ui.available_width() - 24.0, max_h, buttons_w);
        let (vsize, cell_h) = (lay.font, lay.row_h);
        let bh = (cell_h - 2.0).max(28.0);
        let val_w = ui
            .painter()
            .layout_no_wrap("-0000.000°".into(), FontId::monospace(vsize), CYAN)
            .size()
            .x;
        // value drawn at the height of the buttons, digits centered on them
        let val = |ui: &mut egui::Ui,
                   text: String,
                   probes: &mut Vec<Probe>,
                   name: String,
                   col: Color32| {
            let g = ui
                .painter()
                .layout_no_wrap(text, FontId::monospace(vsize), col);
            let (r, _) = ui.allocate_exact_size(vec2(val_w, bh), Sense::hover());
            // right-aligned; the font box keeps room under the digits: move them down a little
            let y = r.center().y - g.size().y / 2.0 + vsize * 0.06;
            let text_r = Rect::from_min_size(pos2(r.max.x - g.size().x, y), g.size());
            ui.painter().galley(text_r.min, g, col);
            probes.push(Probe {
                name,
                rect: text_r,
                touch: false,
            });
        };
        let groups: Vec<Vec<Axis>> = if lay.cols == 2 {
            vec![axes[..3].to_vec(), axes[3..].to_vec()]
        } else {
            vec![axes.clone()]
        };
        let mut probes = std::mem::take(&mut self.probes);
        tc::card(ui, "", |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            // ZERO / SET as high as the row (40 = the usual touch height, less when the axes need room)
            ui.spacing_mut().interact_size.y = bh;
            let total = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let gw = ((total - 16.0 * (groups.len() - 1) as f32) / groups.len() as f32).floor();
                for group in &groups {
                    ui.vertical(|ui| {
                        ui.set_width(gw);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        // OPERATOR (value + ZERO / SET), WORK (value, + ZERO / SET on OFFSET), MACHINE (value);
                        // what is left is shared between the three
                        let need = [val_w + btn_w + 4.0, val_w + if edit_work { btn_w + 4.0 } else { 0.0 }, val_w];
                        let spare = ((gw - LETTER_W - 4.0 * 4.0 - need.iter().sum::<f32>()) / 3.0).max(0.0).floor();
                        let cw = need.map(|n| (n + spare).floor());
                        let cell = |ui: &mut egui::Ui, w: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
                            ui.allocate_ui_with_layout(vec2(w, cell_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_min_width(w);
                                ui.set_max_width(w);
                                add(ui);
                            });
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            cell(ui, LETTER_W, &mut |_ui| {});
                            cell(ui, cw[0], &mut |ui| {
                                ui.label(head("OPERATOR")).on_hover_text(t!(
                                    "Position libre pour mesurer : ZERO ou une valeur tapée, rien n'est changé dans la machine",
                                    "Free position for measuring: ZERO or a typed value, nothing changes in the machine"
                                ));
                            });
                            cell(ui, cw[1], &mut |ui| {
                                ui.label(head(&format!("WORK ({wcs})")));
                                let units: Vec<&str> = group.iter().map(|x| self.ax_unit(x.id)).collect::<HashSet<_>>().into_iter().collect();
                                let mut units = units;
                                units.sort();
                                ui.label(RichText::new(units.join(" / ")).color(CYAN));
                            });
                            cell(ui, cw[2], &mut |ui| {
                                ui.label(head("MACHINE"));
                            });
                        });
                        for ax in group {
                            let i = ax.id;
                            let (u, unit) = (self.ax_u(i), self.ax_unit(i));
                            let dec = if i >= 3 { 3 } else if self.settings.inch { 4 } else { 3 };
                            let mpos = self.ax_m(i);
                            let op = mpos - self.op_zero[i];
                            let wpos = self.ax_w(i);
                            let (op_t, w_t, m_t) = (self.ax_fmt(i, op), self.ax_fmt(i, wpos), self.ax_fmt(i, mpos));
                            let letter = LETTERS[i];
                            let name = self.ax_name(i);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                cell(ui, LETTER_W, &mut |ui| {
                                    let side = (cell_h - 6.0).min(34.0);
                                    let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                                    axis_tile(ui.painter(), r, &name, i);
                                    probes.push(Probe { name: format!("lettre {letter}"), rect: r, touch: false });
                                });
                                // OPERATOR: display only
                                let spec = NumSpec::new(format!("OPERATOR {letter}"), dec).suffix(unit);
                                let op_zero = &mut self.op_zero[i];
                                cell(ui, cw[0], &mut |ui| {
                                    val(ui, op_t.clone(), &mut probes, format!("OPERATOR {letter}"), theme::VANADIUM);
                                    if tc::btn(ui, "ZERO", vec2(66.0, bh), CARD_HI, c).clicked() {
                                        *op_zero = mpos;
                                    }
                                    if let Some(v) = tc::pad_button(ui, "SET", op / u, &spec, vec2(56.0, bh), c) {
                                        *op_zero = mpos - v * u;
                                    }
                                });
                                // WORK: G10 L20 in the active work offset (OFFSET page only)
                                cell(ui, cw[1], &mut |ui| {
                                    val(ui, w_t.clone(), &mut probes, format!("WORK {letter}"), Color32::WHITE);
                                    if edit_work {
                                        let spec = NumSpec::new(format!("WORK {letter} ({wcs})"), dec).suffix(unit);
                                        if tc::btn(ui, "ZERO", vec2(66.0, bh), CARD_HI, free)
                                            .on_hover_text(tr("PART ZERO SET : cet axe devient 0 dans le repère actif"))
                                            .clicked()
                                        {
                                            a.ui.push(UiAct::Mm(format!("G10L20P0{letter}0")));
                                            a.cmds.push(Cmd::Hidden("$#".into()));
                                        }
                                        if let Some(v) = tc::pad_button(ui, "SET", wpos / u, &spec, vec2(56.0, bh), free) {
                                            a.ui.push(UiAct::Mm(format!("G10L20P0{letter}{:.4}", v * u)));
                                            a.cmds.push(Cmd::Hidden("$#".into()));
                                        }
                                    }
                                });
                                // MACHINE: read-only
                                cell(ui, cw[2], &mut |ui| {
                                    val(ui, m_t.clone(), &mut probes, format!("MACHINE {letter}"), theme::VANADIUM);
                                });
                            });
                        }
                    });
                }
            });
        });
        self.probes = probes;
    }

    /// JOG page: positions (OPERATOR, WORK, MACHINE), machine actions, GO TO,
    /// handwheel and jog pad.
    fn screen_jog(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let inch = self.settings.inch;
        let free = self.can_move();
        let c = self.connected();
        let run = self.streaming;
        // positions: what is left above the jog area, whose height follows the axes
        let (min, gap) = (self.touch_mm(15.0), self.touch_mm(3.0));
        let n_rot = self.caps.rotary().iter().filter(|r| **r).count();
        // inside of the JOG card: a third of the page (scroll bar included), less its margins
        let jog_w = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x - 16.0) / 3.0 - 26.0;
        let rot_row = n_rot >= 2 || (n_rot == 1 && jog_w < 5.0 * min + 4.0 * gap);
        let grid_h = 3.0 * min + 2.0 * gap;
        // card margins 20 + title 18 + steps 50 + 8 + axis grid (the wheel is as high)
        let wheel_h = 20.0 + 18.0 + 8.0 + 50.0 + 8.0 + grid_h;
        // card margins 20 + header 38 + hint 22 (not with the rotary row) + 4 + pad + rotary row
        let jog_h = 20.0 + 38.0 + 4.0 + grid_h + if rot_row { min + gap } else { 22.0 };
        // GO TO column: actions 52 + card (margins, title, homing note, 2 corner rows, axis row)
        let goto_h =
            52.0 + 8.0 + 20.0 + 22.0 + 8.0 + 44.0 + 8.0 + 2.0 * 50.0 + 6.0 + 4.0 + 44.0 + 8.0;
        let pos_h = (ui.available_height() - wheel_h.max(jog_h).max(goto_h) - 8.0 - 8.0).max(150.0);
        self.jog_rot_row = rot_row;
        egui::ScrollArea::vertical().id_salt("jog-page").auto_shrink([false; 2]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            // ---------------- positions, full width (WORK is set on the OFFSET page)
            self.positions_table(ui, a, false, pos_h);
            ui.columns(3, |cols| {
                // ---------------- left: actions, GO TO
                let ui = &mut cols[0];
                ui.spacing_mut().item_spacing.y = 8.0;
                // --- machine actions
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let w = ((ui.available_width() - 12.0) / 3.0).floor();
                    if tc::btn(ui, "ZERO RET\n$H", vec2(w, 52.0), CARD_HI, free).on_hover_text(tr("Homing")).clicked() {
                        a.cmds.push(Cmd::Line("$H".into()));
                    }
                    if tc::btn(ui, "UNLOCK\n$X", vec2(w, 52.0), CARD_HI, c && !run).on_hover_text(tr("Déverrouiller l'alarme")).clicked() {
                        a.cmds.push(Cmd::Line("$X".into()));
                    }
                    if !self.settings.plasma() && !self.settings.lathe() && tc::btn(ui, "NEXT\nTOOL", vec2(w, 52.0), CARD_HI, free).on_hover_text(tr("Charger l'outil suivant de la table")).clicked() {
                        a.ui.push(UiAct::NextTool);
                    }
                });
                // --- GO TO
                tc::card(ui, "", |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(head("GO TO"));
                        ui.label(
                            RichText::new(t!(
                                "G53 G0 · {} · {} mm des limites",
                                "G53 G0 · {} · {} mm from the limits",
                                if self.settings.lathe() {
                                    t!("un axe à la fois", "one axis at a time")
                                } else {
                                    t!("Z monte d'abord", "Z up first")
                                },
                                fmt_param(self.settings.goto_margin)
                            ))
                            .color(DIM),
                        );
                    });
                    let ok = free && self.homed && self.goto_limit(2, true).is_some();
                    if !self.homed {
                        ui.label(RichText::new(t!(
                            "Fais ZERO RET ($H) d'abord : sans homing, la position machine (et donc les coins) est inconnue.",
                            "Do ZERO RET ($H) first: without homing, the machine position (so the corners) is unknown."
                        ))
                        .color(AMBER));
                    } else if self.goto_limit(0, true).is_none() || self.goto_limit(1, true).is_none() || self.goto_limit(2, true).is_none() {
                        ui.label(RichText::new(t!("Course machine inconnue : règle-la dans SETTING (ou AUTO).", "Machine travel unknown: set it in SETTING (or AUTO).")).color(AMBER));
                    }
                    let mut go: Option<Vec<String>> = None;
                    let cw = ((ui.available_width() - 6.0) / 2.0).floor().min(170.0);
                    let aw = ((ui.available_width() - 30.0) / 6.0).floor().min(70.0);
                    if self.settings.lathe() {
                        // away from the part only, one axis at a time
                        ui.horizontal(|ui| {
                            for (l, k) in [("X+", 0), ("Z+", 2)] {
                                if tc::btn(ui, l, vec2(cw, 50.0), CARD_HI, ok).clicked() {
                                    go = self.goto_limit(k, true).map(|v| vec![format!("G53G0{}{v:.3}", LETTERS[k])]);
                                }
                            }
                        });
                    }
                    ui.vertical(|ui| {
                        if self.settings.lathe() {
                            return;
                        }
                        // 4 corners, seen from above: back (Y+) at the top
                        egui::Grid::new("goto-corners").spacing(vec2(6.0, 6.0)).show(ui, |ui| {
                            for (label, x, y) in [("↖ BACK LEFT", false, true), ("BACK RIGHT ↗", true, true)] {
                                let r = tc::btn(ui, label, vec2(cw, 50.0), CARD_HI, ok);
                                self.probes.push(Probe { name: format!("GO TO {label}"), rect: r.rect, touch: false });
                                if r.clicked() {
                                    go = self.goto_lines(Some(x), Some(y), true, false);
                                }
                            }
                            ui.end_row();
                            for (label, x, y) in [("↙ FRONT LEFT", false, false), ("FRONT RIGHT ↘", true, false)] {
                                let r = tc::btn(ui, label, vec2(cw, 50.0), CARD_HI, ok);
                                self.probes.push(Probe { name: format!("GO TO {label}"), rect: r.rect, touch: false });
                                if r.clicked() {
                                    go = self.goto_lines(Some(x), Some(y), true, false);
                                }
                            }
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        // per axis: X / Y raise Z first, Z alone moves Z
                        egui::Grid::new("goto-axes").spacing(vec2(6.0, 6.0)).show(ui, |ui| {
                            for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
                                for plus in [false, true] {
                                    let label = format!("{name}{}", if plus { "+" } else { "−" });
                                    let r = tc::btn(ui, &label, vec2(aw, 44.0), if k == 2 { Color32::from_rgb(36, 50, 72) } else { CARD_HI }, ok);
                                    self.probes.push(Probe { name: format!("GO TO {label}"), rect: r.rect, touch: false });
                                    if r.clicked() {
                                        go = match k {
                                            0 => self.goto_lines(Some(plus), None, true, false),
                                            1 => self.goto_lines(None, Some(plus), true, false),
                                            _ => self.goto_lines(None, None, plus, true),
                                        };
                                        if k == 2 && !plus {
                                            // Z down to the bottom of its travel: confirmed first
                                            if let Some(lines) = go.take() {
                                                self.confirm = Some(Confirm {
                                                    title: "GO TO Z−".into(),
                                                    text: t!(
                                                        "Descendre Z en rapide jusqu'au bas de sa course ?\n\nVérifie qu'il n'y a ni pièce ni bride sous l'outil.",
                                                        "Bring Z down in rapid to the bottom of its travel?\n\nCheck that there is no part or clamp under the tool."
                                                    ),
                                                    action: ConfirmAct::Goto(lines),
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                            ui.end_row();
                        });
                    });
                    if let Some(lines) = go {
                        a.ui.push(UiAct::Goto(lines));
                    }
                });

                // ---------------- right: handwheel and jog
                let ui = &mut cols[1];
                ui.spacing_mut().item_spacing.y = 8.0;
                tc::card(ui, "", |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(head(&t!("MANIVELLE", "HANDWHEEL")));
                    let rot_wheel = self.h_axis >= 3;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let w = ((ui.available_width() - 16.0) / 5.0).floor().min(100.0);
                        for i in 0..5 {
                            let label = if rot_wheel { rot_step_label(i) } else { step_label(i, inch) };
                            tc::choice(ui, &mut self.step_idx, i, &label, vec2(w, 50.0));
                        }
                    });
                    ui.horizontal_top(|ui| {
                        self.wheel_axes(ui);
                        self.handle_widget(ui, a, free, grid_h);
                    });
                });
                let ui = &mut cols[2];
                ui.spacing_mut().item_spacing.y = 8.0;
                tc::card(ui, "", |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(head("JOG"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if tc::lamp(ui, "CONTINUOUS", self.continuous, vec2(130.0, 38.0)).on_hover_text(tr("Jog continu tant que le bouton (ou la flèche) est maintenu")).clicked() {
                                self.continuous = !self.continuous;
                            }
                        });
                    });
                    let rot_step = if self.caps.rotary().iter().any(|r| *r) { format!(" / {}", rot_step_label(self.step_idx)) } else { String::new() };
                    let note = self.jog_note.as_ref().filter(|(_, t)| t.elapsed() < Duration::from_secs(5)).map(|(m, _)| m.clone());
                    if let Some(m) = &note {
                        ui.label(RichText::new(m).color(AMBER));
                    } else if !self.jog_rot_row {
                        ui.label(
                        RichText::new(t!(
                            "Pas : {}{} · avance {}",
                            "Step: {}{} · feed {}",
                            step_label(self.step_idx, inch),
                            rot_step,
                            if inch { format!("{:.1} {}", self.settings.jog_feed / 25.4, tr("po/min")) } else { format!("{:.0} mm/min", self.settings.jog_feed) }
                        ))
                        .color(DIM),
                    )
                    .on_hover_text(tr("Flèches et Page Haut / Bas au clavier"));
                    }
                    self.jog_pad(ui, a, free);
                });
            });
        });
    }

    /// Axis buttons of the handwheel: a grid of 15 mm buttons, 3 per column
    /// (3 axes = 1 column, 6 axes = 2), 3 mm apart.
    fn wheel_axes(&mut self, ui: &mut egui::Ui) {
        let axes = self.axes();
        if !axes.iter().any(|x| x.id == self.h_axis) {
            self.h_axis = 0;
        }
        let side = self.touch_mm(15.0);
        let gap = self.touch_mm(3.0);
        let acts = [
            keys::Action::AxisX,
            keys::Action::AxisY,
            keys::Action::AxisZ,
        ];
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for col in axes.chunks(3) {
                ui.vertical(|ui| {
                    for ax in col {
                        let i = ax.id;
                        let r = tc::choice_r(
                            ui,
                            &mut self.h_axis,
                            i,
                            &LETTERS[i].to_string(),
                            vec2(side, side),
                        );
                        if let Some(act) = acts.get(i) {
                            let k = self.key_label(*act);
                            if !k.is_empty() && k != LETTERS[i].to_string() {
                                ui.painter().text(
                                    r.rect.center_bottom() - vec2(0.0, 3.0),
                                    Align2::CENTER_BOTTOM,
                                    k,
                                    FontId::proportional(10.0),
                                    DIM,
                                );
                            }
                        }
                        self.probes.push(Probe {
                            name: format!("manivelle {}", LETTERS[i]),
                            rect: r.rect,
                            touch: true,
                        });
                    }
                });
            }
        });
    }

    /// Size in points of `mm` on this screen (SETTING: screen density).
    fn touch_mm(&self, mm: f32) -> f32 {
        (mm * self.settings.px_per_mm).ceil()
    }

    /// Jog pad: X Y cross, Z, and the rotary axes. 4 axes: A in a 5th column when it fits;
    /// 5-6 axes: one row [A][B][C] (choice) [−][+]. Buttons >= 15 mm, 3 mm apart:
    /// rows are added rather than buttons shrunk.
    fn jog_pad(&mut self, ui: &mut egui::Ui, a: &mut Acts, free: bool) {
        let cont = self.continuous;
        let mut down: Option<(usize, f64)> = None;
        let rot: Vec<usize> = self
            .axes()
            .iter()
            .filter(|x| x.rotary())
            .map(|x| x.id)
            .collect();
        if !rot.contains(&self.rot_sel) {
            self.rot_sel = rot.first().copied().unwrap_or(3);
        }
        let (min, gap) = (self.touch_mm(15.0), self.touch_mm(3.0));
        let avail = ui.available_width();
        // same decision as the height reserved by the page (screen_jog)
        let inline = rot.len() == 1 && !self.jog_rot_row;
        let ncols = if inline { 5.0 } else { 4.0 };
        // fixed size, centered: buttons are not stretched on a wide page
        let sz = vec2(
            ((avail - (ncols - 1.0) * gap) / ncols)
                .floor()
                .clamp(min, 96.0),
            min,
        );
        let pad_w = sz.x * ncols + (ncols - 1.0) * gap;
        ui.add_space(4.0);
        let indent = ((avail - pad_w) / 2.0).max(0.0);
        let hints: Vec<((usize, f64), String)> = keys::actions()
            .into_iter()
            .filter_map(|act| self.key_axis(act).map(|j| (j, self.key_label(act))))
            .collect();
        let hint = |ax: usize, d: f64| {
            hints
                .iter()
                .find(|(j, _)| j.0 == ax && j.1 == d)
                .map(|(_, l)| l.clone())
                .unwrap_or_default()
        };
        let r1 = if inline { Some(("A+", 3, 1.0)) } else { None };
        let r3 = if inline {
            Some(("A−", 3, -1.0))
        } else {
            None
        };
        #[allow(clippy::type_complexity)] // the jog pad, laid out as it looks
        let layout: [[Option<(&str, usize, f64)>; 5]; 3] = [
            [None, Some(("Y+", 1, 1.0)), None, Some(("Z+", 2, 1.0)), r1],
            [
                Some(("X−", 0, -1.0)),
                Some(("■", 9, 0.0)),
                Some(("X+", 0, 1.0)),
                None,
                None,
            ],
            [None, Some(("Y−", 1, -1.0)), None, Some(("Z−", 2, -1.0)), r3],
        ];
        // lathe: as seen from above the bed, Z along the part
        let layout = if self.settings.lathe() {
            [
                [None, Some(("X+", 0, 1.0)), None, None, r1],
                [
                    Some(("Z−", 2, -1.0)),
                    Some(("■", 9, 0.0)),
                    Some(("Z+", 2, 1.0)),
                    None,
                    None,
                ],
                [None, Some(("X−", 0, -1.0)), None, None, r3],
            ]
        } else {
            layout
        };
        let mut probes = std::mem::take(&mut self.probes);
        let mut clicks: Vec<(usize, f64)> = vec![];
        // one pad button; `ax` 9 = jog cancel
        let mut button =
            |ui: &mut egui::Ui, t: &str, ax: usize, d: f64, size: Vec2, probes: &mut Vec<Probe>| {
                let fill = if ax == 9 {
                    Color32::from_rgb(90, 40, 40)
                } else if ax == 2 {
                    Color32::from_rgb(36, 50, 72)
                } else if ax >= 3 {
                    Color32::from_rgb(64, 50, 30)
                } else {
                    CARD_HI
                };
                let font = metal::strong(ui.ctx(), 23.0);
                let on = free || ax == 9;
                let r = tc::key(
                    ui,
                    t,
                    font,
                    size,
                    (fill, TEXT),
                    on,
                    12.0,
                    false,
                    Sense::click_and_drag(),
                );
                probes.push(Probe {
                    name: format!("jog {t}"),
                    rect: r.rect,
                    touch: true,
                });
                let k = if ax == 9 { String::new() } else { hint(ax, d) };
                if !k.is_empty() {
                    ui.painter().text(
                        r.rect.center_bottom() - vec2(0.0, 3.0),
                        Align2::CENTER_BOTTOM,
                        k,
                        FontId::proportional(10.0),
                        DIM,
                    );
                }
                if ax == 9 {
                    if r.clicked() {
                        a.cmds.push(Cmd::Realtime(rt::JOG_CANCEL));
                    }
                } else if cont {
                    if r.is_pointer_button_down_on() {
                        down = Some((ax, d));
                    }
                } else if r.clicked() {
                    clicks.push((ax, d));
                }
            };
        ui.horizontal(|ui| {
            ui.add_space(indent);
            egui::Grid::new("jogpad")
                .spacing(vec2(gap, gap))
                .show(ui, |ui| {
                    for row in layout {
                        for cell in row.into_iter().take(ncols as usize) {
                            match cell {
                                Some((t, ax, d)) => button(ui, t, ax, d, sz, &mut probes),
                                None => {
                                    ui.allocate_exact_size(sz, Sense::hover());
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
        });
        // rotary axes below the pad, one row: [A][B][C] (which one) [−][+];
        // too narrow for the choices: one button that goes to the next axis
        if !rot.is_empty() && !inline {
            ui.add_space(gap - ui.spacing().item_spacing.y);
            let sel = self.rot_sel;
            let letter = LETTERS[sel];
            let k = if rot.len() > 1 { rot.len() } else { 0 };
            let full = (k + 2) as f32 * min + (k + 1) as f32 * gap <= avail;
            let n = if full { k + 2 } else { 3 };
            let row_w = n as f32 * min + (n - 1) as f32 * gap;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(gap, gap);
                ui.add_space(((avail - row_w) / 2.0).max(0.0));
                if full {
                    for id in &rot {
                        if rot.len() > 1 {
                            let r = tc::choice_r(
                                ui,
                                &mut self.rot_sel,
                                *id,
                                &LETTERS[*id].to_string(),
                                vec2(min, min),
                            );
                            probes.push(Probe {
                                name: format!("jog choix {}", LETTERS[*id]),
                                rect: r.rect,
                                touch: true,
                            });
                        }
                    }
                } else {
                    let r = tc::btn(
                        ui,
                        &format!("{letter} ▸"),
                        vec2(min, min),
                        tc::ACCENT_BG,
                        true,
                    )
                    .on_hover_text(tr("Axe rotatif suivant"));
                    probes.push(Probe {
                        name: "jog axe suivant".into(),
                        rect: r.rect,
                        touch: true,
                    });
                    if r.clicked() {
                        let at = rot.iter().position(|x| *x == sel).unwrap_or(0);
                        self.rot_sel = rot[(at + 1) % rot.len()];
                    }
                }
                button(
                    ui,
                    &format!("{letter}−"),
                    sel,
                    -1.0,
                    vec2(min, min),
                    &mut probes,
                );
                button(
                    ui,
                    &format!("{letter}+"),
                    sel,
                    1.0,
                    vec2(min, min),
                    &mut probes,
                );
            });
        }
        self.probes = probes;
        for (ax, d) in clicks {
            self.jog_step(a, ax, d);
        }
        // "Dead man" continuous jog: it stops as soon as the button is released.
        match (self.jog_held, down) {
            (None, Some(j)) if free => {
                a.ui.push(UiAct::Jog(j.0, j.1));
                self.jog_held = Some(j);
            }
            (Some(h), d) if d != Some(h) => {
                a.cmds.push(Cmd::Realtime(rt::JOG_CANCEL));
                self.jog_held = None;
            }
            _ => {}
        }
    }

    /// One jog step of axis `ax` in direction `d`, refused beyond a rotary software stop.
    fn jog_step(&mut self, a: &mut Acts, ax: usize, d: f64) {
        let dist = d * self.ax_step(ax);
        match self.rot_stop(ax, self.ax_m(ax) + dist) {
            Ok(()) => a.cmds.push(jog_cmd(ax, dist, self.settings.jog_feed)),
            Err(w) => self.jog_note = Some((w, Instant::now())),
        }
    }

    /// Handwheel: page, axis or focus changed while it turned → jog cancel.
    fn wheel_guard(&mut self, ctx: &egui::Context) {
        let Some((screen, axis, t)) = self.wheel_live else {
            return;
        };
        let focused = ctx.input(|i| i.focused);
        if screen != self.screen || axis != self.h_axis || !focused {
            self.send(Cmd::WheelStop { hard: true });
            self.wheel_live = None;
        } else if t.elapsed() > Duration::from_secs(2) {
            self.wheel_live = None;
        }
    }

    fn handle_widget(&mut self, ui: &mut egui::Ui, a: &mut Acts, enabled: bool, max_side: f32) {
        let side = ui.available_width().clamp(120.0, 230.0).min(max_side);
        let (resp, painter) =
            ui.allocate_painter(vec2(ui.available_width(), side), Sense::click_and_drag());
        let c = resp.rect.center();
        let r = (resp.rect.width().min(resp.rect.height()) / 2.0 - 4.0).min(115.0);
        // machined wheel: rim, bevel lit from above, turned face
        painter.circle_filled(c, r + 3.0, Color32::from_rgb(5, 8, 11));
        painter.circle_filled(c, r, Color32::from_rgb(92, 108, 121));
        painter.circle_filled(c + vec2(0.0, 1.5), r - 1.5, Color32::from_rgb(38, 48, 57));
        for i in 0..50 {
            let ang = i as f32 / 50.0 * TAU + self.h_angle;
            let d = vec2(ang.cos(), ang.sin());
            let (len, st) = if i % 5 == 0 {
                (13.0, Stroke::new(2.0_f32, theme::VIF))
            } else {
                (8.0, Stroke::new(1.0_f32, theme::VANADIUM))
            };
            painter.line_segment([c + d * (r - 4.0), c + d * (r - len)], st);
        }
        painter.circle_filled(c, r * 0.80, Color32::from_rgb(24, 31, 38));
        painter.circle_filled(c + vec2(0.0, -1.0), r * 0.78, Color32::from_rgb(50, 62, 73));
        painter.circle_filled(c, r * 0.40, Color32::from_rgb(12, 17, 22));
        painter.circle_stroke(c, r * 0.40, Stroke::new(1.5_f32, theme::ACIER));
        let knob = c + vec2(self.h_angle.cos(), self.h_angle.sin()) * (r * 0.60);
        painter.circle_filled(knob + vec2(0.0, 2.0), 12.5, Color32::from_rgb(20, 26, 32));
        painter.circle_filled(knob, 11.5, Color32::from_rgb(140, 156, 168));
        painter.circle_filled(
            knob + vec2(0.0, -1.5),
            8.5,
            Color32::from_rgb(206, 216, 223),
        );
        let col = if enabled {
            AXIS_COL[self.h_axis]
        } else {
            Color32::DARK_GRAY
        };
        // axis well visible while turning: ring in the axis color
        if enabled
            && self
                .wheel_live
                .is_some_and(|(_, _, t)| t.elapsed() < Duration::from_millis(400))
        {
            painter.circle_stroke(c, r + 1.0, Stroke::new(5.0_f32, col));
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        painter.text(
            c - vec2(0.0, 9.0),
            Align2::CENTER_CENTER,
            LETTERS[self.h_axis],
            FontId::proportional(24.0),
            col,
        );
        painter.text(
            c + vec2(0.0, 13.0),
            Align2::CENTER_CENTER,
            self.ax_step_label(self.h_axis),
            FontId::monospace(13.0),
            TEXT,
        );

        let mut clicks = 0i32;
        if resp.hovered() {
            self.h_acc += ui.input(|i| i.raw_scroll_delta.y);
            while self.h_acc >= 40.0 {
                clicks += 1;
                self.h_acc -= 40.0;
            }
            while self.h_acc <= -40.0 {
                clicks -= 1;
                self.h_acc += 40.0;
            }
        }
        if resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                let prev = p - resp.drag_delta();
                let mut d = (p - c).angle() - (prev - c).angle();
                if d > PI {
                    d -= TAU;
                }
                if d < -PI {
                    d += TAU;
                }
                self.h_rot += d;
                let step_ang = TAU / 50.0;
                while self.h_rot >= step_ang {
                    clicks += 1;
                    self.h_rot -= step_ang;
                }
                while self.h_rot <= -step_ang {
                    clicks -= 1;
                    self.h_rot += step_ang;
                }
            }
        }
        if clicks != 0 {
            self.h_angle += clicks as f32 * TAU / 50.0;
            let ax = self.h_axis;
            let dist = clicks as f64 * self.ax_step(ax);
            let stop = self.rot_stop(ax, self.ax_m(ax) + dist);
            if let Err(w) = &stop {
                self.jog_note = Some((w.clone(), Instant::now()));
            }
            if enabled && stop.is_ok() {
                // capped by the handwheel feed and the axis max rate ($110-$115)
                let vmax = if ax < 3 {
                    self.kin().map_or(f64::MAX, |k| k.vmax[ax])
                } else {
                    self.grbl
                        .get(&(110 + ax as u32))
                        .copied()
                        .filter(|v| *v > 0.0)
                        .unwrap_or(f64::MAX)
                };
                a.cmds.push(Cmd::Wheel {
                    axis: LETTERS[ax],
                    dist,
                    max_feed: self.settings.handle_feed.min(vmax),
                    // precise mode on the small steps: N clicks = N exact steps
                    precise: self.step_idx <= 1,
                    idle_ms: self.settings.handle_stop_ms as u64,
                });
                self.wheel_live = Some((self.screen, self.h_axis, Instant::now()));
            }
        }
        if resp.drag_stopped() && self.wheel_live.is_some() {
            a.cmds.push(Cmd::WheelStop { hard: false });
        }
        resp.on_hover_text(tr("Manivelle : tourner du doigt (horaire = +) ou molette"));
    }

    /// Fixed message zone right of BLOCK DELETE (#36): the most serious message,
    /// "+N" when there are others; a click opens the MESSAGES window.
    fn notes_zone(&mut self, ui: &mut egui::Ui) {
        let notes = self.notes();
        let w = ui.available_width().max(80.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 40.0), Sense::click());
        self.notes_rect = rect;
        let p = ui.painter();
        let fill = notes.first().map_or(CARD, |n| note_fill(n.level));
        p.add(metal::plate(
            rect,
            9.0,
            fill,
            metal::shade(fill, -0.2),
            Stroke::new(1.0_f32, metal::shade(fill, 0.2)),
        ));
        if let Some(n) = notes.first() {
            let more = if notes.len() > 1 {
                format!("+{}  ›", notes.len() - 1)
            } else {
                "›".into()
            };
            let more_w = p
                .text(
                    rect.right_center() - vec2(10.0, 0.0),
                    Align2::RIGHT_CENTER,
                    more,
                    FontId::proportional(16.0),
                    Color32::WHITE,
                )
                .width();
            let mut job = egui::text::LayoutJob::simple_singleline(
                n.text.clone(),
                FontId::proportional(16.0),
                Color32::WHITE,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(
                (rect.width() - more_w - 32.0).max(10.0),
            );
            let g = ui.fonts(|f| f.layout_job(job));
            ui.painter().galley(
                pos2(rect.left() + 10.0, rect.center().y - g.size().y / 2.0),
                g,
                Color32::WHITE,
            );
        }
        if resp.clicked() && !notes.is_empty() {
            self.notes_open = !self.notes_open;
        }
    }

    /// MESSAGES window under the zone: every message in full, with its buttons.
    fn notes_window(&mut self, ctx: &egui::Context, a: &mut Acts) {
        if !self.notes_open {
            return;
        }
        let notes = self.notes();
        if notes.is_empty() {
            self.notes_open = false;
            return;
        }
        let mut open = true;
        egui::Window::new(RichText::new("MESSAGES").strong())
            .id(egui::Id::new("notes-window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(self.notes_rect.right_bottom() + vec2(0.0, 6.0))
            .min_width(560.0)
            .show(ctx, |ui| {
                for n in &notes {
                    self.note_row(ui, n, a);
                }
                ui.label(
                    RichText::new(tr(
                        "RESET efface les messages ; les autres restent tant que leur état dure.",
                    ))
                    .color(DIM),
                );
            });
        if !open {
            self.notes_open = false;
        }
    }

    /// One message of the MESSAGES window, with the buttons it had as a banner.
    fn note_row(&mut self, ui: &mut egui::Ui, n: &Note, a: &mut Acts) {
        let white =
            |t: String, size: f32| RichText::new(t).strong().size(size).color(Color32::WHITE);
        let dark = note_fill(n.level).gamma_multiply(0.6);
        banner_frame(ui, note_fill(n.level), |ui| {
            ui.label(white(n.text.clone(), 16.0));
            match n.kind {
                NoteKind::Alarm => {
                    ui.horizontal(|ui| {
                        if tc::btn(ui, "$H HOMING", vec2(130.0, 42.0), dark, true).clicked() {
                            a.cmds.push(Cmd::Line("$H".into()));
                        }
                        if tc::btn(ui, "$X UNLOCK", vec2(170.0, 42.0), dark, true).clicked() {
                            a.cmds.push(Cmd::Line("$X".into()));
                        }
                    });
                }
                NoteKind::Blocked => {
                    ui.label(RichText::new(t!("CYCLE START et la reprise sont désactivés. Toucher une ligne pour l'ouvrir dans EDIT.", "CYCLE START and restart are disabled. Tap a line to open it in EDIT.")).color(Color32::WHITE));
                    egui::ScrollArea::vertical()
                        .id_salt("blocked-list")
                        .max_height(110.0)
                        .show(ui, |ui| {
                            for p in &self.problems {
                                let t =
                                    t!("ligne {:<5}  {}", "line {:<5}  {}", p.line + 1, p.reason);
                                if ui
                                    .add(egui::SelectableLabel::new(
                                        false,
                                        RichText::new(t)
                                            .monospace()
                                            .color(Color32::from_rgb(255, 205, 205)),
                                    ))
                                    .clicked()
                                {
                                    a.ui.push(UiAct::GotoProblem(p.line));
                                }
                            }
                        });
                }
                NoteKind::Routine => {
                    if let Some(Wait::Prompt(m)) = self.routine.as_ref().map(|r| &r.wait) {
                        ui.label(white(m.clone(), 22.0));
                    }
                    if let Some((t0, total)) = self.warmup {
                        // remaining time from the G4 dwells of the macro (axis moves not counted)
                        let el = t0.elapsed().as_secs_f64();
                        let w = if total > 0.0 {
                            t!(
                                "Réchauffement machine  ·  reste ≈ {}",
                                "Machine warm-up  ·  ≈ {} left",
                                fmt_secs((total - el).max(0.0))
                            )
                        } else {
                            t!(
                                "Réchauffement machine  ·  {}",
                                "Machine warm-up  ·  {}",
                                fmt_secs(el)
                            )
                        };
                        ui.label(white(w, 16.0));
                    }
                    if tc::btn(ui, "CANCEL (RESET)", vec2(170.0, 42.0), RED, true).clicked() {
                        a.ui.push(UiAct::AbortRoutine);
                    }
                }
                NoteKind::OpPause => {
                    let Some(p) = &self.op_pause else { return };
                    if p.returning {
                        return;
                    }
                    let sub = match &p.unreliable {
                        Some(w) => t!(
                            "Retour automatique désactivé ({w}) : CYCLE START annule et prépare la reprise à la ligne {}",
                            "Automatic return disabled ({w}): CYCLE START cancels and prepares the restart at line {}",
                            p.next + 1
                        ),
                        None => t!("Reprise à la ligne {}. Offsets, G92, TLO et changement d'outil bloqués.", "Resume at line {}. Offsets, G92, TLO and tool change blocked.", p.next + 1),
                    };
                    ui.label(RichText::new(sub).color(Color32::WHITE));
                    ui.horizontal(|ui| {
                        let ok = self.st.state == "Idle";
                        let plasma = self.settings.plasma();
                        let stop = if plasma {
                            "TORCH OFF (M5)"
                        } else {
                            "SPINDLE STOP (M5)"
                        };
                        if tc::btn(ui, stop, vec2(190.0, 44.0), dark, ok).clicked() {
                            a.cmds.push(Cmd::Line("M5".into()));
                        }
                        if !plasma
                            && tc::btn(ui, "COOLANT OFF (M9)", vec2(190.0, 44.0), dark, ok)
                                .clicked()
                        {
                            a.cmds.push(Cmd::Line("M9".into()));
                        }
                    });
                }
                NoteKind::StartRefused => {
                    if tc::btn(ui, "MEMORY", vec2(120.0, 40.0), dark, true).clicked() {
                        self.screen = Screen::Memory;
                        self.start_note = None;
                    }
                }
                NoteKind::Report => {
                    let url = self
                        .report_note
                        .as_ref()
                        .map(|r| r.url.clone())
                        .unwrap_or_default();
                    if !url.is_empty()
                        && tc::btn(ui, "OPEN", vec2(100.0, 40.0), dark, true).clicked()
                    {
                        let _ = report::open_in_browser(&url);
                    }
                }
                NoteKind::Maintenance => {
                    ui.horizontal(|ui| {
                        if tc::btn(ui, "MAINTENANCE", vec2(170.0, 40.0), dark, true).clicked() {
                            self.screen = Screen::Machine;
                            self.mach_sub = MachSub::Maintenance;
                        }
                        if tc::btn(ui, "LATER", vec2(100.0, 40.0), dark, true).clicked() {
                            self.maint_hidden = true;
                        }
                    });
                }
                _ => {}
            }
        });
    }

    // ---- MEM screen (running) ---------------------------------------------------------

    fn screen_memory(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        if self.prog.is_none() {
            ui.add_space(70.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("MEMORY").size(44.0).strong().color(ACCENT));
                ui.label(RichText::new(tr("Aucun programme en mémoire")).size(22.0).color(TEXT));
                ui.label(RichText::new(t!("Les programmes entrent par LIST PROG : NEW, IMPORT, ou un programme VPS enregistré.", "Programs come in through LIST PROG: NEW, IMPORT, or a saved VPS program.")).color(DIM));
                ui.add_space(16.0);
                if tc::btn(ui, "📂  LIST PROG", vec2(320.0, 64.0), tc::ACCENT_BG, !self.streaming).on_hover_text(tr("Choisir un programme dans la machine")).clicked() {
                    self.screen = Screen::ListProg;
                }
            });
            return;
        }
        let run = self.streaming;
        let conn = self.connected();
        self.mem_header(ui);

        // --- Controls: file, SINGLE BLOCK / OPTION STOP / BLOCK DELETE, resume
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if tc::btn(ui, "📂 LIST PROG", vec2(140.0, 44.0), tc::ACCENT_BG, !run)
                .on_hover_text(tr("Choisir un programme dans la machine"))
                .clicked()
            {
                self.screen = Screen::ListProg;
            }
            let has_path = self.prog.as_ref().is_some_and(|p| p.path.is_some());
            if tc::btn(ui, "↻ RELOAD", vec2(132.0, 44.0), CARD_HI, !run && has_path).clicked() {
                a.ui.push(UiAct::Reload);
            }
            vsep(ui, 44.0);
            for (v, t) in [
                (MemView::Program, "PROGRAM"),
                (MemView::Graphics, "GRAPHICS"),
                (MemView::Check, "PROGRAM CHECK"),
            ] {
                tc::choice(
                    ui,
                    &mut self.mem_view,
                    v,
                    t,
                    vec2(if v == MemView::Check { 160.0 } else { 120.0 }, 44.0),
                );
            }
            vsep(ui, 44.0);
            let total = self.prog.as_ref().map_or(1, |p| p.raw.len().max(1));
            let mut line1 = (self.restart_line + 1) as u32;
            ui.label(tr("Ligne N"));
            ui.add_enabled_ui(!run, |ui| {
                if tc::int_field(
                    ui,
                    &mut line1,
                    &NumSpec::new(tr("Démarrer à la ligne"), 0)
                        .range(1.0, total as f64)
                        .width(90.0),
                ) {
                    self.restart_line = line1.max(1) as usize - 1;
                }
            });
            let why = self
                .blocked()
                .or_else(|| self.stream_block())
                .or_else(|| self.goal_block());
            let r = tc::btn(
                ui,
                "RESTART…",
                vec2(110.0, 44.0),
                CARD_HI,
                !run && conn && why.is_none(),
            )
            .on_hover_text(tr(
                "Démarrer à la ligne N : dégagement, modes, outil, broche, approche",
            ));
            let r = match why {
                Some(w) => r.on_disabled_hover_text(w),
                None => r,
            };
            if r.clicked() {
                a.ui.push(UiAct::PrepareRestart);
            }
            if tc::lamp(ui, "FOLLOW", self.follow, vec2(104.0, 44.0))
                .on_hover_text(tr("Suivre la ligne active"))
                .clicked()
            {
                self.follow = !self.follow;
            }
        });
        if let Some(w) = self.limit_check() {
            ui.label(
                RichText::new(t!(
                    "⚠ Hors course : {}",
                    "⚠ Out of travel: {}",
                    w.replace('\n', " | ")
                ))
                .color(Color32::from_rgb(255, 120, 80)),
            );
        }
        if self.prog.as_ref().is_some_and(|p| p.an.has_g53) {
            ui.label(
                RichText::new(tr("Contient des G53 (coordonnées machine) : non dessinés."))
                    .color(DIM),
            );
        }

        let mut rest = ui.available_rect_before_wrap();
        // PROGRAM CHECK has its own positions
        if self.mem_view != MemView::Check && rest.width() >= 1000.0 && rest.height() >= 300.0 {
            let w = (rest.width() * 0.29).clamp(330.0, 460.0);
            let side = Rect::from_min_max(pos2(rest.right() - w, rest.top()), rest.max);
            rest.max.x = side.left() - 10.0;
            self.cockpit(ui, side);
        }
        match self.mem_view {
            MemView::Program => {
                let (list_r, sub_r) = Self::split_sub(rest, self.sub_info().is_some());
                ui.allocate_new_ui(UiBuilder::new().max_rect(list_r), |ui| {
                    self.memory_listing(ui)
                });
                if let Some(r) = sub_r {
                    ui.allocate_new_ui(UiBuilder::new().max_rect(r), |ui| self.sub_panel(ui));
                }
            }
            MemView::Graphics => {
                ui.allocate_new_ui(UiBuilder::new().max_rect(rest), |ui| {
                    self.memory_graphics(ui)
                });
            }
            MemView::Check => self.check_view(ui, rest),
        }
        ui.allocate_rect(rest, Sense::hover());
    }

    /// A page with the operator's station on its right, if `need` points are left to it.
    fn beside_cockpit(
        &mut self,
        ui: &mut egui::Ui,
        need: f32,
        page: impl FnOnce(&mut Self, &mut egui::Ui),
    ) {
        let r = ui.available_rect_before_wrap();
        let w = (r.width() * 0.26).clamp(330.0, 440.0);
        // MDI › PROGRAM CHECK has its own positions
        let own = self.screen == Screen::Mdi && self.mdi_check;
        if own || r.width() - w - 12.0 < need || r.height() < 300.0 {
            return page(self, ui);
        }
        let (left, side) = r.split_left_right_at_x(r.right() - w);
        self.cockpit(ui, side);
        let left = left.with_max_x(left.right() - 12.0);
        let used = ui.allocate_new_ui(UiBuilder::new().max_rect(left), |ui| {
            // whatever a page draws, the positions stay readable (#112)
            ui.set_clip_rect(left.expand(4.0).intersect(ui.clip_rect()));
            page(self, ui)
        });
        self.page_over = used.response.rect.right() - left.right();
    }

    /// Positions in one row, for a page too narrow for the operator's station.
    fn position_strip(&self, ui: &mut egui::Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        let p = ui.painter();
        p.add(tc::card_plate(r));
        let axes = self.axes();
        let w = (r.width() - 12.0) / axes.len() as f32;
        let size = ((w - 48.0) / (9.0 * MONO_W)).clamp(12.0, 22.0);
        for (n, ax) in axes.iter().enumerate() {
            let x = r.left() + 8.0 + n as f32 * w;
            let tile = Rect::from_center_size(pos2(x + 13.0, r.center().y), vec2(24.0, 24.0));
            axis_tile(p, tile, &self.ax_name(ax.id), ax.id);
            p.text(
                pos2(x + w - 8.0, r.center().y),
                Align2::RIGHT_CENTER,
                self.ax_fmt(ax.id, self.ax_w(ax.id)),
                FontId::monospace(size),
                Color32::WHITE,
            );
        }
    }

    /// Operator's station beside the program: positions with the distance to go, real feed
    /// and spindle, tool and work offset. Painted only, nothing to touch.
    fn cockpit(&mut self, ui: &egui::Ui, r: Rect) {
        let p = ui.painter().with_clip_rect(r.expand(1.0));
        let ctx = ui.ctx();
        p.add(tc::card_plate(r));
        let r = r.shrink2(vec2(14.0, 10.0));
        let label = |at: egui::Pos2, al: Align2, t: &str| {
            p.text(at, al, t, metal::strong(ctx, 14.0), DIM);
        };
        let strong = metal::strong(ctx, 17.0);
        // --- title: work offset and unit
        metal::title_mark(&p, r.left_top() + vec2(0.0, 9.0), 13.0);
        label(
            r.left_top() + vec2(26.0, 9.0),
            Align2::LEFT_CENTER,
            &format!("POSITION {}", self.modal.wcs()),
        );
        label(
            r.right_top() + vec2(0.0, 9.0),
            Align2::RIGHT_CENTER,
            ulabel(self.settings.inch),
        );
        // --- axes: the room left by the feed / spindle and the tool line
        let axes = self.axes();
        let (top, foot) = (r.top() + 24.0, 118.0);
        let row = ((r.height() - 24.0 - foot) / axes.len() as f32).clamp(28.0, 112.0);
        let size = (row * 0.62)
            .min((r.width() - 60.0) / (9.0 * MONO_W))
            .min(60.0);
        // the block of the program in memory: unknown while MDI runs
        let mem = self.streaming && !self.mdi_running;
        let mv = mem.then(|| self.active_move()).flatten();
        for (n, ax) in axes.iter().enumerate() {
            let k = ax.id;
            let y = top + n as f32 * row;
            let chip = (row - 10.0).min(size.max(26.0) * 1.05);
            let tile = Rect::from_min_size(pos2(r.left(), y + 3.0), vec2(chip * 0.9, chip));
            axis_tile(&p, tile, &self.ax_name(k), k);
            p.text(
                pos2(r.right(), tile.center().y),
                Align2::RIGHT_CENTER,
                self.ax_fmt(k, self.ax_w(k)),
                FontId::monospace(size),
                Color32::WHITE,
            );
            // distance to go (known for X Y Z), when the row has room for it
            if row >= 56.0 {
                let y = tile.bottom() + 9.0;
                let (txt, frac) = match mv {
                    Some((s, e)) if k < 3 => {
                        let d = e[k] - self.prog_pos()[k];
                        let len = (e[k] - s[k]).abs();
                        let f = if len > 1e-6 {
                            1.0 - (d.abs() / len).min(1.0)
                        } else {
                            1.0
                        };
                        (self.ax_fmt(k, d), f as f32)
                    }
                    _ => ("—".to_string(), 0.0),
                };
                p.text(
                    pos2(r.right(), y),
                    Align2::RIGHT_CENTER,
                    txt,
                    FontId::monospace(14.0),
                    if frac > 0.0 && frac < 1.0 {
                        tc::LAMP
                    } else {
                        DIM
                    },
                );
                let g =
                    Rect::from_min_max(pos2(r.left(), y - 3.0), pos2(r.right() - 110.0, y + 3.0));
                metal::gauge(&p, g, frac, theme::VANADIUM, None);
            }
        }
        // --- feed and spindle, side by side
        let inch = self.settings.inch;
        let line = if self.streaming {
            self.active_line()
        } else {
            self.restart_line
        };
        let mdi = self.screen == Screen::Mdi;
        let (prog_f, prog_s, next) = match self.mem_info(line) {
            Some(i) if !mdi => (i.feed_mm, i.s, i.next_tool),
            _ => (0.0, 0.0, None),
        };
        // --- what is left on a big screen: machine position, active codes, next tool
        let mut y = top + axes.len() as f32 * row + 4.0;
        let end = r.bottom() - foot;
        let mut block = |title: &str, body: &str, col: Color32| {
            let g = p.layout(body.to_string(), FontId::monospace(16.0), col, r.width());
            let h = 26.0 + g.size().y + 10.0;
            if y + h > end {
                return;
            }
            label(pos2(r.left(), y + 12.0), Align2::LEFT_CENTER, title);
            p.galley(pos2(r.left(), y + 24.0), g, col);
            y += h;
        };
        let mach: Vec<String> = axes
            .iter()
            .map(|x| {
                format!(
                    "{}{}",
                    self.ax_name(x.id),
                    self.ax_fmt(x.id, self.ax_m(x.id))
                )
            })
            .collect();
        block("MACHINE", &mach.join("  "), theme::VIF);
        // GRBL gives its modal codes at rest only: out of date while a program runs
        if !self.streaming && !self.modal.words.is_empty() {
            block(tr("CODES ACTIFS"), &self.modal.words.join(" "), TEXT);
        }
        if let Some(t) = next {
            let d = self.tools.iter().find(|x| x.num == t);
            let d = d.map_or(String::new(), |x| format!("  {}", x.desc));
            block(
                &t!("PROCHAIN OUTIL", "NEXT TOOL"),
                &format!("T{t}{d}"),
                TEXT,
            );
        }
        let y = r.bottom() - foot + 6.0;
        p.line_segment(
            [pos2(r.left(), y), pos2(r.right(), y)],
            Stroke::new(1.0_f32, LINE),
        );
        let half = (r.width() - 20.0) / 2.0;
        let vmax = self
            .kin()
            .map(|k| k.vmax.iter().take(3).cloned().fold(0.0, f64::max))
            .unwrap_or(self.settings.rapid)
            .max(1.0);
        let u = unit_f(inch);
        let smax = self.settings.spindle_max.max(1.0);
        let feed = if inch {
            format!("{:.1}", self.st.feed / u)
        } else {
            format!("{:.0}", self.st.feed)
        };
        let (s_name, s_val, s_unit) = if self.settings.plasma() {
            let on = if self.torch_on() { "ON" } else { "OFF" };
            (t!("TORCHE", "TORCH"), on.to_string(), "")
        } else {
            let v = format!("{:.0}", self.st.spindle);
            (tr("BROCHE").to_string(), v, tr("tr/min"))
        };
        let blocks = [
            (
                tr("AVANCE").to_string(),
                feed,
                if inch { tr("po/min") } else { "mm/min" },
                self.st.feed / vmax,
                prog_f / vmax,
                self.st.feed > 0.0,
                theme::VANADIUM,
            ),
            (
                s_name,
                s_val,
                s_unit,
                self.st.spindle / smax,
                prog_s / smax,
                self.st.spindle > 0.0,
                theme::ETAT_RUN,
            ),
        ];
        for (i, (name, val, unit, frac, mark, live, col)) in blocks.into_iter().enumerate() {
            let x = r.left() + i as f32 * (half + 20.0);
            label(pos2(x, y + 14.0), Align2::LEFT_CENTER, &name);
            label(pos2(x + half, y + 14.0), Align2::RIGHT_CENTER, unit);
            p.text(
                pos2(x + half, y + 39.0),
                Align2::RIGHT_CENTER,
                val,
                FontId::monospace(27.0),
                if live { theme::VIF } else { DIM },
            );
            let g = Rect::from_min_size(pos2(x, y + 58.0), vec2(half, 9.0));
            let mark = (mark > 0.0).then_some(mark as f32);
            metal::gauge(&p, g, frac as f32, col, mark);
        }
        // --- tool, next tool, coolant
        let y = r.bottom() - 12.0;
        let t = self.settings.current_tool;
        let desc = self
            .tools
            .iter()
            .find(|x| x.num == t)
            .map_or(String::new(), |x| format!("  {}", x.desc));
        let (flood, mist) = (self.st.acc.contains('F'), self.st.acc.contains('M'));
        let cool = match (flood, mist) {
            (true, true) => "M7 M8",
            (true, false) => "M8",
            (false, true) => "M7",
            _ => "M9",
        };
        let c = p.text(
            pos2(r.right(), y),
            Align2::RIGHT_CENTER,
            cool,
            strong.clone(),
            if flood || mist { theme::VIF } else { DIM },
        );
        p.with_clip_rect(Rect::from_min_max(
            r.min,
            pos2(c.left() - 8.0, r.bottom() + 4.0),
        ))
        .text(
            pos2(r.left(), y),
            Align2::LEFT_CENTER,
            format!("T{t}{desc}"),
            strong,
            TEXT,
        );
    }

    /// PROGRAM CHECK view of MEMORY, or of MDI inside `in_mdi` (#72).
    fn check_view(&mut self, ui: &mut egui::Ui, rest: Rect) {
        // PROGRAM CHECK: program + distance to go on the left, graphic on the right
        let gap = 10.0;
        let lw = (rest.width() * 0.5).floor();
        let dtg_h = 205.0 + 46.0;
        let left = Rect::from_min_size(rest.min, vec2(lw, rest.height()));
        let list_r =
            Rect::from_min_size(left.min, vec2(lw, (left.height() - dtg_h - gap).max(120.0)));
        let dtg_r = Rect::from_min_max(pos2(left.min.x, list_r.max.y + gap), left.max);
        let right = Rect::from_min_max(pos2(left.max.x + gap, rest.min.y), rest.max);
        // no SUB-PROGRAM panel for the MDI program
        let sub = !self.mdi_view && self.sub_info().is_some();
        let (list_r, sub_r) = Self::split_sub(list_r, sub);
        ui.allocate_new_ui(UiBuilder::new().max_rect(list_r), |ui| {
            self.memory_listing(ui)
        });
        if let Some(r) = sub_r {
            ui.allocate_new_ui(UiBuilder::new().max_rect(r), |ui| self.sub_panel(ui));
        }
        // #38: the real feed of the machine under the distance to go
        let feed_r = Rect::from_min_max(pos2(dtg_r.min.x, dtg_r.max.y - 40.0), dtg_r.max);
        let dtg_r = Rect::from_min_max(dtg_r.min, pos2(dtg_r.max.x, feed_r.min.y - 6.0));
        ui.allocate_new_ui(UiBuilder::new().max_rect(dtg_r), |ui| self.dtg_card(ui));
        let (real, rest_txt) = self.feed_line();
        ui.allocate_new_ui(UiBuilder::new().max_rect(feed_r), |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(12.0);
                ui.label(head(tr("AVANCE")));
                ui.label(
                    RichText::new(real)
                        .monospace()
                        .size(24.0)
                        .color(if self.st.feed > 0.0 { CYAN } else { DIM }),
                );
                ui.label(RichText::new(rest_txt).size(15.0).color(DIM));
            });
        });
        ui.allocate_new_ui(UiBuilder::new().max_rect(right), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                Self::view_buttons(ui, &mut self.mem_gfx, vec2(72.0, 36.0));
            });
            let sz = ui.available_size();
            self.path_view(ui, sz, GView::Check);
        });
    }

    /// The program shown is the one running (MEMORY, or MDI inside `in_mdi`).
    fn shown_running(&self) -> bool {
        self.streaming && self.mdi_running == self.mdi_view
    }

    /// Program on the left, SUB-PROGRAM panel on the right (if visible).
    fn split_sub(r: Rect, show: bool) -> (Rect, Option<Rect>) {
        if !show {
            return (r, None);
        }
        let w = (r.width() * 0.42).clamp(220.0, 360.0);
        let left = Rect::from_min_max(r.min, pos2(r.max.x - w - 10.0, r.max.y));
        (
            left,
            Some(Rect::from_min_max(pos2(r.max.x - w, r.min.y), r.max)),
        )
    }

    /// Content of the SUB-PROGRAM panel: routine (M6, probing) or current line
    /// using an extended feature (emulated or native).
    fn sub_info(&self) -> Option<SubInfo> {
        if let Some(r) = &self.routine {
            let left = r.steps.len();
            let total = self.routine_total.max(left);
            let done = total - left;
            let mut lines: Vec<String> = (0..done).map(|_| "✓".to_string()).collect();
            lines.extend(r.steps.iter().map(routine_step_label));
            return Some(SubInfo {
                title: t!("SOUS-PROGRAMME — {}", "SUBPROGRAM — {}", r.name),
                lines,
                cur: Some(done),
                progress: format!("{}/{}", (done + 1).min(total), total),
                note: None,
            });
        }
        if !self.streaming || self.mdi_running {
            return None;
        }
        let line = self.active_line();
        let x = match &self.sub_cache {
            Some((l, g, x)) if *l == line && *g == self.caps_gen => x.clone()?,
            _ => return None,
        };
        let title = t!(
            "SOUS-PROGRAMME — ligne {}",
            "SUBPROGRAM — line {}",
            line + 1
        );
        match x.mode {
            Mode::Emulated => {
                let n = x.lines.len();
                if n == 0 {
                    return None;
                }
                // current sub-line: the one after the last finished
                let cur = match self.sub_at {
                    Some(at) if at.source == line => (at.sub + 1).min(n - 1),
                    _ => 0,
                };
                Some(SubInfo {
                    title,
                    lines: x.lines,
                    cur: Some(cur),
                    progress: format!("{}/{n}", cur + 1),
                    note: Some(x.description),
                })
            }
            Mode::Native if !x.description.is_empty() => Some(SubInfo {
                title,
                lines: x.lines,
                cur: None,
                progress: String::new(),
                note: Some(format!(
                    "{} · {}",
                    x.description,
                    t!(
                        "exécuté par le contrôleur (natif)",
                        "executed by the controller (native)"
                    )
                )),
            }),
            Mode::Native => None,
        }
    }

    /// Expansion of the current line, modal state rebuilt (recomputed when the line changes).
    fn refresh_sub_cache(&mut self) {
        if !self.streaming || self.mdi_running {
            self.sub_cache = None;
            return;
        }
        let line = self.active_line();
        if matches!(&self.sub_cache, Some((l, g, _)) if *l == line && *g == self.caps_gen) {
            return;
        }
        let Some(p) = self.prog.as_ref() else { return };
        // restart from the already-advanced translator if the line is further on (normal case), otherwise from the start
        let mut st = match self.sub_tr.take() {
            Some((next, g, t)) if g == self.caps_gen && next <= line => (next, t),
            _ => {
                let mut t = Translator::new(self.caps.clone()).with_tools(self.tool_radii());
                t.prepare(&p.clean);
                t.set_serial(self.run_serial);
                (0, t)
            }
        };
        for (i, l) in p.clean.iter().enumerate().take(line).skip(st.0) {
            let _ = st.1.translate(i, l);
        }
        let x = p
            .clean
            .get(line)
            .and_then(|l| st.1.clone().translate(line, l).ok());
        self.sub_tr = Some((line, self.caps_gen, st.1));
        self.sub_cache = Some((line, self.caps_gen, x));
    }

    fn sub_panel(&self, ui: &mut egui::Ui) {
        let Some(info) = self.sub_info() else { return };
        tc::card(ui, "", |ui| {
            ui.set_min_size(ui.available_size() - vec2(24.0, 20.0));
            ui.horizontal(|ui| {
                ui.label(head(&info.title));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(&info.progress)
                            .size(18.0)
                            .strong()
                            .color(CYAN),
                    );
                });
            });
            if let Some(n) = &info.note {
                ui.label(RichText::new(n).color(DIM));
            }
            egui::ScrollArea::vertical()
                .id_salt("sub-lines")
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    for (i, l) in info.lines.iter().enumerate() {
                        let on = info.cur == Some(i);
                        let txt = RichText::new(format!("{:>4}  {l}", i + 1))
                            .monospace()
                            .color(if on { Color32::WHITE } else { TEXT });
                        let r = ui.add(egui::Label::new(if on {
                            txt.background_color(tc::ACCENT_BG)
                        } else {
                            txt
                        }));
                        if on && self.follow {
                            r.scroll_to_me(Some(egui::Align::Center));
                        }
                    }
                });
        });
    }

    /// Program list: active line (blue) or start line (yellow), touch = choose N.
    fn memory_listing(&mut self, ui: &mut egui::Ui) {
        let Some(p) = &self.prog else { return };
        let run = self.streaming && (!self.mdi_view || self.mdi_running);
        let cur = self.active_line();
        let row_h = 30.0;
        let restart = self.restart_line;
        let mut clicked: Option<usize> = None;
        let follow = self.follow;
        let mut find = std::mem::take(&mut self.mem_find);
        let mut go: Option<bool> = None;
        let scroll = self.mem_scroll.take();
        let miss = self.mem_miss;
        egui::Frame::none()
            .fill(FIELD)
            .stroke(Stroke::new(1.0_f32, LINE))
            .inner_margin(6.0)
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    ui.label(head(tr("PROGRAMME")));
                    // search a code (#54): ↓ next, ↑ previous, ENTER = next
                    ui.add_space(12.0);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut find)
                            .hint_text(tr("Chercher (M01, T6…)"))
                            .font(FontId::monospace(15.0))
                            .desired_width(150.0),
                    );
                    if r.has_focus() {
                        let (dn, up) = ui.input_mut(|i| {
                            (
                                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                            )
                        });
                        go = if dn {
                            Some(true)
                        } else if up {
                            Some(false)
                        } else {
                            None
                        };
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        go = Some(true);
                        r.request_focus();
                    }
                    if tc::btn(ui, "PREV", vec2(66.0, 30.0), CARD_HI, !find.is_empty())
                        .on_hover_text(tr("Précédent (↑ dans le champ)"))
                        .clicked()
                    {
                        go = Some(false);
                    }
                    if tc::btn(ui, "NEXT", vec2(66.0, 30.0), CARD_HI, !find.is_empty())
                        .on_hover_text(tr("Suivant (↓ dans le champ)"))
                        .clicked()
                    {
                        go = Some(true);
                    }
                    if miss {
                        ui.label(
                            RichText::new(t!("« {} » introuvable", "“{}” not found", find))
                                .color(AMBER),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(head(if run {
                            tr("bloc en cours d'exécution")
                        } else if self.mdi_view {
                            // MDI always starts at its first line
                            tr("programme MDI : départ ligne 1")
                        } else {
                            tr("toucher une ligne = départ (ligne N)")
                        }));
                    });
                });
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut sa = egui::ScrollArea::vertical().auto_shrink([false; 2]);
                let visible = (ui.available_height() / row_h).floor().max(3.0);
                if let Some(l) = scroll {
                    sa = sa.vertical_scroll_offset(
                        (l as f32 - (visible / 3.0).floor()).max(0.0) * row_h,
                    );
                } else if follow && run {
                    let top = (cur as f32 - (visible / 3.0).floor()).max(0.0);
                    sa = sa.vertical_scroll_offset(top * row_h);
                }
                sa.show_rows(ui, row_h, p.raw.len(), |ui, range| {
                    for i in range {
                        let (rect, resp) = ui
                            .allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                        let painter = ui.painter();
                        let active = run && i == cur;
                        if active {
                            painter.rect_filled(rect, 0.0, Color32::from_rgb(0, 62, 102));
                            painter.rect_filled(
                                Rect::from_min_size(
                                    rect.min + vec2(0.0, 3.0),
                                    vec2(4.0, row_h - 6.0),
                                ),
                                2.0,
                                ACCENT,
                            );
                        } else if !run && i == restart {
                            painter.rect_filled(rect, 0.0, Color32::from_rgb(78, 60, 16));
                            painter.rect_filled(
                                Rect::from_min_size(
                                    rect.min + vec2(0.0, 3.0),
                                    vec2(4.0, row_h - 6.0),
                                ),
                                2.0,
                                tc::LAMP,
                            );
                        } else if resp.hovered() {
                            painter.rect_filled(rect, 0.0, CARD);
                        }
                        painter.text(
                            pos2(rect.left() + 56.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            (i + 1).to_string(),
                            FontId::monospace(13.0),
                            if active { TEXT } else { DIM },
                        );
                        let mut job = tc::gcode_job(
                            &p.raw[i],
                            FontId::monospace(if active { 17.5 } else { 15.5 }),
                            run && i < cur,
                        );
                        job.wrap.max_rows = 1;
                        job.wrap.max_width = rect.width() - 70.0;
                        let galley = ui.fonts(|f| f.layout_job(job));
                        painter.galley(
                            pos2(rect.left() + 68.0, rect.center().y - galley.size().y / 2.0),
                            galley,
                            TEXT,
                        );
                        if resp.clicked() && !run {
                            clicked = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = clicked {
            self.restart_line = i;
        }
        if let Some(down) = go {
            // from the start line (stopped) or the running block
            let from = if run { cur } else { restart };
            match find_line(&p.raw, &find, from, down) {
                Some(l) => {
                    if !run {
                        self.restart_line = l;
                    }
                    self.mem_scroll = Some(l);
                    self.mem_miss = false;
                }
                None => self.mem_miss = true,
            }
        }
        if find.is_empty() {
            self.mem_miss = false;
        }
        self.mem_find = find;
    }

    /// Preset graphic views.
    fn view_buttons(ui: &mut egui::Ui, g: &mut Gfx, size: Vec2) {
        for (name, yaw, pitch) in [
            ("TOP", 0.0f32, 90.0f32),
            ("FRONT", 0.0, 0.0),
            ("SIDE", -90.0, 0.0),
            ("ISO", -35.0, 35.0),
        ] {
            if g.flat {
                break;
            }
            if tc::btn(ui, name, size, CARD_HI, true).clicked() {
                g.yaw = yaw.to_radians();
                g.pitch = pitch.to_radians();
                g.zoom = 1.0;
                g.pan = Vec2::ZERO;
            }
        }
        for (t, f) in [("−", 1.0 / 1.4), ("+", 1.4)] {
            if tc::btn(ui, t, vec2(44.0, size.y), CARD_HI, true)
                .on_hover_text(tr("Zoom"))
                .clicked()
            {
                g.zoom = (g.zoom * f).clamp(0.05, 80.0);
            }
        }
        // framing: whole machine travel, or only the toolpath
        let (label, tip) = if g.part {
            (
                "MACHINE",
                t!(
                    "Voir toute la course de la machine",
                    "Show the whole machine travel"
                ),
            )
        } else {
            ("PART", t!("Zoomer sur le parcours", "Zoom on the toolpath"))
        };
        if tc::btn(
            ui,
            label,
            vec2((size.x * 1.25).max(80.0), size.y),
            tc::ACCENT_BG,
            true,
        )
        .on_hover_text(tip)
        .clicked()
        {
            g.part = !g.part;
            g.zoom = 1.0;
            g.pan = Vec2::ZERO;
        }
    }

    /// Machine travel in work coordinates (SETTING, or $130-$132 in AUTO), if known.
    fn env_work(&self) -> Option<([f32; 3], [f32; 3])> {
        let wco = self.st.wco;
        let lo: [f32; 3] = std::array::from_fn(|k| (self.settings.env_min[k] - wco[k]) as f32);
        let hi: [f32; 3] = std::array::from_fn(|k| (self.settings.env_max[k] - wco[k]) as f32);
        (0..3).all(|k| hi[k] > lo[k]).then_some((lo, hi))
    }

    fn mem_header(&self, ui: &mut egui::Ui) {
        let Some(p) = &self.prog else { return };
        let an = &p.an;
        let run = self.streaming;
        let total = p.raw.len().max(1);
        let cur = self.active_line();
        let elapsed = self
            .cycle_t
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        let remain = if run {
            (an.total - an.time_end.get(cur).copied().unwrap_or(0.0)).max(0.0)
        } else {
            an.total
        };
        let frac = if !run {
            if self.acked >= total {
                1.0
            } else {
                0.0
            }
        } else if an.total > 0.0 {
            1.0 - (remain / an.total) as f32
        } else {
            cur as f32 / total as f32
        };
        let (mode, mcol) = if self.mdi_running {
            (tr("MDI EN COURS (MEMORY en attente)"), tc::LAMP)
        } else if !run {
            if self.connected() {
                (tr("PRÊT"), Color32::from_rgb(70, 200, 90))
            } else {
                (tr("HORS LIGNE"), DIM)
            }
        } else if self.paused {
            ("SINGLE BLOCK", tc::LAMP)
        } else if matches!(self.st.state.as_str(), "Hold" | "Door") {
            (tr("EN PAUSE"), tc::LAMP)
        } else if self.routine.is_some() {
            (tr("CHANGEMENT D'OUTIL"), tc::LAMP)
        } else {
            (tr("EN COURS"), FEED_DONE)
        };
        tc::card(ui, "", |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (m, _) = ui.allocate_exact_size(vec2(44.0, 32.0), Sense::hover());
                metal::title_mark(ui.painter(), m.left_center(), 30.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // EDIT = MEMORY: changes not written to the file yet
                    let name = if self.edit.dirty {
                        format!("{} ●", p.name)
                    } else {
                        p.name.clone()
                    };
                    ui.add(
                        egui::Label::new(RichText::new(name).size(20.0).strong().color(TEXT))
                            .truncate(),
                    )
                    .on_hover_text(if self.edit.dirty {
                        t!(
                            "Modifié dans EDIT, pas encore enregistré dans le fichier (SAVE)",
                            "Changed in EDIT, not saved to the file yet (SAVE)"
                        )
                    } else {
                        String::new()
                    });
                    ui.add(
                        egui::Label::new(RichText::new(mode).size(13.5).strong().color(mcol))
                            .extend(),
                    );
                });
                ui.add_space(24.0);
                ui.spacing_mut().item_spacing.x = 28.0;
                let shown = if run { cur + 1 } else { self.restart_line + 1 };
                stat(
                    ui,
                    if run { tr("LIGNE") } else { tr("DÉPART") },
                    format!("{shown} / {total}"),
                    TEXT,
                );
                stat(ui, tr("ÉCOULÉ"), fmt_secs(elapsed), TEXT);
                stat(ui, tr("RESTANT ≈"), fmt_secs(remain), tc::LAMP);
                let pieces = if self.shop.goal > 0 {
                    format!("{} / {}", self.shop.batch, self.shop.goal)
                } else {
                    self.shop.parts.to_string()
                };
                stat(
                    ui,
                    tr("PIÈCES"),
                    pieces,
                    if self.shop.goal_reached() {
                        tc::LAMP
                    } else {
                        TEXT
                    },
                );
            });
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
            metal::gauge(ui.painter(), bar, frac, FEED_DONE, None);
        });
    }

    /// DISTANCE TO GO and work position.
    fn dtg_card(&self, ui: &mut egui::Ui) {
        let run = self.shown_running();
        let pos = self.st.wpos;
        let mv = if run { self.active_move() } else { None };
        let wcs = self.modal.wcs();
        let axes = self.axes();
        // more axes: smaller rows so that the card keeps its place
        let (fs, rh) = if axes.len() > 3 {
            (22.0, 32.0)
        } else {
            (28.0, 40.0)
        };
        tc::card(ui, "", |ui| {
            ui.set_min_width(ui.available_width());
            // the 3 columns share the whole width of the card (no empty space on the right)
            let cw = ((ui.available_width() - 48.0) / 3.0).floor();
            let cell = |ui: &mut egui::Ui, w: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
                ui.allocate_ui_with_layout(
                    vec2(w, rh),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(w);
                        add(ui);
                    },
                );
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                cell(ui, 40.0, &mut |_ui| {});
                cell(ui, cw, &mut |ui| {
                    ui.label(head(tr("DISTANCE RESTANTE")));
                });
                cell(ui, cw, &mut |ui| {
                    ui.label(head(&t!("POSITION {wcs}", "POSITION {wcs}")));
                });
                cell(ui, cw, &mut |ui| {
                    ui.label(head("MACHINE"));
                });
            });
            for ax in &axes {
                let k = ax.id;
                let (txt, col, frac) = match mv {
                    // the distance to go is known for X Y Z (A B C: the position only)
                    Some((s, e)) if k < 3 => {
                        let d = e[k] - self.prog_pos()[k];
                        let len = (e[k] - s[k]).abs();
                        let frac = if len > 1e-6 {
                            1.0 - (d.abs() / len).min(1.0)
                        } else {
                            1.0
                        };
                        (
                            self.ax_fmt(k, d),
                            if d.abs() > 0.0005 { tc::LAMP } else { TEXT },
                            Some(frac as f32),
                        )
                    }
                    _ => ("—".to_string(), DIM, None),
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    cell(ui, 40.0, &mut |ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(fs, fs), Sense::hover());
                        axis_tile(ui.painter(), r, &self.ax_name(k), k);
                    });
                    cell(ui, cw, &mut |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new(format!("{txt:>10}"))
                                    .monospace()
                                    .size(fs)
                                    .color(col),
                            );
                            let (r, _) = ui.allocate_exact_size(
                                vec2((cw - 10.0).min(200.0), 4.0),
                                Sense::hover(),
                            );
                            if let Some(f) = frac {
                                tc::paint_bar(ui.painter(), r, f, AXIS_COL[k].gamma_multiply(0.8));
                            }
                        });
                    });
                    cell(ui, cw, &mut |ui| {
                        let w = if k < 3 {
                            self.ax_fmt(k, pos[k])
                        } else {
                            self.ax_fmt(k, self.ax_w(k))
                        };
                        ui.label(
                            RichText::new(format!("{w:>9}"))
                                .monospace()
                                .size(fs)
                                .color(CYAN),
                        );
                    });
                    cell(ui, cw, &mut |ui| {
                        ui.label(
                            RichText::new(format!("{:>9}", self.ax_fmt(k, self.ax_m(k))))
                                .monospace()
                                .size(fs)
                                .color(CYAN),
                        );
                    });
                });
            }
        });
    }

    /// Real feed of the machine (status report) and, after it, the F programmed on the
    /// active line and the feed override (#38).
    fn feed_line(&mut self) -> (String, String) {
        let inch = self.settings.inch;
        let u = unit_f(inch);
        let line = if self.streaming {
            self.active_line()
        } else {
            self.restart_line
        };
        let pf = self.mem_info(line).map_or(0.0, |i| i.feed_mm);
        let unit = if inch { tr("po/min") } else { "mm/min" };
        let real = if inch {
            format!("{:.1} {unit}", self.st.feed / u)
        } else {
            format!("{:.0} {unit}", self.st.feed)
        };
        let f = if inch {
            format!("{:.1}", pf / u)
        } else {
            format!("{pf:.0}")
        };
        (
            real,
            t!(
                "F{f} programmé  ·  corr. {} %",
                "F{f} programmed  ·  ovr. {} %",
                self.st.ov[0]
            ),
        )
    }

    /// Spindle, feed, tool, time and active code tiles.
    fn mem_tiles(&mut self, ui: &mut egui::Ui) {
        let inch = self.settings.inch;
        let u = unit_f(inch);
        let run = self.streaming;
        let ov = self.st.ov;
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);

        // --- Block values
        let line = if run {
            self.active_line()
        } else {
            self.restart_line
        };
        let (pf, ps, pdir, ptool, next) = self
            .mem_info(line)
            .map(|i| (i.feed_mm, i.s, i.spindle, i.tool, i.next_tool))
            .unwrap_or((0.0, 0.0, 5, 0, None));
        let acc = self.st.acc.clone();
        let dir = if acc.contains('S') {
            ("FWD", Color32::from_rgb(90, 215, 120))
        } else if acc.contains('C') {
            ("REV", Color32::from_rgb(90, 215, 120))
        } else {
            (tr("ARRÊT"), DIM)
        };
        let smax = self.settings.spindle_max.max(1.0);
        let cur_t = self.settings.current_tool;
        let tool = self
            .tools
            .iter()
            .find(|t| t.num == cur_t)
            .map(|t| (t.desc.clone(), t.dia, t.h));
        let total = self.prog.as_ref().map_or(0.0, |p| p.an.total);
        let remain = match &self.prog {
            Some(p) if run => {
                (p.an.total - p.an.time_end.get(line).copied().unwrap_or(0.0)).max(0.0)
            }
            _ => total,
        };
        let elapsed = self
            .cycle_t
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);

        let plasma = self.settings.plasma();
        let (torch, cut) = (self.torch_on(), self.settings.cut().clone());
        ui.columns(2, |c| {
            let prog_dir = match pdir {
                3 => " M3",
                4 => " M4",
                _ => " M5",
            };
            if plasma {
                let mut lines = vec![(t!("{} programmé", "{} programmed", prog_dir.trim()), TEXT)];
                if let Some((v, f)) = &self.st.thc {
                    lines.push((thc_text(*v, f), if f.contains('R') { TEXT } else { DIM }));
                }
                tile(
                    &mut c[0],
                    &t!("TORCHE", "TORCH"),
                    if torch { "ON" } else { "OFF" },
                    "",
                    if torch { AMBER } else { DIM },
                    None,
                    &lines,
                );
            } else {
                tile(
                    &mut c[0],
                    tr("BROCHE"),
                    &format!("{:.0}", self.st.spindle),
                    tr("tr/min"),
                    if self.st.spindle > 0.0 { TEXT } else { DIM },
                    Some((
                        (self.st.spindle / smax) as f32,
                        Color32::from_rgb(90, 215, 205),
                    )),
                    &[
                        (
                            t!(
                                "S{:.0}{prog_dir} programmé",
                                "S{:.0}{prog_dir} programmed",
                                ps
                            ),
                            TEXT,
                        ),
                        (
                            match self.st.rpm_real {
                                Some(r) => t!(
                                    "{}  ·  {} %  ·  mesurée {r:.0}",
                                    "{}  ·  {} %  ·  measured {r:.0}",
                                    dir.0,
                                    ov[2]
                                ),
                                None => t!("{}  ·  corr. {} %", "{}  ·  ovr. {} %", dir.0, ov[2]),
                            },
                            if ov[2] == 100 { dir.1 } else { tc::LAMP },
                        ),
                    ],
                );
            }
            tile(
                &mut c[1],
                tr("AVANCE"),
                &format!("{:.0}", self.st.feed / u),
                if inch { tr("po/min") } else { "mm/min" },
                if self.st.feed > 0.0 { TEXT } else { DIM },
                Some((ov[0] as f32 / 200.0, Color32::from_rgb(120, 220, 140))),
                &[
                    (
                        t!(
                            "F{} programmé",
                            "F{} programmed",
                            if inch {
                                format!("{:.1}", pf / u)
                            } else {
                                format!("{pf:.0}")
                            }
                        ),
                        TEXT,
                    ),
                    (
                        t!(
                            "corr. {} %  ·  rapides {} %",
                            "ovr. {} %  ·  rapids {} %",
                            ov[0],
                            if self.rapid5 { 5 } else { ov[1] }
                        ),
                        if ov[0] == 100 && ov[1] == 100 && !self.rapid5 {
                            DIM
                        } else {
                            tc::LAMP
                        },
                    ),
                ],
            );
        });
        ui.columns(2, |c| {
            if plasma {
                tile(
                    &mut c[0],
                    &t!("SAIGNÉE", "KERF"),
                    &fmt_len(cut.p.kerf, inch),
                    ulabel(inch),
                    Color32::from_rgb(225, 135, 255),
                    None,
                    &[
                        (
                            t!(
                                "Perçage {} · {} s",
                                "Pierce {} · {} s",
                                fmt_len(cut.p.pierce_h, inch),
                                cut.p.pierce_s
                            ),
                            TEXT,
                        ),
                        (t!("Coupe {}", "Cut {}", fmt_len(cut.p.cut_h, inch)), DIM),
                        (cut_label(&cut, inch), DIM),
                    ],
                );
            } else if self.settings.lathe() {
                let t = self.settings.turn_tool();
                let mut lines = vec![(lathe::tool_label(t, inch), TEXT)];
                if !t.desc.trim().is_empty() {
                    lines.push((t.desc.clone(), DIM));
                }
                tile(
                    &mut c[0],
                    tr("OUTIL"),
                    &format!("T{}", t.num),
                    "",
                    Color32::from_rgb(225, 135, 255),
                    None,
                    &lines,
                );
            } else {
                let (desc, dia, h) = tool.clone().unwrap_or((String::new(), 0.0, 0.0));
                let mut lines = vec![(
                    if desc.is_empty() {
                        tr("(pas de description)").to_string()
                    } else {
                        desc
                    },
                    TEXT,
                )];
                lines.push((
                    format!("Ø {}   ·   H {}", fmt_len(dia, inch), fmt_len(h, inch)),
                    DIM,
                ));
                let nxt = match next {
                    Some(n) => t!("Suivant : T{n}", "Next: T{n}"),
                    None => tr("Suivant : —").into(),
                };
                lines.push((nxt, if next.is_some() { tc::LAMP } else { DIM }));
                if ptool != 0 && ptool != cur_t && run {
                    lines.push((
                        t!(
                            "⚠ Le programme attend T{ptool}",
                            "⚠ The program expects T{ptool}"
                        ),
                        Color32::from_rgb(255, 120, 80),
                    ));
                }
                tile(
                    &mut c[0],
                    tr("OUTIL"),
                    &format!("T{cur_t}"),
                    "",
                    Color32::from_rgb(225, 135, 255),
                    None,
                    &lines,
                );
            }
            let tfrac = if total > 0.0 && run {
                1.0 - (remain / total) as f32
            } else {
                0.0
            };
            tile(
                &mut c[1],
                tr("TEMPS"),
                &fmt_secs(remain),
                tr("restant"),
                tc::LAMP,
                Some((tfrac, ACCENT)),
                &[
                    (t!("Écoulé {}", "Elapsed {}", fmt_secs(elapsed)), TEXT),
                    (t!("Total ≈ {}", "Total ≈ {}", fmt_secs(total)), DIM),
                    (
                        t!(
                            "Dernier cycle {}",
                            "Last cycle {}",
                            self.last_cycle
                                .map(|d| fmt_secs(d.as_secs_f64()))
                                .unwrap_or_else(|| "—".into())
                        ),
                        DIM,
                    ),
                ],
            );
        });

        // --- Active codes
        tc::card(ui, tr("CODES ACTIFS"), |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                if self.modal.words.is_empty() {
                    ui.label(RichText::new(tr("En attente de $G…")).color(DIM));
                }
                for w in &self.modal.words {
                    let col = match w.chars().next() {
                        Some('G') => Color32::from_rgb(110, 185, 255),
                        Some('M') => Color32::from_rgb(255, 178, 70),
                        Some('T') => Color32::from_rgb(225, 135, 255),
                        Some('F') => Color32::from_rgb(120, 220, 140),
                        Some('S') => Color32::from_rgb(90, 215, 205),
                        _ => TEXT,
                    };
                    chip(ui, w, col);
                }
                let cool = match (acc.contains('F'), acc.contains('M')) {
                    (true, true) => tr("LIQUIDE + BROUILLARD"),
                    (true, false) => tr("LIQUIDE"),
                    (false, true) => tr("BROUILLARD"),
                    _ => "",
                };
                if !cool.is_empty() {
                    chip(ui, cool, Color32::from_rgb(100, 190, 255));
                }
            });
        });
    }

    // ---- Toolpath (GRAPHICS and MEM preview) ----------------------------------------------

    fn gfx_of(&mut self, view: GView) -> &mut Gfx {
        match view {
            GView::Full => &mut self.gfx,
            GView::Check => &mut self.mem_gfx,
            GView::Mdi => &mut self.mdi_gfx,
        }
    }

    fn path_view(&mut self, ui: &mut egui::Ui, size: Vec2, view: GView) {
        let mut g = *self.gfx_of(view);
        let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let rect = resp.rect;
        painter.add(tc::view_plate(rect));
        // Two fingers: zoom + pan. One finger / left click: rotate.
        let mt = ui.input(|i| i.multi_touch());
        if let Some(m) = mt.filter(|_| resp.contains_pointer() || resp.dragged()) {
            g.zoom = (g.zoom * m.zoom_delta).clamp(0.05, 80.0);
            g.pan += m.translation_delta;
        } else {
            if resp.dragged_by(egui::PointerButton::Primary) {
                g.drag(resp.drag_delta());
            }
            if resp.dragged_by(egui::PointerButton::Secondary)
                || resp.dragged_by(egui::PointerButton::Middle)
            {
                g.pan += resp.drag_delta();
            }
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
        *self.gfx_of(view) = g;
        let mdi = view == GView::Mdi;
        let (an, name) = if mdi {
            (self.mdi_an.as_ref().map(|x| &x.1), "MDI".to_string())
        } else {
            (
                self.prog.as_ref().map(|p| &p.an),
                self.prog.as_ref().map_or(String::new(), |p| p.name.clone()),
            )
        };
        let Some(an) = an.filter(|a| a.has_motion) else {
            let t = if mdi {
                tr("Pas de mouvement dans le programme MDI")
            } else {
                tr("Aucun programme chargé")
            };
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                t,
                FontId::proportional(18.0),
                Color32::GRAY,
            );
            return;
        };
        let proj = |v: [f32; 3]| g.proj(v);
        let mn = an.min.map(|v| v as f32);
        let mx = an.max.map(|v| v as f32);
        let corners: Vec<[f32; 3]> = (0..8)
            .map(|i| {
                [
                    if i & 1 == 0 { mn[0] } else { mx[0] },
                    if i & 2 == 0 { mn[1] } else { mx[1] },
                    if i & 4 == 0 { mn[2] } else { mx[2] },
                ]
            })
            .collect();
        let env = self.env_work();
        // whole machine travel by default (toolpath at its real place), PART: toolpath only
        let fit: Vec<[f32; 3]> = match env.filter(|_| !g.part) {
            Some((lo, hi)) => box_corners(lo, hi)
                .into_iter()
                .chain(corners.iter().copied())
                .collect(),
            None => corners
                .iter()
                .copied()
                .chain(std::iter::once([0.0f32; 3]))
                .collect(),
        };
        let mut bx = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for c in &fit {
            let (x, y) = proj(*c);
            bx = (bx.0.min(x), bx.1.max(x), bx.2.min(y), bx.3.max(y));
        }
        let w = (bx.1 - bx.0).max(1.0);
        let h = (bx.3 - bx.2).max(1.0);
        let scale = (rect.width() / w).min(rect.height() / h) * 0.82 * g.zoom;
        let mid = ((bx.0 + bx.1) / 2.0, (bx.2 + bx.3) / 2.0);
        let center = rect.center() + g.pan;
        let to_s = |v: [f32; 3]| {
            let (x, y) = proj(v);
            pos2(
                center.x + (x - mid.0) * scale,
                center.y - (y - mid.1) * scale,
            )
        };
        let painter = painter.with_clip_rect(rect.shrink(1.0));

        // Extent box
        let faint = Stroke::new(1.0_f32, Color32::from_rgb(45, 55, 70));
        for i in 0..8usize {
            for b in [1usize, 2, 4] {
                if i & b == 0 {
                    painter.line_segment([to_s(corners[i]), to_s(corners[i | b])], faint);
                }
            }
        }
        // Machine travel (SETTING, or $130-$132 in AUTO), brought to work coordinates
        let has_env = env.is_some();
        let (env_lo, env_hi) = env.unwrap_or(([0.0; 3], [0.0; 3]));
        if has_env {
            let ec: Vec<[f32; 3]> = (0..8)
                .map(|i| {
                    [
                        if i & 1 == 0 { env_lo[0] } else { env_hi[0] },
                        if i & 2 == 0 { env_lo[1] } else { env_hi[1] },
                        if i & 4 == 0 { env_lo[2] } else { env_hi[2] },
                    ]
                })
                .collect();
            // bed of the machine: a plate with its grid
            let bed = |x: f32, y: f32| to_s([x, y, env_lo[2]]);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    bed(env_lo[0], env_lo[1]),
                    bed(env_hi[0], env_lo[1]),
                    bed(env_hi[0], env_hi[1]),
                    bed(env_lo[0], env_hi[1]),
                ],
                theme::VANADIUM.gamma_multiply(0.10),
                Stroke::NONE,
            ));
            let grid = Stroke::new(1.0_f32, theme::VANADIUM.gamma_multiply(0.16));
            for i in 1..10 {
                let f = i as f32 / 10.0;
                let x = env_lo[0] + (env_hi[0] - env_lo[0]) * f;
                let y = env_lo[1] + (env_hi[1] - env_lo[1]) * f;
                painter.line_segment([bed(x, env_lo[1]), bed(x, env_hi[1])], grid);
                painter.line_segment([bed(env_lo[0], y), bed(env_hi[0], y)], grid);
            }
            let st = Stroke::new(1.0_f32, theme::VANADIUM.gamma_multiply(0.55));
            for i in 0..8usize {
                for b in [1usize, 2, 4] {
                    if i & b == 0 {
                        painter.extend(egui::Shape::dashed_line(
                            &[to_s(ec[i]), to_s(ec[i | b])],
                            st,
                            6.0,
                            5.0,
                        ));
                    }
                }
            }
        }
        let outside = |v: [f32; 3]| {
            has_env && (0..3).any(|k| v[k] < env_lo[k] - 0.01 || v[k] > env_hi[k] + 0.01)
        };
        // Axes at the work origin
        let len = (mx[0] - mn[0])
            .max(mx[1] - mn[1])
            .max(mx[2] - mn[2])
            .max(1.0)
            * 0.12;
        let o = to_s([0.0; 3]);
        if g.side {
            // axis of the part
            painter.extend(egui::Shape::dashed_line(
                &[pos2(rect.left(), o.y), pos2(rect.right(), o.y)],
                Stroke::new(1.0_f32, Color32::from_rgb(120, 130, 150)),
                14.0,
                5.0,
            ));
        }
        for &k in g.shown_axes() {
            let mut e = [0.0f32; 3];
            e[k] = len;
            let pe = to_s(e);
            painter.line_segment([o, pe], Stroke::new(2.0_f32, AXIS_COL[k]));
            painter.text(
                pe,
                Align2::LEFT_BOTTOM,
                AXES[k],
                FontId::proportional(14.0),
                AXIS_COL[k],
            );
        }
        // Toolpath: done / current block / to do
        let mem_run = self.shown_running();
        let progress = !mdi && (mem_run || self.acked > 0);
        let done = if mem_run {
            self.active_line()
        } else {
            self.acked
        } as u32;
        let cur_line = (mem_run && !mdi).then(|| self.active_line() as u32);
        for s in &an.segs {
            let (a, b) = (to_s(s.a), to_s(s.b));
            if Some(s.line) == cur_line {
                painter.line_segment(
                    [a, b],
                    Stroke::new(3.5_f32, Color32::from_rgb(255, 255, 255)),
                );
            } else if outside(s.a) || outside(s.b) {
                // outside the machine travel
                painter.line_segment([a, b], Stroke::new(2.0_f32, theme::ETAT_ALARME));
            } else if s.rapid {
                painter.extend(egui::Shape::dashed_line(
                    &[a, b],
                    Stroke::new(1.0_f32, Color32::from_rgb(210, 160, 40)),
                    5.0,
                    4.0,
                ));
            } else {
                let col = if progress && s.line < done {
                    FEED_DONE
                } else {
                    FEED_TODO
                };
                painter.line_segment([a, b], Stroke::new(1.5_f32, col));
            }
        }
        // Tool: point + shank pointing up
        let wp = self.st.wpos.map(|v| v as f32);
        let t = to_s(wp);
        let top = to_s(if g.side {
            [wp[0] + len * 0.9, wp[1], wp[2]]
        } else {
            [wp[0], wp[1], wp[2] + len * 0.9]
        });
        painter.line_segment(
            [t, top],
            Stroke::new(4.0_f32, Color32::from_rgb(255, 90, 90).gamma_multiply(0.7)),
        );
        painter.circle_filled(t, 5.0, theme::ETAT_ALARME);
        painter.circle_stroke(t, 11.0, Stroke::new(1.5_f32, theme::ETAT_ALARME));
        let inch = self.settings.inch;
        if view == GView::Check {
            painter.text(
                rect.left_top() + vec2(14.0, 9.0),
                Align2::LEFT_TOP,
                tr("PARCOURS"),
                FontId::proportional(12.5),
                DIM,
            );
            painter.text(
                rect.right_bottom() + vec2(-12.0, -8.0),
                Align2::RIGHT_BOTTOM,
                if g.flat {
                    tr("glisser : déplacer · 2 doigts : zoom · double-toucher : recadrer")
                } else {
                    tr("glisser : tourner · 2 doigts : zoom · double-toucher : recadrer")
                },
                FontId::proportional(11.5),
                DIM,
            );
        } else {
            painter.text(
                rect.left_top() + vec2(12.0, 10.0),
                Align2::LEFT_TOP,
                if g.side {
                    t!(
                        "{}   outil X{} Z{}",
                        "{}   tool X{} Z{}",
                        name,
                        self.ax_fmt(0, self.st.wpos[0]),
                        self.ax_fmt(2, self.st.wpos[2])
                    )
                } else {
                    t!(
                        "{}   outil X{} Y{} Z{}",
                        "{}   tool X{} Y{} Z{}",
                        name,
                        fmt_len(self.st.wpos[0], inch),
                        fmt_len(self.st.wpos[1], inch),
                        fmt_len(self.st.wpos[2], inch)
                    )
                },
                FontId::monospace(14.0),
                Color32::LIGHT_GRAY,
            );
        }
        // rotary axes: no real 5-axis kinematics yet; the values of the line, and a warning
        if !an.rot_at.is_empty() {
            let line = if progress {
                done as usize
            } else if mdi {
                usize::MAX
            } else {
                self.restart_line
            };
            let r = an.rot_of(line);
            let vals: Vec<String> = (0..3)
                .filter(|k| an.rot_at.iter().any(|(_, v)| v[*k].is_some()))
                .map(|k| {
                    format!(
                        "{} {}",
                        LETTERS[3 + k],
                        r[k].map_or("—".to_string(), |v| format!("{v:.3}°"))
                    )
                })
                .collect();
            let line_txt = if line == usize::MAX {
                String::new()
            } else {
                t!("ligne {} : ", "line {}: ", line + 1)
            };
            painter.text(
                rect.left_bottom() + vec2(12.0, -30.0),
                Align2::LEFT_BOTTOM,
                format!("{line_txt}{}", vals.join("   ")),
                FontId::monospace(14.0),
                AXIS_COL[3],
            );
            painter.text(
                rect.left_bottom() + vec2(12.0, -10.0),
                Align2::LEFT_BOTTOM,
                t!(
                    "⚠ aperçu 3D sans rotation : A B C ne sont pas dessinés",
                    "⚠ 3D preview without rotation: A B C are not drawn"
                ),
                FontId::proportional(13.0),
                AMBER,
            );
        }
        self.gfx_of(view).home_button(ui, rect);
    }

    // ---- Screens ---------------------------------------------------------------------------

    fn memory_graphics(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            Self::view_buttons(ui, &mut self.gfx, vec2(96.0, 38.0));
        });
        ui.horizontal(|ui| {
            ui.colored_label(Color32::from_rgb(210, 160, 40), tr("— rapide"));
            ui.colored_label(FEED_TODO, tr("— avance à faire"));
            ui.colored_label(FEED_DONE, tr("— avance faite"));
            ui.colored_label(Color32::WHITE, tr("— bloc en cours"));
            tc::dot(ui, theme::ETAT_ALARME);
            ui.colored_label(theme::ETAT_ALARME, tr("outil"));
            ui.label(
                RichText::new(if self.gfx.flat {
                    tr("glisser : déplacer · 2 doigts : zoom · double-toucher : recadrer")
                } else {
                    tr("· glisser : tourner · 2 doigts : zoom · double-toucher : recadrer")
                })
                .color(DIM),
            );
        });
        let sz = ui.available_size();
        self.path_view(ui, sz, GView::Full);
    }

    fn screen_current(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        egui::ScrollArea::vertical()
            .id_salt("current")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                // positions: distance to go, work and machine
                tc::section(ui, "POSITION");
                self.dtg_card(ui);
                ui.add_space(6.0);
                if self.prog.is_some() {
                    tc::section(ui, tr("BLOC EN COURS"));
                    self.mem_tiles(ui);
                    ui.add_space(6.0);
                }
                self.current_tables(ui, a);
            });
    }

    fn current_tables(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let inch = self.settings.inch;
        let total = self.prog.as_ref().map(|p| p.an.total).unwrap_or(0.0);
        let cur = self.active_line();
        let remain = match &self.prog {
            Some(p) if self.streaming => {
                (p.an.total - p.an.time_end.get(cur).copied().unwrap_or(0.0)).max(0.0)
            }
            _ => total,
        };
        ui.columns(2, |cols| {
            tc::card(&mut cols[0], tr("CODES ACTIFS"), |ui| {
                ui.set_min_width(ui.available_width());
                egui::Grid::new("modal")
                    .striped(true)
                    .num_columns(3)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
                        for w in &self.modal.words {
                            let (g, d) = protocol::describe(w);
                            ui.label(RichText::new(g).color(DIM));
                            ui.label(RichText::new(w).monospace().strong().size(17.0).color(CYAN));
                            ui.label(d);
                            ui.end_row();
                        }
                    });
                if self.modal.words.is_empty() {
                    ui.label(tr("En attente de $G…"));
                }
            });

            let ui = &mut cols[1];
            tc::card(ui, tr("MINUTERIES ET COMPTEURS"), |ui| {
                ui.set_min_width(ui.available_width());
                egui::Grid::new("timers")
                    .striped(true)
                    .num_columns(2)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
                        ui.label(tr("Ce cycle"));
                        ui.monospace(fmt_secs(
                            self.cycle_t
                                .map(|t| t.elapsed().as_secs_f64())
                                .unwrap_or(0.0),
                        ));
                        ui.end_row();
                        ui.label(tr("Dernier cycle"));
                        ui.monospace(
                            self.last_cycle
                                .map(|d| fmt_secs(d.as_secs_f64()))
                                .unwrap_or_else(|| "—".into()),
                        );
                        ui.end_row();
                        ui.label(tr("Durée estimée du programme"));
                        ui.monospace(fmt_secs(total));
                        ui.end_row();
                        ui.label(tr("Temps restant (estimé)"));
                        let ov = self.st.ov[0].max(1);
                        if ov == 100 {
                            ui.monospace(fmt_secs(remain));
                        } else {
                            ui.monospace(t!(
                                "{}  (avance {ov} %)",
                                "{}  (feed {ov} %)",
                                fmt_secs(remain * 100.0 / ov as f64)
                            ));
                        }
                        ui.end_row();
                        let sh = &mut self.shop;
                        let prog = self.prog.as_ref().map(|p| p.name.clone());
                        let rb = |ui: &mut egui::Ui, c: Counter, a: &mut Acts| {
                            if tc::btn(ui, "RESET", vec2(90.0, 40.0), CARD_HI, true).clicked() {
                                a.ui.push(UiAct::ResetParts(c));
                            }
                        };
                        ui.label(t!("Pièces : lot / objectif", "Parts: batch / goal"));
                        ui.horizontal(|ui| {
                            let col = if sh.goal_reached() { AMBER } else { TEXT };
                            ui.monospace(
                                RichText::new(if sh.goal > 0 {
                                    format!("{} / {}", sh.batch, sh.goal)
                                } else {
                                    sh.batch.to_string()
                                })
                                .color(col),
                            );
                            let mut g = sh.goal as f64;
                            if tc::num_field(
                                ui,
                                &mut g,
                                &NumSpec::new(
                                    &t!("Objectif du lot (0 = aucun)", "Batch goal (0 = none)"),
                                    0,
                                )
                                .range(0.0, 100000.0)
                                .width(90.0),
                            ) {
                                sh.goal = g.max(0.0) as u64;
                                self.shop_dirty = true;
                            }
                            rb(ui, Counter::Batch, a);
                        });
                        ui.end_row();
                        if let Some(n) = &prog {
                            ui.label(t!(
                                "Pièces de ce programme (M30)",
                                "Parts of this program (M30)"
                            ));
                            ui.horizontal(|ui| {
                                ui.monospace(sh.by_prog.get(n).copied().unwrap_or(0).to_string());
                                rb(ui, Counter::Prog, a);
                            });
                            ui.end_row();
                        }
                        ui.label(t!("Pièces au total", "Total parts"));
                        ui.horizontal(|ui| {
                            ui.monospace(sh.parts.to_string());
                            rb(ui, Counter::Total, a);
                        });
                        ui.end_row();
                        ui.label(t!("Broche (total)", "Spindle (total)"));
                        ui.monospace(crate::shop::fmt_hours(sh.spindle_s));
                        ui.end_row();
                        ui.label(t!("Sous tension (connecté)", "Powered (connected)"));
                        ui.monospace(crate::shop::fmt_hours(sh.power_s));
                        ui.end_row();
                        ui.label(t!("Usinage (total)", "Machining (total)"));
                        ui.monospace(crate::shop::fmt_hours(sh.cut_s));
                        ui.end_row();
                    });
            });
            ui.add_space(6.0);
            let t = self.settings.current_tool;
            let acc = &self.st.acc;
            let spin = if acc.contains('S') {
                tr("Horaire (FWD)")
            } else if acc.contains('C') {
                tr("Anti-horaire (REV)")
            } else {
                tr("Arrêtée")
            };
            let cool = match (acc.contains('F'), acc.contains('M')) {
                (true, true) => tr("Liquide + brouillard"),
                (true, false) => tr("Liquide"),
                (false, true) => tr("Brouillard"),
                _ => tr("Arrêt"),
            };
            let title = if self.settings.plasma() {
                t!("TORCHE", "TORCH")
            } else {
                tr("OUTIL, BROCHE, ARROSAGE").to_string()
            };
            tc::card(ui, &title, |ui| {
                ui.set_min_width(ui.available_width());
                egui::Grid::new("tool")
                    .striped(true)
                    .num_columns(2)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
                        ui.label(tr("Outil dans la broche"));
                        ui.monospace(format!("T{t}"));
                        ui.end_row();
                        ui.label(tr("Longueur H (table)"));
                        ui.monospace(
                            self.tool_h(t)
                                .map(|h| fmt_len(h, inch))
                                .unwrap_or_else(|| "—".into()),
                        );
                        ui.end_row();
                        ui.label(tr("TLO appliqué par GRBL"));
                        ui.monospace(fmt_len(self.tlo, inch));
                        ui.end_row();
                        if self.settings.plasma() {
                            ui.label(t!("Torche", "Torch"));
                            ui.monospace(if self.torch_on() { "ON" } else { "OFF" });
                            ui.end_row();
                        } else {
                            ui.label(tr("Broche"));
                            ui.monospace(format!("{spin}  {:.0} tr/min", self.st.spindle));
                            ui.end_row();
                            ui.label(tr("Arrosage"));
                            ui.monospace(cool);
                            ui.end_row();
                        }
                        ui.label(tr("Entrées actives (Pn)"));
                        ui.monospace(if self.st.pins.is_empty() {
                            tr("aucune").to_string()
                        } else {
                            self.st.pins.clone()
                        });
                        ui.end_row();
                    });
            });
        });
    }

    /// OFFSET page, everything visible without scrolling: positions on top, work offsets
    /// on the left, the other positions (G28, G30, G92, TLO, probe) on the right.
    fn screen_offset(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let inch = self.settings.inch;
        let free = self.can_move();
        let active = self.modal.wcs();
        // vertical scrolling only as a last resort on a very small window
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            let pos_h = ui.available_height() * 0.45;
            self.positions_table(ui, a, true, pos_h);
            ui.add_space(6.0);
            let total = ui.available_width();
            let axes: Vec<usize> = self.axes().iter().map(|x| x.id).collect();
            let rot = axes.len() > 3;
            // one row per offset: every axis present, WRITE, and one ZERO HERE for the axes
            // chosen at the top (rather than a zero button per axis)
            let field_w = |w: f32| ((w - 64.0 - 76.0 - 96.0 - (axes.len() as f32 + 3.0) * 6.0) / axes.len() as f32).floor();
            let want = 64.0 + 76.0 + 96.0 + (axes.len() as f32 + 3.0) * 6.0 + axes.len() as f32 * 100.0;
            // AUTRES POSITIONS beside the grid when there is room for it (380), otherwise under it
            let beside = total - want.max((total * 0.64).floor().clamp(620.0, 820.0)) >= 380.0;
            let lw = if beside { want.max((total * 0.64).floor().clamp(620.0, 820.0)).min(total - 380.0) } else { want.min(total) };
            let fw = field_w(lw).clamp(84.0, 130.0);
            if !(axes.contains(&self.wcs_zero_sel) || self.wcs_zero_sel >= 6) || (self.wcs_zero_sel == 7 && !rot) {
                self.wcs_zero_sel = 6;
            }
            let sel = self.wcs_zero_sel;
            let lathe = self.settings.lathe();
            let all = if lathe { "XZ" } else { "XYZ" };
            let zero_axes: Vec<usize> = match sel {
                6 if lathe => vec![0, 2],
                6 => vec![0, 1, 2],
                7 => axes.clone(),
                k => vec![k],
            };
            let zero_label = match sel {
                6 => all.to_string(),
                7 => tr("TOUS").to_string(),
                k => LETTERS[k].to_string(),
            };
            let layout = if beside { egui::Layout::left_to_right(egui::Align::Min) } else { egui::Layout::top_down(egui::Align::Min) };
            ui.with_layout(layout, |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                // ---------------- work offsets
                ui.vertical(|ui| {
                    ui.set_width(lw);
                    ui.horizontal(|ui| {
                        tc::section(ui, tr("DÉCALAGES DE TRAVAIL (WORK OFFSETS)"));
                        let names: Vec<String> = axes.iter().map(|i| LETTERS[*i].to_string()).collect();
                        ui.label(RichText::new(names.join(" · ")).color(DIM));
                        ui.label(RichText::new("(?)").color(DIM)).on_hover_text(t!(
                            "Coordonnées machine (A B C en degrés). Une valeur touchée est écrite tout de suite dans le contrôleur (G10 L2), ou dès que la machine est connectée et à l'arrêt (WRITE l'écrit à la main). Les G10 L2 d'un programme chargé sont repris ici. Choisir les axes en haut puis ZERO sur la ligne : zéro à la position actuelle (G10 L20).",
                            "Machine coordinates (A B C in degrees). A value you tap is written to the controller right away (G10 L2), or as soon as the machine is connected and idle (WRITE writes it by hand). The G10 L2 of a loaded program are taken here. Choose the axes at the top then ZERO on the row: zero at the current position (G10 L20)."
                        ));
                    });
                    // axis selector of the ZERO buttons
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(t!("Zéro ici sur :", "Zero here on:")).color(DIM));
                        let mut s = self.wcs_zero_sel;
                        for id in &axes {
                            tc::choice(ui, &mut s, *id, &LETTERS[*id].to_string(), vec2(52.0, 40.0));
                        }
                        tc::choice(ui, &mut s, 6, all, vec2(64.0, 40.0));
                        if rot {
                            tc::choice(ui, &mut s, 7, tr("TOUS"), vec2(76.0, 40.0));
                        }
                        self.wcs_zero_sel = s;
                    });
                    ui.add_space(4.0);
                    egui::Grid::new("wcs").striped(true).spacing([6.0, 2.0]).show(ui, |ui| {
                        // G59.1 to G59.3: only if the controller has them (grblHAL)
                        let n_wcs = if self.caps.extra_wcs { 9 } else { 6 };
                        for n in 0..n_wcs {
                            let name = if n < 6 { format!("G{}", 54 + n) } else { format!("G59.{}", n - 5) };
                            let on = active == name;
                            let fill = if on { tc::ACCENT_BG } else { CARD_HI };
                            if tc::btn(ui, &name, vec2(64.0, 30.0), fill, free || on).on_hover_text(tr("Activer ce repère")).clicked() && free && !on {
                                a.cmds.push(Cmd::Line(name.clone()));
                            }
                            for id in &axes {
                                let id = *id;
                                if id < 3 {
                                    let u = self.ax_u(id);
                                    let mut d = self.wcs_edit[n][id] / u;
                                    let spec = NumSpec::new(format!("{name} {}", LETTERS[id]), if inch { 4 } else { 3 }).width(fw).height(30.0);
                                    if tc::num_field(ui, &mut d, &spec) {
                                        self.wcs_set(n, id, d * u);
                                    }
                                } else {
                                    // degrees, never scaled by G20
                                    let mut d = self.wcs_rot_edit[n][id - 3];
                                    let spec = NumSpec::new(format!("{name} {}", LETTERS[id]), 3).suffix("°").width(fw).height(30.0);
                                    if tc::num_field(ui, &mut d, &spec) {
                                        self.wcs_set(n, id, d);
                                    }
                                }
                            }
                            let dirty = self.wcs_dirty[n] || self.wcs_rot_dirty[n];
                            let wf = if dirty { tc::LAMP.gamma_multiply(0.6) } else { CARD_HI };
                            if tc::btn(ui, "WRITE", vec2(76.0, 30.0), wf, free && dirty).clicked() {
                                let (v, r) = (self.wcs_edit[n], self.wcs_rot_edit[n]);
                                let mut l = format!("G10L2P{}X{:.4}Y{:.4}Z{:.4}", n + 1, v[0], v[1], v[2]);
                                for id in axes.iter().filter(|i| **i >= 3) {
                                    l += &format!("{}{:.4}", LETTERS[*id], r[id - 3]);
                                }
                                a.ui.push(UiAct::Mm(l));
                                a.cmds.push(Cmd::Hidden("$#".into()));
                                self.wcs_dirty[n] = false;
                                self.wcs_rot_dirty[n] = false;
                            }
                            if tc::btn(ui, &format!("{zero_label} 0"), vec2(96.0, 30.0), CARD_HI, free)
                                .on_hover_text(t!("Zéro ici : {} devient 0 dans {name} (G10 L20)", "Zero here: {} becomes 0 in {name} (G10 L20)", zero_label))
                                .clicked()
                            {
                                let words: String = zero_axes.iter().map(|i| format!("{}0", LETTERS[*i])).collect();
                                a.ui.push(UiAct::Mm(format!("G10L20P{}{words}", n + 1)));
                                a.cmds.push(Cmd::Hidden("$#".into()));
                            }
                            ui.end_row();
                        }
                    });
                });
                // ---------------- other positions
                ui.vertical(|ui| {
                    tc::section(ui, tr("AUTRES POSITIONS"));
                    egui::Grid::new("other").striped(true).num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        for k in ["G28", "G30", "G92"] {
                            ui.label(RichText::new(k).strong());
                            let v = self.offsets.get(k).copied().unwrap_or([0.0; 3]);
                            let r = self.rot_offsets.get(k).copied().unwrap_or([0.0; 3]);
                            let rot: Vec<String> = self.axes().iter().filter_map(|x| x.rot().map(|i| format!("{} {:.3}°", x.letter, r[i]))).collect();
                            let xyz = if lathe {
                                format!("X {}  Z {}", self.ax_fmt(0, v[0]), self.ax_fmt(2, v[2]))
                            } else {
                                format!("X {}  Y {}  Z {}", fmt_len(v[0], inch), fmt_len(v[1], inch), fmt_len(v[2], inch))
                            };
                            // A B C on a second line: the column stays narrow
                            if rot.is_empty() {
                                ui.monospace(xyz);
                            } else {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.monospace(xyz);
                                    ui.monospace(rot.join("  "));
                                });
                            }
                            ui.end_row();
                        }
                        ui.label(RichText::new("TLO").strong());
                        ui.monospace(fmt_len(self.tlo, inch));
                        ui.end_row();
                        ui.label(RichText::new(tr("Dernier palpage")).strong());
                        match self.last_prb {
                            Some((p, ok)) => {
                                ui.monospace(format!("X {}  Y {}  Z {}  {}", fmt_len(p[0], inch), fmt_len(p[1], inch), fmt_len(p[2], inch), if ok { tr("contact") } else { tr("sans contact") }));
                            }
                            None => {
                                ui.monospace("—");
                            }
                        }
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        let bw = ((ui.available_width() - 12.0) / 3.0).floor().clamp(96.0, 150.0);
                        if tc::btn(ui, "READ ($#)", vec2(bw, 40.0), CARD_HI, self.connected()).clicked() {
                            a.cmds.push(Cmd::Hidden("$#".into()));
                        }
                        if tc::btn(ui, "CLEAR G92", vec2(bw, 40.0), CARD_HI, free).on_hover_text("G92.1").clicked() {
                            a.cmds.push(Cmd::Line("G92.1".into()));
                            a.cmds.push(Cmd::Hidden("$#".into()));
                        }
                    });
                    // SET G28 / SET G30: same rule, same size (58 px ≈ 15 mm, touch)
                    let rule = home_set_rule(self.connected(), self.streaming, &self.st.state, self.homed, self.grbl.get(&22).copied());
                    let on = !matches!(rule, HomeSet::Blocked(_));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let bw = ((ui.available_width() - 6.0) / 2.0).floor().clamp(120.0, 230.0);
                        for (n, tip) in [
                            (28u32, t!("G28.1 : la position machine actuelle devient G28 (EEPROM)", "G28.1: the current machine position becomes G28 (EEPROM)")),
                            (30, t!("G30.1 : la position machine actuelle devient G30 (EEPROM)", "G30.1: the current machine position becomes G30 (EEPROM)")),
                        ] {
                            let r = tc::btn(ui, &format!("SET G{n} HERE"), vec2(bw, 58.0), CARD_HI, on);
                            if r.on_hover_text(tip).on_disabled_hover_text(match &rule {
                                HomeSet::Blocked(w) => w.clone(),
                                _ => String::new(),
                            }).clicked() {
                                a.ui.push(UiAct::AskSetHome(n));
                            }
                        }
                    });
                    match &rule {
                        HomeSet::Blocked(w) => {
                            ui.label(RichText::new(format!("SET G28 / G30 : {w}")).color(DIM));
                        }
                        HomeSet::Warn(w) => {
                            ui.label(RichText::new(format!("⚠ {w}")).color(AMBER));
                        }
                        HomeSet::Ok => {}
                    }
                });
            });
        });
    }

    /// TOOL page of a plasma machine (#40): the cut chart, and which torch
    /// height control the board can have.
    fn screen_cut(&mut self, ui: &mut egui::Ui) {
        let inch = self.settings.inch;
        let hal = self.caps.firmware == crate::core::Firmware::GrblHal;
        let thc = match &self.st.thc {
            Some((v, f)) => thc_text(*v, f),
            None if hal => t!(
                "THC : pas annoncé par la carte. grblHAL peut le faire avec son module plasma (réglages Plasma, $350 et suivants, page SETTING).",
                "THC: not reported by the board. grblHAL can do it with its plasma plugin (Plasma settings, $350 and up, SETTING page)."
            ),
            None => t!(
                "THC externe : cette carte n'en a pas. Un boîtier THC séparé règle la hauteur, VANADIUM ne le voit pas. Il peut décaler le Z de la carte : refaire le zéro Z avant chaque programme.",
                "External THC: this board has none. A separate THC box sets the height, VANADIUM does not see it. It can shift the board's Z: set the Z zero again before each program."
            ),
        };
        tc::section(ui, &t!("TOOL : CHARTE DE COUPE", "TOOL: CUT CHART"));
        ui.label(
            RichText::new(t!(
                "Une ligne par matériau et épaisseur. La ligne UTILISÉE sert aux contours VPS. Recopie les valeurs de la charte de ton poste plasma : celles de départ ne conviennent pas à toutes les tôles.",
                "One line per material and thickness. The line IN USE is for the VPS contours. Copy the values from the chart of your plasma unit: the starting ones do not suit every sheet."
            ))
            .color(DIM),
        );
        ui.add_space(8.0);
        let (mut add, mut del) = (false, None);
        let s = &mut self.settings;
        egui::ScrollArea::both()
            .auto_shrink([false, true])
            .max_height((ui.available_height() - 60.0).max(120.0))
            .show(ui, |ui| {
                egui::Grid::new("cut")
                    .striped(true)
                    .num_columns(10)
                    .spacing([8.0, 8.0])
                    .show(ui, |ui| {
                        for h in [
                            "",
                            &t!("Matériau", "Material"),
                            &t!("Épaisseur", "Thickness"),
                            &t!("Courant", "Current"),
                            &t!("Saignée", "Kerf"),
                            &t!("Vitesse", "Feed"),
                            &t!("H. perçage", "Pierce H"),
                            &t!("T. perçage", "Pierce time"),
                            &t!("H. coupe", "Cut H"),
                            "",
                        ] {
                            ui.label(head(h));
                        }
                        ui.end_row();
                        for (i, r) in s.chart.iter_mut().enumerate() {
                            let on = i == s.cut_sel;
                            let l = if on {
                                t!("UTILISÉE", "IN USE")
                            } else {
                                t!("UTILISER", "USE")
                            };
                            tc::choice(ui, &mut s.cut_sel, i, &l, vec2(94.0, 42.0));
                            ui.add_sized(
                                [150.0, 40.0],
                                egui::TextEdit::singleline(&mut r.name)
                                    .hint_text(t!("ex. acier", "e.g. steel"))
                                    .vertical_align(egui::Align::Center),
                            );
                            len_edit(
                                ui,
                                &t!("Épaisseur de la tôle", "Sheet thickness"),
                                &mut r.thick,
                                inch,
                            );
                            let l = t!(
                                "Courant à régler sur le poste (aide-mémoire)",
                                "Current to set on the plasma unit (reminder)"
                            );
                            tc::num_field(
                                ui,
                                &mut r.amps,
                                &NumSpec::new(l, 0)
                                    .suffix("A")
                                    .range(0.0, 1000.0)
                                    .width(80.0),
                            );
                            len_edit(
                                ui,
                                &t!("Saignée (largeur de coupe)", "Kerf (width of the cut)"),
                                &mut r.p.kerf,
                                inch,
                            );
                            feed_edit(
                                ui,
                                &t!("Vitesse de coupe", "Cutting feed"),
                                &mut r.p.feed,
                                inch,
                            );
                            len_edit(
                                ui,
                                &t!("Hauteur de perçage", "Pierce height"),
                                &mut r.p.pierce_h,
                                inch,
                            );
                            let l = t!("Temps de perçage", "Pierce delay");
                            tc::num_field(
                                ui,
                                &mut r.p.pierce_s,
                                &NumSpec::new(l, 2).suffix("s").range(0.0, 60.0).width(90.0),
                            );
                            len_edit(
                                ui,
                                &t!("Hauteur de coupe", "Cut height"),
                                &mut r.p.cut_h,
                                inch,
                            );
                            // never the line in use: another one would take its place unseen
                            if tc::btn(
                                ui,
                                "🗑",
                                vec2(44.0, 42.0),
                                Color32::from_rgb(90, 40, 40),
                                !on,
                            )
                            .on_hover_text(tr("Supprimer"))
                            .on_disabled_hover_text(t!(
                                "Ligne utilisée : choisis-en une autre avant de la supprimer",
                                "Line in use: choose another one before deleting it"
                            ))
                            .clicked()
                            {
                                del = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                ui.add_space(4.0);
                add = tc::btn(
                    ui,
                    &t!("+ LIGNE", "+ LINE"),
                    vec2(200.0, 44.0),
                    tc::ACCENT_BG,
                    true,
                )
                .on_hover_text(t!(
                    "Copie la ligne utilisée, à modifier ensuite",
                    "Copies the line in use, to change afterwards"
                ))
                .clicked();
            });
        if add {
            s.chart.push(s.cut().clone());
        }
        if let Some(i) = del.filter(|i| *i != s.cut_sel) {
            s.chart.remove(i);
            s.cut_sel -= usize::from(i < s.cut_sel);
        }
        ui.add_space(8.0);
        ui.label(RichText::new(thc).color(DIM));
    }

    fn screen_tools(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        if self.settings.plasma() {
            self.screen_cut(ui);
            return;
        }
        if self.settings.lathe() {
            self.screen_turn_tools(ui);
            return;
        }
        if self.settings.atc_pockets > 0 || self.caps.firmware == crate::core::Firmware::FluidNc {
            ui.horizontal(|ui| {
                let sz = vec2(150.0, 44.0);
                tc::choice(ui, &mut self.atc_page, false, &t!("TABLE", "TABLE"), sz);
                tc::choice(ui, &mut self.atc_page, true, "ATC", sz);
            });
            if self.atc_page {
                self.screen_atc(ui, a);
                return;
            }
        }
        let inch = self.settings.inch;
        let free = self.can_move();
        let c = self.connected();
        tc::section(ui, tr("TOOL : TABLE D'OUTILS ET TOOL OFFSET MEASURE"));
        ui.label(
            RichText::new(
                tr("TOOL OFFSET MEASURE sans capteur : descends chaque outil sur la même surface de référence (cale ou papier), puis MEASURE. Le 1er outil mesuré fixe la référence (H = 0) ; fais le Z0 de la pièce avec un outil déjà mesuré."),
            )
            .color(DIM),
        );
        ui.horizontal(|ui| {
            match self.settings.z_ref {
                Some(z) => ui.label(t!(
                    "Référence Z machine : {}",
                    "Machine Z reference: {}",
                    fmt_len(z, inch)
                )),
                None => ui.label(
                    RichText::new(tr("Pas de référence : la prochaine MESURE la fixera."))
                        .color(AMBER),
                ),
            };
            if tc::btn(ui, "RESET REFERENCE", vec2(260.0, 42.0), CARD_HI, true).clicked() {
                a.ui.push(UiAct::ResetZref);
            }
        });
        ui.separator();
        let cur = self.settings.current_tool;
        egui::ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
            let mut changed = false;
            egui::Grid::new("tools").striped(true).num_columns(12).spacing([8.0, 8.0]).show(ui, |ui| {
                for t in ["T", tr("Description"), tr("Diamètre"), &t!("Usure Ø", "Ø wear"), tr("Dents"), tr("Matériau"), tr("Longueur H"), &t!("Usure longueur", "Length wear"), "", "", "", ""] {
                    ui.label(head(t));
                }
                ui.end_row();
                for i in 0..self.tools.len() {
                    let t = &mut self.tools[i];
                    tc::int_field(ui, &mut t.num, &NumSpec::new(tr("Numéro d'outil"), 0).range(1.0, 99.0).width(56.0));
                    ui.add_sized([170.0, 40.0], egui::TextEdit::singleline(&mut t.desc).vertical_align(egui::Align::Center));
                    let num = t.num;
                    changed |= len_edit(ui, &t!("T{num} : diamètre", "T{num}: diameter"), &mut t.dia, inch);
                    changed |= len_edit(ui, &t!("T{num} : usure du diamètre (G41 / G42)", "T{num}: diameter wear (G41 / G42)"), &mut t.dia_wear, inch);
                    tc::int_field(ui, &mut t.flutes, &NumSpec::new(t!("T{num} : nombre de dents", "T{num}: number of flutes"), 0).range(1.0, 12.0).width(56.0));
                    egui::ComboBox::from_id_salt(("tool-mat", i)).width(150.0).selected_text(RichText::new(tr(&t.material)).size(15.0)).show_ui(ui, |ui| {
                        for m in config::TOOL_MATERIALS {
                            ui.selectable_value(&mut t.material, m.to_string(), RichText::new(tr(m)).size(17.0));
                        }
                    });
                    len_edit(ui, &t!("T{num} : longueur H", "T{num}: length H"), &mut t.h, inch);
                    len_edit(ui, &t!("T{num} : usure de longueur (ajoutée à H)", "T{num}: length wear (added to H)"), &mut t.h_wear, inch);
                    if tc::btn(ui, "MEASURE", vec2(92.0, 42.0), Color32::from_rgb(30, 80, 110), c && !self.streaming).on_hover_text("TOOL OFFSET MEASURE").clicked() {
                        a.ui.push(UiAct::Measure(i));
                    }
                    if tc::btn(ui, "LOAD M6", vec2(118.0, 42.0), CARD_HI, free).clicked() {
                        a.ui.push(UiAct::ToolChange(num));
                    }
                    if tc::btn(ui, "🗑", vec2(44.0, 42.0), Color32::from_rgb(90, 40, 40), true).on_hover_text(tr("Supprimer")).clicked() {
                        a.ui.push(UiAct::RemoveTool(i));
                    }
                    ui.label(if num == cur { RichText::new(tr("◀ BROCHE")).strong().color(CYAN) } else { RichText::new("") });
                    ui.end_row();
                }
            });
            if changed {
                a.ui.push(UiAct::ToolsChanged);
            }
            if tc::btn(ui, "+ ADD TOOL", vec2(200.0, 44.0), tc::ACCENT_BG, true).clicked() {
                a.ui.push(UiAct::AddTool);
            }
            // ---- tool life
            ui.add_space(12.0);
            ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
            ui.set_width(590.0);
            tc::section(ui, &t!("DURÉE DE VIE DES OUTILS", "TOOL LIFE"));
            ui.label(RichText::new(t!(
                "Temps de coupe : broche en marche et avance en cours. Utilisations : chaque M6 vers l'outil. Avertissement à 90 %, à 100 % le M6 vers l'outil arrête le programme avec un choix.",
                "Cutting time: spindle on and feeding. Uses: each M6 to the tool. Warning at 90 %, at 100 % the M6 to the tool stops the program with a choice."
            ))
            .color(DIM));
            egui::Grid::new("tool-life").striped(true).num_columns(7).spacing([10.0, 8.0]).show(ui, |ui| {
                for h in ["T", &t!("Coupe", "Cutting"), &t!("Limite (min)", "Limit (min)"), &t!("Utilisations", "Uses"), &t!("Limite", "Limit"), &t!("Usure", "Wear"), ""] {
                    ui.label(head(h));
                }
                ui.end_row();
                let nums: Vec<u32> = self.tools.iter().map(|t| t.num).collect();
                for num in nums {
                    let l = self.shop.tools.entry(num).or_default();
                    ui.label(RichText::new(format!("T{num}")).strong());
                    ui.monospace(crate::shop::fmt_hours(l.cut_s));
                    if tc::num_field(ui, &mut l.limit_min, &NumSpec::new(&t!("T{num} : limite de coupe (min, 0 = aucune)", "T{num}: cutting limit (min, 0 = none)"), 0).range(0.0, 100000.0).width(90.0)) {
                        self.shop_dirty = true;
                    }
                    ui.monospace(l.uses.to_string());
                    let mut lu = l.limit_uses as f64;
                    if tc::num_field(ui, &mut lu, &NumSpec::new(&t!("T{num} : limite d'utilisations (0 = aucune)", "T{num}: uses limit (0 = none)"), 0).range(0.0, 100000.0).width(80.0)) {
                        l.limit_uses = lu.max(0.0) as u64;
                        self.shop_dirty = true;
                    }
                    match l.wear() {
                        Some(w) => {
                            let col = if w >= 1.0 { Color32::from_rgb(255, 90, 90) } else if w >= crate::shop::WEAR_WARN { AMBER } else { TEXT };
                            ui.monospace(RichText::new(format!("{:.0} %", w * 100.0)).strong().color(col));
                        }
                        None => {
                            ui.label(RichText::new("—").color(DIM));
                        }
                    }
                    if tc::btn(ui, "RESET", vec2(90.0, 40.0), CARD_HI, true).clicked() {
                        a.ui.push(UiAct::AskResetWear(num));
                    }
                    ui.end_row();
                }
            });
            });
            ui.add_space(16.0);
            // ---- lengths for the simulation of the work plan
            ui.vertical(|ui| {
                ui.set_width(400.0);
                tc::section(ui, &t!("DANS LE PORTE-OUTIL (VPS SEULEMENT)", "IN THE HOLDER (VPS ONLY)"));
                ui.label(RichText::new(t!(
                    "Pour voir les collisions dans WORK PLAN. Mesure depuis le bout de l'outil ; 0 = pas vérifié.",
                    "To see collisions in WORK PLAN. Measure from the tip of the tool; 0 = not checked."
                ))
                .color(DIM));
                egui::Grid::new("tool-hold").striped(true).num_columns(3).spacing([10.0, 8.0]).show(ui, |ui| {
                    for h in ["T", &t!("Goujures", "Flutes"), &t!("Sortie (jusqu'à l'écrou)", "Stick-out (to the nut)")] {
                        ui.label(head(h));
                    }
                    ui.end_row();
                    for t in &mut self.tools {
                        let num = t.num;
                        ui.label(RichText::new(format!("T{num}")).strong());
                        len_edit(ui, &t!("T{num} : longueur des goujures (0 = pas vérifié)", "T{num}: length of the flutes (0 = not checked)"), &mut t.cut_len, inch);
                        t.cut_len = t.cut_len.max(0.0);
                        len_edit(ui, &t!("T{num} : sortie, du bout à l'écrou (0 = pas vérifié)", "T{num}: stick-out, from the tip to the nut (0 = not checked)"), &mut t.stick, inch);
                        t.stick = t.stick.max(0.0);
                        ui.end_row();
                    }
                });
            });
            });
        });
    }

    /// EDIT / MDI while a VPS block is being placed (#34): the text, read only,
    /// with a highlighted marker line where the block will go (#41). Arrows / click move it,
    /// ENTER accepts, ESC or RESET cancels.
    fn placing_view(&mut self, ui: &mut egui::Ui, a: &mut Acts, font: FontId) {
        let Some((text, block)) = self.placing_preview() else {
            return;
        };
        let at = block.start;
        banner_frame(ui, note_fill(NoteLevel::Warn), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("PLACER LE BLOC VPS : flèches haut / bas ou clic sur une ligne · ENTRÉE = accepter · RESET = annuler", "PLACE THE VPS BLOCK: up / down arrows or click a line · ENTER = accept · RESET = cancel")).strong().size(16.0).color(Color32::WHITE));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if tc::btn(ui, "CANCEL", vec2(110.0, 40.0), CARD_HI, true).clicked() {
                        a.ui.push(UiAct::PlaceCancel);
                    }
                    if tc::btn(ui, "ACCEPT", vec2(110.0, 40.0), GREEN, true).clicked() {
                        a.ui.push(UiAct::PlaceAccept);
                    }
                });
            });
        });
        let row_h = ui.fonts(|f| f.row_height(&font));
        let n = text.split('\n').count();
        let mut gut = egui::text::LayoutJob::default();
        for k in 0..n {
            let col = if block.contains(&k) { tc::LAMP } else { DIM };
            let t = if k + 1 < n {
                format!("{:>5}\n", k + 1)
            } else {
                format!("{:>5}", k + 1)
            };
            gut.append(
                &t,
                0.0,
                egui::TextFormat {
                    font_id: font.clone(),
                    color: col,
                    ..Default::default()
                },
            );
        }
        let mut job = tc::gcode_text_job(&text, font.clone());
        mark_lines(
            &mut job,
            &text,
            &block.clone().collect(),
            note_fill(NoteLevel::Warn),
        );
        // the marker in plain white, not colored like G-code words
        for sec in &mut job.sections {
            if sec.format.background != Color32::TRANSPARENT {
                sec.format.color = Color32::WHITE;
            }
        }
        // scroll to the block only when it moved, so the wheel still works
        let id = egui::Id::new("placing-at");
        let moved = ui.data(|d| d.get_temp::<usize>(id)) != Some(at);
        ui.data_mut(|d| d.insert_temp(id, at));
        egui::Frame::none()
            .fill(FIELD)
            .stroke(Stroke::new(1.0_f32, LINE))
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::both()
                    .id_salt("placing-scroll")
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.label(gut);
                            ui.add_space(12.0);
                            let r = ui.add(egui::Label::new(job).sense(Sense::click()));
                            if moved {
                                let top = r.rect.top() + block.start as f32 * row_h;
                                ui.scroll_to_rect(
                                    Rect::from_min_size(
                                        pos2(r.rect.left(), top),
                                        vec2(10.0, block.len() as f32 * row_h),
                                    ),
                                    Some(egui::Align::Center),
                                );
                            }
                            if let Some(pos) = r.interact_pointer_pos().filter(|_| r.clicked()) {
                                // line of the text without the block
                                let k = ((pos.y - r.rect.top()) / row_h).floor().max(0.0) as usize;
                                if !block.contains(&k) {
                                    a.ui.push(UiAct::PlaceAt(if k < block.start {
                                        k
                                    } else {
                                        k - block.len()
                                    }));
                                }
                            }
                        });
                    });
            });
    }

    fn screen_edit(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        if self
            .placing
            .as_ref()
            .is_some_and(|p| p.target == PlaceIn::Edit)
        {
            self.placing_view(ui, a, FontId::monospace(16.0));
            return;
        }
        let run = self.streaming;
        let can = !run;
        // lines incompatible with this controller: highlighted in red
        let bad: HashSet<usize> = self.edit_problems.iter().map(|p| p.line).collect();
        let mut close_emu = false;
        let emu = self.emu_view.clone();
        let caps = self.caps.clone();
        let e = &mut self.edit;

        // --- File and edit bar
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let sz = vec2(118.0, 44.0);
            // programs only come in through LIST PROG (NEW, IMPORT, LOAD)
            if tc::btn(ui, "📂 LIST PROG", vec2(140.0, 44.0), tc::ACCENT_BG, true)
                .on_hover_text(t!(
                    "Nouveau programme, importer ou ouvrir : dans LIST PROG",
                    "New program, import or open: in LIST PROG"
                ))
                .clicked()
            {
                a.ui.push(UiAct::GotoListProg);
            }
            let save_fill = if e.dirty { GREEN } else { CARD_HI };
            if tc::btn(ui, "SAVE", vec2(136.0, 44.0), save_fill, can)
                .on_hover_text(tr(
                    "Écrit le programme dans son fichier (MEMORY a déjà les modifications)",
                ))
                .clicked()
            {
                a.ui.push(UiAct::EditSave);
            }
            if tc::btn(ui, "SAVE AS…", vec2(136.0, 44.0), CARD_HI, can).clicked() {
                a.ui.push(UiAct::OpenBrowser(BrowseFor::SaveAs));
            }
            vsep(ui, 44.0);
            if tc::btn(ui, "UNDO", sz, CARD_HI, can && !e.undo.is_empty()).clicked() {
                e.undo();
            }
            if tc::btn(ui, "REDO", sz, CARD_HI, can && !e.redo.is_empty()).clicked() {
                e.redo();
            }
            vsep(ui, 44.0);
            if tc::btn(ui, "✔ CHECK", vec2(130.0, 44.0), tc::ACCENT_BG, true)
                .on_hover_text(tr("Signale ce que GRBL ne supporte pas"))
                .clicked()
            {
                let lines: Vec<String> = e.text.split('\n').map(|l| l.to_string()).collect();
                let lines = if caps.turning {
                    crate::core::lathe::to_radius(
                        &lines
                            .iter()
                            .map(|l| gcode::clean_line(l))
                            .collect::<Vec<_>>(),
                    )
                } else {
                    lines
                };
                let v = App::edit_check(&caps, &lines);
                e.status = if v.is_empty() {
                    tr("Vérification : aucun problème pour GRBL").into()
                } else {
                    t!(
                        "Vérification : {} remarque(s)",
                        "Check: {} remark(s)",
                        v.len()
                    )
                };
                e.issues = Some(v);
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let field = |ui: &mut egui::Ui, v: &mut String, hint: &str| {
                ui.add(
                    egui::TextEdit::singleline(v)
                        .hint_text(hint)
                        .font(FontId::monospace(16.0))
                        .min_size(vec2(0.0, 40.0))
                        .vertical_align(egui::Align::Center)
                        .desired_width(170.0),
                )
            };
            let r = field(ui, &mut e.find, tr("Chercher (M01, T6…)"));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                e.find_next();
            }
            // ↓ next, ↑ previous, the field keeps the keyboard (#54)
            if r.has_focus() {
                let (dn, up) = ui.input_mut(|i| {
                    (
                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    )
                });
                if dn || up {
                    if dn {
                        e.find_next()
                    } else {
                        e.find_prev()
                    };
                    e.keep_focus = true;
                }
            }
            if tc::btn(ui, "PREV", vec2(80.0, 40.0), CARD_HI, !e.find.is_empty())
                .on_hover_text(tr("Précédent (↑ dans le champ)"))
                .clicked()
            {
                e.find_prev();
            }
            if tc::btn(ui, "NEXT", vec2(80.0, 40.0), CARD_HI, !e.find.is_empty())
                .on_hover_text(tr("Suivant (↓ dans le champ)"))
                .clicked()
            {
                e.find_next();
            }
            field(ui, &mut e.repl, tr("Remplacer par"));
            if tc::btn(
                ui,
                "REPLACE",
                vec2(116.0, 40.0),
                CARD_HI,
                can && !e.find.is_empty(),
            )
            .clicked()
            {
                e.replace_one();
            }
            if tc::btn(
                ui,
                "ALL",
                vec2(70.0, 40.0),
                CARD_HI,
                can && !e.find.is_empty(),
            )
            .on_hover_text(tr("Tout remplacer"))
            .clicked()
            {
                e.replace_all();
            }
            vsep(ui, 40.0);
            let nlines = e.text.split('\n').count();
            ui.label(tr("Ligne N"));
            tc::int_field(
                ui,
                &mut e.goto,
                &NumSpec::new(tr("Aller à la ligne"), 0)
                    .range(1.0, nlines.max(1) as f64)
                    .width(84.0),
            );
            if tc::btn(ui, "GO", vec2(80.0, 40.0), CARD_HI, true).clicked() {
                e.goto_line(e.goto.max(1) as usize - 1);
            }
        });

        // --- State
        let line = line_of_char(&e.text, e.cursor.1) + 1;
        let nlines = e.text.split('\n').count();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if tc::btn(ui, "COMMENT LINE", vec2(150.0, 40.0), if bad.contains(&(line - 1)) { RED } else { CARD_HI }, can)
                .on_hover_text(t!("Commenter la ligne : « G76 … » devient « (G76 … — désactivé) »", "Comment out the line: “G76 …” becomes “(G76 … — disabled)”"))
                .clicked()
            {
                a.ui.push(UiAct::CommentLine);
            }
            if tc::btn(ui, "VIEW EMULATION", vec2(160.0, 40.0), CARD_HI, true)
                .on_hover_text(t!("Voir l'émulation : les lignes envoyées pour la ligne sous le curseur (rien n'est envoyé à la machine)", "View emulation: the lines sent for the line under the cursor (nothing is sent to the machine)"))
                .clicked()
            {
                a.ui.push(UiAct::ViewEmulation);
            }
            vsep(ui, 40.0);
            // one text cut at the edge of the page (#112): too long, it widened the page over
            // the positions. The folder comes last, it is the part that can be missing.
            let path = e.path.as_ref().map_or(tr("(pas encore enregistré)").to_string(), |p| p.display().to_string());
            let mut parts = vec![];
            if run {
                parts.push(RichText::new(tr("🔒 Programme en cours : modification interdite")).strong().color(AMBER));
            }
            parts.push(RichText::new(&e.name).strong().size(17.0).color(TEXT));
            if e.dirty {
                parts.push(RichText::new(tr("(modifié)")).color(tc::LAMP));
            }
            parts.push(RichText::new(t!("· ligne {line} / {nlines}", "· line {line} / {nlines}")).color(DIM));
            if !e.status.is_empty() {
                parts.push(RichText::new(format!("· {}", e.status)).color(CYAN));
            }
            parts.push(RichText::new(format!("· {path}")).color(DIM));
            let mut job = egui::text::LayoutJob::default();
            for (i, p) in parts.into_iter().enumerate() {
                if i > 0 {
                    RichText::new("  ").append_to(&mut job, ui.style(), egui::FontSelection::Default, egui::Align::Center);
                }
                p.append_to(&mut job, ui.style(), egui::FontSelection::Default, egui::Align::Center);
            }
            let full = format!("{}\n{path}\n{}", e.name, e.status);
            ui.add(egui::Label::new(job).truncate()).on_hover_text(full.trim_end());
        });

        // --- VIEW EMULATION
        if let Some((n, r)) = &emu {
            tc::card(ui, "", |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(head(&t!(
                        "ÉMULATION — ligne {}",
                        "EMULATION — line {}",
                        n + 1
                    )));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if tc::btn(ui, "CLOSE", vec2(80.0, 32.0), CARD_HI, true).clicked() {
                            close_emu = true;
                        }
                    });
                });
                match r {
                    Err(p) => {
                        ui.label(
                            RichText::new(&p.reason)
                                .strong()
                                .color(Color32::from_rgb(255, 95, 95)),
                        );
                    }
                    Ok(x) if x.lines.is_empty() => {
                        ui.label(
                            RichText::new(t!(
                                "Rien n'est envoyé (ligne vide ou commentaire).",
                                "Nothing is sent (empty line or comment)."
                            ))
                            .color(DIM),
                        );
                    }
                    Ok(x) => {
                        let mode = match x.mode {
                            Mode::Native => t!(
                                "natif : exécuté par le contrôleur",
                                "native: executed by the controller"
                            ),
                            Mode::Emulated => t!(
                                "émulé : {} ligne(s) envoyée(s)",
                                "emulated: {} line(s) sent",
                                x.lines.len()
                            ),
                        };
                        let d = if x.description.is_empty() {
                            String::new()
                        } else {
                            format!("{}  ·  ", x.description)
                        };
                        ui.label(RichText::new(format!("{d}{mode}")).color(CYAN));
                        egui::ScrollArea::vertical()
                            .id_salt("emu-lines")
                            .max_height(120.0)
                            .show(ui, |ui| {
                                for (i, l) in x.lines.iter().enumerate() {
                                    ui.label(
                                        RichText::new(format!("{:>4}  {l}", i + 1))
                                            .monospace()
                                            .color(TEXT),
                                    );
                                }
                            });
                    }
                }
            });
        }

        // --- Text area with line numbers
        let issues_h = if e.issues.as_ref().is_some_and(|v| !v.is_empty()) {
            170.0
        } else {
            0.0
        };
        let ed_h = (ui.available_height() - issues_h).max(120.0);
        let font = FontId::monospace(16.0);
        let row_h = ui.fonts(|f| f.row_height(&font));
        let id = egui::Id::new("edit-text");
        if let Some((s0, s1)) = e.pending_sel.take() {
            if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), id) {
                let cr = egui::text::CCursorRange::two(
                    egui::text::CCursor::new(s0),
                    egui::text::CCursor::new(s1),
                );
                st.cursor.set_char_range(Some(cr));
                st.store(ui.ctx(), id);
            }
            e.cursor = (s0, s1);
            if can && !e.keep_focus {
                ui.ctx().memory_mut(|m| m.request_focus(id));
            }
            e.keep_focus = false;
        }
        let mut marks: HashMap<usize, gcode::Level> = HashMap::new();
        for l in &bad {
            marks.insert(*l, gcode::Level::Error);
        }
        if let Some(v) = &e.issues {
            for i in v {
                let l = marks.entry(i.line).or_insert(i.level);
                *l = (*l).min(i.level);
            }
        }
        let hit = e.hit;
        let mut sa = egui::ScrollArea::both()
            .id_salt("edit-scroll")
            .auto_shrink([false; 2]);
        if let Some(l) = e.scroll_to.take() {
            sa = sa.vertical_scroll_offset((l as f32 - 5.0).max(0.0) * row_h);
        }
        let margin_y = 6.0;
        let mut out_cursor = None;
        let mut typed = false;
        egui::Frame::none()
            .fill(FIELD)
            .stroke(Stroke::new(1.0_f32, LINE))
            .inner_margin(4.0)
            .show(ui, |ui| {
                ui.set_height(ed_h - 10.0);
                ui.set_width(ui.available_width());
                sa.show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        // Line numbers (red = error, yellow = warning, blue = info)
                        let mut gut = egui::text::LayoutJob::default();
                        for n in 0..nlines {
                            let col = match marks.get(&n) {
                                Some(gcode::Level::Error) => Color32::from_rgb(255, 95, 95),
                                Some(gcode::Level::Warn) => tc::LAMP,
                                Some(gcode::Level::Info) => CYAN,
                                None => DIM,
                            };
                            let t = if n + 1 < nlines {
                                format!("{:>5}\n", n + 1)
                            } else {
                                format!("{:>5}", n + 1)
                            };
                            gut.append(
                                &t,
                                0.0,
                                egui::TextFormat {
                                    font_id: font.clone(),
                                    color: col,
                                    ..Default::default()
                                },
                            );
                        }
                        ui.vertical(|ui| {
                            ui.add_space(margin_y);
                            ui.label(gut);
                        });
                        ui.add_space(6.0);
                        let mut layouter = |ui: &egui::Ui, text: &str, _w: f32| {
                            let mut job = tc::gcode_text_job(text, font.clone());
                            mark_lines(&mut job, text, &bad, Color32::from_rgb(105, 22, 22));
                            if let Some(h) = hit {
                                mark_lines(
                                    &mut job,
                                    text,
                                    &HashSet::from([h]),
                                    Color32::from_rgb(78, 60, 16),
                                );
                            }
                            ui.fonts(|f| f.layout_job(job))
                        };
                        let out = egui::TextEdit::multiline(&mut e.text)
                            .id(id)
                            .code_editor()
                            .frame(false)
                            .interactive(can)
                            .margin(egui::Margin::symmetric(6.0, margin_y))
                            .desired_rows(1)
                            .desired_width((ui.available_width() - 8.0).max(200.0))
                            .min_size(vec2(0.0, ed_h - 24.0))
                            .layouter(&mut layouter)
                            .show(ui);
                        typed = out.response.changed();
                        out_cursor = out.cursor_range;
                    });
                });
            });
        if let Some(cr) = out_cursor {
            let (p0, p1) = (cr.primary.ccursor.index, cr.secondary.ccursor.index);
            e.cursor = (p0.min(p1), p0.max(p1));
        }
        if typed && can {
            e.typed();
        }

        // --- CHECK notes
        if let Some(v) = &e.issues {
            if !v.is_empty() {
                let mut goto = None;
                let (ne, nw, ni) = v.iter().fold((0, 0, 0), |c, i| match i.level {
                    gcode::Level::Error => (c.0 + 1, c.1, c.2),
                    gcode::Level::Warn => (c.0, c.1 + 1, c.2),
                    gcode::Level::Info => (c.0, c.1, c.2 + 1),
                });
                ui.label(RichText::new(t!("VÉRIFIER : {ne} erreur(s) · {nw} avertissement(s) · {ni} info(s) — toucher une ligne pour y aller", "CHECK: {ne} error(s) · {nw} warning(s) · {ni} info — tap a line to go there")).strong().color(DIM));
                egui::ScrollArea::vertical()
                    .id_salt("edit-issues")
                    .max_height(issues_h - 30.0)
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        for i in v {
                            let (tag, col) = match i.level {
                                gcode::Level::Error => {
                                    (tr("ERREUR"), Color32::from_rgb(255, 95, 95))
                                }
                                gcode::Level::Warn => (tr("ATTENTION"), tc::LAMP),
                                gcode::Level::Info => ("INFO", CYAN),
                            };
                            let r = ui.add(egui::SelectableLabel::new(
                                false,
                                RichText::new(format!(
                                    "{tag:<9}  ligne {:<5}  {}",
                                    i.line + 1,
                                    i.msg
                                ))
                                .monospace()
                                .color(col),
                            ));
                            if r.clicked() {
                                goto = Some(i.line);
                            }
                        }
                    });
                if let Some(l) = goto {
                    e.goto_line(l);
                }
            }
        }
        if close_emu {
            self.emu_view = None;
        }
    }

    fn screen_vps(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        // plasma: no probe, toolpaths only
        let plasma = self.settings.plasma();
        if self.settings.lathe() {
            self.screen_turning(ui, a);
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("VPS").size(22.0).strong().color(ACCENT));
            ui.label(RichText::new("Visual Programming System").color(DIM));
            if plasma {
                return;
            }
            ui.add_space(16.0);
            tc::choice(
                ui,
                &mut self.vps_tab,
                VpsTab::Probe,
                "a) PROBING",
                vec2(170.0, 44.0),
            );
            tc::choice(
                ui,
                &mut self.vps_tab,
                VpsTab::Paths,
                "b) TOOLPATHS",
                vec2(170.0, 44.0),
            );
            let n = self.plan.plan.ops.len();
            let plan = if n == 0 {
                "c) WORK PLAN".to_string()
            } else {
                format!("c) WORK PLAN ({n})")
            };
            tc::choice(
                ui,
                &mut self.vps_tab,
                VpsTab::Plan,
                &plan,
                vec2(190.0, 44.0),
            );
        });
        ui.separator();
        match self.vps_tab {
            VpsTab::Probe if !plasma => self.screen_probe(ui, a),
            VpsTab::Plan if !plasma => self.screen_plan(ui, a),
            _ => self.screen_vps_paths(ui, a),
        }
    }

    fn screen_probe(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let inch = self.settings.inch;
        let can = self.can_move() && self.st.state == "Idle";
        let probe_on = self.st.pins.contains('P');
        ui.columns(2, |cols| {
            let k = &mut self.probe_kind;
            let ui = &mut cols[0];
            tc::section(ui, tr("CYCLES DE PALPAGE (2 PASSES)"));
            let w = vec2(150.0, 46.0);
            ui.horizontal(|ui| {
                tc::choice(ui, k, ProbeKind::SurfaceZ, "SURFACE Z", w);
            });
            ui.label(head(tr("ARÊTE SIMPLE")));
            ui.horizontal(|ui| {
                for (t, kk) in [("X+", ProbeKind::Edge(0, 1)), ("X−", ProbeKind::Edge(0, -1)), ("Y+", ProbeKind::Edge(1, 1)), ("Y−", ProbeKind::Edge(1, -1))] {
                    tc::choice(ui, k, kk, t, vec2(72.0, 46.0));
                }
            });
            ui.label(head(tr("COIN EXTÉRIEUR (XYZ)")));
            egui::Grid::new("corners").spacing(vec2(8.0, 8.0)).show(ui, |ui| {
                let cw = vec2(190.0, 46.0);
                tc::choice(ui, k, ProbeKind::Corner(1, -1), "BACK LEFT", cw);
                tc::choice(ui, k, ProbeKind::Corner(-1, -1), "BACK RIGHT", cw);
                ui.end_row();
                tc::choice(ui, k, ProbeKind::Corner(1, 1), "FRONT LEFT", cw);
                tc::choice(ui, k, ProbeKind::Corner(-1, 1), "FRONT RIGHT", cw);
                ui.end_row();
            });
            ui.label(head(tr("CENTRES")));
            ui.horizontal(|ui| {
                tc::choice(ui, k, ProbeKind::Bore, "BORE (INSIDE)", vec2(190.0, 46.0));
                tc::choice(ui, k, ProbeKind::Boss, "BOSS (OUTSIDE)", vec2(190.0, 46.0));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if probe_on {
                    tc::dot(ui, Color32::from_rgb(255, 90, 90));
                    ui.label(RichText::new(tr("Palpeur DÉCLENCHÉ")).strong().size(18.0).color(Color32::from_rgb(255, 90, 90)));
                } else {
                    tc::dot(ui, Color32::from_rgb(70, 90, 80));
                    ui.label(RichText::new(tr("Palpeur libre")).size(18.0).color(Color32::from_rgb(120, 220, 120)));
                }
            });
            let kind = *k;

            let ui = &mut cols[1];
            let p = &mut self.settings.probe;
            egui::ScrollArea::vertical().id_salt("probe-params").auto_shrink([false; 2]).show(ui, |ui| {
                tc::section(ui, tr("PARAMÈTRES"));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(tr("Repère à écrire"));
                    for n in 1..=6usize {
                        tc::choice(ui, &mut p.wcs, n, &format!("G{}", 53 + n), vec2(54.0, 40.0));
                    }
                });
                egui::Grid::new("pp").num_columns(2).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Diamètre de bille"));
                    len_edit(ui, tr("Diamètre de bille"), &mut p.tip_d, inch);
                    ui.end_row();
                    ui.label(tr("Épaisseur de plaque (Z)"));
                    len_edit(ui, tr("Épaisseur de plaque"), &mut p.plate, inch);
                    ui.end_row();
                    ui.label(tr("Distance max de palpage"));
                    len_edit(ui, tr("Distance max de palpage"), &mut p.dist, inch);
                    ui.end_row();
                    ui.label(tr("Avance rapide / lente"));
                    ui.horizontal(|ui| {
                        feed_edit(ui, tr("Avance de palpage rapide"), &mut p.fast, inch);
                        feed_edit(ui, tr("Avance de palpage lente"), &mut p.slow, inch);
                    });
                    ui.end_row();
                    ui.label(tr("Recul entre 2 touches"));
                    len_edit(ui, tr("Recul entre 2 touches"), &mut p.backoff, inch);
                    ui.end_row();
                    ui.label(tr("Dégagement Z"));
                    len_edit(ui, tr("Dégagement Z"), &mut p.clear, inch);
                    ui.end_row();
                    ui.label(tr("Profondeur des côtés"));
                    len_edit(ui, tr("Profondeur des côtés"), &mut p.depth, inch);
                    ui.end_row();
                    ui.label(tr("Dégagement XY"));
                    len_edit(ui, tr("Dégagement XY"), &mut p.out, inch);
                    ui.end_row();
                    ui.label(tr("Diamètre approx. (centres)"));
                    len_edit(ui, tr("Diamètre approximatif"), &mut p.dia_est, inch);
                    ui.end_row();
                });
                ui.add_space(6.0);
                let how = match kind {
                    ProbeKind::SurfaceZ => tr("Place le palpeur au-dessus de la surface, à moins de la distance max. Z0 = surface (moins la plaque).").to_string(),
                    ProbeKind::Edge(..) => tr("Place le palpeur à côté de la paroi, sous le dessus, à moins de la distance max. Palpage dans le sens choisi.").to_string(),
                    ProbeKind::Corner(..) => t!(
                        "Place le palpeur au-dessus de la pièce, à environ {} du coin en X et en Y. Il palpe Z, puis les 2 côtés.", "Place the probe above the part, about {} from the corner in X and Y. It probes Z, then the 2 sides.",
                        fmt_len(p.out / 2.0, inch)
                    ),
                    ProbeKind::Bore => tr("Centre à peu près le palpeur dans l'alésage, sous le dessus. Il palpe X+ X− puis Y+ Y−.").to_string(),
                    ProbeKind::Boss => tr("Centre le palpeur au-dessus du bossage, au dégagement Z au-dessus du dessus. Il descend autour des 4 côtés.").to_string(),
                };
                ui.label(RichText::new(how).italics());
                ui.add_space(6.0);
                if tc::big(ui, "▶ RUN PROBE CYCLE", vec2(240.0, 58.0), GREEN, can).clicked() {
                    a.ui.push(UiAct::RunProbe);
                }
                if !can {
                    ui.label(RichText::new(tr("Machine connectée, au repos (Idle) et sans programme en cours.")).color(DIM));
                }
            });
        });
    }

    /// MACHINE › MAINTENANCE: reminders (hours of spindle / powered / machining, or days),
    /// level of each one, DONE (counter from now, noted in the history), edit, add, remove.
    fn screen_maintenance(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        use crate::shop::{Basis, Maint};
        let now = crate::shop::unix_now();
        ui.horizontal(|ui| {
            tc::section(ui, &t!("ENTRETIEN", "MAINTENANCE"));
            if tc::btn(ui, "+ ADD", vec2(120.0, 44.0), tc::ACCENT_BG, true).clicked() {
                self.shop.maint.push(Maint {
                    name: t!("Nouvel entretien", "New maintenance"),
                    basis: Basis::CutHours,
                    interval: 10.0,
                    instructions: String::new(),
                    last: self.shop.cut_s,
                });
                self.shop_dirty = true;
            }
        });
        ui.label(RichText::new(t!(
            "Rappelé au démarrage et entre deux programmes, jamais pendant. DONE remet le compteur à zéro et l'inscrit dans l'historique.",
            "Shown at start-up and between programs, never during one. DONE resets the counter and notes it in the history."
        ))
        .color(DIM));
        ui.add_space(4.0);
        let mut done: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let shop = self.shop.clone();
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for i in 0..self.shop.maint.len() {
                    let level = shop.maint_level(&shop.maint[i], now);
                    let m = &mut self.shop.maint[i];
                    tc::card(ui, "", |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    vec2(260.0, 40.0),
                                    egui::TextEdit::singleline(&mut m.name)
                                        .font(FontId::proportional(17.0))
                                        .vertical_align(egui::Align::Center),
                                )
                                .changed()
                            {
                                self.shop_dirty = true;
                            }
                            ui.label(t!("tous les", "every"));
                            if tc::num_field(
                                ui,
                                &mut m.interval,
                                &NumSpec::new(&t!("Intervalle", "Interval"), 1)
                                    .range(0.1, 100000.0)
                                    .width(90.0),
                            ) {
                                self.shop_dirty = true;
                            }
                            egui::ComboBox::from_id_salt(("maint-basis", i))
                                .width(190.0)
                                .selected_text(RichText::new(m.basis.label()).size(16.0))
                                .show_ui(ui, |ui| {
                                    for b in Basis::ALL {
                                        if ui
                                            .selectable_value(
                                                &mut m.basis,
                                                b,
                                                RichText::new(b.label()).size(17.0),
                                            )
                                            .changed()
                                        {
                                            // new basis: its counter starts from now
                                            done = Some(i);
                                        }
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            let col = if level >= 1.0 {
                                Color32::from_rgb(230, 80, 60)
                            } else if level >= 0.9 {
                                AMBER
                            } else {
                                Color32::from_rgb(60, 170, 90)
                            };
                            ui.allocate_ui(vec2(260.0, 20.0), |ui| {
                                tc::bar(ui, level.min(1.0) as f32, 14.0, col)
                            });
                            ui.label(
                                RichText::new(if level >= 1.0 {
                                    t!("DÛ ({:.0} %)", "DUE ({:.0} %)", level * 100.0)
                                } else {
                                    format!("{:.0} %", level * 100.0)
                                })
                                .strong()
                                .color(col),
                            );
                            if tc::btn(
                                ui,
                                "DONE",
                                vec2(110.0, 44.0),
                                if level >= 1.0 { GREEN } else { CARD_HI },
                                true,
                            )
                            .clicked()
                            {
                                done = Some(i);
                            }
                            if tc::btn(
                                ui,
                                "🗑",
                                vec2(48.0, 44.0),
                                Color32::from_rgb(90, 40, 40),
                                true,
                            )
                            .on_hover_text(tr("Supprimer"))
                            .clicked()
                            {
                                remove = Some(i);
                            }
                        });
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut m.instructions)
                                    .hint_text(t!("Instructions", "Instructions"))
                                    .desired_rows(2)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::proportional(15.0)),
                            )
                            .changed()
                        {
                            self.shop_dirty = true;
                        }
                    });
                }
            });
        if let Some(i) = done {
            a.ui.push(UiAct::MaintDone(i));
        }
        if let Some(i) = remove {
            self.shop.maint.remove(i);
            self.shop_dirty = true;
        }
    }

    /// MACHINE › ALARMS: history kept on the disk, newest first, filter by type,
    /// detail of an entry, export as CSV.
    fn screen_alarms(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        ui.horizontal(|ui| {
            tc::section(ui, tr("ALARMES ET MESSAGES"));
            if tc::btn(
                ui,
                "EXPORT CSV",
                vec2(160.0, 46.0),
                tc::ACCENT_BG,
                !self.history.is_empty(),
            )
            .clicked()
            {
                a.ui.push(UiAct::ExportHistory);
            }
            if tc::btn(
                ui,
                "CLEAR HISTORY",
                vec2(200.0, 46.0),
                CARD_HI,
                !self.history.is_empty(),
            )
            .clicked()
            {
                a.ui.push(UiAct::ClearHistory);
            }
            ui.label(
                RichText::new(t!(
                    "{} / {} entrées",
                    "{} / {} entries",
                    self.history.len(),
                    crate::shop::HIST_MAX
                ))
                .color(DIM),
            );
        });
        if let Some(n) = self.alarm {
            ui.label(
                RichText::new(t!(
                    "Alarme active : ALARM:{n}, {}",
                    "Active alarm: ALARM:{n}, {}",
                    protocol::alarm_text(n, self.caps.firmware)
                ))
                .strong()
                .color(Color32::from_rgb(255, 90, 90)),
            );
            ui.label(tr(
                "Pour repartir : $X (déverrouiller) ou ZERO RETURN ($H) si la position est perdue.",
            ));
        }
        if !self.lp.msg.is_empty() {
            ui.label(RichText::new(&self.lp.msg).color(DIM));
        }
        // filter (touch chips) and order
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let kinds: [(Option<&'static str>, String); 8] = [
                (None, t!("TOUT", "ALL")),
                (Some("ALARME"), t!("ALARMES", "ALARMS")),
                (Some("ERREUR"), t!("ERREURS", "ERRORS")),
                (Some("ARRÊT"), t!("ARRÊTS", "STOPS")),
                (Some("PROGRAMME"), t!("PROGRAMMES", "PROGRAMS")),
                (Some("OUTIL"), t!("OUTILS", "TOOLS")),
                (Some("PAUSE"), "PAUSE".into()),
                (Some("*"), t!("AUTRES", "OTHERS")),
            ];
            for (k, label) in kinds {
                tc::choice(ui, &mut self.hist_filter, k, &label, vec2(128.0, 44.0));
            }
            tc::choice(
                ui,
                &mut self.hist_old_first,
                false,
                &t!("RÉCENT ↓", "NEWEST ↓"),
                vec2(130.0, 44.0),
            );
            tc::choice(
                ui,
                &mut self.hist_old_first,
                true,
                &t!("ANCIEN ↓", "OLDEST ↓"),
                vec2(130.0, 44.0),
            );
        });
        let main = ["ALARME", "ERREUR", "ARRÊT", "PROGRAMME", "OUTIL", "PAUSE"];
        let keep = |k: &str, f: Option<&str>| match f {
            None => true,
            Some("*") => !main.contains(&k),
            Some(f) => k == f,
        };
        let mut idx: Vec<usize> = (0..self.history.len())
            .filter(|&i| keep(&self.history[i].kind, self.hist_filter))
            .collect();
        if !self.hist_old_first {
            idx.reverse();
        }
        // detail of the chosen entry
        if let Some(h) = self.hist_sel.and_then(|i| self.history.get(i)).cloned() {
            tc::card(ui, "", |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{}  ·  {}  {}",
                            h.date,
                            tr(&h.kind),
                            if h.code > 0 {
                                h.code.to_string()
                            } else {
                                String::new()
                            }
                        ))
                        .strong()
                        .size(17.0),
                    );
                    if tc::btn(ui, "✕", vec2(46.0, 40.0), CARD_HI, true).clicked() {
                        self.hist_sel = None;
                    }
                });
                ui.label(RichText::new(&h.text).size(16.0));
                // explanation of the code (the HELP of #11 will open from here)
                let why = match h.kind.as_str() {
                    "ALARME" if h.code > 0 => {
                        Some(protocol::alarm_text(h.code, self.caps.firmware))
                    }
                    "ERREUR" if h.code > 0 => Some(protocol::error_text(h.code)),
                    _ => None,
                };
                if let Some(w) = why {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(w).color(CYAN));
                        // what to do: the HELP sheet of alarms and errors (#11)
                        if tc::btn(
                            ui,
                            &t!("? AIDE", "? HELP"),
                            vec2(110.0, 40.0),
                            tc::ACCENT_BG,
                            true,
                        )
                        .clicked()
                        {
                            let a = if h.kind == "ALARME" {
                                match h.code {
                                    91 => "alarm90".into(),
                                    11..=89 => "alarm10".into(),
                                    n => format!("alarm{n}"),
                                }
                            } else {
                                crate::help::anchor(&t!("Erreurs fréquentes", "Common errors"))
                            };
                            self.help.back.clear();
                            self.help.pick.clear();
                            self.help_open("alarmes", Some(a));
                        }
                    });
                }
                let line = h
                    .line
                    .map(|l| t!(", ligne {l}", ", line {l}"))
                    .unwrap_or_default();
                if !h.prog.is_empty() {
                    ui.label(t!("Programme : {}{line}", "Program: {}{line}", h.prog));
                }
                ui.monospace(t!(
                    "Position machine : X {:.3}  Y {:.3}  Z {:.3}",
                    "Machine position: X {:.3}  Y {:.3}  Z {:.3}",
                    h.mpos[0],
                    h.mpos[1],
                    h.mpos[2]
                ));
            });
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                if idx.is_empty() {
                    ui.label(tr("Aucune alarme."));
                }
                for i in idx {
                    let h = &self.history[i];
                    let col = match h.kind.as_str() {
                        "ALARME" | "ARRÊT" | "PORTE" => Color32::from_rgb(255, 90, 90),
                        "ERREUR" | "PROGRAMME" | "ROUTINE" | "SYSTÈME" | "MDI" | "OUTIL" => AMBER,
                        "MESURE" => Color32::from_rgb(120, 220, 120),
                        _ => Color32::LIGHT_GRAY,
                    };
                    let code = if h.code > 0 {
                        format!(" {}", h.code)
                    } else {
                        String::new()
                    };
                    let line = h.line.map(|l| format!("  L{l}")).unwrap_or_default();
                    let t = format!("{}  {}{code}  {}{line}", h.date, tr(&h.kind), h.text);
                    let sel = self.hist_sel == Some(i);
                    if ui
                        .add(egui::SelectableLabel::new(
                            sel,
                            RichText::new(t).size(15.5).color(col),
                        ))
                        .clicked()
                    {
                        self.hist_sel = if sel { None } else { Some(i) };
                    }
                }
            });
    }

    fn screen_mdi(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        if self
            .placing
            .as_ref()
            .is_some_and(|p| p.target == PlaceIn::Mdi)
        {
            self.placing_view(ui, a, FontId::monospace(19.0));
            return;
        }
        if self.mdi_check {
            self.mdi_check_screen(ui);
            return;
        }
        let c = self.connected();
        let ok = c && !self.streaming && self.routine.is_none();
        // Locked while a program is running (MEMORY or MDI).
        let editable = !self.streaming;
        let mut run = false;
        let rest = ui.available_rect_before_wrap();
        let lw = (rest.width() * 0.58).floor();
        let left = Rect::from_min_size(rest.min, vec2(lw, rest.height()));
        let right = Rect::from_min_max(pos2(left.max.x + 12.0, rest.min.y), rest.max);

        // ---------------- left: MDI text (tall), buttons, console or toolpath
        ui.allocate_new_ui(UiBuilder::new().max_rect(left), |ui| {
            ui.horizontal(|ui| {
                ui.label(head(tr("MDI : PETIT PROGRAMME, EXÉCUTÉ PAR CYCLE START")));
                if self.mdi_running {
                    ui.label(RichText::new(tr("(en cours)")).strong().color(theme::ETAT_RUN));
                }
            });
            // the operator's station is not beside: the positions stay in sight
            let strip = ui.ctx().screen_rect().right() - rest.right() < 200.0;
            if strip {
                self.position_strip(ui);
            }
            let text_h = (left.height() * 0.5 - if strip { 46.0 } else { 0.0 }).max(150.0);
            let font = FontId::monospace(19.0);
            let mut layouter = |ui: &egui::Ui, text: &str, _w: f32| ui.fonts(|f| f.layout_job(tc::gcode_text_job(text, font.clone())));
            egui::Frame::none().fill(FIELD).stroke(Stroke::new(1.0_f32, LINE)).inner_margin(6.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("mdi-text").max_height(text_h).min_scrolled_height(text_h).auto_shrink([false, false]).show(ui, |ui| {
                    let r = ui.add_enabled(
                        editable,
                        egui::TextEdit::multiline(&mut self.mdi)
                            .id(egui::Id::new("mdi-text-edit"))
                            .code_editor()
                            .frame(false)
                            .hint_text(tr("G0 X10 Y10\nG1 Z-1 F200\n(Ctrl+Entrée ou CYCLE START pour exécuter)"))
                            .min_size(vec2(0.0, text_h))
                            .desired_width(f32::INFINITY)
                            .layouter(&mut layouter),
                    );
                    if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.ctrl) {
                        run = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if tc::big(ui, "▶ CYCLE START", vec2(200.0, 52.0), GREEN, ok && !self.mdi.trim().is_empty()).on_hover_text(tr("Exécute le programme MDI")).clicked() {
                    run = true;
                }
                if tc::btn(ui, "CLEAR", vec2(110.0, 52.0), CARD_HI, editable).clicked() {
                    self.mdi.clear();
                }
                if tc::lamp(ui, "GRAPHICS", self.mdi_graphics, vec2(140.0, 52.0)).on_hover_text(tr("Parcours du programme MDI et position de l'outil")).clicked() {
                    self.mdi_graphics = !self.mdi_graphics;
                }
                if tc::lamp(ui, "PROGRAM CHECK", false, vec2(170.0, 52.0)).on_hover_text(t!("Même vue que MEMORY : programme MDI, ligne en cours, distance restante, avance, parcours", "Same view as MEMORY: MDI program, current line, distance to go, feed, toolpath")).clicked() {
                    self.mdi_check = true;
                }
            });
            ui.label(RichText::new(tr("SINGLE BLOCK, OPTION STOP, BLOCK DELETE et M6 s'appliquent aussi en MDI.")).color(DIM));
            if self.mdi_graphics {
                // MDI program toolpath (recomputed when the text changes)
                if self.mdi_an.as_ref().is_none_or(|(t, _)| *t != self.mdi) {
                    let clean = self.clean(&self.mdi.lines().map(String::from).collect::<Vec<_>>());
                    let an = gcode::analyze_tools(&clean, self.settings.rapid, self.kin(), self.settings.serial, Some(&self.tool_radii()));
                    self.mdi_an = Some((self.mdi.clone(), an));
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    Self::view_buttons(ui, &mut self.mdi_gfx, vec2(72.0, 34.0));
                });
                let sz = ui.available_size();
                self.path_view(ui, sz, GView::Mdi);
            } else {
                self.mdi_console(ui);
            }
        });

        // ---------------- right: touch keyboard, GRBL commands, history
        ui.allocate_new_ui(UiBuilder::new().max_rect(right), |ui| {
            let rw = right.width();
            // 10 keys per row + a small gap between letters and digits
            let kw = ((rw - 9.0 * 5.0 - 10.0) / 10.0).floor().clamp(34.0, 70.0);
            egui::Grid::new("mdi-keys").min_col_width(0.0).spacing(vec2(5.0, 5.0)).show(ui, |ui| {
                let rows: [[&str; 10]; 4] = [
                    ["G", "M", "X", "Y", "Z", "7", "8", "9", "⬅", "CLR"],
                    ["F", "S", "T", "I", "J", "4", "5", "6", "SPC", "RET"],
                    ["K", "R", "P", "H", "$", "1", "2", "3", "(", ")"],
                    ["#", "=", "/", "−", ".", "0", "", "", "", ""],
                ];
                for row in rows {
                    for k in row {
                        if k.is_empty() {
                            ui.label("");
                            continue;
                        }
                        let letter = k.len() == 1 && k.chars().all(|c| c.is_ascii_alphabetic());
                        let fill = if letter { Color32::from_rgb(36, 50, 72) } else if k.chars().all(|c| c.is_ascii_digit()) { CARD_HI } else { Color32::from_rgb(60, 52, 40) };
                        if tc::btn(ui, k, vec2(kw, 48.0), fill, editable).clicked() {
                            match k {
                                "⬅" => {
                                    self.mdi.pop();
                                }
                                "CLR" => self.mdi.clear(),
                                "SPC" => self.mdi.push(' '),
                                "RET" => self.mdi.push('\n'),
                                "−" => self.mdi.push('-'),
                                _ => {
                                    if letter && !self.mdi.is_empty() && !self.mdi.ends_with([' ', '\n']) {
                                        self.mdi.push(' ');
                                    }
                                    self.mdi.push_str(k);
                                }
                            }
                        }
                    }
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.label(head(tr("COMMANDES GRBL")));
            let qw = ((rw - 10.0) / 3.0).floor().clamp(110.0, 220.0);
            egui::Grid::new("mdi-quick").spacing(vec2(5.0, 5.0)).show(ui, |ui| {
                for (i, (t, cmd)) in [("$$ SETTINGS", "$$"), ("$# OFFSETS", "$#"), ("$G MODAL", "$G"), ("$I VERSION", "$I"), ("$C CHECK", "$C"), ("G28 RETURN", "G28")].into_iter().enumerate() {
                    if tc::btn(ui, t, vec2(qw, 44.0), CARD_HI, ok).clicked() {
                        a.cmds.push(Cmd::Line(cmd.into()));
                    }
                    if i % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
            ui.label(RichText::new(tr("$C : mode vérification (GRBL lit le G-code sans bouger)")).color(DIM));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(head(tr("HISTORIQUE")));
                if !self.mdi_hist.is_empty() && ui.small_button("CLEAR").clicked() {
                    self.mdi_hist.clear();
                }
            });
            egui::Frame::none().fill(FIELD).stroke(Stroke::new(1.0_f32, LINE)).inner_margin(6.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("mdi-hist").auto_shrink([false, false]).show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                        if self.mdi_hist.is_empty() {
                            ui.label(RichText::new(tr("Les programmes exécutés apparaissent ici ; toucher pour les reprendre.")).color(DIM));
                        }
                        let mut pick = None;
                        for (i, h) in self.mdi_hist.iter().enumerate().rev() {
                            let first = h.lines().next().unwrap_or("");
                            let n = h.lines().count();
                            let label = if n > 1 { t!("{first}  (+{} lignes)", "{first}  (+{} lines)", n - 1) } else { first.to_string() };
                            if ui.add(egui::SelectableLabel::new(false, RichText::new(label).monospace().size(15.0))).on_hover_text(h).clicked() {
                                pick = Some(i);
                            }
                        }
                        if let Some(i) = pick.filter(|_| editable) {
                            self.mdi = self.mdi_hist[i].clone();
                        }
                    });
                });
            });
        });
        ui.allocate_rect(rest, Sense::hover());
        if run && ok {
            a.ui.push(UiAct::CycleStart);
        }
    }

    /// MDI in PROGRAM CHECK (#72): the MEMORY view on the MDI program (the one
    /// running, otherwise the text of MDI).
    fn mdi_check_screen(&mut self, ui: &mut egui::Ui) {
        if !self.mdi_running {
            let raw: Vec<String> = self
                .mdi
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            if self.mdi_run.prog.as_ref().is_none_or(|p| p.raw != raw) {
                let clean = self.clean(&raw);
                self.mdi_run = self.mdi_run_of(&raw.join("\n"), &clean);
            }
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if tc::lamp(ui, "PROGRAM CHECK", true, vec2(170.0, 44.0))
                .on_hover_text(t!("Retour au texte MDI", "Back to the MDI text"))
                .clicked()
            {
                self.mdi_check = false;
            }
            ui.label(head(tr("MDI : PETIT PROGRAMME, EXÉCUTÉ PAR CYCLE START")));
            if self.mdi_running {
                ui.label(
                    RichText::new(tr("(en cours)"))
                        .strong()
                        .color(theme::ETAT_RUN),
                );
            }
        });
        let rest = ui.available_rect_before_wrap();
        if self.mdi_run.prog.as_ref().is_none_or(|p| p.raw.is_empty()) {
            ui.label(RichText::new(t!("Programme MDI vide", "MDI program empty")).color(DIM));
        } else {
            self.in_mdi(|a| a.check_view(ui, rest));
        }
        ui.allocate_rect(rest, Sense::hover());
    }

    fn mdi_console(&self, ui: &mut egui::Ui) {
        egui::Frame::none()
            .fill(FIELD)
            .stroke(Stroke::new(1.0_f32, LINE))
            .inner_margin(8.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("mdi-console")
                    .stick_to_bottom(true)
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        for l in &self.console {
                            ui.monospace(l);
                        }
                    });
            });
    }

    fn screen_setting(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let inch = self.settings.inch;
        let rot: Vec<usize> = self.axes().iter().filter_map(|x| x.rot()).collect();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            #[cfg(not(target_arch = "wasm32"))]
            self.remote_setting(ui);
            tc::section(ui, tr("SETTING LOGICIEL"));
            ui.horizontal(|ui| {
                let free = !self.streaming;
                if tc::btn(ui, "EXPORT", vec2(150.0, 44.0), CARD_HI, free)
                    .on_hover_text(t!(
                        "Tous les paramètres du logiciel dans un fichier .vanadium : réglages, outils, macros, données d'atelier, décalages lus",
                        "All the software parameters in a .vanadium file: settings, tools, macros, shop data, offsets read"
                    ))
                    .clicked()
                {
                    a.ui.push(UiAct::ExportParams);
                }
                if tc::btn(ui, "IMPORT", vec2(150.0, 44.0), CARD_HI, free).on_hover_text(t!("Reprendre les paramètres d'un fichier .vanadium", "Take the parameters from a .vanadium file")).clicked() {
                    a.ui.push(UiAct::ImportParams);
                }
                ui.label(RichText::new(t!("sauvegarde, autre ordinateur, réinstallation", "backup, another computer, reinstall")).color(DIM));
            });
            ui.label(RichText::new(tr("Réglages de ce programme, enregistrés sur l'ordinateur (~/.config/grbl-sender/). Les réglages de la carte GRBL sont dans PARAMÈTRES.")).color(DIM));
            let mut kind = self.settings.machine;
            let locked = self.streaming || self.routine.is_some();
            let board = self.board_text_line();
            let mut replace = false;
            let s = &mut self.settings;
            let plasma = s.plasma();
            egui::Grid::new("set").striped(true).num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                ui.label(t!("Type de machine", "Machine type"));
                ui.vertical(|ui| {
                    ui.add_enabled_ui(!locked, |ui| Self::machine_buttons(ui, &mut kind, vec2(120.0, 40.0)));
                    if let Some((text, foreign)) = &board {
                        ui.label(RichText::new(text).color(DIM));
                        if *foreign && tc::btn(ui, &t!("REMPLACER CE TEXTE", "REPLACE THIS TEXT"), vec2(220.0, 40.0), CARD_HI, !locked && kind.is_some()).clicked() {
                            replace = true;
                        }
                    }
                });
                ui.end_row();
                if s.lathe() {
                    ui.label(t!("Affichage de X (tour)", "X display (lathe)"));
                    ui.horizontal(|ui| {
                        tc::choice(ui, &mut s.lathe_dia, true, "DIA", vec2(90.0, 40.0));
                        tc::choice(ui, &mut s.lathe_dia, false, "RAY", vec2(90.0, 40.0));
                        ui.label(
                            RichText::new(t!(
                                "affichage seulement : un programme est en diamètre, sauf après G8",
                                "display only: a program is in diameter, except after G8"
                            ))
                            .color(DIM),
                        );
                    });
                    ui.end_row();
                }
                ui.label(tr("Langue des descriptions (les boutons restent en anglais)"));
                ui.horizontal(|ui| {
                    tc::choice(ui, &mut s.english, true, "ENGLISH", vec2(110.0, 40.0));
                    tc::choice(ui, &mut s.english, false, "FRENCH", vec2(110.0, 40.0));
                });
                ui.end_row();
                ui.label(t!("Touches de mode (EDIT, MEMORY…)", "Mode keys (EDIT, MEMORY…)"));
                ui.horizontal(|ui| {
                    tc::choice(ui, &mut s.nav_right, false, "LEFT", vec2(90.0, 40.0));
                    tc::choice(ui, &mut s.nav_right, true, "RIGHT", vec2(90.0, 40.0));
                });
                ui.end_row();
                ui.label(tr("Unités d'affichage (setting 9)"));
                ui.horizontal(|ui| {
                    if tc::choice(ui, &mut s.inch, false, "MM", vec2(70.0, 40.0)) | tc::choice(ui, &mut s.inch, true, "INCH", vec2(90.0, 40.0)) {
                        a.ui.push(UiAct::SyncUnits);
                    }
                });
                ui.end_row();
                ui.label(t!("Course machine", "Machine travel"));
                ui.horizontal(|ui| {
                    tc::choice(ui, &mut s.env_auto, true, "AUTO ($130-$132)", vec2(170.0, 40.0));
                    tc::choice(ui, &mut s.env_auto, false, "MANUAL", vec2(110.0, 40.0));
                });
                ui.end_row();
                ui.label(t!("Broche min / max", "Spindle min / max"));
                ui.horizontal(|ui| {
                    tc::choice(ui, &mut s.spindle_auto, true, "AUTO ($30-$31)", vec2(170.0, 40.0));
                    tc::choice(ui, &mut s.spindle_auto, false, "MANUAL", vec2(110.0, 40.0));
                    ui.add_enabled_ui(!s.spindle_auto, |ui| {
                        tc::num_field(ui, &mut s.spindle_min, &NumSpec::new(t!("Broche minimum", "Spindle minimum"), 0).suffix(tr("tr/min")).range(0.0, 100000.0).width(120.0));
                        tc::num_field(ui, &mut s.spindle_max, &NumSpec::new(t!("Broche maximum", "Spindle maximum"), 0).suffix(tr("tr/min")).range(1.0, 100000.0).width(120.0));
                    });
                });
                ui.end_row();
                let auto = s.env_auto;
                for k in 0..3 {
                    ui.label(t!("Course {} (machine) min / max", "Travel {} (machine) min / max", AXES[k]));
                    ui.add_enabled_ui(!auto, |ui| {
                        ui.horizontal(|ui| {
                            len_edit(ui, &t!("Course {} minimum", "Travel {} minimum", AXES[k]), &mut s.env_min[k], inch);
                            len_edit(ui, &t!("Course {} maximum", "Travel {} maximum", AXES[k]), &mut s.env_max[k], inch);
                        });
                    });
                    ui.end_row();
                }
                ui.label("");
                if ui.button("READ TRAVEL ($130-$132)").clicked() {
                    a.ui.push(UiAct::ReadEnvelope);
                }
                ui.end_row();
                // rotary axes present: continuous (modulo 360°) or limited by software stops
                for k in rot.iter().copied() {
                    let l = LETTERS[3 + k];
                    ui.label(t!("Axe rotatif {l}", "Rotary axis {l}"));
                    ui.horizontal(|ui| {
                        tc::choice(ui, &mut s.rot_cont[k], true, "CONTINUOUS", vec2(140.0, 40.0));
                        tc::choice(ui, &mut s.rot_cont[k], false, "LIMITED", vec2(110.0, 40.0));
                        if !s.rot_cont[k] {
                            tc::num_field(ui, &mut s.rot_min[k], &NumSpec::new(t!("Butée {l} minimum", "{l} stop minimum"), 3).suffix("°").range(-100000.0, 100000.0).width(120.0));
                            tc::num_field(ui, &mut s.rot_max[k], &NumSpec::new(t!("Butée {l} maximum", "{l} stop maximum"), 3).suffix("°").range(-100000.0, 100000.0).width(120.0));
                        } else {
                            ui.label(RichText::new(t!("affichage modulo 360°", "shown modulo 360°")).color(DIM));
                        }
                    });
                    ui.end_row();
                }
                ui.label(t!("Densité de l'écran (taille des boutons tactiles)", "Screen density (touch button size)"));
                ui.horizontal(|ui| {
                    let mut d = s.px_per_mm as f64;
                    if tc::num_field(ui, &mut d, &NumSpec::new(t!("Densité de l'écran", "Screen density"), 2).suffix("px/mm").range(1.0, 20.0).width(120.0)) {
                        s.px_per_mm = d as f32;
                    }
                    ui.label(RichText::new(t!("boutons d'axe et de jog : 15 mm minimum, 3 mm entre eux", "axis and jog buttons: 15 mm minimum, 3 mm apart")).color(DIM));
                });
                ui.end_row();
                ui.label(tr("Dossier des programmes (LIST PROG)"));
                ui.add(egui::TextEdit::singleline(&mut s.prog_dir).font(FontId::monospace(15.0)).min_size(vec2(0.0, 40.0)).vertical_align(egui::Align::Center).desired_width(420.0));
                ui.end_row();
                ui.label(t!("Dossier des données d'atelier", "Shop data folder"));
                ui.vertical(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.data_dir)
                            .hint_text(config::dir().display().to_string())
                            .font(FontId::monospace(15.0))
                            .min_size(vec2(0.0, 40.0))
                            .vertical_align(egui::Align::Center)
                            .desired_width(420.0),
                    );
                    let forced = std::env::var_os(crate::shop::DATA_ENV).is_some();
                    let used = crate::shop::data_dir(&s.data_dir);
                    let note = if forced {
                        t!("Forcé par {} : {}", "Forced by {}: {}", crate::shop::DATA_ENV, used.display())
                    } else {
                        t!("Compteurs, usure, entretien, historique : {} (Pi en lecture seule : une partition inscriptible)", "Counters, wear, maintenance, history: {} (read-only Pi: a writable partition)", used.display())
                    };
                    ui.label(RichText::new(note).color(DIM));
                });
                ui.end_row();
                ui.label(tr("Vitesse des rapides (temps estimé)"));
                feed_edit(ui, tr("Vitesse des rapides"), &mut s.rapid, inch);
                ui.end_row();
                ui.label(tr("Position de changement d'outil (G53)"));
                ui.horizontal(|ui| {
                    for k in 0..3 {
                        len_edit(ui, &t!("Changement d'outil {}", "Tool change {}", AXES[k]), &mut s.tc_pos[k], inch);
                    }
                    if ui.button("TAKE CURRENT POSITION").clicked() {
                        a.ui.push(UiAct::TakeTc);
                    }
                });
                ui.end_row();
                ui.label(tr("Z sécuritaire pour la reprise (G53)"));
                len_edit(ui, tr("Z sécuritaire (G53)"), &mut s.safe_z, inch);
                ui.end_row();
                ui.label(tr("Dégagement d'approche à la reprise"));
                len_edit(ui, tr("Dégagement d'approche"), &mut s.restart_clear, inch);
                ui.end_row();
                ui.label(tr("Avance de jog (boutons, flèches)"));
                feed_edit(ui, tr("Avance de jog"), &mut s.jog_feed, inch);
                ui.end_row();
                ui.label(tr("Avance de la manivelle"));
                feed_edit(ui, tr("Avance de la manivelle"), &mut s.handle_feed, inch);
                ui.end_row();
                ui.label(t!("M6 : changement d'outil du contrôleur", "M6: controller tool change"));
                let native = self.caps.native_m6;
                ui.add_enabled(native, egui::Checkbox::new(&mut s.m6_native, t!("M6 natif (sinon VANADIUM fait le changement)", "Native M6 (otherwise VANADIUM does the change)")))
                    .on_disabled_hover_text(t!("Ce contrôleur n'annonce pas de changement d'outil (TC)", "This controller does not report a tool change (TC)"));
                ui.end_row();
                if !plasma {
                ui.label(t!("Proposer le réchauffement machine (macro WARM-UP)", "Offer the machine warm-up (WARM-UP macro)"));
                ui.horizontal(|ui| {
                    tc::choice(ui, &mut s.warmup_on, true, "ON", vec2(90.0, 40.0));
                    tc::choice(ui, &mut s.warmup_on, false, "OFF", vec2(90.0, 40.0));
                });
                ui.end_row();
                ui.label(t!("Réchauffement proposé après (h sans broche)", "Warm-up offered after (h without spindle)"));
                tc::num_field(ui, &mut s.warmup_after_h, &NumSpec::new(&t!("Réchauffement après (h)", "Warm-up after (h)"), 1).range(0.1, 1000.0).suffix("h"));
                ui.end_row();
                ui.label(t!("Réchauffement : durée par palier ({{STEP_S}})", "Warm-up: time per step ({{STEP_S}})"));
                tc::num_field(ui, &mut s.warmup_step_min, &NumSpec::new(&t!("Durée par palier (min)", "Time per step (min)"), 1).range(0.1, 60.0).suffix("min"));
                ui.end_row();
                }
                ui.label(t!("Retour de pause : dégagement Z", "Pause return: Z clearance"));
                len_edit(ui, &t!("Dégagement Z du retour de pause", "Pause return Z clearance"), &mut s.pause_clear, inch);
                ui.end_row();
                ui.label(t!("Retour de pause : avance lente Z", "Pause return: slow Z feed"));
                feed_edit(ui, &t!("Avance lente du retour de pause", "Pause return slow feed"), &mut s.pause_slow, inch);
                ui.end_row();
                ui.label(t!("Retour de pause : montée en vitesse broche", "Pause return: spindle spin-up"));
                tc::num_field(ui, &mut s.pause_dwell, &NumSpec::new(&t!("Temporisation broche (s)", "Spindle dwell (s)"), 1).suffix("s"));
                ui.end_row();
                ui.label(t!("Arrêt de la manivelle sans clic", "Handwheel stop without a click"));
                tc::num_field(ui, &mut s.handle_stop_ms, &NumSpec::new(&t!("Arrêt de la manivelle (ms)", "Handwheel stop (ms)"), 0).suffix("ms"));
                ui.end_row();
                ui.label(t!("Marge des GO TO (page JOG)", "GO TO margin (JOG page)"));
                len_edit(ui, &t!("Marge des GO TO", "GO TO margin"), &mut s.goto_margin, inch);
                ui.end_row();
                ui.label(t!("VPS : avertir si l'hélice d'un trou HELIX dépasse 3°", "VPS: warn when a HELIX hole helix is steeper than 3°"));
                ui.horizontal(|ui| {
                    tc::choice(ui, &mut s.vps_helix_warn, true, "ON", vec2(90.0, 40.0));
                    tc::choice(ui, &mut s.vps_helix_warn, false, "OFF", vec2(90.0, 40.0));
                });
                ui.end_row();
            });
            if let Some(m) = kind.filter(|m| replace || Some(*m) != self.settings.machine) {
                self.set_machine(m, replace);
            }
            ui.label(RichText::new(tr("La vitesse des rapides sert au temps estimé : recharge le programme après l'avoir changée.")).color(DIM));

            ui.add_space(12.0);
            tc::section(ui, "UPDATES");
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("VANADIUM NC {}", update::VERSION)).strong());
                if tc::btn(ui, "CHECK", vec2(110.0, 40.0), CARD_HI, self.upd.checking.is_none() && self.upd.installing.is_none()).clicked() {
                    a.ui.push(UiAct::CheckUpdate);
                }
                if let Some(l) = self.upd.available() {
                    if tc::btn(ui, &format!("INSTALL {}", l.version), vec2(170.0, 40.0), GREEN, self.upd.installing.is_none() && !self.streaming).clicked() {
                        a.ui.push(UiAct::AskUpdate);
                    }
                }
                ui.label(RichText::new(&self.upd.status).color(DIM));
            });
            ui.label(RichText::new(t!(
                "Les versions viennent des releases GitHub du projet (via gh s'il est connecté, sinon curl).",
                "Versions come from the project's GitHub releases (through gh when logged in, otherwise curl)."
            ))
            .color(DIM));
            ui.add_space(12.0);
            tc::section(ui, &t!("DÉMARRAGE", "START-UP"));
            ui.horizontal(|ui| {
                ui.label(t!("Voyant ZERO RET (homing requis) à côté du logo", "ZERO RET lamp (homing needed) next to the logo"));
                tc::choice(ui, &mut self.settings.power_up, true, "ON", vec2(80.0, 40.0));
                tc::choice(ui, &mut self.settings.power_up, false, "OFF", vec2(80.0, 40.0));
            });
            ui.label(RichText::new(t!("Le dernier port et la vitesse utilisés sont repris au démarrage.", "The last port and baud rate are selected at start-up.")).color(DIM));

            ui.add_space(12.0);
            self.keys_setting(ui);
        });
    }

    /// SETTING: editable keyboard shortcuts and option to show them on buttons.
    fn keys_setting(&mut self, ui: &mut egui::Ui) {
        tc::section(ui, tr("RACCOURCIS CLAVIER"));
        ui.label(RichText::new(tr("Tout se fait au toucher. Ces touches restent disponibles avec un clavier branché ; aucune touche F.")).color(DIM));
        if self.settings.lathe() {
            ui.label(
                RichText::new(t!(
                    "Tour : les touches Jog X bougent Z (gauche-droite) et les touches Jog Y bougent X (haut-bas), comme sur la page JOG.",
                    "Lathe: the Jog X keys move Z (left-right) and the Jog Y keys move X (up-down), as on the JOG page."
                ))
                .color(AMBER),
            );
        }
        ui.horizontal(|ui| {
            ui.label(tr("Écrire le raccourci sur les boutons"));
            tc::choice(
                ui,
                &mut self.settings.show_keys,
                true,
                "SHOW",
                vec2(90.0, 40.0),
            );
            tc::choice(
                ui,
                &mut self.settings.show_keys,
                false,
                "HIDE",
                vec2(90.0, 40.0),
            );
            ui.add_space(20.0);
            if tc::btn(ui, "DEFAULTS", vec2(130.0, 40.0), CARD_HI, true)
                .on_hover_text(tr("Remettre tous les raccourcis par défaut"))
                .clicked()
            {
                self.settings.keys = keys::KeyMap::default();
                self.key_capture = None;
            }
        });
        if self.key_capture.is_some() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(
                        "Appuie sur la touche (avec Ctrl, Alt ou Maj au besoin)…",
                    ))
                    .strong()
                    .color(tc::LAMP),
                );
                if tc::btn(ui, "CANCEL", vec2(110.0, 40.0), CARD_HI, true).clicked() {
                    self.key_capture = None;
                }
            });
        }
        let conflicts = self.settings.keys.conflicts();
        let mut set: Option<(keys::Action, usize, Option<Option<keys::Combo>>)> = None;
        egui::Grid::new("keys")
            .striped(true)
            .num_columns(4)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(head(tr("ACTION")));
                ui.label(head(tr("RACCOURCI 1")));
                ui.label(head(tr("RACCOURCI 2")));
                ui.label("");
                ui.end_row();
                for act in keys::actions() {
                    ui.label(action_name(act));
                    let b = self.settings.keys.get(act);
                    for (slot, key) in b.iter().enumerate() {
                        let capturing = self.key_capture == Some((act, slot));
                        let text = if capturing {
                            "…".to_string()
                        } else {
                            key.map(|c| c.text()).unwrap_or_else(|| "—".into())
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let fill = if capturing {
                                tc::LAMP.gamma_multiply(0.6)
                            } else {
                                FIELD
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(&text).monospace().size(15.0).color(TEXT),
                                    )
                                    .fill(fill)
                                    .stroke(Stroke::new(1.0_f32, LINE))
                                    .min_size(vec2(150.0, 38.0)),
                                )
                                .on_hover_text(tr("Toucher puis appuyer sur la nouvelle touche"))
                                .clicked()
                            {
                                set = Some((act, slot, None));
                            }
                            if key.is_some()
                                && tc::btn(ui, "✕", vec2(38.0, 38.0), CARD_HI, true)
                                    .on_hover_text(tr("Retirer ce raccourci"))
                                    .clicked()
                            {
                                set = Some((act, slot, Some(None)));
                            }
                        });
                    }
                    let clash: Vec<String> = conflicts
                        .iter()
                        .filter_map(|(x, y, c)| {
                            if *x == act {
                                Some(format!("{} ({})", action_name(*y), c.text()))
                            } else if *y == act {
                                Some(format!("{} ({})", action_name(*x), c.text()))
                            } else {
                                None
                            }
                        })
                        .collect();
                    if clash.is_empty() {
                        ui.label("");
                    } else {
                        ui.label(
                            RichText::new(t!(
                                "⚠ aussi utilisé par : {}",
                                "⚠ also used by: {}",
                                clash.join(", ")
                            ))
                            .color(Color32::from_rgb(255, 110, 90)),
                        );
                    }
                    ui.end_row();
                }
            });
        match set {
            Some((act, slot, None)) => self.key_capture = Some((act, slot)),
            Some((act, slot, Some(c))) => self.settings.keys.set(act, slot, c),
            None => {}
        }
        ui.label(RichText::new(tr("Ctrl + / Ctrl − : agrandir / réduire toute l'interface (fixe). Dans MDI, Ctrl + Entrée exécute le programme.")).color(DIM));
    }

    /// FluidNC config read ($CD): tree, editor (if not being edited) and the kinematics
    /// as $100-$132 for the analysis, the travel and the calibration.
    fn on_yaml(&mut self, text: String) {
        match crate::core::yaml::parse(&text) {
            Ok(e) => {
                for (k, v) in crate::core::yaml::as_grbl_settings(&e) {
                    self.on_event(Event::Setting(k, v));
                }
                self.yaml_edit
                    .retain(|p, v| e.iter().any(|x| x.path == *p && x.value != *v));
                if self.yaml_text.is_empty() || self.yaml_text == self.yaml_raw {
                    self.yaml_text = text.clone();
                }
                self.yaml = e;
                self.yaml_raw = text;
            }
            Err(er) => {
                let w = t!(
                    "Config FluidNC illisible (ligne {}) : {}",
                    "Unreadable FluidNC config (line {}): {}",
                    er.line + 1,
                    er.msg
                );
                self.log(format!("[{w}]"));
                self.hist("SYSTÈME", 0, w);
            }
        }
    }

    /// MACHINE > PARAMETERS on FluidNC: tree of the YAML config (a changed value is sent
    /// right away with $/path=value), whole-file editor (only the changed values are
    /// sent), and SAVE TO BOARD ($CD=file).
    fn screen_yaml_params(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        use crate::core::yaml;
        let c = self.connected();
        let can = c && !self.streaming && matches!(self.st.state.as_str(), "Idle" | "Alarm");
        ui.horizontal(|ui| {
            tc::section(ui, &format!("FLUIDNC ({})", self.yaml_file));
            if tc::btn(ui, "READ ($CD)", vec2(130.0, 46.0), CARD_HI, c).clicked() {
                a.cmds.push(Cmd::YamlRead);
            }
            tc::choice(
                ui,
                &mut self.yaml_editor,
                false,
                &t!("ARBRE", "TREE"),
                vec2(110.0, 46.0),
            );
            tc::choice(
                ui,
                &mut self.yaml_editor,
                true,
                &t!("ÉDITEUR", "EDITOR"),
                vec2(120.0, 46.0),
            );
            if tc::btn(
                ui,
                "SAVE TO BOARD",
                vec2(170.0, 46.0),
                AMBER,
                can && !self.yaml.is_empty(),
            )
            .on_hover_text(t!(
                "Écrit la configuration en cours dans le fichier de la carte ($CD=fichier)",
                "Writes the running configuration to the board file ($CD=file)"
            ))
            .clicked()
            {
                a.ui.push(UiAct::AskYamlSave);
            }
        });
        ui.label(RichText::new(t!(
            "Une valeur changée s'applique tout de suite sur la carte, mais n'est gardée qu'après SAVE TO BOARD. Certains réglages (broches, moteurs) demandent un redémarrage de la carte.",
            "A changed value applies on the board right away, but is only kept after SAVE TO BOARD. Some settings (pins, motors) need a board restart."
        ))
        .color(DIM));
        if self.yaml.is_empty() {
            ui.label(
                RichText::new(t!(
                    "Configuration pas encore lue : READ ($CD).",
                    "Configuration not read yet: READ ($CD)."
                ))
                .color(AMBER),
            );
            return;
        }
        if self.yaml_editor {
            ui.horizontal(|ui| {
                if tc::btn(ui, &t!("VÉRIFIER", "CHECK"), vec2(120.0, 44.0), tc::ACCENT_BG, true).clicked() {
                    self.yaml_note = Some(match yaml::parse(&self.yaml_text) {
                        Err(e) => t!("Ligne {} : {}", "Line {}: {}", e.line + 1, e.msg),
                        Ok(ed) => {
                            let d = yaml::diff(&self.yaml, &ed);
                            t!(
                                "{} valeur(s) changée(s), {} champ(s) inconnu(s), {} valeur(s) absente(s)",
                                "{} changed value(s), {} unknown field(s), {} missing value(s)",
                                d.changed.len(),
                                d.unknown.len(),
                                d.missing.len()
                            )
                        }
                    });
                }
                if tc::btn(ui, &t!("ENVOYER LES CHANGEMENTS", "SEND CHANGES"), vec2(250.0, 44.0), GREEN, can).clicked() {
                    a.ui.push(UiAct::AskYamlApply);
                }
                if tc::btn(ui, &t!("TEXTE DE LA CARTE", "BOARD TEXT"), vec2(190.0, 44.0), CARD_HI, true)
                    .on_hover_text(t!("Remet dans l'éditeur la config lue sur la carte (modifications perdues)", "Puts back the config read from the board (changes lost)"))
                    .clicked()
                {
                    self.yaml_text = self.yaml_raw.clone();
                    self.yaml_note = None;
                }
            });
            if let Some(n) = &self.yaml_note {
                ui.label(RichText::new(n).color(AMBER));
            }
            egui::ScrollArea::vertical()
                .id_salt("yaml-editor")
                .max_height(ui.available_height() - 10.0)
                .show(ui, |ui| {
                    ui.add_enabled(
                        can,
                        egui::TextEdit::multiline(&mut self.yaml_text)
                            .code_editor()
                            .font(FontId::monospace(16.0))
                            .desired_width(f32::INFINITY)
                            .desired_rows(24),
                    );
                });
            return;
        }
        let mut sets: Vec<(String, String)> = Vec::new();
        let entries = self.yaml.clone();
        egui::ScrollArea::vertical()
            .id_salt("yaml-tree")
            .max_height(ui.available_height() - 10.0)
            .show(ui, |ui| {
                let mut groups: Vec<(String, Vec<&yaml::Entry>)> = Vec::new();
                for e in &entries {
                    let top = e.path.split('/').next().unwrap_or("").to_string();
                    let top = if e.path.contains('/') {
                        top
                    } else {
                        String::new()
                    };
                    match groups.iter_mut().find(|(g, _)| *g == top) {
                        Some((_, v)) => v.push(e),
                        None => groups.push((top, vec![e])),
                    }
                }
                for (g, list) in groups {
                    let body = |ui: &mut egui::Ui| {
                        egui::Grid::new(format!("yaml-{g}"))
                            .num_columns(3)
                            .spacing(vec2(12.0, 6.0))
                            .striped(true)
                            .show(ui, |ui| {
                                for e in list {
                                    let name =
                                        e.path.strip_prefix(&format!("{g}/")).unwrap_or(&e.path);
                                    ui.monospace(RichText::new(name).size(16.0));
                                    if e.value.is_empty() {
                                        ui.label(
                                            RichText::new(t!("(section vide)", "(empty section)"))
                                                .color(DIM),
                                        );
                                        ui.label("");
                                        ui.end_row();
                                        continue;
                                    }
                                    let v = self
                                        .yaml_edit
                                        .entry(e.path.clone())
                                        .or_insert_with(|| e.value.clone());
                                    ui.add_sized(
                                        vec2(220.0, 36.0),
                                        egui::TextEdit::singleline(v)
                                            .font(FontId::monospace(16.0))
                                            .vertical_align(egui::Align::Center),
                                    );
                                    let new = v.trim().to_string();
                                    let changed = !new.is_empty() && new != e.value;
                                    if tc::btn(
                                        ui,
                                        "SET",
                                        vec2(80.0, 36.0),
                                        if changed { AMBER } else { CARD_HI },
                                        can && changed,
                                    )
                                    .clicked()
                                    {
                                        sets.push((e.path.clone(), new));
                                    }
                                    ui.end_row();
                                }
                            });
                    };
                    if g.is_empty() {
                        body(ui);
                    } else {
                        egui::CollapsingHeader::new(RichText::new(&g).size(18.0).strong())
                            .id_salt(format!("yh-{g}"))
                            .default_open(g == "axes")
                            .show(ui, body);
                    }
                }
            });
        if !sets.is_empty() {
            for (p, v) in sets {
                a.cmds.push(Cmd::Line(yaml::set_command(&p, &v)));
            }
            a.cmds.push(Cmd::YamlRead);
        }
    }

    /// Machine with or without end switches: the settings that go with it, on the page
    /// (WRITE sends them).
    fn set_switches(&mut self, on: bool) {
        let board = |n: u32| self.grbl.get(&n).copied().unwrap_or(0.0);
        let new = if on {
            // grblHAL keeps options in $22: those of the board stay
            let h = board(22);
            [
                (20, board(20)),
                (21, board(21)),
                (22, if h == 0.0 { 1.0 } else { h }),
            ]
        } else {
            [(20, 0.0), (21, 0.0), (22, 0.0)]
        };
        for (n, v) in new {
            if self.grbl.contains_key(&n) {
                self.grbl_edit.insert(n, v);
            }
        }
    }

    fn switches_card(&mut self, ui: &mut egui::Ui) {
        let Some(h) = self.grbl_edit.get(&22).copied() else {
            return;
        };
        let mut on = h != 0.0;
        ui.horizontal(|ui| {
            tc::section(ui, &t!("CAPTEURS DE FIN DE COURSE", "END SWITCHES"));
            let size = vec2(110.0, 40.0);
            if tc::choice(ui, &mut on, false, &t!("SANS", "WITHOUT"), size)
                | tc::choice(ui, &mut on, true, &t!("AVEC", "WITH"), size)
            {
                self.set_switches(on);
            }
        });
        ui.label(
            RichText::new(if on {
                t!(
                    "Homing demandé à la connexion (ZERO RET). Vérifie le sens ($23) et les capteurs ($5), puis choisis si tu veux aussi $20 (refuser hors course) et $21 (arrêt sur capteur).",
                    "Homing asked at the connection (ZERO RET). Check the direction ($23) and the switches ($5), then choose whether you also want $20 (refuse beyond the travel) and $21 (stop on a switch)."
                )
            } else {
                t!(
                    "Pas de homing, pas de zéro machine ni de contrôle de la course : refais le zéro pièce après chaque mise sous tension. Quand tu ajoutes les capteurs, choisis AVEC, puis ÉCRIRE.",
                    "No homing, no machine zero and no travel check: set the work zero again after each power-up. When you add the switches, choose WITH, then WRITE."
                )
            })
            .color(if on { DIM } else { AMBER }),
        );
        ui.separator();
    }

    fn screen_params(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let can = self.connected()
            && !self.streaming
            && matches!(self.st.state.as_str(), "Idle" | "Alarm");
        let changed = self.grbl_changed();
        ui.horizontal(|ui| {
            tc::section(ui, tr("PARAMÈTRES MACHINE (GRBL $$)"));
            if !cfg!(target_arch = "wasm32")
                && !self.connected()
                && tc::btn(ui, "MACH3 USB BOARD", vec2(180.0, 42.0), CARD_HI, true)
                    .on_hover_text(t!(
                        "Moteurs, entrées, sorties et broche d'une carte Mach3 USB",
                        "Motors, inputs, outputs and spindle of a Mach3 USB board"
                    ))
                    .clicked()
            {
                self.mach3_open = true;
            }
            if !self.grbl.is_empty() {
                tc::choice(
                    ui,
                    &mut self.grbl_motors,
                    false,
                    "GRBL $$",
                    vec2(100.0, 42.0),
                );
                tc::choice(ui, &mut self.grbl_motors, true, "MOTORS", vec2(110.0, 42.0));
                ui.separator();
            }
            if tc::btn(ui, "READ", vec2(100.0, 42.0), CARD_HI, self.tx.is_some()).clicked() {
                a.cmds.push(Cmd::Hidden("$$".into()));
            }
            if tc::btn(
                ui,
                &t!("ÉCRIRE ({changed})", "WRITE ({changed})"),
                vec2(130.0, 42.0),
                if changed > 0 { AMBER } else { GRAY },
                can && changed > 0,
            )
            .clicked()
            {
                a.ui.push(UiAct::WriteGrbl);
            }
            if tc::btn(ui, "CANCEL", vec2(110.0, 42.0), CARD_HI, changed > 0).clicked() {
                a.ui.push(UiAct::RevertGrbl);
            }
            if tc::btn(
                ui,
                "EXPORT",
                vec2(120.0, 42.0),
                CARD_HI,
                !self.grbl.is_empty(),
            )
            .on_hover_text(tr("Exporter une copie"))
            .clicked()
            {
                a.ui.push(UiAct::ExportGrbl);
            }
        });
        ui.label(
            RichText::new(tr("⚠ Ces réglages sont dans la carte GRBL et changent le comportement de la machine. Exporte une copie avant de modifier. Écriture permise seulement au repos (Idle) ou en alarme."))
                .color(AMBER),
        );
        if self.grbl.is_empty() {
            ui.add_space(10.0);
            ui.label(tr(
                "Pas encore de paramètres reçus. Connecte la machine (ou SIMULATION), puis RELIRE.",
            ));
            return;
        }
        ui.separator();
        if self.grbl_motors {
            return self.motors_tab(ui);
        }
        self.switches_card(ui);
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let others: Vec<u32> = self
                    .grbl
                    .keys()
                    .copied()
                    .filter(|k| !known_param(*k))
                    .collect();
                #[allow(clippy::type_complexity)] // GRBL_PARAMS with owned texts
                let mut groups: Vec<(String, Vec<(u32, String, PK, String)>)> = GRBL_PARAMS
                    .iter()
                    .map(|(g, l)| {
                        (
                            g.to_string(),
                            l.iter()
                                .map(|(n, t, k, u)| (*n, t.to_string(), *k, u.to_string()))
                                .collect(),
                        )
                    })
                    .collect();
                // axes 4, 5... (Mega 5X, grblHAL): added to the axis groups, named from $I
                let letters = self.caps.axis_letters.clone();
                for (_, list) in groups.iter_mut() {
                    let Some(base) = list
                        .first()
                        .map(|p| p.0)
                        .filter(|b| matches!(b, 100 | 110 | 120 | 130))
                    else {
                        continue;
                    };
                    for (k, p) in list.iter_mut().enumerate() {
                        p.1 = axis_name(&letters, k);
                    }
                    let unit = list[0].3.clone();
                    for k in 3..10u32 {
                        if self.grbl.contains_key(&(base + k)) {
                            list.push((
                                base + k,
                                axis_name(&letters, k as usize),
                                PK::Num,
                                unit.clone(),
                            ));
                        }
                    }
                }
                let hal: Vec<(u32, String, PK, String)> = GRBLHAL_PARAMS
                    .iter()
                    .filter(|p| self.grbl.contains_key(&p.0))
                    .map(|(n, t, k, u)| (*n, t.to_string(), *k, u.to_string()))
                    .collect();
                if !hal.is_empty() {
                    groups.push(("grblHAL".into(), hal));
                }
                // settings only the board knows: description sent by grblHAL ($ES), by group ($EG)
                let mut by_group: BTreeMap<String, Vec<(u32, String, PK, String)>> =
                    BTreeMap::new();
                let mut rest = Vec::new();
                for n in &others {
                    match self.hal_settings.get(n) {
                        Some(h) => {
                            let kind = match h.datatype {
                                0 => PK::Bool,
                                4 => PK::Mask,
                                6 => PK::Num,
                                _ => PK::Int,
                            };
                            let g = self
                                .hal_groups
                                .get(&h.group)
                                .cloned()
                                .unwrap_or_else(|| "grblHAL".into());
                            by_group.entry(format!("grblHAL · {g}")).or_default().push((
                                *n,
                                h.name.clone(),
                                kind,
                                h.unit.clone(),
                            ));
                        }
                        None => rest.push((
                            *n,
                            tr("Paramètre non documenté ici").to_string(),
                            PK::Num,
                            String::new(),
                        )),
                    }
                }
                groups.extend(by_group);
                if !rest.is_empty() {
                    groups.push((tr("Autres").into(), rest));
                }
                // checking the board values
                let notes = param_notes(&self.grbl, &letters, self.settings.rpm);
                if !notes.is_empty() {
                    banner_frame(ui, Color32::from_rgb(90, 62, 10), |ui| {
                        ui.label(
                            RichText::new(t!("VÉRIFICATION DES PARAMÈTRES", "SETTINGS CHECK"))
                                .strong()
                                .color(Color32::WHITE),
                        );
                        for n in &notes {
                            ui.label(RichText::new(format!("• {n}")).color(Color32::WHITE));
                        }
                    });
                }
                let nmask = letters.chars().count().max(3);
                for (gname, list) in groups {
                    if !list.iter().any(|p| self.grbl.contains_key(&p.0)) {
                        continue;
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new(tr(&gname)).strong().size(17.0).color(CYAN));
                    egui::Grid::new(format!("g_{}", list[0].0))
                        .striped(true)
                        .num_columns(4)
                        .spacing([14.0, 6.0])
                        .min_col_width(60.0)
                        .show(ui, |ui| {
                            for (n, text, kind, unit) in list {
                                let Some(cur) = self.grbl.get(&n).copied() else {
                                    continue;
                                };
                                let v = self.grbl_edit.entry(n).or_insert(cur);
                                ui.label(RichText::new(format!("${n}")).monospace().strong());
                                let text = tr(&text).to_string();
                                // name given by the grblHAL board, as a tooltip
                                let text = match self.hal_settings.get(&n) {
                                    Some(h) if h.name != text => format!("{text}  ·  {}", h.name),
                                    _ => text,
                                };
                                ui.label(&text);
                                let title = format!("${n} · {text}");
                                match kind {
                                    PK::Bool => {
                                        let mut b = *v != 0.0;
                                        let txt = if b { tr("oui") } else { tr("non") };
                                        if ui.checkbox(&mut b, txt).changed() {
                                            *v = if b { 1.0 } else { 0.0 };
                                        }
                                    }
                                    PK::Mask => {
                                        ui.horizontal(|ui| {
                                            let mut m = *v as u32;
                                            for k in 0..nmask {
                                                let bit = 1u32 << k;
                                                let ax = axis_name(&letters, k);
                                                let mut on = m & bit != 0;
                                                if ui.checkbox(&mut on, ax).changed() {
                                                    m = if on { m | bit } else { m & !bit };
                                                }
                                            }
                                            *v = m as f64;
                                        });
                                    }
                                    PK::Int => {
                                        tc::num_field(
                                            ui,
                                            v,
                                            &NumSpec::new(title, 0)
                                                .suffix(tr(&unit))
                                                .range(0.0, 65535.0)
                                                .width(140.0),
                                        );
                                    }
                                    PK::Num => {
                                        tc::num_field(
                                            ui,
                                            v,
                                            &NumSpec::new(title, 3).suffix(tr(&unit)).width(140.0),
                                        );
                                    }
                                }
                                if (*v - cur).abs() > 1e-9 {
                                    ui.label(
                                        RichText::new(t!(
                                            "modifié (GRBL : {})",
                                            "modified (GRBL: {})",
                                            fmt_param(cur)
                                        ))
                                        .color(AMBER),
                                    );
                                } else {
                                    ui.label("");
                                }
                                ui.end_row();
                            }
                        });
                }
            });
    }

    /// Steps of a probing cycle with the current settings (preview, nothing is sent).
    fn probe_steps(&self, k: ProbeKind) -> Vec<routines::Step> {
        let p = self.settings.probe.clone();
        let wcs = p.wcs.clamp(1, 9);
        let g92 = self.offsets.get("G92").copied().unwrap_or([0.0; 3]);
        let c = PCtx {
            p: p.clone(),
            wcs,
            g92,
            tlo: self.tlo,
            start: self.st.mpos,
        };
        let steps = match k {
            ProbeKind::SurfaceZ => routines::surface_z(&c),
            ProbeKind::Edge(ax, d) => routines::edge(&c, ax as usize, d as f64),
            ProbeKind::Corner(dx, dy) => routines::corner(&c, dx as f64, dy as f64),
            ProbeKind::Bore => routines::bore(&c),
            ProbeKind::Boss => routines::boss(&c),
        };
        // PROBE START / PROBE END macros around the cycle
        routines::probe_with_macros(
            &self.macro_text("probe_start"),
            &self.macro_text("probe_end"),
            steps,
            &p,
        )
    }

    /// The custom macros changed (#19): translators, checks and graphics follow.
    fn macros_changed(&mut self) {
        // the tests keep the global set to themselves (it is shared by all of them)
        if !cfg!(test) {
            usermacro::set_global(self.umacros.clone());
        }
        let (rapid, serial, k, tools) = (
            self.settings.rapid,
            self.settings.serial,
            self.kin(),
            self.tool_radii(),
        );
        if let Some(p) = self.prog.as_mut() {
            p.an = gcode::analyze_tools(&p.clean, rapid, k, serial, Some(&tools));
        }
        self.mem_cache = None;
        self.mdi_an = None;
        self.recheck_mem();
    }

    /// Draft of the macro selected in MACHINE > MACROS (created from the saved one).
    fn user_draft(&mut self, n: u32) -> &mut MacroDraft {
        if self
            .udraft
            .as_ref()
            .is_none_or(|d| d.orig.unwrap_or(0) != n)
        {
            let m = self.umacros.get(&n).cloned().unwrap_or_else(|| {
                let free = (usermacro::FIRST..=usermacro::LAST)
                    .find(|k| !self.umacros.contains_key(k))
                    .unwrap_or(usermacro::LAST);
                UserMacro {
                    num: free,
                    title: String::new(),
                    body: "(une ligne par bloc)\nM8\nG4 P5\nM9\n".into(),
                }
            });
            self.udraft = Some(MacroDraft {
                orig: self.umacros.contains_key(&n).then_some(n),
                m,
                note: None,
            });
        }
        self.udraft.as_mut().expect("draft")
    }

    /// SAVE of a custom macro: number free and in M100-M199, no nesting, no M6.
    fn save_user_macro(&mut self) -> Result<u32, String> {
        let Some(d) = self.udraft.clone() else {
            return Err(String::new());
        };
        let n = d.m.num;
        if !(usermacro::FIRST..=usermacro::LAST).contains(&n) {
            return Err(t!(
                "numéro entre M{} et M{}",
                "number between M{} and M{}",
                usermacro::FIRST,
                usermacro::LAST
            ));
        }
        if d.orig != Some(n) && self.umacros.contains_key(&n) {
            return Err(t!("M{n} existe déjà", "M{n} already exists"));
        }
        usermacro::validate(&d.m.body)?;
        if !cfg!(test) && !self.dry {
            config::save_macro(&usermacro::file_id(n), &usermacro::to_file(&d.m))
                .map_err(|e| e.to_string())?;
            if let Some(o) = d.orig.filter(|o| *o != n) {
                let _ = config::delete_macro(&usermacro::file_id(o));
            }
        }
        if let Some(o) = d.orig {
            self.umacros.remove(&o);
        }
        self.umacros.insert(n, d.m.clone());
        self.macro_sel = MacroSel::User(n);
        self.udraft = Some(MacroDraft {
            orig: Some(n),
            m: d.m,
            note: None,
        });
        self.macros_changed();
        Ok(n)
    }

    fn delete_user_macro(&mut self, n: u32) {
        if !cfg!(test) && !self.dry {
            let _ = config::delete_macro(&usermacro::file_id(n));
        }
        self.umacros.remove(&n);
        self.udraft = None;
        self.macro_sel = MacroSel::Edit("m6");
        self.macros_changed();
        self.log(t!("[Macro M{n} supprimée]", "[Macro M{n} deleted]"));
    }

    /// A custom macro of these lines moves the axes while the machine position is
    /// unknown: refused, like WARM-UP (#19).
    fn macro_home_block(&self, lines: &[String]) -> Option<String> {
        if self.homed {
            return None;
        }
        lines.iter().filter_map(|l| usermacro::number_of(&gcode::words(&gcode::clean_line(l)))).find(|n| self.umacros.get(n).is_some_and(|m| usermacro::moves_axes(&m.body))).map(|n| {
            t!(
                "La macro M{n} déplace les axes : fais ZERO RET ($H) d'abord (position machine inconnue)",
                "Macro M{n} moves the axes: do ZERO RET ($H) first (machine position unknown)"
            )
        })
    }

    /// RUN in MACHINE > MACROS: the macro sent like an MDI line "M101" (#19).
    fn run_user_macro(&mut self, n: u32) {
        let lines = vec![format!("M{n}")];
        let why = if !self.connected() {
            Some(t!(
                "[Macro M{n} : pas connecté]",
                "[Macro M{n}: not connected]"
            ))
        } else if self.streaming || self.routine.is_some() {
            Some(t!(
                "[Macro M{n} : un programme est en cours]",
                "[Macro M{n}: a program is running]"
            ))
        } else if self.st.state != "Idle" {
            Some(t!(
                "[Macro M{n} : la machine doit être au repos (Idle), état actuel : {}]",
                "[Macro M{n}: the machine must be Idle, current state: {}]",
                self.st.state
            ))
        } else {
            self.macro_home_block(&lines).map(|w| format!("[{w}]"))
        };
        if let Some(w) = why {
            self.log(w);
            return;
        }
        self.mdi_lines = lines.clone();
        self.send_opts();
        let tool = self.settings.current_tool;
        self.send(Cmd::StartFile {
            lines,
            start: 0,
            preamble: vec![],
            tool,
            z_shift: 0.0,
            serial: self.settings.serial,
            tools: self.tool_radii(),
        });
        self.streaming = true;
        self.paused = false;
        self.mdi_running = true;
        self.hist("MACHINE", 0, t!("Macro M{n} lancée", "Macro M{n} started"));
    }

    /// Saved text of a macro (or the default one).
    fn macro_text(&self, id: &str) -> String {
        self.macros
            .get(id)
            .and_then(|m| m.1.clone())
            .unwrap_or_else(|| macro_default(id))
    }

    /// MACHINE > MACROS: software macros (like the macros of an industrial control). M6, PROBE START and
    /// PROBE END are editable; probing cycles are shown exactly as they will be sent.
    fn screen_macros(&mut self, ui: &mut egui::Ui) {
        let run = self.streaming || self.routine.is_some();
        let plasma = self.settings.plasma();
        let mut list: Vec<(MacroSel, String)> = EDIT_MACROS
            .iter()
            .filter(|m| !(plasma && m.0 == "warmup"))
            .map(|(id, n, _)| (MacroSel::Edit(id), n.to_string()))
            .collect();
        list.extend([
            (
                MacroSel::Probe(ProbeKind::SurfaceZ),
                "PROBE CYCLE  SURFACE Z".to_string(),
            ),
            (
                MacroSel::Probe(ProbeKind::Edge(0, 1)),
                "PROBE CYCLE  EDGE X+".into(),
            ),
            (
                MacroSel::Probe(ProbeKind::Corner(1, 1)),
                "PROBE CYCLE  CORNER".into(),
            ),
            (MacroSel::Probe(ProbeKind::Bore), "PROBE CYCLE  BORE".into()),
            (MacroSel::Probe(ProbeKind::Boss), "PROBE CYCLE  BOSS".into()),
        ]);
        ui.columns(2, |c| {
            let ui = &mut c[0];
            tc::section(ui, "MACROS");
            ui.label(RichText::new(t!("Programmes internes du logiciel, comme les macros d'une commande industrielle. * = modifiée. Les cycles de palpage se règlent dans VPS > PROBING ; PROBE START / PROBE END tournent avant / après chacun.", "Built-in programs of the software, like the macros of an industrial control. * = edited. Probing cycles are set in VPS > PROBING; PROBE START / PROBE END run before / after each one.")).color(DIM));
            // the list scrolls (small screens); the steps keep the rest of the column
            let list_h = (ui.available_height() * 0.62).max(160.0);
            egui::ScrollArea::vertical().id_salt("macro-list").max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
                // custom macros M100-M199 (#19), first: they are the ones the operator edits
                ui.label(RichText::new(t!("MACROS PERSO : appel par M101… dans un programme ou en MDI", "CUSTOM MACROS: called by M101… in a program or MDI")).strong().color(DIM));
                let users: Vec<(u32, String)> = self.umacros.values().map(|m| (m.num, format!("M{}  {}", m.num, m.title))).collect();
                for (n, label) in users {
                    tc::choice(ui, &mut self.macro_sel, MacroSel::User(n), &label, vec2(320.0, 40.0));
                }
                let full = self.umacros.len() > (usermacro::LAST - usermacro::FIRST) as usize;
                if tc::btn(ui, &t!("+ NOUVELLE MACRO", "+ NEW MACRO"), vec2(320.0, 40.0), tc::ACCENT_BG, !run && !full).clicked() {
                    self.udraft = None;
                    self.macro_sel = MacroSel::User(0);
                }
                ui.add_space(6.0);
                ui.label(RichText::new(t!("MACROS DU LOGICIEL", "SOFTWARE MACROS")).strong().color(DIM));
                for (m, name) in &list {
                    let custom = matches!(m, MacroSel::Edit(id) if self.macros.get(id).is_some_and(|x| x.1.is_some()));
                    let label = if custom { format!("{name}  *") } else { name.clone() };
                    tc::choice(ui, &mut self.macro_sel, *m, &label, vec2(320.0, 40.0));
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new(t!("Étapes qui seront exécutées :", "Steps that will run:")).strong());
            let steps = match self.macro_sel {
                MacroSel::Edit("m6") => {
                    let t = self.settings.current_tool.max(1);
                    let h = self.tool_h(t);
                    let desc = self.tools.iter().find(|x| x.num == t).map(|x| x.desc.clone()).unwrap_or_default();
                    let v = routines::M6Vars { tool: t, h, desc: &desc, tc: self.settings.tc_pos, safe_z: self.settings.safe_z };
                    routines::tool_change_macro(&self.macros["m6"].0, &v, true)
                }
                MacroSel::Edit("warmup") => {
                    let v = routines::WarmupVars { smax: self.settings.spindle_max, step_s: self.settings.warmup_step_min * 60.0, safe_z: self.settings.safe_z };
                    routines::warmup_macro(&self.macros["warmup"].0, &v)
                }
                MacroSel::Edit(id) => {
                    let p = self.settings.probe.clone();
                    routines::probe_with_macros(&self.macros[id].0, "", vec![], &p)
                }
                MacroSel::Probe(k) => self.probe_steps(k),
                MacroSel::User(n) => usermacro::lines(&self.user_draft(n).m.body).into_iter().map(Step::G).collect(),
            };
            egui::Frame::none().fill(FIELD).inner_margin(8.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("macro-steps").max_height((ui.available_height() - 20.0).max(80.0)).auto_shrink([false; 2]).show(ui, |ui| {
                    if steps.is_empty() {
                        ui.label(RichText::new(t!("(rien : seulement des commentaires)", "(nothing: comments only)")).color(DIM));
                    }
                    for (i, s) in steps.iter().enumerate() {
                        ui.label(RichText::new(format!("{:>3}  {}", i + 1, routines::step_text(s))).monospace().color(TEXT));
                    }
                });
            });
            let ui = &mut c[1];
            match self.macro_sel {
                MacroSel::Edit(id) => {
                    let title = EDIT_MACROS.iter().find(|m| m.0 == id).map_or("", |m| m.1);
                    tc::section(ui, title);
                    let help = if id == "m6" {
                        t!(
                            "Variables : {{T}} outil, {{H}} longueur, {{DESC}} description, {{TC_X}} {{TC_Y}} {{TC_Z}} position de changement (SETTING, machine mm), {{SAFE_Z}}.\nLignes spéciales : SYNC (attendre la fin des mouvements), PROMPT texte (attendre CYCLE START), MSG texte.\nAprès la macro, le logiciel applique la longueur H (G43.1), note l'outil et reprend le programme.",
                            "Variables: {{T}} tool, {{H}} length, {{DESC}} description, {{TC_X}} {{TC_Y}} {{TC_Z}} tool change position (SETTING, machine mm), {{SAFE_Z}}.\nSpecial lines: SYNC (wait for motion to finish), PROMPT text (wait for CYCLE START), MSG text.\nAfter the macro, the software applies the length H (G43.1), records the tool and resumes the program."
                        )
                    } else if id == "warmup" {
                        t!(
                            "Proposée au CYCLE START après le délai sans broche (SETTING). Variables : {{S25}} {{S50}} {{S75}} {{S100}} {{SMAX}} vitesses broche (tr/min, % de la vitesse max), {{STEP_S}} durée d'un palier (s), {{SAFE_Z}}.\nLignes spéciales : SYNC, PROMPT texte (attendre CYCLE START), MSG texte.\nMouvements d'axes permis : ils exigent ZERO RET ($H) depuis la mise sous tension. Après la chauffe, réappuyer CYCLE START.",
                            "Offered at CYCLE START after the delay without spindle (SETTING). Variables: {{S25}} {{S50}} {{S75}} {{S100}} {{SMAX}} spindle speeds (rpm, % of max speed), {{STEP_S}} time per step (s), {{SAFE_Z}}.\nSpecial lines: SYNC, PROMPT text (wait for CYCLE START), MSG text.\nAxis moves allowed: they need ZERO RET ($H) since power-up. After the warm-up, press CYCLE START again."
                        )
                    } else {
                        t!(
                            "Variables : {{WCS}} repère cible (1 = G54), {{TIP_D}} diamètre de la bille, {{CLEAR}} dégagement Z.\nLignes spéciales : SYNC, PROMPT texte (attendre CYCLE START), MSG texte. Tourne pour chaque cycle de palpage.",
                            "Variables: {{WCS}} target offset (1 = G54), {{TIP_D}} tip diameter, {{CLEAR}} Z clearance.\nSpecial lines: SYNC, PROMPT text (wait for CYCLE START), MSG text. Runs for every probing cycle."
                        )
                    };
                    ui.label(RichText::new(help).color(DIM));
                    let h = (ui.available_height() - 70.0).max(160.0);
                    let Some((text, saved)) = self.macros.get_mut(id) else { return };
                    egui::Frame::none().fill(FIELD).stroke(Stroke::new(1.0_f32, LINE)).inner_margin(6.0).show(ui, |ui| {
                        ui.add_enabled_ui(!run, |ui| {
                            ui.add_sized(vec2(ui.available_width(), h), egui::TextEdit::multiline(text).code_editor().font(FontId::monospace(15.0)).frame(false));
                        });
                    });
                    let cur = saved.clone().unwrap_or_else(|| macro_default(id));
                    let dirty = *text != cur;
                    let (mut log, mut failed) = (None, None);
                    ui.horizontal(|ui| {
                        if tc::btn(ui, "SAVE", vec2(120.0, 44.0), if dirty { GREEN } else { CARD_HI }, dirty && !run).clicked() {
                            match config::save_macro(id, text) {
                                Ok(()) => {
                                    *saved = Some(text.clone());
                                    log = Some(t!("[Macro {title} enregistrée]", "[Macro {title} saved]"));
                                }
                                Err(e) => failed = Some(t!("Macro {title} : enregistrement impossible : {e}", "Macro {title}: cannot save: {e}")),
                            }
                        }
                        if tc::btn(ui, "CANCEL", vec2(120.0, 44.0), CARD_HI, dirty).clicked() {
                            *text = cur.clone();
                        }
                        if tc::btn(ui, "DEFAULT", vec2(120.0, 44.0), CARD_HI, !run && saved.is_some())
                            .on_hover_text(t!("Revenir à la macro d'origine", "Back to the original macro"))
                            .clicked()
                        {
                            let _ = config::delete_macro(id);
                            *saved = None;
                            *text = macro_default(id);
                            log = Some(t!("[Macro {title} d'origine remise]", "[Original macro {title} restored]"));
                        }
                    });
                    if let Some(l) = log {
                        self.log(l);
                    }
                    if let Some(m) = failed {
                        self.show_refusal(m);
                    }
                }
                MacroSel::User(n) => self.user_macro_panel(ui, n, run),
                MacroSel::Probe(_) => {
                    tc::section(ui, "PROBE CYCLE");
                    ui.label(RichText::new(t!(
                        "Cycle de palpage en 2 passes (rapide, puis lente). Aperçu calculé avec la position actuelle et les réglages de VPS > PROBING ; les « calculs » écrivent l'origine pièce (G10 L2) à partir des mesures. Les macros PROBE START et PROBE END sont incluses.",
                        "Two-pass probing cycle (fast, then slow). Preview computed from the current position and the VPS > PROBING settings; the “compute” steps write the work offset (G10 L2) from the measurements. PROBE START and PROBE END macros are included."
                    )).color(DIM));
                    let p = &self.settings.probe;
                    egui::Grid::new("probe-vars").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                        for (k, v) in [
                            (t!("Diamètre de la bille", "Tip diameter"), p.tip_d),
                            (t!("Avance rapide", "Fast feed"), p.fast),
                            (t!("Avance lente", "Slow feed"), p.slow),
                            (t!("Distance max", "Max distance"), p.dist),
                            (t!("Recul", "Back-off"), p.backoff),
                            (t!("Dégagement Z", "Z clearance"), p.clear),
                            (t!("Profondeur des côtés", "Side depth"), p.depth),
                        ] {
                            ui.label(k);
                            ui.monospace(fmt_param(v));
                            ui.end_row();
                        }
                    });
                }
            }
        });
    }

    /// MACHINE > MACROS, custom macro M1xx (#19): number, title, G-code, SAVE / CANCEL /
    /// DELETE / RUN.
    fn user_macro_panel(&mut self, ui: &mut egui::Ui, n: u32, run: bool) {
        #[derive(PartialEq)]
        enum Do {
            Save,
            Cancel,
            Delete,
            Run,
        }
        self.user_draft(n);
        let saved = self.umacros.get(&n).cloned();
        let Some(d) = self.udraft.as_mut() else {
            return;
        };
        let mut act = None;
        tc::section(ui, &t!("MACRO PERSO M{}", "CUSTOM MACRO M{}", d.m.num));
        ui.label(RichText::new(t!(
            "G-code fixe, une ligne par bloc. « M{} » dans un programme ou en MDI exécute ces lignes (cycles de perçage émulés comme dans un programme) ; RUN la lance d'ici. Mouvements d'axes permis : ils exigent ZERO RET ($H). Interdit : une autre macro M100–M199, M6, M2, M30, M98, M99.",
            "Fixed G-code, one block per line. “M{}” in a program or in MDI runs these lines (drilling cycles emulated as in a program); RUN starts it from here. Axis moves allowed: they need ZERO RET ($H). Not allowed: another macro M100–M199, M6, M2, M30, M98, M99.",
            d.m.num
        )).color(DIM));
        egui::Grid::new("umacro")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(t!("Numéro (M)", "Number (M)"));
                ui.add_enabled_ui(!run, |ui| {
                    tc::int_field(
                        ui,
                        &mut d.m.num,
                        &NumSpec::new(&t!("Numéro de la macro", "Macro number"), 0)
                            .range(usermacro::FIRST as f64, usermacro::LAST as f64)
                            .width(110.0),
                    )
                });
                ui.end_row();
                ui.label(t!("Titre", "Title"));
                ui.add_enabled(
                    !run,
                    egui::TextEdit::singleline(&mut d.m.title)
                        .font(FontId::proportional(16.0))
                        .min_size(vec2(0.0, 36.0))
                        .desired_width(320.0),
                );
                ui.end_row();
            });
        let h = (ui.available_height() - 110.0).max(140.0);
        egui::Frame::none()
            .fill(FIELD)
            .stroke(Stroke::new(1.0_f32, LINE))
            .inner_margin(6.0)
            .show(ui, |ui| {
                ui.add_enabled_ui(!run, |ui| {
                    ui.add_sized(
                        vec2(ui.available_width(), h),
                        egui::TextEdit::multiline(&mut d.m.body)
                            .code_editor()
                            .font(FontId::monospace(15.0))
                            .frame(false),
                    );
                });
            });
        let dirty = saved.as_ref() != Some(&d.m);
        if let Some((bad, msg)) = &d.note {
            ui.label(RichText::new(msg).color(if *bad {
                Color32::from_rgb(255, 110, 90)
            } else {
                AMBER
            }));
        }
        ui.horizontal(|ui| {
            if tc::btn(
                ui,
                "SAVE",
                vec2(120.0, 44.0),
                if dirty { GREEN } else { CARD_HI },
                dirty && !run,
            )
            .clicked()
            {
                act = Some(Do::Save);
            }
            if tc::btn(ui, "CANCEL", vec2(120.0, 44.0), CARD_HI, dirty).clicked() {
                act = Some(Do::Cancel);
            }
            if tc::btn(
                ui,
                "DELETE",
                vec2(120.0, 44.0),
                CARD_HI,
                saved.is_some() && !run,
            )
            .clicked()
            {
                act = Some(Do::Delete);
            }
            let r = tc::btn(
                ui,
                "▶ RUN",
                vec2(120.0, 44.0),
                tc::ACCENT_BG,
                saved.is_some() && !dirty && !run,
            );
            if r.on_disabled_hover_text(t!("Enregistrer d'abord (SAVE)", "Save it first (SAVE)"))
                .clicked()
            {
                act = Some(Do::Run);
            }
        });
        match act {
            Some(Do::Save) => match self.save_user_macro() {
                Ok(n) => {
                    // what the controller cannot run: noted, the macro is kept
                    let lines = usermacro::lines(&self.umacros[&n].body);
                    let p = Translator::new(self.caps.clone()).check(&lines);
                    let note = p.first().map(|p| {
                        (
                            false,
                            t!(
                                "⚠ ligne {} : {} (refusé à l'exécution sur ce contrôleur)",
                                "⚠ line {}: {} (refused when run on this controller)",
                                p.line + 1,
                                p.reason
                            ),
                        )
                    });
                    if let Some(d) = self.udraft.as_mut() {
                        d.note = note;
                    }
                    self.log(t!("[Macro M{n} enregistrée]", "[Macro M{n} saved]"));
                }
                Err(e) => {
                    if let Some(d) = self.udraft.as_mut() {
                        d.note = Some((true, e));
                    }
                }
            },
            Some(Do::Cancel) => {
                self.udraft = None;
                if saved.is_none() {
                    self.macro_sel = MacroSel::Edit("m6");
                }
            }
            Some(Do::Delete) => {
                self.confirm = Some(Confirm { title: t!("Supprimer M{n}", "Delete M{n}"), text: t!("La macro M{n} sera supprimée.\nLes programmes qui l'appellent seront bloqués.", "Macro M{n} will be deleted.\nPrograms calling it will be blocked."), action: ConfirmAct::DeleteMacro(n) });
            }
            Some(Do::Run) => {
                if let Some(m) = saved {
                    let mut text = t!(
                        "Lancer la macro M{} {} :\n\n",
                        "Run macro M{} {}:\n\n",
                        m.num,
                        m.title
                    );
                    for l in usermacro::lines(&m.body).iter().take(14) {
                        text += &format!("  {l}\n");
                    }
                    if usermacro::moves_axes(&m.body) {
                        text += &t!(
                            "\n⚠ La macro déplace les axes : zone dégagée, porte fermée.",
                            "\n⚠ The macro moves the axes: area clear, door closed."
                        );
                    }
                    self.confirm = Some(Confirm {
                        title: format!("M{}", m.num),
                        text,
                        action: ConfirmAct::RunMacro(m.num),
                    });
                }
            }
            None => {}
        }
    }

    /// MACHINE > CALIBRATION: steps per mm of each motor (axes with 1 or 2 motors) and
    /// 3-point X/Y squaring, like the gSender wizard.
    fn screen_calibration(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let free = self.can_move() && self.st.state == "Idle";
        let can_write = self.connected()
            && !self.streaming
            && matches!(self.st.state.as_str(), "Idle" | "Alarm");
        let letters: Vec<char> = self.caps.axis_letters.chars().collect();
        let mut uniq: Vec<char> = Vec::new();
        for c in &letters {
            if !uniq.contains(c) {
                uniq.push(*c);
            }
        }
        let doubled: Vec<char> = uniq
            .iter()
            .copied()
            .filter(|c| letters.iter().filter(|x| *x == c).count() > 1)
            .collect();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            // ---------------- 1) steps per mm
            tc::section(ui, &t!("1) PAS PAR MM (STEPS/MM)", "1) STEPS PER MM"));
            ui.label(RichText::new(t!(
                "Marque la position de l'outil (crayon, ruban), MOVE avance de la distance demandée, mesure la distance réellement parcourue avec une règle ou un pied à coulisse. Axe à 2 moteurs : mesure de chaque côté, chaque moteur a sa valeur.",
                "Mark the tool position (pen, tape), MOVE travels the requested distance, measure the real distance with a ruler or calipers. Dual-motor axis: measure on each side, each motor gets its own value."
            )).color(DIM));
            let c = &mut self.calib;
            ui.horizontal(|ui| {
                ui.label(t!("Axe", "Axis"));
                for l in &uniq {
                    let lab = if doubled.contains(l) { format!("{l} ×2") } else { l.to_string() };
                    tc::choice(ui, &mut c.axis, *l, &lab, vec2(70.0, 40.0));
                }
                ui.add_space(12.0);
                ui.label(t!("Distance", "Distance"));
                tc::num_field(ui, &mut c.dist, &NumSpec::new(t!("Distance demandée", "Requested distance"), 2).suffix("mm").range(1.0, 2000.0).width(110.0));
                ui.label(t!("Avance", "Feed"));
                tc::num_field(ui, &mut c.feed, &NumSpec::new(t!("Avance", "Feed"), 0).suffix("mm/min").range(10.0, 10000.0).width(130.0));
            });
            let (ax, d, f) = (c.axis, c.dist, c.feed);
            ui.horizontal(|ui| {
                for (lab, sign) in [(format!("MOVE {ax}+{}", fmt_param(d)), 1.0), (format!("MOVE {ax}−{}", fmt_param(d)), -1.0)] {
                    if tc::btn(ui, &lab, vec2(170.0, 44.0), tc::ACCENT_BG, free).on_hover_text(t!("Déplacement relatif (G91 G1), puis retour en G90", "Relative move (G91 G1), then back to G90")).clicked() {
                        a.ui.push(UiAct::Mm(format!("G91G1{ax}{}F{}", fmt_param(sign * d), fmt_param(f))));
                        a.ui.push(UiAct::Mm("G90".into()));
                    }
                }
            });
            egui::Grid::new("calib-steps").striped(true).num_columns(5).spacing([14.0, 8.0]).show(ui, |ui| {
                for t in [t!("Moteur", "Motor"), t!("Mesuré", "Measured"), t!("Actuel", "Current"), t!("Nouveau", "New"), String::new()] {
                    ui.label(head(&t));
                }
                ui.end_row();
                for (k, l) in letters.iter().enumerate() {
                    if *l != ax {
                        continue;
                    }
                    let id = 100 + k as u32;
                    let yaml_path = (self.caps.settings == crate::core::SettingsStyle::Yaml).then(|| format!("axes/{}/steps_per_mm", ax.to_ascii_lowercase()));
                    ui.label(RichText::new(format!("{}  (${id})", axis_name(&self.caps.axis_letters, k))).strong());
                    tc::num_field(ui, &mut self.calib.measured[k], &NumSpec::new(t!("Distance mesurée", "Measured distance"), 3).suffix("mm").range(0.001, 5000.0).width(120.0));
                    let old = self.grbl.get(&id).copied();
                    ui.monospace(old.map_or("—".into(), fmt_param));
                    // safeguard: a measurement more than 20 % off the commanded distance is surely a typo
                    let m = self.calib.measured[k];
                    let plausible = m > d * 0.8 && m < d * 1.25;
                    let new = old.and_then(|o| calib::steps_per_mm(o, d, m)).filter(|_| plausible);
                    if !plausible {
                        ui.label(RichText::new(t!("mesure à plus de 20 % de {} mm ?", "measurement more than 20 % from {} mm?", fmt_param(d))).color(AMBER));
                        ui.label("");
                        ui.end_row();
                        continue;
                    }
                    ui.monospace(RichText::new(new.map_or("—".into(), |n| format!("{n:.3}"))).color(CYAN));
                    let changed = matches!((old, new), (Some(o), Some(n)) if (o - n).abs() > 0.0005);
                    let label = format!("APPLY ${id}");
                    let hover = t!("Écrire la nouvelle valeur dans la carte GRBL", "Write the new value to the GRBL board");
                    if tc::btn(ui, &label, vec2(140.0, 40.0), if changed { AMBER } else { CARD_HI }, can_write && changed).on_hover_text(hover).clicked() {
                        if let Some(n) = new {
                            if let Some(p) = &yaml_path {
                                a.cmds.push(Cmd::Line(crate::core::yaml::set_command(p, &format!("{n:.3}"))));
                                a.cmds.push(Cmd::YamlRead);
                            } else {
                                a.cmds.push(Cmd::Line(format!("${id}={n:.3}")));
                                a.cmds.push(Cmd::Hidden("$$".into()));
                            }
                            self.calib.measured[k] = d;
                        }
                    }
                    ui.end_row();
                }
            });
            ui.label(RichText::new(t!("Refais la mesure après APPLY : la nouvelle valeur doit donner la distance demandée.", "Measure again after APPLY: the new value should give the requested distance.")).color(DIM));

            // ---------------- 2) squaring
            ui.add_space(14.0);
            tc::section(ui, &t!("2) ÉQUERRAGE X / Y (SQUARING)", "2) X / Y SQUARING"));
            ui.label(RichText::new(t!(
                "Marque P1 sous l'outil, va à P2 (X+D) et marque, va à P3 (Y+D) et marque. Mesure P1–P2, P2–P3 et la diagonale P1–P3 : le logiciel calcule l'erreur d'équerre.",
                "Mark P1 under the tool, go to P2 (X+D) and mark, go to P3 (Y+D) and mark. Measure P1–P2, P2–P3 and the diagonal P1–P3: the software computes the squareness error."
            )).color(DIM));
            let c = &mut self.calib;
            ui.horizontal(|ui| {
                ui.label("D");
                tc::num_field(ui, &mut c.sq_d, &NumSpec::new(t!("Côté D", "Side D"), 1).suffix("mm").range(10.0, 2000.0).width(110.0));
                ui.label(t!("Largeur du portique", "Gantry width"));
                tc::num_field(ui, &mut c.sq_w, &NumSpec::new(t!("Distance entre les 2 côtés du portique", "Distance between the 2 gantry sides"), 0).suffix("mm").range(10.0, 5000.0).width(110.0));
                if tc::btn(ui, &t!("MESURES = IDÉAL", "RESET VALUES"), vec2(170.0, 40.0), CARD_HI, true).clicked() {
                    c.sq = [c.sq_d, c.sq_d, c.sq_d * std::f64::consts::SQRT_2];
                }
            });
            let d = c.sq_d;
            ui.horizontal(|ui| {
                for (lab, cmd) in [
                    (t!("GO P2 (X+D)", "GO P2 (X+D)"), format!("G91G0X{}", fmt_param(d))),
                    (t!("GO P3 (Y+D)", "GO P3 (Y+D)"), format!("G91G0Y{}", fmt_param(d))),
                    (t!("GO P1 (retour)", "GO P1 (back)"), format!("G91G0X{}Y{}", fmt_param(-d), fmt_param(-d))),
                ] {
                    if tc::btn(ui, &lab, vec2(170.0, 44.0), tc::ACCENT_BG, free).on_hover_text(t!("Rapide relatif en X/Y à la hauteur actuelle : lève Z avant si besoin", "Relative rapid in X/Y at the current height: raise Z first if needed")).clicked() {
                        a.ui.push(UiAct::Mm(cmd));
                        a.ui.push(UiAct::Mm("G90".into()));
                    }
                }
            });
            egui::Grid::new("calib-sq").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                for (i, lab) in ["P1 – P2".to_string(), "P2 – P3".to_string(), t!("P1 – P3 (diagonale)", "P1 – P3 (diagonal)")].into_iter().enumerate() {
                    ui.label(&lab);
                    tc::num_field(ui, &mut c.sq[i], &NumSpec::new(lab, 3).suffix("mm").range(1.0, 5000.0).width(130.0));
                    ui.end_row();
                }
            });
            match calib::square(c.sq[0], c.sq[1], c.sq[2], c.sq_w) {
                None => {
                    ui.label(RichText::new(t!("Mesures impossibles : vérifie les 3 distances.", "Impossible measurements: check the 3 distances.")).color(theme::ETAT_ALARME));
                }
                Some(r) => {
                    let ok = r.offset.abs() < 0.1;
                    let col = if ok { theme::ETAT_RUN } else { AMBER };
                    ui.label(RichText::new(t!("Angle en P2 : {:.3}°  ·  erreur d'équerre : {:+.3}°", "Angle at P2: {:.3}°  ·  squareness error: {:+.3}°", r.angle, r.skew)).size(17.0).strong().color(col));
                    ui.label(RichText::new(t!("Sur {} mm de Y : {:+.2} mm d'écart  ·  sur la largeur du portique ({} mm) : {:+.2} mm", "Over {} mm of Y: {:+.2} mm off  ·  over the gantry width ({} mm): {:+.2} mm", fmt_param(c.sq[1]), r.over_d, fmt_param(c.sq_w), r.offset)).color(TEXT));
                    let tip = if ok {
                        t!("Équerre correcte (moins de 0,1 mm sur la largeur du portique).", "Square (less than 0.1 mm over the gantry width).")
                    } else if doubled.contains(&'Y') {
                        let side = if r.skew > 0.0 { t!("droit (X+)", "right (X+)") } else { t!("gauche (X−)", "left (X−)") };
                        t!(
                            "Y à 2 moteurs : le côté {side} du portique est en avance de {:.2} mm en Y. Machine éteinte, recule ce côté de {:.2} mm (ou, avec un homing qui équerre, déplace la fin de course Y de ce côté de {:.2} mm), puis refais la mesure.",
                            "Dual-motor Y: the {side} side of the gantry is {:.2} mm ahead in Y. With the machine off, move that side back {:.2} mm (or, with squaring homing, move that side's Y limit switch {:.2} mm), then measure again.",
                            r.offset.abs(),
                            r.offset.abs(),
                            r.offset.abs()
                        )
                    } else if doubled.contains(&'X') {
                        t!(
                            "X à 2 moteurs : décale un côté de X de {:.2} mm (fin de course ou mécanique), puis refais la mesure.",
                            "Dual-motor X: shift one X side by {:.2} mm (limit switch or mechanics), then measure again.",
                            r.offset.abs()
                        )
                    } else {
                        t!(
                            "Axes à 1 moteur : corrige mécaniquement (desserre et tourne le rail ou le portique) de {:.2} mm sur la largeur, puis refais la mesure.",
                            "Single-motor axes: correct mechanically (loosen and turn the rail or gantry) by {:.2} mm over the width, then measure again.",
                            r.offset.abs()
                        )
                    };
                    ui.label(RichText::new(tip).color(DIM));
                }
            }
        });
    }

    /// Progress of a report being sent: steps in the window, then the issue link.
    fn poll_report(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.report.rx else { return };
        let mut done = None;
        loop {
            match rx.try_recv() {
                Ok(report::Progress::Step(s)) => self.report.step = s,
                Ok(report::Progress::Done(r)) => {
                    done = Some(r);
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    done = Some(Err("gh: interrupted".into()));
                    break;
                }
            }
        }
        let Some(res) = done else {
            ctx.request_repaint_after(Duration::from_millis(150));
            return;
        };
        self.report.rx = None;
        self.report.step.clear();
        match res {
            Ok(sent) => {
                self.log(t!(
                    "[Envoyé sur GitHub : {}]",
                    "[Sent to GitHub: {}]",
                    sent.url
                ));
                if !sent.missing.is_empty() {
                    // no write access to the repository: files are dropped into the issue by hand
                    let names: Vec<String> = sent
                        .missing
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect();
                    self.log(t!(
                        "[Fichiers à glisser dans le ticket : {}]",
                        "[Files to drop into the issue: {}]",
                        names.join(", ")
                    ));
                    let _ = report::open_in_browser(&sent.url);
                }
                let text = if sent.missing.is_empty() {
                    t!("✅ Rapport envoyé : {}", "✅ Report sent: {}", sent.url)
                } else {
                    t!(
                        "✅ Rapport envoyé : {} — glisse les fichiers joints dans le ticket ouvert",
                        "✅ Report sent: {} — drop the attached files into the opened issue",
                        sent.url
                    )
                };
                self.report_note = Some(ReportNote {
                    text,
                    url: sent.url.clone(),
                });
                self.report.open = false;
                self.report.done = Some(Ok((sent.url, sent.missing)));
                self.report.title.clear();
                self.report.text.clear();
                self.report.steps.clear();
                self.report.expected.clear();
                self.report.why.clear();
                self.report.files.clear();
            }
            // GitHub CLI not installed (or web version): the pre-filled form in the browser
            Err(e) if e == report::GH_MISSING => {
                self.log(t!(
                    "[gh absent : formulaire GitHub ouvert dans le navigateur]",
                    "[gh not installed: GitHub form opened in the browser]"
                ));
                self.browser_form(ctx);
            }
            // gh not logged in, no network to the API...: same fallback, the reason in the console
            Err(e) => {
                self.log(t!(
                    "[Envoi direct impossible ({e}) : formulaire GitHub ouvert dans le navigateur]",
                    "[Direct send failed ({e}): GitHub form opened in the browser]"
                ));
                self.browser_form(ctx);
            }
        }
    }

    /// BROWSER FORM: the whole report goes to the clipboard, then the pre-filled GitHub
    /// form opens in the default browser (files are dropped there by hand).
    fn browser_form(&mut self, ctx: &egui::Context) {
        let r = self.build_report();
        ctx.copy_text(r.clipboard_text());
        let url = r.form_url();
        match report::open_in_browser(&url) {
            Ok(()) => {
                // empty address = form opened in the browser (no issue created yet)
                let text = if r.files.is_empty() {
                    t!("Formulaire GitHub ouvert dans le navigateur : vérifie et clique « Create » (rapport aussi copié, Ctrl+V)", "GitHub form opened in the browser: check it and click “Create” (report also copied, Ctrl+V)")
                } else {
                    t!("Formulaire GitHub ouvert dans le navigateur : glisse les fichiers joints, puis « Create »", "GitHub form opened in the browser: drop the attached files, then “Create”")
                };
                self.report_note = Some(ReportNote {
                    text,
                    url: String::new(),
                });
                self.report.open = false;
                self.report.done = Some(Ok((String::new(), r.files.clone())));
            }
            Err(e) => {
                self.log(t!(
                    "[Navigateur introuvable ({e})]",
                    "[No browser found ({e})]"
                ));
                self.report.done = Some(Err(t!(
                    "navigateur introuvable ({e}). Le rapport est copié : colle-le dans un nouveau ticket sur {}",
                    "no browser found ({e}). The report is copied: paste it into a new issue on {}",
                    format!("{}/issues/new/choose", report::REPO)
                )));
            }
        }
    }

    fn start_update_check(&mut self) {
        if self.upd.checking.is_some() {
            return;
        }
        if cfg!(target_arch = "wasm32") {
            self.upd.started = true;
            self.upd.status = t!(
                "Version web : pas de mise à jour à installer.",
                "Web version: no update to install."
            );
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(update::check());
        });
        self.upd.checking = Some(rx);
        self.upd.started = true;
        self.upd.status = t!("Recherche d'une mise à jour…", "Checking for updates…");
    }

    fn start_update_install(&mut self) {
        let Some(l) = self.upd.available().cloned() else {
            return;
        };
        if cfg!(target_arch = "wasm32") {
            return;
        }
        if self.working() {
            return self.say_working();
        }
        if self.connected() {
            self.send(Cmd::Disconnect);
        }
        self.upd.edit_lost = self.edit.dirty;
        let (tx, rx) = std::sync::mpsc::channel();
        let job = l.clone();
        std::thread::spawn(move || {
            let r = update::install(&job, &tx);
            let _ = tx.send(update::Progress::Done(r));
        });
        self.upd.installing = Some(rx);
        self.upd.failed = None;
        self.upd.step = Some((t!("Préparation…", "Preparing…"), None));
        self.upd.status = t!(
            "Téléchargement et installation de {}…",
            "Downloading and installing {}…",
            l.version
        );
        self.log(format!("[{}]", self.upd.status));
    }

    /// Update check at start-up (once), then the replies of the check / install threads.
    fn poll_update(&mut self, ctx: &egui::Context) {
        if !self.upd.started {
            self.start_update_check();
        }
        if let Some(rx) = &self.upd.checking {
            match rx.try_recv() {
                Ok(r) => {
                    self.upd.checking = None;
                    match r {
                        Ok(l) => {
                            self.upd.status = if update::newer(update::VERSION, &l.version) {
                                t!(
                                    "Nouvelle version {} disponible.",
                                    "New version {} available.",
                                    l.version
                                )
                            } else {
                                t!(
                                    "À jour (version {}).",
                                    "Up to date (version {}).",
                                    update::VERSION
                                )
                            };
                            if update::newer(update::VERSION, &l.version) {
                                self.log(format!("[{}]", self.upd.status));
                            }
                            // first start of this version: its release notes, once (#50)
                            if l.version == update::VERSION
                                && self.settings.seen_version != update::VERSION
                            {
                                self.settings.seen_version = update::VERSION.to_string();
                                self.save_settings();
                                self.whats_new =
                                    Some(l.notes.clone()).filter(|n| !n.trim().is_empty());
                            }
                            self.upd.latest = Some(l);
                        }
                        Err(e) => {
                            self.upd.status =
                                t!("Vérification impossible : {e}", "Check failed: {e}");
                            // in the console too, with what to do (it was silent, #50)
                            let help = update::failure_help(&e);
                            self.log(format!(
                                "[{}] {}",
                                self.upd.status,
                                help.lines().next().unwrap_or("")
                            ));
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(300))
                }
                Err(_) => self.upd.checking = None,
            }
        }
        let mut done = None;
        if let Some(rx) = &self.upd.installing {
            loop {
                match rx.try_recv() {
                    Ok(update::Progress::Step { text, frac }) => self.upd.step = Some((text, frac)),
                    Ok(update::Progress::Done(r)) => {
                        done = Some(r);
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint_after(Duration::from_millis(250));
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        done = Some(Err("update thread stopped".into()));
                        break;
                    }
                }
            }
        }
        match done {
            // connected again, or a program written, during the download
            Some(Ok(_)) if self.working() || self.edit.dirty && !self.upd.edit_lost => {
                (self.upd.installing, self.upd.step) = (None, None);
                self.upd.status = t!(
                    "Mise à jour installée : enregistre ton travail, puis ferme et relance VANADIUM.",
                    "Update installed: save your work, then close and start VANADIUM again."
                );
                self.show_refusal(self.upd.status.clone());
            }
            Some(Ok(exe)) => {
                self.upd.step = Some((
                    t!("✅ Installé : redémarrage…", "✅ Installed: restarting…"),
                    Some(1.0),
                ));
                // settings and shop data (counters, tool wear, history) saved, new program
                // started, this one quits
                let _ = config::save(&self.settings, &self.tools);
                self.shop_dirty = true;
                self.shop_tick();
                match update::restart(&exe) {
                    Ok(()) => std::process::exit(0),
                    Err(e) => {
                        self.upd.installing = None;
                        self.upd.step = None;
                        let e = t!(
                            "Installé, mais redémarrage impossible ({e}) : relance le programme.",
                            "Installed, but restart failed ({e}): start the program again."
                        );
                        self.upd.status = e.clone();
                        self.upd.failed = Some(e);
                    }
                }
            }
            Some(Err(e)) => {
                self.upd.installing = None;
                self.upd.step = None;
                self.upd.status = t!("Mise à jour impossible : {e}", "Update failed: {e}");
                self.log(format!("[{}]", self.upd.status));
                self.upd.failed = Some(format!("{e}\n\n{}", update::failure_help(&e)));
            }
            None => {}
        }
    }

    /// UPDATE window: steps and progress bar, then the failure with what to do.
    fn update_window(&mut self, ctx: &egui::Context) {
        if self.upd.installing.is_none() && self.upd.failed.is_none() {
            return;
        }
        let mut ok = false;
        egui::Window::new(
            RichText::new(t!("MISE À JOUR", "UPDATE"))
                .size(18.0)
                .strong(),
        )
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_width(520.0);
            if let Some(f) = &self.upd.failed {
                ui.label(
                    RichText::new(t!("❌ Échec de la mise à jour", "❌ Update failed"))
                        .size(18.0)
                        .strong()
                        .color(theme::ETAT_ALARME),
                );
                ui.add_space(6.0);
                ui.label(RichText::new(f).color(TEXT));
                ui.add_space(10.0);
                ok = tc::btn(ui, "OK", vec2(120.0, 50.0), CARD_HI, true).clicked();
            } else if let Some((text, frac)) = &self.upd.step {
                ui.label(RichText::new(text).size(16.0).color(TEXT));
                ui.add_space(6.0);
                let bar = egui::ProgressBar::new(frac.unwrap_or(0.0)).desired_width(500.0);
                ui.add(if frac.is_some() {
                    bar.show_percentage()
                } else {
                    bar.animate(true)
                });
            }
        });
        if ok || self.dlg_key(Dlg::Update).is_some() {
            self.upd.failed = None;
        }
    }

    /// PORT SÉRIE window (Linux): the port was refused; AUTORISER asks the password once,
    /// then connects again.
    fn port_access_window(&mut self, ctx: &egui::Context) {
        let Some(pa) = &mut self.port_access else {
            return;
        };
        if let Some(rx) = &pa.asking {
            match rx.try_recv() {
                Ok(r) => {
                    pa.asking = None;
                    match r {
                        Ok(()) => {
                            self.port_access = None;
                            self.port_granted = true;
                            self.log(tr("[Port série autorisé : reconnexion]"));
                            self.connect(ctx);
                            return;
                        }
                        Err(e) => pa.failed = Some(e),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(250))
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    pa.asking = None;
                    pa.failed = Some("?".into());
                }
            }
        }
        let granted = self.port_granted;
        let (mut allow, mut close) = match (self.dlg_key, &pa.asking) {
            // Enter = AUTORISER (OK once granted), Escape = ANNULER / OK
            (Some((Dlg::Port, k)), None) => (k && !granted, !k || granted),
            _ => (false, false),
        };
        egui::Window::new(
            RichText::new(t!("PORT SÉRIE", "SERIAL PORT"))
                .size(18.0)
                .strong(),
        )
        .id(egui::Id::new("port-access"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(
                RichText::new(t!(
                    "🔒 Linux refuse l'accès à {}",
                    "🔒 Linux denies access to {}",
                    pa.port
                ))
                .size(18.0)
                .strong()
                .color(theme::ETAT_ALARME),
            );
            ui.add_space(6.0);
            let text = if granted {
                t!(
                    "L'autorisation est faite, mais Linux refuse encore ce port. \
                     Ferme ta session et rouvre-la (ou redémarre l'ordinateur), puis CONNECT.",
                    "Access was granted, but Linux still denies this port. \
                     Log out and back in (or restart the computer), then CONNECT."
                )
            } else {
                t!(
                    "Sous Linux, les ports série sont réservés au groupe « dialout ». \
                     AUTORISER demande ton mot de passe une seule fois : tu es ajouté au groupe \
                     et une règle udev ouvre les ports USB tout de suite. \
                     Vanadium se reconnecte ensuite.",
                    "On Linux, serial ports belong to the \"dialout\" group. \
                     AUTHORIZE asks your password once: you are added to the group \
                     and a udev rule opens the USB ports right away. \
                     Vanadium then connects again."
                )
            };
            ui.label(RichText::new(text).color(TEXT));
            if let Some(e) = &pa.failed {
                ui.add_space(6.0);
                ui.label(RichText::new(t!("Échec : {e}", "Failed: {e}")).color(theme::ETAT_ALARME));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if pa.asking.is_some() {
                    ui.spinner();
                    ui.label(
                        RichText::new(t!("Mot de passe demandé…", "Password asked…")).color(TEXT),
                    );
                } else {
                    if !granted {
                        allow |= tc::btn(
                            ui,
                            &t!("AUTORISER", "AUTHORIZE"),
                            vec2(160.0, 50.0),
                            CARD_HI,
                            true,
                        )
                        .clicked();
                    }
                    close |= tc::btn(
                        ui,
                        &if granted {
                            "OK".into()
                        } else {
                            t!("ANNULER", "CANCEL")
                        },
                        vec2(120.0, 50.0),
                        CARD_HI,
                        true,
                    )
                    .clicked();
                }
            });
        });
        if allow {
            let (tx, rx) = std::sync::mpsc::channel();
            let port = pa.port.clone();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::port_access::grant(&port));
                ctx2.request_repaint();
            });
            pa.failed = None;
            pa.asking = Some(rx);
        }
        if close {
            self.port_access = None;
        }
    }

    /// #40: the type of machine was never chosen: asked once connected (LATER: mill
    /// interface, asked again at the next start).
    fn ask_machine(&self) -> bool {
        self.settings.machine.is_none()
            && !self.machine_later
            && self.connected()
            && self.grbl_ready
            && !self.streaming
            && self.routine.is_none()
    }

    /// What tells this board from the others: USB serial number, network address, simulator.
    fn machine_id(&self) -> Option<String> {
        match self.port.as_str() {
            TCP_PORT => Some(format!("tcp {}", self.settings.tcp_addr.trim())),
            p if p == SIM_PORT
                || p == SIM_HAL_PORT
                || p == MACH3_SIM
                || link::SIM_FAMILY.iter().any(|(n, _)| *n == p) =>
            {
                Some(format!("sim {p}"))
            }
            p => link::usb_id(p),
        }
    }

    /// Which machine is it (#40)? The firmware or the text in the board wins, then the
    /// board seen before; otherwise the question is asked.
    /// shortcut: a board with no serial number that refuses `$I=` is asked at each
    /// connection; keep the answer per port name if someone has one.
    fn identify_machine(&mut self) {
        self.machine_later = false;
        let text = config::MachineType::from_board(&self.caps.build);
        let known = self
            .machine_id()
            .and_then(|id| self.machines.get(&id).copied());
        let lathe = self.caps.lathe.then_some(config::MachineType::Lathe);
        match lathe.or(text).or(known) {
            Some(m) => {
                if let Some(old) = known.filter(|k| *k != m) {
                    self.log(t!(
                        "[Type de machine : {} selon la carte, {} la dernière fois : la carte gagne]",
                        "[Machine type: {} from the board, {} last time: the board wins]",
                        m.name(),
                        old.name()
                    ));
                }
                // the text is written again after a reflash
                self.set_machine(m, false);
            }
            // text of the owner, never replaced without asking: the type of the settings
            None if !self.caps.build.is_empty() => {}
            None => self.settings.machine = None,
        }
    }

    /// Type of the connected machine: interface, list of the boards, text in the board
    /// (`replace`: even over a text that is not ours).
    fn set_machine(&mut self, m: config::MachineType, replace: bool) {
        self.settings.machine = Some(m);
        self.follow_lathe();
        if !self.connected() {
            return;
        }
        self.send_opts();
        if let Some(id) = self.machine_id() {
            if self.machines.insert(id, m) != Some(m) && !cfg!(test) && !self.dry {
                let dir = crate::shop::data_dir(&self.settings.data_dir);
                if let Err(e) = config::save_machines(&dir, &self.machines) {
                    self.log(format!("[machines.txt : {e}]"));
                }
            }
        }
        let text = m.board_text();
        let ours = self.caps.build.is_empty()
            || config::MachineType::from_board(&self.caps.build).is_some();
        if self.caps.build != text && !self.caps.lathe && (ours || replace) {
            let key = match self.caps.firmware {
                crate::core::Firmware::FluidNc | crate::core::Firmware::GrblEsp32 => {
                    "$Firmware/Build"
                }
                _ => "$I",
            };
            self.send(Cmd::Line(format!("{key}={text}")));
            self.caps.build = text;
        }
    }

    /// SETTING: text present in the board, and whether it is the owner's.
    fn board_text_line(&self) -> Option<(String, bool)> {
        let b = &self.caps.build;
        if !self.connected() || b.is_empty() {
            return None;
        }
        Some(if config::MachineType::from_board(b).is_some() {
            (
                t!("Écrit dans la carte : {b}", "Written in the board: {b}"),
                false,
            )
        } else {
            (
                t!(
                    "La carte contient déjà ton texte « {b} » : le type n'y est pas écrit.",
                    "The board already holds your text \"{b}\": the type is not written in it."
                ),
                true,
            )
        })
    }

    /// Tests and screenshots: the simulator is a known mill, the question is not asked.
    fn know_mill(&mut self) {
        if let Some(id) = self.machine_id() {
            self.machines.insert(id, config::MachineType::Mill);
        }
    }

    /// Buttons of the machine type (question and SETTING).
    fn machine_buttons(ui: &mut egui::Ui, cur: &mut Option<config::MachineType>, size: Vec2) {
        use config::MachineType::{Lathe, Mill, Plasma};
        ui.horizontal(|ui| {
            tc::choice(ui, cur, Some(Mill), &t!("FRAISEUSE", "MILL"), size);
            tc::choice(ui, cur, Some(Plasma), "PLASMA", size);
            tc::choice(ui, cur, Some(Lathe), &t!("TOUR", "LATHE"), size);
        });
    }

    fn machine_window(&mut self, ctx: &egui::Context) {
        if !matches!(self.top_dialog(), Some((Dlg::Machine, _))) {
            return;
        }
        // Escape = LATER; Enter chooses nothing
        let mut later = self.dlg_key(Dlg::Machine) == Some(false);
        egui::Window::new(
            RichText::new(t!("TYPE DE MACHINE", "MACHINE TYPE"))
                .size(18.0)
                .strong(),
        )
        .id(egui::Id::new("machine-type"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(
                RichText::new(t!(
                    "Quelle machine est branchée ?",
                    "Which machine is connected?"
                ))
                .size(18.0)
                .color(TEXT),
            );
            ui.label(
                RichText::new(t!(
                    "L'interface s'adapte. Le choix est gardé dans la carte (texte $I), pour la reconnaître partout. Modifiable dans MACHINE › SETTING.",
                    "The interface adapts. The choice is kept in the board ($I text), to know it again anywhere. Can be changed in MACHINE › SETTING."
                ))
                .color(DIM),
            );
            ui.add_space(10.0);
            let mut kind = None;
            Self::machine_buttons(ui, &mut kind, vec2(165.0, 84.0));
            if let Some(m) = kind {
                self.set_machine(m, false);
            }
            ui.add_space(10.0);
            later |= tc::btn(ui, &t!("PLUS TARD", "LATER"), vec2(150.0, 54.0), CARD_HI, true).clicked();
        });
        self.machine_later |= later;
    }

    /// Torch on in the last report (M3, or M4 of a program).
    fn torch_on(&self) -> bool {
        self.st.acc.contains(['S', 'C'])
    }

    /// WHAT'S NEW window: release notes of this version, at its first start (#50).
    fn whats_new_window(&mut self, ctx: &egui::Context) {
        let Some(notes) = &self.whats_new else { return };
        let mut ok = false;
        let max_h = (ctx.screen_rect().height() - 160.0).max(200.0);
        egui::Window::new(
            RichText::new(t!(
                "NOUVEAUTÉS DE LA {}",
                "WHAT'S NEW IN {}",
                update::VERSION
            ))
            .size(18.0)
            .strong(),
        )
        .id(egui::Id::new("whats-new"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_width(640.0_f32.min(ctx.screen_rect().width() - 60.0));
            egui::ScrollArea::vertical()
                .max_height(max_h)
                .show(ui, |ui| {
                    // Markdown of the release, simply: titles, English lines in italics (no → in the font)
                    for line in notes.lines() {
                        let l = md_links(
                            &line
                                .trim()
                                .replace("**", "")
                                .replace('`', "")
                                .replace('→', "->"),
                        );
                        if l.starts_with("Full Changelog") {
                            continue;
                        }
                        if let Some(h) = l.strip_prefix("## ").or_else(|| l.strip_prefix("# ")) {
                            ui.label(RichText::new(h).size(17.0).strong().color(TEXT));
                        } else if let Some(en) =
                            l.strip_prefix('*').and_then(|x| x.strip_suffix('*'))
                        {
                            ui.label(RichText::new(en).italics().color(DIM));
                        } else if l.is_empty() {
                            ui.add_space(4.0);
                        } else {
                            ui.label(RichText::new(l).color(TEXT));
                        }
                    }
                });
            ui.add_space(10.0);
            ok = tc::btn(ui, "OK", vec2(120.0, 50.0), CARD_HI, true).clicked();
        });
        if ok || self.dlg_key(Dlg::WhatsNew).is_some() {
            self.whats_new = None;
        }
    }

    /// REPORT window: a BUG or a feature REQUEST sent as a GitHub issue, with files.
    fn report_window(&mut self, ctx: &egui::Context, a: &mut Acts) {
        if !self.report.open {
            return;
        }
        let mut open = true;
        let sending = self.report.rx.is_some();
        let max_h = (ctx.screen_rect().height() - 60.0).max(400.0);
        egui::Window::new(RichText::new("🐞 REPORT").strong())
            .id(egui::Id::new("report-window"))
            .open(&mut open)
            .collapsible(false)
            .default_size([860.0, max_h.min(720.0)])
            .max_height(max_h)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!sending, |ui| {
                    ui.horizontal(|ui| {
                        tc::choice(ui, &mut self.report.kind, report::Kind::Bug, "BUG", vec2(150.0, 44.0));
                        tc::choice(ui, &mut self.report.kind, report::Kind::Request, "REQUEST", vec2(170.0, 44.0));
                        ui.add_space(10.0);
                        let hint = match self.report.kind {
                            report::Kind::Bug => t!("Un problème : ce qui se passe, sur quelle page, comment le refaire.", "A problem: what happens, on which page, how to reproduce it."),
                            report::Kind::Request => t!("Une idée : la fonction voulue et à quoi elle servirait.", "An idea: the feature you want and what it would be used for."),
                        };
                        ui.label(RichText::new(hint).color(DIM));
                    });
                    ui.add_space(6.0);
                    ui.label(head(&t!("TITRE", "TITLE")));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.report.title)
                            .hint_text(t!("Résumé en une ligne (sinon la 1re ligne du texte)", "One-line summary (otherwise the 1st line of the text)"))
                            .font(FontId::proportional(18.0))
                            .desired_width(f32::INFINITY)
                            .min_size(vec2(0.0, 42.0))
                            .vertical_align(egui::Align::Center),
                    );
                    ui.add_space(6.0);
                    // the fields of the GitHub form of this kind (.github/ISSUE_TEMPLATE), in its order
                    let fields: Vec<(String, String, f32, &mut String)> = match self.report.kind {
                        report::Kind::Bug => vec![
                            (t!("QUE SE PASSE-T-IL ?", "WHAT HAPPENS?"), t!("Ce qui se passe, sur quelle page", "What happens, on which page"), 0.40, &mut self.report.text),
                            (t!("ÉTAPES POUR REPRODUIRE", "STEPS TO REPRODUCE"), "1. \n2. \n3. ".into(), 0.35, &mut self.report.steps),
                            (t!("RÉSULTAT ATTENDU", "EXPECTED RESULT"), t!("Ce qui devrait se passer", "What should happen"), 0.25, &mut self.report.expected),
                        ],
                        report::Kind::Request => vec![
                            (t!("QUELLE FONCTION VOUDRAIS-TU ?", "WHAT WOULD YOU LIKE?"), t!("La fonction voulue", "The feature you want"), 0.6, &mut self.report.text),
                            (t!("POURQUOI, DANS QUEL CAS ?", "WHY / IN WHICH CASE?"), t!("À quoi elle servirait, dans quelle situation", "What it would be used for, in which situation"), 0.4, &mut self.report.why),
                        ],
                    };
                    // the text areas share about half of the window, each scrolls past its share
                    let total_h = (max_h * 0.42).clamp(240.0, 460.0);
                    for (k, (label, hint, share, v)) in fields.into_iter().enumerate() {
                        ui.label(head(&label));
                        let h = (total_h * share).max(60.0);
                        egui::ScrollArea::vertical().id_salt(("report-field", k)).max_height(h).show(ui, |ui| {
                            ui.add_sized(vec2(ui.available_width(), h), egui::TextEdit::multiline(v).hint_text(hint).font(FontId::proportional(17.0)).desired_width(f32::INFINITY));
                        });
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(head(&t!("FICHIERS", "FILES")));
                        if tc::btn(ui, &t!("+ AJOUTER", "+ ADD FILES"), vec2(150.0, 40.0), CARD_HI, true)
                            .on_hover_text(t!("Images (captures d'écran, photos), G-code, fichiers texte… 25 Mo max chacun.", "Images (screenshots, photos), G-code, text files… 25 MB max each."))
                            .clicked()
                        {
                            a.ui.push(UiAct::OpenBrowser(BrowseFor::Attach));
                        }
                        if self.report.kind == report::Kind::Bug {
                            ui.checkbox(&mut self.report.console, t!("Joindre les 40 dernières lignes de la console", "Include the last 40 console lines"));
                        }
                    });
                    let mut remove = None;
                    egui::ScrollArea::horizontal().id_salt("report-files").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (i, p) in self.report.files.iter().enumerate() {
                                tc::card(ui, "", |ui| {
                                  ui.vertical(|ui| {
                                    ui.set_width(160.0);
                                    let (rect, _) = ui.allocate_exact_size(vec2(160.0, 100.0), Sense::hover());
                                    if report::is_image(p) {
                                        egui::Image::new(format!("file://{}", p.display())).fit_to_exact_size(rect.size()).maintain_aspect_ratio(true).rounding(4.0).paint_at(ui, rect);
                                    } else {
                                        let ext = p.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_else(|| "FILE".into());
                                        ui.painter().rect_filled(rect, 6.0, CARD_HI);
                                        ui.painter().text(rect.center(), Align2::CENTER_CENTER, ext, FontId::proportional(22.0), DIM);
                                    }
                                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                    let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                                    let col = if size > report::MAX_FILE { theme::ETAT_ALARME } else { DIM };
                                    ui.add(egui::Label::new(RichText::new(&name).size(13.0)).truncate()).on_hover_text(p.display().to_string());
                                    ui.horizontal(|ui| {
                                        let sz = if size < 1048576 { format!("{} KB", size.div_ceil(1024)) } else { format!("{:.1} MB", size as f64 / 1048576.0) };
                                        ui.label(RichText::new(sz).size(12.0).color(col));
                                        if tc::btn(ui, "REMOVE", vec2(80.0, 30.0), CARD_HI, true).clicked() {
                                            remove = Some(i);
                                        }
                                    });
                                  });
                                });
                            }
                            if self.report.files.is_empty() {
                                ui.label(RichText::new(t!("Aucun fichier.", "No files.")).color(DIM));
                            }
                        });
                    });
                    if let Some(i) = remove {
                        self.report.files.remove(i);
                    }
                });
                ui.separator();
                let fw = self.report_firmware();
                ui.label(RichText::new(t!("Ajouté automatiquement : VANADIUM NC {}, {}, {}", "Added automatically: VANADIUM NC {}, {}, {}", report::VERSION, fw, report::os_name())).size(13.0).color(DIM));
                ui.horizontal(|ui| {
                    let r = &self.report;
                    let empty = [&r.title, &r.text, &r.steps, &r.expected, &r.why].iter().all(|v| v.trim().is_empty());
                    let label = if sending { t!("ENVOI…", "SENDING…") } else { "SEND".to_string() };
                    if tc::btn(ui, &label, vec2(190.0, 54.0), GREEN, !sending && !empty)
                        .on_hover_text(t!(
                            "Crée le ticket sur GitHub avec gh (fichiers dans la branche « attachments » du dépôt).",
                            "Creates the GitHub issue with gh (files in the repository's “attachments” branch)."
                        ))
                        .clicked()
                    {
                        let r = self.build_report();
                        let (tx, rx) = std::sync::mpsc::channel();
                        if cfg!(target_arch = "wasm32") {
                            // no gh in the browser: the form opens instead
                            let _ = tx.send(report::Progress::Done(Err(report::GH_MISSING.to_string())));
                        } else {
                            std::thread::spawn(move || report::send(r, tx));
                        }
                        self.report.rx = Some(rx);
                        self.report.done = None;
                        self.report.step = t!("Envoi…", "Sending…");
                    }
                    if tc::btn(ui, "BROWSER FORM", vec2(200.0, 54.0), CARD_HI, !sending && !empty)
                        .on_hover_text(t!(
                            "Ouvre le formulaire GitHub pré-rempli dans le navigateur (sans gh) ; les fichiers s'y glissent à la main.",
                            "Opens the pre-filled GitHub form in the browser (no gh needed); files are dropped there by hand."
                        ))
                        .clicked()
                    {
                        self.browser_form(ctx);
                    }
                    if sending {
                        ui.label(RichText::new(&self.report.step).color(CYAN));
                    }
                });
                match &self.report.done {
                    Some(Ok((url, missing))) if url.is_empty() => {
                        ui.label(RichText::new(t!(
                            "Formulaire GitHub ouvert dans le navigateur : vérifie et clique « Create ». Le rapport complet est aussi copié (Ctrl+V) si un champ est vide.",
                            "GitHub form opened in the browser: check it and click “Create”. The whole report is also copied (Ctrl+V) in case a field is empty."
                        ))
                        .color(GREEN));
                        if !missing.is_empty() {
                            ui.label(RichText::new(t!("Glisse les fichiers joints dans le formulaire.", "Drop the attached files into the form.")).color(AMBER));
                        }
                    }
                    Some(Ok((url, missing))) => {
                        let url = url.clone();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t!("✅ Envoyé : {url}", "✅ Sent: {url}")).color(GREEN));
                            if tc::btn(ui, "OPEN", vec2(90.0, 36.0), CARD_HI, true).clicked() {
                                let _ = report::open_in_browser(&url);
                            }
                        });
                        if !missing.is_empty() {
                            ui.label(RichText::new(t!(
                                "Fichiers non envoyés (pas d'accès en écriture au dépôt) : glisse-les dans le ticket ouvert dans le navigateur.",
                                "Files not sent (no write access to the repository): drop them into the issue opened in the browser."
                            ))
                            .color(AMBER));
                        }
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(t!("Envoi impossible : {e}", "Send failed: {e}")).color(theme::ETAT_ALARME));
                    }
                    None => {}
                }
            });
        if !open {
            self.report.open = false;
        }
    }

    /// Everything the software keeps, for EXPORT.
    fn params_bundle(&self) -> backup::Bundle {
        let order = [
            "G54", "G55", "G56", "G57", "G58", "G59", "G59.1", "G59.2", "G59.3",
        ];
        backup::Bundle {
            version: report::VERSION.into(),
            date: crate::shop::now_local(),
            settings: Some(self.settings.to_text()),
            tools: Some(config::tools_to_text(&self.tools)),
            shop: Some(self.shop.to_text()),
            #[cfg(not(target_arch = "wasm32"))]
            machine: self.mach3_text(),
            #[cfg(target_arch = "wasm32")]
            machine: None,
            // only the macros edited in MACHINE > MACROS (the others are the defaults)
            // plus the custom macros M100-M199 (#19)
            macros: self
                .macros
                .iter()
                .filter_map(|(id, (_, saved))| saved.clone().map(|t| (id.to_string(), t)))
                .chain(
                    self.umacros
                        .values()
                        .map(|m| (usermacro::file_id(m.num), usermacro::to_file(m))),
                )
                .collect(),
            // the offsets read from the controller ($#), if it was connected
            offsets: order
                .iter()
                .filter_map(|k| {
                    self.offsets.get(*k).map(|v| {
                        (
                            k.to_string(),
                            *v,
                            self.rot_offsets.get(*k).copied().unwrap_or([0.0; 3]),
                        )
                    })
                })
                .collect(),
        }
    }

    /// Writes the parameters to `<dir>/<prefix>-<date>.vanadium`.
    fn write_params(&self, dir: &Path, prefix: &str) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let f = dir.join(format!(
            "{prefix}-{}.{}",
            crate::shop::now_local().replace([' ', ':'], "-"),
            backup::EXT
        ));
        crate::shop::atomic_write(&f, &self.params_bundle().to_text())?;
        Ok(f)
    }

    /// Applies the parts chosen in `plan`, after a copy of the current parameters in
    /// `backup_dir` (no copy, no import). Returns what was done, for the console.
    fn apply_import(&mut self, plan: &ImportPlan, backup_dir: &Path) -> Vec<String> {
        let b = &plan.bundle;
        let mut done = vec![];
        match self.write_params(backup_dir, "avant-import") {
            Ok(f) => done.push(t!(
                "copie des paramètres d'avant : {}",
                "copy of the previous parameters: {}",
                f.display()
            )),
            Err(e) => {
                return vec![t!(
                    "import annulé : copie de sauvegarde impossible ({e})",
                    "import cancelled: backup copy failed ({e})"
                )]
            }
        }
        if let (true, Some(t)) = (plan.take[0], &b.settings) {
            let old = self.settings.clone();
            let mut s = Settings::from_text(t);
            // this computer's own: port, last folder, folders that do not exist here
            s.port = old.port.clone();
            s.baud = old.baud;
            s.last_dir = old.last_dir.clone();
            // an export from before the machine types says nothing about it (#40)
            s.machine = s.machine.or(old.machine);
            // the tool really in the spindle: an old one would skip the next M6 to it
            // (« already in the spindle ») and cut with the length of the other tool
            s.current_tool = old.current_tool;
            s.atc_h = old.atc_h;
            s.atc_empty.clone_from(&old.atc_empty);
            s.atc_unknown = old.atc_unknown;
            // serial numbers (G47 P1) never go back: an old export would engrave twice
            s.serial = s.serial.max(old.serial);
            if !Path::new(&s.prog_dir).is_dir() {
                s.prog_dir = old.prog_dir.clone();
            }
            if !s.data_dir.trim().is_empty() && !Path::new(&s.data_dir).is_dir() {
                s.data_dir = old.data_dir.clone();
            }
            crate::i18n::set_english(s.english);
            self.settings = s;
            self.send_opts(); // plasma or not
            self.units_pending = true;
            done.push(t!("réglages", "settings"));
        }
        if let (true, Some(t)) = (plan.take[1], &b.tools) {
            let v = config::tools_from_text(t);
            if !v.is_empty() {
                done.push(t!(
                    "table d'outils ({} outils)",
                    "tool table ({} tools)",
                    v.len()
                ));
                self.tools = v;
            }
        }
        if plan.take[2] {
            let mut n = 0;
            let mut users = false;
            for (id, text) in &b.macros {
                if let Some(k) = usermacro::num_of_id(id) {
                    if !cfg!(test) && !self.dry {
                        if let Err(e) = config::save_macro(id, text) {
                            done.push(t!("macro {id} : {e}", "macro {id}: {e}"));
                            continue;
                        }
                    }
                    self.umacros.insert(k, usermacro::from_file(k, text));
                    users = true;
                    n += 1;
                    continue;
                }
                // only the macros this version knows
                let Some((_, entry)) = self.macros.iter_mut().find(|(k, _)| **k == id.as_str())
                else {
                    continue;
                };
                if !cfg!(test) && !self.dry {
                    if let Err(e) = config::save_macro(id, text) {
                        done.push(t!("macro {id} : {e}", "macro {id}: {e}"));
                        continue;
                    }
                }
                *entry = (text.clone(), Some(text.clone()));
                n += 1;
            }
            if users {
                self.macros_changed();
            }
            done.push(t!("{n} macro(s)", "{n} macro(s)"));
        }
        if let (true, Some(t)) = (plan.take[3], &b.shop) {
            let kv = t
                .lines()
                .filter_map(|l| l.split_once('='))
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                .collect();
            self.shop = crate::shop::Shop::from_kv(&kv);
            self.shop_dirty = true;
            done.push(t!("données d'atelier", "shop data"));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let (true, Some(t)) = (plan.take[5], &b.machine) {
            done.push(self.mach3_restore(t));
        }
        if plan.take[4] && !b.offsets.is_empty() {
            if self.offsets_writable() {
                let rot = self.caps.rotary();
                let mut n = 0;
                for (k, l, r) in &b.offsets {
                    let Some(i) = wcs_index(k).filter(|i| *i < 6 || self.caps.extra_wcs) else {
                        continue;
                    };
                    let mut line = format!("G10L2P{}X{:.4}Y{:.4}Z{:.4}", i + 1, l[0], l[1], l[2]);
                    for (j, c) in ['A', 'B', 'C'].iter().enumerate().filter(|(j, _)| rot[*j]) {
                        line += &format!("{c}{:.4}", r[j]);
                    }
                    self.send_mm(line);
                    n += 1;
                }
                self.send(Cmd::Hidden("$#".into()));
                done.push(t!(
                    "{n} décalage(s) écrit(s) dans le contrôleur",
                    "{n} work offset(s) written to the controller"
                ));
            } else {
                done.push(t!(
                    "décalages NON écrits : machine non connectée ou pas à l'arrêt",
                    "work offsets NOT written: machine not connected or not stopped"
                ));
            }
        }
        done
    }

    /// Work offsets can be written now (G10 L2): connected, idle, no program.
    fn offsets_writable(&self) -> bool {
        self.connected() && self.can_move() && !self.streaming
    }

    /// Changed work offsets are written by themselves (#64): idle, no alarm, no program,
    /// modal units known (`send_mm` needs them).
    fn wcs_auto_ok(&self) -> bool {
        self.offsets_writable()
            && self.st.state == "Idle"
            && self.alarm.is_none()
            && !self.modal.words.is_empty()
    }

    /// OFFSET page: value of row `n`, axis `id` (mm, or degrees for A B C), written now.
    fn wcs_set(&mut self, n: usize, id: usize, v: f64) {
        if id < 3 {
            self.wcs_edit[n][id] = v;
            self.wcs_dirty[n] = true;
        } else {
            self.wcs_rot_edit[n][id - 3] = v;
            self.wcs_rot_dirty[n] = true;
        }
        self.flush_wcs();
        if self.wcs_dirty[n] || self.wcs_rot_dirty[n] {
            self.log(t!(
                "[{} : pas encore écrit, il le sera dès que la machine sera connectée et à l'arrêt]",
                "[{}: not written yet, it will be once the machine is connected and idle]",
                wcs_name(n)
            ));
        }
    }

    /// Writes the changed work offset rows (G10 L2) when allowed (#64).
    fn flush_wcs(&mut self) {
        // rows the known controller does not have: dropped, never left waiting
        for n in 0..9 {
            if (self.wcs_dirty[n] || self.wcs_rot_dirty[n]) && self.wcs_missing(n) {
                self.wcs_dirty[n] = false;
                self.wcs_rot_dirty[n] = false;
                self.log_wcs_missing(n);
            }
        }
        if !self.wcs_auto_ok() {
            return;
        }
        let rot: Vec<usize> = self
            .axes()
            .iter()
            .filter(|x| x.id >= 3)
            .map(|x| x.id)
            .collect();
        let mut any = false;
        for n in 0..9 {
            if !(self.wcs_dirty[n] || self.wcs_rot_dirty[n]) || (n >= 6 && !self.caps.extra_wcs) {
                continue;
            }
            let (v, r) = (self.wcs_edit[n], self.wcs_rot_edit[n]);
            let mut l = format!("G10L2P{}X{:.4}Y{:.4}Z{:.4}", n + 1, v[0], v[1], v[2]);
            for id in &rot {
                l += &format!("{}{:.4}", LETTERS[*id], r[id - 3]);
            }
            self.send_mm(l.clone());
            self.wcs_dirty[n] = false;
            self.wcs_rot_dirty[n] = false;
            self.log(t!(
                "[{} écrit dans le contrôleur : {l}]",
                "[{} written to the controller: {l}]",
                wcs_name(n)
            ));
            any = true;
        }
        if any {
            self.send(Cmd::Hidden("$#".into()));
        }
    }

    /// Row `n` is absent on the known controller (G59.1-G59.3 without grblHAL).
    fn wcs_missing(&self, n: usize) -> bool {
        n >= 6 && self.grbl_ready && !self.caps.extra_wcs
    }

    fn log_wcs_missing(&mut self, n: usize) {
        self.log(t!(
            "[{} : repère absent sur ce contrôleur, pas écrit]",
            "[{}: work offset absent on this controller, not written]",
            wcs_name(n)
        ));
    }

    /// G10 L2 of the program just loaded: into the OFFSET page, then the controller (#64).
    fn take_prog_offsets(&mut self, clean: &[String]) {
        let active = wcs_index(&self.modal.wcs()).unwrap_or(0);
        let (l2, l20) = prog_offsets(clean, self.modal.inch(), active);
        for (i, n, v) in &l2 {
            if self.wcs_missing(*n) {
                self.log_wcs_missing(*n);
                continue;
            }
            for (j, x) in v.iter().enumerate() {
                let Some(x) = *x else { continue };
                if j < 3 {
                    self.wcs_edit[*n][j] = x;
                    self.wcs_dirty[*n] = true;
                } else {
                    self.wcs_rot_edit[*n][j - 3] = x;
                    self.wcs_rot_dirty[*n] = true;
                }
            }
            self.log(t!(
                "[Programme ligne {} : {} repris dans OFFSET]",
                "[Program line {}: {} taken into OFFSET]",
                i + 1,
                wcs_name(*n)
            ));
        }
        for i in &l20 {
            self.log(t!(
                "[Programme ligne {} : G10 L20 pas repris (dépend de la position pendant l'usinage)]",
                "[Program line {}: G10 L20 not taken (depends on the position while machining)]",
                i + 1
            ));
        }
        if l2.is_empty() {
            return;
        }
        self.flush_wcs();
        if (0..9).any(|n| self.wcs_dirty[n] || self.wcs_rot_dirty[n]) {
            self.log(t!(
                "[Origines du programme pas encore écrites : elles le seront dès que la machine sera connectée et à l'arrêt]",
                "[Program work offsets not written yet: they will be once the machine is connected and idle]"
            ));
        }
    }

    /// IMPORT window: what the file holds, a box per part, APPLY / CANCEL.
    fn import_window(&mut self, ctx: &egui::Context, a: &mut Acts) {
        let writable = self.offsets_writable();
        let Some(plan) = &mut self.import_plan else {
            return;
        };
        let key = self.dlg_key.filter(|x| x.0 == Dlg::Import).map(|x| x.1);
        let b = &plan.bundle;
        let mut open = true;
        let mut cancel = key == Some(false);
        egui::Window::new(RichText::new(t!("IMPORT DES PARAMÈTRES", "PARAMETER IMPORT")).strong())
            .id(egui::Id::new("import-window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(620.0);
                ui.label(RichText::new(plan.path.display().to_string()).monospace().color(DIM));
                ui.label(t!("Exporté par VANADIUM NC {} le {}", "Exported by VANADIUM NC {} on {}", b.version, b.date));
                ui.add_space(8.0);
                let macro_names: Vec<&str> = b.macros.iter().map(|(n, _)| n.as_str()).collect();
                let offs: Vec<&str> = b.offsets.iter().map(|(n, _, _)| n.as_str()).collect();
                let rows = [
                    (b.settings.is_some(), t!("Réglages et préférences (SETTING, palpage, clavier, axes rotatifs…)", "Settings and preferences (SETTING, probing, keyboard, rotary axes…)")),
                    (b.tools.is_some(), t!("Table d'outils", "Tool table")),
                    (!b.macros.is_empty(), t!("Macros modifiées : {}", "Edited macros: {}", if macro_names.is_empty() { "—".to_string() } else { macro_names.join(", ") })),
                    (b.shop.is_some(), t!("Données d'atelier : compteurs, usure des outils, entretien", "Shop data: counters, tool wear, maintenance")),
                    (!b.offsets.is_empty() && writable, t!("Décalages de travail {} : écrits dans le contrôleur (G10 L2)", "Work offsets {}: written to the controller (G10 L2)", if offs.is_empty() { "—".to_string() } else { offs.join(" ") })),
                    (b.machine.is_some(), t!("Machine sur carte Mach3 USB (axes, entrées, sorties)", "Machine on a Mach3 USB board (axes, inputs, outputs)")),
                ];
                for (k, (avail, label)) in rows.into_iter().enumerate() {
                    if !avail {
                        plan.take[k] = false;
                    }
                    ui.add_enabled(avail, egui::Checkbox::new(&mut plan.take[k], RichText::new(label).size(16.0)));
                }
                if !b.offsets.is_empty() && !writable {
                    ui.label(RichText::new(t!(
                        "Décalages : connecte la machine et mets-la à l'arrêt pour pouvoir les écrire.",
                        "Work offsets: connect the machine and stop it to be able to write them."
                    ))
                    .color(AMBER));
                }
                ui.add_space(6.0);
                ui.label(RichText::new(t!(
                    "Avant l'import, les paramètres actuels sont copiés dans « avant-import-….vanadium » (dossier des réglages). Le port et les dossiers propres à cet ordinateur sont gardés.",
                    "Before the import, the current parameters are copied to “avant-import-….vanadium” (settings folder). The port and this computer's own folders are kept."
                ))
                .color(DIM));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let can = plan.take.iter().any(|t| *t);
                    if tc::btn(ui, "APPLY", vec2(180.0, 50.0), GREEN, can).clicked() || (key == Some(true) && can) {
                        a.ui.push(UiAct::ApplyImport);
                    }
                    if tc::btn(ui, "CANCEL", vec2(150.0, 50.0), CARD_HI, true).clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            self.import_plan = None;
        }
    }

    fn report_firmware(&self) -> String {
        if self.connected() && !self.caps.version.is_empty() {
            self.caps.summary()
        } else {
            t!("non connecté", "not connected")
        }
    }

    fn build_report(&self) -> report::Report {
        let console = (self.report.kind == report::Kind::Bug && self.report.console).then(|| {
            let n = self.console.len();
            self.console
                .iter()
                .skip(n.saturating_sub(40))
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        });
        report::Report {
            kind: Some(self.report.kind),
            title: self.report.title.clone(),
            text: self.report.text.clone(),
            steps: self.report.steps.clone(),
            expected: self.report.expected.clone(),
            why: self.report.why.clone(),
            firmware: self.report_firmware(),
            os: report::os_name(),
            console,
            files: self.report.files.clone(),
        }
    }

    fn windows(&mut self, ctx: &egui::Context, a: &mut Acts) {
        self.notes_window(ctx, a);
        self.report_window(ctx, a);
        self.help_window(ctx);
        self.update_window(ctx);
        self.port_access_window(ctx);
        self.whats_new_window(ctx);
        self.machine_window(ctx);
        self.import_window(ctx, a);
        let mut close_browser = false;
        if let Some(b) = &mut self.browser {
            let mut open = true;
            let mut nav: Option<PathBuf> = None;
            let mut go_back = false;
            let title = match b.purpose {
                BrowseFor::Import => {
                    tr("COPY IN : copier un programme dans la machine").to_string()
                }
                BrowseFor::Export => t!(
                    "COPY OUT : {}",
                    "COPY OUT: {}",
                    b.src
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                ),
                BrowseFor::SaveAs => tr("Enregistrer sous").to_string(),
                BrowseFor::Attach => t!("REPORT : joindre un fichier", "REPORT: attach a file"),
                BrowseFor::Params => t!(
                    "IMPORT : fichier de paramètres (.vanadium)",
                    "IMPORT: parameter file (.vanadium)"
                ),
                BrowseFor::Mach3 => t!(
                    "Convertir un profil de Mach3 (.xml)",
                    "Convert a Mach3 profile (.xml)"
                ),
                BrowseFor::Machine => t!("Machine VANADIUM (.vcnc)", "VANADIUM machine (.vcnc)"),
                BrowseFor::PlanOpen => t!("Ouvrir un plan VPS (.vps)", "Open a VPS plan (.vps)"),
                BrowseFor::PlanSave => t!("Enregistrer le plan VPS", "Save the VPS plan"),
                BrowseFor::Drawing => t!(
                    "VPS : dessin à importer (.dxf, .svg)",
                    "VPS: drawing to import (.dxf, .svg)"
                ),
            };
            // normal-size title (a big title overflowed onto the content), height limited to the screen
            let max_h = (ctx.screen_rect().height() - 140.0).max(300.0);
            egui::Window::new(RichText::new(&title).strong())
                .id(egui::Id::new("file-browser"))
                .open(&mut open)
                .collapsible(false)
                .default_size([660.0, max_h.min(600.0)])
                .max_height(max_h)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(&title).size(18.0).strong().color(TEXT));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if tc::btn(ui, "⬅ BACK", vec2(110.0, 44.0), CARD_HI, !b.back.is_empty())
                            .on_hover_text(tr("Dossier précédent"))
                            .clicked()
                        {
                            go_back = true;
                        }
                        if tc::btn(
                            ui,
                            "⬆ PARENT",
                            vec2(120.0, 44.0),
                            CARD_HI,
                            b.dir.parent().is_some(),
                        )
                        .clicked()
                        {
                            if let Some(p) = b.dir.parent() {
                                nav = Some(p.to_path_buf());
                            }
                        }
                        if tc::btn(ui, "🏠 HOME", vec2(130.0, 44.0), CARD_HI, true).clicked() {
                            nav = Some(config::home());
                        }
                        let usb =
                            PathBuf::from("/media").join(std::env::var("USER").unwrap_or_default());
                        if tc::btn(ui, "USB", vec2(80.0, 44.0), CARD_HI, usb.is_dir())
                            .on_hover_text(tr("Clés USB montées dans /media"))
                            .clicked()
                        {
                            nav = Some(usb);
                        }
                    });
                    // path on its own line, wrapped if long
                    ui.add(
                        egui::Label::new(
                            RichText::new(b.dir.display().to_string())
                                .monospace()
                                .color(DIM),
                        )
                        .wrap(),
                    );
                    if b.purpose == BrowseFor::Export {
                        ui.horizontal(|ui| {
                            ui.label(tr("Copier dans ce dossier :"));
                            if let Some(src) = b.src.clone() {
                                if tc::btn(ui, "COPY HERE", vec2(150.0, 44.0), GREEN, true)
                                    .clicked()
                                {
                                    a.ui.push(UiAct::ExportHere(src, b.dir.clone()));
                                }
                            }
                        });
                    }
                    if matches!(b.purpose, BrowseFor::SaveAs | BrowseFor::PlanSave) {
                        let plan = b.purpose == BrowseFor::PlanSave;
                        ui.horizontal(|ui| {
                            ui.label(tr("Nom du fichier"));
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut b.name)
                                    .font(FontId::monospace(18.0))
                                    .min_size(vec2(0.0, 42.0))
                                    .vertical_align(egui::Align::Center)
                                    .desired_width(300.0),
                            );
                            let enter =
                                r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let name = b.name.trim().to_string();
                            let ok = !name.is_empty() && !name.contains('/');
                            if (tc::btn(ui, "SAVE HERE", vec2(180.0, 44.0), GREEN, ok).clicked()
                                || enter)
                                && ok
                            {
                                a.ui.push(if plan {
                                    let name = name.strip_suffix(".vps").unwrap_or(&name);
                                    UiAct::PlanSaveAs(b.dir.join(format!("{name}.vps")))
                                } else if name.contains('.') {
                                    UiAct::SaveAsPath(b.dir.join(name))
                                } else {
                                    UiAct::SaveAsPath(b.dir.join(format!("{name}.nc")))
                                });
                            }
                        });
                    }
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            ui.with_layout(
                                egui::Layout::top_down_justified(egui::Align::LEFT),
                                |ui| {
                                    if b.entries.is_empty() {
                                        ui.label(match b.purpose {
                                            BrowseFor::Attach => {
                                                t!("Dossier vide.", "Empty folder.")
                                            }
                                            BrowseFor::Params => t!(
                                                "Aucun dossier ni fichier .vanadium ici.",
                                                "No folder or .vanadium file here."
                                            ),
                                            BrowseFor::PlanOpen | BrowseFor::PlanSave => t!(
                                                "Aucun dossier ni plan .vps ici.",
                                                "No folder or .vps plan here."
                                            ),
                                            BrowseFor::Machine => t!(
                                                "Aucun dossier ni fichier .vcnc ici.",
                                                "No folder or .vcnc file here."
                                            ),
                                            BrowseFor::Mach3 => t!(
                                                "Aucun dossier ni fichier .xml ici.",
                                                "No folder or .xml file here."
                                            ),
                                            BrowseFor::Drawing => t!(
                                                "Aucun dossier ni fichier .dxf / .svg ici.",
                                                "No folder or .dxf / .svg file here."
                                            ),
                                            _ => tr("Aucun dossier ni fichier G-code ici.")
                                                .to_string(),
                                        });
                                    }
                                    for (name, is_dir) in &b.entries {
                                        let label = if *is_dir {
                                            format!("📁  {name}")
                                        } else {
                                            format!("📄  {name}")
                                        };
                                        let r = ui.add(egui::SelectableLabel::new(
                                            false,
                                            RichText::new(label).size(17.0),
                                        ));
                                        if r.clicked() {
                                            let p = b.dir.join(name);
                                            if *is_dir {
                                                nav = Some(p);
                                            } else {
                                                match b.purpose {
                                                    BrowseFor::Import => {
                                                        a.ui.push(UiAct::ImportFile(p))
                                                    }
                                                    BrowseFor::Export => {}
                                                    BrowseFor::SaveAs | BrowseFor::PlanSave => {
                                                        b.name = name.clone()
                                                    }
                                                    BrowseFor::PlanOpen => {
                                                        a.ui.push(UiAct::PlanFile(p))
                                                    }
                                                    BrowseFor::Attach => {
                                                        a.ui.push(UiAct::AttachFile(p))
                                                    }
                                                    BrowseFor::Params => {
                                                        a.ui.push(UiAct::ParamsFile(p))
                                                    }
                                                    BrowseFor::Mach3 | BrowseFor::Machine => {
                                                        a.ui.push(UiAct::Mach3File(p))
                                                    }
                                                    BrowseFor::Drawing => {
                                                        a.ui.push(UiAct::DrawingFile(p))
                                                    }
                                                }
                                            }
                                        }
                                    }
                                },
                            );
                        });
                });
            if let Some(n) = nav {
                b.go(n);
            } else if go_back {
                b.go_back();
            }
            close_browser = !open;
            // a touch on the edge of REPORT, larger, put it over this window (#113)
            if b.purpose == BrowseFor::Attach && self.report.open {
                let layer = |id| egui::LayerId::new(egui::Order::Middle, egui::Id::new(id));
                ctx.set_sublayer(layer("report-window"), layer("file-browser"));
            }
        }
        if close_browser {
            self.browser = None;
        }

        // DRY RUN offset (#31): display unit, > 0
        if let Some(mut v) = self.dry_ask {
            let inch = self.settings.inch;
            let key = self.dlg_key(Dlg::DryRun);
            let (mut go, mut cancel) = (key == Some(true) && v > 0.0, key == Some(false));
            egui::Window::new(RichText::new("DRY RUN").size(18.0).strong())
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.label(if self.settings.plasma() {
                        t!("Le programme tourne torche ÉTEINTE, tous les Z remontés de :", "The program runs with the torch OFF, every Z raised by:")
                    } else {
                        tr("Le programme tourne normalement (broche, avances), tous les Z remontés de :").to_string()
                    });
                    let spec = NumSpec::new(t!("Décalage Z au-dessus du zéro pièce", "Z offset above the work zero"), if inch { 3 } else { 1 })
                        .suffix(ulabel(inch))
                        .range(if inch { 0.001 } else { 0.1 }, if inch { 40.0 } else { 1000.0 })
                        .width(140.0);
                    tc::num_field(ui, &mut v, &spec);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        go |= tc::btn(ui, "▶ START", vec2(170.0, 54.0), GREEN, v > 0.0).clicked();
                        cancel |= tc::btn(ui, "CANCEL", vec2(150.0, 54.0), CARD_HI, true).clicked();
                    });
                });
            self.dry_ask = (!go && !cancel).then_some(v);
            if go {
                a.ui.push(UiAct::DryRun(v * if inch { 25.4 } else { 1.0 }));
            }
        }

        // warm-up refused (axis move without ZERO RET): CONFIRM off, SKIP still there
        let warm_ok = !matches!(
            self.confirm.as_ref().map(|c| &c.action),
            Some(ConfirmAct::Warmup)
        ) || self.warmup_refusal().is_none();
        if let Some(cf) = &self.confirm {
            // Enter = CONFIRM, Escape = CANCEL; going on with a worn / missing tool or
            // without homing, or restarting the spindle in a FEED HOLD, needs a touch
            let mut res: Option<bool> = match self.dlg_key(Dlg::Confirm) {
                Some(true) => (warm_ok
                    && !matches!(
                        cf.action,
                        ConfirmAct::WornTool { .. }
                            | ConfirmAct::MissingTool { .. }
                            | ConfirmAct::ToolChangeNoHome { .. }
                            | ConfirmAct::HoldJog
                            | ConfirmAct::TorchResume
                    ))
                .then_some(true),
                k => k,
            };
            let w = egui::Window::new(RichText::new(cf.title.clone()).size(18.0).strong())
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.label(RichText::new(&cf.text).monospace());
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if tc::btn(ui, "CONFIRM", vec2(170.0, 54.0), GREEN, warm_ok).clicked() {
                            res = Some(true);
                        }
                        if matches!(cf.action, ConfirmAct::Warmup)
                            && tc::btn(ui, "SKIP", vec2(130.0, 54.0), AMBER, true).clicked()
                        {
                            a.ui.push(UiAct::WarmupSkip);
                        }
                        if tc::btn(ui, "CANCEL", vec2(150.0, 54.0), CARD_HI, true).clicked() {
                            res = Some(false);
                        }
                    });
                });
            // the question waits for an answer: never behind another window (#113)
            if let Some(w) = w {
                ctx.move_to_top(w.response.layer_id);
            }
            if let Some(r) = res {
                a.ui.push(UiAct::Confirm(r));
            }
        }
        self.dlg_seen = self.top_dialog();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn test_app() -> App {
        // French like the other tests (the language is global); no warm-up proposal
        // (the tests that need it switch it on)
        App::build(
            config::Settings {
                english: false,
                warmup_on: false,
                machine: Some(config::MachineType::Mill),
                ..Default::default()
            },
            vec![],
        )
    }

    fn ret() -> PauseReturn {
        PauseReturn {
            clear: 5.0,
            slow: 100.0,
            dwell: 3.0,
            z_max: 0.0,
        }
    }

    /// #64: connected app, idle, units known (G21 G54).
    fn wcs_app() -> (App, std::sync::mpsc::Receiver<Cmd>) {
        let mut app = test_app();
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.st.state = "Idle".into();
        app.modal.words = gc("G0 G54 G17 G21 G90 G94");
        (app, rx)
    }

    fn sent_lines(rx: &std::sync::mpsc::Receiver<Cmd>) -> Vec<String> {
        rx.try_iter()
            .filter_map(|c| match c {
                Cmd::Line(l) | Cmd::Hidden(l) => Some(l),
                _ => None,
            })
            .collect()
    }

    fn status(app: &mut App, state: &str) {
        let mut s = app.st.clone();
        s.state = state.into();
        app.on_event(Event::Status(s));
    }

    /// #64: a value typed on the OFFSET page goes to the controller right away.
    #[test]
    fn origine_ecrite_des_la_saisie() {
        let (mut app, rx) = wcs_app();
        app.wcs_set(1, 0, 12.5);
        assert_eq!(sent_lines(&rx), vec!["G10L2P2X12.5000Y0.0000Z0.0000", "$#"]);
        assert!(!app.wcs_dirty[1]);
        assert!(app
            .console
            .iter()
            .any(|l| l.contains("G55") && l.contains("G10L2P2")));
        // machine in G20: values stay in mm, G21 forced then G20 restored
        app.modal.words = gc("G0 G54 G17 G20 G90 G94");
        app.wcs_set(0, 2, -25.4);
        assert_eq!(
            sent_lines(&rx),
            vec!["G21", "G10L2P1X0.0000Y0.0000Z-25.4000", "G20", "$#"]
        );
    }

    /// #64: nothing written while machining, in alarm or before the units are known;
    /// written as soon as the machine is idle again.
    #[test]
    fn origine_attend_la_machine_a_l_arret() {
        let (mut app, rx) = wcs_app();
        app.streaming = true;
        app.wcs_set(0, 0, 5.0);
        assert!(sent_lines(&rx).is_empty());
        assert!(app.wcs_dirty[0]);
        app.streaming = false;
        status(&mut app, "Alarm");
        app.alarm = Some(1);
        status(&mut app, "Alarm");
        assert!(sent_lines(&rx).is_empty(), "alarm");
        app.alarm = None;
        app.modal.words.clear();
        status(&mut app, "Idle");
        assert!(sent_lines(&rx).is_empty(), "units unknown");
        app.modal.words = gc("G0 G54 G21");
        status(&mut app, "Idle");
        assert_eq!(sent_lines(&rx), vec!["G10L2P1X5.0000Y0.0000Z0.0000", "$#"]);
        assert!(!app.wcs_dirty[0]);
    }

    /// #64: the G10 L2 of a loaded program fill the OFFSET page and are written at once
    /// (G20 of the program turned into mm, P0 = active offset, G10 L20 left to the run).
    #[test]
    fn origines_du_programme_ecrites_au_chargement() {
        let (mut app, rx) = wcs_app();
        app.wcs_edit[2] = [1.0, 2.0, 3.0];
        app.load_text(
            "p.nc".into(),
            None,
            "G20\nG10 L2 P1 X1 Y2 Z-0.5\nG21 G55\nG10 L2 P3 X10\nG10 L2 P0 Y-7\nG10 L20 P1 Z0\nG0 X0\nM30",
        );
        assert_eq!(app.wcs_edit[0], [25.4, 50.8, -12.7]);
        assert_eq!(app.wcs_edit[2], [10.0, 2.0, 3.0]);
        assert_eq!(app.wcs_edit[1][1], -7.0);
        let l = sent_lines(&rx);
        assert!(
            l.contains(&"G10L2P1X25.4000Y50.8000Z-12.7000".to_string()),
            "{l:?}"
        );
        assert!(
            l.contains(&"G10L2P2X0.0000Y-7.0000Z0.0000".to_string()),
            "{l:?}"
        );
        assert!(
            l.contains(&"G10L2P3X10.0000Y2.0000Z3.0000".to_string()),
            "{l:?}"
        );
        assert!(!l.iter().any(|x| x.contains("L20")), "{l:?}");
        assert!(app
            .console
            .iter()
            .any(|c| c.contains("L20") && c.contains("6")));
    }

    /// #64: program loaded while disconnected: values kept, written at the connection.
    #[test]
    fn origines_du_programme_ecrites_a_la_connexion() {
        let mut app = test_app();
        app.load_text("p.nc".into(), None, "G21\nG10 L2 P2 X-100 Y-50 Z-20\nM30");
        assert_eq!(app.wcs_edit[1], [-100.0, -50.0, -20.0]);
        assert!(app.wcs_dirty[1]);
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        // the controller reports its own values: the program ones are kept
        app.on_event(Event::Msg(Msg::Offset("G55".into(), [0.0; 3], [0.0; 3])));
        app.modal.words = gc("G0 G54 G21");
        status(&mut app, "Idle");
        assert_eq!(
            sent_lines(&rx),
            vec!["G10L2P2X-100.0000Y-50.0000Z-20.0000", "$#"]
        );
    }

    /// #64: G10 L2 P7..P9 on a controller without G59.1-G59.3: not taken, said so,
    /// never left waiting.
    #[test]
    fn origine_g59_1_absente_pas_en_attente() {
        // controller known at load
        let (mut app, rx) = wcs_app();
        app.grbl_ready = true;
        app.load_text("p.nc".into(), None, "G10 L2 P7 X5\nG10 L2 P1 X1\nM30");
        assert_eq!(sent_lines(&rx), vec!["G10L2P1X1.0000Y0.0000Z0.0000", "$#"]);
        assert!(!app.wcs_dirty[6]);
        assert_eq!(app.wcs_edit[6], [0.0; 3]);
        assert!(app
            .console
            .iter()
            .any(|c| c.contains("G59.1") && c.contains("absent")));
        assert!(!app.console.iter().any(|c| c.contains("pas encore écrites")));
        // loaded while disconnected: dropped once the controller is known
        let mut app = test_app();
        app.load_text("p.nc".into(), None, "G10 L2 P8 X5\nM30");
        assert!(app.wcs_dirty[7]);
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.grbl_ready = true;
        app.modal.words = gc("G0 G54 G21");
        status(&mut app, "Idle");
        assert!(sent_lines(&rx).is_empty());
        assert!(!app.wcs_dirty[7]);
        assert!(app
            .console
            .iter()
            .any(|c| c.contains("G59.2") && c.contains("absent")));
    }

    fn gc(w: &str) -> Vec<String> {
        w.split_whitespace().map(String::from).collect()
    }

    /// Return order: Z up, XY, spindle + dwell, Z rapid to the clearance, Z slow,
    /// modal state (G91 included) last.
    #[test]
    fn retour_de_pause_ordre() {
        let at = [-50.0, -40.0, -30.0];
        let cur = [-10.0, -12.0, -29.0]; // jogged away, Z a little higher
        let v = pause_return_lines(
            at,
            cur,
            &gc("G1 G55 G17 G21 G91 G94 M3 M8 T2 F500. S12000."),
            500.0,
            &ret(),
        );
        assert_eq!(
            v,
            vec![
                "G94G21",
                "G53G0Z-25.000",
                "G53G0X-50.000Y-40.000",
                "S12000M3",
                "G4P3.0",
                "M8",
                "G53G1Z-30.000F100",
                "G1G55G17G21G91G94F500"
            ]
        );
        // jogged high: rapid down to the clearance first
        let v = pause_return_lines(
            at,
            [-10.0, -12.0, -2.0],
            &gc("G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S0"),
            0.0,
            &ret(),
        );
        let i = |x: &str| {
            v.iter()
                .position(|l| l == x)
                .unwrap_or_else(|| panic!("{x} in {v:?}"))
        };
        assert!(i("G53G0Z-2.000") < i("G53G0X-50.000Y-40.000"));
        assert!(i("G53G0X-50.000Y-40.000") < i("G53G0Z-25.000"));
        assert!(i("G53G0Z-25.000") < i("G53G1Z-30.000F100"));
        // spindle off at the pause: stays off, no dwell; coolant off
        assert!(
            v.contains(&"M5".to_string())
                && v.contains(&"M9".to_string())
                && !v.iter().any(|l| l.starts_with("G4"))
        );
        assert_eq!(v.last().map(String::as_str), Some("G0G54G17G21G90G94"));
        // XY move never below the pause Z (pause Z + clearance above the top: capped at the top)
        let v = pause_return_lines(
            [-50.0, -40.0, -2.0],
            [-50.0, -40.0, -3.0],
            &gc("G1 G54 G17 G21 G90 G94 M5 M9"),
            0.0,
            &ret(),
        );
        assert_eq!(v[1], "G53G0Z0.000");
        // inches: F of the program in inches after G20
        let v = pause_return_lines(at, cur, &gc("G1 G54 G17 G20 G90 G94 M5 M9"), 20.0, &ret());
        assert_eq!(v.last().map(String::as_str), Some("G1G54G17G20G90G94F20"));
    }

    /// During a pause: offsets, G92, TLO and tool change are blocked, jog and M5 / M9 are not.
    #[test]
    fn pause_lignes_bloquees() {
        for l in [
            "G10 L20 P1 X0",
            "G92 X0",
            "G92.1",
            "G43.1 Z-2",
            "G49",
            "T3 M6",
            "M6",
        ] {
            assert!(pause_forbidden(l).is_some(), "{l}");
        }
        for l in [
            "$J=G91G21Z1F500",
            "M5",
            "M9",
            "G53 G0 Z-2",
            "$#",
            "$G",
            "G21",
            "G0 X10",
        ] {
            assert!(pause_forbidden(l).is_none(), "{l}");
        }
    }

    /// Runs the app against the simulator until `done` (or `secs`).
    pub(super) fn pump(
        app: &mut App,
        ctx: &egui::Context,
        secs: u64,
        mut done: impl FnMut(&App) -> bool,
    ) -> bool {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            app.poll_events();
            app.tick_routine();
            app.shop_tick();
            if done(app) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = ctx;
        false
    }

    pub(super) fn act(app: &mut App, ctx: &egui::Context, u: UiAct) {
        app.apply(
            Acts {
                ui: vec![u],
                ..Default::default()
            },
            ctx,
        );
    }

    /// #30: the file window lists drawings; the chosen one goes on the IMPORT template,
    /// its toolpath is generated and placed under the title "IMPORT <file>".
    #[test]
    fn import_dessin_depuis_fichier() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        let dir = std::env::temp_dir().join(format!("vanadium-test-dessin-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("plaque.svg");
        std::fs::write(&f, crate::drawing::tests::SQUARE_HOLE_SVG).unwrap();
        std::fs::write(dir.join("prog.nc"), "G0 X0").unwrap();
        let b = Browser::new(dir.clone(), BrowseFor::Drawing, String::new());
        assert_eq!(
            b.entries,
            vec![("plaque.svg".to_string(), false)],
            "drawings only"
        );
        // unreadable file: message, nothing loaded
        let bad = dir.join("vide.dxf");
        std::fs::write(&bad, "garbage").unwrap();
        act(&mut app, &ctx, UiAct::DrawingFile(bad));
        assert!(app.vps_drawing.is_none());
        assert!(
            app.vps_import_err
                .as_deref()
                .is_some_and(|e| e.contains("vide.dxf")),
            "{:?}",
            app.vps_import_err
        );
        act(&mut app, &ctx, UiAct::DrawingFile(f));
        assert!(app.vps_import_err.is_none());
        let d = app.vps_drawing.as_ref().expect("drawing loaded");
        assert_eq!(
            (d.name.as_str(), d.drawing.contours.len()),
            ("plaque.svg", 2)
        );
        // #46: the default count of the template on the OUTSIDE contour, none in the hole
        let want: Vec<u32> = d
            .roles
            .iter()
            .map(|r| {
                if *r == crate::drawing::Role::Outside {
                    4
                } else {
                    0
                }
            })
            .collect();
        assert_eq!(d.tabs, want);
        assert!(
            matches!(app.vps_tpls[app.vps_kind], Template::Import { .. }),
            "IMPORT template shown"
        );
        // no TOOL table in the test app: the page normally picks the tool
        app.vps_c.tool = 1;
        if let Err(e) = vps::generate_with(
            &app.vps_tpls[app.vps_kind],
            &app.vps_c,
            app.vps_drawing.as_ref(),
        ) {
            panic!("{e}");
        }
        assert_eq!(
            app.vps_names(app.vps_kind),
            (
                "IMPORT plaque.svg".to_string(),
                "vps-import-plaque.nc".to_string()
            )
        );
        assert_eq!(app.vps_names(1).0, "Poche rectangulaire");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// FEED HOLD + JOG against the simulator: FEED HOLD in a line, then in an arc, a
    /// jog (the hold becomes a pause: buffer emptied, spindle restarted), CYCLE START →
    /// back to the stop point, rest of the block (the arc keeps its center), same end
    /// as without the hold. In a drilling cycle: jog refused, CYCLE START goes on.
    /// Vérifs 2026-12-04: not found on the path yet (first rapid from an unknown point),
    /// the line shown is the first move of the run, not the last line the controller
    /// accepted (~15 ahead): a RESTART from there after a RESET skipped the lines between.
    #[test]
    fn ligne_active_avant_reperage() {
        let mut app = test_app();
        app.load_text(
            "p.nc".into(),
            None,
            "G21 G90\nG0 X-100 Y-100 Z-10\nS1000 M3\nG1 Z-20 F1500\nG1 X-60\nG1 Y-60\nG1 X-100\nM30",
        );
        app.exec_seg = 0;
        app.exec_line = None;
        app.acked = 6;
        assert_eq!(app.active_line(), 1);
        app.exec_line = Some(4);
        assert_eq!(app.active_line(), 4);
    }

    #[test]
    fn feed_hold_jog_simulateur() {
        let prog = "G21 G90 G17 G54\nG0 X-100 Y-100 Z-10\nS10000 M3\nM8\nG1 Z-20 F1200\nG1 X-60\nG2 X-20 Y-100 I20 J0\nG1 Y-90\nG81 X-30 Y-90 Z-25 R-15 F600\nX-40\nX-50\nX-60\nG80\nM5\nM30";
        // hold: None = no FEED HOLD, Some(line) = FEED HOLD in that line
        let run = |hold: Option<usize>| -> ([f64; 3], Vec<[f64; 3]>) {
            let ctx = egui::Context::default();
            let mut app = test_app();
            app.port = SIM_PORT.to_string();
            app.connect(&ctx);
            assert!(
                pump(&mut app, &ctx, 10, |a| a.caps.rx_buffer > 0
                    && a.st.state != "Déconnecté"),
                "sim"
            );
            app.send(Cmd::Line("$X".into()));
            assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
            app.load_text("p.nc".into(), None, prog);
            let t = app.settings.current_tool;
            app.start_file(0, vec![], t);
            let mut arc = vec![];
            if let Some(n) = hold {
                // in the middle of the block
                let mid = |a: &App| {
                    a.active_line() == n
                        && a.st.state == "Run"
                        && (a.st.wpos[0] > -95.0 || n != 5)
                        && (a.st.wpos[1] > -95.0 || n != 6)
                        && (n != 9 || a.st.wpos[2] < -16.0)
                };
                assert!(
                    pump(&mut app, &ctx, 20, mid),
                    "running line {n}: line {} {:?}",
                    app.active_line(),
                    app.st.wpos
                );
                app.send(Cmd::Realtime(rt::FEED_HOLD));
                assert!(pump(&mut app, &ctx, 5, |a| a.hold_jog_ready()), "Hold:0");
                let stop = app.st.wpos;
                assert!(app.can_move(), "jog allowed in the hold");
                act(&mut app, &ctx, UiAct::Jog(2, 1.0));
                if n == 9 {
                    // drilling cycle: refused, CYCLE START goes on
                    assert!(
                        app.op_pause.is_none() && app.hold_refused,
                        "{:?}",
                        app.console.back()
                    );
                    assert!(
                        refusal(&app).contains("jog impossible ici"),
                        "{}",
                        refusal(&app)
                    );
                    app.cycle_start();
                    assert!(
                        pump(&mut app, &ctx, 5, |a| refusal(a).is_empty()),
                        "message gone with the hold"
                    );
                } else {
                    // #76: the spindle would restart: asked first, cancel leaves the hold
                    for ok in [false, true] {
                        act(&mut app, &ctx, UiAct::Jog(2, 1.0));
                        let c = app.confirm.as_ref().expect("asked");
                        assert!(matches!(c.action, ConfirmAct::HoldJog));
                        assert!(c.text.contains("S10000M3") && c.text.contains("M8"));
                        assert!(app.op_pause.is_none() && !app.hold_reset, "nothing sent");
                        act(&mut app, &ctx, UiAct::Confirm(ok));
                        assert_eq!(app.hold_reset, ok);
                        assert!(ok || app.hold_jog_ready(), "still in FEED HOLD");
                    }
                    assert!(
                        app.op_pause
                            .as_ref()
                            .is_some_and(|p| p.hold.as_ref().is_some_and(|h| h.line == n)),
                        "pause in line {n}: {:?}",
                        app.console.back()
                    );
                    // reset done: Idle, no alarm, same position, spindle and coolant back
                    assert!(
                        pump(&mut app, &ctx, 5, |a| !a.hold_reset
                            && a.st.state == "Idle"
                            && a.st.spindle > 0.0),
                        "after the reset: {} {}",
                        app.st.state,
                        app.st.spindle
                    );
                    assert!(app.alarm.is_none() && app.streaming);
                    assert!(
                        (0..3).all(|k| (app.st.wpos[k] - stop[k]).abs() < 1e-3),
                        "position kept"
                    );
                    app.send(Cmd::Line("$J=G91G21Z6F3000".into()));
                    app.send(Cmd::Line("$J=G91G21X7Y-4F3000".into()));
                    assert!(
                        pump(&mut app, &ctx, 10, |a| a.st.state == "Idle"
                            && (a.st.wpos[2] - stop[2] - 6.0).abs() < 1e-3
                            && (a.st.wpos[0] - stop[0] - 7.0).abs() < 1e-3),
                        "jogged"
                    );
                    // spindle stopped by hand during the pause
                    app.send(Cmd::Line("M5".into()));
                    app.cycle_start();
                    let pre = match &app.confirm {
                        Some(Confirm {
                            action: ConfirmAct::HoldReturn { start, pre, .. },
                            ..
                        }) => {
                            assert_eq!(*start, n + 1);
                            pre.clone()
                        }
                        _ => panic!(
                            "confirmation with the return moves: {:?}",
                            app.console.back()
                        ),
                    };
                    assert!(
                        pre.iter().any(|l| l == "S10000M3") && pre.iter().any(|l| l == "M8"),
                        "{pre:?}"
                    );
                    act(&mut app, &ctx, UiAct::Confirm(true));
                    assert!(app.op_pause.is_none() && app.streaming);
                    // the arc again from the stop point: always on the programmed circle
                    if n == 6 {
                        // nothing else in the program goes above Y-90: 2 s of arc, a new
                        // position every 150 ms
                        let _ = pump(&mut app, &ctx, 20, |a| {
                            let w = a.st.wpos;
                            if w[1] > -89.5 && arc.last() != Some(&w) {
                                arc.push(w);
                            }
                            w[0] > -20.5 || !a.streaming
                        });
                    }
                }
            }
            assert!(pump(&mut app, &ctx, 40, |a| !a.streaming), "program end");
            assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
            assert!(app.alarm.is_none());
            let m = app.st.mpos;
            app.send(Cmd::Disconnect);
            (m, arc)
        };
        // each on its own simulator, together
        let mut runs = std::thread::scope(|s| {
            let run = &run;
            let t = [None, Some(5), Some(6), Some(9)].map(|h| s.spawn(move || run(h)));
            t.map(|t| t.join().unwrap()).into_iter()
        });
        let (plain, _) = runs.next().unwrap();
        for (n, (end, arc)) in [5, 6, 9].into_iter().zip(runs) {
            assert!(
                (0..3).all(|k| (plain[k] - end[k]).abs() < 1e-3),
                "hold in line {n}: same end {plain:?} {end:?}"
            );
            if n == 6 {
                assert!(arc.len() > 3, "arc sampled: {}", arc.len());
                for p in &arc {
                    let r = (p[0] + 40.0).hypot(p[1] + 100.0);
                    assert!((r - 20.0).abs() < 0.05, "on the circle: {p:?} r {r}");
                    assert!((p[2] + 20.0).abs() < 1e-3, "at the depth: {p:?}");
                }
            }
        }
    }

    /// Whole pause against the simulator, program in G91: pause at the end of a
    /// block, jog Z+ and X, CYCLE START → return to the exact point, the rest of the
    /// program gives the same final position as without the pause.
    #[test]
    fn pause_jog_retour_simulateur() {
        // long enough to outlast what the controller buffer holds (128 bytes ahead)
        let mut prog =
            String::from("G21 G90 G17 G54\nG0 X-100 Y-100 Z-10\nS10000 M3\nG1 Z-20 F1200\nG91\n");
        for i in 0..100 {
            prog += if i % 2 == 0 { "G1 X1\n" } else { "G1 Y0.5\n" };
        }
        prog += "G90\nG1 Z-15\nM5\nM30";
        let prog = prog.as_str();
        let run = |pause: bool| -> ([f64; 3], Vec<String>) {
            let ctx = egui::Context::default();
            let mut app = test_app();
            app.port = SIM_PORT.to_string();
            app.connect(&ctx);
            assert!(
                pump(&mut app, &ctx, 10, |a| a.caps.rx_buffer > 0
                    && a.st.state != "Déconnecté"),
                "sim"
            );
            app.send(Cmd::Line("$X".into()));
            assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
            app.load_text("p.nc".into(), None, prog);
            let t = app.settings.current_tool;
            app.start_file(0, vec![], t);
            let mut log = vec![];
            if pause {
                // pause once the G91 moves have started
                assert!(
                    pump(&mut app, &ctx, 20, |a| a.active_line() >= 8
                        && a.st.state == "Run"),
                    "running"
                );
                act(&mut app, &ctx, UiAct::OpPause);
                assert!(app.pause_asked);
                let ok = pump(&mut app, &ctx, 20, |a| {
                    a.op_pause
                        .as_ref()
                        .is_some_and(|p| p.at.is_some() && p.gc.is_some())
                });
                assert!(
                    ok,
                    "paused (asked {}, streaming {}, line {})",
                    app.pause_asked,
                    app.streaming,
                    app.active_line()
                );
                let p = app.op_pause.as_ref().unwrap();
                let at = p.at.unwrap();
                assert!(
                    p.gc.as_ref().unwrap().iter().any(|w| w == "G91"),
                    "paused in G91: {:?}",
                    p.gc
                );
                // offset change blocked
                app.send(Cmd::Line("G10 L20 P1 X0".into()));
                assert_eq!(app.refused.borrow().len(), 1);
                // jog Z+ then X (dead man jog on the JOG page)
                assert!(app.can_move(), "jog allowed during the pause");
                app.send(Cmd::Line("$J=G91G21Z8F3000".into()));
                app.send(Cmd::Line("$J=G91G21X-15F3000".into()));
                assert!(
                    pump(&mut app, &ctx, 10, |a| a.st.state == "Idle"
                        && (a.st.mpos[2] - at[2] - 8.0).abs() < 1e-3
                        && (a.st.mpos[0] - at[0] + 15.0).abs() < 1e-3),
                    "jogged"
                );
                // spindle stopped during the pause
                app.send(Cmd::Line("M5".into()));
                app.cycle_start();
                let lines = match &app.confirm {
                    Some(Confirm {
                        action: ConfirmAct::PauseReturn(l),
                        ..
                    }) => l.clone(),
                    _ => panic!("confirmation with the return moves"),
                };
                log = lines.clone();
                act(&mut app, &ctx, UiAct::Confirm(true));
                // back at the pause point before the program goes on
                assert!(
                    pump(&mut app, &ctx, 20, |a| a.op_pause.is_none()),
                    "return finished"
                );
                // the rest of the G91 moves are in XY: Z stays exactly at the pause Z
                let z = pump(&mut app, &ctx, 5, |a| {
                    a.streaming && (a.st.mpos[2] - at[2]).abs() < 1e-3
                });
                assert!(z, "back at the pause Z {:?} {at:?}", app.st.mpos);
            }
            assert!(pump(&mut app, &ctx, 30, |a| !a.streaming), "program end");
            assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
            let m = app.st.mpos;
            app.send(Cmd::Disconnect);
            (m, log)
        };
        let (plain, _) = run(false);
        let (paused, lines) = run(true);
        eprintln!("return: {lines:?}");
        for i in 0..3 {
            assert!(
                (plain[i] - paused[i]).abs() < 1e-3,
                "same end with and without the pause: {plain:?} {paused:?}"
            );
        }
        // spindle restarted before going down
        let sp = lines
            .iter()
            .position(|l| l == "S10000M3")
            .expect("spindle restart");
        let down = lines.iter().position(|l| l.starts_with("G53G1Z")).unwrap();
        assert!(sp < down);
        assert!(
            lines.last().unwrap().contains("G91"),
            "G91 restored: {lines:?}"
        );
    }

    /// #69: one key event for a full frame.
    fn key_frame(app: &mut App, ctx: &egui::Context, key: egui::Key) {
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |c| app.frame(c));
    }

    /// #69: a confirmation already drawn once.
    fn shown_confirm(action: ConfirmAct) -> (App, egui::Context) {
        let mut app = test_app();
        app.splash_done = true;
        app.shop.batch = 5;
        app.confirm = Some(Confirm {
            title: "T".into(),
            text: "x".into(),
            action,
        });
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |c| app.frame(c));
        (app, ctx)
    }

    #[test]
    fn confirmation_entree_confirme() {
        let (mut app, ctx) = shown_confirm(ConfirmAct::ResetCounter(Counter::Batch));
        key_frame(&mut app, &ctx, egui::Key::Enter);
        assert!(app.confirm.is_none());
        assert_eq!(app.shop.batch, 0, "CONFIRM done");
    }

    #[test]
    fn confirmation_echap_annule() {
        let (mut app, ctx) = shown_confirm(ConfirmAct::ResetCounter(Counter::Batch));
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        key_frame(&mut app, &ctx, egui::Key::Escape);
        assert!(app.confirm.is_none());
        assert_eq!(app.shop.batch, 5, "nothing done");
        assert!(
            !rx.try_iter().any(|c| matches!(c, Cmd::Realtime(_))),
            "Escape is not RESET here"
        );
    }

    /// #69: a held key, or a window not drawn yet, is not confirmed.
    #[test]
    fn confirmation_pas_de_repetition_ni_fenetre_pas_vue() {
        let (mut app, ctx) = shown_confirm(ConfirmAct::ResetCounter(Counter::Batch));
        let other = |app: &mut App, t: &str| {
            app.shop.batch = 5;
            app.confirm = Some(Confirm {
                title: t.into(),
                text: "y".into(),
                action: ConfirmAct::ResetCounter(Counter::Batch),
            });
        };
        key_frame(&mut app, &ctx, egui::Key::Enter);
        assert_eq!(app.shop.batch, 0);
        // Enter still held: the next window stays open
        other(&mut app, "B");
        let _ = ctx.run(Default::default(), |c| app.frame(c));
        key_frame(&mut app, &ctx, egui::Key::Enter);
        assert!(app.confirm.is_some(), "repeat ignored");
        let up = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        };
        let _ = ctx.run(up.clone(), |c| app.frame(c));
        // a window opened in the very frame of the key
        other(&mut app, "C");
        key_frame(&mut app, &ctx, egui::Key::Enter);
        assert!(app.confirm.is_some(), "window not drawn yet");
        assert_eq!(app.shop.batch, 5);
        let _ = ctx.run(up.clone(), |c| app.frame(c));
        key_frame(&mut app, &ctx, egui::Key::Enter);
        assert!(app.confirm.is_none());
        assert_eq!(app.shop.batch, 0);
    }

    /// #69: Enter bound to CYCLE START: with the DRY RUN window open it only answers the window.
    #[test]
    fn fenetre_entree_pas_de_cycle_start() {
        let (mut app, ctx) = shown_confirm(ConfirmAct::ResetCounter(Counter::Batch));
        app.confirm = None;
        app.settings.keys.set(
            keys::Action::CycleStart,
            0,
            Some(keys::Combo::plain(egui::Key::Enter)),
        );
        app.dry_ask = Some(7.5);
        let _ = ctx.run(Default::default(), |c| app.frame(c));
        key_frame(&mut app, &ctx, egui::Key::Enter);
        assert!(app.dry_ask.is_none(), "DRY RUN window answered");
        assert_eq!(app.settings.dry_z, 7.5, "START of the window");
        // Escape on the window: CANCEL, not RESET
        app.dry_ask = Some(3.0);
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        let _ = ctx.run(Default::default(), |c| app.frame(c));
        key_frame(&mut app, &ctx, egui::Key::Escape);
        assert!(app.dry_ask.is_none());
        assert_eq!(app.settings.dry_z, 7.5);
        assert!(!rx.try_iter().any(|c| matches!(c, Cmd::Realtime(_))));
    }

    /// #69: tool worn: Enter does not go on, Escape stops.
    #[test]
    fn outil_use_entree_ne_continue_pas() {
        let (mut app, ctx) = shown_confirm(ConfirmAct::WornTool { tool: 2, line: 3 });
        key_frame(&mut app, &ctx, egui::Key::Enter);
        assert!(app.confirm.is_some(), "a touch is needed to go on");
        key_frame(&mut app, &ctx, egui::Key::Escape);
        assert!(app.confirm.is_none());
    }

    /// Silent board: shown, no jog and no CYCLE START until it answers; RESET still goes.
    #[test]
    fn carte_muette_affichee() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.load_text("p.nc".into(), None, "G0 X1\nM30");
        app.screen = Screen::Memory;
        app.on_event(status_of("Idle"));
        assert!(app.can_move());
        let shown = |a: &App| a.notes().iter().any(|n| n.text.contains("NE RÉPOND PLUS"));
        app.on_event(Event::Silent(true));
        assert!(shown(&app) && !app.can_move());
        act(&mut app, &ctx, UiAct::CycleStart);
        assert!(!app.streaming && rx.try_iter().next().is_none());
        act(&mut app, &ctx, UiAct::Reset);
        assert!(rx.try_iter().any(|c| matches!(c, Cmd::SoftReset)));
        assert!(shown(&app), "RESET does not hide it");
        app.on_event(Event::Silent(false));
        assert!(!shown(&app) && app.can_move());
        app.on_event(Event::Silent(true));
        app.on_event(Event::Disconnected);
        assert!(!app.silent);
    }

    /// #69: OK-only windows close with Enter or Escape.
    #[test]
    fn fenetre_ok_entree_ou_echap() {
        let (mut app, ctx) = shown_confirm(ConfirmAct::ResetCounter(Counter::Batch));
        app.confirm = None;
        app.whats_new = Some("# Notes".into());
        let _ = ctx.run(Default::default(), |c| app.frame(c));
        key_frame(&mut app, &ctx, egui::Key::Escape);
        assert!(app.whats_new.is_none());
        app.upd.failed = Some("e".into());
        let _ = ctx.run(Default::default(), |c| app.frame(c));
        key_frame(&mut app, &ctx, egui::Key::Enter);
        assert!(app.upd.failed.is_none());
    }

    /// Linux refuses the port at CONNECT: the link falls back to the startup screen
    /// (Disconnected), and the PORT SÉRIE window must be drawn there too.
    #[test]
    #[cfg(target_os = "linux")]
    fn port_refuse_fenetre_sur_ecran_de_depart() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.on_event(Event::Error(
            "Impossible d'ouvrir /dev/ttyUSB0 : Permission denied".into(),
        ));
        app.on_event(Event::Disconnected);
        assert!(!app.splash_done);
        for _ in 0..2 {
            let _ = ctx.run(Default::default(), |ctx| app.frame(ctx));
        }
        assert!(
            ctx.memory(|m| m.area_rect(egui::Id::new("port-access")).is_some()),
            "fenêtre PORT SÉRIE pas dessinée"
        );
    }

    /// Alarm during the pause: no automatic return, restart at line N prepared.
    #[test]
    fn pause_alarme_pas_de_retour() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let (tx, _rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.streaming = true;
        app.st.state = "Idle".into();
        app.op_pause = Some(OpPause {
            next: 7,
            at: Some([0.0; 3]),
            at_rot: [0.0; 3],
            gc: Some(gc("G1 G54 G21 G90")),
            unreliable: None,
            returning: false,
            hold: None,
        });
        app.on_event(Event::Alarm(1));
        app.st.state = "Idle".into();
        app.cycle_start();
        assert!(app.confirm.is_none(), "no automatic return");
        assert!(app.op_pause.is_none());
        assert_eq!(app.restart_line, 7);
        let _ = ctx;
    }

    /// Mach3 USB board: settings shown, a Mach3 profile imported then written, a program
    /// run from the interface to its end, reset, page drawn.
    #[test]
    fn carte_mach3_de_bout_en_bout() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.port = MACH3_SIM.into();
        app.settings.machine = Some(config::MachineType::Mill);
        app.connect(&ctx);
        assert!(pump(&mut app, &ctx, 10, |a| a.grbl_ready
            && a.grbl.contains_key(&613)));
        assert!(app.mach3() && app.caps.warning.is_none(), "{:?}", app.caps);
        assert_eq!((app.caps.rx_buffer, app.caps.axes), (1024, 3));
        let f = std::env::temp_dir().join(format!("vnc-mach3-{}.xml", std::process::id()));
        std::fs::write(&f, "<profile><Units>0</Units><Steps0>400.25</Steps0><Vel0>50.</Vel0><Acc0>300.</Acc0><Steps1>400.</Steps1><Vel1>50.</Vel1><Acc1>300.</Acc1></profile>").unwrap();
        act(&mut app, &ctx, UiAct::Mach3File(f.clone()));
        std::fs::remove_file(&f).unwrap();
        assert_eq!(app.mach3_edit[&100], 400.25);
        assert_ne!(app.grbl[&100], 400.25, "nothing written before WRITE");
        // this profile has no switch
        for n in [600, 601, 602] {
            assert_eq!(app.mach3_edit[&n], 0.0);
            app.mach3_edit.insert(n, 3.0);
        }
        act(&mut app, &ctx, UiAct::Mach3Save);
        assert!(pump(&mut app, &ctx, 5, |a| a.grbl[&100] == 400.25
            && a.grbl[&110] == 3000.0));
        app.send(Cmd::Line("$X".into()));
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
        assert!(matches!(app.home_rule(), HomeSet::Blocked(_)));
        // without switches: a warning, nothing blocked
        for n in [600, 601, 602] {
            app.mach3_edit.insert(n, 0.0);
        }
        act(&mut app, &ctx, UiAct::Mach3Save);
        assert!(pump(&mut app, &ctx, 5, |a| a.grbl[&600] == 0.0
            && a.grbl[&22] == 0.0));
        app.mach3_sync();
        assert!(app.mach3_changed().is_empty(), "{:?}", app.mach3_changed());
        assert!(matches!(app.home_rule(), HomeSet::Warn(_)));
        app.load_text(
            "m3.nc".into(),
            None,
            "G21 G90\nG10 L20 P1 X0 Y0 Z0\nG1 X12 F2400\nG2 X20 Y8 I0 J8\nG0 X3 Y4\nM30",
        );
        app.start_file(0, vec![], 0);
        assert!(pump(&mut app, &ctx, 15, |a| !a.streaming
            && a.st.state == "Idle"
            && (a.st.wpos[0] - 3.0).abs() < 0.01
            && (a.st.wpos[1] - 4.0).abs() < 0.01));
        app.send(Cmd::Disconnect);
    }

    /// Closing: refused while a program runs, saves the Mach3 page, says what would be lost.
    #[test]
    fn fermer_enregistre_les_reglages() {
        let ctx = egui::Context::default();
        let dir = temp_dir("fermer");
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = test_app();
        app.mach3_file = dir.join(config::MACHINE_FILE);
        app.mach3_sync();
        app.mach3_edit.insert(647, 0.0);
        app.edit.dirty = true;
        app.ask_close();
        let c = app.confirm.as_ref().expect("asked");
        assert!(
            c.text.contains("1 valeur") && c.text.contains("PERDUS"),
            "{}",
            c.text
        );
        app.close_tick();
        assert!(!app.closed);
        act(&mut app, &ctx, UiAct::Confirm(true));
        app.close_tick();
        assert!(app.closed, "{:?}", app.start_note);
        let p = crate::mach3::Profile::load(&app.mach3_file).unwrap();
        assert_eq!(p.get(647), 0.0);
        std::fs::remove_dir_all(&dir).unwrap();

        let mut app = shots::sim_app(3, &ctx);
        assert!(pump(&mut app, &ctx, 5, |a| a.grbl.contains_key(&132)));
        app.streaming = true;
        app.ask_close();
        assert!(app.closing.is_none() && app.confirm.is_none() && app.start_note.is_some());
        app.streaming = false;
        app.st.acc = "F".into();
        app.ask_close();
        assert!(app.closing.is_none(), "coolant on");
        app.st.acc.clear();
        // a program started while the closing waits for the board
        app.closing = Some(Instant::now());
        app.streaming = true;
        app.close_tick();
        assert!(!app.closed && app.closing.is_none());
        app.streaming = false;
        // UPDATE says what would be lost
        app.upd.latest = Some(update::Latest {
            tag: "v99.0.0".into(),
            version: "99.0.0".into(),
            asset: None,
            size: None,
            notes: String::new(),
        });
        app.edit.dirty = true;
        act(&mut app, &ctx, UiAct::AskUpdate);
        let c = app.confirm.take().expect("update asked");
        assert!(c.text.contains("PERDUS"), "{}", c.text);
        app.edit.dirty = false;
        // the warning is for one closing, not for the whole day
        assert!(app.close_first() && !app.close_first());
        app.close_warned = None;
        // a GRBL parameter typed and not written: written to the board, then closed
        let new = 1.0 - app.grbl[&21];
        app.grbl_edit.insert(21, new);
        app.ask_close();
        act(&mut app, &ctx, UiAct::Confirm(true));
        app.close_tick();
        assert!(!app.closed, "waits for the board");
        // the simulator keeps no parameter: its answer is given here
        app.on_event(Event::Setting(21, new));
        app.close_tick();
        assert!(app.closed, "{:?}", app.start_note);
    }

    /// Settings of a Mach3 machine without the board: set, saved, exported, imported in
    /// another one, carried by the export of the whole software.
    #[test]
    fn machine_mach3_sans_carte() {
        let ctx = egui::Context::default();
        let dir = temp_dir("mach3-vcnc");
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = test_app();
        app.port = MACH3_PORT.into();
        app.mach3_file = dir.join(config::MACHINE_FILE);
        app.mach3_sync();
        assert_eq!(
            app.mach3_read.as_ref().unwrap().1,
            Ok(false),
            "not set up yet"
        );
        app.on_event(Event::Caps(Capabilities::default()));
        assert!(app.screen == Screen::Machine && app.mach_sub == MachSub::Parameters);
        // RESET: the board says who it is again, the page stays
        app.mach_sub = MachSub::Diagnostic;
        app.on_event(Event::Caps(Capabilities::default()));
        assert!(app.mach_sub == MachSub::Diagnostic);
        app.screen = Screen::Memory;
        assert!(app.params_bundle().machine.is_none());
        app.mach3_edit.insert(100, 640.0);
        app.mach3_edit.insert(646, 40.0);
        act(&mut app, &ctx, UiAct::Mach3Save);
        assert_eq!(app.mach3_read.as_ref().unwrap().1, Ok(true));
        assert!(app.mach3_changed().is_empty(), "{:?}", app.mach3_changed());
        app.mach3_first_setup();
        assert!(
            app.screen == Screen::Memory,
            "set up: the page does not open"
        );
        let f = app.mach3_export(&dir).unwrap();
        assert_eq!(f.extension().unwrap(), "vcnc");

        let mut two = test_app();
        two.port = MACH3_SIM.into();
        two.mach3_file = dir.join("deux").join(config::MACHINE_FILE);
        act(&mut two, &ctx, UiAct::Mach3File(f));
        assert_eq!(two.mach3_changed(), vec![100, 646]);
        assert!(!two.mach3_file.exists(), "nothing saved before SAVE");
        // not a machine file: refused, the page does not change
        let bad = dir.join("faux.vcnc");
        std::fs::write(&bad, "G0 X0\n").unwrap();
        act(&mut two, &ctx, UiAct::Mach3File(bad));
        assert_eq!(two.mach3_changed(), vec![100, 646]);

        let b = backup::Bundle::parse(&app.params_bundle().to_text()).unwrap();
        let mut three = test_app();
        three.mach3_file = dir.join("trois").join(config::MACHINE_FILE);
        three.apply_import(&ImportPlan::new("x.vanadium".into(), b), &dir);
        let p = crate::mach3::Profile::load(&three.mach3_file).unwrap();
        assert!(p.ready && p.get(100) == 640.0 && p.get(646) == 40.0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// FluidNC editor: only the changed values are sent (after a confirmation),
    /// an unknown field blocks everything, a broken text is never sent.
    #[test]
    fn fluidnc_editeur_yaml() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.on_yaml(crate::sim::FLUID_YAML.to_string());
        assert_eq!(app.grbl.get(&100), Some(&800.0), "kinematics from the YAML");
        assert_eq!(app.yaml_text, crate::sim::FLUID_YAML);
        // one value changed
        app.yaml_text =
            crate::sim::FLUID_YAML.replacen("steps_per_mm: 800.000", "steps_per_mm: 812.5", 1);
        act(&mut app, &ctx, UiAct::AskYamlApply);
        match app.confirm.take() {
            Some(Confirm {
                action: ConfirmAct::YamlApply(l),
                ..
            }) => assert_eq!(l, vec!["$/axes/x/steps_per_mm=812.5"]),
            _ => panic!("confirmation expected: {:?}", app.yaml_note),
        }
        // unknown field: nothing
        app.yaml_text =
            crate::sim::FLUID_YAML.replace("idle_ms: 255", "idle_ms: 255\n  idel_ms: 3");
        act(&mut app, &ctx, UiAct::AskYamlApply);
        assert!(app.confirm.is_none());
        assert!(
            app.yaml_note
                .as_deref()
                .is_some_and(|n| n.contains("stepping/idel_ms")),
            "{:?}",
            app.yaml_note
        );
        // broken text: nothing, with the line
        app.yaml_text = "axes:\n  x\n".into();
        act(&mut app, &ctx, UiAct::AskYamlApply);
        assert!(app.confirm.is_none());
        assert!(
            app.yaml_note.as_deref().is_some_and(|n| n.contains('2')),
            "{:?}",
            app.yaml_note
        );
        // removed value: sent anyway for the others, warned as not removed
        app.yaml_text = crate::sim::FLUID_YAML
            .replacen("    max_travel_mm: 400.000\n", "", 1)
            .replacen("steps_per_mm: 800.000", "steps_per_mm: 801", 1);
        act(&mut app, &ctx, UiAct::AskYamlApply);
        let c = app.confirm.take().expect("confirmation");
        assert!(
            c.text.contains("axes/x/max_travel_mm") && c.text.contains("NON"),
            "{}",
            c.text
        );
    }

    /// #20: CYCLE START only starts a program from MEMORY or MDI, like on a Haas;
    /// anywhere else nothing moves and a message says why.
    /// #59: every common VPS parameter has its explanation; touching a name shows its
    /// sketch, SKETCH / PREVIEW go back.
    #[test]
    fn aide_des_parametres_vps() {
        use vps_page::Param::*;
        let app = test_app();
        for p in [
            Tool, Rpm, Feed, Plunge, Depth, StepZ, SafeZ, Wcs, Climb, Units,
        ] {
            for drill in [false, true] {
                assert!(
                    vps_page::param_text(p, &app.vps_c, drill).len() > 30,
                    "{p:?}"
                );
            }
        }
    }

    fn status_of(state: &str) -> Event {
        Event::Status(Status {
            state: state.into(),
            ..Default::default()
        })
    }

    /// #65: a simple alarm (soft limit, probe) cleared by RESET keeps the homing:
    /// no ZERO RET asked, no $H sent.
    #[test]
    fn reset_alarme_simple_garde_homing() {
        let ctx = egui::Context::default();
        for n in [2, 4, 5] {
            let mut app = test_app();
            let (tx, rx) = std::sync::mpsc::channel();
            app.tx = Some(tx);
            app.grbl_ready = true;
            app.settings.power_up = true;
            app.homed = true;
            app.on_event(status_of("Idle"));
            app.on_event(Event::Alarm(n));
            app.on_event(status_of("Alarm"));
            assert!(app.homed, "ALARM:{n}: position kept");
            // RESET: GRBL greets again and stays locked in alarm
            act(&mut app, &ctx, UiAct::Reset);
            app.on_event(Event::Reset);
            app.on_event(status_of("Alarm"));
            assert!(app.homed, "ALARM:{n} + RESET: position kept");
            act(&mut app, &ctx, UiAct::Rewind);
            app.on_event(status_of("Alarm"));
            app.on_event(status_of("Idle"));
            assert!(app.homed, "ALARM:{n} cleared: still homed");
            assert_eq!(app.home_lamp(), None, "ALARM:{n}: no ZERO RET asked");
            let sent: Vec<_> = rx.try_iter().collect();
            assert!(
                !sent.iter().any(|c| matches!(c, Cmd::Line(l) if l == "$H")),
                "ALARM:{n}: no homing sent"
            );
            assert!(sent.iter().any(|c| matches!(c, Cmd::Line(l) if l == "$X")));
        }
    }

    /// #65: alarms that can lose the position still ask for the homing, even after RESET.
    #[test]
    fn alarme_position_perdue_demande_homing() {
        let ctx = egui::Context::default();
        // hard limit, reset in motion, homing failed, grblHAL homing required / e-stop
        for n in [1, 3, 6, 9, 10, 11, 13, 14, 99] {
            let mut app = test_app();
            let (tx, _rx) = std::sync::mpsc::channel();
            app.tx = Some(tx);
            app.grbl_ready = true;
            app.settings.power_up = true;
            app.homed = true;
            app.on_event(status_of("Idle"));
            app.on_event(Event::Alarm(n));
            app.on_event(status_of("Alarm"));
            act(&mut app, &ctx, UiAct::Reset);
            app.on_event(Event::Reset);
            app.on_event(status_of("Alarm"));
            act(&mut app, &ctx, UiAct::Rewind);
            app.on_event(status_of("Idle"));
            assert!(!app.homed, "ALARM:{n}: homing asked again");
            assert_eq!(app.home_lamp(), Some(HomeLamp::Needed), "ALARM:{n}");
        }
        // alarm with no code (power-up lock): homing asked
        let mut app = test_app();
        app.homed = true;
        app.on_event(status_of("Alarm"));
        assert!(!app.homed, "alarm without a code");
        // simple alarm, then the board restarts on its own (not our RESET): homing asked
        let mut app = test_app();
        app.homed = true;
        app.on_event(Event::Alarm(5));
        app.on_event(status_of("Alarm"));
        assert!(app.homed);
        app.on_event(Event::Reset);
        app.on_event(status_of("Alarm"));
        assert!(!app.homed, "board restarted by itself");
    }

    /// #78: `$H` counts as a homing from a button or the MDI, also from the power-up
    /// lock; a failed, refused or interrupted one never does.
    #[test]
    fn homing_note_seulement_si_reussi() {
        let ctx = egui::Context::default();
        // `via`: button, or text typed in MDI
        let start = |via: Option<&str>| {
            let mut app = test_app();
            let (tx, rx) = std::sync::mpsc::channel();
            app.tx = Some(tx);
            app.grbl_ready = true;
            app.on_event(status_of("Alarm"));
            match via {
                Some(text) => {
                    app.mdi = text.into();
                    app.run_mdi();
                }
                None => app.apply(
                    Acts {
                        cmds: vec![Cmd::Line("$H".into())],
                        ..Default::default()
                    },
                    &ctx,
                ),
            }
            assert!(rx
                .try_iter()
                .any(|c| matches!(c, Cmd::Line(l) if l.eq_ignore_ascii_case("$H"))));
            // the board may still report the lock before it starts moving
            app.on_event(status_of("Alarm"));
            app
        };
        for via in [None, Some("$H"), Some("$h")] {
            let mut app = start(via);
            app.on_event(status_of("Home"));
            assert!(!app.homed, "{via:?}: still moving");
            app.on_event(status_of("Idle"));
            assert!(app.homed, "{via:?}: homed");

            let refused = Event::GrblError {
                code: 5,
                line: None,
                cmd: String::new(),
            };
            for (what, e) in [
                ("ALARM:9", Event::Alarm(9)),
                ("reset", Event::Reset),
                ("error:5", refused),
            ] {
                let mut app = start(via);
                app.on_event(e);
                app.on_event(status_of("Alarm"));
                app.on_event(status_of("Idle")); // UNLOCK
                assert!(!app.homed, "{via:?}, {what}: not homed");
            }
        }
        // $X alone is not a homing
        let mut app = test_app();
        app.on_event(status_of("Alarm"));
        app.mdi = "$X".into();
        app.run_mdi();
        app.on_event(status_of("Idle"));
        assert!(!app.homed);
    }

    /// #56: no POWER UP window; a lamp next to the logo while homing is needed.
    #[test]
    fn voyant_zero_ret() {
        let mut app = test_app();
        assert_eq!(app.home_lamp(), None, "not connected");
        let (tx, _rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.grbl_ready = true;
        app.settings.power_up = true;
        app.st.state = "Alarm".into();
        assert_eq!(app.home_lamp(), Some(HomeLamp::Needed));
        app.st.state = "Home".into();
        assert_eq!(app.home_lamp(), Some(HomeLamp::Running));
        app.st.state = "Idle".into();
        app.homed = true;
        assert_eq!(app.home_lamp(), None, "homing done");
        // no limit switches: UNLOCK only while in alarm
        app.homed = false;
        app.grbl.insert(22, 0.0);
        assert_eq!(app.home_lamp(), None);
        app.st.state = "Alarm".into();
        assert_eq!(app.home_lamp(), Some(HomeLamp::Unlock));
        app.settings.power_up = false;
        assert_eq!(app.home_lamp(), None, "lamp turned off in SETTING");
    }

    /// GRBL board without, then with end switches: one choice, the settings in the order
    /// GRBL accepts.
    #[test]
    fn capteurs_avec_ou_sans_grbl() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        let sent = |rx: &std::sync::mpsc::Receiver<Cmd>| -> Vec<String> {
            rx.try_iter()
                .filter_map(|c| match c {
                    Cmd::Line(l) => Some(l),
                    _ => None,
                })
                .collect()
        };
        for (n, v) in [(20, 1.0), (21, 1.0), (22, 1.0)] {
            app.on_event(Event::Setting(n, v));
        }
        app.set_switches(false);
        act(&mut app, &ctx, UiAct::WriteGrbl);
        assert_eq!(sent(&rx), ["$20=0", "$21=0", "$22=0"]);
        for n in [20, 21, 22] {
            app.on_event(Event::Setting(n, 0.0));
        }
        assert!(matches!(app.home_rule(), HomeSet::Warn(_)));
        app.set_switches(true);
        app.grbl_edit.insert(20, 1.0);
        act(&mut app, &ctx, UiAct::WriteGrbl);
        assert_eq!(sent(&rx), ["$22=1", "$20=1"]);
        app.on_event(Event::Setting(22, 1.0));
        assert!(matches!(app.home_rule(), HomeSet::Blocked(_)));
    }

    #[test]
    fn cycle_start_seulement_memory_et_mdi() {
        let mut app = test_app();
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.st.state = "Idle".into();
        app.load_text("p.nc".into(), None, "G0 X1\nM30");
        for s in [
            Screen::Edit,
            Screen::Jog,
            Screen::Offset,
            Screen::Tool,
            Screen::Vps,
            Screen::ListProg,
            Screen::Machine,
        ] {
            app.screen = s;
            app.start_note = None;
            app.cycle_start();
            assert!(
                !app.streaming && app.confirm.is_none(),
                "{s:?}: the program must not start"
            );
            assert!(rx.try_recv().is_err(), "{s:?}: nothing sent");
            assert!(
                app.start_note
                    .as_ref()
                    .is_some_and(|(m, _)| m.contains("MEMORY") && m.contains("MDI")),
                "{s:?}: {:?}",
                app.start_note
            );
        }
        assert!(app
            .history
            .iter()
            .any(|h| h.text.contains("MEMORY") && h.text.contains("MDI")));
        // MEMORY: it starts
        app.screen = Screen::Memory;
        app.cycle_start();
        assert!(
            app.streaming || app.confirm.is_some(),
            "MEMORY: the program starts (or asks to)"
        );
        // a feed hold is still resumed from any page
        app.streaming = false;
        app.confirm = None;
        app.screen = Screen::Jog;
        app.st.state = "Hold".into();
        while rx.try_recv().is_ok() {}
        app.cycle_start();
        assert!(
            matches!(rx.try_recv(), Ok(Cmd::Realtime(b)) if b == rt::CYCLE_START),
            "HOLD resumed"
        );
    }

    /// #24: top of the machine for the VPS programs, from the board settings.
    #[test]
    fn vps_z_haut_selon_reglages() {
        let mut app = test_app();
        assert_eq!(
            app.vps_z_top(),
            Some(-1.0),
            "offline: homing assumed, 1 mm pull-off"
        );
        app.grbl.insert(22, 1.0);
        app.grbl.insert(27, 2.0);
        assert_eq!(app.vps_z_top(), Some(-2.0), "homed position = -$27");
        app.vps_c.inch = true;
        assert!(
            (app.vps_z_top().unwrap() + 2.0 / 25.4).abs() < 1e-12,
            "inch program"
        );
        app.vps_c.inch = false;
        app.grbl.insert(23, 4.0);
        assert_eq!(app.vps_z_top(), None, "Z homes downwards: top unknown");
        app.grbl.insert(23, 3.0);
        assert_eq!(app.vps_z_top(), Some(-2.0), "X and Y inverted only");
        app.grbl.insert(22, 0.0);
        assert_eq!(app.vps_z_top(), None, "no homing");
    }

    /// #22: switching MM / INCH (top bar or SETTING) also switches the VPS page,
    /// with its feeds, depths and safe Z converted.
    #[test]
    fn vps_suit_mm_pouce() {
        let mut app = test_app();
        app.vps_c.feed = 800.0;
        app.vps_c.safe_z = 5.0;
        app.follow_units();
        assert!(!app.vps_c.inch);
        app.settings.inch = true;
        app.follow_units();
        assert!(app.vps_c.inch, "VPS in inches too");
        assert!(
            (app.vps_c.feed - 800.0 / 25.4).abs() < 1e-9
                && (app.vps_c.safe_z - 5.0 / 25.4).abs() < 1e-9,
            "{:?}",
            app.vps_c
        );
        // nothing changes while the unit stays: the VPS page's own MM / INCH choice is kept
        app.vps_set_inch(false);
        app.follow_units();
        assert!(!app.vps_c.inch);
        app.settings.inch = false;
        app.follow_units();
        assert!(!app.vps_c.inch && (app.vps_c.feed - 800.0).abs() < 1e-9);
    }

    /// #28: once the report is sent, the REPORT window closes and the result stays
    /// visible in a banner.
    #[test]
    fn rapport_envoye_ferme_la_fenetre() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.report.open = true;
        app.report.title = "roulette".into();
        let (tx, rx) = std::sync::mpsc::channel();
        app.report.rx = Some(rx);
        tx.send(report::Progress::Done(Ok(report::Sent {
            url: "https://github.com/x/y/issues/31".into(),
            missing: vec![],
        })))
        .unwrap();
        app.poll_report(&ctx);
        assert!(!app.report.open, "window closed after the send");
        assert!(
            app.report_note
                .as_ref()
                .is_some_and(|n| n.url == "https://github.com/x/y/issues/31"),
            "link kept in the banner"
        );
        // (a failed send falls back to the browser form: not tested here, it would open a browser)
    }

    /// #29: LIST PROG, several programs ticked then deleted at once (after one confirmation).
    #[test]
    fn liste_prog_suppression_multiple() {
        let dir = std::env::temp_dir().join(format!("vanadium-lp-multi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a.nc", "b.nc", "c.nc"] {
            std::fs::write(dir.join(n), "G0 X1\nM30\n").unwrap();
        }
        let mut app = test_app();
        app.settings.prog_dir = dir.display().to_string();
        app.lp_scan();
        app.load_text("a.nc".into(), Some(dir.join("a.nc")), "G0 X1\nM30");
        app.lp_toggle_mark("a.nc");
        app.lp_toggle_mark("c.nc");
        app.lp_toggle_mark("b.nc");
        app.lp_toggle_mark("b.nc"); // untick
        assert_eq!(
            app.lp.marked.iter().cloned().collect::<Vec<_>>(),
            vec!["a.nc".to_string(), "c.nc".to_string()]
        );
        app.lp_ask_delete_marked();
        let c = app.confirm.take().expect("one confirmation");
        assert!(
            c.text.contains("a.nc") && c.text.contains("c.nc") && !c.text.contains("b.nc"),
            "{}",
            c.text
        );
        let ConfirmAct::DeleteMany(paths) = c.action else {
            panic!("DeleteMany")
        };
        app.lp_delete_many(&paths);
        assert!(
            !dir.join("a.nc").exists() && !dir.join("c.nc").exists() && dir.join("b.nc").exists()
        );
        assert!(app.lp.marked.is_empty());
        assert_eq!(
            app.lp
                .entries
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            vec!["b.nc"]
        );
        assert!(
            app.prog.as_ref().is_some_and(|p| p.path.is_none()),
            "MEMORY no longer linked to the deleted file"
        );
        // a ticked file removed from the folder by something else: no longer ticked
        app.lp_toggle_mark("b.nc");
        std::fs::remove_file(dir.join("b.nc")).unwrap();
        app.lp_scan();
        assert!(app.lp.marked.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #62: during a DRY RUN the running line follows the program into a custom macro
    /// (M1xx): SUBPROGRAM panel on its lines, its moves drawn done, like a normal run.
    #[test]
    fn dry_run_suit_le_sous_programme() {
        let ctx = egui::Context::default();
        let m = usermacro::UserMacro {
            num: 162,
            title: "carre".into(),
            body: "G1 Y10 F600\nG1 X20\nG1 Y0".into(),
        };
        usermacro::insert_global(m.clone());
        let mut app = sim_app(
            &ctx,
            "G21 G90\nG0 X0 Y0 Z1\nG1 X10 F600\nM162\nG1 X0 Y-10\nM30",
        );
        app.umacros.insert(162, m);
        app.settings.env_min = [-1000.0; 3];
        app.settings.env_max = [1000.0; 3];
        app.screen = Screen::Memory;
        app.homed = true;
        app.start_dry(5.0);
        assert!(app.streaming && app.dry_run == Some(5.0));
        let (mut lines, mut sub) = (vec![], None);
        let end = Instant::now() + Duration::from_secs(20);
        while app.streaming && Instant::now() < end {
            app.poll_events();
            app.tick_routine();
            app.refresh_sub_cache();
            if lines.last() != Some(&app.exec_line) {
                lines.push(app.exec_line);
            }
            if app.exec_line == Some(3) && sub.is_none() {
                sub = app.sub_info().map(|i| i.lines.len());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(lines.contains(&Some(3)), "macro line followed: {lines:?}");
        assert!(lines.contains(&Some(4)), "line after the macro: {lines:?}");
        assert_eq!(sub, Some(3), "SUBPROGRAM panel shows the macro lines");
        app.send(Cmd::Disconnect);
    }

    /// #61: DRY RUN → warm-up window (SKIP or warm-up done): nothing starts by itself and
    /// the next CYCLE START is the DRY RUN again from line 1, never the program at real Z.
    #[test]
    fn dry_run_garde_apres_rechauffement() {
        let ctx = egui::Context::default();
        for skip in [true, false] {
            let (mut app, rx) = dry_app("G21 G90\nG0 Z-1\nM30");
            app.settings.warmup_on = true;
            app.settings.warmup_after_h = 4.0;
            app.settings.spindle_max = 10000.0;
            app.shop.last_spindle = crate::shop::unix_now() - 5 * 3600;
            app.start_dry(5.0);
            let c = app.confirm.as_ref().expect("warm-up proposed");
            assert!(matches!(c.action, ConfirmAct::Warmup));
            assert!(c.text.contains("DRY RUN"), "{}", c.text);
            if skip {
                act(&mut app, &ctx, UiAct::WarmupSkip);
            } else {
                act(&mut app, &ctx, UiAct::Confirm(true));
                assert!(app.routine.is_some(), "warm-up running");
                app.cycle_start(); // during the warm-up: nothing
                app.routine = None; // warm-up finished
                app.shop.last_spindle = crate::shop::unix_now();
            }
            assert!(
                !app.streaming && sent_shift(&rx).is_none(),
                "nothing starts by itself"
            );
            app.cycle_start();
            assert_eq!(
                sent_shift(&rx),
                Some(5.0),
                "skip={skip}: DRY RUN again, Z raised"
            );
            // the run after it is a normal one
            app.streaming = false;
            app.cycle_start();
            assert_eq!(sent_shift(&rx), Some(0.0));
        }
        // another program loaded meanwhile: the DRY RUN was chosen for the old one
        let (mut app, rx) = dry_app("G21 G90\nG0 Z-1\nM30");
        app.settings.warmup_on = true;
        app.settings.warmup_after_h = 4.0;
        app.settings.spindle_max = 10000.0;
        app.shop.last_spindle = crate::shop::unix_now() - 5 * 3600;
        app.start_dry(5.0);
        act(&mut app, &ctx, UiAct::WarmupSkip);
        app.load_text("q.nc".into(), None, "G21 G90\nG0 Z-2\nM30");
        app.cycle_start();
        assert_eq!(sent_shift(&rx), Some(0.0), "new program: normal start");
        // same with MEMORY changed from EDIT
        let (mut app, rx) = dry_app("G21 G90\nG0 Z-1\nM30");
        app.settings.warmup_on = true;
        app.settings.warmup_after_h = 4.0;
        app.settings.spindle_max = 10000.0;
        app.shop.last_spindle = crate::shop::unix_now() - 5 * 3600;
        app.start_dry(5.0);
        act(&mut app, &ctx, UiAct::WarmupSkip);
        app.edit.text = "G21 G90\nG0 Z-3\nM30".into();
        app.edit.rev += 1;
        app.edit.last_change = Instant::now() - Duration::from_secs(1);
        app.sync_mem_from_edit();
        assert!(app.prog.as_ref().unwrap().raw[1].contains("Z-3"));
        app.cycle_start();
        assert_eq!(sent_shift(&rx), Some(0.0), "MEMORY changed: normal start");
        // CANCEL forgets it
        let (mut app, rx) = dry_app("G21 G90\nG0 Z-1\nM30");
        app.settings.warmup_on = true;
        app.settings.warmup_after_h = 4.0;
        app.settings.spindle_max = 10000.0;
        app.shop.last_spindle = crate::shop::unix_now() - 5 * 3600;
        app.start_dry(5.0);
        act(&mut app, &ctx, UiAct::Confirm(false));
        app.shop.last_spindle = crate::shop::unix_now();
        app.cycle_start();
        assert_eq!(sent_shift(&rx), Some(0.0));
    }

    /// #61: during a DRY RUN, DISTANCE TO GO in Z is against the raised move, not off
    /// by the offset: 0 at the end of the block.
    #[test]
    fn dry_run_distance_restante_z() {
        let (mut app, _rx) = dry_app("G21 G90\nG0 X0 Y0 Z1\nG1 Z-2 F100\nM30");
        app.streaming = true;
        app.dry_run = Some(5.0);
        app.exec_seg = 1;
        app.exec_line = Some(2);
        let (_, e) = app.active_move().expect("active move");
        assert_eq!(e, [0.0, 0.0, -2.0]);
        app.st.wpos = [0.0, 0.0, 3.0]; // end of the block, 5 mm higher
        let d = e[2] - app.prog_pos()[2];
        assert!(d.abs() < 1e-9, "Z to go at the end: {d}");
        app.dry_run = None;
        app.st.wpos = [0.0, 0.0, -2.0];
        assert!(
            (e[2] - app.prog_pos()[2]).abs() < 1e-9,
            "normal run unchanged"
        );
    }

    /// #31 DRY RUN: connected app with this program in MEMORY, wide travel.
    fn dry_app(prog: &str) -> (App, std::sync::mpsc::Receiver<Cmd>) {
        let mut app = test_app();
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.st.state = "Idle".into();
        app.settings.env_min = [-1000.0; 3];
        app.settings.env_max = [1000.0; 3];
        app.screen = Screen::Memory;
        app.load_text("p.nc".into(), None, prog);
        (app, rx)
    }

    fn sent_shift(rx: &std::sync::mpsc::Receiver<Cmd>) -> Option<f64> {
        rx.try_iter().find_map(|c| {
            if let Cmd::StartFile { z_shift, .. } = c {
                Some(z_shift)
            } else {
                None
            }
        })
    }

    /// G47 (#26): the serial number goes with the program, the next one comes back.
    #[test]
    fn serie_envoyee_et_enregistree() {
        let (mut app, rx) = dry_app("G21G90\nG47P1(####)X0Y0J5R2Z-0.2F300\nM30");
        app.settings.serial = 41;
        app.start_file(0, vec![], 0);
        let serial = rx.try_iter().find_map(|c| {
            if let Cmd::StartFile { serial, .. } = c {
                Some(serial)
            } else {
                None
            }
        });
        assert_eq!(serial, Some(41));
        app.on_event(Event::Serial(42));
        assert_eq!(app.settings.serial, 42);
    }

    /// M6 to a tool that is not in the TOOL table: the program waits for the operator.
    /// Cancel = program stopped; OK = the tool change goes on, without length (G49).
    #[test]
    fn m6_outil_hors_table() {
        let ctx = egui::Context::default();
        for ok in [false, true] {
            let mut app = sim_app(&ctx, "G21\nT7 M6\nG0 X1\nM30");
            app.homed = true;
            assert!(app.tool_h(7).is_none());
            app.cycle_start();
            assert!(
                pump(&mut app, &ctx, 10, |a| matches!(
                    a.confirm.as_ref().map(|c| &c.action),
                    Some(ConfirmAct::MissingTool { tool: 7, .. })
                )),
                "stop at the M6"
            );
            act(&mut app, &ctx, UiAct::Confirm(ok));
            if ok {
                assert!(app.routine.is_some(), "tool change goes on");
                assert!(app.history.iter().any(|h| h.text.contains("continué")));
            } else {
                assert!(pump(&mut app, &ctx, 5, |a| !a.streaming), "program stopped");
                assert!(app.routine.is_none());
            }
            app.send(Cmd::Disconnect);
        }
    }

    /// RESTART starts with G53 G0 Z (safe Z): refused without homing, also when it is lost
    /// while the window is open; homing disabled ($22=0): a warning in the window.
    #[test]
    fn restart_sans_homing() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21\nG0 X1\nG0 X2\nM30");
        app.restart_line = 2;
        app.homed = false;
        app.grbl.insert(22, 1.0);
        app.prepare_restart();
        assert!(app.confirm.is_none(), "refused");
        assert!(app.start_note.is_some(), "the reason is shown");

        app.homed = true;
        app.prepare_restart();
        let c = app.confirm.as_ref().expect("homed: window");
        assert!(!c.text.contains("$22=0"), "{}", c.text);
        app.homed = false;
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(!app.streaming, "homing lost meanwhile: refused");

        app.grbl.insert(22, 0.0);
        app.prepare_restart();
        let c = app.confirm.as_ref().expect("$22=0: window");
        assert!(c.text.contains("$22=0"), "{}", c.text);
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(app.streaming, "$22=0: runs once confirmed");
        app.send(Cmd::Disconnect);
    }

    /// RESTART after a G53 / G28: refused while an axis is unknown, the message names the
    /// next line that works.
    #[test]
    fn restart_apres_g53() {
        let ctx = egui::Context::default();
        let mut app = sim_app(
            &ctx,
            "G21 G90\nG1 Z-5 F100\nG53 G0 Z0\nG0 X100 Y80\nG0 Z5\nG1 X0\nM30",
        );
        app.homed = true;
        app.restart_line = 3;
        app.prepare_restart();
        assert!(app.confirm.is_none(), "refused");
        let m = app.start_note.take().expect("the reason is shown").0;
        assert!(m.contains("Z") && m.contains("ligne 6"), "{m}");
        app.restart_line = 5;
        app.prepare_restart();
        assert!(app.confirm.is_some(), "Z given again: allowed");
        app.send(Cmd::Disconnect);
    }

    /// Return after FEED HOLD + JOG without homing: the safe Z of the settings means
    /// nothing, the first move never goes under the tool.
    #[test]
    fn retour_feed_hold_sans_homing() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21 G90\nG1 X50 F100\nM30");
        app.settings.safe_z = -2.0;
        app.settings.pause_clear = 5.0;
        app.settings.env_max[2] = 0.0;
        app.st.mpos = [0.0, 0.0, 30.0]; // powered up low: Z is positive
        let first = |app: &mut App, homed: bool, at: f64| {
            app.homed = homed;
            app.grbl.insert(22, 1.0);
            app.hold_cycle_start(None, 1, [10.0, 0.0, -1.0], at, "G1X50F100".into());
            let c = app.confirm.take().expect("window");
            let ConfirmAct::HoldReturn { pre, .. } = c.action else {
                panic!("return")
            };
            (pre[1].clone(), c.text.contains('⚠'))
        };
        assert_eq!(first(&mut app, true, 20.0), ("G53G0Z-2.000".into(), false));
        assert_eq!(first(&mut app, false, 20.0), ("G53G0Z30.000".into(), true));
        app.st.mpos[2] = -40.0; // zero at the top: the whole clearance
        assert_eq!(first(&mut app, false, -40.0).0, "G53G0Z-35.000");
        app.send(Cmd::Disconnect);
    }

    /// #76: the hold ended (CYCLE START on the machine) while the window was open: CONFIRM
    /// must not reset a running program. Spindle and coolant off: nothing to ask.
    #[test]
    fn feed_hold_jog_confirmation() {
        let ctx = egui::Context::default();
        for (prog, asks) in [
            ("G21 G90\nS1000 M3\nG1 X50 F100\nM30", true),
            ("G21 G90\nG1 X50 F100\nM30\n", false),
        ] {
            let mut app = test_app();
            let (tx, rx) = std::sync::mpsc::channel();
            app.tx = Some(tx);
            app.load_text("p.nc".into(), None, prog);
            app.streaming = true;
            app.exec_line = Some(if asks { 2 } else { 1 });
            app.st.state = "Hold".into();
            app.st.sub = "0".into();
            app.st.wpos = [10.0, 0.0, 0.0];
            let _ = rx.try_iter().count();
            let reset = || rx.try_iter().any(|c| matches!(c, Cmd::SoftReset));
            assert!(!app.jog_gate());
            assert_eq!(app.confirm.is_some(), asks);
            assert_eq!(reset(), !asks);
            if asks {
                app.st.state = "Run".into();
                act(&mut app, &ctx, UiAct::Confirm(true));
                assert!(!reset() && app.op_pause.is_none(), "program left alone");
            }
        }
    }

    /// M6 whose macro moves in machine coordinates, without homing: program stopped;
    /// $22=0: asked. NEXT TOOL follows the same rule, a macro without G53 is free.
    #[test]
    fn m6_sans_homing() {
        let ctx = egui::Context::default();
        let asked = |a: &App| {
            matches!(
                a.confirm.as_ref().map(|c| &c.action),
                Some(ConfirmAct::ToolChangeNoHome { tool: 7, .. })
            )
        };
        let start = |s22: f64| {
            let mut app = sim_app(&ctx, "G21\nS1000 M3\nM8\nT7 M6\nG0 X1\nM30");
            app.tools.push(config::Tool {
                num: 7,
                desc: "fraise".into(),
                dia: 6.0,
                h: 0.0,
                flutes: 2,
                material: "Carbure".into(),
                dia_wear: 0.0,
                h_wear: 0.0,
                cut_len: 0.0,
                stick: 0.0,
            });
            app.homed = false;
            app.grbl.insert(22, s22);
            app
        };
        let mut app = start(1.0);
        app.cycle_start();
        assert!(app.streaming);
        assert!(pump(&mut app, &ctx, 10, |a| !a.streaming), "stopped");
        assert!(app.routine.is_none() && app.confirm.is_none());
        assert!(app.start_note.is_some(), "the reason is shown");
        assert!(
            pump(&mut app, &ctx, 5, |a| a.st.spindle == 0.0
                && !a.st.acc.contains('F')),
            "spindle and coolant stopped"
        );
        act(&mut app, &ctx, UiAct::ToolChange(7));
        assert!(app.routine.is_none(), "button refused too");
        app.macros
            .insert("m6", (String::new(), Some("M5\nPROMPT T{T}\n".into())));
        act(&mut app, &ctx, UiAct::ToolChange(7));
        assert!(app.routine.is_some(), "no machine move: allowed");
        app.send(Cmd::Disconnect);

        for ok in [false, true] {
            let mut app = start(0.0);
            app.cycle_start();
            assert!(pump(&mut app, &ctx, 10, asked), "asked");
            assert!(app.routine.is_none(), "nothing moves before the answer");
            act(&mut app, &ctx, UiAct::Confirm(ok));
            assert_eq!(app.routine.is_some(), ok);
            if !ok {
                assert!(pump(&mut app, &ctx, 5, |a| !a.streaming), "stopped");
            }
            app.send(Cmd::Disconnect);
        }
    }

    /// PROBE with a back-off below 0: refused, nothing is sent to the board.
    #[test]
    fn palpage_recul_negatif_refuse() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21\nM30");
        app.settings.probe.backoff = -2.0;
        app.probe_kind = ProbeKind::SurfaceZ;
        app.run_probe();
        assert!(app.routine.is_none());
        assert!(
            app.history.iter().any(|h| h.text.contains("refusé")),
            "{:?}",
            app.history
        );
    }

    /// A line refused by the board in a routine (here a typo in PROBE START) stops the
    /// routine and holds the lines already sent: the plunge after it never runs.
    #[test]
    fn erreur_dans_une_routine_arrete_tout() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21\nM30");
        app.send(Cmd::Line("G10L2P1X0Y0Z0".into()));
        app.send(Cmd::Line("G53G0X-100Y-100Z-20".into()));
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"
            && (a.st.mpos[2] + 20.0).abs() < 1e-3));
        let m = "G90 G0 Z-21\nG70\nG0 Z-80\n";
        app.macros.insert("probe_start", (m.into(), Some(m.into())));
        app.probe_kind = ProbeKind::SurfaceZ;
        app.run_probe();
        assert!(
            pump(&mut app, &ctx, 5, |a| a.routine.is_none()),
            "routine stopped"
        );
        pump(&mut app, &ctx, 3, |_| false);
        assert!(app.held_stop);
        assert!(app.st.mpos[2] > -60.0, "plunge held: {:?}", app.st.mpos);
        app.cycle_start();
        pump(&mut app, &ctx, 2, |_| false);
        assert!(
            app.st.mpos[2] > -60.0,
            "CYCLE START refused: {:?}",
            app.st.mpos
        );
        assert!(refusal(&app).contains("RESET d'abord"), "{}", refusal(&app));
    }

    /// Message of a refusal in the top zone, on the page shown ("" = none).
    pub(super) fn refusal(app: &App) -> String {
        app.notes()
            .into_iter()
            .find(|n| n.kind == NoteKind::StartRefused)
            .map_or(String::new(), |n| n.text)
    }

    /// Counters and history both unreadable: both named in the top zone.
    #[test]
    fn fichiers_illisibles_affiches() {
        let mut app = test_app();
        app.show_unreadable(&[]);
        assert_eq!(refusal(&app), "");
        app.show_unreadable(&["d/atelier.txt".into(), "d/historique.csv".into()]);
        let m = refusal(&app);
        assert!(
            m.contains("atelier-illisible.txt") && m.contains("historique-illisible.csv"),
            "{m}"
        );
    }

    /// $13=1 (reports in inches): positions, origins and the probe are turned into mm on
    /// arrival; a Z probing writes the same origin as with $13=0 (it was 25.4 times too small).
    #[test]
    fn palpage_rapports_en_pouces() {
        let ctx = egui::Context::default();
        let mut z0 = vec![];
        for unit in ["$13=0", "$13=1"] {
            let mut app = sim_app(&ctx, "G21\nM30");
            app.send(Cmd::Line(unit.into()));
            app.send(Cmd::Line("G10L2P1X0Y0Z0".into()));
            app.send(Cmd::Line("G53G0X-100Y-100Z-20".into()));
            assert!(
                pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"
                    && (a.st.mpos[2] + 20.0).abs() < 0.03
                    && (a.st.mpos[0] + 100.0).abs() < 0.03),
                "{unit}: {:?}",
                app.st.mpos
            );
            assert_eq!(
                app.grbl.get(&13),
                Some(&if unit == "$13=1" { 1.0 } else { 0.0 })
            );
            app.probe_kind = ProbeKind::SurfaceZ;
            app.run_probe();
            assert!(
                pump(&mut app, &ctx, 20, |a| a.routine.is_none()),
                "{unit}: routine"
            );
            app.send(Cmd::Hidden("$#".into()));
            assert!(pump(&mut app, &ctx, 3, |a| a
                .offsets
                .get("G54")
                .is_some_and(|o| o[2] != 0.0)));
            z0.push(app.offsets["G54"][2]);
        }
        assert!((z0[0] - z0[1]).abs() < 0.05, "{z0:?}");
    }

    /// VIEW EMULATION and the sub-line panel show the number really engraved.
    #[test]
    fn g47_emulation_avec_le_numero() {
        let l = "G47P1(##)X0Y0J5R2Z-0.2F300";
        let want = |n: u32| {
            crate::engrave::develop(
                l,
                &crate::engrave::Ctx {
                    serial: n,
                    feed: None,
                    inch: false,
                    g91: false,
                    ..Default::default()
                },
            )
            .unwrap()
            .lines
        };
        let (mut app, _rx) = dry_app(&format!("{l}\n{l}\nM30"));
        let ctx = egui::Context::default();
        app.settings.serial = 42;
        app.edit.text = format!("{l}\n{l}\nM30");
        act(&mut app, &ctx, UiAct::ViewEmulation);
        assert_eq!(
            app.emu_view
                .as_ref()
                .and_then(|(_, r)| r.as_ref().ok())
                .map(|e| e.lines.clone()),
            Some(want(42))
        );
        app.start_file(0, vec![], 0);
        app.settings.serial = 43; // Event::Serial after the 1st one
        app.acked = 1;
        app.exec_line = Some(1); // the 2nd G47 found on the path
        app.refresh_sub_cache();
        assert_eq!(
            app.sub_cache
                .as_ref()
                .and_then(|c| c.2.as_ref())
                .map(|e| e.lines.clone()),
            Some(want(43)),
            "2nd line: 43"
        );
        // next part: started again with the new number, nothing kept from the last run
        app.settings.serial = 50;
        app.start_file(0, vec![], 0);
        app.acked = 1;
        app.exec_line = Some(1);
        app.refresh_sub_cache();
        assert_eq!(
            app.sub_cache
                .as_ref()
                .and_then(|c| c.2.as_ref())
                .map(|e| e.lines.clone()),
            Some(want(51))
        );
    }

    /// The DRY RUN window's START: offset remembered, program sent shifted.
    #[test]
    fn dry_run_depuis_la_fenetre() {
        let ctx = egui::Context::default();
        let (mut app, rx) = dry_app("G21 G90\nG0 Z5\nM30");
        act(&mut app, &ctx, UiAct::DryRun(7.0));
        assert_eq!(app.settings.dry_z, 7.0);
        assert_eq!(sent_shift(&rx), Some(7.0));
    }

    /// DRY RUN → travel warning → CANCEL → RESTART at line 1: the restart is a normal run.
    #[test]
    fn dry_run_annule_pas_de_fuite() {
        let ctx = egui::Context::default();
        let (mut app, rx) = dry_app("G21 G90\nG0 Z-1\nM30");
        app.settings.env_max[2] = 0.0;
        app.start_dry(5.0);
        assert!(app.confirm.is_some(), "travel warning");
        act(&mut app, &ctx, UiAct::Confirm(false));
        app.start_file(0, vec!["G21".into(), "G90".into()], 0);
        assert_eq!(
            sent_shift(&rx),
            Some(0.0),
            "the cancelled DRY RUN must not leak into the restart"
        );
    }

    #[test]
    fn dry_run_refuse_palpage() {
        let (mut app, rx) = dry_app("G21 G90\nG38.2 Z-10 F50\nG10 L20 P1 Z0\nM30");
        app.start_dry(5.0);
        assert!(!app.streaming && sent_shift(&rx).is_none(), "refused");
        assert!(
            app.history.iter().any(|h| h.text.contains("G38")),
            "reason given"
        );
    }

    /// Audit 2026-12-03: program stopped by a FEED HOLD on error:X → CYCLE START does not
    /// run the lines left in the controller; RESET clears it, and a normal Hold resumes.
    #[test]
    fn erreur_cycle_start_refuse_avant_reset() {
        let (mut app, rx) = dry_app("G21 G90\nG0 X5\nM30");
        app.streaming = true;
        app.on_event(Event::FileEnd {
            ok: false,
            msg: format!("Programme arrêté {} : error:22 à la ligne 2", link::HELD),
        });
        app.st.state = "Hold".into();
        app.cycle_start();
        assert!(
            !rx.try_iter()
                .any(|c| matches!(c, Cmd::Realtime(b) if b == rt::CYCLE_START)),
            "buffered lines not resumed"
        );
        app.on_event(Event::Reset);
        app.st.state = "Hold".into();
        app.cycle_start();
        assert!(rx
            .try_iter()
            .any(|c| matches!(c, Cmd::Realtime(b) if b == rt::CYCLE_START)));
    }

    /// #77: safety door: CYCLE START resumes only once it is closed, never after an error,
    /// and before a tool change prompt or a single block goes on.
    #[test]
    fn porte_cycle_start() {
        let (mut app, rx) = dry_app("G21 G90\nG0 X5\nM30");
        app.streaming = true;
        app.on_event(status_of("Run"));
        assert_eq!(app.door_text(), None);
        let press = |app: &mut App, sub: &str| {
            app.on_event(Event::Status(Status {
                state: "Door".into(),
                sub: sub.into(),
                ..Default::default()
            }));
            assert!(rx.try_iter().next().is_none(), "nothing sent by itself");
            app.cycle_start();
            let sent: Vec<Cmd> = rx.try_iter().collect();
            let resumed = sent
                .iter()
                .any(|c| matches!(c, Cmd::Realtime(b) if *b == rt::CYCLE_START));
            assert_eq!(sent.len(), resumed as usize, "nothing else sent");
            resumed
        };
        for sub in ["1", "2", "3", "4"] {
            assert!(!press(&mut app, sub), "Door:{sub}");
        }
        assert!(press(&mut app, "0"), "closed");
        app.screen = Screen::Jog;
        assert!(press(&mut app, "0"), "from any page, like a hold");
        app.paused = true;
        assert!(press(&mut app, "0") && app.paused, "single block waits");
        app.paused = false;
        app.start_routine("M6".into(), vec![], false);
        app.routine.as_mut().unwrap().wait = Wait::Prompt("T2".into());
        assert!(press(&mut app, "0"));
        assert!(
            matches!(app.routine.as_ref().unwrap().wait, Wait::Prompt(_)),
            "the prompt waits for the next CYCLE START"
        );
        app.held_stop = true;
        assert!(!press(&mut app, "0"), "stopped on an error: RESET first");
    }

    /// Audit 2026-12-03: a G10 / G92 / G38 inside a called macro refuses the DRY RUN
    /// (its Z would be shifted too), like a subprogram call (content unknown).
    #[test]
    fn dry_run_refuse_macro_et_sous_programme() {
        let (mut app, rx) = dry_app("G21 G90\nG0 X0 Y0 Z10\nM101\nM30");
        app.umacros.insert(
            101,
            usermacro::UserMacro {
                num: 101,
                title: "origine".into(),
                body: "G0 X5 (ok)\nG10 L2 P1 Z-50".into(),
            },
        );
        app.start_dry(5.0);
        assert!(!app.streaming && sent_shift(&rx).is_none(), "refused");
        assert!(
            app.history
                .iter()
                .any(|h| h.text.contains("M101") && h.text.contains("G10")),
            "reason given"
        );
        // same macro without G10: accepted
        // same macro without G10: no reason to refuse (the global macro set used by the
        // program check is not filled in the tests, so the start itself isn't run here)
        app.umacros.get_mut(&101).unwrap().body = "G0 X5".into();
        assert_eq!(app.dry_block(), None, "accepted");

        let (mut app, rx) = dry_app("G21 G90\nG65 P100\nM30");
        app.start_dry(5.0);
        assert!(!app.streaming && sent_shift(&rx).is_none(), "G65 refused");
    }

    #[test]
    fn dry_run_course() {
        let (mut app, _rx) = dry_app("G21 G90\nG0 Z-1\nM30");
        app.settings.env_max[2] = 0.0;
        assert!(app.limit_check_dz(0.0).is_none());
        assert!(
            app.limit_check_dz(5.0).is_some_and(|w| w.contains('Z')),
            "Z max + 5 above the travel"
        );
    }

    /// Each work offset is checked with its own zero, whatever the active one.
    #[test]
    fn course_avec_g55() {
        let prog = "G21 G90\nG54 G0 X10 Y10 Z5\nG55\nG0 X10 Y10\nG81 X20 Y10 Z-1 R5 F100\nG80\nM30";
        let (mut app, _rx) = dry_app(prog);
        app.settings.env_min = [-300.0, -300.0, -100.0];
        app.settings.env_max = [0.0; 3];
        app.offsets.insert("G54".into(), [-200.0, -200.0, -50.0]);
        app.offsets.insert("G55".into(), [-100.0, -200.0, -50.0]);
        for (active, wco) in [("G54", -200.0), ("G55", -100.0)] {
            app.modal.words = vec!["G0".into(), active.into()];
            app.st.wco = [wco, -200.0, -50.0];
            assert_eq!(app.limit_check(), None, "{active} active: all inside");
        }
        // G55 too far right: seen from G54 too, and named
        app.offsets.insert("G55".into(), [-15.0, -200.0, -50.0]);
        app.modal.words = vec!["G54".into()];
        app.st.wco = [-200.0, -200.0, -50.0];
        let w = app.limit_check().expect("over the travel");
        assert!(w.contains("X (G55)") && w.lines().count() == 1, "{w}");
        // G54 never used by the program: its zero does not count
        app.load_text("p.nc".into(), None, "G21 G90\nG55 G0 X10 Y10\nM30");
        app.offsets.insert("G55".into(), [-100.0, -200.0, -50.0]);
        app.offsets.insert("G54".into(), [0.0; 3]);
        app.st.wco = [0.0; 3];
        assert_eq!(app.limit_check(), None);
    }

    #[test]
    fn dry_run_reset_normal() {
        let (mut app, rx) = dry_app("G21 G90\nG0 Z5\nM30");
        app.start_dry(5.0);
        assert_eq!(sent_shift(&rx), Some(5.0));
        assert_eq!(app.dry_run, Some(5.0));
        assert!(app.history.iter().any(|h| h.text.contains("DRY RUN")));
        app.on_event(Event::Reset);
        app.streaming = false;
        assert_eq!(app.dry_run, None);
        app.cycle_start();
        assert_eq!(
            sent_shift(&rx),
            Some(0.0),
            "normal CYCLE START after the RESET"
        );
    }

    #[test]
    fn dry_run_pas_de_piece() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21 G91\nG1 X1 F3000\nG1 X-1\nM30");
        app.settings.env_min = [-1000.0; 3];
        app.settings.env_max = [1000.0; 3];
        let parts = app.shop.parts;
        app.start_dry(5.0);
        assert!(pump(&mut app, &ctx, 10, |a| !a.streaming), "end");
        assert_eq!(app.shop.parts, parts, "a dry run is not a part");
        assert_eq!(app.dry_run, None);
    }

    /// #50: a failed check at start-up goes to the console (it was silent on Debian
    /// without curl), with what to do.
    #[test]
    fn verification_impossible_dans_la_console() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.upd.started = true;
        let (tx, rx) = std::sync::mpsc::channel();
        app.upd.checking = Some(rx);
        tx.send(Err("gh: No such file or directory (os error 2) / curl: No such file or directory (os error 2)".into())).unwrap();
        app.poll_update(&ctx);
        assert!(
            app.console
                .iter()
                .any(|l| l.contains("Vérification impossible")
                    && l.contains("sudo apt install curl")),
            "{:?}",
            app.console
        );
    }

    fn latest(version: &str, notes: &str) -> update::Latest {
        update::Latest {
            tag: format!("v{version}"),
            version: version.into(),
            asset: None,
            size: None,
            notes: notes.into(),
        }
    }

    /// #50: first start of a new version: its release notes once.
    #[test]
    fn nouveautes_une_fois() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.upd.started = true;
        app.settings.seen_version = "0.0.1".into();
        let check = |app: &mut App, l: update::Latest| {
            let (tx, rx) = std::sync::mpsc::channel();
            app.upd.checking = Some(rx);
            tx.send(Ok(l)).unwrap();
            app.poll_update(&ctx);
        };
        // a newer release on GitHub (build not released yet): not this version's notes
        check(&mut app, latest("999.0.0", "## Plus tard"));
        assert!(app.whats_new.is_none() && app.settings.seen_version == "0.0.1");
        // this version's release: its notes, marked as seen
        check(
            &mut app,
            latest(update::VERSION, "## Nouveautés\n- **G47**"),
        );
        assert_eq!(app.whats_new.as_deref(), Some("## Nouveautés\n- **G47**"));
        assert_eq!(app.settings.seen_version, update::VERSION);
        app.whats_new = None; // OK
        check(&mut app, latest(update::VERSION, "## Nouveautés"));
        assert!(app.whats_new.is_none(), "shown once");
    }

    /// Update: the steps and the download progress are shown; a failure stays on screen
    /// with what to do.
    #[test]
    fn mise_a_jour_progression_et_echec() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.upd.started = true;
        let (tx, rx) = std::sync::mpsc::channel();
        app.upd.installing = Some(rx);
        tx.send(update::Progress::Step {
            text: "Téléchargement".into(),
            frac: Some(0.5),
        })
        .unwrap();
        app.poll_update(&ctx);
        assert_eq!(
            app.upd.step.as_ref().map(|(t, f)| (t.as_str(), *f)),
            Some(("Téléchargement", Some(0.5)))
        );
        tx.send(update::Progress::Done(Err(
            "curl: (6) Could not resolve host: github.com".into(),
        )))
        .unwrap();
        app.poll_update(&ctx);
        assert!(app.upd.installing.is_none());
        let f = app.upd.failed.as_deref().expect("failure kept on screen");
        assert!(
            f.contains("Could not resolve") && f.contains("internet"),
            "{f}"
        );
    }

    /// WiFi board over the network: no streaming (SD only); Ethernet and USB stream.
    #[test]
    fn pas_de_streaming_en_wifi() {
        let mut app = test_app();
        let (tx, _rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.load_text("p.nc".into(), None, "G0 X1\nM30");
        app.port = TCP_PORT.to_string();
        app.caps =
            Capabilities::from_lines(["[VER:3.7 FluidNC v3.7.8 (esp32-wifi) :]", "[OPT:PHS]"]);
        app.start_file(0, vec![], 0);
        assert!(!app.streaming, "WiFi: blocked");
        assert!(app.history.iter().any(|h| h.text.contains("WiFi")));
        // same board on USB: allowed
        app.port = "/dev/ttyUSB0".into();
        app.start_file(0, vec![], 0);
        assert!(app.streaming);
        // grblHAL on Ethernet: allowed
        app.streaming = false;
        app.port = TCP_PORT.to_string();
        app.caps = Capabilities::from_lines([
            "[VER:1.1f.20240101:]",
            "[NEWOPT:ENUMS,ETH]",
            "[FIRMWARE:grblHAL]",
        ]);
        app.start_file(0, vec![], 0);
        assert!(app.streaming);
    }

    /// Connected to the simulator, unlocked, with this program in MEMORY.
    fn sim_app(ctx: &egui::Context, prog: &str) -> App {
        let mut app = test_app();
        app.port = SIM_PORT.to_string();
        app.know_mill();
        app.connect(ctx);
        assert!(
            pump(&mut app, ctx, 10, |a| a.caps.rx_buffer > 0
                && a.st.state != "Déconnecté"),
            "sim"
        );
        app.send(Cmd::Line("$X".into()));
        assert!(pump(&mut app, ctx, 5, |a| a.st.state == "Idle"));
        app.load_text("piece.nc".into(), None, prog);
        app
    }

    /// #40: the text in the board wins over the last time, a board without text takes the
    /// known type back (text written again), an unknown one is asked, the owner's text stays.
    #[test]
    fn identification_de_la_machine() {
        use config::MachineType::{Lathe, Mill, Plasma};
        let caps = |l: &[&str]| Capabilities::from_lines(l.iter().copied());
        let (tx, rx) = std::sync::mpsc::channel();
        let mut app = test_app();
        app.tx = Some(tx);
        app.port = SIM_PORT.to_string();
        app.grbl_ready = true;
        let sent = || -> Vec<String> {
            rx.try_iter()
                .filter_map(|c| match c {
                    Cmd::Line(l) => Some(l),
                    _ => None,
                })
                .collect()
        };
        // unknown board: asked; the answer is written in it
        app.caps = caps(&["[VER:1.1h.20190825:]"]);
        app.identify_machine();
        assert!(app.settings.machine.is_none() && app.ask_machine() && sent().is_empty());
        app.set_machine(Plasma, false);
        assert_eq!(sent(), ["$I=VANADIUM:PLASMA"]);
        // reflashed: known board, text written again without asking
        app.settings.machine = Some(Mill);
        app.caps = caps(&["[VER:1.1h.20190825:]"]);
        app.identify_machine();
        assert_eq!(app.settings.machine, Some(Plasma));
        assert_eq!(sent(), ["$I=VANADIUM:PLASMA"]);
        // the board says something else: it wins
        app.caps = caps(&["[VER:1.1h.20190825:VANADIUM:MILL]"]);
        app.identify_machine();
        assert_eq!(app.settings.machine, Some(Mill));
        assert!(sent().is_empty());
        // text of the owner: kept, replaced only on request
        app.machines.clear();
        app.caps = caps(&["[VER:1.1h.20190825:ATELIER 3]"]);
        app.identify_machine();
        assert_eq!(app.settings.machine, Some(Mill));
        app.set_machine(Plasma, false);
        assert!(sent().is_empty(), "owner's text kept");
        app.set_machine(Plasma, true);
        assert_eq!(sent(), ["$I=VANADIUM:PLASMA"]);
        // FluidNC has its own command; grblHAL in lathe mode says it itself
        app.caps = caps(&["[VER:3.7 FluidNC v3.7.8 (esp32-wifi) :]"]);
        app.set_machine(Plasma, false);
        assert_eq!(sent(), ["$Firmware/Build=VANADIUM:PLASMA"]);
        app.caps = caps(&["[VER:1.1f.20240101:]", "[NEWOPT:ENUMS,LATHE]"]);
        app.identify_machine();
        assert_eq!(app.settings.machine, Some(Lathe));
        assert!(sent().is_empty());
    }

    /// Each simulator keeps the text and gives it back in `$I`.
    #[test]
    fn texte_garde_par_les_simulateurs() {
        for port in [SIM_PORT, SIM_HAL_PORT]
            .into_iter()
            // the lathe board says it by itself, never asked (`tour_simulateur`)
            .chain(
                link::SIM_FAMILY
                    .iter()
                    .filter(|(_, k)| *k != crate::sim::SimKind::HalLathe)
                    .map(|(n, _)| *n),
            )
        {
            let ctx = egui::Context::default();
            let mut app = test_app();
            app.port = port.to_string();
            app.connect(&ctx);
            assert!(
                pump(&mut app, &ctx, 10, |a| a.ask_machine()),
                "{port}: asked"
            );
            app.set_machine(config::MachineType::Plasma, false);
            app.caps.build.clear();
            app.send(Cmd::Line("$I".into()));
            assert!(
                pump(&mut app, &ctx, 5, |a| {
                    a.console
                        .iter()
                        .any(|l| l.contains("[VER:") && l.contains("VANADIUM:PLASMA"))
                }),
                "{port}"
            );
        }
    }

    /// Lathe tools measured by touch: the work zero follows the tool, and a program never
    /// starts with the zero of another one.
    #[test]
    fn tour_mesure_outils() {
        let hal = link::SIM_FAMILY
            .iter()
            .find(|(_, k)| *k == crate::sim::SimKind::HalLathe)
            .unwrap()
            .0;
        for port in [hal, SIM_PORT] {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            style_ctx(&ctx);
            let mut app = test_app();
            app.port = port.to_string();
            app.connect(&ctx);
            assert!(pump(&mut app, &ctx, 10, |a| a.grbl_ready
                && !a.offsets.is_empty()
                && a.st.state != "Déconnecté"));
            app.set_machine(config::MachineType::Lathe, true);
            app.splash_done = true;
            app.send(Cmd::Line("$X".into()));
            app.send(Cmd::Line("G10L2P1X-150Y0Z-50".into()));
            app.send(Cmd::Hidden("$#".into()));
            let row = |a: &App| {
                let v = a.offsets["G54"];
                [v[0], v[2]]
            };
            let settled = |a: &App, x: f64, z: f64| {
                let near = |v: f64, w: f64| (v - w).abs() < 2e-3;
                let r = row(a);
                a.st.state == "Idle"
                    && a.alarm.is_none()
                    && (near(r[0], x) && near(r[1], z))
                    && (near(a.st.wco[0], x) && near(a.st.wco[2], z))
            };
            assert!(
                pump(&mut app, &ctx, 5, |a| settled(a, -150.0, -50.0)),
                "{port}"
            );
            let m = app.st.mpos;
            let (mx, mz) = (m[0], m[2]);
            // homing needed, and a diameter
            app.turn_measure(0, 20.0);
            assert!(app.settings.turn_zero.is_none() && refusal(&app).contains("homing"));
            app.homed = true;
            app.turn_measure(0, 0.0);
            assert!(app.settings.turn_zero.is_none());
            // T1: Ø 20 then the face
            app.turn_measure(0, 20.0);
            assert!(pump(&mut app, &ctx, 5, |a| settled(a, mx - 10.0, -50.0)));
            app.turn_measure(1, 0.0);
            assert!(pump(&mut app, &ctx, 5, |a| settled(a, mx - 10.0, mz)));
            app.load_text("t.nc".into(), None, "G0 X40 Z2\nM30");
            assert_eq!(app.lathe_block(), None);
            // T2, not measured: nothing moves, the program is refused
            app.turn_use(1);
            assert_eq!((app.settings.turn_sel, row(&app)), (1, [mx - 10.0, mz]));
            app.start_file(0, vec![], 0);
            assert!(!app.streaming && refusal(&app).contains("T2"), "{port}");
            // T2 touches Ø 30 and a shoulder at Z-5, from the same place
            app.turn_measure(0, 30.0);
            assert!(pump(&mut app, &ctx, 5, |a| settled(a, mx - 15.0, mz)));
            assert!(app.lathe_block().unwrap().contains('Z'), "X alone");
            app.turn_measure(1, -5.0);
            assert!(pump(&mut app, &ctx, 5, |a| settled(a, mx - 15.0, mz + 5.0)));
            assert_eq!(app.lathe_block(), None);
            // back and forth
            app.turn_use(0);
            assert!(pump(&mut app, &ctx, 5, |a| settled(a, mx - 10.0, mz)));
            // new part: Z zero set by hand with T1 only, T2 follows
            app.send(Cmd::Line("G10L2P1Z-60".into()));
            app.send(Cmd::Hidden("$#".into()));
            assert!(pump(&mut app, &ctx, 5, |a| settled(a, mx - 10.0, -60.0)));
            app.turn_use(1);
            assert!(pump(&mut app, &ctx, 5, |a| settled(a, mx - 15.0, -55.0)));
            assert_eq!(app.lathe_block(), None);
            // the program asks for another tool, or another work offset
            app.load_text("t.nc".into(), None, "T101\nG0 X40 Z2\nM30");
            assert!(app.lathe_block().unwrap().contains("T1"));
            app.load_text("t.nc".into(), None, "G55 G0 X40 Z2\nM30");
            assert!(app.lathe_block().unwrap().contains("G55"));
            app.load_text("t.nc".into(), None, "T202\nG54 G0 X40 Z2\nM30");
            assert_eq!(app.lathe_block(), None);
            // zero set by hand with T3, not measured: its Z can't be linked to the others
            app.turn_use(2);
            app.send(Cmd::Line("G10L2P1X-100Z-40".into()));
            app.send(Cmd::Hidden("$#".into()));
            assert!(pump(&mut app, &ctx, 5, |a| settled(a, -100.0, -40.0)));
            app.load_text("t.nc".into(), None, "G0 X40 Z2\nM30");
            assert_eq!(app.lathe_block(), None, "zero made for T3");
            app.turn_measure(1, 0.0);
            assert_eq!(app.settings.turn_tools[2].geo, [None; 2]);
            app.turn_use(0);
            assert!(
                app.lathe_block().is_some(),
                "zero of T3, nothing to move it"
            );
            // the length of the mill (G43.1) would shift Z behind the measures
            app.send(Cmd::Line("G43.1Z3".into()));
            app.send(Cmd::Hidden("$#".into()));
            assert!(pump(&mut app, &ctx, 5, |a| (a.st.wco[2] + 37.0).abs() < 2e-3));
            app.turn_measure(0, 20.0);
            assert!(refusal(&app).contains("G43.1"), "{}", refusal(&app));
            app.turn_clear();
            assert!(app.settings.turn_zero.is_none() && app.lathe_block().is_none());
            app.send(Cmd::Disconnect);
        }
    }

    /// #16: grblHAL lathe simulator. M12 x 1.75 in diameter, refusals, restart, G7 left in
    /// the board.
    #[test]
    fn tour_simulateur() {
        let port = link::SIM_FAMILY
            .iter()
            .find(|(_, k)| *k == crate::sim::SimKind::HalLathe)
            .unwrap()
            .0;
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        style_ctx(&ctx);
        let mut app = test_app();
        app.port = port.to_string();
        app.connect(&ctx);
        assert!(pump(&mut app, &ctx, 10, |a| a.grbl_ready
            && a.st.state != "Déconnecté"));
        app.splash_done = true;
        // the board says LATHE: not asked
        assert_eq!(app.settings.machine, Some(config::MachineType::Lathe));
        assert!(app.caps.turning && !app.ask_machine());
        for screen in MAIN_SCREENS.map(|s| s.0) {
            app.screen = screen;
            let _ = ctx.run(crate::capture::input(1400.0, 900.0, 0.2), |c| app.frame(c));
        }
        let axes: String = app.axes().iter().map(|a| a.letter).collect();
        assert_eq!(axes, "XZ");
        assert!(app.gfx.side && app.gfx.flat);
        app.send(Cmd::Line("$X".into()));
        app.send(Cmd::Line("G10L2P1X-150Y0Z-50".into()));
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"
            && (a.st.wco[0] + 150.0).abs() < 1e-3));
        // shown in diameter, typed in diameter, stepped in diameter
        app.settings.inch = false;
        assert_eq!(app.ax_fmt(0, 7.0), "14.000");
        assert_eq!(app.ax_u(0), 0.5);
        app.settings.lathe_dia = false;
        assert_eq!(app.ax_fmt(0, 7.0), "7.000");
        app.settings.lathe_dia = true;
        // arrows as on the screen: right = Z+, up = X+
        assert_eq!(app.key_axis(keys::Action::JogXPlus), Some((2, 1.0)));
        assert_eq!(app.key_axis(keys::Action::JogYPlus), Some((0, 1.0)));
        let y = app.st.mpos[1];
        app.key_jog(1, 1.0);
        assert!(!pump(&mut app, &ctx, 1, |a| a.st.state != "Idle") && app.st.mpos[1] == y);

        let m12 = "T101\nG21 G18 G7\nM3 S3000\nG0 X14 Z3\nG76 X9.85 Z-20 K1.07 D0.6 F1.75 A60 P1\nG0 X30 Z30\nM5\nM30";
        app.load_text("m12.nc".into(), None, m12);
        assert!(app.blocked().is_none(), "{:?}", app.problems);
        assert!(app.dry_block().is_some());
        app.homed = true;
        app.screen = Screen::Memory;
        app.start_file(0, vec![], 0);
        assert!(pump(&mut app, &ctx, 5, |a| a.streaming));
        let (mut thread, mut low) = (false, f64::MAX);
        assert!(pump(&mut app, &ctx, 90, |a| {
            thread |= a.in_thread() && a.st.rpm_real.is_some_and(|r| r > 0.0);
            low = low.min(a.st.wpos[0]);
            !a.streaming && a.st.state == "Idle"
        }));
        assert!(thread, "G76 followed, with the measured speed");
        assert!((low - 4.925).abs() < 1e-3, "root radius {low}");
        assert!((app.st.wpos[0] - 15.0).abs() < 1e-3, "X30 is a diameter");

        // restart: at the G76 (in front of the part), X away first
        app.restart_line = 4;
        app.prepare_restart();
        let Some(ConfirmAct::Restart { pre, start, .. }) = app.confirm.take().map(|c| c.action)
        else {
            panic!("{}", refusal(&app));
        };
        let at = |x: &str| pre.iter().position(|l| l.starts_with(x)).unwrap();
        assert_eq!(start, 4);
        assert!(
            at("G53G0X") < at("G0Z3") && at("G0Z3") < at("G0X7"),
            "{pre:?}"
        );
        assert!(!pre.iter().any(|l| l.starts_with("G53G0Z")));
        // refused beside the part, pause refused, two tools refused
        app.load_text(
            "t.nc".into(),
            None,
            "G0 X20 Z2\nG1 Z-10 F100\nG0 X30\nG0 Z5\nM30",
        );
        app.restart_line = 3;
        app.prepare_restart();
        assert!(app.confirm.is_none() && refusal(&app).contains("devant la pièce"));
        app.load_text("t.nc".into(), None, "T101\nG0 X20 Z2\nT202\nG0 X30\nM30");
        app.start_file(0, vec![], 0);
        assert!(!app.streaming && refusal(&app).contains("un seul outil"));
        act(&mut app, &ctx, UiAct::OpPause);
        assert!(refusal(&app).contains("PAUSE"));
        act(&mut app, &ctx, UiAct::RunProbe);
        assert!(app.routine.is_none() && refusal(&app).contains("tour"));
        // a board left in diameter
        app.modal.words.push("G7".into());
        app.keep_radius();
        assert!(!app.modal.words.iter().any(|w| w == "G7"));
        // back to a mill: diameters are no longer halved
        app.load_text("t.nc".into(), None, "G0 X20 Z2\nM30");
        assert_eq!(app.prog.as_ref().unwrap().clean[0], "G18G0X10Z2");
        app.set_machine(config::MachineType::Mill, false);
        assert_eq!(app.prog.as_ref().unwrap().clean[0], "G0X20Z2");
        assert!(!app.caps.turning);
    }

    /// RESET ISO wins over the view under it, and a drag of the view still turns it.
    #[test]
    fn bouton_reset_iso() {
        for flat in [false, true] {
            let ctx = egui::Context::default();
            let mut g = Gfx {
                yaw: 1.0,
                pitch: 0.2,
                zoom: 7.0,
                pan: vec2(90.0, -40.0),
                part: false,
                flat,
                side: false,
            };
            let mut t = 0.0;
            let mut frame = |g: &mut Gfx, events: Vec<egui::Event>| {
                let mut at = Rect::NOTHING;
                t += 0.05;
                let input = egui::RawInput {
                    events,
                    ..crate::capture::input(800.0, 600.0, t)
                };
                let _ = ctx.run(input, |c| {
                    egui::CentralPanel::default().show(c, |ui| {
                        let (resp, _) =
                            ui.allocate_painter(vec2(600.0, 400.0), Sense::click_and_drag());
                        if resp.dragged() {
                            g.drag(resp.drag_delta());
                        }
                        let below = ui.cursor();
                        g.home_button(ui, resp.rect);
                        assert_eq!(ui.cursor(), below, "takes no room in the page");
                        at = resp.rect;
                    });
                });
                at
            };
            let view = frame(&mut g, vec![]);
            let pos = view.right_top() + vec2(-60.0, 28.0);
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(&mut g, vec![egui::Event::PointerMoved(pos)]);
            frame(&mut g, vec![press(true)]);
            frame(&mut g, vec![press(false)]);
            assert_eq!((g.zoom, g.pan, g.part), (1.0, Vec2::ZERO, true));
            let iso = ((-35f32).to_radians(), 35f32.to_radians());
            let want = if flat { (1.0, 0.2) } else { iso };
            assert_eq!((g.yaw, g.pitch), want, "flat {flat}");
        }
    }

    /// #40, on both simulators: the type is asked at the connection (Escape = LATER, no
    /// RESET behind), then a plasma machine: no 3D, warm-up or milling
    /// template, and a VPS contour runs with the torch never on above the pierce height.
    #[test]
    fn plasma_simulateurs() {
        for port in [SIM_PORT, SIM_HAL_PORT] {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            style_ctx(&ctx);
            let mut app = test_app();
            app.settings.machine = None;
            assert!(!app.ask_machine(), "not connected");
            app.port = port.to_string();
            app.connect(&ctx);
            assert!(
                pump(&mut app, &ctx, 10, |a| a.grbl_ready
                    && a.st.state != "Déconnecté"),
                "{port}"
            );
            app.splash_done = true;
            assert!(matches!(app.top_dialog(), Some((Dlg::Machine, _))));
            let _ = ctx.run(crate::capture::input(1400.0, 900.0, 0.0), |c| app.frame(c));
            key_frame(&mut app, &ctx, egui::Key::Escape);
            assert!(app.machine_later && !app.ask_machine());
            assert!(!app.reset_sent, "Escape must not reach RESET");
            assert_eq!(app.settings.machine, None);

            app.settings.machine = Some(config::MachineType::Plasma);
            app.settings.warmup_on = true;
            app.shop.last_spindle = 0;
            assert!(!app.warmup_needed());
            app.vps_kind = 6; // DRILL GRID left from the mill
                              // cut chart: the VPS contour follows the line in use
            let mut thick = app.settings.cut().clone();
            thick.p.feed = 6000.0;
            app.settings.chart.push(thick);
            app.settings.cut_sel = 1;
            for screen in MAIN_SCREENS.map(|s| s.0) {
                app.screen = screen;
                let _ = ctx.run(crate::capture::input(1400.0, 900.0, 0.2), |c| app.frame(c));
            }
            assert!(app.gfx.flat && app.gfx.yaw == 0.0);
            assert!(app.vps_tpls[app.vps_kind].for_plasma());
            // work zero in the middle of the travel, then the contour of the VPS page
            app.send(Cmd::Line("$X".into()));
            app.send(Cmd::Line("$I=VANADIUM:PLASMA".into()));
            app.send(Cmd::Line("G10L2P1X-150Y-150Z-50".into()));
            app.vps_kind = 4;
            app.vps_c.z_top = None;
            app.screen = Screen::Vps;
            let _ = ctx.run(crate::capture::input(1400.0, 900.0, 0.3), |c| app.frame(c));
            let text = match &app.vps_cache {
                Some((_, Ok(g), _)) => g.text(),
                other => panic!("{port}: {:?}", other.as_ref().map(|x| &x.1)),
            };
            assert!(text.contains("F6000"), "{text}");
            app.load_text("plasma.nc".into(), None, &text);
            assert!(app.blocked().is_none(), "{:?}", app.blocked());
            // DRY RUN: the whole program, the torch never lights
            assert!(app.dry_block().is_none());
            app.homed = true;
            assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"
                && (a.st.wco[2] + 50.0).abs() < 1e-3));
            app.screen = Screen::Memory;
            app.start_dry(10.0);
            assert!(pump(&mut app, &ctx, 5, |a| a.streaming), "{port}: dry");
            let mut lit = false;
            assert!(pump(&mut app, &ctx, 60, |a| {
                lit |= a.st.spindle > 0.0 || a.torch_on();
                !a.streaming && a.st.state == "Idle"
            }));
            assert!(!lit, "{port}: torch lit in DRY RUN");
            // RESTART: refused inside the cut (its preamble lights the torch), fine before
            let clean = &app.prog.as_ref().unwrap().clean;
            let m3 = clean.iter().position(|l| l.ends_with("M3")).unwrap();
            app.homed = true;
            app.restart_line = m3 + 3;
            app.prepare_restart();
            assert!(app.confirm.is_none());
            let m = refusal(&app);
            assert!(m.contains("torche allumée"), "{m}");
            app.restart_line = m3 - 1;
            app.prepare_restart();
            assert!(app.confirm.take().is_some());
            app.screen = Screen::Memory;
            assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"
                && (a.st.wco[2] + 50.0).abs() < 1e-3));
            app.start_file(0, vec![], 0);
            assert!(pump(&mut app, &ctx, 5, |a| a.streaming), "{port}: started");
            let (mut lit, mut high) = (false, f64::MIN);
            let done = pump(&mut app, &ctx, 60, |a| {
                if a.st.spindle > 0.0 {
                    lit = true;
                    high = high.max(a.st.wpos[2]);
                }
                !a.streaming && a.st.state == "Idle"
            });
            assert!(done && lit, "{port}: done {done}, torch seen {lit}");
            assert_eq!(app.st.thc.is_some(), port == SIM_HAL_PORT);
            assert!(
                high <= app.settings.cut().p.pierce_h + 1e-3,
                "{port}: Z {high}"
            );
            assert!(app.last_error.is_none());
            // FEED HOLD in the cut: torch out by itself, CYCLE START asks before lighting it
            app.start_file(0, vec![], 0);
            let cutting = |a: &App| {
                a.st.state == "Run"
                    && a.torch_on()
                    && a.st.wpos[2] < a.settings.cut().p.cut_h + 0.01
            };
            assert!(pump(&mut app, &ctx, 20, cutting), "{port}: cutting");
            app.send(Cmd::Realtime(rt::FEED_HOLD));
            assert!(
                pump(&mut app, &ctx, 3, |a| a.st.state == "Hold" && !a.torch_on()),
                "{port}: torch out in the hold"
            );
            let at = app.st.wpos;
            for ok in [false, true] {
                app.cycle_start();
                let c = app.confirm.as_ref().expect("asked");
                assert!(matches!(c.action, ConfirmAct::TorchResume));
                assert!(!app.torch_on() && app.st.wpos == at);
                act(&mut app, &ctx, UiAct::Confirm(ok));
            }
            assert!(
                pump(&mut app, &ctx, 3, |a| a.st.state == "Run" && a.torch_on()),
                "{port}: resumed"
            );
            assert!(!app.torch_cut);
            assert!(pump(&mut app, &ctx, 60, |a| !a.streaming && a.st.state == "Idle"));
            // laser mode: the pierce would not happen
            app.grbl.insert(32, 1.0);
            app.cycle_start();
            assert!(!app.streaming && refusal(&app).contains("$32"));
            app.grbl.insert(32, 0.0);
            // back to the mill: warm-up (the torch counted as a spindle) and 3D again
            app.settings.machine = Some(config::MachineType::Mill);
            app.shop.last_spindle = 0;
            assert!(app.warmup_needed());
            let _ = ctx.run(crate::capture::input(1400.0, 900.0, 0.4), |c| app.frame(c));
            assert!(!app.gfx.flat && app.gfx.yaw != 0.0);
            app.send(Cmd::Disconnect);
        }
    }

    /// The shipped test program loads without any blocked line on GRBL 1.1 (the
    /// emulated codes: M6, G47, drilling cycles, M01, block delete).
    #[test]
    fn exemple_programme_sans_blocage() {
        let ctx = egui::Context::default();
        let src = String::from_utf8_lossy(crate::exemples::FILES[0].1).to_string();
        let app = sim_app(&ctx, &src);
        assert_eq!(app.blocked(), None);
        let p = app.prog.as_ref().expect("program");
        assert!(p.an.segs.len() > 100, "{} segments", p.an.segs.len());
    }

    /// M30 reached = one part (program and total); RESET while running = no part;
    /// batch goal reached = CYCLE START blocked until RESET BATCH.
    #[test]
    fn compteur_de_pieces_et_objectif() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21 G91\nG1 X1 F3000\nG1 X-1\nM30");
        app.shop.goal = 2;
        app.cycle_start();
        assert!(pump(&mut app, &ctx, 10, |a| !a.streaming), "end");
        assert_eq!((app.shop.parts, app.shop.batch), (1, 1));
        assert_eq!(app.shop.by_prog.get("piece.nc"), Some(&1));
        // RESET in the middle: no part
        app.load_text(
            "piece.nc".into(),
            None,
            "G21 G91\nG1 X20 F300\nG1 X-20\nM30",
        );
        app.cycle_start();
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Run"));
        act(&mut app, &ctx, UiAct::Reset);
        assert!(pump(&mut app, &ctx, 5, |a| !a.streaming));
        pump(&mut app, &ctx, 1, |_| false);
        assert_eq!(app.shop.parts, 1, "RESET: no part");
        // second part reaches the goal
        app.load_text("piece.nc".into(), None, "G21 G91\nG1 X1 F3000\nG1 X-1\nM30");
        app.send(Cmd::Line("$X".into()));
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
        app.cycle_start();
        assert!(
            pump(&mut app, &ctx, 10, |a| !a.streaming && a.shop.parts == 2),
            "second part"
        );
        assert!(app.shop.goal_reached());
        app.cycle_start();
        assert!(!app.streaming, "goal reached: CYCLE START blocked");
        assert!(app.goal_block().is_some());
        // RESET BATCH (confirmed): CYCLE START works again
        act(&mut app, &ctx, UiAct::ResetParts(Counter::Batch));
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert_eq!(app.shop.batch, 0);
        app.cycle_start();
        assert!(app.streaming);
        app.send(Cmd::Disconnect);
    }

    /// Tool cutting time only with the spindle on and feeding; M6 to a worn tool:
    /// the program stops at the M6 with a choice, cancel = program stopped.
    #[test]
    fn usure_outil_simulateur() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21 G91\nG1 X5 F600\nG1 X-5\nM30");
        app.settings.current_tool = 5;
        let run = |app: &mut App| {
            assert!(pump(app, &ctx, 5, |a| a.st.state == "Idle"));
            app.cycle_start();
            assert!(app.streaming, "started");
            assert!(pump(app, &ctx, 15, |a| !a.streaming), "end");
        };
        run(&mut app);
        let cut = |app: &App| app.shop.tools.get(&5).map_or(0.0, |t| t.cut_s);
        assert!(
            cut(&app) < 0.05,
            "spindle off: no cutting time ({})",
            cut(&app)
        );
        app.load_text(
            "piece.nc".into(),
            None,
            "G21 G91\nS10000 M3\nG1 X5 F600\nG1 X-5\nM5\nM30",
        );
        run(&mut app);
        assert!(cut(&app) > 0.5, "spindle on and feeding: {}", cut(&app));
        // limit reached
        app.shop.tools.get_mut(&5).unwrap().limit_min = 0.001;
        app.settings.current_tool = 1;
        app.load_text("piece.nc".into(), None, "T5 M6\nG0 X1\nM30");
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
        app.cycle_start();
        assert!(
            pump(&mut app, &ctx, 10, |a| matches!(
                a.confirm.as_ref().map(|c| &c.action),
                Some(ConfirmAct::WornTool { tool: 5, .. })
            )),
            "stop at the M6 of the worn tool"
        );
        act(&mut app, &ctx, UiAct::Confirm(false));
        assert!(
            pump(&mut app, &ctx, 5, |a| !a.streaming),
            "cancel: program stopped"
        );
        assert!(app.history.iter().any(|h| h.text.contains("T5")));
        // RESET of the wear (confirmed)
        act(&mut app, &ctx, UiAct::AskResetWear(5));
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert_eq!(
            app.shop.tools.get(&5).map(|t| (t.cut_s, t.uses)),
            Some((0.0, 0))
        );
        app.send(Cmd::Disconnect);
    }

    /// Alarm while a program runs: kept with date, program, line and machine position;
    /// the CSV reads back the same; RESET while running is a "stop" entry.
    #[test]
    fn historique_alarme_simulateur() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21 G91\nG1 X10 F300\nG1 X-10\nM30");
        app.cycle_start();
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Run"));
        // alarm reported by the controller (like a limit switch)
        app.on_event(Event::Alarm(1));
        let h = app.history.last().cloned().expect("entry");
        assert_eq!((h.kind.as_str(), h.code), ("ALARME", 1));
        assert_eq!(h.prog, "piece.nc");
        assert!(h.line.is_some_and(|l| l >= 1), "{h:?}");
        assert_eq!(h.mpos, app.st.mpos);
        assert_eq!(h.date.len(), 19);
        act(&mut app, &ctx, UiAct::Reset);
        assert_eq!(app.history.last().map(|h| h.kind.as_str()), Some("ARRÊT"));
        let csv = crate::shop::hist_to_csv(&app.history);
        assert_eq!(crate::shop::hist_from_csv(&csv), app.history, "valid CSV");
        app.send(Cmd::Disconnect);
    }

    /// Maintenance due after the interval: shown between programs, never during one;
    /// DONE starts the counter again and is noted in the history.
    #[test]
    fn entretien_rappel() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.shop.maint_defaults(crate::shop::unix_now());
        assert!(app.maint_banner().is_none());
        app.shop.cut_s += 11.0 * 3600.0; // dust collector: every 10 h of machining
        assert_eq!(app.maint_banner().map(|d| d.len()), Some(1));
        app.streaming = true;
        assert!(app.maint_banner().is_none(), "never during a program");
        app.streaming = false;
        app.maint_hidden = true;
        assert!(app.maint_banner().is_none(), "LATER");
        app.on_event(Event::FileEnd {
            ok: true,
            msg: String::new(),
        });
        assert!(
            app.maint_banner().is_some(),
            "shown again after the program"
        );
        let i = app
            .shop
            .maint
            .iter()
            .position(|m| m.interval == 10.0)
            .unwrap();
        act(&mut app, &ctx, UiAct::MaintDone(i));
        assert!(app.maint_banner().is_none());
        assert!(app.history.iter().any(|h| h.kind == "ENTRETIEN"));
    }

    /// Machine warm-up (#51): proposed after the delay without spindle, default WARM-UP macro
    /// (spindle only, no axis move), cancel with RESET; SKIP is noted, CYCLE START again starts the program.
    #[test]
    fn rechauffement_machine() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21 G91\nG1 X1 F3000\nG1 X-1\nM30");
        app.settings.warmup_on = true;
        app.settings.warmup_after_h = 4.0;
        app.settings.warmup_step_min = 0.01; // 0.6 s per step for the test
        app.settings.spindle_max = 24000.0;
        app.shop.last_spindle = crate::shop::unix_now() - 5 * 3600;
        assert!(app.warmup_needed());
        let steps = app.warmup_steps();
        let g: Vec<String> = steps
            .iter()
            .filter_map(|s| {
                if let Step::G(l) = s {
                    Some(l.clone())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            g,
            [
                "S6000M3", "G4P0.6", "S12000M3", "G4P0.6", "S18000M3", "G4P0.6", "S24000M3",
                "G4P0.6", "M5"
            ]
        );
        assert!(!routines::has_axis_move(&steps));
        // OFF: never proposed
        app.settings.warmup_on = false;
        assert!(!app.warmup_needed());
        app.settings.warmup_on = true;
        app.cycle_start();
        assert!(
            matches!(
                app.confirm.as_ref().map(|c| &c.action),
                Some(ConfirmAct::Warmup)
            ),
            "proposed before CYCLE START"
        );
        assert!(app.confirm.as_ref().unwrap().text.contains("porte"));
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(app.warmup.is_some() && app.routine.is_some());
        let m0 = app.st.mpos;
        let mut max_s: f64 = 0.0;
        let ok = pump(&mut app, &ctx, 10, |a| {
            max_s = max_s.max(a.st.spindle);
            a.routine.is_none()
        });
        assert!(ok, "warm-up finished");
        assert!(max_s >= 23999.0, "reached the max speed ({max_s})");
        assert_eq!(app.st.mpos, m0, "no axis move");
        assert!(
            pump(&mut app, &ctx, 3, |a| a.st.spindle == 0.0),
            "M5 at the end"
        );
        assert!(!app.warmup_needed(), "spindle just turned");
        // again later, cancelled with RESET: the spindle stops
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
        app.shop.last_spindle = crate::shop::unix_now() - 5 * 3600;
        app.settings.warmup_step_min = 1.0;
        app.cycle_start();
        assert!(matches!(
            app.confirm.as_ref().map(|c| &c.action),
            Some(ConfirmAct::Warmup)
        ));
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(pump(&mut app, &ctx, 3, |a| a.st.spindle > 0.0));
        act(&mut app, &ctx, UiAct::AbortRoutine);
        assert!(app.routine.is_none());
        assert!(
            pump(&mut app, &ctx, 3, |a| a.st.spindle == 0.0),
            "RESET stops the spindle"
        );
        // SKIP: noted, nothing starts; the next CYCLE START starts the program (#42)
        app.send(Cmd::Line("$X".into()));
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
        app.shop.last_spindle = crate::shop::unix_now() - 5 * 3600;
        app.cycle_start();
        assert!(app.confirm.is_some());
        act(&mut app, &ctx, UiAct::WarmupSkip);
        assert!(
            app.confirm.is_none() && !app.streaming && app.routine.is_none(),
            "SKIP doesn't start the program"
        );
        assert!(app
            .history
            .iter()
            .any(|h| h.kind == "MACHINE" && h.text.contains("ignor")));
        app.cycle_start();
        assert!(app.confirm.is_none(), "warm-up not asked again");
        assert!(app.streaming, "program started");
        app.send(Cmd::Disconnect);
    }

    /// Edited WARM-UP macro (#51): used as written; an axis word needs ZERO RET ($H)
    /// since power-up, like GO TO, otherwise refused with the reason (SKIP still there).
    #[test]
    fn rechauffement_macro_modifiee() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21 G91\nG1 X1 F3000\nG1 X-1\nM30");
        app.settings.warmup_on = true;
        app.settings.warmup_after_h = 4.0;
        app.settings.spindle_max = 10000.0;
        app.macros.insert(
            "warmup",
            (
                "S{S50} M3\nG91 G0 X1\nG0 X-1\nG90\nM5\n".into(),
                Some("S{S50} M3\nG91 G0 X1\nG0 X-1\nG90\nM5\n".into()),
            ),
        );
        let t: Vec<String> = app.warmup_steps().iter().map(routines::step_text).collect();
        assert_eq!(&t[..2], ["S5000M3", "G91G0X1"]);
        app.shop.last_spindle = crate::shop::unix_now() - 5 * 3600;
        app.homed = false;
        assert!(app.warmup_refusal().is_some());
        app.cycle_start();
        let c = app.confirm.as_ref().expect("proposed");
        assert!(matches!(c.action, ConfirmAct::Warmup));
        assert!(c.text.contains("ZERO RET"), "reason shown: {}", c.text);
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(app.routine.is_none(), "refused without $H");
        assert!(app
            .history
            .iter()
            .any(|h| h.kind == "MACHINE" && h.text.contains("ZERO RET")));
        // homed: runs
        app.homed = true;
        assert!(app.warmup_refusal().is_none());
        app.cycle_start();
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(
            app.routine
                .as_ref()
                .is_some_and(|r| r.name.contains("MACHINE")),
            "started"
        );
        assert!(
            pump(&mut app, &ctx, 10, |a| a.routine.is_none()),
            "warm-up finished"
        );
        app.send(Cmd::Disconnect);
    }

    /// SET G28 / SET G30: same rule for both buttons.
    #[test]
    fn regle_set_g28_g30() {
        use HomeSet::*;
        assert_eq!(home_set_rule(true, false, "Idle", true, Some(1.0)), Ok);
        for st in ["Run", "Hold:0", "Jog", "Alarm", "Home"] {
            assert!(
                matches!(home_set_rule(true, false, st, true, Some(1.0)), Blocked(_)),
                "{st}"
            );
        }
        assert!(
            matches!(
                home_set_rule(true, true, "Idle", true, Some(1.0)),
                Blocked(_)
            ),
            "program running"
        );
        assert!(matches!(
            home_set_rule(false, false, "Idle", true, Some(1.0)),
            Blocked(_)
        ));
        // no homing since the connection, $22=1 (or unknown): blocked
        assert!(matches!(
            home_set_rule(true, false, "Idle", false, Some(1.0)),
            Blocked(_)
        ));
        assert!(matches!(
            home_set_rule(true, false, "Idle", false, None),
            Blocked(_)
        ));
        // homing disabled: warning only
        assert!(matches!(
            home_set_rule(true, false, "Idle", false, Some(0.0)),
            Warn(_)
        ));
    }

    /// The button asks first (machine position shown), then nothing is sent without OK.
    #[test]
    fn set_g28_confirmation() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        app.apply(
            Acts {
                ui: vec![UiAct::AskSetHome(28)],
                ..Default::default()
            },
            &ctx,
        );
        assert!(app.confirm.is_none(), "not connected: blocked");
        // pretend: connected, Idle, homed
        let (tx, _rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.st.state = "Idle".into();
        app.st.mpos = [-12.5, -30.0, -2.0];
        app.homed = true;
        app.apply(
            Acts {
                ui: vec![UiAct::AskSetHome(28)],
                ..Default::default()
            },
            &ctx,
        );
        let c = app.confirm.as_ref().expect("confirmation");
        assert!(
            c.text.contains("G28") && c.text.contains("-12.500") && c.text.contains("-30.000"),
            "{}",
            c.text
        );
        assert!(matches!(c.action, ConfirmAct::SetHomePos(28)));
    }

    /// EDIT and MEMORY are one program: a change in EDIT is in MEMORY right away,
    /// SAVE writes the file without a new load, VPS inserts between operations.
    #[test]
    fn edit_egal_memory() {
        let mut app = test_app();
        let dir = std::env::temp_dir().join(format!("vanadium-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("piece.nc");
        std::fs::write(
            &f,
            "G21 G90\n\n(Pocket)\nT1 M6\nG0 X0\nG1 Z-1 F100\n\n(Contour)\nG0 X10\nM30\n",
        )
        .unwrap();
        app.load_file(&f);
        assert_eq!(
            app.edit.text.lines().count(),
            10,
            "EDIT shows the MEMORY program"
        );
        assert!(!app.edit.dirty);
        // typing in EDIT: MEMORY follows (after the typing pause)
        app.edit.text = app.edit.text.replace("G0 X10", "G0 X20");
        app.edit.typed();
        app.edit.last_change = Instant::now() - Duration::from_secs(1);
        app.sync_mem_from_edit();
        assert_eq!(app.prog.as_ref().unwrap().raw[8], "G0 X20");
        assert!(app.edit.dirty, "not written to the file yet");
        // SAVE: file written, MEMORY keeps the same program
        app.edit_write(&f);
        assert!(!app.edit.dirty);
        assert!(std::fs::read_to_string(&f).unwrap().contains("G0 X20"));
        assert_eq!(
            app.prog.as_ref().unwrap().path.as_deref(),
            Some(f.as_path())
        );
        // VPS placed before "(Contour)" (line 8), accepted with ENTER
        let c = egui::Context::default();
        act(
            &mut app,
            &c,
            UiAct::VpsPlace(
                PlaceIn::Edit,
                "Trou".into(),
                vec!["G81 X1 Y1 Z-2 R1".into()],
            ),
        );
        act(&mut app, &c, UiAct::PlaceAt(7));
        act(&mut app, &c, UiAct::PlaceAccept);
        app.edit.last_change = Instant::now() - Duration::from_secs(1);
        app.sync_mem_from_edit();
        let raw = &app.prog.as_ref().unwrap().raw;
        let at = raw
            .iter()
            .position(|l| l == "G81 X1 Y1 Z-2 R1")
            .expect("inserted in MEMORY");
        let contour = raw.iter().position(|l| l == "(Contour)").unwrap();
        assert!(at < contour && at > raw.iter().position(|l| l == "G1 Z-1 F100").unwrap());
        // opening another file with unsaved changes asks first
        app.edit.text += "\nG0 Z5";
        app.edit.typed();
        let g = dir.join("autre.nc");
        std::fs::write(&g, "G0 X1\nM30\n").unwrap();
        app.apply(
            Acts {
                ui: vec![UiAct::OpenFile(g.clone())],
                ..Default::default()
            },
            &egui::Context::default(),
        );
        assert!(
            app.confirm.is_some(),
            "confirmation before losing the EDIT changes"
        );
        assert_ne!(
            app.prog.as_ref().unwrap().path.as_deref(),
            Some(g.as_path())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #38: PROGRAM CHECK shows the real feed of the machine, then the F programmed
    /// on the active line and the override.
    #[test]
    fn program_check_avance_reelle() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21G90G0X0Y0Z5\nG1X200F600\nM30");
        app.cycle_start();
        assert!(
            pump(&mut app, &ctx, 20, |a| a.st.feed > 0.0
                && a.active_line() == 1),
            "feed {}",
            app.st.feed
        );
        let (real, rest) = app.feed_line();
        assert_eq!(real, format!("{:.0} mm/min", app.st.feed));
        assert!(rest.starts_with("F600 programmé"), "{rest}");
        assert!(rest.ends_with("corr. 100 %"), "{rest}");
        act(&mut app, &ctx, UiAct::Reset);
    }

    #[test]
    fn notes_liens_markdown() {
        assert_eq!(
            md_links("Plan : [docs/ESSAIS.md](https://x.y/z) ici."),
            "Plan : docs/ESSAIS.md ici."
        );
        assert_eq!(md_links("[a](b) et [c](d)"), "a et c");
        assert_eq!(md_links("pas de lien [ici"), "pas de lien [ici");
    }

    /// #43: during a G47, DISTANCE TO GO follows the stroke being engraved,
    /// not the whole engraving (first stroke start -> last stroke end).
    #[test]
    fn g47_distance_restante_suit_le_trait() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21G90G0X0Y0Z5\nG47P0(AB)X0Y0J5R2Z-0.2F300\nM30");
        app.cycle_start();
        let segs = app.prog.as_ref().unwrap().an.segs.clone();
        let last = segs.iter().rposition(|s| s.line == 1).unwrap();
        let mut seen = 0;
        pump(&mut app, &ctx, 20, |a| {
            if a.exec_line == Some(1) && a.exec_seg < last {
                let (_, e) = a.active_move().expect("active move");
                assert_eq!(
                    e,
                    segs[a.exec_seg].b.map(|v| v as f64),
                    "seg {}",
                    a.exec_seg
                );
                seen += 1;
            }
            seen > 20 || !a.streaming
        });
        assert!(seen > 0, "G47 strokes never tracked");
        act(&mut app, &ctx, UiAct::Reset);
    }

    /// G47 while a drilling cycle is active (#26): runs (G80 added), and the operator
    /// is told before CYCLE START, in the message zone and in EDIT CHECK.
    #[test]
    fn g47_avertissement_g80() {
        let mut app = test_app();
        let prog = "G21G90G0X0Y0Z5\nG81X5Y5Z-3R1F100\nG47P0(A)X0Y0J5R2Z-0.2F300\nM30";
        app.load_text("p.nc".into(), None, prog);
        app.screen = Screen::Memory;
        assert!(app.blocked().is_none(), "{:?}", app.problems);
        let msg = "G80 ajouté avant le G47 ligne 3 : le cycle de perçage était encore actif";
        let n = app.notes();
        assert!(
            n.iter().any(|x| x.kind == NoteKind::Warnings
                && x.level == NoteLevel::Warn
                && x.text.contains(msg)),
            "{:?}",
            n.iter().map(|x| &x.text).collect::<Vec<_>>()
        );
        let lines: Vec<String> = prog.split('\n').map(str::to_string).collect();
        let v = App::edit_check(&app.caps, &lines);
        assert!(
            v.iter()
                .any(|i| i.line == 2 && i.level == gcode::Level::Warn && i.msg == msg),
            "{v:?}"
        );
        // without the cycle: nothing
        app.load_text("q.nc".into(), None, "G47P0(A)X0Y0J5R2Z-0.2F300\nM30");
        assert!(!app.notes().iter().any(|x| x.kind == NoteKind::Warnings));
    }

    #[test]
    fn zone_messages_ordre_et_reset() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        assert!(app.notes().is_empty());
        app.dry_run = Some(10.0);
        app.alarm = Some(1);
        app.fault = Some("ligne 3".into());
        app.start_note = Some((
            "passe en MEMORY".into(),
            Instant::now() - Duration::from_secs(60),
        ));
        app.fw_msgs.push("Caution: Unlocked".into());
        let n = app.notes();
        assert_eq!(n[0].level, NoteLevel::Error);
        assert!(
            n.windows(2).all(|w| w[0].level <= w[1].level),
            "rouge, puis orange, puis info"
        );
        assert!(
            n.iter().any(|x| x.kind == NoteKind::StartRefused),
            "plus de disparition après 5 s"
        );
        assert!(n.iter().any(|x| x.kind == NoteKind::Firmware));
        act(&mut app, &ctx, UiAct::Reset);
        let n = app.notes();
        assert!(n.iter().all(|x| !matches!(
            x.kind,
            NoteKind::Fault | NoteKind::StartRefused | NoteKind::Firmware | NoteKind::Report
        )));
        assert!(
            n.iter().any(|x| x.kind == NoteKind::Alarm),
            "l'alarme reste tant qu'elle dure"
        );
        assert!(n.iter().any(|x| x.kind == NoteKind::DryRun));
    }

    #[test]
    fn invite_de_routine_en_premier() {
        let mut app = test_app();
        app.problems = vec![crate::core::translate::Problem {
            line: 2,
            code: "G76".into(),
            reason: "G76".into(),
        }];
        app.screen = Screen::Memory;
        let mut r = Routine::new("M6".into(), vec![], false);
        r.wait = Wait::Prompt("Mets l'outil T2".into());
        app.routine = Some(r);
        let n = app.notes();
        assert_eq!(
            n[0].kind,
            NoteKind::Routine,
            "the operator must see what to do"
        );
        assert!(n.iter().any(|x| x.kind == NoteKind::Blocked));
        // the blocked program shows only where it matters, as before
        app.screen = Screen::Jog;
        assert!(app.notes().iter().all(|x| x.kind != NoteKind::Blocked));
    }

    #[test]
    fn touches_pendant_le_placement() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        app.edit
            .set_doc("p.nc".into(), None, "G0 X0\nM30".into(), true);
        act(
            &mut app,
            &ctx,
            UiAct::VpsPlace(PlaceIn::Edit, "T".into(), vec!["G0 X5".into()]),
        );
        assert!(app.placing.is_some());
        let key = |key, ctrl| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                ctrl,
                ..Default::default()
            },
        };
        let run = |app: &mut App, e: egui::Event| {
            let mut a = Acts::default();
            // a fresh context per key: egui would take a second Enter for a repeat
            let input = egui::RawInput {
                events: vec![e],
                ..Default::default()
            };
            let _ = egui::Context::default().run(input, |c| app.keys(c, &mut a));
            a.ui
        };
        let u = run(&mut app, key(egui::Key::Enter, true));
        assert!(
            u.iter().all(|x| !matches!(x, UiAct::PlaceAccept)),
            "Ctrl+Enter is CYCLE START, not ACCEPT"
        );
        let u = run(&mut app, key(egui::Key::Escape, false));
        assert!(
            u.iter().any(|x| matches!(x, UiAct::Reset)),
            "the RESET key still resets the machine"
        );
        let u = run(&mut app, key(egui::Key::Enter, false));
        assert!(u.iter().any(|x| matches!(x, UiAct::PlaceAccept)));
    }

    #[test]
    fn placement_vps_entree_accepte() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        app.edit
            .set_doc("p.nc".into(), None, "G21\nG0 X0\nM30".into(), true);
        app.edit.cursor = (4, 4); // line 2
        act(
            &mut app,
            &ctx,
            UiAct::VpsPlace(
                PlaceIn::Edit,
                "Trou".into(),
                vec!["G81 X1 Y1 Z-2 R1".into()],
            ),
        );
        assert_eq!(app.screen, Screen::Edit);
        assert_eq!(app.placing.as_ref().unwrap().at, 1);
        assert_eq!(
            app.edit.text, "G21\nG0 X0\nM30",
            "nothing written before ENTER"
        );
        act(&mut app, &ctx, UiAct::PlaceMove(1));
        act(&mut app, &ctx, UiAct::PlaceMove(99));
        assert_eq!(app.placing.as_ref().unwrap().at, 3, "bounded at the end");
        // #41: one marker line where the block will go, not the block itself (it can be big)
        let (t, r) = app.placing_preview().unwrap();
        assert_eq!(r, 3..4);
        assert_eq!(t, "G21\nG0 X0\nM30\nINSERTION ICI");
        assert!(!t.contains("G81"), "the code is not shown before ACCEPT");
        assert_eq!(app.edit.text, "G21\nG0 X0\nM30");
        act(&mut app, &ctx, UiAct::PlaceAt(2));
        act(&mut app, &ctx, UiAct::PlaceAccept);
        assert!(app.placing.is_none());
        let l: Vec<&str> = app.edit.text.lines().collect();
        assert_eq!(l[2], "(--- VPS : Trou ---)");
        assert_eq!(l.last(), Some(&"M30"));
    }

    #[test]
    fn placement_vps_annule_et_mdi_vide() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        app.edit
            .set_doc("p.nc".into(), None, "G0 X0\nM30".into(), true);
        act(
            &mut app,
            &ctx,
            UiAct::VpsPlace(PlaceIn::Edit, "T".into(), vec!["G0 X5".into()]),
        );
        act(&mut app, &ctx, UiAct::Reset);
        assert!(app.placing.is_none());
        assert_eq!(app.edit.text, "G0 X0\nM30");
        // empty MDI: inserted right away
        app.mdi.clear();
        act(
            &mut app,
            &ctx,
            UiAct::VpsPlace(PlaceIn::Mdi, "T".into(), vec!["G0 X5".into()]),
        );
        assert!(app.placing.is_none());
        assert!(app.mdi.contains("G0 X5"));
        assert_eq!(app.screen, Screen::Mdi);
    }

    /// #72: VPS -> MDI replaces the MDI program (asks first if it was never run).
    #[test]
    fn vps_vers_mdi_remplace() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        // MDI already run (in the history): replaced right away
        app.mdi = "G0 X1\nG0 Y1".into();
        app.mdi_hist.push("G0 X1\nG0 Y1".into());
        act(
            &mut app,
            &ctx,
            UiAct::VpsPlace(PlaceIn::Mdi, "U".into(), vec!["G0 X6".into()]),
        );
        assert!(app.placing.is_none() && app.confirm.is_none());
        assert_eq!(app.screen, Screen::Mdi);
        assert!(app.mdi.contains("G0 X6"));
        assert!(!app.mdi.contains("G0 X1"), "{}", app.mdi);
        // lines never run: asks first, CANCEL keeps them
        app.mdi = "G0 X2".into();
        act(
            &mut app,
            &ctx,
            UiAct::VpsPlace(PlaceIn::Mdi, "V".into(), vec!["G0 X7".into()]),
        );
        assert!(app.confirm.is_some());
        assert_eq!(app.mdi, "G0 X2");
        act(&mut app, &ctx, UiAct::Confirm(false));
        assert_eq!(app.mdi, "G0 X2");
        // ... CONFIRM replaces them
        act(
            &mut app,
            &ctx,
            UiAct::VpsPlace(PlaceIn::Mdi, "V".into(), vec!["G0 X7".into()]),
        );
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(app.mdi.contains("G0 X7") && !app.mdi.contains("G0 X2"));
        // nothing changes while a program runs
        app.streaming = true;
        let before = app.mdi.clone();
        act(
            &mut app,
            &ctx,
            UiAct::VpsPlace(PlaceIn::Mdi, "W".into(), vec!["G0 X8".into()]),
        );
        assert_eq!(app.mdi, before);
        assert!(app.confirm.is_none());
    }

    /// #72: CYCLE START in MDI goes through the PROGRAM CHECK of MEMORY.
    #[test]
    fn mdi_program_check_comme_memory() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.st.state = "Idle".into();
        app.screen = Screen::Mdi;
        app.settings.env_min = [-1000.0; 3];
        app.settings.env_max = [1000.0; 3];
        // incompatible line (A on 3 axes): refused, nothing sent
        app.mdi = "G21 G90\nG1 A90 F500".into();
        app.cycle_start();
        assert!(!app.streaming && app.confirm.is_none());
        assert!(rx.try_recv().is_err(), "nothing sent");
        assert!(
            app.start_note
                .as_ref()
                .is_some_and(|(m, _)| m.contains("BLOQUÉ")),
            "{:?}",
            app.start_note
        );
        // out of travel: asked first, like MEMORY
        app.start_note = None;
        app.settings.env_max = [0.0; 3];
        app.mdi = "G21 G90\nG0 X50".into();
        app.cycle_start();
        assert!(!app.streaming);
        assert!(rx.try_recv().is_err(), "nothing sent before CONFIRM");
        let cf = app.confirm.as_ref().expect("travel confirmation");
        assert_eq!(cf.title, "Attention : course machine");
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(app.streaming && app.mdi_running);
        assert!(rx.try_iter().any(
            |c| matches!(c, Cmd::StartFile { lines, .. } if lines.iter().any(|l| l.contains("X50")))
        ));
        // within travel: starts right away
        app.streaming = false;
        app.mdi_running = false;
        app.settings.env_max = [1000.0; 3];
        app.mdi = "G21 G90\nG0 X5".into();
        app.cycle_start();
        assert!(app.streaming && app.confirm.is_none());
    }

    /// #72: PROGRAM CHECK in MDI lists the running MDI program and follows its
    /// active line; MEMORY (program, start line, tracking) is untouched.
    #[test]
    fn program_check_mdi_suit_le_programme() {
        let mut app = test_app();
        let (tx, _rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.st.state = "Idle".into();
        app.settings.env_min = [-1000.0; 3];
        app.settings.env_max = [1000.0; 3];
        app.load_text("p.nc".into(), None, "G21 G90\nG0 X1\nG0 X2\nM30");
        app.restart_line = 2;
        app.screen = Screen::Mdi;
        app.mdi = "G21 G90\nG1 X10 F600\nG1 Y10\nG1 X0".into();
        app.cycle_start();
        assert!(app.mdi_running);
        let raw = app.in_mdi(|a| a.prog.as_ref().map(|p| p.raw.clone()));
        assert_eq!(raw.unwrap_or_default()[1], "G1 X10 F600");
        let mut s = app.st.clone();
        s.state = "Run".into();
        for (pos, line) in [([10.0, 5.0, 0.0], 2), ([5.0, 10.0, 0.0], 3)] {
            s.wpos = pos;
            app.on_event(Event::Status(s.clone()));
            assert_eq!(app.in_mdi(|a| a.active_line()), line, "at {pos:?}");
        }
        // the PROGRAM CHECK screen of MDI draws, MEMORY put back after
        app.mdi_check = true;
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| app.frame(ctx));
        assert!(!app.mdi_view);
        assert_eq!(app.in_mdi(|a| a.active_line()), 3);
        // MEMORY untouched
        assert_eq!(app.prog.as_ref().unwrap().raw[1], "G0 X1");
        assert_eq!(app.restart_line, 2);
        assert_eq!(app.exec_line, None);
    }

    /// #72: only an MDI program really sent goes into the MDI history.
    #[test]
    fn historique_mdi_seulement_si_envoye() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        let (tx, _rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.st.state = "Idle".into();
        app.screen = Screen::Mdi;
        app.settings.env_min = [-1000.0; 3];
        // refused by the check: not in the history
        app.settings.env_max = [1000.0; 3];
        app.mdi = "G1 A90 F500".into();
        app.cycle_start();
        assert!(app.mdi_hist.is_empty(), "{:?}", app.mdi_hist);
        // travel window cancelled: not in the history
        app.settings.env_max = [0.0; 3];
        app.mdi = "G0 X50".into();
        app.cycle_start();
        assert!(app.confirm.is_some());
        act(&mut app, &ctx, UiAct::Confirm(false));
        assert!(app.mdi_hist.is_empty(), "{:?}", app.mdi_hist);
        // so VPS -> MDI still asks before replacing it
        act(
            &mut app,
            &ctx,
            UiAct::VpsPlace(PlaceIn::Mdi, "V".into(), vec!["G0 X7".into()]),
        );
        assert!(app.confirm.is_some());
        act(&mut app, &ctx, UiAct::Confirm(false));
        // confirmed and sent: in the history
        app.cycle_start();
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(app.streaming);
        assert_eq!(app.mdi_hist.last().map(String::as_str), Some("G0 X50"));
    }

    #[test]
    fn verification_parametres_mpcnc() {
        // values read on the MPCNC (GRBL Mega 5X, X and Y doubled)
        let g: BTreeMap<u32, f64> = [
            (13, 0.0),
            (20, 1.0),
            (21, 0.0),
            (22, 1.0),
            (30, 1000.0),
            (100, 198.342),
            (101, 198.342),
            (103, 200.0),
            (104, 200.0),
            (110, 4000.0),
            (113, 6000.0),
            (130, 620.0),
            (133, 620.0),
        ]
        .into_iter()
        .collect();
        let n = param_notes(&g, "XYZXY", 12000.0);
        assert!(
            n.iter().any(|m| m.contains("$100") && m.contains("$103")),
            "{n:?}"
        );
        assert!(n.iter().any(|m| m.contains("$101") && m.contains("$104")));
        assert!(n.iter().any(|m| m.contains("$110") && m.contains("$113")));
        assert!(
            !n.iter().any(|m| m.contains("$130")),
            "même course : rien à dire"
        );
        assert!(
            !n.iter().any(|m| m.contains("$21")),
            "$21=0 est un choix, pas une erreur"
        );
        assert!(n.iter().any(|m| m.contains("$30")));
        assert_eq!(axis_name("XYZXY", 3), "X (2e moteur)");
        assert_eq!(axis_name("XYZ", 4), "#5");
    }

    /// #32: RESTART inside G41: the approach goes to the compensated path (X-3 with a
    /// Ø 6 tool), not to the programmed X0; on a controller doing the compensation
    /// itself, RESTART there is refused.
    #[test]
    fn reprise_dans_la_compensation() {
        let ctx = egui::Context::default();
        let mut app = shots::sim_app(3, &ctx);
        app.tools = vec![config::Tool {
            num: 1,
            desc: "fraise".into(),
            dia: 6.0,
            h: 0.0,
            flutes: 2,
            material: "Carbure".into(),
            dia_wear: 0.0,
            h_wear: 0.0,
            cut_len: 0.0,
            stick: 0.0,
        }];
        app.settings.current_tool = 1;
        app.load_text("g41.nc".into(), None, "G21 G90\nG0 X-10 Y-10 Z5\nG1 Z-1 F100\nG41 D1 G1 X0 Y-5\nY20\nX20\nG40 G1 X30 Y30\nG0 Z5\n");
        app.restart_line = 5;
        app.homed = true;
        app.prepare_restart();
        let Some(Confirm {
            action: ConfirmAct::Restart { pre, .. },
            ..
        }) = &app.confirm
        else {
            panic!("no restart")
        };
        assert!(pre.iter().any(|l| l == "G0X-3.000Y20.000"), "{pre:?}");
        app.confirm = None;
        app.caps.cutter_comp = true;
        app.prepare_restart();
        assert!(
            app.confirm.is_none(),
            "refused when the controller compensates"
        );
        assert!(refusal(&app).contains("G41/G42"), "{}", refusal(&app));
        app.send(Cmd::Disconnect);
    }

    #[test]
    fn recherche_et_lignes() {
        let t = "G0 X1\ng1 x2 (été)\nG1 X3";
        assert_eq!(find_ci(t, "G1", 0), Some((6, 8)));
        assert_eq!(find_ci(t, "G1", 7), Some((18, 20)));
        assert_eq!(find_ci(t, "Z", 0), None);
        let (r, n) = replace_all_ci(t, "g1", "G01");
        assert_eq!(n, 2);
        assert_eq!(r, "G0 X1\nG01 x2 (été)\nG01 X3");
        assert_eq!(line_start_char(t, 0), 0);
        assert_eq!(line_start_char(t, 2), 18);
        assert_eq!(line_of_char(t, 19), 2);
        assert_eq!(line_start_char(t, 9), t.chars().count());
    }

    /// #54: a code is a whole word (T6 is not T60 nor T6.5, M01 not in XM01), any case;
    /// ↑ goes back, both wrap around; MEMORY finds the line.
    #[test]
    fn recherche_code_mot_entier() {
        let t = "T60 M6\nG0 X1\nT6 M6\nm01\nXM01\nT6.5\nT6";
        assert_eq!(find_ci(t, "t6", 0), Some((13, 15)));
        assert_eq!(find_ci(t, "T6", 14), Some((33, 35)));
        assert_eq!(rfind_ci(t, "T6", 33), Some((13, 15)));
        assert_eq!(rfind_ci(t, "M01", t.chars().count()), Some((19, 22)));
        assert_eq!(replace_all_ci(t, "T6", "T7").1, 2);
        let mut e = Editor::new();
        e.set_doc("a.nc".into(), None, t.into(), true);
        e.find = "T6".into();
        assert!(e.find_next());
        assert_eq!(e.pending_sel, Some((13, 15)));
        assert_eq!(e.hit, Some(2));
        e.cursor = (13, 15);
        // ↑ before the first: wraps to the last
        assert!(e.find_prev());
        assert_eq!(e.pending_sel, Some((33, 35)));
        e.find = "T9".into();
        assert!(!e.find_prev());
        let lines: Vec<String> = t.split('\n').map(String::from).collect();
        assert_eq!(find_line(&lines, "M01", 0, true), Some(3));
        assert_eq!(
            find_line(&lines, "M01", 3, true),
            Some(3),
            "only one: wraps onto itself"
        );
        assert_eq!(find_line(&lines, "T6", 2, false), Some(6));
        assert_eq!(find_line(&lines, "T6", 6, true), Some(2));
        assert_eq!(find_line(&lines, "G99", 0, true), None);
    }

    #[test]
    fn annuler_retablir() {
        let mut e = Editor::new();
        e.set_doc("a.nc".into(), None, "G0".into(), true);
        e.replace_text("G1".into());
        assert!(e.dirty);
        e.undo();
        assert_eq!(e.text, "G0");
        assert!(!e.dirty);
        e.redo();
        assert_eq!(e.text, "G1");
        e.find = "g1".into();
        e.repl = "G2".into();
        e.replace_all();
        assert_eq!(e.text, "G2");
    }

    // ---- Axes A, B, C (#9) ------------------------------------------------------

    fn caps4() -> Capabilities {
        Capabilities::from_lines([
            "[OPT:VNMSL,35,1024,4,0]",
            "[AXS:4:XYZA]",
            "[FIRMWARE:grblHAL]",
        ])
    }

    /// A rotary axis stays in degrees in G20; continuous = modulo 360°, limited = the real angle.
    #[test]
    fn rotatif_en_degres_et_modulo() {
        let mut app = test_app();
        app.caps = caps4();
        app.settings.inch = true;
        app.st.mpos = [25.4, 0.0, 0.0];
        app.st.rm = [450.0, 0.0, 0.0];
        assert_eq!(app.ax_fmt(0, app.ax_m(0)), "1.0000", "X in inches");
        assert_eq!(
            app.ax_fmt(3, app.ax_m(3)),
            "90.000°",
            "A: degrees, modulo 360"
        );
        assert_eq!(app.ax_unit(3), "°");
        assert_eq!(fmt_deg(-30.0, true), "330.000°");
        assert_eq!(fmt_deg(720.0, true), "0.000°");
        assert_eq!(fmt_deg(359.99999, true), "0.000°");
        app.settings.rot_cont[0] = false;
        assert_eq!(
            app.ax_fmt(3, app.ax_m(3)),
            "450.000°",
            "limited: the real angle"
        );
        // jog step: 10° even in G20 (not 10 x 25.4), sent in G21
        app.step_idx = 2;
        assert_eq!(app.ax_step(3), 10.0);
        assert!((app.ax_step(0) - 0.254).abs() < 1e-9, "X: 0.01 in");
        match jog_cmd(3, app.ax_step(3), 1000.0) {
            Cmd::Line(l) => assert_eq!(l, "$J=G91G21A10.0000F1000"),
            _ => panic!(),
        }
    }

    /// Limited rotary axis: a jog beyond its software stop is refused, with the reason.
    #[test]
    fn butees_logicielles_rotatif() {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.caps = caps4();
        app.settings.rot_cont[0] = false;
        app.settings.rot_min[0] = -90.0;
        app.settings.rot_max[0] = 90.0;
        app.st.rm = [85.0, 0.0, 0.0];
        app.step_idx = 2; // 10°
        let mut a = Acts::default();
        app.jog_step(&mut a, 3, 1.0);
        assert!(a.cmds.is_empty(), "85 + 10 > 90: refused");
        assert!(
            app.jog_note
                .as_ref()
                .is_some_and(|(m, _)| m.contains("butée")),
            "{:?}",
            app.jog_note
        );
        app.jog_step(&mut a, 3, -1.0);
        assert_eq!(a.cmds.len(), 1, "towards the inside: allowed");
        app.step_idx = 1; // 1°
        app.jog_step(&mut a, 3, 1.0);
        assert_eq!(a.cmds.len(), 2, "85 + 1: allowed");
        // continuous rotation: no stop
        app.settings.rot_cont[0] = true;
        app.step_idx = 4;
        app.jog_step(&mut a, 3, 1.0);
        assert_eq!(a.cmds.len(), 3);
        let _ = ctx;
    }

    /// Program with A: blocked on 3 axes (line and reason), allowed on 4 axes.
    #[test]
    fn programme_avec_a_selon_la_machine() {
        let prog = "G21 G90\nG0 X0 Y0\nG1 A90 F500\nM30";
        let mut app = test_app();
        app.load_text("a.nc".into(), None, prog);
        assert!(app.blocked().is_some());
        assert_eq!(app.problems.len(), 1);
        assert_eq!(
            (app.problems[0].line, app.problems[0].reason.as_str()),
            (2, "Axe A absent sur ce contrôleur")
        );
        app.caps = caps4();
        app.recheck_mem();
        assert!(app.blocked().is_none(), "{:?}", app.problems);
    }

    /// Pause with a rotary axis: the return puts A back to its angle, tool up.
    #[test]
    fn retour_de_pause_avec_a() {
        let mut app = test_app();
        app.caps = caps4();
        let (tx, _rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);
        app.load_text("p.nc".into(), None, "G21 G90\nG1 X10 A30 F500\nX20\nM30");
        app.op_pause = Some(OpPause {
            next: 2,
            at: Some([-50.0, -40.0, -30.0]),
            at_rot: [30.0, 0.0, 0.0],
            gc: Some(gc("G1 G54 G17 G21 G90 G94 M5 M9")),
            unreliable: None,
            returning: false,
            hold: None,
        });
        app.st.mpos = [-50.0, -40.0, -20.0];
        app.st.rm = [75.0, 0.0, 0.0]; // turned during the pause
        app.st.state = "Idle".into();
        app.pause_cycle_start();
        let Some(Confirm {
            action: ConfirmAct::PauseReturn(lines),
            ..
        }) = &app.confirm
        else {
            panic!("no return asked: {:?}", app.console.back())
        };
        let z = lines
            .iter()
            .position(|l| l.starts_with("G53G0Z"))
            .expect("Z up");
        let a = lines
            .iter()
            .position(|l| l == "G53G0A30.000")
            .expect("A back to 30°");
        let xy = lines.iter().position(|l| l.starts_with("G53G0X")).unwrap();
        assert!(z < a && a < xy, "{lines:?}");
    }

    /// Jog of A through the simulator: the position follows, the display is modulo 360°.
    #[test]
    fn jog_a_simulateur() {
        let ctx = egui::Context::default();
        let mut app = shots::sim_app(4, &ctx);
        assert_eq!(
            app.caps
                .axis_list()
                .iter()
                .map(|a| a.letter)
                .collect::<String>(),
            "XYZA"
        );
        let a0 = app.ax_m(3);
        assert!((a0 - 370.0).abs() < 1e-3, "{a0}");
        assert_eq!(app.ax_fmt(3, a0), "10.000°");
        app.step_idx = 3; // 45°
        app.key_jog(3, 1.0);
        assert!(
            pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"
                && (a.ax_m(3) - 415.0).abs() < 1e-3),
            "A {}",
            app.ax_m(3)
        );
        assert_eq!(app.ax_fmt(3, app.ax_m(3)), "55.000°");
        // G10 L20 on A (ZERO of WORK A): work A becomes 0
        app.send(Cmd::Line("G10L20P0A0".into()));
        assert!(
            pump(&mut app, &ctx, 5, |a| a.ax_w(3).abs() < 1e-3),
            "work A {}",
            app.ax_w(3)
        );
        app.send(Cmd::Disconnect);
    }

    #[test]
    fn zoom_suit_la_fenetre() {
        let z = |w, h, n| (fit_zoom(vec2(w, h), n) * 1000.0).round() / 1000.0;
        assert_eq!(z(1920.0, 1080.0, 3), 1.239);
        assert_eq!(z(3840.0, 2160.0, 3), 2.477);
        assert_eq!(z(1366.0, 700.0, 3), 0.881); // Qosmio F60, Debian (#37)
        assert_eq!(z(1550.0, 740.0, 4), 1.0);
        assert_eq!(z(1550.0, 740.0, 5), 0.925);
    }

    /// 3, 4, 5 and 6 axes at 800x480, 1024x600, 1280x800 and 1920x1080: the axes
    /// shown are those of the controller; no touch button under 15 mm, 3 mm apart,
    /// no overlap; nothing outside the page at any size (smaller windows are
    /// zoomed out, #37).
    #[test]
    fn mise_en_page_3_a_6_axes() {
        for n in [3u8, 4, 5, 6] {
            let ctx = egui::Context::default();
            style_ctx(&ctx);
            let mut app = shots::sim_app(n, &ctx);
            let want: Vec<char> = app.caps.axis_list().iter().map(|a| a.letter).collect();
            assert_eq!(want.len(), n as usize, "{n} axes detected");
            for (w, h) in shots::RES {
                for (name, screen, sub) in shots::SCREENS {
                    app.screen = screen;
                    app.mach_sub = sub;
                    // a few frames: egui grids take their column widths from the frame before
                    let mut last: Vec<Rect> = vec![];
                    for i in 0..6 {
                        let _ = ctx.run(
                            crate::capture::input(
                                w / ctx.zoom_factor(),
                                h / ctx.zoom_factor(),
                                i as f64 * 0.1,
                            ),
                            |c| app.frame(c),
                        );
                        let now: Vec<Rect> = app.probes.iter().map(|p| p.rect).collect();
                        if i == 5 {
                            assert_eq!(
                                now, last,
                                "{name} {n} axes {w}x{h}: the layout must be stable (no jitter)"
                            );
                        }
                        last = now;
                    }
                    let shown: Vec<char> = app
                        .probes
                        .iter()
                        .filter_map(|p| p.name.strip_prefix("lettre "))
                        .filter_map(|l| l.chars().next())
                        .collect();
                    if matches!(screen, Screen::Jog | Screen::Offset) {
                        assert_eq!(shown, want, "{name} {n} axes {w}x{h}");
                    }
                    let pb = layout_problems(&app.probes, app.page_rect, app.settings.px_per_mm);
                    // under 1280x800 the whole interface is too big (separate ticket): only the
                    // axis zones are checked there, not GO TO nor what leaves the page
                    let bad: Vec<&String> = pb
                        .iter()
                        .filter(|p| {
                            w >= 1280.0 || !(p.ends_with("dépasse") || p.starts_with("GO TO"))
                        })
                        .collect();
                    assert!(
                        bad.is_empty(),
                        "{name} {n} axes {w}x{h}: {bad:?}\n{:?}",
                        app.probes
                            .iter()
                            .filter(|p| p.touch)
                            .map(|p| (p.name.clone(), p.rect))
                            .collect::<Vec<_>>()
                    );
                }
            }
            app.send(Cmd::Disconnect);
        }
    }

    /// #112: a long path, a program running, a window resized: no page is wider than its
    /// room, so nothing covers the positions.
    #[test]
    fn page_jamais_plus_large_que_sa_place() {
        let ctx = egui::Context::default();
        style_ctx(&ctx);
        let mut app = shots::sim_app(3, &ctx);
        let long = "un-dossier-au-nom-tres-long/".repeat(8);
        let mut bad = vec![];
        for (run, inch) in [(false, false), (true, true)] {
            app.streaming = run;
            app.settings.inch = inch;
            app.edit.name = "essai-vanadium.nc".into();
            app.edit.path = Some(PathBuf::from(format!("C:/{long}essai-vanadium.nc")));
            app.edit.status = "Vérification : 12 remarque(s)".into();
            for (w, h) in shots::RES
                .into_iter()
                .chain([(1819.0, 1025.0), (2560.0, 1080.0)])
            {
                for (screen, label) in MAIN_SCREENS {
                    app.screen = screen;
                    for i in 0..4 {
                        let z = ctx.zoom_factor();
                        let input = crate::capture::input(w / z, h / z, i as f64 * 0.1);
                        // the state is the one of the test, not of the simulator
                        let _ = ctx.run(input, |c| app.frame(c));
                        app.streaming = run;
                    }
                    // less than the margin of the page (10) covers nothing
                    if app.page_over > 5.0 {
                        bad.push(format!("{label} {w}x{h} run={run}: {:.0}", app.page_over));
                    }
                }
            }
        }
        app.streaming = false;
        app.send(Cmd::Disconnect);
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// #113: REPORT touched while a file is chosen: the file window stays over it.
    #[test]
    fn choix_de_fichier_devant_report() {
        let ctx = egui::Context::default();
        style_ctx(&ctx);
        let mut app = test_app();
        app.splash_done = true;
        app.report.open = true;
        let dir = std::env::temp_dir();
        app.browser = Some(Browser::new(dir, BrowseFor::Attach, String::new()));
        let layer = |id| egui::LayerId::new(egui::Order::Middle, egui::Id::new(id));
        let (rep, files) = (layer("report-window"), layer("file-browser"));
        for i in 0..8 {
            let z = ctx.zoom_factor();
            let mut input = crate::capture::input(1440.0 / z, 900.0 / z, i as f64 * 0.1);
            // a real touch on the part of REPORT left of the file window
            if i == 4 || i == 5 {
                let r = ctx.memory(|m| m.area_rect(rep.id)).expect("REPORT drawn");
                let pos = pos2(r.left() + 12.0, r.center().y);
                assert_eq!(ctx.layer_id_at(pos), Some(rep), "the touch is on REPORT");
                input.events.push(egui::Event::PointerMoved(pos));
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: i == 4,
                    modifiers: Default::default(),
                });
            }
            let _ = ctx.run(input, |c| app.frame(c));
        }
        let order: Vec<_> = ctx.memory(|m| m.layer_ids().collect());
        let at = |l| order.iter().position(|x| *x == l).expect("window drawn");
        assert!(at(files) > at(rep), "{order:?}");
    }

    // ---- Parameter export / import (#6) ------------------------------------------

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vanadium-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// #45: BACK returns to the folders visited before, in reverse order; BACK does not stack.
    #[test]
    fn navigateur_retour_dossier_precedent() {
        let root = temp_dir("browser-back");
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        let mut b = Browser::new(root.clone(), BrowseFor::Import, String::new());
        assert!(b.back.is_empty());
        b.go(root.join("a"));
        b.go(root.join("a/b"));
        b.go(root.clone()); // like HOME
        assert_eq!(b.back.len(), 3);
        b.go_back();
        assert_eq!(b.dir, root.join("a/b"));
        b.go_back();
        assert_eq!(b.dir, root.join("a"));
        assert!(
            b.entries.iter().any(|(n, d)| n == "b" && *d),
            "{:?}",
            b.entries
        );
        b.go_back();
        assert_eq!(b.dir, root);
        assert!(b.back.is_empty());
        b.go_back(); // nothing left: stays
        assert_eq!(b.dir, root);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// #45: a relative folder becomes absolute, so PARENT never ends on "".
    #[test]
    fn navigateur_dossier_relatif_absolu() {
        let b = Browser::new(PathBuf::from("src"), BrowseFor::Import, String::new());
        assert!(b.dir.is_absolute(), "{}", b.dir.display());
        assert!(b.dir.parent().is_some_and(|p| p.is_dir()));
    }

    /// #19: a custom macro is created in MACHINE > MACROS (number free, M100-M199, no
    /// nesting, no M6), unblocks the program calling it, needs $H when it moves the
    /// axes, runs from the program and with RUN, and goes away with DELETE.
    #[test]
    fn macro_perso_creer_lancer_supprimer() {
        let ctx = egui::Context::default();
        let mut app = sim_app(&ctx, "G21 G90\nM188\nG0 X0");
        assert!(app.blocked().is_some(), "M188 unknown: blocked");
        app.macro_sel = MacroSel::User(0);
        let d = app.user_draft(0);
        assert_eq!(d.m.num, 100, "first free number");
        d.m.num = 188;
        d.m.title = "Aller-retour".into();
        d.m.body = "G21 G91\nG1 X1 F3000\nG1 X-1\nG90\n".into();
        assert_eq!(app.save_user_macro(), Ok(188));
        assert!(app.macro_sel == MacroSel::User(188));
        // the set is global: the test publishes its own macro (the others are not touched)
        usermacro::insert_global(app.umacros[&188].clone());
        app.macros_changed();
        assert_eq!(app.blocked(), None, "{:?}", app.problems);
        // refusals: same number, nested macro, M6, out of range
        for (num, body, why) in [
            (188, "M8", "existe"),
            (189, "M188", "appeler"),
            (189, "T2 M6", "M6"),
            (99, "M8", "M100"),
        ] {
            app.udraft = Some(MacroDraft {
                orig: None,
                m: UserMacro {
                    num,
                    title: String::new(),
                    body: body.into(),
                },
                note: None,
            });
            let e = app.save_user_macro().unwrap_err();
            assert!(e.contains(why), "{num} {body}: {e}");
        }
        app.udraft = None;
        // it moves the axes: refused before ZERO RET ($H)
        app.homed = false;
        app.cycle_start();
        assert!(!app.streaming, "no $H: refused");
        assert!(app.macro_home_block(&["M188".into()]).is_some());
        app.homed = true;
        app.cycle_start();
        assert!(app.streaming, "{:?}", app.console);
        assert!(
            pump(&mut app, &ctx, 10, |a| !a.streaming),
            "program with the macro finished"
        );
        // RUN (confirmed)
        assert!(pump(&mut app, &ctx, 5, |a| a.st.state == "Idle"));
        app.confirm = Some(Confirm {
            title: String::new(),
            text: String::new(),
            action: ConfirmAct::RunMacro(188),
        });
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(
            app.streaming && app.mdi_running,
            "{:?}",
            app.console.iter().rev().take(4).collect::<Vec<_>>()
        );
        assert!(pump(&mut app, &ctx, 10, |a| !a.streaming), "RUN finished");
        // export: the custom macro goes with the parameters
        assert!(app
            .params_bundle()
            .macros
            .iter()
            .any(|(id, t)| id == "m188" && t.starts_with("(Aller-retour)")));
        // DELETE (confirmed): gone, the program is blocked again
        app.confirm = Some(Confirm {
            title: String::new(),
            text: String::new(),
            action: ConfirmAct::DeleteMacro(188),
        });
        act(&mut app, &ctx, UiAct::Confirm(true));
        assert!(app.umacros.is_empty());
        app.send(Cmd::Disconnect);
    }

    /// Export on one computer, import on another: same settings, tools, macros and
    /// shop data; this computer's port is kept; a copy of the previous parameters is made.
    #[test]
    fn export_puis_import() {
        let mut src = test_app();
        src.settings.inch = true;
        src.settings.jog_feed = 777.0;
        src.settings.rot_cont[0] = false;
        src.settings.port = "/dev/ttyACM0".into();
        src.tools = config::default_tools();
        src.tools[0].desc = "Fraise 6 mm 3 dents".into();
        src.macros.insert(
            "m6",
            ("G53 G0 Z0\nM0\n".into(), Some("G53 G0 Z0\nM0\n".into())),
        );
        src.macros.insert(
            "warmup",
            (
                "S{SMAX} M3\nG4 P60\nM5\n".into(),
                Some("S{SMAX} M3\nG4 P60\nM5\n".into()),
            ),
        );
        src.settings.warmup_on = true;
        src.settings.warmup_after_h = 7.5;
        src.settings.current_tool = 3;
        src.settings.serial = 40;
        src.shop.parts = 12;
        src.offsets.insert("G54".into(), [-200.0, -150.0, -60.0]);
        let dir = temp_dir("export");
        let f = src.write_params(&dir, "vanadium-parametres").unwrap();
        assert!(f.extension().is_some_and(|e| e == "vanadium"));
        let b = backup::Bundle::parse(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(
            b.offsets,
            vec![("G54".to_string(), [-200.0, -150.0, -60.0], [0.0; 3])]
        );
        assert_eq!(
            b.macros,
            vec![
                ("m6".to_string(), "G53 G0 Z0\nM0\n".to_string()),
                ("warmup".to_string(), "S{SMAX} M3\nG4 P60\nM5\n".to_string())
            ],
            "only the edited macros"
        );

        let mut dst = test_app();
        dst.settings.port = "/dev/ttyUSB9".into();
        dst.settings.current_tool = 1;
        dst.settings.serial = 55;
        let plan = ImportPlan::new(f.clone(), b);
        assert_eq!(
            plan.take,
            [true, true, true, true, false, false],
            "offsets: only when asked"
        );
        let mut p2 = plan;
        p2.take[4] = true;
        let done = dst.apply_import(&p2, &dir);
        assert!(dst.settings.inch && dst.settings.jog_feed == 777.0 && !dst.settings.rot_cont[0]);
        assert_eq!(
            dst.settings.port, "/dev/ttyUSB9",
            "port of this computer kept"
        );
        // vérifs 2026-12-05: the tool really in the spindle stays (T3 from the export would
        // skip the next M6 T3 and cut with T1's length); serial numbers never go back
        assert_eq!(dst.settings.current_tool, 1);
        assert_eq!(dst.settings.serial, 55);
        assert_eq!(dst.tools, src.tools);
        assert_eq!(dst.macros["m6"].0, "G53 G0 Z0\nM0\n");
        assert_eq!(dst.macros["warmup"].0, "S{SMAX} M3\nG4 P60\nM5\n");
        assert!(
            dst.settings.warmup_on && dst.settings.warmup_after_h == 7.5,
            "warm-up setting (#51)"
        );
        assert_eq!(dst.shop.parts, 12);
        assert!(
            done.iter().any(|d| d.contains("NON écrits")),
            "not connected: offsets not written {done:?}"
        );
        let copies = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("avant-import-"))
            .count();
        assert_eq!(copies, 1, "copy of the previous parameters");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Imported work offsets are written to the controller (simulator, 4 axes: A too).
    #[test]
    fn import_decalages_simulateur() {
        let ctx = egui::Context::default();
        let mut app = shots::sim_app(4, &ctx);
        let b = backup::Bundle {
            version: "0.1.3".into(),
            date: "x".into(),
            offsets: vec![
                ("G55".into(), [1.5, 2.0, -3.0], [45.0, 0.0, 0.0]),
                ("G59.3".into(), [9.0; 3], [0.0; 3]),
            ],
            ..Default::default()
        };
        let mut plan = ImportPlan::new("p.vanadium".into(), b);
        plan.take[4] = true;
        let dir = temp_dir("import-offsets");
        let done = app.apply_import(&plan, &dir);
        assert!(done.iter().any(|d| d.contains("2 décalage")), "{done:?}");
        assert!(
            pump(&mut app, &ctx, 5, |a| a.offsets.get("G55")
                == Some(&[1.5, 2.0, -3.0])
                && a.rot_offsets
                    .get("G55")
                    .is_some_and(|r| (r[0] - 45.0).abs() < 1e-6)),
            "G55 {:?} {:?}",
            app.offsets.get("G55"),
            app.rot_offsets.get("G55")
        );
        let _ = std::fs::remove_dir_all(&dir);
        app.send(Cmd::Disconnect);
    }

    /// The operator's station says that X of a lathe is a diameter, as the JOG page does.
    #[test]
    fn nom_de_x_au_tour() {
        let mut app = test_app();
        assert_eq!(app.ax_name(0), "X");
        app.settings.machine = Some(config::MachineType::Lathe);
        let shown = app.ax_k(0);
        assert_eq!(app.ax_name(0), if shown == 2.0 { "XØ" } else { "XR" });
        assert_eq!(app.ax_name(2), "Z");
    }

    /// Capture mode: one PNG of the interface, frame time measured.
    #[test]
    fn mode_capture_image() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        style_ctx(&ctx);
        let mut app = shots::sim_app(6, &ctx);
        let mut raster = crate::capture::Raster::default();
        let s = shots::shot(
            &mut app,
            &ctx,
            &mut raster,
            1280.0,
            800.0,
            Screen::Jog,
            MachSub::Current,
        );
        assert_eq!(s.img.dimensions(), (1280, 800));
        // not an empty image: the white digits of WORK X are there
        let k = 1280.0 / ctx.screen_rect().width();
        let r = s.probes.iter().find(|p| p.name == "WORK X").unwrap().rect * k;
        let white = s
            .img
            .enumerate_pixels()
            .filter(|(x, y, p)| {
                r.contains(pos2(*x as f32, *y as f32)) && p.0[..3].iter().all(|c| *c > 200)
            })
            .count();
        assert!(white > 100, "{white}");
        assert!(s.frame < Duration::from_millis(50), "frame {:?}", s.frame);
        let dir = std::env::temp_dir().join(format!("vanadium-capture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("jog.png");
        s.img.save(&f).unwrap();
        assert!(std::fs::metadata(&f).unwrap().len() > 10_000);
        let _ = std::fs::remove_dir_all(&dir);
        app.send(Cmd::Disconnect);
    }
}

// ---------------------------------------------------------------------------
// Capture mode: every screen x axes x resolution drawn off-screen into PNG files
// ---------------------------------------------------------------------------

/// Touch target drawn this frame (axis buttons of JOG, positions), checked by the layout tests.
#[derive(Clone, Debug)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub struct Probe {
    pub name: String,
    pub rect: Rect,
    /// Touch button (minimum size and spacing apply).
    pub touch: bool,
}

#[cfg(not(target_arch = "wasm32"))]
pub mod shots {
    use super::*;
    use crate::capture::{input, Raster};

    /// Resolutions of the review: Pi 4 touch 7", tablet 7", tablet 10", PC.
    pub const RES: [(f32, f32); 5] = [
        (800.0, 480.0),
        (1024.0, 600.0),
        (1280.0, 800.0),
        (1366.0, 700.0),
        (1920.0, 1080.0),
    ];

    pub struct Shot {
        pub img: image::RgbaImage,
        /// Mean time of one frame (interface + tessellation), CPU.
        pub frame: Duration,
        pub probes: Vec<Probe>,
        /// Area of the page (between the bars), in points.
        pub page: Rect,
    }

    /// The application connected to the simulator with `n` axes, unlocked,
    /// rotary axes at a few angles (A beyond 360° to show the modulo).
    pub fn sim_app(n: u8, ctx: &egui::Context) -> App {
        let port = match n {
            3 => SIM_PORT.to_string(),
            n => link::SIM_FAMILY
                .iter()
                .find(|(_, k)| *k == crate::sim::SimKind::HalAxes(n))
                .map(|(p, _)| p.to_string())
                .unwrap_or_default(),
        };
        sim_app_on(port, ctx)
    }

    fn sim_app_on(port: String, ctx: &egui::Context) -> App {
        let mut app = App::build(
            config::Settings {
                english: false,
                warmup_on: false,
                machine: Some(config::MachineType::Mill),
                power_up: false,
                ..Default::default()
            },
            vec![],
        );
        // never touch the operator's settings, counters and history
        app.dry = true;
        app.splash_done = true;
        app.port = port;
        app.know_mill();
        app.connect(ctx);
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end && !(app.grbl_ready && app.st.state != "Déconnecté") {
            app.poll_events();
            std::thread::sleep(Duration::from_millis(10));
        }
        app.send(Cmd::Line("$X".into()));
        let moves: String = app
            .caps
            .axis_list()
            .iter()
            .filter(|a| a.rotary())
            .zip([370.0, -30.0, 90.0])
            .map(|(a, v)| format!("{}{v}", a.letter))
            .collect();
        app.send(Cmd::Line(format!("G90G0X-60Y-40Z-15{moves}")));
        let end = Instant::now() + Duration::from_secs(8);
        while Instant::now() < end
            && !(app.st.state == "Idle" && (app.st.wpos[2] + 15.0).abs() < 1e-3)
        {
            app.poll_events();
            std::thread::sleep(Duration::from_millis(10));
        }
        // a program on the rotary axes present (none on 3 axes)
        let rot: Vec<char> = app
            .caps
            .axis_list()
            .iter()
            .filter(|a| a.rotary())
            .map(|a| a.letter)
            .collect();
        let mut prog = String::from("G21 G90 G54\nG0 X0 Y0 Z5\nG1 Z-1 F300\n");
        for (i, c) in rot.iter().enumerate() {
            prog += &format!("G1 X{} {c}{} F600\n", 10 * (i + 1), 45 * (i + 1));
        }
        prog += "G1 X40 Y20\nG0 Z5\nM30\n";
        app.load_text("rotatif.nc".into(), None, &prog);
        app.restart_line = 3.min(2 + rot.len());
        app.send(Cmd::Hidden("$#".into()));
        let end = Instant::now() + Duration::from_millis(300);
        while Instant::now() < end {
            app.poll_events();
            std::thread::sleep(Duration::from_millis(10));
        }
        app
    }

    /// One screen of the application, `w` x `h` points.
    pub(super) fn shot(
        app: &mut App,
        ctx: &egui::Context,
        raster: &mut Raster,
        w: f32,
        h: f32,
        screen: Screen,
        sub: MachSub,
    ) -> Shot {
        shot_view(app, ctx, raster, w, h, screen, sub, MemView::Graphics)
    }

    #[allow(clippy::too_many_arguments)] // `shot` with the view of MEMORY
    fn shot_view(
        app: &mut App,
        ctx: &egui::Context,
        raster: &mut Raster,
        w: f32,
        h: f32,
        screen: Screen,
        sub: MachSub,
        view: MemView,
    ) -> Shot {
        app.screen = screen;
        app.mach_sub = sub;
        app.mem_view = view;
        let mut total = Duration::ZERO;
        let mut out = None;
        const N: u32 = 6;
        for i in 0..N {
            app.poll_events();
            app.whats_new = None;
            let t0 = Instant::now();
            let o = ctx.run(
                input(w / ctx.zoom_factor(), h / ctx.zoom_factor(), i as f64 * 0.1),
                |c| app.frame(c),
            );
            let prims = ctx.tessellate(o.shapes.clone(), o.pixels_per_point);
            if i >= 2 {
                total += t0.elapsed(); // the first frames load fonts and images
            }
            raster.update(&o.textures_delta);
            out = Some((o, prims));
        }
        let (o, prims) = out.expect("frame");
        let img = raster.draw(&prims, w as usize, h as usize, o.pixels_per_point, tc::BG);
        Shot {
            img,
            frame: total / (N - 2),
            probes: app.probes.clone(),
            page: app.page_rect,
        }
    }

    /// Screens of the review.
    pub(super) const SCREENS: [(&str, Screen, MachSub); 4] = [
        ("jog", Screen::Jog, MachSub::Current),
        ("offset", Screen::Offset, MachSub::Current),
        ("current", Screen::Machine, MachSub::Current),
        ("memory", Screen::Memory, MachSub::Current),
    ];

    /// One page of a demonstration machine into `dir/name.png`, in the language of `app`.
    fn page(
        app: &mut App,
        cx: (&egui::Context, &mut Raster),
        file: std::path::PathBuf,
        (screen, sub, view): (Screen, MachSub, MemView),
    ) -> std::io::Result<()> {
        app.fw_msgs.clear();
        let en = app.settings.english;
        app.tools = [
            (
                1,
                if en { "End mill 6 mm" } else { "Fraise 6 mm" },
                6.0,
                0.0,
            ),
            (2, if en { "V-bit 60°" } else { "Pointe 60°" }, 6.0, -4.2),
            (3, if en { "Drill 3 mm" } else { "Foret 3 mm" }, 3.0, 11.35),
        ]
        .map(|(num, desc, dia, h)| config::Tool {
            num,
            desc: desc.into(),
            dia,
            h,
            flutes: 2,
            material: "Carbide".into(),
            dia_wear: 0.0,
            h_wear: 0.0,
            cut_len: 20.0,
            stick: 30.0,
        })
        .into();
        app.settings.current_tool = 1;
        app.gfx.part = true;
        let s = shot_view(app, cx.0, cx.1, 1280.0, 720.0, screen, sub, view);
        s.img.save(file).map_err(std::io::Error::other)
    }

    /// The example program, without the tool changes, which wait for the operator.
    fn demo_app(ctx: &egui::Context) -> App {
        let mut app = sim_app(3, ctx);
        let prog: Vec<&str> = include_str!("../assets/exemples/essai-vanadium.nc")
            .lines()
            .filter(|l| !l.contains("M6"))
            .collect();
        app.load_text("essai-vanadium.nc".into(), None, &prog.join("\n"));
        app.homed = true;
        app
    }

    /// A Mach3 USB board (simulated) with two outputs being tested.
    fn demo_mach3(ctx: &egui::Context) -> App {
        let mut app = sim_app_on(MACH3_SIM.into(), ctx);
        (app.screen, app.mach_sub) = (Screen::Machine, MachSub::Diagnostic);
        app.diag_set(Some(diag::Test { on: 1, duty: 500 }));
        let end = Instant::now() + Duration::from_millis(700);
        while Instant::now() < end {
            app.poll_events();
            app.diag_tick(ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
        app
    }

    fn demo_motors(app: &mut App, tab: usize) {
        app.diag_set(None);
        app.mach3_tab = tab;
        app.mach3_sync();
        for (n, v) in [(100, 640.0), (110, 6000.0), (120, 200.0), (646, 300.0)] {
            app.mach3_edit.insert(n, v);
        }
    }

    fn run_until(app: &mut App, end: Instant) {
        while Instant::now() < end {
            app.poll_events();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// `--capture DIR tour`: images of the README, in English. `run-NN.png` follow a program,
    /// for the GIF (docs/screenshots/gif.sh).
    pub fn tour(dir: &std::path::Path) -> std::io::Result<String> {
        std::fs::create_dir_all(dir)?;
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        style_ctx(&ctx);
        let mut raster = Raster::default();
        let mut take = |app: &mut App, name: &str, screen, sub, view| {
            app.settings.english = true;
            let file = dir.join(format!("{name}.png"));
            page(app, (&ctx, &mut raster), file, (screen, sub, view))
        };
        use MemView::{Check, Graphics};
        let mut start = App::build(config::Settings::default(), vec![]);
        start.dry = true;
        take(
            &mut start,
            "start",
            Screen::Memory,
            MachSub::Setting,
            Graphics,
        )?;

        let mut app = demo_app(&ctx);
        for (name, screen) in [
            ("jog", Screen::Jog),
            ("edit", Screen::Edit),
            ("offset", Screen::Offset),
            ("tool", Screen::Tool),
            ("mdi", Screen::Mdi),
        ] {
            take(&mut app, name, screen, MachSub::Setting, Graphics)?;
        }
        app.vps_tab = VpsTab::Paths;
        take(&mut app, "vps", Screen::Vps, MachSub::Setting, Graphics)?;
        app.screen = Screen::Memory;
        app.cycle_start();
        let t0 = Instant::now();
        for i in 0..40u32 {
            run_until(&mut app, t0 + Duration::from_millis(1200) * (i + 1));
            let name = format!("run-{i:02}");
            take(&mut app, &name, Screen::Memory, MachSub::Setting, Graphics)?;
        }
        take(&mut app, "check", Screen::Memory, MachSub::Setting, Check)?;

        let mut app = demo_mach3(&ctx);
        take(
            &mut app,
            "diagnostic",
            Screen::Machine,
            MachSub::Diagnostic,
            Graphics,
        )?;
        demo_motors(&mut app, 0);
        take(
            &mut app,
            "motors",
            Screen::Machine,
            MachSub::Parameters,
            Graphics,
        )?;
        Ok(String::new())
    }

    /// The sketch of every VPS template and of the common parameters (the page shows
    /// those when their name is touched), in the current folder.
    fn help_vps() -> std::io::Result<String> {
        use vps_page::Param;
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        style_ctx(&ctx);
        let mut raster = Raster::default();
        let mut app = demo_app(&ctx);
        app.vps_tab = VpsTab::Paths;
        app.vps_show_sketch = true;
        let dxf = std::path::PathBuf::from("essai-vanadium.dxf");
        std::fs::write(&dxf, include_str!("../assets/exemples/essai-vanadium.dxf"))?;
        let mut a = Acts::default();
        a.ui.push(UiAct::DrawingFile(dxf));
        app.apply(a, &ctx);
        let names = [
            "facing",
            "rectpocket",
            "circpocket",
            "rectcontour",
            "circcontour",
            "slot",
            "drillgrid",
            "boltcircle",
            "engrave",
            "import",
            "rectboss",
            "circboss",
            "holelist",
            "chamfer",
        ];
        let mut shots: Vec<_> = (0..names.len()).map(|k| (names[k], k, None)).collect();
        for (n, p) in [
            ("p-depth", Param::Depth),
            ("p-stepz", Param::StepZ),
            ("p-safez", Param::SafeZ),
            ("p-feed", Param::Feed),
            ("p-plunge", Param::Plunge),
            ("p-climb", Param::Climb),
        ] {
            shots.push((n, 1, Some(p)));
        }
        for (l, en) in [("fr", false), ("en", true)] {
            app.settings.english = en;
            for (name, kind, param) in &shots {
                (app.vps_kind, app.vps_param) = (*kind, *param);
                let what = (Screen::Vps, MachSub::Setting, MemView::Graphics);
                let file = format!("{l}-vps-{name}.png").into();
                page(&mut app, (&ctx, &mut raster), file, what)?;
            }
            // the work plan, finished then at the middle of its simulation
            app.plan_demo();
            for (name, at) in [("plan", 1.0), ("plan-sim", 0.45)] {
                app.plan_at(at);
                app.vps_tab = VpsTab::Plan;
                let what = (Screen::Vps, MachSub::Setting, MemView::Graphics);
                let file = format!("{l}-vps-{name}.png").into();
                page(&mut app, (&ctx, &mut raster), file, what)?;
            }
            if let Some(pdf) = app.plan_sheet() {
                std::fs::write(format!("{l}-fiche.pdf"), pdf)?;
            }
            app.vps_tab = VpsTab::Paths;
        }
        Ok(String::new())
    }

    /// `--capture DIR vps`: the VPS images only.
    pub fn vps(dir: &std::path::Path) -> std::io::Result<String> {
        std::fs::create_dir_all(dir)?;
        std::env::set_current_dir(dir)?;
        help_vps()
    }

    /// `--capture DIR help`: screens of the HELP sheets, `fr-NAME.png` and `en-NAME.png`
    /// (docs/help/images.py adds the numbers).
    pub fn help(dir: &std::path::Path) -> std::io::Result<String> {
        std::fs::create_dir_all(dir.join("grbl-programmes"))?;
        std::env::set_current_dir(dir)?; // no folder of this computer on the images
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        style_ctx(&ctx);
        let mut raster = Raster::default();
        let mut take = |app: &mut App, name: &str, screen, sub| -> std::io::Result<()> {
            app.settings.prog_dir = "grbl-programmes".into();
            for (l, en) in [("fr", false), ("en", true)] {
                app.settings.english = en;
                let file = format!("{l}-{name}.png").into();
                let what = (screen, sub, MemView::Graphics);
                page(app, (&ctx, &mut raster), file, what)?;
            }
            Ok(())
        };
        let mut start = App::build(config::Settings::default(), vec![]);
        start.dry = true;
        take(&mut start, "start", Screen::Memory, MachSub::Setting)?;

        let mut app = demo_app(&ctx);
        std::fs::write(
            "grbl-programmes/essai-vanadium.nc",
            include_str!("../assets/exemples/essai-vanadium.nc"),
        )?;
        app.settings.prog_dir = "grbl-programmes".into();
        app.lp_scan();
        app.lp_select("essai-vanadium.nc".into());
        for (name, screen) in [
            ("jog", Screen::Jog),
            ("edit", Screen::Edit),
            ("offset", Screen::Offset),
            ("tool", Screen::Tool),
            ("mdi", Screen::Mdi),
            ("listprog", Screen::ListProg),
            ("probe", Screen::Vps),
        ] {
            take(&mut app, name, screen, MachSub::Setting)?;
        }
        app.vps_tab = VpsTab::Paths;
        take(&mut app, "vps", Screen::Vps, MachSub::Setting)?;
        for (name, sub) in [
            ("setting", MachSub::Setting),
            ("params", MachSub::Parameters),
            ("calib", MachSub::Calibration),
        ] {
            take(&mut app, name, Screen::Machine, sub)?;
        }
        app.screen = Screen::Memory;
        app.cycle_start();
        run_until(&mut app, Instant::now() + Duration::from_secs(16));
        take(&mut app, "memory", Screen::Memory, MachSub::Setting)?;

        let mut app = demo_mach3(&ctx);
        take(&mut app, "diagnostic", Screen::Machine, MachSub::Diagnostic)?;
        for (tab, name) in ["motors", "inputs", "outputs", "homing"].iter().enumerate() {
            demo_motors(&mut app, tab);
            take(&mut app, name, Screen::Machine, MachSub::Parameters)?;
        }
        help_vps()
    }

    /// Writes one PNG per (screen, axes, resolution) into `dir`, and `rapport.txt`
    /// (frame times, layout checks). Returns the report.
    /// `--capture DIR demo`: the main screens while a program runs (review of the look).
    pub fn demo(dir: &std::path::Path) -> std::io::Result<String> {
        std::fs::create_dir_all(dir)?;
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        style_ctx(&ctx);
        let mut app = sim_app(3, &ctx);
        // without the tool changes, which wait for the operator
        let prog: Vec<&str> = include_str!("../assets/exemples/essai-vanadium.nc")
            .lines()
            .filter(|l| !l.contains("M6"))
            .collect();
        app.load_text("essai-vanadium.nc".into(), None, &prog.join("\n"));
        app.homed = true;
        let mut raster = Raster::default();
        let mut report = String::new();
        let mut take = |app: &mut App, name: &str, screen, sub, view| -> std::io::Result<()> {
            for (w, h) in [(1024.0, 600.0), (1366.0, 700.0), (1920.0, 1080.0)] {
                let s = shot_view(app, &ctx, &mut raster, w, h, screen, sub, view);
                s.img
                    .save(dir.join(format!("{name}_{}x{}.png", w as u32, h as u32)))
                    .map_err(std::io::Error::other)?;
                report += &format!("{name} {w}x{h} {:.2} ms\n", s.frame.as_secs_f64() * 1000.0);
            }
            Ok(())
        };
        use MemView::{Check, Graphics, Program};
        take(&mut app, "pret", Screen::Memory, MachSub::Setting, Graphics)?;
        take(&mut app, "jog", Screen::Jog, MachSub::Setting, Graphics)?;
        take(
            &mut app,
            "offset",
            Screen::Offset,
            MachSub::Setting,
            Graphics,
        )?;
        take(&mut app, "outils", Screen::Tool, MachSub::Setting, Graphics)?;
        take(&mut app, "edit", Screen::Edit, MachSub::Setting, Graphics)?;
        take(&mut app, "mdi", Screen::Mdi, MachSub::Setting, Graphics)?;
        take(&mut app, "vps", Screen::Vps, MachSub::Setting, Graphics)?;
        take(
            &mut app,
            "listprog",
            Screen::ListProg,
            MachSub::Setting,
            Graphics,
        )?;
        for (name, sub) in [
            ("mach-param", MachSub::Parameters),
            ("mach-setting", MachSub::Setting),
            ("mach-alarmes", MachSub::Alarms),
            ("mach-current", MachSub::Current),
            ("mach-macros", MachSub::Macros),
            ("mach-calib", MachSub::Calibration),
            ("mach-maint", MachSub::Maintenance),
            ("mach-diag", MachSub::Diagnostic),
        ] {
            take(&mut app, name, Screen::Machine, sub, Graphics)?;
        }
        for (name, m) in [
            ("plasma", config::MachineType::Plasma),
            ("tour", config::MachineType::Lathe),
        ] {
            app.settings.machine = Some(m);
            take(&mut app, name, Screen::Memory, MachSub::Setting, Graphics)?;
            take(
                &mut app,
                &format!("{name}-jog"),
                Screen::Jog,
                MachSub::Setting,
                Graphics,
            )?;
            take(
                &mut app,
                &format!("{name}-vps"),
                Screen::Vps,
                MachSub::Setting,
                Graphics,
            )?;
        }
        app.settings.machine = Some(config::MachineType::Mill);
        app.grbl_motors = true;
        take(
            &mut app,
            "mach-moteurs",
            Screen::Machine,
            MachSub::Parameters,
            Graphics,
        )?;
        app.grbl_motors = false;
        let mut start = App::build(config::Settings::default(), vec![]);
        start.dry = true;
        take(
            &mut start,
            "accueil",
            Screen::Memory,
            MachSub::Setting,
            Graphics,
        )?;
        app.screen = Screen::Memory;
        app.cycle_start();
        let wait = |app: &mut App, s: u64| {
            let end = Instant::now() + Duration::from_secs(s);
            while Instant::now() < end {
                app.poll_events();
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait(&mut app, 14);
        take(
            &mut app,
            "marche",
            Screen::Memory,
            MachSub::Setting,
            Graphics,
        )?;
        take(
            &mut app,
            "marche_prog",
            Screen::Memory,
            MachSub::Setting,
            Program,
        )?;
        take(
            &mut app,
            "marche_check",
            Screen::Memory,
            MachSub::Setting,
            Check,
        )?;
        app.send(Cmd::Realtime(rt::FEED_HOLD));
        wait(&mut app, 2);
        take(
            &mut app,
            "pause",
            Screen::Memory,
            MachSub::Setting,
            Graphics,
        )?;
        Ok(report)
    }

    pub fn run(dir: &std::path::Path) -> std::io::Result<String> {
        std::fs::create_dir_all(dir)?;
        let mut report = String::from("VANADIUM NC : captures (écran x axes x résolution)\n\n");
        let mut times: Vec<(u8, Duration)> = vec![];
        for n in [3u8, 4, 5, 6] {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            style_ctx(&ctx);
            let mut app = sim_app(n, &ctx);
            let mut raster = Raster::default();
            let mut sum = Duration::ZERO;
            for (name, screen, sub) in SCREENS {
                for (w, h) in RES {
                    let s = shot(&mut app, &ctx, &mut raster, w, h, screen, sub);
                    let file = dir.join(format!("{name}_{n}axes_{}x{}.png", w as u32, h as u32));
                    s.img.save(&file).map_err(std::io::Error::other)?;
                    let problems = layout_problems(&s.probes, s.page, app.settings.px_per_mm);
                    report += &format!(
                        "{:<8} {n} axes {:>4}x{:<4}  image {:>5.1} ms  {}\n",
                        name,
                        w as u32,
                        h as u32,
                        s.frame.as_secs_f64() * 1000.0,
                        match (problems.is_empty(), w < 1260.0 || h < 740.0) {
                            (true, _) => "mise en page OK".to_string(),
                            (false, true) => format!(
                                "[sous le minimum de l'interface 1260x740 : ticket séparé] {}",
                                problems.join(" ; ")
                            ),
                            (false, false) => problems.join(" ; "),
                        }
                    );
                    sum += s.frame;
                }
            }
            times.push((n, sum / (SCREENS.len() * RES.len()) as u32));
            app.send(Cmd::Disconnect);
        }
        // plasma interface (#40), on both simulators
        for (sim, port) in [("grbl", SIM_PORT), ("grblhal", SIM_HAL_PORT)] {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            style_ctx(&ctx);
            let mut app = sim_app_on(port.to_string(), &ctx);
            let mut raster = Raster::default();
            let mut shots = vec![("question", Screen::Jog, MachSub::Current)];
            shots.extend(SCREENS);
            shots.extend([
                ("tool", Screen::Tool, MachSub::Current),
                ("vps", Screen::Vps, MachSub::Current),
                ("setting", Screen::Machine, MachSub::Setting),
            ]);
            for (name, screen, sub) in shots {
                app.settings.machine = (name != "question").then_some(config::MachineType::Plasma);
                if name == "question" {
                    let r = |name: &str, thick, amps| config::CutRow {
                        name: name.into(),
                        thick,
                        amps,
                        ..Default::default()
                    };
                    app.settings.chart = vec![
                        r("Acier", 3.0, 45.0),
                        r("Aluminium", 6.35, 65.0),
                        r("", 0.0, 0.0),
                    ];
                }
                let s = shot(&mut app, &ctx, &mut raster, 1366.0, 768.0, screen, sub);
                s.img
                    .save(dir.join(format!("plasma-{sim}-{name}.png")))
                    .map_err(std::io::Error::other)?;
            }
            app.send(Cmd::Disconnect);
        }
        // automatic changer (#15): normal, then after an interrupted change
        {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            style_ctx(&ctx);
            let port = link::SIM_FAMILY
                .iter()
                .find(|(_, k)| *k == crate::sim::SimKind::Fluid)
                .map(|(p, _)| p.to_string())
                .unwrap_or_default();
            let mut app = sim_app_on(port, &ctx);
            app.settings.atc_pockets = 6;
            app.settings.atc_board_h = Some(true);
            app.settings.atc_empty = vec![4];
            app.settings.current_tool = 2;
            app.homed = true;
            app.atc_page = true;
            let mut raster = Raster::default();
            for bad in [false, true] {
                app.settings.atc_unknown = bad;
                let sub = MachSub::Current;
                let s = shot(
                    &mut app,
                    &ctx,
                    &mut raster,
                    1366.0,
                    768.0,
                    Screen::Tool,
                    sub,
                );
                s.img
                    .save(dir.join(format!("atc-{bad}.png")))
                    .map_err(std::io::Error::other)?;
            }
            app.send(Cmd::Disconnect);
        }
        // GRBL board without end switches
        {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            style_ctx(&ctx);
            let mut app = sim_app_on(SIM_PORT.into(), &ctx);
            app.port = SIM_PORT.into();
            let end = Instant::now() + Duration::from_secs(3);
            while !app.grbl_edit.contains_key(&132) && Instant::now() < end {
                app.poll_events();
                std::thread::sleep(Duration::from_millis(10));
            }
            app.set_switches(false);
            let mut raster = Raster::default();
            let s = shot(
                &mut app,
                &ctx,
                &mut raster,
                1366.0,
                768.0,
                Screen::Machine,
                MachSub::Parameters,
            );
            s.img
                .save(dir.join("grbl-sans-capteurs.png"))
                .map_err(std::io::Error::other)?;
            app.send(Cmd::Disconnect);
        }
        // Mach3 USB board: its settings page
        {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            style_ctx(&ctx);
            let mut app = sim_app_on(MACH3_SIM.into(), &ctx);
            app.port = MACH3_SIM.into();
            let mut raster = Raster::default();
            app.send(Cmd::Line("$X".into()));
            (app.screen, app.mach_sub) = (Screen::Machine, MachSub::Diagnostic);
            app.diag_set(Some(diag::Test { on: 5, duty: 500 }));
            let s = shot(
                &mut app,
                &ctx,
                &mut raster,
                1366.0,
                768.0,
                Screen::Machine,
                MachSub::Diagnostic,
            );
            s.img
                .save(dir.join("mach3-diag.png"))
                .map_err(std::io::Error::other)?;
            for (name, w, h) in [("mach3-haut", 1366.0, 1700.0), ("mach3", 1366.0, 768.0)] {
                app.mach3_sync();
                app.mach3_edit.insert(100, 640.0);
                app.mach3_edit.insert(3, 2.0);
                app.mach3_edit.insert(604, 5.0);
                if name == "mach3" {
                    // without the board
                    app.send(Cmd::Disconnect);
                    let end = Instant::now() + Duration::from_secs(3);
                    while app.connected() && Instant::now() < end {
                        app.poll_events();
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    app.splash_done = true;
                }
                for tab in 0..4 {
                    app.mach3_tab = tab;
                    app.mach3_edit.insert(646, 300.0);
                    app.mach3_edit.insert(120, 200.0);
                    app.mach3_edit.insert(110, 6000.0);

                    let s = shot(
                        &mut app,
                        &ctx,
                        &mut raster,
                        w,
                        h,
                        Screen::Machine,
                        MachSub::Parameters,
                    );
                    s.img
                        .save(dir.join(format!("{name}-{tab}.png")))
                        .map_err(std::io::Error::other)?;
                }
            }
            app.send(Cmd::Disconnect);
        }
        // lathe interface (#16)
        {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            style_ctx(&ctx);
            let port = link::SIM_FAMILY
                .iter()
                .find(|(_, k)| *k == crate::sim::SimKind::HalLathe)
                .map(|(p, _)| p.to_string())
                .unwrap_or_default();
            let mut app = sim_app_on(port, &ctx);
            app.set_machine(config::MachineType::Lathe, false);
            app.load_text(
                "m12.nc".into(),
                None,
                "G21 G18\nM3 S400\nG0 X14 Z3\nG1 X12 F200\nG1 Z-22\nG0 X16\nG0 Z3\nG76 X9.85 Z-20 K1.07 D0.35 F1.75 A60 P1\nG0 X30 Z30\nM5\nM30",
            );
            app.restart_line = 7;
            let mut raster = Raster::default();
            let mut shots = SCREENS.to_vec();
            shots.extend([
                ("tool", Screen::Tool, MachSub::Current),
                ("tool-measured", Screen::Tool, MachSub::Current),
                ("vps", Screen::Vps, MachSub::Current),
                ("vps-drill", Screen::Vps, MachSub::Current),
                ("setting", Screen::Machine, MachSub::Setting),
            ]);
            for (name, screen, sub) in shots {
                app.drilling = name == "vps-drill";
                if name == "tool-measured" {
                    app.settings.turn_tools[0].geo = [Some(-150.0), Some(-50.0)];
                    app.settings.turn_tools[1].geo = [Some(-140.0), None];
                }
                let s = shot(&mut app, &ctx, &mut raster, 1366.0, 768.0, screen, sub);
                s.img
                    .save(dir.join(format!("tour-{name}.png")))
                    .map_err(std::io::Error::other)?;
            }
            app.send(Cmd::Disconnect);
        }
        report += "\nTemps moyen d'une image (interface + tessellation, CPU) :\n";
        for (n, t) in &times {
            report += &format!("  {n} axes : {:.2} ms\n", t.as_secs_f64() * 1000.0);
        }
        std::fs::write(dir.join("rapport.txt"), &report)?;
        Ok(report)
    }
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
/// Layout rules for the touch targets: inside the page, at least 15 mm,
/// 3 mm between buttons, no overlap. Empty = OK.
pub fn layout_problems(probes: &[Probe], page: Rect, px_per_mm: f32) -> Vec<String> {
    let mut v = vec![];
    let min = 15.0 * px_per_mm - 0.5;
    let gap = 3.0 * px_per_mm - 0.5;
    for (i, p) in probes.iter().enumerate() {
        if !page.expand(0.5).contains_rect(p.rect) {
            v.push(format!("{} dépasse", p.name));
        }
        if p.touch && (p.rect.width() < min || p.rect.height() < min) {
            v.push(format!(
                "{} < 15 mm ({:.0}x{:.0})",
                p.name,
                p.rect.width(),
                p.rect.height()
            ));
        }
        for q in &probes[i + 1..] {
            let inter = p.rect.intersect(q.rect);
            if inter.width() > 0.5 && inter.height() > 0.5 {
                v.push(format!("{} chevauche {}", p.name, q.name));
            } else if p.touch && q.touch {
                let dx = (p.rect.left() - q.rect.right()).max(q.rect.left() - p.rect.right());
                let dy = (p.rect.top() - q.rect.bottom()).max(q.rect.top() - p.rect.bottom());
                if dx.max(dy) < gap {
                    v.push(format!("{} / {} : moins de 3 mm", p.name, q.name));
                }
            }
        }
    }
    v
}
