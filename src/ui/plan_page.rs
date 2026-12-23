//! VPS page, section c) WORK PLAN: the operations in order, the block they are cut from, the
//! part they leave (simulation), one program out, its setup sheet.
//! The program itself is written by `crate::vps::plan`, the material by `crate::vps::sim`.

use super::*;
use crate::vps::plan::{holder, Er, Op, Output, Plan, ER};
use crate::vps::sim::{
    Alert, Band, Block, Hold, Mark, Move, Shape, Sim, Turned, NUT_BEVEL, NUT_FLAT,
};
use std::sync::Arc;

/// Plan kept in the config folder between two sessions.
pub(super) const FILE: &str = "plan.vps";

const RED: Color32 = Color32::from_rgb(255, 110, 90);

/// Color of an operation, in the list and on the part.
const OP_COL: [[u8; 3]; 8] = [
    [0, 150, 230],
    [235, 178, 30],
    [70, 190, 110],
    [190, 130, 255],
    [255, 130, 60],
    [70, 205, 205],
    [235, 110, 170],
    [160, 190, 60],
];

fn op_color(k: usize) -> [u8; 3] {
    OP_COL[k % OP_COL.len()]
}

/// Program of the plan, with what the page shows of it.
pub(super) struct Made {
    key: String,
    pub(super) out: Output,
    /// Time of each operation and in all (s).
    times: Vec<f64>,
    total: f64,
    moves: Vec<Move>,
    /// Time (s) at the end of each move.
    ends: Vec<f32>,
    /// The part once finished; None: block without a size.
    done: Option<Sim>,
}

/// State of the page.
pub(super) struct PlanUi {
    pub(super) plan: Plan,
    /// File name, without its extension.
    pub(super) name: String,
    /// Operation being changed in TOOLPATHS.
    pub(super) edit: Option<usize>,
    pub(super) made: Option<Made>,
    gfx: Gfx,
    /// Moment shown, 0 to 1 (1: finished part), and whether it is running.
    at: f32,
    play: bool,
    /// Part at `at`: number of whole moves done.
    now: Option<(usize, Sim)>,
    tex: Option<(String, egui::TextureHandle)>,
    /// Text of the plan in the config folder.
    pub(super) saved: String,
}

impl Default for PlanUi {
    fn default() -> Self {
        let plan = Plan::default();
        Self {
            saved: plan.save(),
            plan,
            name: "plan".into(),
            edit: None,
            made: None,
            gfx: iso(),
            at: 1.0,
            play: false,
            now: None,
            tex: None,
        }
    }
}

fn iso() -> Gfx {
    Gfx {
        yaw: (-35f32).to_radians(),
        pitch: 40f32.to_radians(),
        zoom: 1.0,
        pan: Vec2::ZERO,
        part: true,
        flat: false,
        side: false,
    }
}

/// Projection that fits the block in `size`: pixel and distance from the eye.
/// `top`: height above the block that must be seen too.
fn view(g: Gfx, b: &Block, size: Vec2, top: f32) -> impl Fn([f32; 3]) -> [f32; 3] {
    let corners = box_corners([b.x, b.y, -b.thick], [b.x + b.len, b.y + b.wid, top]);
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for c in corners {
        let (x, y) = g.proj(c);
        (lo, hi) = ([lo[0].min(x), lo[1].min(y)], [hi[0].max(x), hi[1].max(y)]);
    }
    let s = ((size.x - 50.0) / (hi[0] - lo[0]).max(1e-3))
        .min((size.y - 90.0) / (hi[1] - lo[1]).max(1e-3))
        * 0.95
        * g.zoom;
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let o = [size.x / 2.0 + g.pan.x, size.y / 2.0 + g.pan.y];
    let (sy, cy) = g.yaw.sin_cos();
    let (sp, cp) = g.pitch.sin_cos();
    move |v| {
        let (x, y) = g.proj(v);
        [
            o[0] + (x - mid[0]) * s,
            o[1] - (y - mid[1]) * s,
            cp * (sy * v[0] + cy * v[1]) - sp * v[2],
        ]
    }
}

/// Holder of an operation, how far its tool sticks out and the length of its flutes (mm).
/// What the TOOL table does not give is estimated, for the drawing only.
fn mount(p: &Plan, tools: &[config::Tool], op: &Op) -> (Er, f32, f32) {
    let k = if p.inch { 25.4 } else { 1.0 };
    let d = (op.c.tool_dia * k) as f32;
    let (cut, stick) = lengths(tools, op.c.tool);
    let stick = stick.unwrap_or_else(|| {
        let same = p.ops.iter().filter(|o| o.on && o.c.tool == op.c.tool);
        let deep = same.map(|o| (o.c.depth * k) as f32).fold(0.0, f32::max);
        let flutes = cut.unwrap_or(0.0);
        (3.5 * d).min(60.0).max(deep.max(flutes) + 10.0).max(15.0)
    });
    (
        holder(p.er, d),
        stick,
        cut.unwrap_or(stick * 0.75).min(stick),
    )
}

/// Length of the flutes and stick-out given in the TOOL table (mm).
fn lengths(tools: &[config::Tool], num: u32) -> (Option<f32>, Option<f32>) {
    let Some(t) = tools.iter().find(|t| t.num == num) else {
        return (None, None);
    };
    let given = |v: f64| (v > 0.0).then_some(v as f32);
    (given(t.cut_len), given(t.stick))
}

/// The tool in its ER collet holder, from the tip up.
/// `hit`: the holder is in the material, in red.
fn turned(
    (er, stick, cut_len): (Er, f32, f32),
    op: &Op,
    shape: Shape,
    flutes: u32,
    at: [f32; 3],
    hit: bool,
) -> Turned {
    const STEEL: [u8; 3] = [225, 231, 238];
    const SHANK: [u8; 3] = [190, 198, 208];
    let (nut, body) = if hit {
        ([225, 45, 45], [255, 90, 90])
    } else {
        ([150, 163, 182], [226, 232, 240])
    };
    let mut bands = vec![];
    let mut last = [0.0f32, 0.0];
    let mut add = |to: [f32; 2], color, mark| {
        bands.push(Band {
            from: last,
            to,
            color,
            mark,
        });
        last = to;
    };
    let cut = Mark::Flutes(flutes.clamp(1, 8));
    let (r, low) = match shape {
        Shape::Flat { r } if op.t.is_drill() => (r, r * 0.6), // 118° point
        Shape::Flat { r } => {
            add([0.0, r], STEEL, Mark::Plain);
            (r, 0.0)
        }
        Shape::Cone { tip, slope, r } => {
            add([0.0, tip], STEEL, Mark::Plain);
            (r, (r - tip) / slope)
        }
    };
    if low > 0.0 {
        add([low, r], STEEL, cut);
    }
    let mut top = low;
    if matches!(shape, Shape::Flat { .. }) {
        top = cut_len.max(low);
        add([top, r], STEEL, cut);
    }
    // a tool wider than the collet has a thinner shank
    let shank = r.min(er.max / 2.0);
    let stick = stick.max(top);
    add([top, shank], SHANK, Mark::Plain);
    add([stick, shank], SHANK, Mark::Plain);
    let n = er.nut / 2.0;
    add([stick, n * NUT_FLAT], nut, Mark::Plain);
    add([stick + er.high * NUT_BEVEL, n], nut, Mark::Plain);
    add([stick + er.high, n], nut, Mark::Slots(6));
    add([stick + er.high, n * 0.84], nut, Mark::Plain);
    add([stick + er.high * 3.2, n * 0.84], body, Mark::Plain);
    add([stick + er.high * 3.2, 0.0], body, Mark::Plain);
    Turned { at, bands }
}

fn alert_text(a: &Alert, inch: bool) -> String {
    let u = ulabel(inch);
    let n = |v: f32| fmt_len(v as f64, inch);
    match a {
        Alert::Rapid(p) => t!(
            "déplacement rapide dans la matière, vers X{} Y{} Z{}",
            "rapid move through the material, near X{} Y{} Z{}",
            n(p[0]),
            n(p[1]),
            n(p[2])
        ),
        Alert::Under(v) => t!(
            "descend {} {u} sous le brut : attention à la table",
            "goes {} {u} below the stock: mind the table",
            n(*v)
        ),
        Alert::Deep(v) => t!(
            "enlève {} {u} d'un coup, plus de 2 × Ø de l'outil",
            "removes {} {u} in one pass, over 2 × the tool Ø",
            n(*v)
        ),
        Alert::Holder(v, p) => t!(
            "COLLISION du porte-outil, vers X{} Y{} : sors l'outil de {} {u} de plus",
            "holder COLLISION near X{} Y{}: the tool must stick out {} {u} more",
            n(p[0]),
            n(p[1]),
            n(*v)
        ),
        Alert::Shank(v) => t!(
            "coupe {} {u} plus haut que les goujures : la queue frotte",
            "material {} {u} above the flutes: the shank rubs",
            n(*v)
        ),
    }
}

/// "Ø6 · 5 mm deep · roughing + finishing".
fn op_text(op: &Op, inch: bool) -> String {
    let (c, u) = (&op.c, ulabel(inch));
    let num = |v: f64| {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let mut s = format!("T{} Ø{}  ·  ", c.tool, num(c.tool_dia));
    s += &if op.t.chamfers() {
        t!("chanfrein {} {u}", "chamfer {} {u}", num(c.bevel.width))
    } else if c.from > 0.0 {
        t!(
            "Z-{} à Z-{} {u}",
            "Z-{} to Z-{} {u}",
            num(c.from),
            num(c.depth)
        )
    } else {
        t!("prof. {} {u}", "depth {} {u}", num(c.depth))
    };
    if c.finish.on && op.t.can_finish() {
        s += &t!("  ·  ébauche + finition", "  ·  rough + finish");
    }
    s
}

impl App {
    /// Puts a plan on the page, in the units of the VPS.
    pub(super) fn plan_set(&mut self, p: Plan) {
        let inch = self.vps_c.inch;
        self.plan.plan = if p.inch == inch {
            p
        } else {
            p.scaled(if inch { 1.0 / 25.4 } else { 25.4 }, inch)
        };
        (self.plan.edit, self.plan.made) = (None, None);
        (self.plan.at, self.plan.play) = (1.0, false);
    }

    /// Reads a .vps file.
    pub(super) fn plan_open(&mut self, p: &std::path::Path) {
        let res = config::read_lossy(p)
            .ok_or_else(|| t!("fichier illisible", "unreadable file"))
            .and_then(|t| Plan::load(&t));
        match res {
            Ok(plan) => {
                self.plan_set(plan);
                if let Some(n) = p.file_stem() {
                    self.plan.name = n.to_string_lossy().to_string();
                }
                (self.screen, self.vps_tab) = (Screen::Vps, VpsTab::Plan);
            }
            Err(e) => {
                self.confirm = Some(Confirm {
                    title: t!("Plan refusé", "Plan refused"),
                    text: format!("{}\n\n{e}", p.display()),
                    action: ConfirmAct::Nothing,
                })
            }
        }
    }

    pub(super) fn plan_write(&mut self, p: &std::path::Path) {
        match crate::shop::atomic_write(p, &self.plan.plan.save()) {
            Ok(()) => {
                if let Some(n) = p.file_stem() {
                    self.plan.name = n.to_string_lossy().to_string();
                }
                self.log(t!(
                    "[Plan enregistré : {}]",
                    "[Plan saved: {}]",
                    p.display()
                ));
            }
            Err(e) => self.log(t!(
                "[Plan : enregistrement impossible : {e}]",
                "[Plan: save failed: {e}]"
            )),
        }
    }

    /// Operation shown in TOOLPATHS, as it goes into the plan.
    fn plan_op(&self) -> Op {
        let t = self.vps_tpls[self.vps_kind.min(self.vps_tpls.len() - 1)].clone();
        let import = matches!(t, Template::Import { .. });
        Op {
            on: true,
            c: self.vps_c.clone(),
            drawing: self.vps_drawing.clone().filter(|_| import).map(Arc::new),
            t,
        }
    }

    /// ADD TO PLAN, or UPDATE of the operation being changed.
    pub(super) fn plan_put(&mut self) {
        let op = self.plan_op();
        let ui = &mut self.plan;
        if ui.plan.ops.is_empty() {
            // the first operation gives its work offset and safe Z to the plan
            (ui.plan.wcs, ui.plan.safe_z) = (op.c.wcs, op.c.safe_z);
            ui.plan.inch = op.c.inch;
        }
        match ui.edit.take().and_then(|k| ui.plan.ops.get_mut(k)) {
            Some(old) => *old = Op { on: old.on, ..op },
            None => ui.plan.ops.push(op),
        }
        (ui.at, ui.play) = (1.0, false);
        self.vps_tab = VpsTab::Plan;
    }

    /// EDIT: the operation back in the TOOLPATHS form.
    pub(super) fn plan_edit(&mut self, k: usize) {
        let Some(op) = self.plan.plan.ops.get(k).cloned() else {
            return;
        };
        let same = |t: &Template| std::mem::discriminant(t) == std::mem::discriminant(&op.t);
        let Some(kind) = self.vps_tpls.iter().position(same) else {
            return;
        };
        self.vps_c = vps::Common {
            wcs: self.plan.plan.wcs,
            safe_z: self.plan.plan.safe_z,
            ..op.c
        };
        if let Some(d) = op.drawing {
            self.vps_drawing = Some((*d).clone());
            self.vps_drawing_rev += 1;
        }
        self.vps_tpls[kind] = op.t;
        self.vps_kind = kind;
        self.plan.edit = Some(k);
        self.vps_tab = VpsTab::Paths;
    }

    /// Program, times and simulation, made again when something changed.
    fn plan_make(&mut self) {
        let k = if self.vps_c.inch { 25.4 } else { 1.0 };
        for op in &mut self.plan.plan.ops {
            // Ø 0 when the tool left the table: the operation is refused
            let t = self.tools.iter().find(|t| t.num == op.c.tool);
            op.c.tool_dia = t.map_or(0.0, |t| t.dia / k);
            op.c.tool_desc = t.map_or(String::new(), |t| t.desc.clone());
            op.c.helix_warn = self.settings.vps_helix_warn;
        }
        let z_top = self.vps_z_top();
        let p = &self.plan.plan;
        let mut key = format!(
            "{:?}|{}|{}|{}|{}|{z_top:?}|{}|{}",
            p.stock, p.wcs, p.safe_z, p.stops, p.er, self.settings.serial, self.settings.rapid
        );
        for o in &p.ops {
            // the drawing by its address: an operation never changes its own
            let d = o.drawing.as_ref().map(Arc::as_ptr);
            let l = lengths(&self.tools, o.c.tool);
            key += &format!("|{}{:?}{:?}{d:?}{l:?}", o.on, o.t, o.c);
        }
        if self.plan.made.as_ref().is_some_and(|m| m.key == key) {
            return;
        }
        let mut out = p.generate(z_top);
        for (e, o) in out.errors.iter_mut().zip(&p.ops) {
            if e.is_some() && !self.tools.iter().any(|t| t.num == o.c.tool) {
                *e = Some(t!(
                    "l'outil T{} n'est plus dans la table TOOL",
                    "tool T{} is no longer in the TOOL table",
                    o.c.tool
                ));
            }
        }
        // {SERIAL} and the like are filled in like in MEMORY
        let clean: Vec<String> = out.lines.iter().map(|l| gcode::clean_line(l)).collect();
        let an = gcode::analyze_tools(
            &clean,
            self.settings.rapid,
            self.kin(),
            self.settings.serial,
            Some(&self.tool_radii()),
        );
        let shape = |o: &Op| {
            let r = (o.c.tool_dia * k / 2.0) as f32;
            if o.t.chamfers() {
                let b = &o.c.bevel;
                Shape::Cone {
                    tip: (b.tip * k / 2.0) as f32,
                    slope: (b.angle as f32 / 2.0).to_radians().tan(),
                    r,
                }
            } else {
                Shape::Flat { r }
            }
        };
        // only lengths that were given: an estimate must not raise nor hide a collision
        let hold = |o: &Op| {
            let (cut, stick) = lengths(&self.tools, o.c.tool);
            let er = mount(p, &self.tools, o).0;
            Hold {
                cut: cut.unwrap_or(f32::INFINITY),
                stick: stick.unwrap_or(f32::INFINITY),
                nut: [er.nut / 2.0, er.high],
            }
        };
        let mut blind: Vec<u32> = vec![];
        for (o, notes) in p.ops.iter().zip(&mut out.notes) {
            let known = lengths(&self.tools, o.c.tool).1.is_some();
            if o.on && !known && !blind.contains(&o.c.tool) {
                blind.push(o.c.tool);
                notes.push(t!(
                    "porte-outil non vérifié : donne la sortie de T{} dans TOOL",
                    "holder not checked: give the stick-out of T{} in TOOL",
                    o.c.tool
                ));
            }
        }
        let s = &p.stock;
        let (x, y) = vps::rect_origin(s.anchor, s.x, s.y, s.len, s.wid);
        let [x, y, len, wid, thick] = [x, y, s.len, s.wid, s.thick].map(|v| (v * k) as f32);
        let block = Block {
            x,
            y,
            len,
            wid,
            thick,
        };
        let (mut moves, mut ends, mut t) = (vec![], vec![], 0.0f32);
        let mut times = vec![0.0f64; p.ops.len()];
        for s in &an.segs {
            let Some(op) = out
                .spans
                .iter()
                .position(|r| r.contains(&(s.line as usize)))
            else {
                continue;
            };
            let l = (0..3)
                .map(|k| (s.b[k] - s.a[k]).powi(2))
                .sum::<f32>()
                .sqrt();
            let v = if s.rapid {
                self.settings.rapid as f32
            } else {
                s.feed
            };
            let dt = l / v.max(1.0) * 60.0;
            t += dt;
            times[op] += dt as f64;
            ends.push(t);
            moves.push(Move {
                a: s.a,
                b: s.b,
                rapid: s.rapid,
                op,
                shape: shape(&p.ops[op]),
                hold: hold(&p.ops[op]),
            });
        }
        // the first move of the program comes from an unknown place, above the part
        let done = Sim::new(block, 320).map(|mut s| {
            s.run(&moves);
            s
        });
        self.plan.now = None;
        self.plan.tex = None;
        self.plan.made = Some(Made {
            key,
            out,
            times,
            total: an.total,
            moves,
            ends,
            done,
        });
    }

    pub(super) fn screen_plan(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        self.plan_make();
        let rest = ui.available_rect_before_wrap();
        let lw = 566.0f32.min((rest.width() * 0.5).floor());
        let left = Rect::from_min_size(rest.min, vec2(lw, rest.height()));
        let right = Rect::from_min_max(pos2(left.max.x + 10.0, rest.min.y), rest.max);
        ui.allocate_new_ui(UiBuilder::new().max_rect(left), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("vps-plan")
                .auto_shrink([false; 2])
                .show(ui, |ui| self.plan_form(ui));
        });
        ui.allocate_new_ui(UiBuilder::new().max_rect(right), |ui| {
            ui.set_max_width(right.width());
            ui.set_clip_rect(right.intersect(ui.clip_rect()));
            self.plan_part(ui, a);
        });
        ui.allocate_rect(rest, Sense::hover());
    }

    /// Left column: the operations, the block, what they share.
    fn plan_form(&mut self, ui: &mut egui::Ui) {
        enum Do {
            Up(usize),
            Down(usize),
            Copy(usize),
            Del(usize),
            Edit(usize),
        }
        let inch = self.vps_c.inch;
        let mut todo = None;
        tc::section(ui, &t!("OPÉRATIONS", "OPERATIONS"));
        let made = self.plan.made.as_ref();
        let n = self.plan.plan.ops.len();
        if n == 0 {
            ui.label(
                RichText::new(t!(
                    "Le plan est vide. Dans b) TOOLPATHS, règle un usinage puis touche ADD TO PLAN : chaque opération s'ajoute ici, dans l'ordre.",
                    "The plan is empty. In b) TOOLPATHS, set a machining operation then touch ADD TO PLAN: each operation is added here, in order."
                ))
                .size(16.0)
                .color(DIM),
            );
            ui.add_space(6.0);
        }
        for (k, op) in self.plan.plan.ops.iter_mut().enumerate() {
            let err = made.and_then(|m| m.out.errors.get(k).cloned().flatten());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let [r, g, b] = op_color(k);
                let col = Color32::from_rgb(r, g, b);
                let fill = if op.on { col } else { CARD_HI };
                if tc::btn(ui, &format!("{}", k + 1), vec2(44.0, 48.0), fill, true)
                    .on_hover_text(t!("Opération active ou sautée", "Operation on or skipped"))
                    .clicked()
                {
                    op.on = !op.on;
                }
                let bw = [40.0, 40.0, 62.0, 62.0, 44.0];
                let w = ui.available_width() - bw.iter().sum::<f32>() - 24.0;
                let (r, resp) = ui.allocate_exact_size(vec2(w, 48.0), Sense::click());
                let p = ui.painter_at(r);
                let ink = if op.on { TEXT } else { DIM };
                let time = made.and_then(|m| m.times.get(k)).copied().unwrap_or(0.0);
                let right = if !op.on {
                    "OFF".to_string()
                } else {
                    let s = time.round() as u64;
                    format!("{}:{:02}", s / 60, s % 60)
                };
                let tr_ = p.text(
                    r.right_top() + vec2(-2.0, 5.0),
                    Align2::RIGHT_TOP,
                    right,
                    FontId::monospace(14.0),
                    if op.on { CYAN } else { DIM },
                );
                let name = match &op.drawing {
                    Some(d) => format!("{} · {}", tr(op.t.name()), d.name),
                    None => tr(op.t.name()).to_string(),
                };
                p.with_clip_rect(r.with_max_x(tr_.min.x - 6.0)).text(
                    r.left_top() + vec2(4.0, 3.0),
                    Align2::LEFT_TOP,
                    name,
                    FontId::proportional(16.0),
                    ink,
                );
                p.text(
                    r.left_bottom() + vec2(4.0, -4.0),
                    Align2::LEFT_BOTTOM,
                    op_text(op, inch),
                    FontId::proportional(12.5),
                    DIM,
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    todo = Some(Do::Edit(k));
                }
                for (i, (txt, on, tip)) in [
                    ("⬆", k > 0, t!("Plus tôt", "Earlier")),
                    ("⬇", k + 1 < n, t!("Plus tard", "Later")),
                    (
                        "EDIT",
                        true,
                        t!("Changer cette opération", "Change this operation"),
                    ),
                    (
                        "COPY",
                        true,
                        t!("La même, juste après", "The same one, right after"),
                    ),
                    ("✕", true, t!("Enlever du plan", "Remove from the plan")),
                ]
                .into_iter()
                .enumerate()
                {
                    let r = tc::btn(ui, txt, vec2(bw[i], 48.0), CARD_HI, on);
                    if r.on_hover_text(tip).clicked() && on {
                        todo = Some(match i {
                            0 => Do::Up(k),
                            1 => Do::Down(k),
                            2 => Do::Edit(k),
                            3 => Do::Copy(k),
                            _ => Do::Del(k),
                        });
                    }
                }
            });
            if let Some(e) = err.filter(|_| op.on) {
                ui.label(RichText::new(format!("⚠ {e}")).strong().color(RED));
            }
        }
        let ops = &mut self.plan.plan.ops;
        match todo {
            Some(Do::Up(k)) => ops.swap(k - 1, k),
            Some(Do::Down(k)) => ops.swap(k, k + 1),
            Some(Do::Copy(k)) => ops.insert(k + 1, ops[k].clone()),
            Some(Do::Del(k)) => {
                ops.remove(k);
            }
            _ => {}
        }
        if todo.is_some() {
            // the numbers changed: ADD TO PLAN, not UPDATE of another one
            self.plan.edit = None;
        }
        if let Some(Do::Edit(k)) = todo {
            self.plan_edit(k);
        }

        let p = &mut self.plan.plan;
        ui.add_space(8.0);
        tc::section(ui, &t!("BRUT · dessus = Z0", "STOCK · top = Z0"));
        egui::Grid::new("plan-stock")
            .num_columns(2)
            .striped(true)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                let s = &mut p.stock;
                vps_page::row_anchor(ui, &mut s.anchor);
                vps_page::row_len(ui, "X", &mut s.x, inch);
                vps_page::row_len(ui, "Y", &mut s.y, inch);
                vps_page::row_pos(ui, tr("Longueur (X)"), &mut s.len, inch);
                vps_page::row_pos(ui, tr("Largeur (Y)"), &mut s.wid, inch);
                vps_page::row_pos(
                    ui,
                    &t!("Épaisseur (Z)", "Thickness (Z)"),
                    &mut s.thick,
                    inch,
                );
            });
        ui.add_space(8.0);
        tc::section(ui, &t!("COMMUN À TOUT LE PLAN", "SHARED BY THE WHOLE PLAN"));
        egui::Grid::new("plan-common")
            .num_columns(2)
            .striped(true)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(tr("Repère pièce"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for n in 1..=6usize {
                        let l = format!("G{}", 53 + n);
                        tc::choice(ui, &mut p.wcs, n, &l, vec2(54.0, 40.0));
                    }
                });
                ui.end_row();
                vps_page::row_pos(ui, tr("Z sécuritaire"), &mut p.safe_z, inch);
                vps_page::row_choice(
                    ui,
                    &t!("Arrêt M1 après chaque outil", "M1 stop after each tool"),
                    &mut p.stops,
                    &[(true, "ON"), (false, "OFF")],
                );
                ui.label(t!("Porte-outil (simulation)", "Tool holder (simulation)"))
                    .on_hover_text(t!(
                        "AUTO : le plus petit ER qui serre l'outil",
                        "AUTO: the smallest ER that holds the tool"
                    ));
                ui.vertical(|ui| {
                    let sizes: Vec<u32> =
                        [0].into_iter().chain(ER.iter().map(|e| e.size)).collect();
                    for row in sizes.chunks(4) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for n in row {
                                let l = if *n == 0 {
                                    "AUTO".to_string()
                                } else {
                                    format!("ER{n}")
                                };
                                tc::choice(ui, &mut p.er, *n, &l, vec2(82.0, 40.0));
                            }
                        });
                    }
                });
                ui.end_row();
            });
        ui.label(
            RichText::new(t!(
                "M1 arrête le programme seulement quand OPTION STOP est allumé.",
                "M1 stops the program only when OPTION STOP is on."
            ))
            .color(DIM),
        );
    }

    /// Right column: the part being cut, the alerts, the buttons.
    fn plan_part(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        let run = self.streaming;
        let inch = self.vps_c.inch;
        let Some(m) = &self.plan.made else { return };
        let mut notes: Vec<(bool, String)> = vec![];
        for (op, al) in m.done.iter().flat_map(|s| &s.alerts) {
            let bad = matches!(al, Alert::Rapid(_) | Alert::Holder(..));
            notes.push((bad, format!("{} · {}", op + 1, alert_text(al, inch))));
        }
        notes.sort_by_key(|n| !n.0);
        let crash = notes.first().is_some_and(|n| n.0);
        for (k, w) in m.out.notes.iter().enumerate() {
            notes.extend(w.iter().map(|w| (false, format!("{} · {w}", k + 1))));
        }
        let ok = m.out.ok();
        let has = !self.plan.plan.ops.is_empty();
        const NOTE_H: f32 = 24.0;
        let notes_h = NOTE_H * notes.len().min(3) as f32;
        let foot = 48.0 + 26.0 + notes_h + 2.0 * 50.0 + 16.0;
        let size = vec2(
            ui.available_width(),
            (ui.available_height() - foot).max(200.0),
        );
        self.plan_view(ui, size);

        // time slider
        let Some(m) = &self.plan.made else { return };
        ui.horizontal(|ui| {
            let ready = m.done.is_some() && !m.moves.is_empty();
            let txt = if self.plan.play { "PAUSE" } else { "PLAY" };
            if tc::btn(ui, txt, vec2(96.0, 40.0), tc::ACCENT_BG, ready).clicked() {
                self.plan.play = !self.plan.play;
                if self.plan.play && self.plan.at >= 1.0 {
                    self.plan.at = 0.0;
                }
            }
            ui.spacing_mut().slider_width = (ui.available_width() - 100.0).max(80.0);
            ui.spacing_mut().interact_size.y = 40.0;
            let s = egui::Slider::new(&mut self.plan.at, 0.0..=1.0).show_value(false);
            if ui.add_enabled(ready, s).dragged() {
                self.plan.play = false;
            }
            let t = m.ends.last().copied().unwrap_or(0.0) * self.plan.at;
            ui.label(RichText::new(fmt_secs(t as f64)).monospace().color(CYAN));
        });
        ui.label(
            RichText::new(t!(
                "{} lignes · {} outils · durée ≈ {}",
                "{} lines · {} tools · time ≈ {}",
                m.out.lines.len(),
                m.out.tools.len(),
                fmt_secs(m.total)
            ))
            .color(DIM),
        );
        if !notes.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("plan-notes")
                .max_height(notes_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (bad, n) in &notes {
                        let t = RichText::new(format!("{} {n}", if *bad { "⚠" } else { "•" }));
                        ui.label(if *bad {
                            t.strong().color(RED)
                        } else {
                            t.color(AMBER)
                        });
                    }
                });
        }
        let w = ui.available_width();
        let row = |n: f32| vec2(((w - 8.0 * (n - 1.0)) / n).floor(), 44.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let s = row(4.0);
            // no files in a browser
            let files = !cfg!(target_arch = "wasm32");
            if tc::btn(ui, "OPEN PLAN", s, CARD_HI, files)
                .on_hover_text(t!("Ouvrir un plan .vps", "Open a .vps plan"))
                .clicked()
            {
                a.ui.push(UiAct::OpenBrowser(BrowseFor::PlanOpen));
            }
            if tc::btn(ui, "SAVE PLAN", s, CARD_HI, has && files)
                .on_hover_text(t!(
                    "Enregistrer le plan (.vps), pour le rouvrir et le changer",
                    "Save the plan (.vps), to open and change it later"
                ))
                .clicked()
            {
                a.ui.push(UiAct::OpenBrowser(BrowseFor::PlanSave));
            }
            if tc::btn(ui, "NEW PLAN", s, CARD_HI, has).clicked() {
                self.confirm = Some(Confirm {
                    title: t!("Nouveau plan ?", "New plan?"),
                    text: t!(
                        "Les {} opérations du plan seront enlevées. Le brut reste.",
                        "The {} operations of the plan will be removed. The stock stays.",
                        self.plan.plan.ops.len()
                    ),
                    action: ConfirmAct::PlanNew,
                });
            }
            if tc::btn(ui, "SETUP SHEET", s, CARD_HI, ok && files)
                .on_hover_text(t!(
                    "Fiche de réglage en PDF : pièce, brut, outils, opérations, durées",
                    "Setup sheet as a PDF: part, stock, tools, operations, times"
                ))
                .clicked()
            {
                a.ui.push(UiAct::PlanSheet);
            }
        });
        let label = "PROGRAM TO LIST PROG";
        if tc::big(ui, label, vec2(w, 44.0), GREEN, ok && !run)
            .on_hover_text(t!(
                "Un seul programme pour tout le plan, enregistré dans LIST PROG",
                "One program for the whole plan, saved to LIST PROG"
            ))
            .clicked()
        {
            let Some(m) = &self.plan.made else { return };
            let (name, text) = (format!("{}.nc", self.plan.name), m.out.text());
            if crash {
                self.confirm = Some(Confirm {
                    title: t!("Collision dans la simulation", "Collision in the simulation"),
                    text: t!(
                        "La simulation montre un danger pour la machine :\n\n{}\n\nCréer le programme quand même ?",
                        "The simulation shows a danger for the machine:\n\n{}\n\nCreate the program anyway?",
                        notes[0].1
                    ),
                    action: ConfirmAct::PlanOut(name, text),
                });
            } else {
                a.ui.push(UiAct::VpsToListProg(name, text));
            }
        }
    }

    /// The part at the moment chosen, drawn in a texture kept until something changes.
    fn plan_view(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let rect = resp.rect;
        painter.add(tc::view_plate(rect));
        let u = &mut self.plan;
        if resp.dragged_by(egui::PointerButton::Primary) {
            u.gfx.drag(resp.drag_delta());
            // the part has no underside
            u.gfx.pitch = u.gfx.pitch.clamp(0.05, std::f32::consts::FRAC_PI_2);
        }
        if resp.dragged_by(egui::PointerButton::Secondary) {
            u.gfx.pan += resp.drag_delta();
        }
        let touch = ui.input(|i| i.multi_touch());
        if let Some(m) = touch.filter(|_| resp.contains_pointer()) {
            u.gfx.zoom *= m.zoom_delta;
            u.gfx.pan += m.translation_delta;
        }
        if resp.hovered() {
            u.gfx.zoom *= (ui.input(|i| i.raw_scroll_delta.y) * 0.002).exp();
        }
        u.gfx.zoom = u.gfx.zoom.clamp(0.2, 20.0);
        let Some(m) = &u.made else { return };
        let center = |t: String| {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                t,
                FontId::proportional(16.0),
                DIM,
            );
        };
        let Some(done) = &m.done else {
            center(t!(
                "Donne la taille du brut (longueur, largeur, épaisseur)",
                "Give the size of the stock (length, width, thickness)"
            ));
            return;
        };
        if u.play {
            // the whole program in 20 s, whatever its time
            u.at += ui.input(|i| i.stable_dt).min(0.1) / 20.0;
            if u.at >= 1.0 {
                (u.at, u.play) = (1.0, false);
            }
            ui.ctx().request_repaint();
        }
        // moves done at that moment, the last one in part
        let t = u.at * m.ends.last().copied().unwrap_or(0.0);
        let n = m.ends.partition_point(|e| *e <= t);
        let mut tip = None;
        let sim = if u.at >= 1.0 || n >= m.moves.len() {
            done
        } else {
            if u.now.as_ref().is_none_or(|(k, _)| *k > n) {
                u.now = Sim::new(done.block, 320).map(|s| (0, s));
            }
            let Some((k, s)) = &mut u.now else { return };
            s.run(&m.moves[*k..n]);
            *k = n;
            let mv = &m.moves[n];
            let t0 = if n > 0 { m.ends[n - 1] } else { 0.0 };
            let f = ((t - t0) / (m.ends[n] - t0).max(1e-6)).clamp(0.0, 1.0);
            let b: [f32; 3] = std::array::from_fn(|i| mv.a[i] + (mv.b[i] - mv.a[i]) * f);
            s.run(&[Move { b, ..*mv }]);
            let hit = s.clash(&Move { a: b, b, ..*mv }).is_some();
            tip = Some((b, mv.shape, mv.op, hit));
            &*s
        };
        let px = (size.x.min(1600.0) as usize, size.y.min(1200.0) as usize);
        let g = &u.gfx;
        let key = format!(
            "{px:?}{t}{}{}{}{}{:?}",
            u.plan.er, g.yaw, g.pitch, g.zoom, g.pan
        );
        // some room for the tool, the same all along so that the part never jumps
        let on = u.plan.ops.iter().filter(|o| o.on);
        let top = on
            .map(|o| mount(&u.plan, &self.tools, o).1 * 0.6)
            .fold(0.0, f32::max);
        let proj = view(*g, &done.block, vec2(px.0 as f32, px.1 as f32), top);
        let tool = tip.and_then(|(b, shape, k, hit)| {
            let op = u.plan.ops.get(k)?;
            let t = self.tools.iter().find(|t| t.num == op.c.tool)?;
            let m = mount(&u.plan, &self.tools, op);
            Some(turned(m, op, shape, t.flutes, b, hit))
        });
        if u.tex.as_ref().is_none_or(|(k, _)| *k != key) {
            let rgb = sim.draw(px, [16, 20, 27], &op_color, tool.as_ref(), &proj);
            let img = egui::ColorImage::from_rgb([px.0, px.1], &rgb);
            match &mut u.tex {
                Some((k, h)) => {
                    *k = key;
                    h.set(img, Default::default());
                }
                None => {
                    let h = ui.ctx().load_texture("plan-part", img, Default::default());
                    u.tex = Some((key, h));
                }
            }
        }
        let inside = rect.shrink(3.0);
        let p = painter.with_clip_rect(inside);
        if let Some((_, h)) = &u.tex {
            let uv = Rect::from_min_max(
                pos2(3.0 / size.x, 3.0 / size.y),
                pos2(1.0 - 3.0 / size.x, 1.0 - 3.0 / size.y),
            );
            p.image(h.id(), inside, uv, Color32::WHITE);
        }
        let at = |v: [f32; 3]| {
            let q = proj(v);
            rect.min + vec2(q[0], q[1])
        };
        if let Some((_, _, k, hit)) = tip {
            let text = u.plan.ops.get(k).map_or(String::new(), |o| {
                let er = mount(&u.plan, &self.tools, o).0.size;
                let end = if hit { " · COLLISION" } else { "" };
                format!(
                    "{} · {} · T{} · ER{er}{end}",
                    k + 1,
                    tr(o.t.name()),
                    o.c.tool
                )
            });
            p.text(
                rect.left_bottom() + vec2(12.0, -8.0),
                Align2::LEFT_BOTTOM,
                text,
                FontId::proportional(15.0),
                TEXT,
            );
        }
        let len = done.block.len.max(done.block.wid) * 0.15;
        let o = at([0.0; 3]);
        for k in 0..3 {
            let mut e = [0.0f32; 3];
            e[k] = len;
            p.line_segment([o, at(e)], Stroke::new(2.0_f32, AXIS_COL[k]));
            p.text(
                at(e),
                Align2::LEFT_BOTTOM,
                AXES[k],
                FontId::proportional(13.0),
                AXIS_COL[k],
            );
        }
        painter.text(
            rect.left_top() + vec2(12.0, 8.0),
            Align2::LEFT_TOP,
            t!(
                "PIÈCE USINÉE · une couleur par opération",
                "MACHINED PART · one color per operation"
            ),
            FontId::proportional(12.5),
            DIM,
        );
        u.gfx.home_button(ui, rect);
    }

    /// Setup sheet of the plan as a PDF: the part, the block, the tools, the operations.
    pub(super) fn plan_sheet(&self) -> Option<Vec<u8>> {
        let m = self.plan.made.as_ref()?;
        let (p, u) = (&self.plan.plan, ulabel(self.vps_c.inch));
        let n = |v: f64| {
            let s = format!("{v:.4}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        // a name typed by the operator must not become Markdown
        let raw = |s: &str| s.replace(['|', '*', '`', '[', ']', '\n', '\r', '#'], " ");
        let s = &p.stock;
        let mut md = format!(
            "# {}\n\n",
            t!(
                "Fiche de réglage : {}",
                "Setup sheet: {}",
                raw(&self.plan.name)
            )
        );
        if m.done.is_some() {
            md += "![part](part.png)\n\n";
        }
        md += &t!(
            "- Brut : **{} × {} × {} {u}**, dessus = Z0\n- Repère pièce : **G{}**, son zéro à X {} Y {} du point {} du brut\n- Z sécuritaire : {} {u}\n- Durée estimée : **{}**, {} lignes\n",
            "- Stock: **{} × {} × {} {u}**, top = Z0\n- Work offset: **G{}**, its zero at X {} Y {} from the {} of the stock\n- Safe Z: {} {u}\n- Estimated time: **{}**, {} lines\n",
            n(s.len),
            n(s.wid),
            n(s.thick),
            53 + p.wcs,
            n(0.0 - s.x),
            n(0.0 - s.y),
            anchor_name(s.anchor),
            n(p.safe_z),
            fmt_secs(m.total),
            m.out.lines.len()
        );
        md += &t!("\n## Outils\n\n| N° | Outil | Ø ({u}) | Dents | Matière | Sortie ({u}) | Prêt |\n|---|---|---|---|---|---|---|\n", "\n## Tools\n\n| No. | Tool | Ø ({u}) | Flutes | Material | Stick-out ({u}) | Ready |\n|---|---|---|---|---|---|---|\n");
        let mut seen = vec![];
        for num in &m.out.tools {
            let Some(t) = self.tools.iter().find(|t| t.num == *num) else {
                continue;
            };
            if !seen.contains(num) {
                seen.push(*num);
                let k = if self.vps_c.inch { 25.4 } else { 1.0 };
                md += &format!(
                    "| **T{num}** | {} | {} | {} | {} | {} |  |\n",
                    raw(&t.desc),
                    n(t.dia / k),
                    t.flutes,
                    raw(tr(&t.material)),
                    if t.stick > 0.0 {
                        n(t.stick / k)
                    } else {
                        "?".into()
                    }
                );
            }
        }
        md += &t!("\n## Opérations\n\n| N° | Opération | Outil | Profondeur ({u}) | Broche | Avance | Durée |\n|---|---|---|---|---|---|---|\n", "\n## Operations\n\n| No. | Operation | Tool | Depth ({u}) | Spindle | Feed | Time |\n|---|---|---|---|---|---|---|\n");
        for (k, o) in p.ops.iter().enumerate().filter(|(_, o)| o.on) {
            let feed = if o.t.is_drill() { o.c.plunge } else { o.c.feed };
            let depth = if o.t.chamfers() {
                t!("chanfrein {}", "chamfer {}", n(o.c.bevel.width))
            } else {
                n(o.c.depth)
            };
            md += &format!(
                "| {} | {} | T{} | {depth} | S{} | F{} | {} |\n",
                k + 1,
                tr(o.t.name()),
                o.c.tool,
                n(o.c.rpm),
                n(feed),
                fmt_secs(m.times[k])
            );
        }
        let alerts = m.done.iter().flat_map(|s| &s.alerts);
        let alerts: String = alerts
            .map(|(k, a)| format!("- {} : {}\n", k + 1, alert_text(a, self.vps_c.inch)))
            .collect();
        if !alerts.is_empty() {
            md += &t!("\n## À vérifier\n\n{alerts}", "\n## To check\n\n{alerts}");
        }
        let mut png = std::io::Cursor::new(vec![]);
        if let Some(s) = &m.done {
            let g = iso();
            let (w, h) = (1100usize, 620usize);
            let proj = view(g, &s.block, vec2(w as f32, h as f32), 0.0);
            let rgb = s.draw((w, h), [255, 255, 255], &op_color, None, &proj);
            image::RgbImage::from_raw(w as u32, h as u32, rgb)?
                .write_to(&mut png, image::ImageFormat::Png)
                .ok()?;
        }
        Some(crate::help_pdf::sheet(
            &md,
            &t!("Fiche de réglage", "Setup sheet"),
            png.into_inner(),
            self.settings.english,
        ))
    }
}

/// Point of the stock the X Y are given from.
fn anchor_name(a: Anchor) -> String {
    let (x, y) = a.frac();
    let v = if y < 0.25 {
        t!("avant", "front")
    } else if y > 0.75 {
        t!("arrière", "back")
    } else {
        t!("milieu", "middle")
    };
    let h = if x < 0.25 {
        t!("gauche", "left")
    } else if x > 0.75 {
        t!("droit", "right")
    } else {
        t!("centre", "center")
    };
    format!("{v} {h}")
}

impl App {
    /// Example plan of the HELP images: a part with four tools' worth of features.
    pub(super) fn plan_demo(&mut self) {
        let op = |t: Template, tool: u32, depth: f64| Op {
            on: true,
            t,
            c: vps::Common {
                tool,
                depth,
                ..Default::default()
            },
            drawing: None,
        };
        let (anchor, x, y, helix) = (Anchor::Center, 50.0, 30.0, true);
        let mut p = Plan {
            ops: vec![
                op(
                    Template::Face {
                        anchor: Anchor::LowerLeft,
                        x: 0.0,
                        y: 0.0,
                        len: 100.0,
                        wid: 60.0,
                        stepover: 60.0,
                        pattern: FacePattern::ZigzagX,
                    },
                    1,
                    1.0,
                ),
                op(
                    Template::RectBoss {
                        anchor,
                        x,
                        y,
                        len: 80.0,
                        wid: 44.0,
                        corner_r: 8.0,
                        around: 12.0,
                        stepover: 60.0,
                    },
                    1,
                    7.0,
                ),
                op(
                    Template::CircPocket {
                        x,
                        y,
                        dia: 30.0,
                        helix,
                        stepover: 50.0,
                    },
                    1,
                    10.0,
                ),
                op(
                    Template::HoleList {
                        pts: vec![(18.0, 16.0), (82.0, 16.0), (82.0, 44.0), (18.0, 44.0)],
                        mode: Drill::Peck,
                        hole_dia: 3.0,
                        finish: Default::default(),
                    },
                    3,
                    18.0,
                ),
            ],
            ..Default::default()
        };
        p.ops[1].c.from = 1.0;
        p.ops[2].c.from = 1.0;
        p.ops[2].c.finish.on = true;
        p.ops[3].c.from = 1.0;
        self.plan_set(p);
        self.plan.name = "bride".into();
        self.plan_make();
    }

    /// Moment shown by the simulation, 0 to 1.
    pub(super) fn plan_at(&mut self, at: f32) {
        self.plan.at = at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ADD TO PLAN, EDIT, UPDATE: the operation goes to the form and back to its place.
    #[test]
    fn plan_ajouter_puis_modifier() {
        let mut app = super::super::tests::test_app();
        app.tools = config::default_tools();
        app.vps_c.tool = app.tools[0].num;
        app.vps_c.wcs = 2;
        app.vps_kind = 1;
        app.plan_put();
        assert_eq!((app.plan.plan.ops.len(), app.plan.plan.wcs), (1, 2));
        assert!(app.vps_tab == VpsTab::Plan);
        app.vps_kind = 10;
        app.vps_c.depth = 4.0;
        app.plan_put();
        app.plan_make();
        let m = app.plan.made.as_ref().unwrap();
        assert!(m.out.ok(), "{:?}", m.out.errors);
        assert!(m.times.iter().all(|t| *t > 1.0), "{:?}", m.times);
        let sum: f64 = m.times.iter().sum();
        assert!((sum - *m.ends.last().unwrap() as f64).abs() < 0.5);

        // the form changes, the plan does not; UPDATE puts it back at the same place
        app.plan_edit(0);
        assert!(app.vps_kind == 1 && app.vps_tab == VpsTab::Paths);
        assert_ne!(app.vps_c.depth, 4.0, "values of the first operation");
        app.vps_c.depth = 2.5;
        app.plan_put();
        let d: Vec<f64> = app.plan.plan.ops.iter().map(|o| o.c.depth).collect();
        assert_eq!(d, [2.5, 4.0]);
        assert_eq!(app.plan.edit, None);

        // the page in inches: the same part
        let before = app.plan.plan.stock.len;
        app.vps_set_inch(true);
        assert!((app.plan.plan.stock.len * 25.4 - before).abs() < 1e-9);
        app.plan_make();
        assert!(app.plan.made.as_ref().unwrap().out.ok());

        // a tool taken off the table: named, no program
        let gone = app.vps_c.tool;
        app.tools.retain(|t| t.num != gone);
        app.plan.made = None;
        app.plan_make();
        let m = app.plan.made.as_ref().unwrap();
        assert!(!m.out.ok());
        assert!(m.out.errors[0]
            .as_ref()
            .unwrap()
            .contains(&format!("T{gone}")));
    }

    /// The example of the HELP: no alert, a setup sheet that is a PDF with its image.
    #[test]
    fn plan_exemple_et_fiche() {
        let mut app = super::super::tests::test_app();
        app.tools = config::default_tools();
        for (t, n) in app.tools.iter_mut().zip([1, 2, 3]) {
            (t.num, t.dia) = (n, if n == 3 { 3.0 } else { 6.0 });
            t.desc = "a | b *c* # d".into();
        }
        app.plan_demo();
        let m = app.plan.made.as_ref().unwrap();
        assert!(m.out.ok(), "{:?}", m.out.errors);
        let s = m.done.as_ref().unwrap();
        assert!(s.alerts.is_empty(), "{:?}", s.alerts);
        let pdf = app.plan_sheet().unwrap();
        assert!(pdf.starts_with(b"%PDF-1.5") && pdf.ends_with(b"%%EOF\n"));
        let txt = String::from_utf8_lossy(&pdf);
        assert!(txt.contains("/Width 1100") && !txt.contains("UseOutlines"));
    }

    /// The lengths of the TOOL table reach the simulation: too short, the program asks first.
    #[test]
    fn plan_collision_porte_outil() {
        let mut app = super::super::tests::test_app();
        app.tools = config::default_tools();
        app.tools[2].dia = 3.0;
        app.plan_demo();
        let blind = |app: &App| {
            let m = app.plan.made.as_ref().unwrap();
            m.out
                .notes
                .iter()
                .flatten()
                .filter(|n| n.contains("TOOL"))
                .count()
        };
        assert_eq!(blind(&app), 2, "one note per tool without a length");
        let hits = |app: &App| {
            let m = app.plan.made.as_ref().unwrap();
            let all = m.done.as_ref().unwrap().alerts.clone();
            let hit = |a: &(usize, Alert)| matches!(a.1, Alert::Holder(..));
            all.iter()
                .filter(|a| hit(a))
                .map(|a| a.0)
                .collect::<Vec<_>>()
        };
        assert!(hits(&app).is_empty());
        for (stick, want) in [(30.0, vec![]), (12.0, vec![3])] {
            app.tools.iter_mut().for_each(|t| t.stick = stick);
            app.plan_make();
            assert_eq!((hits(&app), blind(&app)), (want, 0), "{stick} mm out");
        }
    }

    /// A damaged .vps file: said, the plan on screen stays.
    #[test]
    fn plan_fichier_refuse() {
        let mut app = super::super::tests::test_app();
        app.vps_c.tool = 1;
        app.plan_put();
        let f = std::env::temp_dir().join(format!("vanadium-plan-{}.vps", std::process::id()));
        std::fs::write(&f, "G0 X0\n").unwrap();
        app.plan_open(&f);
        assert!(app.confirm.is_some() && app.plan.plan.ops.len() == 1);
        app.confirm = None;
        app.plan_write(&f);
        app.plan.plan.ops.clear();
        app.plan_open(&f);
        assert!(app.confirm.is_none() && app.plan.plan.ops.len() == 1);
        std::fs::remove_file(&f).unwrap();
    }
}
