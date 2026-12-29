//! VPS (Visual Programming System): templates that generate G-code for GRBL 1.1.
//!
//! GRBL has neither cutter compensation (G41/G42) nor canned cycles (G81 to G83):
//! everything is expanded here into G0/G1/G2/G3, and the tool radius compensation
//! is computed by the software. No dependency on the interface (egui).
//!
//! Conventions:
//! - all dimensions are in program units (mm, or inches if `inch`);
//! - Z0 = top of the part, depth is given as a positive value;
//! - clockwise spindle (M3): when climb milling, a pocket or an inside contour is
//!   cut counterclockwise (G3), an outside contour
//!   clockwise (G2), like the SPIRAL facing (rings closing in). Conventional milling
//!   is the opposite.

use crate::i18n::tr;
use std::f64::consts::{SQRT_2, TAU};

pub mod cutting;
mod import;
pub mod plan;
pub mod sim;
pub use import::{placed, tab_points};

/// Parameters shared by all templates.
/// Plasma cut (#40), in program units: replaces tool, spindle and depth.
#[derive(Clone, Debug, PartialEq)]
pub struct Plasma {
    pub feed: f64,
    /// S sent with M3: the maximum, the output is all or nothing.
    pub rpm: f64,
    pub pierce_h: f64,
    /// Pierce delay (s).
    pub pierce_s: f64,
    pub cut_h: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Common {
    pub tool: u32,
    /// Tool diameter (taken from the TOOL table), in program units.
    pub tool_dia: f64,
    pub tool_desc: String,
    /// Spindle speed (rpm).
    pub rpm: f64,
    /// Cutting feed (units/min).
    pub feed: f64,
    /// Plunge and drilling feed (units/min).
    pub plunge: f64,
    /// Total depth below Z0 (positive).
    pub depth: f64,
    /// Z step-down; for peck drilling, depth of each peck.
    pub step_z: f64,
    /// Safe Z above Z0 (positive).
    pub safe_z: f64,
    /// Work offset: 1 = G54 ... 6 = G59.
    pub wcs: usize,
    /// Climb (true) or conventional (false).
    pub climb: bool,
    /// Program in inches (G20) rather than mm (G21).
    pub inch: bool,
    /// Top of the machine Z (G53, program units, homed position = -$27): the tool goes
    /// up there before the first X Y move and at the end (#24). None: no homing.
    pub z_top: Option<f64>,
    /// Lead-in / lead-out arcs on the OUTSIDE / INSIDE contours (#55).
    pub lead: bool,
    /// Radius of those arcs; 0 = the tool radius.
    pub lead_r: f64,
    /// Plasma: length of the lead-out along its arc, a quarter turn at most. 0 = none, the
    /// torch goes off where the contour closes (an arc with no metal under it wears the
    /// torch out).
    pub lead_out: f64,
    /// Depth per turn of a HELIX hole (#70): the helix pitch.
    pub hole_pitch: f64,
    /// Warn when that helix is steeper than 3° (software setting, #70).
    pub helix_warn: bool,
    /// Plasma machine (#40): `tool_dia` is the kerf. None: mill.
    pub plasma: Option<Plasma>,
    /// Depth already machined where the operation starts (a pocket floor), positive.
    /// `depth` is still measured from Z0.
    pub from: f64,
    /// RECT POCKET: helix entry (true) or straight plunge.
    pub helix_in: bool,
    /// Roughing + finishing of the pockets, contours and bosses.
    pub finish: Finish,
    pub thread: Thread,
    pub bevel: Bevel,
    pub coolant: Coolant,
}

/// Finishing (Siemens and Fanuc: roughing, bottom finishing, side finishing): the roughing
/// leaves `side` on the walls and `floor` at the bottom, removed at `feed`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    pub on: bool,
    pub side: f64,
    pub floor: f64,
    pub feed: f64,
}

/// Thread milled in a hole (THREAD): `hole_dia` is the major Ø.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread {
    pub pitch: f64,
    /// Radial passes.
    pub passes: u32,
    pub left: bool,
}

/// Chamfer: its width, seen from above, and the shape of the V cutter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bevel {
    pub width: f64,
    /// Included angle of the cutter (90° = 45° chamfer).
    pub angle: f64,
    /// Ø of its flat tip (0 = sharp).
    pub tip: f64,
}

impl Bevel {
    /// Slope of the cutter: radius gained per unit of height.
    fn slope(&self) -> f64 {
        (self.angle / 2.0).to_radians().tan()
    }

    /// (Depth of the tip, distance of the tool center to the edge) of a chamfer. The tip
    /// goes `clear` below it: the very end of a V cutter does not cut.
    fn place(&self, clear: f64) -> (f64, f64) {
        (
            self.width / self.slope() + clear,
            self.tip / 2.0 + clear * self.slope(),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coolant {
    Off,
    Mist,
    Flood,
}

impl Coolant {
    pub const ALL: [Coolant; 3] = [Coolant::Off, Coolant::Mist, Coolant::Flood];

    fn code(self) -> Option<&'static str> {
        match self {
            Coolant::Off => None,
            Coolant::Mist => Some("M7"),
            Coolant::Flood => Some("M8"),
        }
    }
}

impl Default for Common {
    fn default() -> Self {
        Self {
            tool: 1,
            tool_dia: 6.0,
            tool_desc: String::new(),
            rpm: 12000.0,
            feed: 800.0,
            plunge: 200.0,
            depth: 3.0,
            step_z: 1.0,
            safe_z: 5.0,
            wcs: 1,
            climb: true,
            inch: false,
            z_top: Some(-1.0),
            lead: true,
            lead_r: 0.0,
            lead_out: 0.0,
            // the former automatic pitch gave 5 turns on the default hole (#70)
            hole_pitch: 0.6,
            helix_warn: true,
            plasma: None,
            from: 0.0,
            helix_in: false,
            finish: Finish {
                on: false,
                side: 0.2,
                floor: 0.2,
                feed: 600.0,
            },
            thread: Thread {
                pitch: 1.0,
                passes: 2,
                left: false,
            },
            bevel: Bevel {
                width: 0.5,
                angle: 90.0,
                tip: 0.0,
            },
            coolant: Coolant::Off,
        }
    }
}

/// Reference point of a rectangle (#27): one of its 4 corners, 4 side middles or its center.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    UpperLeft,
    Top,
    UpperRight,
    Left,
    Center,
    Right,
    LowerLeft,
    Bottom,
    LowerRight,
}

impl Anchor {
    /// In the order of a 3 × 3 grid, top row first.
    pub const ALL: [Anchor; 9] = [
        Anchor::UpperLeft,
        Anchor::Top,
        Anchor::UpperRight,
        Anchor::Left,
        Anchor::Center,
        Anchor::Right,
        Anchor::LowerLeft,
        Anchor::Bottom,
        Anchor::LowerRight,
    ];

    /// Where the point is along X and Y (0, 0.5 or 1 of the length / width).
    pub fn frac(self) -> (f64, f64) {
        let i = Anchor::ALL.iter().position(|a| *a == self).unwrap_or(6);
        ((i % 3) as f64 / 2.0, 1.0 - (i / 3) as f64 / 2.0)
    }
}

/// Material side for a contour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Inside,
    Outside,
    /// Tool center on the drawn line, no radius offset (#23).
    OnLine,
}

/// Toolpath of the facing (#33).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FacePattern {
    /// Back and forth along X.
    ZigzagX,
    /// Back and forth along Y.
    ZigzagY,
    /// Every pass towards +X, rapid back above the material.
    OneWayX,
    /// Rectangles closing in from the outside, the middle finished in zigzag.
    Spiral,
}

/// How the holes of a drilling template are made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drill {
    Simple,
    /// Peck drilling with full retract.
    Peck,
    /// Each hole milled with a helix, Ø hole_dia larger than the tool (#25).
    Helix,
    /// Thread milled in an already drilled hole.
    Thread,
    /// Edge of an already drilled hole chamfered.
    Chamfer,
}

/// Finishing pass of a HELIX hole (#67): the helix leaves `stock` on the radius, then
/// one full turn at the final Ø, at the bottom, at `feed`, with tangent lead arcs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleFinish {
    pub on: bool,
    /// Radial stock left by the helix.
    pub stock: f64,
    /// Finishing feed (units/min).
    pub feed: f64,
}

impl Default for HoleFinish {
    fn default() -> Self {
        Self {
            on: false,
            stock: 0.2,
            feed: 400.0,
        }
    }
}

/// Shape of the tabs left on an outside contour (#30).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabShape {
    /// Straight up and down.
    Rect,
    /// Up and down on 45° ramps.
    Trapezoid,
}

/// How an IMPORT contour goes down to its depth (#47).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Descent {
    /// Flat passes of `step_z`, as before.
    Passes,
    /// Closed OUTSIDE / INSIDE contours: a continuous helix along the contour, at most
    /// `step_z` per turn, then one flat turn at the depth.
    Helix,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Template {
    /// Facing from (x, y) over len × wid.
    Face {
        anchor: Anchor,
        x: f64,
        y: f64,
        len: f64,
        wid: f64,
        /// Distance between passes, in % of the tool diameter (#63).
        stepover: f64,
        pattern: FacePattern,
    },
    /// Rectangular pocket len (X) × wid (Y), corner radius, stepover in %.
    RectPocket {
        anchor: Anchor,
        x: f64,
        y: f64,
        len: f64,
        wid: f64,
        corner_r: f64,
        stepover: f64,
    },
    /// Circular pocket centered on (x, y), helical or plunge entry.
    CircPocket {
        x: f64,
        y: f64,
        dia: f64,
        helix: bool,
        stepover: f64,
    },
    /// Contour of a rectangle, tool inside or outside.
    RectContour {
        anchor: Anchor,
        x: f64,
        y: f64,
        len: f64,
        wid: f64,
        corner_r: f64,
        side: Side,
    },
    /// Contour of a circle, tool inside or outside.
    CircContour {
        x: f64,
        y: f64,
        dia: f64,
        side: Side,
    },
    /// Slot from point A to point B, as wide as the tool, or `wid` when it is wider.
    Slot {
        ax: f64,
        ay: f64,
        bx: f64,
        by: f64,
        wid: f64,
    },
    /// Grid drilling: nx × ny holes spaced dx, dy; the `anchor` point of the box of
    /// the hole centers at (x, y) (#71).
    DrillGrid {
        anchor: Anchor,
        x: f64,
        y: f64,
        nx: u32,
        ny: u32,
        dx: f64,
        dy: f64,
        mode: Drill,
        hole_dia: f64,
        /// HELIX only (#67).
        finish: HoleFinish,
    },
    /// Bolt circle: n holes on diameter dia, 1st hole at start_deg.
    BoltCircle {
        x: f64,
        y: f64,
        dia: f64,
        n: u32,
        start_deg: f64,
        mode: Drill,
        hole_dia: f64,
        /// HELIX only (#67).
        finish: HoleFinish,
    },
    /// Haas G47 engraving (#26): the text, or the serial number on `digits` digits
    /// (`serial`), letters `height` high, frame turned by `angle`° around (x, y).
    Engrave {
        anchor: Anchor,
        x: f64,
        y: f64,
        text: String,
        serial: bool,
        digits: u32,
        height: f64,
        angle: f64,
    },
    /// Drawing imported from a DXF / SVG file (#30), its box placed at (x, y); the
    /// drawing itself, its roles and its tab counts come with `generate_with`. `tabs`:
    /// default count on the OUTSIDE contours (#46); tab width on the part, height left;
    /// ON LINE contours at their own depth; descent in passes or helix (#47).
    Import {
        anchor: Anchor,
        x: f64,
        y: f64,
        stepover: f64,
        tabs: u32,
        tab_w: f64,
        tab_h: f64,
        tab_shape: TabShape,
        on_line: bool,
        on_line_depth: f64,
        descent: Descent,
    },
    /// Rectangular boss: the material is removed around it, over `around`.
    RectBoss {
        anchor: Anchor,
        x: f64,
        y: f64,
        len: f64,
        wid: f64,
        corner_r: f64,
        around: f64,
        stepover: f64,
    },
    /// Round boss, the material removed around it over `around`.
    CircBoss {
        x: f64,
        y: f64,
        dia: f64,
        around: f64,
        stepover: f64,
    },
    /// Holes at any positions.
    HoleList {
        pts: Vec<(f64, f64)>,
        mode: Drill,
        hole_dia: f64,
        finish: HoleFinish,
    },
    /// Chamfer along the edge of a rectangle or a circle (`circle`: center x y, `dia`).
    Chamfer {
        circle: bool,
        anchor: Anchor,
        x: f64,
        y: f64,
        len: f64,
        wid: f64,
        corner_r: f64,
        dia: f64,
        /// OUTSIDE: edge of a part. INSIDE: edge of a pocket.
        side: Side,
    },
}

/// One value of a template or of the common parameters, for `visit`.
pub enum Val<'a> {
    /// Length or feed: converted between mm and inches.
    Len(&'a mut f64),
    Num(&'a mut f64),
    Int(&'a mut u32),
    On(&'a mut bool),
    Text(&'a mut String),
    Pts(&'a mut Vec<(f64, f64)>),
}

type Visit<'v> = dyn FnMut(&'static str, Val) + 'v;

/// A choice, visited as its rank in `all`.
fn pick<T: Copy + PartialEq>(f: &mut Visit, name: &'static str, v: &mut T, all: &[T]) {
    let mut k = all.iter().position(|a| a == v).unwrap_or(0) as u32;
    f(name, Val::Int(&mut k));
    *v = all[(k as usize).min(all.len() - 1)];
}

const SIDES: [Side; 3] = [Side::Outside, Side::Inside, Side::OnLine];
const DRILLS: [Drill; 5] = [
    Drill::Simple,
    Drill::Peck,
    Drill::Helix,
    Drill::Thread,
    Drill::Chamfer,
];

fn visit_finish(f: &mut Visit, h: &mut HoleFinish) {
    f("fin", Val::On(&mut h.on));
    f("fin_stock", Val::Len(&mut h.stock));
    f("fin_feed", Val::Len(&mut h.feed));
}

impl Template {
    /// Every value, with its name: units, saving and reading a plan go through here.
    pub fn visit(&mut self, f: &mut Visit) {
        // point, size and corner radius of the rectangles, all the same way
        fn rect(f: &mut Visit, a: &mut Anchor, v: [&mut f64; 4]) {
            pick(f, "anchor", a, &Anchor::ALL);
            for (n, v) in ["x", "y", "len", "wid"].into_iter().zip(v) {
                f(n, Val::Len(v));
            }
        }
        match self {
            Template::Face {
                anchor,
                x,
                y,
                len,
                wid,
                stepover,
                pattern,
            } => {
                rect(f, anchor, [x, y, len, wid]);
                f("stepover", Val::Num(stepover));
                pick(
                    f,
                    "pattern",
                    pattern,
                    &[
                        FacePattern::ZigzagX,
                        FacePattern::ZigzagY,
                        FacePattern::OneWayX,
                        FacePattern::Spiral,
                    ],
                );
            }
            Template::RectPocket {
                anchor,
                x,
                y,
                len,
                wid,
                corner_r,
                stepover,
            } => {
                rect(f, anchor, [x, y, len, wid]);
                f("corner_r", Val::Len(corner_r));
                f("stepover", Val::Num(stepover));
            }
            Template::CircPocket {
                x,
                y,
                dia,
                helix,
                stepover,
            } => {
                f("x", Val::Len(x));
                f("y", Val::Len(y));
                f("dia", Val::Len(dia));
                f("helix", Val::On(helix));
                f("stepover", Val::Num(stepover));
            }
            Template::RectContour {
                anchor,
                x,
                y,
                len,
                wid,
                corner_r,
                side,
            } => {
                rect(f, anchor, [x, y, len, wid]);
                f("corner_r", Val::Len(corner_r));
                pick(f, "side", side, &SIDES);
            }
            Template::CircContour { x, y, dia, side } => {
                f("x", Val::Len(x));
                f("y", Val::Len(y));
                f("dia", Val::Len(dia));
                pick(f, "side", side, &SIDES);
            }
            Template::Slot {
                ax,
                ay,
                bx,
                by,
                wid,
            } => {
                for (n, v) in [("ax", ax), ("ay", ay), ("bx", bx), ("by", by), ("wid", wid)] {
                    f(n, Val::Len(v));
                }
            }
            Template::DrillGrid {
                anchor,
                x,
                y,
                nx,
                ny,
                dx,
                dy,
                mode,
                hole_dia,
                finish,
            } => {
                rect(f, anchor, [x, y, dx, dy]);
                f("nx", Val::Int(nx));
                f("ny", Val::Int(ny));
                pick(f, "mode", mode, &DRILLS);
                f("hole_dia", Val::Len(hole_dia));
                visit_finish(f, finish);
            }
            Template::BoltCircle {
                x,
                y,
                dia,
                n,
                start_deg,
                mode,
                hole_dia,
                finish,
            } => {
                f("x", Val::Len(x));
                f("y", Val::Len(y));
                f("dia", Val::Len(dia));
                f("n", Val::Int(n));
                f("start_deg", Val::Num(start_deg));
                pick(f, "mode", mode, &DRILLS);
                f("hole_dia", Val::Len(hole_dia));
                visit_finish(f, finish);
            }
            Template::Engrave {
                anchor,
                x,
                y,
                text,
                serial,
                digits,
                height,
                angle,
            } => {
                pick(f, "anchor", anchor, &Anchor::ALL);
                f("x", Val::Len(x));
                f("y", Val::Len(y));
                f("text", Val::Text(text));
                f("serial", Val::On(serial));
                f("digits", Val::Int(digits));
                f("height", Val::Len(height));
                f("angle", Val::Num(angle));
            }
            Template::Import {
                anchor,
                x,
                y,
                stepover,
                tabs,
                tab_w,
                tab_h,
                tab_shape,
                on_line,
                on_line_depth,
                descent,
            } => {
                pick(f, "anchor", anchor, &Anchor::ALL);
                f("x", Val::Len(x));
                f("y", Val::Len(y));
                f("stepover", Val::Num(stepover));
                f("tabs", Val::Int(tabs));
                f("tab_w", Val::Len(tab_w));
                f("tab_h", Val::Len(tab_h));
                pick(
                    f,
                    "tab_shape",
                    tab_shape,
                    &[TabShape::Trapezoid, TabShape::Rect],
                );
                f("on_line", Val::On(on_line));
                f("on_line_depth", Val::Len(on_line_depth));
                pick(f, "descent", descent, &[Descent::Passes, Descent::Helix]);
            }
            Template::RectBoss {
                anchor,
                x,
                y,
                len,
                wid,
                corner_r,
                around,
                stepover,
            } => {
                rect(f, anchor, [x, y, len, wid]);
                f("corner_r", Val::Len(corner_r));
                f("around", Val::Len(around));
                f("stepover", Val::Num(stepover));
            }
            Template::CircBoss {
                x,
                y,
                dia,
                around,
                stepover,
            } => {
                for (n, v) in [("x", x), ("y", y), ("dia", dia), ("around", around)] {
                    f(n, Val::Len(v));
                }
                f("stepover", Val::Num(stepover));
            }
            Template::HoleList {
                pts,
                mode,
                hole_dia,
                finish,
            } => {
                f("pts", Val::Pts(pts));
                pick(f, "mode", mode, &DRILLS);
                f("hole_dia", Val::Len(hole_dia));
                visit_finish(f, finish);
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
                f("circle", Val::On(circle));
                rect(f, anchor, [x, y, len, wid]);
                f("corner_r", Val::Len(corner_r));
                f("dia", Val::Len(dia));
                pick(f, "side", side, &SIDES[..2]);
            }
        }
    }

    /// Hole mode of the drilling templates.
    pub fn hole_mode(&self) -> Option<Drill> {
        match self {
            Template::DrillGrid { mode, .. }
            | Template::BoltCircle { mode, .. }
            | Template::HoleList { mode, .. } => Some(*mode),
            _ => None,
        }
    }

    /// V cutter: chamfer of an edge or of holes.
    pub fn chamfers(&self) -> bool {
        matches!(self, Template::Chamfer { .. }) || self.hole_mode() == Some(Drill::Chamfer)
    }

    /// Roughing and finishing make sense for this one.
    pub fn can_finish(&self) -> bool {
        match self {
            Template::RectPocket { .. }
            | Template::CircPocket { .. }
            | Template::RectBoss { .. }
            | Template::CircBoss { .. } => true,
            Template::RectContour { side, .. } | Template::CircContour { side, .. } => {
                *side != Side::OnLine
            }
            _ => false,
        }
    }

    /// The engraving and the drawings start from Z0 only.
    pub fn can_start_low(&self) -> bool {
        !matches!(self, Template::Engrave { .. } | Template::Import { .. })
    }

    pub fn name(&self) -> &'static str {
        match self {
            Template::Face { .. } => "Surfaçage",
            Template::RectPocket { .. } => "Poche rectangulaire",
            Template::CircPocket { .. } => "Poche circulaire",
            Template::RectContour { .. } => "Contour rectangle",
            Template::CircContour { .. } => "Contour cercle",
            Template::Slot { .. } => "Rainure",
            Template::DrillGrid { .. } => "Perçage en grille",
            Template::BoltCircle { .. } => "Cercle de trous",
            Template::Engrave { .. } => "Gravure",
            Template::Import { .. } => "Import DXF/SVG",
            Template::RectBoss { .. } => "Bossage rectangle",
            Template::CircBoss { .. } => "Bossage rond",
            Template::HoleList { .. } => "Trous à positions libres",
            Template::Chamfer { .. } => "Chanfrein",
        }
    }

    /// Suggested file name.
    pub fn file_name(&self) -> &'static str {
        match self {
            Template::Face { .. } => "vps-surfacage.nc",
            Template::RectPocket { .. } => "vps-poche-rect.nc",
            Template::CircPocket { .. } => "vps-poche-circ.nc",
            Template::RectContour { .. } => "vps-contour-rect.nc",
            Template::CircContour { .. } => "vps-contour-cercle.nc",
            Template::Slot { .. } => "vps-rainure.nc",
            Template::DrillGrid { .. } => "vps-percage-grille.nc",
            Template::BoltCircle { .. } => "vps-cercle-trous.nc",
            Template::Engrave { .. } => "vps-gravure.nc",
            Template::Import { .. } => "vps-import.nc",
            Template::RectBoss { .. } => "vps-bossage-rect.nc",
            Template::CircBoss { .. } => "vps-bossage-rond.nc",
            Template::HoleList { .. } => "vps-trous.nc",
            Template::Chamfer { .. } => "vps-chanfrein.nc",
        }
    }

    /// Holes drilled straight down (SIMPLE / PECK): no tool Ø, no cutting feed. HELIX
    /// holes are milled: tool Ø, cutting feed and direction apply (#68).
    pub fn is_drill(&self) -> bool {
        matches!(self.hole_mode(), Some(Drill::Simple | Drill::Peck))
    }

    /// Templates offered on a plasma machine (#40).
    pub fn for_plasma(&self) -> bool {
        matches!(
            self,
            Template::RectContour { .. } | Template::CircContour { .. } | Template::Import { .. }
        )
    }

    /// Default templates (in mm).
    pub fn defaults() -> Vec<Template> {
        vec![
            Template::Face {
                anchor: Anchor::LowerLeft,
                x: 0.0,
                y: 0.0,
                len: 100.0,
                wid: 60.0,
                stepover: 70.0,
                pattern: FacePattern::ZigzagX,
            },
            Template::RectPocket {
                anchor: Anchor::LowerLeft,
                x: 10.0,
                y: 10.0,
                len: 50.0,
                wid: 30.0,
                corner_r: 5.0,
                stepover: 50.0,
            },
            Template::CircPocket {
                x: 0.0,
                y: 0.0,
                dia: 30.0,
                helix: true,
                stepover: 50.0,
            },
            Template::RectContour {
                anchor: Anchor::LowerLeft,
                x: 0.0,
                y: 0.0,
                len: 80.0,
                wid: 50.0,
                corner_r: 0.0,
                side: Side::Outside,
            },
            Template::CircContour {
                x: 0.0,
                y: 0.0,
                dia: 40.0,
                side: Side::Outside,
            },
            Template::Slot {
                ax: 0.0,
                ay: 0.0,
                bx: 50.0,
                by: 0.0,
                wid: 0.0,
            },
            Template::DrillGrid {
                anchor: Anchor::LowerLeft,
                x: 10.0,
                y: 10.0,
                nx: 4,
                ny: 3,
                dx: 15.0,
                dy: 15.0,
                mode: Drill::Simple,
                hole_dia: 10.0,
                finish: HoleFinish::default(),
            },
            Template::BoltCircle {
                x: 0.0,
                y: 0.0,
                dia: 60.0,
                n: 6,
                start_deg: 0.0,
                mode: Drill::Peck,
                hole_dia: 10.0,
                finish: HoleFinish::default(),
            },
            Template::Engrave {
                anchor: Anchor::LowerLeft,
                x: 0.0,
                y: 0.0,
                text: "VANADIUM".into(),
                serial: false,
                digits: 4,
                height: 5.0,
                angle: 0.0,
            },
            Template::Import {
                anchor: Anchor::LowerLeft,
                x: 0.0,
                y: 0.0,
                stepover: 50.0,
                tabs: 4,
                tab_w: 5.0,
                tab_h: 1.0,
                tab_shape: TabShape::Trapezoid,
                on_line: true,
                on_line_depth: 0.5,
                descent: Descent::Passes,
            },
            Template::RectBoss {
                anchor: Anchor::Center,
                x: 0.0,
                y: 0.0,
                len: 40.0,
                wid: 30.0,
                corner_r: 3.0,
                around: 10.0,
                stepover: 50.0,
            },
            Template::CircBoss {
                x: 0.0,
                y: 0.0,
                dia: 30.0,
                around: 10.0,
                stepover: 50.0,
            },
            Template::HoleList {
                pts: vec![(10.0, 10.0), (40.0, 10.0), (25.0, 30.0)],
                mode: Drill::Simple,
                hole_dia: 10.0,
                finish: HoleFinish::default(),
            },
            Template::Chamfer {
                circle: false,
                anchor: Anchor::LowerLeft,
                x: 0.0,
                y: 0.0,
                len: 80.0,
                wid: 50.0,
                corner_r: 0.0,
                dia: 40.0,
                side: Side::Outside,
            },
        ]
    }

    /// Converts all dimensions (mm ↔ inches).
    pub fn scaled(&self, k: f64) -> Template {
        let mut t = self.clone();
        t.visit(&mut |_, v| match v {
            Val::Len(v) => *v *= k,
            Val::Pts(p) => p.iter_mut().for_each(|p| *p = (p.0 * k, p.1 * k)),
            _ => {}
        });
        t
    }
}

impl Common {
    /// Every value set by the operator, with its name (not what the machine or the TOOL
    /// table gives: diameter, top of the machine, plasma).
    pub fn visit(&mut self, f: &mut Visit) {
        f("tool", Val::Int(&mut self.tool));
        f("rpm", Val::Num(&mut self.rpm));
        for (n, v) in [
            ("feed", &mut self.feed),
            ("plunge", &mut self.plunge),
            ("depth", &mut self.depth),
            ("step_z", &mut self.step_z),
            ("safe_z", &mut self.safe_z),
            ("lead_r", &mut self.lead_r),
            ("lead_out", &mut self.lead_out),
            ("hole_pitch", &mut self.hole_pitch),
            ("from", &mut self.from),
            ("rough_side", &mut self.finish.side),
            ("rough_floor", &mut self.finish.floor),
            ("rough_feed", &mut self.finish.feed),
            ("pitch", &mut self.thread.pitch),
            ("bevel", &mut self.bevel.width),
            ("tip", &mut self.bevel.tip),
        ] {
            f(n, Val::Len(v));
        }
        f("angle_v", Val::Num(&mut self.bevel.angle));
        f("passes", Val::Int(&mut self.thread.passes));
        for (n, v) in [
            ("climb", &mut self.climb),
            ("lead", &mut self.lead),
            ("helix_in", &mut self.helix_in),
            ("rough", &mut self.finish.on),
            ("left", &mut self.thread.left),
        ] {
            f(n, Val::On(v));
        }
        pick(f, "coolant", &mut self.coolant, &Coolant::ALL);
    }

    /// Converts lengths and feeds (mm ↔ inches).
    pub fn scaled(&self, k: f64) -> Common {
        let mut c = Common {
            tool_dia: self.tool_dia * k,
            z_top: self.z_top.map(|z| z * k),
            plasma: self.plasma.clone().map(|p| Plasma {
                feed: p.feed * k,
                pierce_h: p.pierce_h * k,
                cut_h: p.cut_h * k,
                ..p
            }),
            ..self.clone()
        };
        c.visit(&mut |_, v| {
            if let Val::Len(v) = v {
                *v *= k;
            }
        });
        c
    }

    /// Radius of the lead-in / lead-out arcs (#55): the one set, otherwise the tool radius
    /// (plasma: 3 kerfs, the pierce splashes must stay away from the part).
    pub fn lead_radius(&self) -> f64 {
        if self.lead_r > 1e-9 {
            self.lead_r
        } else if self.plasma.is_some() {
            self.tool_dia * 3.0
        } else {
            self.tool_dia / 2.0
        }
    }

    /// Part of the lead-out quarter arc of radius `rho` to travel. None: no lead-out.
    fn lead_out_part(&self, rho: f64) -> Option<f64> {
        if self.plasma.is_none() {
            return Some(1.0);
        }
        let k = self.lead_out / (rho * std::f64::consts::FRAC_PI_2);
        (k > 1e-3).then_some(k.min(1.0))
    }
}

/// Generated program.
#[derive(Clone, Debug, PartialEq)]
pub struct Generated {
    pub lines: Vec<String>,
    /// Notes (also written as comments in the header).
    pub warnings: Vec<String>,
}

impl Generated {
    pub fn text(&self) -> String {
        let mut s = self.lines.join("\n");
        s.push('\n');
        s
    }
}

/// Inserts a VPS toolpath into a program: the block loses its program end
/// (M30 / M2, %) and is wrapped in comments, before line `at` (0..). Returns the text and the block line.
pub fn insert_block(prog: &str, block: &[String], title: &str, at: usize) -> (String, usize) {
    let mut lines: Vec<String> = if prog.is_empty() {
        vec![]
    } else {
        prog.split('\n').map(str::to_string).collect()
    };
    let is_end = |l: &str| {
        let c = crate::gcode::clean_line(l);
        c == "%" || crate::gcode::has_m(&c, 30.0) || crate::gcode::has_m(&c, 2.0)
    };
    let mut body: Vec<String> = block
        .iter()
        .filter(|l| !is_end(l) && l.trim() != "%")
        .cloned()
        .collect();
    while body.last().is_some_and(|l| l.trim().is_empty()) {
        body.pop();
    }
    let mut ins = vec![format!("(--- VPS : {title} ---)")];
    ins.extend(body);
    ins.push(format!("(--- fin VPS : {title} ---)"));
    let n = at.min(lines.len());
    lines.splice(n..n, ins);
    (lines.join("\n"), n)
}

/// Z levels (negative) in equal passes down to -depth.
pub fn z_levels(depth: f64, step: f64) -> Vec<f64> {
    if depth <= 0.0 || step <= 0.0 {
        return vec![];
    }
    let n = ((depth / step) - 1e-9).ceil().max(1.0) as usize;
    (1..=n).map(|k| -depth * k as f64 / n as f64).collect()
}

// ---------------------------------------------------------------------------
// G-code writing
// ---------------------------------------------------------------------------

struct Out {
    lines: Vec<String>,
    inch: bool,
    pos: [f64; 3],
    feed: Option<f64>,
    motion: Option<u8>,
}

impl Out {
    fn new(inch: bool) -> Self {
        Self {
            lines: vec![],
            inch,
            pos: [f64::NAN; 3],
            feed: None,
            motion: None,
        }
    }

    fn num(&self, v: f64) -> String {
        let d = if self.inch { 4 } else { 3 };
        let mut s = format!("{:.*}", d, v);
        if s.contains('.') {
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with('.') {
                s.pop();
            }
        }
        if s == "-0" {
            s = "0".into();
        }
        s
    }

    fn feed_num(&self, v: f64) -> String {
        let mut s = format!("{:.1}", v);
        if s.ends_with(".0") {
            s.truncate(s.len() - 2);
        }
        s
    }

    fn raw(&mut self, l: impl Into<String>) {
        self.lines.push(l.into());
    }

    fn same(&self, k: usize, v: f64) -> bool {
        (self.pos[k] - v).abs() < 1e-9
    }

    /// G0 / G1: only the axes that change are written; a null move is skipped.
    fn mv(&mut self, g: u8, x: Option<f64>, y: Option<f64>, z: Option<f64>, f: Option<f64>) {
        let tgt = [x, y, z];
        let mut words = String::new();
        for (k, ax) in ["X", "Y", "Z"].iter().enumerate() {
            if let Some(v) = tgt[k] {
                if !self.same(k, v) {
                    words += &format!(" {ax}{}", self.num(v));
                }
            }
        }
        if words.is_empty() {
            return;
        }
        let mut l = if self.motion == Some(g) {
            words.trim_start().to_string()
        } else {
            format!("G{g}{words}")
        };
        if g != 0 {
            if let Some(f) = f {
                if self.feed.is_none_or(|o| (o - f).abs() > 1e-9) {
                    l += &format!(" F{}", self.feed_num(f));
                    self.feed = Some(f);
                }
            }
        }
        self.motion = Some(g);
        for k in 0..3 {
            if let Some(v) = tgt[k] {
                self.pos[k] = v;
            }
        }
        self.lines.push(l);
    }

    fn g0(&mut self, x: Option<f64>, y: Option<f64>, z: Option<f64>) {
        self.mv(0, x, y, z, None);
    }

    fn g1(&mut self, x: Option<f64>, y: Option<f64>, z: Option<f64>, f: f64) {
        self.mv(1, x, y, z, Some(f));
    }

    /// Arc in the XY plane (G17), center given as relative (I, J), optional Z (helix).
    #[allow(clippy::too_many_arguments)] // the words of a G2/G3 line
    fn arc(&mut self, ccw: bool, x: f64, y: f64, z: Option<f64>, i: f64, j: f64, f: f64) {
        let g = if ccw { 3 } else { 2 };
        let mut l = format!("G{g} X{} Y{}", self.num(x), self.num(y));
        if let Some(z) = z {
            if !self.same(2, z) {
                l += &format!(" Z{}", self.num(z));
            }
        }
        l += &format!(" I{} J{}", self.num(i), self.num(j));
        if self.feed.is_none_or(|o| (o - f).abs() > 1e-9) {
            l += &format!(" F{}", self.feed_num(f));
            self.feed = Some(f);
        }
        self.motion = Some(g);
        self.pos[0] = x;
        self.pos[1] = y;
        if let Some(z) = z {
            self.pos[2] = z;
        }
        self.lines.push(l);
    }
}

/// Rows from `lo` to `hi` (both included) at most `step` apart; one row in the middle
/// when the range is empty (part narrower than the tool).
fn rows(lo: f64, hi: f64, step: f64) -> Vec<f64> {
    if hi <= lo {
        return vec![(lo + hi) / 2.0];
    }
    let n = ((hi - lo) / step - 1e-9).ceil().max(1.0) as usize;
    (0..=n)
        .map(|k| lo + (hi - lo) * k as f64 / n as f64)
        .collect()
}

/// Point (along, across) of a pass in X (along_x) or in Y.
fn pt(along_x: bool, a: f64, b: f64) -> (f64, f64) {
    if along_x {
        (a, b)
    } else {
        (b, a)
    }
}

/// Facing passes from `a0` to `a1` on each row, entering from outside the part:
/// zigzag, or every pass in the same direction with a rapid back above the material.
#[allow(clippy::too_many_arguments)] // the shape of the passes and the two Z levels
fn passes(
    o: &mut Out,
    c: &Common,
    along_x: bool,
    a0: f64,
    a1: f64,
    rows: &[f64],
    one_way: bool,
    prev: f64,
    z: f64,
) {
    for (k, &row) in rows.iter().enumerate() {
        let (from, to) = if one_way || k % 2 == 0 {
            (a0, a1)
        } else {
            (a1, a0)
        };
        let (fx, fy) = pt(along_x, from, row);
        if k == 0 || one_way {
            if k > 0 {
                o.g0(None, None, Some(prev + clearance(c)));
            }
            o.g0(Some(fx), Some(fy), None);
            plunge_to(o, c, prev, z);
        } else {
            o.g1(Some(fx), Some(fy), None, c.feed);
        }
        let (tx, ty) = pt(along_x, to, row);
        o.g1(Some(tx), Some(ty), None, c.feed);
    }
}

/// Zigzag at the current depth (already down), from `a0` to `a1` on each row.
fn fill(o: &mut Out, c: &Common, along_x: bool, a0: f64, a1: f64, rows: &[f64]) {
    for (k, &row) in rows.iter().enumerate() {
        let (from, to) = if k % 2 == 0 { (a0, a1) } else { (a1, a0) };
        let (fx, fy) = pt(along_x, from, row);
        o.g1(Some(fx), Some(fy), None, c.feed);
        let (tx, ty) = pt(along_x, to, row);
        o.g1(Some(tx), Some(ty), None, c.feed);
    }
}

/// Small clearance above an already machined floor (1 mm or 0.04 in), never more than the safe Z.
fn clearance(c: &Common) -> f64 {
    (if c.inch { 0.04f64 } else { 1.0 }).min(c.safe_z)
}

/// Goes down to `z` with a rapid approach to `from + clearance`, then at the plunge feed.
fn plunge_to(o: &mut Out, c: &Common, from: f64, z: f64) {
    let approach = from + clearance(c);
    if o.pos[2].is_nan() || o.pos[2] > approach + 1e-9 {
        o.g0(None, None, Some(approach));
    }
    o.g1(None, None, Some(z), c.plunge);
}

/// Lead-in / lead-out quarter arcs of a contour (#55): tangent to the path at `s`
/// (travel direction `t`), on the scrap side `n`, of radius `rho`.
#[derive(Clone, Copy)]
struct Lead {
    s: (f64, f64),
    t: (f64, f64),
    n: (f64, f64),
    rho: f64,
}

impl Lead {
    fn start(&self) -> (f64, f64) {
        (
            self.s.0 + self.rho * (self.n.0 - self.t.0),
            self.s.1 + self.rho * (self.n.1 - self.t.1),
        )
    }
    fn ccw(&self) -> bool {
        self.t.0 * self.n.1 - self.t.1 * self.n.0 > 0.0
    }
    fn arc_in(&self, o: &mut Out, f: f64) {
        o.arc(
            self.ccw(),
            self.s.0,
            self.s.1,
            None,
            self.rho * self.t.0,
            self.rho * self.t.1,
            f,
        );
    }
    fn arc_out(&self, o: &mut Out, c: &Common) {
        let Some(k) = c.lead_out_part(self.rho) else {
            return;
        };
        let (sn, cs) = (k * std::f64::consts::FRAC_PI_2).sin_cos();
        let e = (
            self.s.0 + self.rho * (self.n.0 * (1.0 - cs) + self.t.0 * sn),
            self.s.1 + self.rho * (self.n.1 * (1.0 - cs) + self.t.1 * sn),
        );
        o.arc(
            self.ccw(),
            e.0,
            e.1,
            None,
            self.rho * self.n.0,
            self.rho * self.n.1,
            c.feed,
        );
    }
}

/// The lead arcs of a RECT / CIRC CONTOUR (#55), `at` without its radius: none ON LINE (they would cut across)
/// or when turned off; smaller than asked when `room` (INSIDE) is short.
fn lead_for(
    c: &Common,
    side: Side,
    at: Lead,
    room: f64,
    o: &Out,
    warn: &mut Vec<String>,
) -> Option<Lead> {
    if !c.lead || side == Side::OnLine {
        return None;
    }
    let want = c.lead_radius();
    let rho = want.min(room);
    if rho < 1e-6 {
        warn.push(tr("pas de place pour l'arc d'entrée : plongée sur le contour").into());
        return None;
    }
    if rho < want - 1e-9 {
        warn.push(t!(
            "arc d'entrée réduit à R {} (pas de place pour R {})",
            "lead-in arc reduced to R {} (no room for R {})",
            o.num(rho),
            o.num(want)
        ));
    }
    Some(Lead { rho, ..at })
}

/// Pierce: at the pierce height, torch on, wait for the arc, down to the cut height.
fn torch_on(o: &mut Out, c: &Common, p: &Plasma) {
    o.g0(None, None, Some(p.pierce_h));
    o.raw(format!("S{} M3", c.rpm.round()));
    if p.pierce_s > 0.0 {
        o.raw(format!("G4 P{}", o.num(p.pierce_s)));
    }
    o.g1(None, None, Some(p.cut_h), c.feed);
}

/// Passes of a closed contour starting and ending at `s`: plunge (at the lead-in start
/// when there is one), lead-in, the contour, lead-out, back to the plunge point.
fn contour_passes(
    o: &mut Out,
    c: &Common,
    levels: &[f64],
    s: (f64, f64),
    lead: Option<Lead>,
    path: impl Fn(&mut Out),
) {
    let entry = lead.map_or(s, |l| l.start());
    o.g0(Some(entry.0), Some(entry.1), None);
    if let Some(p) = &c.plasma {
        // one pass; torch on only at the pierce height, off before Z goes up
        torch_on(o, c, p);
        if let Some(l) = lead {
            l.arc_in(o, c.feed);
        }
        path(o);
        if let Some(l) = lead {
            l.arc_out(o, c);
        }
        o.raw("M5");
        return;
    }
    let mut prev = 0.0;
    for &z in levels {
        plunge_to(o, c, prev, z);
        if let Some(l) = lead {
            l.arc_in(o, c.feed);
        }
        path(o);
        if let Some(l) = lead {
            l.arc_out(o, c);
            o.g1(Some(entry.0), Some(entry.1), None, c.feed);
        }
        prev = z;
    }
}

/// Rectangle with rounded corners (radius rc), starting and ending in the middle of the bottom side (Y = ay).
#[allow(clippy::too_many_arguments)] // corners, radius, direction, feed of one rectangle
fn rounded_rect(o: &mut Out, ax: f64, ay: f64, bx: f64, by: f64, rc: f64, ccw: bool, f: f64) {
    let xm = (ax + bx) / 2.0;
    let rc = rc.max(0.0).min((bx - ax) / 2.0).min((by - ay) / 2.0);
    let arcs = rc > 1e-9;
    o.g1(Some(xm), Some(ay), None, f);
    if ccw {
        o.g1(Some(bx - rc), Some(ay), None, f);
        if arcs {
            o.arc(true, bx, ay + rc, None, 0.0, rc, f);
        }
        o.g1(Some(bx), Some(by - rc), None, f);
        if arcs {
            o.arc(true, bx - rc, by, None, -rc, 0.0, f);
        }
        o.g1(Some(ax + rc), Some(by), None, f);
        if arcs {
            o.arc(true, ax, by - rc, None, 0.0, -rc, f);
        }
        o.g1(Some(ax), Some(ay + rc), None, f);
        if arcs {
            o.arc(true, ax + rc, ay, None, rc, 0.0, f);
        }
    } else {
        o.g1(Some(ax + rc), Some(ay), None, f);
        if arcs {
            o.arc(false, ax, ay + rc, None, 0.0, rc, f);
        }
        o.g1(Some(ax), Some(by - rc), None, f);
        if arcs {
            o.arc(false, ax + rc, by, None, rc, 0.0, f);
        }
        o.g1(Some(bx - rc), Some(by), None, f);
        if arcs {
            o.arc(false, bx, by - rc, None, 0.0, -rc, f);
        }
        o.g1(Some(bx), Some(ay + rc), None, f);
        if arcs {
            o.arc(false, bx - rc, ay, None, -rc, 0.0, f);
        }
    }
    o.g1(Some(xm), Some(ay), None, f);
}

/// Helix of radius `rh` from the floor `prev` down to `z` (pitch: at most the Z step-down
/// and a 3° slope), then one flat turn. Ends at (center + rh, center).
fn helix_down(o: &mut Out, c: &Common, at: (f64, f64), rh: f64, prev: f64, z: f64) {
    let (x, y) = at;
    let pitch = c.step_z.min(TAU * rh * 3f64.to_radians().tan());
    o.g0(Some(x + rh), Some(y), None);
    o.g0(None, None, Some(prev + clearance(c)));
    o.g1(None, None, Some(prev), c.plunge);
    let turns = ((prev - z) / pitch - 1e-9).ceil().max(1.0) as usize;
    for k in 1..=turns {
        let zk = prev + (z - prev) * k as f64 / turns as f64;
        full_circle(o, x, y, rh, c.climb, Some(zk), c.plunge);
    }
    full_circle(o, x, y, rh, c.climb, None, c.feed);
}

/// Full circle of radius r around (cx, cy), starting and ending at (cx + r, cy).
fn full_circle(o: &mut Out, cx: f64, cy: f64, r: f64, ccw: bool, z: Option<f64>, f: f64) {
    o.arc(ccw, cx + r, cy, z, -r, 0.0, f);
}

/// Lower-left corner of a len × wid rectangle whose `anchor` point is at (x, y).
pub fn rect_origin(anchor: Anchor, x: f64, y: f64, len: f64, wid: f64) -> (f64, f64) {
    let (fx, fy) = anchor.frac();
    (x - fx * len, y - fy * wid)
}

/// Engraving (#26): text as engraved (P1: `digits` zeros, the width of any number).
pub fn engrave_text(text: &str, serial: bool, digits: u32) -> String {
    if serial {
        "0".repeat(digits as usize)
    } else {
        text.to_string()
    }
}

/// Haas X Y of a G47 (lower-left corner of the first character cell) from the reference
/// point (x, y) of the w × h text frame, the frame turned by `angle`° around that point.
pub fn engrave_start(anchor: Anchor, x: f64, y: f64, w: f64, h: f64, angle: f64) -> (f64, f64) {
    let (fx, fy) = anchor.frac();
    let (u, v) = (-fx * w, -fy * h);
    let (s, c) = angle.to_radians().sin_cos();
    (x + u * c - v * s, y + u * s + v * c)
}

/// Distance between passes from the stepover, in % of the tool diameter (#63).
fn step_from_stepover(dia: f64, stepover: f64) -> Result<f64, String> {
    if !(10.0..=95.0).contains(&stepover) {
        return Err(t!(
            "le pas latéral doit être entre 10 % et 95 % du diamètre de l'outil",
            "the stepover must be between 10 % and 95 % of the tool diameter"
        ));
    }
    Ok(dia * stepover / 100.0)
}

/// Rectangular rings (RECT POCKET, SPIRAL facing): between two rings the corner gap is
/// √2 × the step; over 85 % stepover the tool no longer reaches the middle of it.
fn corner_stepover(stepover: f64) -> Result<(), String> {
    if stepover > 85.0 {
        return Err(t!(
            "le pas latéral doit être d'au plus 85 % du diamètre de l'outil (sinon il reste de la matière dans les coins)",
            "the stepover must be at most 85 % of the tool diameter (otherwise material is left in the corners)"
        ));
    }
    Ok(())
}

fn pos(v: f64, what: &str) -> Result<(), String> {
    if v.is_finite() && v > 0.0 {
        Ok(())
    } else {
        Err(t!(
            "{what} doit être plus grand que 0",
            "{what} must be greater than 0"
        ))
    }
}

fn validate(t: &Template, c: &Common) -> Result<(), String> {
    if !(1..=6).contains(&c.wcs) {
        return Err(tr("repère pièce invalide (G54 à G59)").into());
    }
    if c.tool == 0 {
        return Err(tr("choisis un outil dans la table TOOL").into());
    }
    if !t.is_drill() {
        pos(c.tool_dia, tr("le diamètre d'outil"))?;
        pos(c.feed, tr("l'avance"))?;
    }
    pos(c.rpm, tr("la vitesse de broche"))?;
    pos(c.plunge, tr("l'avance de plongée"))?;
    if !t.chamfers() {
        pos(c.depth, tr("la profondeur totale"))?;
        pos(c.step_z, tr("la passe en Z"))?;
    }
    pos(c.safe_z, tr("le Z sécuritaire"))?;
    if !(c.from >= 0.0 && (c.from < c.depth || t.chamfers())) {
        return Err(t!(
            "le départ ({}) doit être entre 0 et la profondeur totale ({})",
            "the start depth ({}) must be between 0 and the total depth ({})",
            c.from,
            c.depth
        ));
    }
    if c.from > 0.0 && !t.can_start_low() {
        return Err(t!(
            "cette opération part toujours de Z0 : mets le départ à 0",
            "this operation always starts from Z0: set the start depth to 0"
        ));
    }
    if !t.chamfers() && c.depth / c.step_z > 5000.0 {
        return Err(t!(
            "la passe en Z est trop petite pour cette profondeur",
            "the Z step-down is too small for this depth"
        ));
    }
    if t.chamfers() {
        pos(
            c.bevel.width,
            &t!("la largeur du chanfrein", "the chamfer width"),
        )?;
        if !(10.0..=170.0).contains(&c.bevel.angle) || !(c.bevel.tip >= 0.0) {
            return Err(t!(
                "fraise à chanfreiner : angle de 10 à 170°, bout de 0 ou plus",
                "chamfer cutter: angle from 10 to 170°, tip of 0 or more"
            ));
        }
        let (h, _) = c.bevel.place(tip_clear(c));
        let wide = c.bevel.tip + 2.0 * h * c.bevel.slope();
        if matches!(t, Template::Chamfer { .. }) && wide > c.tool_dia + 1e-6 {
            return Err(t!(
                "chanfrein trop large pour cette fraise : il faut Ø {:.2} au moins",
                "chamfer too wide for this cutter: it needs Ø {:.2} at least",
                wide
            ));
        }
    }
    if c.finish.on && t.can_finish() {
        pos(
            c.finish.side,
            &t!("la surépaisseur des parois", "the wall stock"),
        )?;
        pos(c.finish.feed, tr("l'avance de finition"))?;
        if !(c.finish.floor >= 0.0 && c.finish.floor < c.depth - c.from) {
            return Err(t!(
                "la surépaisseur du fond doit être plus petite que la profondeur",
                "the floor stock must be smaller than the depth"
            ));
        }
    }
    Ok(())
}

/// How far the tip of a V cutter goes below the chamfer (0.5 mm or 0.02 in).
fn tip_clear(c: &Common) -> f64 {
    if c.inch {
        0.02
    } else {
        0.5
    }
}

/// Roughing, floor finishing, wall finishing: the passes of one operation, each a plain
/// template. The roughing sees a tool larger by the wall stock, so the walls keep it.
fn phases(t: &Template, c: &Common) -> Vec<(Template, Common)> {
    if !(c.finish.on && t.can_finish() && c.plasma.is_none()) {
        return vec![(t.clone(), c.clone())];
    }
    let fin = c.finish;
    let fat = c.tool_dia + 2.0 * fin.side;
    let mut rough_t = t.clone();
    if let Template::RectPocket { stepover, .. }
    | Template::CircPocket { stepover, .. }
    | Template::RectBoss { stepover, .. }
    | Template::CircBoss { stepover, .. } = &mut rough_t
    {
        *stepover *= c.tool_dia / fat; // the same step in mm
    }
    let through = matches!(
        t,
        Template::RectContour { .. } | Template::CircContour { .. }
    );
    let floor = if through { 0.0 } else { fin.floor };
    let rough = Common {
        tool_dia: fat,
        depth: c.depth - floor,
        ..c.clone()
    };
    let mut v = vec![(rough_t.clone(), rough)];
    if floor > 0.0 {
        v.push((
            rough_t,
            Common {
                tool_dia: fat,
                from: c.depth - floor,
                step_z: c.depth,
                feed: fin.feed,
                ..c.clone()
            },
        ));
    }
    let wall = match *t {
        Template::RectPocket {
            anchor,
            x,
            y,
            len,
            wid,
            corner_r,
            ..
        }
        | Template::RectBoss {
            anchor,
            x,
            y,
            len,
            wid,
            corner_r,
            ..
        } => Template::RectContour {
            anchor,
            x,
            y,
            len,
            wid,
            corner_r,
            side: if matches!(t, Template::RectPocket { .. }) {
                Side::Inside
            } else {
                Side::Outside
            },
        },
        Template::CircPocket { x, y, dia, .. } | Template::CircBoss { x, y, dia, .. } => {
            Template::CircContour {
                x,
                y,
                dia,
                side: if matches!(t, Template::CircPocket { .. }) {
                    Side::Inside
                } else {
                    Side::Outside
                },
            }
        }
        _ => t.clone(),
    };
    v.push((
        wall,
        Common {
            step_z: c.depth,
            feed: fin.feed,
            lead: true,
            // a contour: enter inside the groove of the roughing, no wider than it
            lead_r: if through {
                c.lead_radius().min(fin.side)
            } else {
                c.lead_r
            },
            ..c.clone()
        },
    ));
    v
}

// ---------------------------------------------------------------------------
// Generation
// ---------------------------------------------------------------------------

/// Generates the full program: header, T M6, S M3, toolpath, M5, M30.
pub fn generate(t: &Template, c: &Common) -> Result<Generated, String> {
    generate_with(t, c, None)
}

/// Same, with the drawing of an IMPORT template (#30).
pub fn generate_with(
    t: &Template,
    c: &Common,
    drawing: Option<&crate::drawing::Imported>,
) -> Result<Generated, String> {
    // plasma: only the templates that go through `contour_passes` light the torch right
    let shadow;
    let c = match &c.plasma {
        None => c,
        Some(p) => {
            if !t.for_plasma() {
                return Err(tr("gabarit de fraisage : pas de parcours plasma").into());
            }
            pos(p.pierce_h, tr("la hauteur de perçage"))?;
            pos(p.cut_h, tr("la hauteur de coupe"))?;
            shadow = Common {
                tool: 1, // tool, plunge and depth are not used: only made valid
                plunge: p.feed,
                depth: 1.0,
                step_z: 1.0,
                feed: p.feed,
                rpm: p.rpm,
                // the square edge is on the right of the travel (swirl of the usual
                // nozzles): parts clockwise, holes counterclockwise, like a climb cut
                climb: true,
                ..c.clone()
            };
            &shadow
        }
    };
    let (body, mut warn) = toolpath(t, c, drawing)?;
    let mut o = Out::new(c.inch);
    let u = if c.inch { "po" } else { "mm" };

    // --- Header
    o.raw(format!("(VPS - {})", t.name()));
    let desc = if c.tool_desc.trim().is_empty() {
        String::new()
    } else {
        format!(" {}", c.tool_desc.trim().replace(['(', ')'], ""))
    };
    if c.plasma.is_some() {
        o.raw(format!("(PLASMA, saignee {} {u})", o.num(c.tool_dia)));
    } else if t.is_drill() {
        o.raw(format!("(T{}{desc})", c.tool));
    } else {
        o.raw(format!("(T{} D{} {u}{desc})", c.tool, o.num(c.tool_dia)));
    }
    if c.plasma.is_none() {
        o.raw(format!(
            "(Profondeur {}, passe {}, Z securitaire {} {u})",
            o.num(c.depth),
            o.num(c.step_z),
            o.num(c.safe_z)
        ));
    }
    if let Some(p) = &c.plasma {
        o.raw(format!(
            "(Percage a {} {u} pendant {} s, coupe a {} {u}, avance {} {u}/min)",
            o.num(p.pierce_h),
            o.num(p.pierce_s),
            o.num(p.cut_h),
            o.feed_num(c.feed)
        ));
    } else if t.is_drill() {
        o.raw(format!(
            "(Broche {} tr/min, avance de percage {} {u}/min)",
            c.rpm.round(),
            o.feed_num(c.plunge)
        ));
    } else {
        o.raw(format!(
            "(Broche {} tr/min, avance {}, plongee {} {u}/min, {})",
            c.rpm.round(),
            o.feed_num(c.feed),
            o.feed_num(c.plunge),
            if c.climb { "avalant" } else { "opposition" }
        ));
    }
    o.raw("(Genere pour GRBL : G0 G1 G2 G3 seulement, compensation calculee)");
    // top of the machine (#24): G53 only means something after a homing
    let top = c.z_top.map(|z| format!("G53 G0 Z{}", o.num(z)));
    if top.is_none() {
        warn.push(tr("pas de homing : départ et fin au Z sécuritaire seulement, pas en haut de la machine (attention aux brides)").into());
    } else {
        o.raw("(Depart et fin en haut de la machine : G53, exige le homing)");
    }
    for w in &warn {
        o.raw(format!("(Note : {})", w.replace(['(', ')'], "")));
    }
    o.raw(format!(
        "G90 G94 G17 {}",
        if c.inch { "G20" } else { "G21" }
    ));
    o.raw(format!("G{}", 53 + c.wcs));
    if c.plasma.is_none() {
        o.raw(format!("T{} M6", c.tool));
        o.raw(format!("S{} M3", c.rpm.round()));
        o.lines.extend(c.coolant.code().map(String::from));
    }
    let safe = format!("G0 Z{}", o.num(c.safe_z));
    let mut body = body.lines.into_iter().peekable();
    if let Some(t) = &top {
        // up first, then X Y at the top, then down to the safe Z
        o.raw(t.clone());
        if let Some(xy) = body.next_if(|l| l.starts_with("G0") && !l.contains('Z')) {
            o.raw(xy);
        }
    }
    o.raw(safe.clone());
    o.lines.extend(body);
    o.raw(safe);
    if let Some(t) = top {
        o.raw(t);
    }
    if c.coolant != Coolant::Off {
        o.raw("M9");
    }
    o.raw("M5");
    o.raw("M30");
    Ok(Generated {
        lines: o.lines,
        warnings: warn,
    })
}

/// Moves of one operation, all its passes, starting and ending at the safe Z; no header.
fn toolpath(
    t: &Template,
    c: &Common,
    drawing: Option<&crate::drawing::Imported>,
) -> Result<(Out, Vec<String>), String> {
    validate(t, c)?;
    let mut warn: Vec<String> = Vec::new();
    let mut body = Out::new(c.inch);
    body.pos = [f64::NAN, f64::NAN, c.safe_z];
    let list = phases(t, c);
    for (k, (t, c)) in list.iter().enumerate() {
        if k > 0 {
            body.g0(None, None, Some(c.safe_z));
            body.raw(if k + 1 == list.len() {
                "(FINITION DES PAROIS)"
            } else {
                "(FINITION DU FOND)"
            });
        }
        // notes of the operation, said once
        let mut w = Vec::new();
        moves(&mut body, &mut w, t, c, drawing)?;
        for n in w {
            if !warn.contains(&n) {
                warn.push(n);
            }
        }
    }
    Ok((body, warn))
}

/// Moves of one template, one pass set.
fn moves(
    body: &mut Out,
    warn: &mut Vec<String>,
    t: &Template,
    c: &Common,
    drawing: Option<&crate::drawing::Imported>,
) -> Result<(), String> {
    let o = Out::new(c.inch); // writes the numbers of the messages
    let u = if c.inch { "po" } else { "mm" };
    let r = c.tool_dia / 2.0;
    let levels: Vec<f64> = z_levels(c.depth - c.from, c.step_z)
        .into_iter()
        .map(|z| z - c.from)
        .collect();
    let ccw_inside = c.climb;
    match *t {
        Template::Engrave {
            anchor,
            x,
            y,
            ref text,
            serial,
            digits,
            height,
            angle,
        } => {
            pos(height, tr("la hauteur des lettres"))?;
            if serial && !(1..=9).contains(&digits) {
                return Err(tr("le numéro de série a de 1 à 9 chiffres").into());
            }
            if !serial && text.is_empty() {
                return Err(tr("écris le texte à graver").into());
            }
            if let Some(ch) = text
                .chars()
                .find(|ch| matches!(ch, '(' | ')'))
                .filter(|_| !serial)
                .or_else(|| crate::engrave::bad_char(text).filter(|_| !serial))
            {
                return Err(t!(
                    "caractère « {ch} » non gravable (pas d'accents ni de parenthèses)",
                    "character “{ch}” can't be engraved (no accents or parentheses)"
                ));
            }
            let shown = engrave_text(text, serial, digits);
            let (hx, hy) = engrave_start(
                anchor,
                x,
                y,
                crate::engrave::width(&shown, height),
                height,
                angle,
            );
            let txt = if serial {
                "#".repeat(digits as usize)
            } else {
                text.clone()
            };
            body.g0(Some(hx), Some(hy), None);
            body.raw(format!(
                "G47 P{} ({txt}) X{} Y{} I{} J{} R{} Z{} F{} E{}",
                serial as u8,
                body.num(hx),
                body.num(hy),
                body.num(angle),
                body.num(height),
                body.num(c.safe_z),
                body.num(-c.depth),
                body.feed_num(c.feed),
                body.feed_num(c.plunge)
            ));
        }
        Template::Face {
            anchor,
            x,
            y,
            len,
            wid,
            stepover,
            pattern,
        } => {
            pos(len, tr("la longueur"))?;
            pos(wid, tr("la largeur"))?;
            let step = step_from_stepover(c.tool_dia, stepover)?;
            if pattern == FacePattern::Spiral {
                corner_stepover(stepover)?;
            }
            let over = 0.1 * c.tool_dia;
            let (fx, fy) = rect_origin(anchor, x, y, len, wid);
            // tool center: passes from outside to outside, rows from edge to edge
            let (xa, xb) = (fx - r - over, fx + len + r + over);
            let (ya, yb) = (fy - r - over, fy + wid + r + over);
            let rows_y = rows(fy + r - over, fy + wid - r + over, step);
            let rows_x = rows(fx + r - over, fx + len - r + over, step);
            if matches!(pattern, FacePattern::ZigzagX | FacePattern::ZigzagY) {
                warn.push(tr("zigzag : les passes alternent avalant et opposition").into());
            }
            let mut prev = -c.from;
            for &z in &levels {
                body.g0(None, None, Some(c.safe_z));
                match pattern {
                    FacePattern::ZigzagX => passes(body, c, true, xa, xb, &rows_y, false, prev, z),
                    FacePattern::ZigzagY => passes(body, c, false, ya, yb, &rows_x, false, prev, z),
                    FacePattern::OneWayX => passes(body, c, true, xa, xb, &rows_y, true, prev, z),
                    FacePattern::Spiral => {
                        // outer ring close enough to the edges for the tool to reach the
                        // corners too (√2 × inset ≤ r)
                        let inset = (r - over).min(0.65 * r);
                        let (mut lx, mut ly) = (fx + inset, fy + inset);
                        let (mut hx, mut hy) =
                            ((fx + len - inset).max(lx), (fy + wid - inset).max(ly));
                        // enter from outside the part, then rings closing in
                        body.g0(Some(xa), Some(ly), None);
                        plunge_to(body, c, prev, z);
                        body.g1(Some(lx), Some(ly), None, c.feed);
                        loop {
                            // material inside the ring: climb (M3) = clockwise (#66)
                            let corners = if c.climb {
                                [(lx, hy), (hx, hy), (hx, ly), (lx, ly)]
                            } else {
                                [(hx, ly), (hx, hy), (lx, hy), (lx, ly)]
                            };
                            for (px, py) in corners {
                                body.g1(Some(px), Some(py), None, c.feed);
                            }
                            let (nlx, nly, nhx, nhy) = (lx + step, ly + step, hx - step, hy - step);
                            if nhx - nlx < 1e-9 || nhy - nly < 1e-9 {
                                break;
                            }
                            body.g1(Some(nlx), Some(nly), None, c.feed);
                            (lx, ly, hx, hy) = (nlx, nly, nhx, nhy);
                        }
                        // the middle left inside the last ring: zigzag along its longer side,
                        // without the first and last rows, already cut by the ring (#66)
                        let inner = |lo, hi| {
                            let r = rows(lo, hi, step);
                            r[1..r.len().saturating_sub(1).max(1)].to_vec()
                        };
                        if hx - lx >= hy - ly {
                            fill(body, c, true, lx, hx, &inner(ly, hy));
                        } else {
                            fill(body, c, false, ly, hy, &inner(lx, hx));
                        }
                    }
                }
                prev = z;
            }
        }
        Template::RectPocket {
            anchor,
            x,
            y,
            len,
            wid,
            corner_r,
            stepover,
        } => {
            pos(len, tr("la longueur"))?;
            pos(wid, tr("la largeur"))?;
            let step = step_from_stepover(c.tool_dia, stepover)?;
            corner_stepover(stepover)?;
            let half = len.min(wid) / 2.0;
            if corner_r < 0.0 || corner_r > half + 1e-9 {
                return Err(t!(
                    "le rayon de coin doit être entre 0 et {} {u}",
                    "the corner radius must be between 0 and {} {u}",
                    o.num(half)
                ));
            }
            if r > half + 1e-9 {
                return Err(t!(
                    "outil trop gros : Ø {} > {} (plus petit côté de la poche)",
                    "tool too big: Ø {} > {} (shortest side of the pocket)",
                    o.num(c.tool_dia),
                    o.num(2.0 * half)
                ));
            }
            if corner_r + 1e-9 < r {
                warn.push(t!(
                    "rayon de coin {} < rayon d'outil {} : les coins auront le rayon de l'outil",
                    "corner radius {} < tool radius {}: corners will have the tool radius",
                    o.num(corner_r),
                    o.num(r)
                ));
            }
            // helix entry: as wide as the middle of the pocket allows, half the tool at most
            let rh = if c.helix_in {
                (half - r).min(0.5 * r)
            } else {
                0.0
            };
            let helix = rh > 0.1 * r;
            if !helix {
                warn.push(
                    tr("entrée en plongée au centre : il faut une fraise qui coupe au centre")
                        .into(),
                );
            }
            let (x0, y0) = rect_origin(anchor, x, y, len, wid);
            // Rings from the center to the wall: offsets from half to r.
            let mut offs: Vec<f64> = Vec::new();
            let mut d = r;
            while d < half - 1e-9 {
                offs.push(d);
                d += step;
            }
            offs.push(half);
            offs.reverse();
            let ring = |d: f64| {
                let (ax, bx) = (x0 + d, x0 + len - d);
                let (ay, by) = (y0 + d, y0 + wid - d);
                let (ax, bx) = if bx < ax {
                    ((ax + bx) / 2.0, (ax + bx) / 2.0)
                } else {
                    (ax, bx)
                };
                let (ay, by) = if by < ay {
                    ((ay + by) / 2.0, (ay + by) / 2.0)
                } else {
                    (ay, by)
                };
                (ax, ay, bx, by, (corner_r - d).max(0.0))
            };
            let (ax, ay, bx, _, _) = ring(offs[0]);
            let start = ((ax + bx) / 2.0, ay);
            let mut prev = -c.from;
            for &z in &levels {
                body.g0(None, None, Some(c.safe_z));
                if helix {
                    // around the start point, which is inside the pocket by half - r
                    helix_down(body, c, start, rh, prev, z);
                    body.g1(Some(start.0), Some(start.1), None, c.feed);
                } else {
                    body.g0(Some(start.0), Some(start.1), None);
                    plunge_to(body, c, prev, z);
                }
                for &d in &offs {
                    let (ax, ay, bx, by, rc) = ring(d);
                    rounded_rect(body, ax, ay, bx, by, rc, ccw_inside, c.feed);
                }
                prev = z;
            }
        }
        Template::CircPocket {
            x,
            y,
            dia,
            helix,
            stepover,
        } => {
            pos(dia, tr("le diamètre"))?;
            let step = step_from_stepover(c.tool_dia, stepover)?;
            let rmax = dia / 2.0 - r;
            if rmax <= 1e-6 {
                return Err(t!(
                    "outil trop gros : Ø {} ≥ Ø {} de la poche",
                    "tool too big: Ø {} ≥ pocket Ø {}",
                    o.num(c.tool_dia),
                    o.num(dia)
                ));
            }
            let rh = if helix { rmax.min(0.5 * r) } else { 0.0 };
            // Ring radii, from the inside to the wall.
            let mut radii: Vec<f64> = Vec::new();
            let mut rr = rmax;
            while rr > rh + 1e-9 {
                radii.push(rr);
                rr -= step;
            }
            radii.reverse();
            if helix {
                let mut prev = -c.from;
                for &z in &levels {
                    body.g0(None, None, Some(c.safe_z));
                    helix_down(body, c, (x, y), rh, prev, z);
                    for &rr in &radii {
                        body.g1(Some(x + rr), Some(y), None, c.feed);
                        full_circle(body, x, y, rr, ccw_inside, None, c.feed);
                    }
                    prev = z;
                }
            } else {
                warn.push(
                    tr("entrée en plongée au centre : il faut une fraise qui coupe au centre")
                        .into(),
                );
                let mut prev = -c.from;
                for &z in &levels {
                    body.g0(None, None, Some(c.safe_z));
                    body.g0(Some(x), Some(y), None);
                    plunge_to(body, c, prev, z);
                    for &rr in &radii {
                        body.g1(Some(x + rr), Some(y), None, c.feed);
                        full_circle(body, x, y, rr, ccw_inside, None, c.feed);
                    }
                    prev = z;
                }
            }
        }
        Template::RectContour {
            anchor,
            x,
            y,
            len,
            wid,
            corner_r,
            side,
        } => {
            pos(len, tr("la longueur"))?;
            pos(wid, tr("la largeur"))?;
            let half = len.min(wid) / 2.0;
            if corner_r < 0.0 || corner_r > half + 1e-9 {
                return Err(t!(
                    "le rayon de coin doit être entre 0 et {} {u}",
                    "the corner radius must be between 0 and {} {u}",
                    o.num(half)
                ));
            }
            let (x0, y0) = rect_origin(anchor, x, y, len, wid);
            let (ax, ay, bx, by, rc, ccw) = match side {
                Side::Outside => (
                    x0 - r,
                    y0 - r,
                    x0 + len + r,
                    y0 + wid + r,
                    corner_r + r,
                    !c.climb,
                ),
                Side::OnLine => (x0, y0, x0 + len, y0 + wid, corner_r, !c.climb),
                Side::Inside => {
                    if r > half + 1e-9 {
                        return Err(t!(
                            "outil trop gros pour l'intérieur : Ø {} > {}",
                            "tool too big for the inside: Ø {} > {}",
                            o.num(c.tool_dia),
                            o.num(2.0 * half)
                        ));
                    }
                    if corner_r + 1e-9 < r {
                        warn.push(t!("rayon de coin {} < rayon d'outil {} : les coins auront le rayon de l'outil", "corner radius {} < tool radius {}: corners will have the tool radius", o.num(corner_r), o.num(r)));
                    }
                    (
                        x0 + r,
                        y0 + r,
                        x0 + len - r,
                        y0 + wid - r,
                        (corner_r - r).max(0.0),
                        c.climb,
                    )
                }
            };
            // the path starts in the middle of the bottom side; the scrap is below
            // (OUTSIDE) or above (INSIDE) it
            let rc_ = rc.max(0.0).min((bx - ax) / 2.0).min((by - ay) / 2.0);
            let room = if side == Side::Inside {
                (by - ay).min((bx - ax) / 2.0 - rc_)
            } else {
                f64::MAX
            };
            let s = ((ax + bx) / 2.0, ay);
            let t = if ccw { (1.0, 0.0) } else { (-1.0, 0.0) };
            let n = if side == Side::Inside {
                (0.0, 1.0)
            } else {
                (0.0, -1.0)
            };
            let lead = lead_for(c, side, Lead { s, t, n, rho: 0.0 }, room, &o, warn);
            contour_passes(body, c, &levels, s, lead, |b| {
                rounded_rect(b, ax, ay, bx, by, rc, ccw, c.feed)
            });
        }
        Template::CircContour { x, y, dia, side } => {
            pos(dia, tr("le diamètre"))?;
            let rp = match side {
                Side::Outside => dia / 2.0 + r,
                Side::Inside => dia / 2.0 - r,
                Side::OnLine => dia / 2.0,
            };
            if rp <= 1e-6 {
                return Err(t!(
                    "outil trop gros pour l'intérieur : Ø {} ≥ Ø {}",
                    "tool too big for the inside: Ø {} ≥ Ø {}",
                    o.num(c.tool_dia),
                    o.num(dia)
                ));
            }
            let ccw = if side == Side::Inside {
                c.climb
            } else {
                !c.climb
            };
            // the path starts at the right of the circle; the scrap is outside (OUTSIDE)
            // or towards the center (INSIDE)
            let s = (x + rp, y);
            let t = if ccw { (0.0, 1.0) } else { (0.0, -1.0) };
            let n = if side == Side::Inside {
                (-1.0, 0.0)
            } else {
                (1.0, 0.0)
            };
            let room = if side == Side::Inside { rp } else { f64::MAX };
            let lead = lead_for(c, side, Lead { s, t, n, rho: 0.0 }, room, &o, warn);
            contour_passes(body, c, &levels, s, lead, |b| {
                full_circle(b, x, y, rp, ccw, None, c.feed)
            });
        }
        Template::Slot {
            ax,
            ay,
            bx,
            by,
            wid,
        } => {
            let len = (bx - ax).hypot(by - ay);
            if len < 1e-6 {
                return Err(tr("les points A et B sont identiques").into());
            }
            if wid > 1e-9 && wid < c.tool_dia - 1e-6 {
                return Err(t!(
                    "rainure plus étroite que l'outil : {} < Ø {} (0 = largeur de l'outil)",
                    "slot narrower than the tool: {} < Ø {} (0 = tool width)",
                    o.num(wid),
                    o.num(c.tool_dia)
                ));
            }
            warn.push(
                tr("rainure pleine largeur : avance à réduire si l'outil travaille trop").into(),
            );
            // half-widths of the turns around the middle line, 40 % of the tool apart
            let side = (wid / 2.0 - r).max(0.0);
            let turns = (side / (0.4 * c.tool_dia) - 1e-9).ceil().max(0.0) as usize;
            let (ux, uy) = ((bx - ax) / len, (by - ay) / len);
            body.g0(Some(ax), Some(ay), None);
            let mut prev = -c.from;
            for (k, &z) in levels.iter().enumerate() {
                plunge_to(body, c, prev, z);
                let (from, to) = if turns > 0 || k % 2 == 0 {
                    ((ax, ay), (bx, by))
                } else {
                    ((bx, by), (ax, ay))
                };
                body.g1(Some(to.0), Some(to.1), None, c.feed);
                if turns > 0 {
                    // back along the middle, already cut
                    body.g1(Some(from.0), Some(from.1), None, c.feed);
                }
                for n in 1..=turns {
                    let h = side * n as f64 / turns as f64;
                    // counterclockwise when climbing: B side first on the right of A → B
                    let q = if ccw_inside { h } else { -h };
                    let (nx, ny) = (uy * q, -ux * q);
                    body.g1(Some(ax + nx), Some(ay + ny), None, c.feed);
                    body.g1(Some(bx + nx), Some(by + ny), None, c.feed);
                    body.arc(ccw_inside, bx - nx, by - ny, None, -nx, -ny, c.feed);
                    body.g1(Some(ax - nx), Some(ay - ny), None, c.feed);
                    body.arc(ccw_inside, ax + nx, ay + ny, None, nx, ny, c.feed);
                }
                if turns > 0 {
                    body.g1(Some(ax), Some(ay), None, c.feed);
                }
                prev = z;
            }
        }
        Template::DrillGrid {
            anchor,
            x,
            y,
            nx,
            ny,
            dx,
            dy,
            mode,
            hole_dia,
            finish,
        } => {
            if nx == 0 || ny == 0 {
                return Err(tr("il faut au moins 1 trou en X et en Y").into());
            }
            if (nx > 1 && dx.abs() < 1e-9) || (ny > 1 && dy.abs() < 1e-9) {
                return Err(tr("l'espacement entre les trous ne peut pas être 0").into());
            }
            // first hole: lower-left of the box of the hole centers (#71)
            let (x, y) = rect_origin(anchor, x, y, dx * (nx - 1) as f64, dy * (ny - 1) as f64);
            let mut pts = Vec::new();
            for j in 0..ny {
                for i in 0..nx {
                    // serpentine to shorten the moves
                    let ii = if j % 2 == 0 { i } else { nx - 1 - i };
                    pts.push((x + ii as f64 * dx, y + j as f64 * dy));
                }
            }
            holes(body, warn, c, &pts, mode, hole_dia, finish)?;
        }
        Template::BoltCircle {
            x,
            y,
            dia,
            n,
            start_deg,
            mode,
            hole_dia,
            finish,
        } => {
            pos(dia, tr("le diamètre du cercle"))?;
            if n == 0 {
                return Err(tr("il faut au moins 1 trou").into());
            }
            let pts: Vec<(f64, f64)> = (0..n)
                .map(|k| {
                    let a = (start_deg + 360.0 * k as f64 / n as f64).to_radians();
                    (x + dia / 2.0 * a.cos(), y + dia / 2.0 * a.sin())
                })
                .collect();
            holes(body, warn, c, &pts, mode, hole_dia, finish)?;
        }
        Template::Import { .. } => import::body(body, warn, t, c, drawing)?,
        Template::RectBoss {
            anchor,
            x,
            y,
            len,
            wid,
            corner_r,
            around,
            stepover,
        } => {
            pos(len, tr("la longueur"))?;
            pos(wid, tr("la largeur"))?;
            pos(around, &t!("la matière autour", "the material around"))?;
            let step = step_from_stepover(c.tool_dia, stepover)?;
            let half = len.min(wid) / 2.0;
            if !(0.0..=half + 1e-9).contains(&corner_r) {
                return Err(t!(
                    "le rayon de coin doit être entre 0 et {} {u}",
                    "the corner radius must be between 0 and {} {u}",
                    o.num(half)
                ));
            }
            let (x0, y0) = rect_origin(anchor, x, y, len, wid);
            // the corner of the stock is the farthest from the boss
            let far = SQRT_2 * (around + corner_r) - corner_r;
            let offs = boss_offsets(r, far, step);
            let air = y0 - around - r - clearance(c);
            let xm = x0 + len / 2.0;
            let mut prev = -c.from;
            for &z in &levels {
                // down in the air, beside the stock
                body.g0(None, None, Some(c.safe_z));
                body.g0(Some(xm), Some(air.min(y0 - offs[0])), None);
                plunge_to(body, c, prev, z);
                for &d in &offs {
                    let (bx, by) = (x0 + len + d, y0 + wid + d);
                    rounded_rect(body, x0 - d, y0 - d, bx, by, corner_r + d, !c.climb, c.feed);
                }
                prev = z;
            }
        }
        Template::CircBoss {
            x,
            y,
            dia,
            around,
            stepover,
        } => {
            pos(dia, tr("le diamètre"))?;
            pos(around, &t!("la matière autour", "the material around"))?;
            let step = step_from_stepover(c.tool_dia, stepover)?;
            let offs = boss_offsets(r, around, step);
            let air = dia / 2.0 + (around + r + clearance(c)).max(offs[0]);
            let mut prev = -c.from;
            for &z in &levels {
                body.g0(None, None, Some(c.safe_z));
                body.g0(Some(x + air), Some(y), None);
                plunge_to(body, c, prev, z);
                for &d in &offs {
                    body.g1(Some(x + dia / 2.0 + d), Some(y), None, c.feed);
                    full_circle(body, x, y, dia / 2.0 + d, !c.climb, None, c.feed);
                }
                prev = z;
            }
        }
        Template::HoleList {
            ref pts,
            mode,
            hole_dia,
            finish,
        } => {
            if pts.is_empty() {
                return Err(tr("il faut au moins 1 trou").into());
            }
            holes(body, warn, c, pts, mode, hole_dia, finish)?;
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
            // the contour of a tool as large as the cutter where the edge meets it
            let (h, off) = c.bevel.place(tip_clear(c));
            let shape = if circle {
                Template::CircContour { x, y, dia, side }
            } else {
                Template::RectContour {
                    anchor,
                    x,
                    y,
                    len,
                    wid,
                    corner_r,
                    side,
                }
            };
            let cut = Common {
                tool_dia: 2.0 * off,
                depth: c.from + h,
                step_z: h,
                lead: false,
                ..c.clone()
            };
            moves(body, warn, &shape, &cut, None)?;
        }
    }
    Ok(())
}

/// Distances of the turns around a boss, from the outside to its wall: the outermost one
/// reaches `far`.
fn boss_offsets(r: f64, far: f64, step: f64) -> Vec<f64> {
    let mut v = vec![r];
    while v[v.len() - 1] + r < far - 1e-9 {
        v.push(v[v.len() - 1] + step);
    }
    v.reverse();
    v
}

/// Chamfer of the edge of holes: straight down when the cutter is wide enough, else around.
fn bevel_holes(o: &mut Out, c: &Common, pts: &[(f64, f64)], hole_dia: f64) -> Result<(), String> {
    pos(hole_dia, tr("le diamètre"))?;
    let b = &c.bevel;
    let top = hole_dia / 2.0 + b.width;
    let plunge = c.tool_dia / 2.0 >= top - 1e-9;
    let (h, off) = if plunge {
        ((top - b.tip / 2.0) / b.slope(), 0.0)
    } else {
        b.place(tip_clear(c))
    };
    if h <= 0.0 || (!plunge && off > hole_dia / 2.0 - 1e-6) {
        return Err(t!(
            "le bout de la fraise est trop gros pour ce trou",
            "the tip of the cutter is too big for this hole"
        ));
    }
    if !plunge && b.tip + 2.0 * h * b.slope() > c.tool_dia + 1e-6 {
        return Err(t!(
            "chanfrein trop large pour cette fraise",
            "chamfer too wide for this cutter"
        ));
    }
    for &(x, y) in pts {
        let rh = hole_dia / 2.0 - off;
        o.g0(None, None, Some(c.safe_z));
        o.g0(Some(x), Some(y), None);
        o.g0(None, None, Some(clearance(c) - c.from));
        o.g1(None, None, Some(-c.from - h), c.plunge);
        if !plunge {
            o.g1(Some(x + rh), Some(y), None, c.feed);
            full_circle(o, x, y, rh, c.climb, None, c.feed);
            o.g1(Some(x), Some(y), None, c.feed);
        }
    }
    Ok(())
}

/// Threads milled in drilled holes, one turn per pitch from the bottom up (climb, right-hand
/// thread) or from the top down. `major`: outer Ø of the thread. The feed is slowed down:
/// F is the speed of the cutting edge, the tool center runs on a smaller circle.
fn thread_holes(
    o: &mut Out,
    warn: &mut Vec<String>,
    c: &Common,
    pts: &[(f64, f64)],
    major: f64,
) -> Result<(), String> {
    let p = c.thread.pitch;
    pos(p, &t!("le pas du filet", "the thread pitch"))?;
    pos(major, &t!("le diamètre du filet", "the thread diameter"))?;
    if !(1..=20).contains(&c.thread.passes) {
        return Err(t!("filetage : de 1 à 20 passes", "thread: 1 to 20 passes"));
    }
    // ISO 60° thread: internal height 0.5413 × pitch
    let height = 0.541_266 * p;
    let minor = major - 2.0 * height;
    if c.tool_dia >= minor - 1e-6 {
        return Err(t!(
            "fraise à fileter trop grosse : Ø {} ≥ trou percé Ø {}",
            "thread mill too big: Ø {} ≥ drilled hole Ø {}",
            o.num(c.tool_dia),
            o.num(minor)
        ));
    }
    if (c.depth - c.from) / p > 1000.0 {
        return Err(t!("pas du filet trop petit", "thread pitch too small"));
    }
    warn.push(t!(
        "filetage : le trou doit déjà être percé à Ø {}, plus profond que le filet",
        "thread: the hole must already be drilled to Ø {}, deeper than the thread",
        o.num(minor)
    ));
    // climb cuts counterclockwise in a hole; a right-hand thread rises that way
    let ccw = c.climb;
    let up = ccw != c.thread.left;
    let (low, high) = (-c.depth, p / 2.0 - c.from);
    let turns = ((high - low) / p - 1e-9).ceil().max(1.0) as usize;
    let (first, dz) = if up {
        (low, p)
    } else {
        (low + turns as f64 * p, -p)
    };
    for &(x, y) in pts {
        o.g0(None, None, Some(c.safe_z));
        o.g0(Some(x), Some(y), None);
        for k in 1..=c.thread.passes {
            // each pass removes the same section of the V
            let left = height * (1.0 - (k as f64 / c.thread.passes as f64).sqrt());
            let rp = major / 2.0 - left - c.tool_dia / 2.0;
            let f = c.feed * rp / (rp + c.tool_dia / 2.0);
            o.g0(None, None, Some(clearance(c) - c.from));
            // in the middle of the drilled hole: nothing to cut on the way down
            o.g1(None, None, Some(first), c.feed);
            o.arc(ccw, x + rp, y, None, rp / 2.0, 0.0, f);
            for n in 1..=turns {
                full_circle(o, x, y, rp, ccw, Some(first + dz * n as f64), f);
            }
            o.arc(ccw, x, y, None, -rp / 2.0, 0.0, f);
        }
    }
    Ok(())
}

/// The holes of a drilling template, drilled or milled with a helix.
fn holes(
    o: &mut Out,
    warn: &mut Vec<String>,
    c: &Common,
    pts: &[(f64, f64)],
    mode: Drill,
    hole_dia: f64,
    finish: HoleFinish,
) -> Result<(), String> {
    match mode {
        Drill::Helix => {}
        Drill::Thread => return thread_holes(o, warn, c, pts, hole_dia),
        Drill::Chamfer => return bevel_holes(o, c, pts, hole_dia),
        Drill::Simple | Drill::Peck => {
            drill(o, c, pts, mode == Drill::Peck);
            return Ok(());
        }
    }
    // helix: the tool center turns on rh around each hole
    let rh = hole_dia / 2.0 - c.tool_dia / 2.0;
    if rh <= 1e-6 {
        return Err(t!(
            "hélice : le Ø du trou ({}) doit être plus grand que l'outil (Ø {})",
            "helix: the hole Ø ({}) must be larger than the tool (Ø {})",
            o.num(hole_dia),
            o.num(c.tool_dia)
        ));
    }
    // finishing pass: the helix leaves the stock, one turn at rf finishes the Ø
    let rf = rh;
    let rh = if finish.on {
        if finish.stock < 0.0 || rh - finish.stock <= 1e-6 {
            return Err(t!(
                "passe de finition : la surépaisseur doit être entre 0 et {}",
                "finishing pass: the stock must be between 0 and {}",
                o.num(rh)
            ));
        }
        pos(finish.feed, tr("l'avance de finition"))?;
        rh - finish.stock
    } else {
        rh
    };
    // pitch = depth per turn (#70); over a 3° slope the tool may rub with its heel
    pos(c.hole_pitch, tr("la profondeur par tour"))?;
    let pitch = c.hole_pitch;
    let max = TAU * rh * 3f64.to_radians().tan();
    if c.helix_warn && pitch > max + 1e-9 {
        warn.push(t!(
            "hélice à {:.2}° (plus de 3°) : l'outil risque de talonner, profondeur par tour conseillée {} {} au plus",
            "helix at {:.2}° (over 3°): the tool may rub with its heel, advised depth per turn {} {} at most",
            (pitch / (TAU * rh)).atan().to_degrees(),
            o.num(max),
            if c.inch { "po" } else { "mm" }
        ));
    }
    let deep = c.depth - c.from;
    let turns = ((deep / pitch) - 1e-9).ceil().max(1.0) as usize;
    for &(x, y) in pts {
        o.g0(None, None, Some(c.safe_z));
        o.g0(Some(x + rh), Some(y), None);
        o.g0(None, None, Some(clearance(c) - c.from));
        o.g1(None, None, Some(-c.from), c.plunge);
        for k in 1..=turns {
            full_circle(
                o,
                x,
                y,
                rh,
                c.climb,
                Some(-c.from - deep * k as f64 / turns as f64),
                c.feed,
            );
        }
        // one full turn at the bottom finishes the hole, then back to its center
        full_circle(o, x, y, rh, c.climb, None, c.feed);
        if finish.on {
            // tangent lead-in / lead-out: half turns of a circle tangent inside the
            // helix turn (at X+rh) and inside the wall (at X-rf)
            let (lc, lr) = (x - (rf - rh) / 2.0, (rf + rh) / 2.0);
            o.arc(c.climb, x - rf, y, None, lc - (x + rh), 0.0, finish.feed);
            o.arc(c.climb, x - rf, y, None, rf, 0.0, finish.feed);
            o.arc(c.climb, x + rh, y, None, lr, 0.0, finish.feed);
        }
        o.g1(Some(x), Some(y), None, c.feed);
    }
    Ok(())
}

/// Drilling expanded into G0/G1 (no G81/G83); peck with full retract.
fn drill(o: &mut Out, c: &Common, pts: &[(f64, f64)], peck: bool) {
    let rp = clearance(c) - c.from;
    let pecks = if peck {
        let down = z_levels(c.depth - c.from, c.step_z).into_iter();
        down.map(|z| z - c.from).collect()
    } else {
        vec![-c.depth]
    };
    for &(x, y) in pts {
        o.g0(None, None, Some(c.safe_z));
        o.g0(Some(x), Some(y), None);
        o.g0(None, None, Some(rp));
        let mut done = -c.from;
        for &z in &pecks {
            if done < -c.from {
                o.g0(None, None, Some(done + clearance(c)));
            }
            o.g1(None, None, Some(z), c.plunge);
            o.g0(None, None, Some(rp));
            done = z;
        }
    }
    // the final retract to the safe Z is written by generate()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gcode;

    fn common() -> Common {
        Common {
            tool_dia: 6.0,
            depth: 3.0,
            step_z: 1.0,
            safe_z: 5.0,
            ..Common::default()
        }
    }

    fn clean(g: &Generated) -> Vec<String> {
        g.lines.iter().map(|l| gcode::clean_line(l)).collect()
    }

    /// Extent of the feed moves (mm) at the given z level.
    fn feed_box(g: &Generated, z: f64) -> ([f64; 2], [f64; 2]) {
        let an = gcode::analyze(&clean(g), 3000.0);
        let mut mn = [f64::MAX; 2];
        let mut mx = [f64::MIN; 2];
        for s in an.segs.iter().filter(|s| {
            !s.rapid && (s.a[2] as f64 - z).abs() < 1e-4 && (s.b[2] as f64 - z).abs() < 1e-4
        }) {
            for p in [s.a, s.b] {
                for k in 0..2 {
                    mn[k] = mn[k].min(p[k] as f64);
                    mx[k] = mx[k].max(p[k] as f64);
                }
            }
        }
        (mn, mx)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 2e-3
    }

    fn engrave(anchor: Anchor, text: &str, serial: bool, angle: f64) -> Template {
        Template::Engrave {
            anchor,
            x: 10.0,
            y: 20.0,
            text: text.into(),
            serial,
            digits: 4,
            height: 5.0,
            angle,
        }
    }

    /// GRAVURE (#26): header as usual, G0 X Y of the start, then the Haas G47 line.
    #[test]
    fn gravure_generee() {
        let c = Common {
            feed: 300.0,
            plunge: 100.0,
            depth: 0.2,
            ..common()
        };
        let g = generate(&engrave(Anchor::LowerLeft, "Hello", false, 0.0), &c).unwrap();
        let i = g
            .lines
            .iter()
            .position(|l| l.starts_with("G47"))
            .expect("G47 line");
        assert_eq!(
            g.lines[i],
            "G47 P0 (Hello) X10 Y20 I0 J5 R5 Z-0.2 F300 E100"
        );
        assert!(
            g.lines[..i].iter().any(|l| l == "G0 X10 Y20"),
            "{:?}",
            g.lines
        );
        let g = generate(&engrave(Anchor::LowerLeft, "", true, 0.0), &c).unwrap();
        assert!(
            g.lines
                .iter()
                .any(|l| l.starts_with("G47 P1 (####) X10 Y20")),
            "{:?}",
            g.lines
        );
        // the preview draws the strokes, at R and Z
        let an = gcode::analyze(&clean(&g), 3000.0);
        assert!(an
            .segs
            .iter()
            .any(|s| !s.rapid && close(s.a[2] as f64, -0.2) && close(s.b[2] as f64, -0.2)));
    }

    /// The reference point is a point of the text frame; the frame turns around it.
    #[test]
    fn gravure_reference() {
        let w = crate::engrave::width("AB", 5.0);
        assert_eq!(
            engrave_start(Anchor::LowerLeft, 10.0, 20.0, w, 5.0, 0.0),
            (10.0, 20.0)
        );
        let (x, y) = engrave_start(Anchor::Center, 10.0, 20.0, w, 5.0, 0.0);
        assert!(close(x, 10.0 - w / 2.0) && close(y, 17.5));
        // 90°: the text goes up; the center stays at (10, 20)
        let (x, y) = engrave_start(Anchor::Center, 10.0, 20.0, w, 5.0, 90.0);
        assert!(close(x, 12.5) && close(y, 20.0 - w / 2.0), "{x} {y}");
        // P1: frame of `digits` digits
        let c = common();
        let g = generate(
            &Template::Engrave {
                anchor: Anchor::Right,
                x: 0.0,
                y: 0.0,
                text: String::new(),
                serial: true,
                digits: 3,
                height: 21.0,
                angle: 0.0,
            },
            &c,
        )
        .unwrap();
        assert!(
            g.lines
                .iter()
                .any(|l| l.starts_with("G47 P1 (###) X-60 Y-10.5 ")),
            "{:?}",
            g.lines
        );
    }

    #[test]
    fn gravure_erreurs() {
        let c = common();
        for t in [
            engrave(Anchor::LowerLeft, "", false, 0.0),
            engrave(Anchor::LowerLeft, "Été", false, 0.0),
            engrave(Anchor::LowerLeft, "a(b)", false, 0.0),
            Template::Engrave {
                anchor: Anchor::LowerLeft,
                x: 0.0,
                y: 0.0,
                text: "A".into(),
                serial: false,
                digits: 4,
                height: 0.0,
                angle: 0.0,
            },
            Template::Engrave {
                anchor: Anchor::LowerLeft,
                x: 0.0,
                y: 0.0,
                text: String::new(),
                serial: true,
                digits: 0,
                height: 5.0,
                angle: 0.0,
            },
        ] {
            assert!(generate(&t, &c).is_err(), "{t:?}");
        }
    }

    #[test]
    fn gravure_pouces() {
        let t = engrave(Anchor::LowerLeft, "A", false, 30.0).scaled(1.0 / 25.4);
        let Template::Engrave {
            x,
            y,
            height,
            angle,
            ..
        } = t
        else {
            panic!()
        };
        assert!(
            close(x, 10.0 / 25.4)
                && close(y, 20.0 / 25.4)
                && close(height, 5.0 / 25.4)
                && angle == 30.0
        );
    }

    #[test]
    fn niveaux_z() {
        assert_eq!(z_levels(2.0, 2.0), vec![-2.0]);
        assert_eq!(z_levels(1.0, 3.0), vec![-1.0]);
        let v = z_levels(5.0, 2.0);
        assert_eq!(v.len(), 3);
        assert!(close(v[0], -5.0 / 3.0) && close(v[2], -5.0));
        assert!(z_levels(0.0, 1.0).is_empty());
    }

    #[test]
    fn tous_les_gabarits_sont_acceptes_par_grbl() {
        assert!(Template::defaults()
            .iter()
            .any(|t| matches!(t, Template::Import { .. })));
        for t in Template::defaults() {
            let g = generate_with(&t, &common(), Some(&square_hole()))
                .unwrap_or_else(|e| panic!("{} : {e}", t.name()));
            let txt = g.text();
            for w in ["T1 M6", "S12000 M3", "G90 G94 G17 G21", "G54"] {
                assert!(g.lines.iter().any(|l| l == w), "{} : manque {w}", t.name());
            }
            assert_eq!(
                g.lines[g.lines.len() - 2..],
                ["M5".to_string(), "M30".to_string()],
                "{}",
                t.name()
            );
            for bad in ["G41", "G42", "G81", "G83", "G43 "] {
                assert!(!txt.contains(bad), "{} contient {bad}", t.name());
            }
            let issues = gcode::check(&g.lines);
            assert!(
                issues.iter().all(|i| i.level == gcode::Level::Info),
                "{} : {:?}",
                t.name(),
                issues
            );
            let an = gcode::analyze(&clean(&g), 3000.0);
            // chamfer 0.5 wide at 45°, the tip 0.5 below it
            let low = if t.chamfers() { -1.0 } else { -3.0 };
            assert!(close(an.min[2], low), "{} : Z min {}", t.name(), an.min[2]);
            assert!(close(an.max[2], 5.0), "{} : Z max {}", t.name(), an.max[2]);
        }
    }

    /// #24: Z up to the top of the machine (G53) first, then X Y at that height, then
    /// down to the safe Z; at the end back to the top before M5 / M30.
    #[test]
    fn z_haut_machine_avant_xy() {
        let c = Common {
            z_top: Some(-1.0),
            ..common()
        };
        for t in Template::defaults() {
            let g = generate_with(&t, &c, Some(&square_hole())).unwrap();
            let l = &g.lines;
            let n = t.name();
            let top = l
                .iter()
                .position(|x| x == "G53 G0 Z-1")
                .unwrap_or_else(|| panic!("{n} : pas de G53 G0 Z-1 au début {l:?}"));
            let spindle = l.iter().position(|x| x == "S12000 M3").unwrap();
            assert!(spindle < top, "{n} : broche puis Z haut");
            let first = &l[top + 1];
            assert!(
                first.starts_with("G0")
                    && (first.contains('X') || first.contains('Y'))
                    && !first.contains('Z'),
                "{n} : X Y d'abord, en haut : {first}"
            );
            assert_eq!(l[top + 2], "G0 Z5", "{n} : puis descente au Z sécuritaire");
            assert_eq!(
                l[l.len() - 4..],
                ["G0 Z5", "G53 G0 Z-1", "M5", "M30"].map(String::from),
                "{n} : fin en haut"
            );
            // nothing moves in X Y before the tool is at the top
            assert!(
                !l[..top]
                    .iter()
                    .any(|x| gcode::clean_line(x).contains(['X', 'Y'])),
                "{n}"
            );
        }
    }

    /// No homing ($22 = 0): machine coordinates mean nothing, the safe Z stays,
    /// with a warning.
    #[test]
    fn sans_homing_pas_de_g53() {
        let c = Common {
            z_top: None,
            ..common()
        };
        let t = Template::defaults().remove(0);
        let g = generate(&t, &c).unwrap();
        assert!(!g.lines.iter().any(|x| x.contains("G53")), "{:?}", g.lines);
        assert!(
            g.warnings.iter().any(|w| w.contains("homing")),
            "{:?}",
            g.warnings
        );
        let spindle = g.lines.iter().position(|x| x == "S12000 M3").unwrap();
        assert_eq!(g.lines[spindle + 1], "G0 Z5");
    }

    #[test]
    fn poche_rectangulaire_compensee() {
        let t = Template::RectPocket {
            anchor: Anchor::LowerLeft,
            x: 10.0,
            y: 10.0,
            len: 50.0,
            wid: 30.0,
            corner_r: 5.0,
            stepover: 50.0,
        };
        let g = generate(&t, &common()).unwrap();
        let (mn, mx) = feed_box(&g, -3.0);
        assert!(close(mn[0], 13.0) && close(mx[0], 57.0), "{mn:?} {mx:?}");
        assert!(close(mn[1], 13.0) && close(mx[1], 37.0), "{mn:?} {mx:?}");
        // climb = counterclockwise in a pocket
        assert!(
            g.lines.iter().any(|l| l.starts_with("G3"))
                && !g.lines.iter().any(|l| l.starts_with("G2 "))
        );
        let c = Common {
            climb: false,
            ..common()
        };
        let g = generate(&t, &c).unwrap();
        assert!(
            g.lines.iter().any(|l| l.starts_with("G2"))
                && !g.lines.iter().any(|l| l.starts_with("G3"))
        );
        // centered: same pocket around (35, 25)
        let t2 = Template::RectPocket {
            anchor: Anchor::Center,
            x: 35.0,
            y: 25.0,
            len: 50.0,
            wid: 30.0,
            corner_r: 5.0,
            stepover: 50.0,
        };
        let (mn2, mx2) = feed_box(&generate(&t2, &common()).unwrap(), -3.0);
        assert!(close(mn2[0], mn[0]) && close(mx2[1], mx[1]));
    }

    #[test]
    fn poche_trop_petite_ou_coin_trop_petit() {
        let t = Template::RectPocket {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 5.0,
            wid: 20.0,
            corner_r: 0.0,
            stepover: 50.0,
        };
        assert!(generate(&t, &common())
            .unwrap_err()
            .contains("outil trop gros"));
        let t = Template::RectPocket {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 40.0,
            wid: 20.0,
            corner_r: 1.0,
            stepover: 50.0,
        };
        let g = generate(&t, &common()).unwrap();
        assert!(g.warnings.iter().any(|w| w.contains("rayon de coin")));
        let t = Template::CircPocket {
            x: 0.0,
            y: 0.0,
            dia: 6.0,
            helix: true,
            stepover: 50.0,
        };
        assert!(generate(&t, &common()).is_err());
        let bad = Common {
            depth: 0.0,
            ..common()
        };
        assert!(generate(&Template::defaults()[0], &bad).is_err());
    }

    #[test]
    fn contours_rectangle() {
        let t = |side| Template::RectContour {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 80.0,
            wid: 50.0,
            corner_r: 0.0,
            side,
        };
        let g = generate(&t(Side::Outside), &common()).unwrap();
        let (mn, mx) = feed_box(&g, -3.0);
        assert!(
            close(mn[0], -3.0) && close(mx[0], 83.0) && close(mx[1], 53.0),
            "{mn:?} {mx:?}"
        );
        assert!(close(mn[1], -6.0), "entrée par l'extérieur : {mn:?}");
        // outside climb = clockwise, sharp corners → arcs of tool radius
        assert!(g
            .lines
            .iter()
            .any(|l| l.starts_with("G2") && l.contains("I0 J3")));
        let g = generate(&t(Side::Inside), &common()).unwrap();
        let (mn, mx) = feed_box(&g, -3.0);
        assert!(
            close(mn[0], 3.0) && close(mx[0], 77.0) && close(mn[1], 3.0) && close(mx[1], 47.0),
            "{mn:?} {mx:?}"
        );
        // sharp inside corners: the only arcs are the lead-in / lead-out (#55), at the
        // middle of the bottom side, on the scrap side
        for m in moves(&g).iter().filter(|m| m.g >= 2) {
            assert!(
                (m.a[0] - 40.0).abs() <= 3.0 + 1e-6 && m.a[1] >= 3.0 - 1e-6 && m.a[1] <= 6.0 + 1e-6,
                "{m:?}"
            );
        }
        let g = generate(
            &t(Side::Inside),
            &Common {
                lead: false,
                ..common()
            },
        )
        .unwrap();
        assert!(
            !g.lines
                .iter()
                .any(|l| l.starts_with("G2") || l.starts_with("G3")),
            "lead OFF, sharp corners: no arc"
        );
    }

    /// #55: RECT / CIRC CONTOUR enter and leave on quarter arcs tangent to the contour,
    /// on the scrap side, of the radius set (0 = tool radius); OFF: plunge on the contour.
    #[test]
    fn contours_plasma() {
        let c = Common {
            tool: 0,
            tool_dia: 1.5,
            plasma: Some(Plasma {
                feed: 2500.0,
                rpm: 1000.0,
                pierce_h: 3.8,
                pierce_s: 0.5,
                cut_h: 1.5,
            }),
            ..common()
        };
        for t in Template::defaults() {
            if matches!(t, Template::Import { .. }) {
                continue; // needs a drawing: import_plasma
            }
            let r = generate(&t, &c);
            assert_eq!(r.is_ok(), t.for_plasma(), "{t:?}");
            let Ok(g) = r else { continue };
            let l = clean(&g);
            // torch: once, at the pierce height, off before Z goes up; no tool change
            let on: Vec<usize> = (0..l.len()).filter(|i| l[*i].contains("M3")).collect();
            assert_eq!(on.len(), 2, "M3 and M30: {l:?}");
            let i = on[0];
            assert_eq!(
                l[i - 1..i + 3],
                ["Z3.8", "S1000M3", "G4P0.5", "G1Z1.5F2500"],
                "{l:?}"
            );
            let off = l.iter().position(|x| x == "M5").unwrap();
            assert!(l[i + 3..off].iter().all(|x| !x.contains('Z')), "{l:?}");
            assert_eq!(l[off + 1], "G0Z5");
            assert!(!l.iter().any(|x| x.contains("M6")));
            // no lead-out by default: off where the contour closes. Else its length, a
            // quarter of the arc (R 4.5) at most
            for (len, want) in [
                (0.0, 0.0),
                (1.0, 1.0),
                (50.0, 4.5 * std::f64::consts::FRAC_PI_2),
            ] {
                let c = Common {
                    lead_out: len,
                    ..c.clone()
                };
                let mv = moves(&generate(&t, &c).unwrap());
                let cut: Vec<&Mv> = mv.iter().filter(|m| m.g > 0 && m.a[2] == 1.5).collect();
                let (start, last) = (cut[0].b, cut[cut.len() - 1].b);
                let chord = (last[0] - start[0]).hypot(last[1] - start[1]);
                let arc = 9.0 * (chord / 9.0).asin();
                assert!((arc - want).abs() < 5e-3, "{t:?} {len}: {arc}");
            }
        }
    }

    #[test]
    fn contours_arcs_entree_sortie() {
        let rect = Template::RectContour {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 80.0,
            wid: 50.0,
            corner_r: 0.0,
            side: Side::Outside,
        };
        let circ = Template::CircContour {
            x: 0.0,
            y: 0.0,
            dia: 40.0,
            side: Side::Outside,
        };
        for (t, s, out) in [
            (&rect, (40.0, -3.0), (0.0, -1.0)),
            (&circ, (23.0, 0.0), (1.0, 0.0)),
        ] {
            for (lr, rho) in [(0.0, 3.0), (5.0, 5.0)] {
                let g = generate(
                    t,
                    &Common {
                        lead_r: lr,
                        ..common()
                    },
                )
                .unwrap();
                let mv = moves(&g);
                let p = mv
                    .iter()
                    .position(|m| {
                        m.g == 1 && m.a[0] == m.b[0] && m.a[1] == m.b[1] && m.b[2] < m.a[2]
                    })
                    .unwrap();
                let lin = mv[p + 1];
                assert!(lin.g >= 2, "a lead-in arc after the plunge: {lin:?}");
                assert!(
                    (lin.b[0] - s.0).hypot(lin.b[1] - s.1) < 1e-3,
                    "ends on the contour start {lin:?}"
                );
                // starts rho on the scrap side and rho before the start
                let d = (
                    (lin.a[0] - s.0) * out.0 + (lin.a[1] - s.1) * out.1,
                    (lin.a[0] - s.0).hypot(lin.a[1] - s.1),
                );
                assert!(
                    (d.0 - rho).abs() < 1e-3 && (d.1 - rho * 2f64.sqrt()).abs() < 1e-3,
                    "{lr}: {lin:?}"
                );
                let lout = mv.iter().skip(p + 2).find(|m| {
                    m.g >= 2
                        && (m.a[0] - s.0).hypot(m.a[1] - s.1) < 1e-3
                        && m.b[2] == m.a[2]
                        && (m.b[0] - s.0) * out.0 + (m.b[1] - s.1) * out.1 > rho - 1e-3
                });
                assert!(
                    lout.is_some(),
                    "a lead-out arc to the scrap side: {}",
                    g.text()
                );
            }
            let g = generate(
                t,
                &Common {
                    lead: false,
                    ..common()
                },
            )
            .unwrap();
            let mv = moves(&g);
            let p = mv
                .iter()
                .position(|m| m.g == 1 && m.a[0] == m.b[0] && m.a[1] == m.b[1] && m.b[2] < m.a[2])
                .unwrap();
            assert!(
                (mv[p].b[0] - s.0).hypot(mv[p].b[1] - s.1) < 1e-3,
                "OFF: plunge on the contour {:?}",
                mv[p]
            );
        }
        // INSIDE with no room for R 20 in a 30 wide pocket: reduced, with a note
        let t = Template::RectContour {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 80.0,
            wid: 30.0,
            corner_r: 0.0,
            side: Side::Inside,
        };
        let g = generate(
            &t,
            &Common {
                lead_r: 40.0,
                ..common()
            },
        )
        .unwrap();
        assert!(
            g.warnings.iter().any(|w| w.contains("arc d'entrée réduit")),
            "{:?}",
            g.warnings
        );
    }

    #[test]
    fn contours_cercle() {
        let t = |side| Template::CircContour {
            x: 10.0,
            y: 20.0,
            dia: 40.0,
            side,
        };
        let g = generate(&t(Side::Outside), &common()).unwrap();
        let (mn, mx) = feed_box(&g, -3.0);
        assert!(
            close(mx[1], 43.0) && close(mn[1], -3.0) && close(mn[0], -13.0),
            "{mn:?} {mx:?}"
        );
        assert!(close(mx[0], 36.0), "entrée à l'extérieur : {mx:?}");
        assert!(g.lines.iter().any(|l| l.starts_with("G2 X33 Y20 I-23 J0")));
        let g = generate(&t(Side::Inside), &common()).unwrap();
        let (mn, mx) = feed_box(&g, -3.0);
        assert!(
            close(mx[0], 27.0) && close(mn[0], -7.0) && close(mx[1], 37.0),
            "{mn:?} {mx:?}"
        );
        assert!(g.lines.iter().any(|l| l.starts_with("G3 X27 Y20 I-17 J0")));
    }

    #[test]
    fn poche_circulaire_en_helice() {
        let t = Template::CircPocket {
            x: 0.0,
            y: 0.0,
            dia: 30.0,
            helix: true,
            stepover: 50.0,
        };
        let g = generate(&t, &common()).unwrap();
        assert!(
            g.lines
                .iter()
                .any(|l| l.starts_with("G3") && l.contains(" Z-")),
            "hélice avec Z"
        );
        let (mn, mx) = feed_box(&g, -3.0);
        // the preview splits arcs into chords: slightly wider tolerance
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        assert!(
            near(mx[0], 12.0) && near(mn[0], -12.0) && near(mx[1], 12.0),
            "{mn:?} {mx:?}"
        );
        // the helix slope does not exceed the Z step-down
        let an = gcode::analyze(&clean(&g), 3000.0);
        assert!(an
            .segs
            .iter()
            .filter(|s| !s.rapid)
            .all(|s| (s.a[2] - s.b[2]).abs() <= 1.0 + 1e-4));
    }

    /// #27: the X Y entered is any of the 9 points of the rectangle.
    #[test]
    fn neuf_origines() {
        use Anchor::*;
        let o = |a| rect_origin(a, 100.0, 200.0, 80.0, 50.0);
        assert_eq!(o(LowerLeft), (100.0, 200.0));
        assert_eq!(o(Bottom), (60.0, 200.0));
        assert_eq!(o(LowerRight), (20.0, 200.0));
        assert_eq!(o(Left), (100.0, 175.0));
        assert_eq!(o(Center), (60.0, 175.0));
        assert_eq!(o(Right), (20.0, 175.0));
        assert_eq!(o(UpperLeft), (100.0, 150.0));
        assert_eq!(o(Top), (60.0, 150.0));
        assert_eq!(o(UpperRight), (20.0, 150.0));
        assert_eq!(Anchor::ALL.len(), 9);
        // the pocket really moves: upper right corner at (80, 50)
        let t = Template::RectPocket {
            anchor: UpperRight,
            x: 80.0,
            y: 50.0,
            len: 50.0,
            wid: 30.0,
            corner_r: 5.0,
            stepover: 50.0,
        };
        let (mn, mx) = feed_box(&generate(&t, &common()).unwrap(), -3.0);
        assert!(
            close(mn[0], 33.0) && close(mx[0], 77.0) && close(mn[1], 23.0) && close(mx[1], 47.0),
            "{mn:?} {mx:?}"
        );
    }

    /// #23: ON LINE, the tool center follows the drawn line (no radius offset).
    #[test]
    fn contour_sur_la_ligne() {
        let t = Template::RectContour {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 80.0,
            wid: 50.0,
            corner_r: 0.0,
            side: Side::OnLine,
        };
        let (mn, mx) = feed_box(&generate(&t, &common()).unwrap(), -3.0);
        assert!(
            close(mn[0], 0.0) && close(mx[0], 80.0) && close(mn[1], 0.0) && close(mx[1], 50.0),
            "{mn:?} {mx:?}"
        );
        let c = Template::CircContour {
            x: 0.0,
            y: 0.0,
            dia: 40.0,
            side: Side::OnLine,
        };
        let (mn, mx) = feed_box(&generate(&c, &common()).unwrap(), -3.0);
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        assert!(
            near(mx[0], 20.0) && near(mn[0], -20.0) && near(mx[1], 20.0),
            "{mn:?} {mx:?}"
        );
    }

    #[test]
    fn surfacage_couvre_la_zone() {
        let t = Template::Face {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 100.0,
            wid: 60.0,
            stepover: 70.0,
            pattern: FacePattern::ZigzagX,
        };
        let c = Common {
            depth: 0.5,
            step_z: 0.5,
            ..common()
        };
        let g = generate(&t, &c).unwrap();
        let (mn, mx) = feed_box(&g, -0.5);
        assert!(mn[0] <= -3.0 && mx[0] >= 103.0, "{mn:?} {mx:?}");
        assert!(mn[1] - 3.0 <= 0.0 && mx[1] + 3.0 >= 60.0, "{mn:?} {mx:?}");
        // gap between passes ≤ 70 % of the diameter
        let an = gcode::analyze(&clean(&g), 3000.0);
        let mut ys: Vec<f64> = an
            .segs
            .iter()
            .filter(|s| !s.rapid && s.a[1] == s.b[1] && s.a[0] != s.b[0])
            .map(|s| s.a[1] as f64)
            .collect();
        ys.sort_by(f64::total_cmp);
        ys.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        assert!(ys.windows(2).all(|w| w[1] - w[0] <= 4.2 + 1e-6), "{ys:?}");
    }

    /// Every point of the face is under the tool (radius r) at the final depth.
    fn face_covered(
        g: &Generated,
        z: f64,
        x0: f64,
        y0: f64,
        len: f64,
        wid: f64,
        r: f64,
    ) -> Result<(), String> {
        let an = gcode::analyze(&clean(g), 3000.0);
        let segs: Vec<_> = an
            .segs
            .iter()
            .filter(|s| {
                !s.rapid && (s.a[2] as f64 - z).abs() < 1e-4 && (s.b[2] as f64 - z).abs() < 1e-4
            })
            .collect();
        let dist = |px: f64, py: f64, a: [f64; 2], b: [f64; 2]| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 < 1e-12 {
                0.0
            } else {
                (((px - a[0]) * dx + (py - a[1]) * dy) / l2).clamp(0.0, 1.0)
            };
            ((px - a[0] - t * dx).powi(2) + (py - a[1] - t * dy).powi(2)).sqrt()
        };
        for i in 0..=40 {
            for j in 0..=40 {
                let (px, py) = (x0 + len * i as f64 / 40.0, y0 + wid * j as f64 / 40.0);
                let near = segs.iter().any(|s| {
                    dist(
                        px,
                        py,
                        [s.a[0] as f64, s.a[1] as f64],
                        [s.b[0] as f64, s.b[1] as f64],
                    ) <= r + 1e-6
                });
                if !near {
                    return Err(format!("({px:.2}, {py:.2}) not machined"));
                }
            }
        }
        Ok(())
    }

    /// #33: 4 facing toolpaths, all covering the whole face; 9 X Y references.
    #[test]
    fn surfacage_parcours() {
        let c = Common {
            depth: 0.5,
            step_z: 0.5,
            ..common()
        };
        for pat in [
            FacePattern::ZigzagX,
            FacePattern::ZigzagY,
            FacePattern::OneWayX,
            FacePattern::Spiral,
        ] {
            for (len, wid, ovl) in [(100.0, 60.0, 70.0), (37.0, 23.0, 85.0), (8.0, 50.0, 50.0)] {
                let t = Template::Face {
                    anchor: Anchor::LowerLeft,
                    x: 0.0,
                    y: 0.0,
                    len,
                    wid,
                    stepover: ovl,
                    pattern: pat,
                };
                let g = generate(&t, &c).unwrap();
                face_covered(&g, -0.5, 0.0, 0.0, len, wid, 3.0)
                    .unwrap_or_else(|e| panic!("{pat:?} {len}x{wid} {ovl}%: {e}"));
            }
        }
        let an = |t: &Template| gcode::analyze(&clean(&generate(t, &c).unwrap()), 3000.0);
        // one way: every feed move along X goes towards +X
        let ow = Template::Face {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 100.0,
            wid: 60.0,
            stepover: 70.0,
            pattern: FacePattern::OneWayX,
        };
        assert!(an(&ow)
            .segs
            .iter()
            .filter(|s| !s.rapid && s.a[1] == s.b[1] && s.a[0] != s.b[0])
            .all(|s| s.b[0] > s.a[0]));
        // zigzag Y: passes along Y
        let zy = Template::Face {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 100.0,
            wid: 60.0,
            stepover: 70.0,
            pattern: FacePattern::ZigzagY,
        };
        assert!(
            an(&zy)
                .segs
                .iter()
                .filter(|s| !s.rapid && s.a[0] == s.b[0] && s.a[1] != s.b[1])
                .count()
                > 10
        );
        // reference: the face centered on (0, 0)
        let ce = Template::Face {
            anchor: Anchor::Center,
            x: 0.0,
            y: 0.0,
            len: 100.0,
            wid: 60.0,
            stepover: 70.0,
            pattern: FacePattern::Spiral,
        };
        face_covered(
            &generate(&ce, &c).unwrap(),
            -0.5,
            -50.0,
            -30.0,
            100.0,
            60.0,
            3.0,
        )
        .unwrap();
    }

    #[test]
    fn rainure_en_zigzag() {
        let t = Template::Slot {
            ax: 0.0,
            ay: 0.0,
            bx: 50.0,
            by: 10.0,
            wid: 0.0,
        };
        let g = generate(&t, &common()).unwrap();
        let ends: Vec<&String> = g
            .lines
            .iter()
            .filter(|l| l.contains("X50 Y10") || l.contains("X0 Y0"))
            .collect();
        assert!(ends.len() >= 3, "{ends:?}");
        assert!(generate(
            &Template::Slot {
                ax: 1.0,
                ay: 1.0,
                bx: 1.0,
                by: 1.0,
                wid: 0.0,
            },
            &common()
        )
        .is_err());
    }

    #[test]
    fn percages() {
        let plunges = |g: &Generated| {
            g.lines
                .iter()
                .filter(|l| l.starts_with("G1 Z-") || (l.starts_with("Z-") && l.contains('F')))
                .count()
        };
        let t = Template::DrillGrid {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            nx: 3,
            ny: 2,
            dx: 10.0,
            dy: 20.0,
            mode: Drill::Simple,
            hole_dia: 10.0,
            finish: HoleFinish::default(),
        };
        let g = generate(&t, &common()).unwrap();
        assert_eq!(g.lines.iter().filter(|l| l.contains("Z-3")).count(), 6);
        let an = gcode::analyze(&clean(&g), 3000.0);
        assert!(close(an.max[0], 20.0) && close(an.max[1], 20.0));
        let t = Template::DrillGrid {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            nx: 3,
            ny: 2,
            dx: 10.0,
            dy: 20.0,
            mode: Drill::Peck,
            hole_dia: 10.0,
            finish: HoleFinish::default(),
        };
        let g = generate(&t, &common()).unwrap();
        assert_eq!(plunges(&g), 18, "{}", g.text());
        assert_eq!(g.lines.iter().filter(|l| l.contains("Z-3")).count(), 6);
        let t = Template::BoltCircle {
            x: 0.0,
            y: 0.0,
            dia: 20.0,
            n: 4,
            start_deg: 0.0,
            mode: Drill::Simple,
            hole_dia: 10.0,
            finish: HoleFinish::default(),
        };
        let g = generate(&t, &common()).unwrap();
        for p in ["X10 Y0", "X0 Y10", "X-10 Y0", "X0 Y-10"] {
            assert!(
                g.lines.iter().any(|l| l.contains(p)),
                "manque {p}\n{}",
                g.text()
            );
        }
    }

    /// #71: the grid placed by a reference point like RECT, on the box of the hole
    /// centers; LOWER LEFT = the first hole, as before.
    #[test]
    fn grille_point_de_reference() {
        let grid = |anchor| Template::DrillGrid {
            anchor,
            x: 0.0,
            y: 0.0,
            nx: 3,
            ny: 2,
            dx: 10.0,
            dy: 20.0,
            mode: Drill::Simple,
            hole_dia: 10.0,
            finish: HoleFinish::default(),
        };
        let bounds = |a| {
            let g = generate(&grid(a), &common()).unwrap();
            let an = gcode::analyze(&clean(&g), 3000.0);
            (an.min[0], an.min[1], an.max[0], an.max[1])
        };
        let near = |(a, b, c, d): (f64, f64, f64, f64), e: [f64; 4]| {
            [a, b, c, d]
                .iter()
                .zip(e)
                .all(|(v, w)| (v - w).abs() < 1e-3)
        };
        assert!(near(bounds(Anchor::LowerLeft), [0.0, 0.0, 20.0, 20.0]));
        assert!(near(bounds(Anchor::Center), [-10.0, -10.0, 10.0, 10.0]));
        assert!(near(bounds(Anchor::UpperRight), [-20.0, -20.0, 0.0, 0.0]));
        assert!(near(bounds(Anchor::Top), [-10.0, -20.0, 10.0, 0.0]));
    }

    /// #25: HELIX mills each hole of Ø hole_dia (larger than the tool) with a helix.
    #[test]
    fn percage_en_helice() {
        let t = Template::DrillGrid {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            nx: 2,
            ny: 1,
            dx: 30.0,
            dy: 0.0,
            mode: Drill::Helix,
            hole_dia: 12.0,
            finish: HoleFinish::default(),
        };
        let g = generate(&t, &common()).unwrap();
        // tool Ø6 in a Ø12 hole: the tool center turns on a radius 3 around each hole
        // (the preview splits arcs into chords: tolerance for the small radius)
        let (mn, mx) = feed_box(&g, -3.0);
        let near = |a: f64, b: f64| (a - b).abs() < 0.02;
        assert!(
            near(mn[0], -3.0) && near(mx[0], 33.0) && near(mn[1], -3.0) && near(mx[1], 3.0),
            "{mn:?} {mx:?}"
        );
        assert!(
            g.lines
                .iter()
                .any(|l| l.starts_with("G2") || l.starts_with("G3")),
            "milled with arcs"
        );
        // the helix never goes down more than the Z step-down at once
        let an = gcode::analyze(&clean(&g), 3000.0);
        assert!(an
            .segs
            .iter()
            .filter(|s| !s.rapid)
            .all(|s| (s.a[2] - s.b[2]).abs() <= 1.0 + 1e-4));
        assert!(close(an.min[2], -3.0));
        // hole not larger than the tool: refused with the reason
        let small = Template::BoltCircle {
            x: 0.0,
            y: 0.0,
            dia: 40.0,
            n: 3,
            start_deg: 0.0,
            mode: Drill::Helix,
            hole_dia: 6.0,
            finish: HoleFinish::default(),
        };
        assert!(generate(&small, &common()).is_err_and(|e| e.contains("6")));
    }

    /// #68: the helix of a HELIX hole goes at the cutting feed; the plunge feed
    /// stays for the straight Z plunges only.
    #[test]
    fn helice_trou_avance_de_coupe() {
        let t = Template::DrillGrid {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            nx: 1,
            ny: 1,
            dx: 0.0,
            dy: 0.0,
            mode: Drill::Helix,
            hole_dia: 12.0,
            finish: HoleFinish::default(),
        };
        let c = common();
        let g = generate(&t, &c).unwrap();
        let an = gcode::analyze(&clean(&g), 3000.0);
        let cut: Vec<_> = an.segs.iter().filter(|s| !s.rapid).collect();
        let xy = |s: &gcode::Seg| (s.a[0] - s.b[0]).abs() + (s.a[1] - s.b[1]).abs() > 1e-4;
        let down = |s: &gcode::Seg| s.b[2] < s.a[2] - 1e-4;
        assert!(cut.iter().any(|s| xy(s) && down(s)), "a helix");
        for s in &cut {
            let f = if xy(s) { c.feed } else { c.plunge };
            assert!(
                (s.feed as f64 - f).abs() < 1e-3,
                "line {}: F{}",
                s.line,
                s.feed
            );
        }
    }

    /// #70: the depth per turn sets the helix pitch of a HELIX hole; over a 3° slope a
    /// warning (not a refusal), unless turned off in the settings.
    #[test]
    fn helice_trou_profondeur_par_tour() {
        let t = Template::DrillGrid {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            nx: 1,
            ny: 1,
            dx: 0.0,
            dy: 0.0,
            mode: Drill::Helix,
            hole_dia: 12.0,
            finish: HoleFinish::default(),
        };
        let downs = |g: &Generated| {
            g.lines
                .iter()
                .filter(|l| l.starts_with("G3") && l.contains(" Z"))
                .cloned()
                .collect::<Vec<_>>()
        };
        let slope = |g: &Generated| g.warnings.iter().any(|w| w.contains("talonner"));
        // 0.5 per turn: 6 turns down to Z-3, below 3° on a radius 3 (max 0.988)
        let c = Common {
            hole_pitch: 0.5,
            ..common()
        };
        let g = generate(&t, &c).unwrap();
        let d = downs(&g);
        assert_eq!(d.len(), 6, "{}", g.text());
        assert!(d[0].contains("Z-0.5") && d[5].contains("Z-3"), "{d:?}");
        assert!(!slope(&g), "{:?}", g.warnings);
        // 1.5 per turn, more than the Z step-down: 2 turns, steeper than 3°: warned
        let c = Common {
            hole_pitch: 1.5,
            ..common()
        };
        let g = generate(&t, &c).unwrap();
        assert_eq!(downs(&g).len(), 2, "{}", g.text());
        assert!(slope(&g), "{:?}", g.warnings);
        assert!(
            g.lines.iter().any(|l| l.contains("talonner")),
            "in the header"
        );
        // warning turned off in the settings
        let g = generate(
            &t,
            &Common {
                helix_warn: false,
                ..c.clone()
            },
        )
        .unwrap();
        assert!(!slope(&g), "{:?}", g.warnings);
        // 0 per turn: refused
        assert!(generate(
            &t,
            &Common {
                hole_pitch: 0.0,
                ..common()
            }
        )
        .is_err());
        // SIMPLE / PECK don't use it
        let mut simple = t.clone();
        if let Template::DrillGrid { mode, .. } = &mut simple {
            *mode = Drill::Simple;
        }
        assert!(generate(
            &simple,
            &Common {
                hole_pitch: 0.0,
                ..common()
            }
        )
        .is_ok());
    }

    /// #70: default values: the default depth per turn gives the same helix as the
    /// former automatic pitch (5 turns of 0.6 to Z-3 on the default Ø10 hole).
    #[test]
    fn helice_trou_profondeur_par_tour_defaut() {
        let mut t = Template::defaults()
            .into_iter()
            .find(|t| matches!(t, Template::DrillGrid { .. }))
            .unwrap();
        if let Template::DrillGrid { mode, .. } = &mut t {
            *mode = Drill::Helix;
        }
        let g = generate(&t, &Common::default()).unwrap();
        let first = g
            .lines
            .iter()
            .position(|l| l.starts_with("G3") && l.contains(" Z"))
            .unwrap();
        let z: Vec<_> = g.lines[first..first + 5]
            .iter()
            .map(|l| l.split(' ').find(|w| w.starts_with('Z')).unwrap())
            .collect();
        assert_eq!(z, ["Z-0.6", "Z-1.2", "Z-1.8", "Z-2.4", "Z-3"]);
        assert!(!g.warnings.iter().any(|w| w.contains("talonner")));
    }

    /// #67: HELIX hole with a finishing pass: the helix leaves `stock` on the radius,
    /// then one full turn at the final Ø, at the bottom, at the finishing feed.
    #[test]
    fn helice_trou_passe_de_finition() {
        let hole = |finish| Template::DrillGrid {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            nx: 1,
            ny: 1,
            dx: 0.0,
            dy: 0.0,
            mode: Drill::Helix,
            hole_dia: 12.0,
            finish,
        };
        let c = common();
        let f = HoleFinish {
            on: true,
            stock: 0.5,
            feed: 300.0,
        };
        let g = generate(&hole(f), &c).unwrap();
        let an = gcode::analyze(&clean(&g), 3000.0);
        let r = |p: [f32; 3]| (p[0] as f64).hypot(p[1] as f64);
        // the helix turns on 3 - 0.5 = 2.5 at the cutting feed
        let helix: Vec<_> = an
            .segs
            .iter()
            .filter(|s| !s.rapid && s.b[2] < s.a[2] - 1e-4 && s.a[0] != s.b[0])
            .collect();
        assert!(!helix.is_empty());
        assert!(helix
            .iter()
            .all(|s| (r(s.b) - 2.5).abs() < 0.02 && (s.feed as f64 - c.feed).abs() < 1e-3));
        // the finishing turn: radius 3 at Z-3, finishing feed, same direction
        let fin: Vec<_> = an
            .segs
            .iter()
            .filter(|s| !s.rapid && (s.feed as f64 - 300.0).abs() < 1e-3)
            .collect();
        assert!(fin
            .iter()
            .any(|s| (r(s.b) - 3.0).abs() < 0.02 && close(s.b[2] as f64, -3.0)));
        assert!(fin.iter().all(|s| close(s.b[2] as f64, -3.0)));
        let (mn, mx) = feed_box(&g, -3.0);
        assert!(
            (mn[0] + 3.0).abs() < 0.02 && (mx[0] - 3.0).abs() < 0.02,
            "{mn:?} {mx:?}"
        );
        let arcs = |g: &Generated| g.lines.iter().filter(|l| l.starts_with("G3")).count();
        assert_eq!(
            arcs(&g),
            arcs(&generate(&hole(HoleFinish::default()), &c).unwrap()) + 3
        );
        // tangent lead-in / lead-out: a half turn of radius (2.5 + 3) / 2 centered on
        // X-0.25 from the helix radius to the wall, the full turn, the other half back
        let i = g.lines.iter().position(|l| l.contains("F300")).unwrap();
        assert_eq!(
            g.lines[i..i + 3],
            [
                "G3 X-3 Y0 I-2.75 J0 F300",
                "G3 X-3 Y0 I3 J0",
                "G3 X2.5 Y0 I2.75 J0"
            ]
        );
        assert!(g.lines[i - 1].starts_with("G3 X2.5 Y0 I-2.5 J0"));
        // CONVENTIONAL: the same arcs, all clockwise
        let cv = Common {
            climb: false,
            ..c.clone()
        };
        let gv = generate(&hole(f), &cv).unwrap();
        let k = gv.lines.iter().position(|l| l.contains("F300")).unwrap();
        assert!(gv.lines[k - 1].starts_with("G2 X2.5 Y0 I-2.5 J0"));
        assert_eq!(
            gv.lines[k..k + 3],
            [
                "G2 X-3 Y0 I-2.75 J0 F300",
                "G2 X-3 Y0 I3 J0",
                "G2 X2.5 Y0 I2.75 J0"
            ]
        );
        // the moves from the last helix turn to the end of the lead-out, as chords
        let segs: Vec<_> = an
            .segs
            .iter()
            .filter(|s| !s.rapid && close(s.b[2] as f64, -3.0) && close(s.a[2] as f64, -3.0))
            .filter(|s| (s.a[0] - s.b[0]).abs() + (s.a[1] - s.b[1]).abs() > 1e-6)
            .collect();
        let last = segs
            .iter()
            .rposition(|s| (s.feed as f64 - 300.0).abs() < 1e-3)
            .unwrap();
        let path = &segs[..=last];
        assert!(
            path.iter().all(|s| r(s.b) <= 3.0 + 1e-4),
            "inside the final Ø"
        );
        assert!(close(path[last].b[0] as f64, 2.5) && close(path[last].b[1] as f64, 0.0));
        for w in path.windows(2) {
            // joined, same turning sense (CCW for CLIMB), no corner (chords only)
            let d = |s: &gcode::Seg| {
                let (x, y) = ((s.b[0] - s.a[0]) as f64, (s.b[1] - s.a[1]) as f64);
                let l = x.hypot(y);
                (x / l, y / l)
            };
            let (a, b) = (d(w[0]), d(w[1]));
            assert!(close(w[0].b[0] as f64, w[1].a[0] as f64));
            assert!(close(w[0].b[1] as f64, w[1].a[1] as f64));
            let cross = a.0 * b.1 - a.1 * b.0;
            let dot = a.0 * b.0 + a.1 * b.1;
            assert!(
                cross > -1e-6 && dot > 15f64.to_radians().cos(),
                "corner at line {}",
                w[1].line
            );
        }
        // stock larger than the room around the tool: refused
        let big = HoleFinish { stock: 3.0, ..f };
        assert!(generate(&hole(big), &c).is_err());
    }

    #[test]
    fn programme_en_pouces() {
        let c = Common {
            inch: true,
            tool_dia: 0.25,
            depth: 0.1,
            step_z: 0.05,
            safe_z: 0.2,
            feed: 30.0,
            plunge: 10.0,
            ..common()
        };
        let t = Template::defaults()[1].scaled(1.0 / 25.4);
        let g = generate(&t, &c).unwrap();
        assert!(g.lines.iter().any(|l| l.contains("G20")));
        assert!(g.lines.iter().any(|l| l.contains("Z-0.1")));
        let mm = c.scaled(25.4);
        assert!(close(mm.tool_dia, 6.35) && close(mm.feed, 762.0));
    }

    // -----------------------------------------------------------------------
    // Import DXF / SVG (#30)
    // -----------------------------------------------------------------------

    use crate::drawing::tests::{circle, dxf, line, square_hole_dxf};
    use crate::drawing::{self as dr, Imported, Role};

    fn imp(bytes: &[u8]) -> Imported {
        Imported::new("t.dxf".into(), dr::load("t.dxf", bytes).unwrap())
    }

    fn square_hole() -> Imported {
        imp(&square_hole_dxf(Some(4)))
    }

    fn import_tpl() -> Template {
        Template::Import {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            stepover: 50.0,
            tabs: 0,
            tab_w: 5.0,
            tab_h: 1.0,
            tab_shape: TabShape::Trapezoid,
            on_line: true,
            on_line_depth: 0.5,
            descent: Descent::Passes,
        }
    }

    fn with_tabs(n: u32, shape: TabShape) -> Template {
        let mut t = import_tpl();
        if let Template::Import {
            tabs, tab_shape, ..
        } = &mut t
        {
            (*tabs, *tab_shape) = (n, shape);
        }
        t
    }

    /// The drawing with n tabs on each OUTSIDE contour (the default of the template).
    fn tabbed(mut d: Imported, n: u32) -> Imported {
        d.set_default_tabs(n);
        d
    }

    /// Plasma (#40): holes before the outline, each one a pierce on the scrap, one pass
    /// at the cut height, torch off before Z goes up; no tabs, no pocket.
    #[test]
    fn import_plasma() {
        let c = Common {
            tool: 0,
            tool_dia: 1.5,
            climb: false,
            plasma: Some(Plasma {
                feed: 2500.0,
                rpm: 1000.0,
                pierce_h: 3.8,
                pierce_s: 0.5,
                cut_h: 1.5,
            }),
            ..common()
        };
        let mut d = square_hole();
        d.tabs = vec![4; d.roles.len()];
        let g = gen_imp(&import_tpl(), &c, &d);
        let l = clean(&g);
        let names: Vec<&String> = g.lines.iter().filter(|x| x.contains("(CONTOUR")).collect();
        assert!(
            names[0].contains("INSIDE") && names[1].contains("OUTSIDE"),
            "{names:?}"
        );
        let on: Vec<usize> = (0..l.len()).filter(|i| l[*i] == "S1000M3").collect();
        assert_eq!(on.len(), 2, "{l:?}");
        // the last point before the first pierce is in the hole, the second off the part
        let bb = placed_box(&d);
        for (k, i) in on.iter().enumerate() {
            assert_eq!(l[i - 1..i + 2], ["Z3.8", "S1000M3", "G4P0.5"]);
            assert!(l[i + 2].starts_with("G1Z1.5"), "{l:?}");
            let off = i + l[*i..].iter().position(|x| x == "M5").unwrap();
            assert!(l[i + 3..off].iter().all(|x| !x.contains('Z')), "{l:?}");
            assert_eq!(l[off + 1], "G0Z5");
            let at = |a: char| l[..*i].iter().rev().find_map(|x| word(x, a)).unwrap();
            let (x, y) = (at('X'), at('Y'));
            let on_part = x > bb[0] && x < bb[2] && y > bb[1] && y < bb[3];
            assert_eq!(on_part, k == 0, "pierce {k} at {x} {y}");
        }
        // lead-out: none by default, else its length
        for (len, want) in [(0.0, 0.0), (1.0, 1.0)] {
            let c = Common {
                lead_out: len,
                ..c.clone()
            };
            let mv = moves(&gen_imp(&import_tpl(), &c, &d));
            let cut = |m: &Mv| m.g > 0 && m.a[2] == 1.5;
            let mut n = 0;
            for g in mv.chunk_by(|a, b| cut(a) == cut(b)).filter(|g| cut(&g[0])) {
                let (start, last) = (g[0].b, g[g.len() - 1].b);
                let chord = (last[0] - start[0]).hypot(last[1] - start[1]);
                assert!((chord - want).abs() < 0.02, "{len}: {chord}");
                n += 1;
            }
            assert_eq!(n, 2);
        }
        d.roles[0] = Role::Pocket;
        assert!(generate_with(&import_tpl(), &c, Some(&d)).is_err());
    }

    /// Box of the outer contour once placed at the origin.
    fn placed_box(d: &Imported) -> [f64; 4] {
        import::placed(&import_tpl(), &common(), d).1
    }

    fn gen_imp(t: &Template, c: &Common, d: &Imported) -> Generated {
        generate_with(t, c, Some(d)).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The program with its lead-in / lead-out arcs (#47) turned into rapids, so the
    /// feed moves are the contour toolpath alone: the arc right after a plunge (a feed
    /// move in Z only) and the arc right before a rapid up.
    fn without_leads(g: &Generated) -> Generated {
        let only_z = |l: &str| l.contains('Z') && !l.contains('X') && !l.contains('Y');
        let arc = |l: &str| l.starts_with("G2") || l.starts_with("G3");
        let as_rapid =
            |l: &str| format!("G0 X{} Y{}", word(l, 'X').unwrap(), word(l, 'Y').unwrap());
        let mut lines = g.lines.clone();
        for k in 1..lines.len() {
            let (prev, cur) = (g.lines[k - 1].as_str(), g.lines[k].as_str());
            let plunge = only_z(prev) && !prev.starts_with("G0");
            let retract = g
                .lines
                .get(k + 1)
                .is_some_and(|n| n.starts_with("G0") && only_z(n));
            if arc(cur) && (plunge || retract) {
                lines[k] = as_rapid(cur);
            }
        }
        Generated {
            lines,
            warnings: g.warnings.clone(),
        }
    }

    fn gen_path(t: &Template, c: &Common, d: &Imported) -> Generated {
        without_leads(&gen_imp(t, c, d))
    }

    /// Lines of each "(CONTOUR n ROLE)" section, in program order.
    fn sections(g: &Generated) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for l in &g.lines {
            if l.starts_with("(CONTOUR") {
                out.push((l.clone(), vec![]));
            } else if let Some(s) = out.last_mut() {
                s.1.push(l.clone());
            }
        }
        out
    }

    fn word(l: &str, w: char) -> Option<f64> {
        let i = l.find(w)?;
        let rest = &l[i + 1..];
        let end = rest
            .find(|ch: char| !(ch.is_ascii_digit() || ch == '.' || ch == '-'))
            .unwrap_or(rest.len());
        rest[..end].parse().ok()
    }

    /// #48: a hole whose bottom side is drawn as many points on a slight curve (as in
    /// DXF from drawing software) gets tiny offset join arcs at each point; rounded to
    /// the program decimals their end was their start, and G2/G3 with the same start and
    /// end is a full circle of the tool radius that cuts into the part.
    #[test]
    fn import_arc_minuscule_pas_un_cercle_complet() {
        // square 50 with a hole 25 x 15 whose bottom side bends 0.0004 rad at each point
        let mut e = [
            line(0.0, 0.0, 50.0, 0.0),
            line(50.0, 0.0, 50.0, 50.0),
            line(50.0, 50.0, 0.0, 50.0),
            line(0.0, 50.0, 0.0, 0.0),
        ]
        .concat();
        let bottom = |k: usize| {
            let x = 12.5 + 2.5 * k as f64;
            (x, 15.0 - 0.00008 * (x - 25.0).powi(2))
        };
        for k in 0..10 {
            let (a, b) = (bottom(k), bottom(k + 1));
            e += &line(a.0, a.1, b.0, b.1);
        }
        let (l, r) = (bottom(0), bottom(10));
        e += &[
            line(r.0, r.1, r.0, 30.0),
            line(r.0, 30.0, l.0, 30.0),
            line(l.0, 30.0, l.0, l.1),
        ]
        .concat();
        let d = imp(&dxf(Some(4), &e));
        assert_eq!(d.roles, vec![Role::Outside, Role::Inside]);
        let c = Common {
            inch: true,
            tool_dia: 0.25,
            depth: 0.1,
            step_z: 0.05,
            safe_z: 0.2,
            feed: 30.0,
            plunge: 10.0,
            ..common()
        };
        for (t, c) in [
            (import_tpl().scaled(1.0 / 25.4), c),
            (import_tpl(), common()),
        ] {
            let g = gen_imp(&t, &c, &d);
            let (mut x, mut y) = (None, None);
            for l in &g.lines {
                let (nx, ny) = (word(l, 'X').or(x), word(l, 'Y').or(y));
                if l.starts_with("G2 ") || l.starts_with("G3 ") {
                    assert!((nx, ny) != (x, y), "full circle: {l} from X{x:?} Y{y:?}");
                }
                (x, y) = (nx, ny);
            }
        }
    }

    /// Overall size typed: the drawing, its toolpath and its place follow; stretched, the
    /// circle becomes an ellipse still cut in arcs.
    #[test]
    fn import_taille_hors_tout() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.02, "{a} {b}");
        let mut d = square_hole();
        let hole = d.roles.iter().position(|r| *r == Role::Inside).unwrap();
        // locked: 50 → 80 in X, Y follows
        d.resize(0, 50.0, 80.0);
        let b = placed_box(&d);
        near(b[2] - b[0], 80.0);
        near(b[3] - b[1], 80.0);
        let (mn, mx) = feed_box(&gen_path(&import_tpl(), &common(), &d), -3.0);
        near(mx[0] - mn[0], 80.0 + common().tool_dia);
        // same size in an inch program
        let ci = Common {
            inch: true,
            ..common().scaled(1.0 / 25.4)
        };
        let b = import::placed(&import_tpl(), &ci, &d).1;
        near((b[2] - b[0]) * 25.4, 80.0);
        // free: Y alone
        d.keep_ratio = false;
        d.resize(1, 80.0, 40.0);
        let (cs, b) = import::placed(&import_tpl(), &common(), &d);
        near(b[2] - b[0], 80.0);
        near(b[3] - b[1], 40.0);
        // hole Ø 10: ellipse 16 × 8, every point (arc middles too) on it
        use cavalier_contours::polyline::PlineSource;
        let e = cs[hole].extents().unwrap();
        near(e.max_x - e.min_x, 16.0);
        near(e.max_y - e.min_y, 8.0);
        let (cx, cy) = ((e.max_x + e.min_x) / 2.0, (e.max_y + e.min_y) / 2.0);
        assert!(cs[hole].is_closed() && cs[hole].iter_vertexes().all(|v| v.bulge != 0.0));
        let flat = cs[hole].arcs_to_approx_lines(0.001).unwrap();
        for v in flat.iter_vertexes() {
            let r = ((v.x - cx) / 8.0).hypot((v.y - cy) / 4.0);
            assert!((r - 1.0).abs() < 0.006, "{r}");
        }
        let g = gen_imp(
            &with_tabs(4, TabShape::Trapezoid),
            &common(),
            &tabbed(d.clone(), 4),
        );
        assert!(g
            .lines
            .iter()
            .any(|l| l.starts_with("G3 ") || l.starts_with("G2 ")));
        // a size of 0, or a side without length: nothing changes
        let before = d.scale;
        d.resize(0, 80.0, 0.0);
        d.resize(1, 0.0, 5.0);
        assert_eq!(d.scale, before);
        // locked again: the stretch is kept
        d.keep_ratio = true;
        d.resize(1, 40.0, 20.0);
        let b = placed_box(&d);
        near(b[2] - b[0], 40.0);
        d.scale = [1.0; 2];
        near(placed_box(&d)[2], 50.0);
    }

    /// #121: the overall size is in the units of the drawing, whatever the program units.
    #[test]
    fn import_taille_en_unites_du_dessin() {
        use crate::drawing::Unit;
        let ci = Common {
            inch: true,
            ..common().scaled(1.0 / 25.4)
        };
        for (unit, c) in [
            (Unit::Inch, common()),
            (Unit::Mm, ci.clone()),
            (Unit::Inch, ci),
            (Unit::Mm, common()),
        ] {
            let mut d = square_hole();
            d.unit = unit;
            let size = |d: &Imported| {
                let b = import::placed(&import_tpl(), &c, d).1;
                d.in_drawing_units((b[2] - b[0], b[3] - b[1]), c.inch)
            };
            assert!((size(&d)[0] - 50.0).abs() < 1e-6);
            // 2 typed: 2 in or 2 mm, and the program has that size
            d.resize(0, 50.0, 2.0);
            assert!(size(&d).iter().all(|v| (v - 2.0).abs() < 1e-6));
            let b = import::placed(&import_tpl(), &c, &d).1;
            let mm = (b[2] - b[0]) * if c.inch { 25.4 } else { 1.0 };
            assert!((mm - 2.0 * unit.mm()).abs() < 1e-6);
        }
    }

    /// #30: square 50 with a hole Ø 10: offset by the tool radius, hole first and in arcs.
    #[test]
    fn import_decalage_et_ordre() {
        let g = gen_path(&import_tpl(), &common(), &square_hole());
        let (mn, mx) = feed_box(&g, -3.0);
        assert!(
            close(mn[0], -3.0) && close(mn[1], -3.0) && close(mx[0], 53.0) && close(mx[1], 53.0),
            "{mn:?} {mx:?}"
        );
        let s = sections(&g);
        assert_eq!(s.len(), 2, "{s:?}");
        assert!(
            s[0].0.ends_with("INSIDE)") && s[1].0.ends_with("OUTSIDE)"),
            "hole first: {:?} {:?}",
            s[0].0,
            s[1].0
        );
        // the hole: arcs only (G3 in climb), radius 5 - 3 = 2
        let mut modal = "";
        for l in &s[0].1 {
            if let Some(g) = ["G0", "G1", "G2", "G3"]
                .into_iter()
                .find(|g| l.starts_with(g))
            {
                modal = g;
            }
            if !(l.contains('X') || l.contains('Y')) {
                continue;
            }
            assert!(modal == "G0" || modal == "G3", "hole line {l}");
            if l.starts_with("G3") {
                let (i, j) = (word(l, 'I').unwrap(), word(l, 'J').unwrap());
                assert!(close(i.hypot(j), 2.0), "{l}");
            }
        }
        assert!(
            s[1].1.iter().any(|l| l.starts_with("G2")),
            "outside corners in G2"
        );
        assert!(!g.text().contains("G41") && !g.text().contains("G42"));
        let issues = gcode::check(&g.lines);
        assert!(
            issues.iter().all(|i| i.level == gcode::Level::Info),
            "{issues:?}"
        );
    }

    /// Climb: OUTSIDE G2, INSIDE G3; conventional: the opposite. A DXF circle
    /// (counterclockwise in the file) used as OUTSIDE still comes out G2.
    #[test]
    fn exterieur_en_g2_interieur_en_g3() {
        let c = Common {
            climb: false,
            ..common()
        };
        let s = sections(&gen_path(&import_tpl(), &c, &square_hole()));
        assert!(
            s[0].1.iter().any(|l| l.starts_with("G2"))
                && !s[0].1.iter().any(|l| l.starts_with("G3"))
        );
        assert!(
            s[1].1.iter().any(|l| l.starts_with("G3"))
                && !s[1].1.iter().any(|l| l.starts_with("G2"))
        );
        let disc = imp(&dxf(Some(4), &circle(0.0, 0.0, 20.0)));
        assert_eq!(disc.roles, vec![Role::Outside]);
        let g = gen_path(&import_tpl(), &common(), &disc);
        let arcs: Vec<&String> = g
            .lines
            .iter()
            .filter(|l| l.starts_with("G2") || l.starts_with("G3"))
            .collect();
        assert!(
            !arcs.is_empty() && arcs.iter().all(|l| l.starts_with("G2")),
            "{arcs:?}"
        );
        let (mn, mx) = feed_box(&g, -3.0);
        assert!(
            (mx[0] - mn[0] - 46.0).abs() < 0.05,
            "Ø 40 + 6: {mn:?} {mx:?}"
        );
    }

    /// Drawing units: inches in a mm program × 25.4; units chosen by the operator.
    #[test]
    fn import_unites() {
        let e = [
            line(0.0, 0.0, 2.0, 0.0),
            line(2.0, 0.0, 2.0, 2.0),
            line(2.0, 2.0, 0.0, 2.0),
            line(0.0, 2.0, 0.0, 0.0),
        ]
        .concat();
        let d = imp(&dxf(Some(1), &e));
        let (mn, mx) = feed_box(&gen_path(&import_tpl(), &common(), &d), -3.0);
        assert!(close(mx[0] - mn[0], 50.8 + 6.0), "{mn:?} {mx:?}");
        let mut d = square_hole();
        d.unit = dr::Unit::Cm;
        let (mn, mx) = feed_box(&gen_path(&import_tpl(), &common(), &d), -3.0);
        assert!(close(mx[0] - mn[0], 506.0), "{mn:?} {mx:?}");
        // inch program, mm drawing
        let c = Common {
            inch: true,
            tool_dia: 0.25,
            depth: 0.1,
            step_z: 0.05,
            safe_z: 0.2,
            feed: 30.0,
            plunge: 10.0,
            ..common()
        };
        let t = import_tpl().scaled(1.0 / 25.4);
        let g = gen_path(&t, &c, &square_hole());
        let an = gcode::analyze(&clean(&g), 3000.0);
        // analyze works in mm
        assert!(
            (an.max[0] - an.min[0] - (50.0 + 6.35)).abs() < 0.01,
            "{:?} {:?}",
            an.min,
            an.max
        );
    }

    /// The 9 reference points place the box of the drawing at X Y.
    #[test]
    fn import_neuf_references() {
        for a in Anchor::ALL {
            let t = match import_tpl() {
                Template::Import {
                    stepover,
                    tabs,
                    tab_w,
                    tab_h,
                    tab_shape,
                    on_line,
                    on_line_depth,
                    descent,
                    ..
                } => Template::Import {
                    anchor: a,
                    x: 100.0,
                    y: 200.0,
                    stepover,
                    tabs,
                    tab_w,
                    tab_h,
                    tab_shape,
                    on_line,
                    on_line_depth,
                    descent,
                },
                _ => unreachable!(),
            };
            let (x0, y0) = rect_origin(a, 100.0, 200.0, 50.0, 50.0);
            let (mn, mx) = feed_box(&gen_path(&t, &common(), &square_hole()), -3.0);
            assert!(
                close(mn[0], x0 - 3.0)
                    && close(mn[1], y0 - 3.0)
                    && close(mx[0], x0 + 53.0)
                    && close(mx[1], y0 + 53.0),
                "{a:?} {mn:?} {mx:?}"
            );
        }
    }

    #[test]
    fn trou_trop_petit_erreur_numero() {
        let e = [
            line(0.0, 0.0, 50.0, 0.0),
            line(50.0, 0.0, 50.0, 50.0),
            line(50.0, 50.0, 0.0, 50.0),
            line(0.0, 50.0, 0.0, 0.0),
            circle(25.0, 25.0, 2.5),
        ]
        .concat();
        let d = imp(&dxf(Some(4), &e));
        let n = d.roles.iter().position(|r| *r == Role::Inside).unwrap() + 1;
        let err = generate_with(&import_tpl(), &common(), Some(&d)).unwrap_err();
        assert!(
            err.contains(&format!("contour {n}")) && err.contains("outil trop gros"),
            "{err}"
        );
    }

    #[test]
    fn import_verifications() {
        let c = common();
        assert!(generate_with(&import_tpl(), &c, None).is_err(), "no file");
        let mut d = square_hole();
        d.roles = vec![Role::Ignore; 2];
        assert!(generate_with(&import_tpl(), &c, Some(&d)).is_err_and(|e| e.contains("IGNORE")));
        let mut open = imp(&dxf(Some(4), &line(0.0, 0.0, 10.0, 0.0)));
        open.roles = vec![Role::Outside];
        assert!(
            generate_with(&import_tpl(), &c, Some(&open)).is_err_and(|e| e.contains("contour 1"))
        );
        let bad =
            |t: Template, n: u32| generate_with(&t, &c, Some(&tabbed(square_hole(), n))).is_err();
        let tabs = |w: f64, h: f64| {
            let mut t = with_tabs(4, TabShape::Rect);
            if let Template::Import { tab_w, tab_h, .. } = &mut t {
                (*tab_w, *tab_h) = (w, h);
            }
            t
        };
        assert!(bad(tabs(0.0, 1.0), 4), "width 0");
        assert!(bad(tabs(5.0, 0.0), 4), "height 0");
        assert!(bad(tabs(5.0, 3.0), 4), "height = depth");
        assert!(bad(tabs(5.0, 1.0), 40), "too many tabs for the length");
        assert!(!bad(tabs(5.0, 1.0), 4));
        assert!(
            !bad(tabs(0.0, 1.0), 0),
            "no tab anywhere: the tab size does not matter"
        );
    }

    /// POCKET: the closed contour inside is an island left uncut.
    #[test]
    fn poche_avec_ilot() {
        let mut d = square_hole();
        let sq = d.roles.iter().position(|r| *r == Role::Outside).unwrap();
        d.roles[sq] = Role::Pocket;
        let g = gen_imp(&import_tpl(), &common(), &d);
        let s = sections(&g);
        assert_eq!(
            s.len(),
            1,
            "the island is not machined on its own: {:?}",
            s.iter().map(|x| &x.0).collect::<Vec<_>>()
        );
        assert!(s[0].0.ends_with("POCKET)"));
        let (mn, mx) = feed_box(&g, -3.0);
        assert!(
            close(mn[0], 3.0) && close(mx[0], 47.0) && close(mn[1], 3.0) && close(mx[1], 47.0),
            "{mn:?} {mx:?}"
        );
        let an = gcode::analyze(&clean(&g), 3000.0);
        for sg in an.segs.iter().filter(|s| !s.rapid && s.a[2] < -0.01) {
            for p in [sg.a, sg.b] {
                let dd = ((p[0] as f64 - 25.0).powi(2) + (p[1] as f64 - 25.0).powi(2)).sqrt();
                assert!(dd >= 8.0 - 0.01, "the tool cuts the island at {p:?}");
            }
        }
        face_like_cover(&g, -3.0);
        assert!(
            g.warnings.iter().any(|w| w.contains("centre")),
            "{:?}",
            g.warnings
        );
    }

    /// Every point of the pocket floor (outside the island) is under the tool.
    fn face_like_cover(g: &Generated, z: f64) {
        let an = gcode::analyze(&clean(g), 3000.0);
        let segs: Vec<_> = an
            .segs
            .iter()
            .filter(|s| {
                !s.rapid && (s.a[2] as f64 - z).abs() < 1e-4 && (s.b[2] as f64 - z).abs() < 1e-4
            })
            .collect();
        let dist = |px: f64, py: f64, a: [f32; 3], b: [f32; 3]| {
            let (ax, ay, bx, by) = (a[0] as f64, a[1] as f64, b[0] as f64, b[1] as f64);
            let (dx, dy) = (bx - ax, by - ay);
            let l2 = dx * dx + dy * dy;
            let t = if l2 < 1e-12 {
                0.0
            } else {
                (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0)
            };
            ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt()
        };
        for i in 0..=25 {
            for j in 0..=25 {
                let (px, py) = (3.0 + 44.0 * i as f64 / 25.0, 3.0 + 44.0 * j as f64 / 25.0);
                if ((px - 25.0).powi(2) + (py - 25.0).powi(2)).sqrt() < 8.0 {
                    continue;
                }
                assert!(
                    segs.iter().any(|s| dist(px, py, s.a, s.b) <= 3.0 + 1e-3),
                    "({px:.1}, {py:.1}) left uncut"
                );
            }
        }
    }

    /// ON LINE: open lines at their own depth, one way each pass; unchecked: left out.
    #[test]
    fn sur_la_ligne_profondeur_propre() {
        let ents = [
            line(0.0, 0.0, 50.0, 0.0),
            line(50.0, 0.0, 50.0, 50.0),
            line(50.0, 50.0, 0.0, 50.0),
            line(0.0, 50.0, 0.0, 0.0),
            line(10.0, 20.0, 40.0, 20.0),
        ]
        .concat();
        let d = imp(&dxf(Some(4), &ents));
        assert!(d.roles.contains(&Role::OnLine));
        let c = Common {
            step_z: 0.3,
            ..common()
        };
        let g = gen_imp(&import_tpl(), &c, &d);
        let s = sections(&g);
        let ol = s
            .iter()
            .find(|x| x.0.ends_with("ON LINE)"))
            .expect("ON LINE section");
        let text = ol.1.join("\n");
        assert!(text.contains("Z-0.5") && !text.contains("Z-3"), "{text}");
        // 2 passes (0.25 and 0.5), both from X10 towards X40
        let cuts: Vec<&String> = ol.1.iter().filter(|l| l.contains("X40")).collect();
        assert_eq!(cuts.len(), 2, "{text}");
        assert!(
            !ol.1
                .iter()
                .any(|l| l.starts_with("G1") && l.contains("X10") && !l.contains('Z')),
            "never cut back: {text}"
        );
        let off = match import_tpl() {
            Template::Import {
                anchor,
                x,
                y,
                stepover,
                tabs,
                tab_w,
                tab_h,
                tab_shape,
                on_line_depth,
                descent,
                ..
            } => Template::Import {
                anchor,
                x,
                y,
                stepover,
                tabs,
                tab_w,
                tab_h,
                tab_shape,
                on_line: false,
                on_line_depth,
                descent,
            },
            _ => unreachable!(),
        };
        let g = gen_imp(&off, &c, &d);
        assert!(!sections(&g).iter().any(|x| x.0.ends_with("ON LINE)")));
    }

    /// Feed segments of the program at height z (to 1e-4).
    fn at_z(g: &Generated, z: f64) -> Vec<gcode::Seg> {
        gcode::analyze(&clean(g), 3000.0)
            .segs
            .into_iter()
            .filter(|s| {
                !s.rapid && (s.a[2] as f64 - z).abs() < 1e-4 && (s.b[2] as f64 - z).abs() < 1e-4
            })
            .collect()
    }

    /// Tabs: 4 on the square, away from the corners, Z raised only below the top of the tab.
    #[test]
    fn attaches() {
        let d = tabbed(
            imp(&dxf(
                Some(4),
                &[
                    line(0.0, 0.0, 50.0, 0.0),
                    line(50.0, 0.0, 50.0, 50.0),
                    line(50.0, 50.0, 0.0, 50.0),
                    line(0.0, 50.0, 0.0, 0.0),
                ]
                .concat(),
            )),
            4,
        );
        for shape in [TabShape::Rect, TabShape::Trapezoid] {
            let g = gen_imp(&with_tabs(4, shape), &common(), &d);
            // tab top at -3 + 1 = -2: the passes at -1 and -2 are full squares
            let an = gcode::analyze(&clean(&g), 3000.0);
            let ups: Vec<&gcode::Seg> = an
                .segs
                .iter()
                .filter(|s| !s.rapid && s.b[2] > s.a[2] + 1e-4)
                .collect();
            assert_eq!(ups.len(), 4, "{shape:?}: one climb per tab\n{}", g.text());
            assert!(
                ups.iter()
                    .all(|s| (s.a[2] + 3.0).abs() < 1e-3 && (s.b[2] + 2.0).abs() < 1e-3),
                "{shape:?} only from the last pass to the tab top"
            );
            if shape == TabShape::Rect {
                assert!(
                    ups.iter().all(|s| s.a[0] == s.b[0] && s.a[1] == s.b[1]),
                    "rectangular: straight up"
                );
            } else {
                assert!(
                    ups.iter().all(|s| s.a[0] != s.b[0] || s.a[1] != s.b[1]),
                    "trapezoid: ramp"
                );
            }
            // flat tops at -2 during the last pass: on the straight sides, never on a corner,
            // as long as width + Ø = 11
            let lines: Vec<usize> = ups.iter().map(|s| s.line as usize).collect();
            let first_up = *lines.iter().min().unwrap();
            let tops: Vec<gcode::Seg> = at_z(&g, -2.0)
                .into_iter()
                .filter(|s| s.line as usize > first_up - 2)
                .collect();
            let len: f64 = tops
                .iter()
                .map(|s| ((s.b[0] - s.a[0]) as f64).hypot((s.b[1] - s.a[1]) as f64))
                .sum();
            assert!((len - 4.0 * 11.0).abs() < 0.05, "{shape:?} tops {len}");
            for s in &tops {
                for p in [s.a, s.b] {
                    let (x, y) = (p[0] as f64, p[1] as f64);
                    let on_side = ((x + 3.0).abs() < 1e-3 || (x - 53.0).abs() < 1e-3)
                        && (-1e-3..=50.001).contains(&y)
                        || ((y + 3.0).abs() < 1e-3 || (y - 53.0).abs() < 1e-3)
                            && (-1e-3..=50.001).contains(&x);
                    assert!(on_side, "{shape:?} tab on a corner at ({x}, {y})");
                }
            }
        }
    }

    /// SVG rounded rectangle (Bézier corners) as a POCKET: no panic in the offset
    /// (a debug check of cavalier_contours fired here), the pocket stays inside.
    #[test]
    fn poche_rectangle_arrondi_svg() {
        let s = r#"<svg xmlns="http://www.w3.org/2000/svg" width="120mm" height="80mm" viewBox="0 0 120 80"><rect x="40" y="30" width="40" height="30" rx="5" fill="none" stroke="black"/></svg>"#;
        let mut d = Imported::new("r.svg".into(), dr::load("r.svg", s.as_bytes()).unwrap());
        d.roles = vec![Role::Pocket];
        let g = gen_imp(&import_tpl(), &common(), &d);
        let (mn, mx) = feed_box(&g, -3.0);
        assert!(
            close(mx[0] - mn[0], 34.0) && close(mx[1] - mn[1], 24.0),
            "{mn:?} {mx:?}"
        );
    }

    /// An IGNORE contour inside a POCKET is as if not drawn: no island, the pocket cuts there.
    fn square(x0: f64, y0: f64, s: f64) -> String {
        [
            line(x0, y0, x0 + s, y0),
            line(x0 + s, y0, x0 + s, y0 + s),
            line(x0 + s, y0 + s, x0, y0 + s),
            line(x0, y0 + s, x0, y0),
        ]
        .concat()
    }

    fn contour_of(d: &Imported, size: f64) -> usize {
        d.drawing
            .contours
            .iter()
            .position(|c| {
                cavalier_contours::polyline::PlineSource::extents(c)
                    .is_some_and(|e| (e.max_x - e.min_x - size).abs() < 0.01)
            })
            .unwrap()
            + 1
    }

    /// A part drawn in a hole is cut before the hole that holds it (the slug would be loose).
    #[test]
    fn piece_dans_un_trou_avant_le_trou() {
        let d = imp(&dxf(
            Some(4),
            &[
                square(0.0, 0.0, 100.0),
                circle(50.0, 50.0, 30.0),
                circle(50.0, 50.0, 10.0),
            ]
            .concat(),
        ));
        let g = gen_imp(&import_tpl(), &common(), &d);
        let at = |size: f64| {
            g.lines
                .iter()
                .position(|l| l.starts_with(&format!("(CONTOUR {} ", contour_of(&d, size))))
                .unwrap()
        };
        assert!(
            at(20.0) < at(60.0) && at(60.0) < at(100.0),
            "part Ø20, then hole Ø60, then the plate: {} {} {}",
            at(20.0),
            at(60.0),
            at(100.0)
        );
    }

    /// Feed passes at depth z come within the tool radius of every point given.
    fn covers(g: &Generated, z: f64, pts: &[(f64, f64)], r: f64) -> Result<(), String> {
        let an = gcode::analyze(&clean(g), 3000.0);
        let segs: Vec<_> = an
            .segs
            .iter()
            .filter(|s| {
                !s.rapid && (s.a[2] as f64 - z).abs() < 1e-4 && (s.b[2] as f64 - z).abs() < 1e-4
            })
            .collect();
        let dist = |px: f64, py: f64, a: [f32; 3], b: [f32; 3]| {
            let (ax, ay, bx, by) = (a[0] as f64, a[1] as f64, b[0] as f64, b[1] as f64);
            let (dx, dy) = (bx - ax, by - ay);
            let l2 = dx * dx + dy * dy;
            let t = if l2 < 1e-12 {
                0.0
            } else {
                (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0)
            };
            ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt()
        };
        for &(px, py) in pts {
            if !segs.iter().any(|s| dist(px, py, s.a, s.b) <= r + 1e-3) {
                return Err(format!("({px:.1}, {py:.1}) left uncut"));
            }
        }
        Ok(())
    }

    /// A pocket that splits into lobes: the lobe that closes first gets its middle too.
    #[test]
    fn poche_en_lobes_sans_reste() {
        // 40 × 40 and 22 × 22 joined by a neck 8 wide; stepover 50 %: rings every 3,
        // the small lobe ends between two rings
        let pts = [
            (0, 0),
            (40, 0),
            (40, 16),
            (60, 16),
            (60, 9),
            (82, 9),
            (82, 31),
            (60, 31),
            (60, 24),
            (40, 24),
            (40, 40),
            (0, 40),
        ];
        let mut lw = format!("0\nLWPOLYLINE\n8\n0\n90\n{}\n70\n1\n", pts.len());
        for (x, y) in pts {
            lw += &format!("10\n{x}\n20\n{y}\n");
        }
        let mut d = imp(&dxf(Some(4), &lw));
        d.roles = vec![Role::Pocket];
        let t = match import_tpl() {
            Template::Import {
                anchor,
                x,
                y,
                tabs,
                tab_w,
                tab_h,
                tab_shape,
                on_line,
                on_line_depth,
                descent,
                ..
            } => Template::Import {
                anchor,
                x,
                y,
                stepover: 50.0,
                tabs,
                tab_w,
                tab_h,
                tab_shape,
                on_line,
                on_line_depth,
                descent,
            },
            _ => unreachable!(),
        };
        let g = gen_imp(&t, &common(), &d);
        let mut grid = vec![];
        for i in 0..=20 {
            for j in 0..=20 {
                grid.push((3.0 + 34.0 * i as f64 / 20.0, 3.0 + 34.0 * j as f64 / 20.0));
                grid.push((63.0 + 16.0 * i as f64 / 20.0, 12.0 + 16.0 * j as f64 / 20.0));
            }
        }
        covers(&g, -3.0, &grid, 3.0).unwrap();
    }

    /// Pocket of an import: over 50 % stepover a ring that ends on one side only (around
    /// an island) leaves a thin wall standing, so it is refused (passe VPS 2026-12-04).
    #[test]
    fn poche_import_pas_lateral_max_50() {
        let mut d = imp(&dxf(Some(4), &square(0.0, 0.0, 50.0)));
        d.roles = vec![Role::Pocket];
        let with = |o: f64| match import_tpl() {
            Template::Import {
                anchor,
                x,
                y,
                tabs,
                tab_w,
                tab_h,
                tab_shape,
                on_line,
                on_line_depth,
                descent,
                ..
            } => Template::Import {
                anchor,
                x,
                y,
                stepover: o,
                tabs,
                tab_w,
                tab_h,
                tab_shape,
                on_line,
                on_line_depth,
                descent,
            },
            _ => unreachable!(),
        };
        let e = generate_with(&with(51.0), &common(), Some(&d)).unwrap_err();
        assert!(e.contains("50"), "{e}");
        assert!(generate_with(&with(50.0), &common(), Some(&d)).is_ok());
    }

    /// Passe VPS 2026-12-04: a closed contour that crosses itself (bow tie) had an open
    /// offset, and each pass joined its end to its start at depth, across the part.
    /// Refused as OUTSIDE / INSIDE / POCKET; ON LINE still follows the line.
    #[test]
    fn contour_qui_se_croise_refuse() {
        let bow = "0\nLWPOLYLINE\n8\n0\n90\n4\n70\n1\n10\n0\n20\n0\n10\n40\n20\n30\n10\n40\n20\n0\n10\n0\n20\n30\n";
        let mut d = imp(&dxf(Some(4), bow));
        for role in [Role::Outside, Role::Inside, Role::Pocket] {
            d.roles = vec![role];
            let e = generate_with(&import_tpl(), &common(), Some(&d)).unwrap_err();
            assert!(
                e.contains("contour 1") && (e.contains("croise") || e.contains("crosses")),
                "{role:?}: {e}"
            );
        }
        d.roles = vec![Role::OnLine];
        assert!(generate_with(&import_tpl(), &common(), Some(&d)).is_ok());
    }

    /// Passe VPS 2026-12-04: two parts closer than the tool Ø are cut into each other:
    /// warned, the program is still made.
    #[test]
    fn pieces_trop_proches_avertissement() {
        let near = |gap: f64| {
            let d = imp(&dxf(
                Some(4),
                &[square(0.0, 0.0, 20.0), square(20.0 + gap, 0.0, 20.0)].concat(),
            ));
            gen_imp(&import_tpl(), &common(), &d)
                .warnings
                .iter()
                .any(|w| w.contains("contours 1 et 2") || w.contains("contours 1 and 2"))
        };
        assert!(near(4.0), "4 mm apart, tool Ø 6");
        assert!(!near(7.0), "7 mm apart");
    }

    /// Feed moves in X Y at depth `z`, as ((x0, y0), (x1, y1)).
    fn feed_xy(g: &Generated, z: f64) -> Vec<((f64, f64), (f64, f64))> {
        gcode::analyze(&clean(g), 3000.0)
            .segs
            .iter()
            .filter(|s| {
                !s.rapid && (s.a[2] as f64 - z).abs() < 1e-4 && (s.b[2] as f64 - z).abs() < 1e-4
            })
            .map(|s| {
                (
                    (s.a[0] as f64, s.a[1] as f64),
                    (s.b[0] as f64, s.b[1] as f64),
                )
            })
            .filter(|(a, b)| (a.0 - b.0).abs() + (a.1 - b.1).abs() > 1e-6)
            .collect()
    }

    /// #63: the facing percentage is the stepover in % of the tool diameter
    /// (100 % = one diameter between passes).
    #[test]
    fn surfacage_pas_lateral_en_pct_du_diametre() {
        let c = Common {
            depth: 0.5,
            step_z: 0.5,
            ..common()
        };
        let t = Template::Face {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 100.0,
            wid: 60.0,
            stepover: 30.0,
            pattern: FacePattern::ZigzagX,
        };
        let mut ys: Vec<f64> = feed_xy(&generate(&t, &c).unwrap(), -0.5)
            .iter()
            .filter(|(a, b)| (a.1 - b.1).abs() < 1e-6)
            .map(|(a, _)| a.1)
            .collect();
        ys.sort_by(f64::total_cmp);
        ys.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        // 30 % of Ø6 = 1.8 at most between rows
        assert!(ys.windows(2).all(|w| w[1] - w[0] <= 1.8 + 1e-3), "{ys:?}");
    }

    /// #63: the pockets take the stepover too, in % of the tool diameter:
    /// 30 % of Ø6 = 1.8 between rings.
    #[test]
    fn poches_pas_lateral_en_pct_du_diametre() {
        let c = Common {
            depth: 0.5,
            step_z: 0.5,
            ..common()
        };
        let rect = Template::RectPocket {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 50.0,
            wid: 30.0,
            corner_r: 0.0,
            stepover: 30.0,
        };
        let mut ys: Vec<f64> = feed_xy(&generate(&rect, &c).unwrap(), -0.5)
            .iter()
            .filter(|(a, b)| (a.1 - b.1).abs() < 1e-6 && a.1 < 15.0 - 1e-6)
            .map(|(a, _)| a.1)
            .collect();
        ys.sort_by(f64::total_cmp);
        ys.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        assert!(ys.windows(2).all(|w| w[1] - w[0] <= 1.8 + 1e-3), "{ys:?}");
        assert!(ys.windows(2).any(|w| w[1] - w[0] > 1.8 - 1e-3), "{ys:?}");
        let circ = Template::CircPocket {
            x: 0.0,
            y: 0.0,
            dia: 40.0,
            helix: false,
            stepover: 30.0,
        };
        // moves from one ring to the next, along +X on Y0
        let steps: Vec<f64> = feed_xy(&generate(&circ, &c).unwrap(), -0.5)
            .iter()
            .filter(|(a, b)| a.1.abs() < 1e-6 && b.1.abs() < 1e-6 && b.0 > a.0)
            .map(|(a, b)| b.0 - a.0)
            .collect();
        assert!(!steps.is_empty());
        assert!(steps.iter().all(|d| *d <= 1.8 + 1e-3), "{steps:?}");
        assert!(steps.iter().any(|d| *d > 1.8 - 1e-3), "{steps:?}");
    }

    /// #66: the middle of the SPIRAL facing does not go again over the last ring.
    #[test]
    fn surfacage_spirale_sans_doublon_au_centre() {
        let c = Common {
            depth: 0.5,
            step_z: 0.5,
            ..common()
        };
        for (len, wid) in [(100.0, 60.0), (37.0, 23.0), (60.0, 100.0), (50.0, 50.0)] {
            let t = Template::Face {
                anchor: Anchor::LowerLeft,
                x: 0.0,
                y: 0.0,
                len,
                wid,
                stepover: 70.0,
                pattern: FacePattern::Spiral,
            };
            let segs = feed_xy(&generate(&t, &c).unwrap(), -0.5);
            let key = |p: (f64, f64)| ((p.0 * 1e4).round() as i64, (p.1 * 1e4).round() as i64);
            let mut seen = std::collections::HashSet::new();
            for (a, b) in &segs {
                let (ka, kb) = (key(*a), key(*b));
                let k = if ka <= kb { (ka, kb) } else { (kb, ka) };
                assert!(seen.insert(k), "{len}x{wid}: {a:?} -> {b:?} cut twice");
            }
        }
    }

    /// #66: SPIRAL facing closes in from the outside, the material is inside the ring:
    /// climb (M3) = clockwise, conventional = counterclockwise.
    #[test]
    fn surfacage_spirale_avalant_opposition() {
        for climb in [true, false] {
            let c = Common {
                depth: 0.5,
                step_z: 0.5,
                climb,
                ..common()
            };
            let t = Template::Face {
                anchor: Anchor::LowerLeft,
                x: 0.0,
                y: 0.0,
                len: 100.0,
                wid: 60.0,
                stepover: 70.0,
                pattern: FacePattern::Spiral,
            };
            let segs = feed_xy(&generate(&t, &c).unwrap(), -0.5);
            // segs[0]: entry from outside along X; segs[1]: first side of the first ring
            let (a, b) = segs[1];
            let up = (a.0 - b.0).abs() < 1e-6 && b.1 > a.1;
            assert_eq!(up, climb, "climb {climb}: first side {a:?} -> {b:?}");
        }
    }

    /// Passe VPS 2026-12-04: rectangular rings leave material in the corners over 85 %
    /// stepover (RECT POCKET, SPIRAL facing): refused. The zigzag facing keeps 95 %.
    #[test]
    fn pas_lateral_max_85_coins() {
        let pocket = |o: f64| Template::RectPocket {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 50.0,
            wid: 30.0,
            corner_r: 0.0,
            stepover: o,
        };
        let face = |o: f64, pattern| Template::Face {
            anchor: Anchor::LowerLeft,
            x: 0.0,
            y: 0.0,
            len: 100.0,
            wid: 60.0,
            stepover: o,
            pattern,
        };
        assert!(generate(&pocket(86.0), &common())
            .unwrap_err()
            .contains("85"));
        assert!(generate(&pocket(85.0), &common()).is_ok());
        // facing: stepover (#63), 85 % at most in SPIRAL, 95 % in zigzag
        assert!(generate(&face(90.0, FacePattern::Spiral), &common())
            .unwrap_err()
            .contains("85"));
        assert!(generate(&face(85.0, FacePattern::Spiral), &common()).is_ok());
        assert!(generate(&face(95.0, FacePattern::ZigzagX), &common()).is_ok());
        assert!(generate(&face(96.0, FacePattern::ZigzagX), &common()).is_err());
        assert!(generate(&face(9.0, FacePattern::ZigzagX), &common()).is_err());
    }

    /// A contour that leaves no toolpath is an error naming it, whatever its role.
    #[test]
    fn contour_sans_parcours_erreur() {
        let mut d = imp(&dxf(
            Some(4),
            &[square(0.0, 0.0, 50.0), circle(25.0, 25.0, 1e-11)].concat(),
        ));
        let n = contour_of(&d, 0.0);
        d.roles[n - 1] = Role::OnLine;
        let e = generate_with(&import_tpl(), &common(), Some(&d)).unwrap_err();
        assert!(e.contains(&format!("contour {n}")), "{e}");
    }

    /// A pocket needing more rings than the limit is refused, not left half done.
    #[test]
    fn poche_trop_grande_erreur() {
        let mut d = imp(&dxf(Some(6), &square(0.0, 0.0, 10.0)));
        d.roles = vec![Role::Pocket];
        let t = match import_tpl() {
            Template::Import {
                anchor,
                x,
                y,
                tabs,
                tab_w,
                tab_h,
                tab_shape,
                on_line,
                on_line_depth,
                descent,
                ..
            } => Template::Import {
                anchor,
                x,
                y,
                stepover: 10.0,
                tabs,
                tab_w,
                tab_h,
                tab_shape,
                on_line,
                on_line_depth,
                descent,
            },
            _ => unreachable!(),
        };
        let e = generate_with(&t, &common(), Some(&d)).unwrap_err();
        assert!(e.contains("contour 1"), "{e}");
    }

    /// Closed contours that touch or cross: a note naming them (the roles may be wrong).
    #[test]
    fn contours_qui_se_croisent_note() {
        let d = imp(&dxf(
            Some(4),
            &[square(0.0, 0.0, 50.0), square(40.0, 10.0, 30.0)].concat(),
        ));
        let g = gen_imp(&import_tpl(), &common(), &d);
        assert!(
            g.warnings.iter().any(|w| w.contains("contours 1 et 2")),
            "{:?}",
            g.warnings
        );
        let g = gen_imp(&import_tpl(), &common(), &square_hole());
        assert!(
            !g.warnings.iter().any(|w| w.contains("croisent")),
            "{:?}",
            g.warnings
        );
    }

    #[test]
    fn ilot_ignore_est_usine() {
        let mut d = square_hole();
        for r in d.roles.iter_mut() {
            *r = if *r == Role::Outside {
                Role::Pocket
            } else {
                Role::Ignore
            };
        }
        let g = gen_imp(&import_tpl(), &common(), &d);
        let an = gcode::analyze(&clean(&g), 3000.0);
        let center = an
            .segs
            .iter()
            .filter(|s| !s.rapid && (s.a[2] + 3.0).abs() < 1e-4)
            .any(|s| ((s.a[0] - 25.0) as f64).hypot((s.a[1] - 25.0) as f64) < 3.0);
        assert!(center, "the middle of the pocket is cut");
    }

    /// Where the tabs are, for the sketch: on the toolpath of the outside contour.
    #[test]
    fn points_des_attaches() {
        let pts = tab_points(
            &with_tabs(4, TabShape::Trapezoid),
            &common(),
            &tabbed(square_hole(), 4),
        );
        assert_eq!(pts.len(), 4, "{pts:?}");
        for (x, y) in pts {
            let side = |v: f64| (v + 3.0).abs() < 1e-6 || (v - 53.0).abs() < 1e-6;
            assert!(side(x) || side(y), "({x}, {y})");
        }
        assert!(tab_points(
            &with_tabs(4, TabShape::Rect),
            &common(),
            &tabbed(square_hole(), 0)
        )
        .is_empty());
        // spread to stay well away from the corners, not just outside the keep-out
        let plate = imp(&dxf(
            Some(4),
            &[
                line(0.0, 0.0, 110.0, 0.0),
                line(110.0, 0.0, 110.0, 70.0),
                line(110.0, 70.0, 0.0, 70.0),
                line(0.0, 70.0, 0.0, 0.0),
            ]
            .concat(),
        ));
        let pts = tab_points(
            &with_tabs(4, TabShape::Trapezoid),
            &common(),
            &tabbed(plate, 4),
        );
        assert_eq!(pts.len(), 4);
        for (x, y) in pts {
            let near = [(0.0, 0.0), (110.0, 0.0), (110.0, 70.0), (0.0, 70.0)]
                .iter()
                .map(|(cx, cy)| (x - cx).hypot(y - cy))
                .fold(f64::MAX, f64::min);
            assert!(
                near >= 15.0,
                "tab at ({x:.1}, {y:.1}) only {near:.1} from a corner"
            );
        }
    }

    /// Plate 100 with a square hole 40 (contour numbers: plate, hole).
    fn plate_square_hole() -> (Imported, usize, usize) {
        let d = imp(&dxf(
            Some(4),
            &[square(0.0, 0.0, 100.0), square(30.0, 30.0, 40.0)].concat(),
        ));
        let (o, i) = (contour_of(&d, 100.0), contour_of(&d, 40.0));
        assert_eq!(
            (d.roles[o - 1], d.roles[i - 1]),
            (Role::Outside, Role::Inside)
        );
        (d, o, i)
    }

    /// #46: the default count goes to the OUTSIDE contours only; a contour switched to
    /// OUTSIDE later with 0 tabs gets it too (in the page).
    #[test]
    fn attaches_par_defaut_exterieurs() {
        let (d, o, i) = plate_square_hole();
        assert!(
            d.tabs.iter().all(|n| *n == 0),
            "none before the template default: {:?}",
            d.tabs
        );
        let d = tabbed(d, 4);
        assert_eq!((d.tabs[o - 1], d.tabs[i - 1]), (4, 0));
    }

    /// #46: tabs chosen per contour: 2 on the hole, none on the plate.
    #[test]
    fn attaches_par_contour_interieur() {
        let (mut d, o, i) = plate_square_hole();
        d.tabs[o - 1] = 0;
        d.tabs[i - 1] = 2;
        for shape in [TabShape::Rect, TabShape::Trapezoid] {
            let g = gen_imp(&with_tabs(4, shape), &common(), &d);
            let s = sections(&g);
            let ups = |sec: &(String, Vec<String>)| {
                let mut lines = vec!["G0 Z5".to_string()];
                lines.extend(sec.1.iter().cloned());
                let an = gcode::analyze(
                    &lines
                        .iter()
                        .map(|l| gcode::clean_line(l))
                        .collect::<Vec<_>>(),
                    3000.0,
                );
                an.segs
                    .iter()
                    .filter(|s| !s.rapid && s.b[2] > s.a[2] + 1e-4)
                    .map(|s| (s.a, s.b))
                    .collect::<Vec<_>>()
            };
            let hole = s
                .iter()
                .find(|x| x.0.starts_with(&format!("(CONTOUR {i} ")))
                .unwrap();
            let plate = s
                .iter()
                .find(|x| x.0.starts_with(&format!("(CONTOUR {o} ")))
                .unwrap();
            let hu = ups(hole);
            assert_eq!(hu.len(), 2, "{shape:?}: 2 tabs on the hole {hu:?}");
            assert!(ups(plate).is_empty(), "{shape:?}: no tab on the plate");
            for (a, b) in hu {
                assert!(
                    (a[2] + 3.0).abs() < 1e-3 && (b[2] + 2.0).abs() < 1e-3,
                    "{shape:?}: from the last pass to the tab top"
                );
                // on the toolpath of the hole: 3 inside the square 30..70
                let on = |v: f32| (v - 33.0).abs() < 1e-3 || (v - 67.0).abs() < 1e-3;
                assert!(
                    on(b[0]) || on(b[1]),
                    "{shape:?}: tab off the hole path at {b:?}"
                );
            }
        }
        let pts = tab_points(&with_tabs(4, TabShape::Rect), &common(), &d);
        assert_eq!(pts.len(), 2, "sketch: the tabs of the hole {pts:?}");
        assert!(
            pts.iter()
                .all(|(x, y)| (33.0..=67.0).contains(x) && (33.0..=67.0).contains(y)),
            "{pts:?}"
        );
        // too many for the hole: the error names it
        d.tabs[i - 1] = 30;
        let e = generate_with(&with_tabs(4, TabShape::Rect), &common(), Some(&d)).unwrap_err();
        assert!(e.contains(&format!("contour {i}")), "{e}");
        // POCKET and ON LINE never get tabs, whatever the count
        d.tabs = vec![4; 2];
        d.roles[o - 1] = Role::Pocket;
        let g = gen_imp(&with_tabs(4, TabShape::Rect), &common(), &d);
        let an = gcode::analyze(&clean(&g), 3000.0);
        assert!(
            !an.segs.iter().any(|s| !s.rapid && s.b[2] > s.a[2] + 1e-4),
            "no climb in a pocket"
        );
    }

    /// One move of a program: G word, start, end, arc center (XY).
    #[derive(Debug, Clone, Copy)]
    struct Mv {
        g: u8,
        a: [f64; 3],
        b: [f64; 3],
        c: Option<(f64, f64)>,
    }

    /// The moves of a program in order (motion is modal).
    fn moves(g: &Generated) -> Vec<Mv> {
        let (mut pos, mut modal, mut out) = ([0.0f64; 3], 0u8, Vec::new());
        // G53 moves are in machine coordinates: left out
        for l in clean(g).into_iter().filter(|l| !l.contains("G53")) {
            if let Some(m) = ["G0", "G1", "G2", "G3"].iter().position(|w| {
                l.starts_with(w) && !l[w.len()..].starts_with(|ch: char| ch.is_ascii_digit())
            }) {
                modal = m as u8;
            }
            let mut b = pos;
            for (k, w) in ['X', 'Y', 'Z'].iter().enumerate() {
                if let Some(v) = word(&l, *w) {
                    b[k] = v;
                }
            }
            if b == pos {
                continue;
            }
            let c = (modal >= 2).then(|| {
                (
                    pos[0] + word(&l, 'I').unwrap_or(0.0),
                    pos[1] + word(&l, 'J').unwrap_or(0.0),
                )
            });
            out.push(Mv {
                g: modal,
                a: pos,
                b,
                c,
            });
            pos = b;
        }
        out
    }

    /// Lead-in and lead-out (#47) of every pass: plunge at the entry point, a quarter arc of
    /// radius `rho` tangent to the path, the path, a quarter arc tangent leaving it, then a
    /// rapid up. Returns the plunge points.
    fn check_leads(mv: &[Mv], rho: f64) -> Vec<(f64, f64)> {
        let mut plunges = vec![];
        for k in 0..mv.len() {
            let m = mv[k];
            let z_only = m.a[0] == m.b[0] && m.a[1] == m.b[1];
            if m.g == 1 && z_only && m.b[2] < m.a[2] && m.b[2] < -1e-6 && mv[k + 1].g >= 2 {
                plunges.push((m.b[0], m.b[1]));
                let (arc, next) = (mv[k + 1], mv[k + 2]);
                let c = arc.c.unwrap();
                assert!(
                    ((arc.a[0] - c.0).hypot(arc.a[1] - c.1) - rho).abs() < 2e-3,
                    "lead-in radius {arc:?}"
                );
                let (rx, ry) = (arc.b[0] - c.0, arc.b[1] - c.1);
                let (dx, dy) = (next.b[0] - next.a[0], next.b[1] - next.a[1]);
                assert!(
                    (rx * dx + ry * dy).abs() / dx.hypot(dy) < 2e-3,
                    "lead-in tangent to the path: {arc:?} then {next:?}"
                );
            }
            if m.g == 0 && z_only && m.b[2] > m.a[2] && m.a[2] < -1e-6 {
                let (arc, prev) = (mv[k - 1], mv[k - 2]);
                assert!(arc.g >= 2, "a lead-out arc before the rapid up: {arc:?}");
                let c = arc.c.unwrap();
                assert!(
                    ((arc.a[0] - c.0).hypot(arc.a[1] - c.1) - rho).abs() < 2e-3,
                    "lead-out radius {arc:?}"
                );
                let (rx, ry) = (arc.a[0] - c.0, arc.a[1] - c.1);
                let (dx, dy) = (prev.b[0] - prev.a[0], prev.b[1] - prev.a[1]);
                assert!(
                    (rx * dx + ry * dy).abs() / dx.hypot(dy) < 2e-3,
                    "lead-out tangent to the path: {prev:?} then {arc:?}"
                );
            }
        }
        plunges
    }

    /// Distance from a point to the outline of the square [lo, hi]², negative inside.
    fn sq_dist(x: f64, y: f64, lo: f64, hi: f64) -> f64 {
        let (dx, dy) = ((lo - x).max(x - hi), (lo - y).max(y - hi));
        if dx > 0.0 || dy > 0.0 {
            dx.max(0.0).hypot(dy.max(0.0))
        } else {
            dx.max(dy)
        }
    }

    /// Every feed point below the top in the given sections (arcs sampled).
    fn cut_points(g: &Generated, sect: &str) -> Vec<(f64, f64)> {
        let mut inside = false;
        let mut mine = vec![];
        for l in &g.lines {
            if l.starts_with("(CONTOUR") {
                inside = l.starts_with(sect);
            }
            mine.push(inside);
        }
        let an = gcode::analyze(&clean(g), 3000.0);
        let line = |s: &gcode::Seg| mine.get(s.line as usize) == Some(&true);
        let pts: Vec<(f64, f64)> = an
            .segs
            .iter()
            .filter(|s| !s.rapid && s.a[2].min(s.b[2]) < -1e-3 && line(s))
            .flat_map(|s| [s.a, s.b])
            .map(|p| (p[0] as f64, p[1] as f64))
            .collect();
        assert!(!pts.is_empty(), "no cut in {sect}");
        pts
    }

    /// #47: OUTSIDE square: tangent arc lead-in / lead-out of the tool radius, plunge
    /// outside the part, nothing cut closer than the tool radius.
    #[test]
    fn entree_sortie_tangentes_exterieur() {
        for climb in [true, false] {
            let d = imp(&dxf(Some(4), &square(0.0, 0.0, 50.0)));
            let c = Common { climb, ..common() };
            let g = gen_imp(&import_tpl(), &c, &d);
            let pl = check_leads(&moves(&g), 3.0);
            assert_eq!(
                pl.len(),
                3,
                "one plunge per pass, at the entry: {}",
                g.text()
            );
            for (x, y) in pl {
                assert!(
                    sq_dist(x, y, 0.0, 50.0) > 3.0 + 2.9,
                    "climb {climb}: plunge ({x}, {y}) on the path"
                );
            }
            for (x, y) in cut_points(&g, "(CONTOUR") {
                assert!(
                    sq_dist(x, y, 0.0, 50.0) >= 3.0 - 1e-3,
                    "climb {climb}: cuts the part at ({x}, {y})"
                );
            }
            assert!(
                !g.warnings.iter().any(|w| w.contains("entrée")),
                "{:?}",
                g.warnings
            );
        }
    }

    /// #47: INSIDE square hole: the leads stay in the hole (the scrap), the tabs too.
    #[test]
    fn entree_sortie_interieur() {
        let (mut d, _, i) = plate_square_hole();
        d.tabs[i - 1] = 2;
        let g = gen_imp(&with_tabs(4, TabShape::Trapezoid), &common(), &d);
        let mv = moves(&g);
        let pl = check_leads(&mv, 3.0);
        assert_eq!(pl.len(), 6, "3 passes of the hole, 3 of the plate");
        assert!(
            pl.iter()
                .filter(|p| sq_dist(p.0, p.1, 30.0, 70.0) < -(3.0 + 2.9))
                .count()
                == 3,
            "entry of the hole well inside: {pl:?}"
        );
        for (x, y) in cut_points(&g, &format!("(CONTOUR {i} ")) {
            assert!(
                sq_dist(x, y, 30.0, 70.0) <= -3.0 + 1e-3,
                "cuts outside the hole at ({x}, {y})"
            );
        }
    }

    /// #47: a small hole gets a smaller lead arc; too small: no arc, plunge on the path and a note.
    #[test]
    fn entree_petit_trou() {
        let d = imp(&dxf(
            Some(4),
            &[square(0.0, 0.0, 50.0), circle(25.0, 25.0, 4.0)].concat(),
        ));
        let hole = d.roles.iter().position(|r| *r == Role::Inside).unwrap() + 1;
        let g = gen_imp(&import_tpl(), &common(), &d);
        let mv = moves(&g);
        // the arcs right after the plunges of the hole: radius under 1 (path radius 1)
        let hole_leads: Vec<f64> = mv
            .windows(2)
            .filter(|w| {
                w[0].g == 1
                    && w[0].a[0] == w[0].b[0]
                    && w[0].a[1] == w[0].b[1]
                    && w[0].b[2] < w[0].a[2]
                    && w[1].g >= 2
            })
            .map(|w| {
                let c = w[1].c.unwrap();
                (w[1].a[0] - c.0).hypot(w[1].a[1] - c.1)
            })
            .filter(|r| *r < 2.9)
            .collect();
        assert_eq!(
            hole_leads.len(),
            3,
            "smaller lead arcs in the hole: {}",
            g.text()
        );
        assert!(
            hole_leads.iter().all(|r| *r > 0.1 && *r <= 1.0 + 1e-3),
            "{hole_leads:?}"
        );
        for (x, y) in cut_points(&g, &format!("(CONTOUR {hole} ")) {
            assert!(
                (x - 25.0).hypot(y - 25.0) <= 1.0 + 1e-3,
                "cuts the hole wall at ({x}, {y})"
            );
        }
        assert!(
            !g.warnings.iter().any(|w| w.contains("entrée")),
            "{:?}",
            g.warnings
        );
        // Ø 6.5 with a tool Ø 6: no room for an arc
        let d = imp(&dxf(
            Some(4),
            &[square(0.0, 0.0, 50.0), circle(25.0, 25.0, 3.25)].concat(),
        ));
        let g = gen_imp(&import_tpl(), &common(), &d);
        assert!(
            g.warnings
                .iter()
                .any(|w| w.contains(&format!("contour {hole}")) && w.contains("entrée")),
            "{:?}",
            g.warnings
        );
        for (x, y) in cut_points(&g, &format!("(CONTOUR {hole} ")) {
            assert!(
                (x - 25.0).hypot(y - 25.0) <= 0.25 + 1e-3,
                "cuts the hole wall at ({x}, {y})"
            );
        }
    }

    fn helix(t: Template) -> Template {
        let mut t = t;
        if let Template::Import { descent, .. } = &mut t {
            *descent = Descent::Helix;
        }
        t
    }

    /// Feed moves of the program, arcs as short lines (mm), in order.
    fn feed_segs(g: &Generated) -> Vec<gcode::Seg> {
        gcode::analyze(&clean(g), 3000.0)
            .segs
            .into_iter()
            .filter(|s| !s.rapid)
            .collect()
    }

    /// #47 HELIX: OUTSIDE square, depth 3 in steps of 1: one plunge to the top at the
    /// entry, Z going down along the contour at most 1 per turn, one flat turn at -3,
    /// then the lead-out; nothing cut closer than the tool radius.
    #[test]
    fn descente_helice() {
        let d = imp(&dxf(Some(4), &square(0.0, 0.0, 50.0)));
        let g = gen_imp(&helix(import_tpl()), &common(), &d);
        let turn = 4.0 * 50.0 + 2.0 * std::f64::consts::PI * 3.0;
        let mv = moves(&g);
        let plunges: Vec<&Mv> = mv
            .iter()
            .filter(|m| m.g == 1 && m.a[0] == m.b[0] && m.a[1] == m.b[1] && m.b[2] < m.a[2])
            .collect();
        assert_eq!(plunges.len(), 1, "one plunge: {}", g.text());
        assert!(
            plunges[0].b[2].abs() < 1e-9
                && (sq_dist(plunges[0].b[0], plunges[0].b[1], 0.0, 50.0) - 3.0).abs() < 1e-3,
            "to the top, on the contour: no lead arc in HELIX (#55)"
        );
        let fs = feed_segs(&g);
        let (mut z, mut flat) = (0.0f64, 0.0);
        for sg in &fs {
            let (za, zb) = (sg.a[2] as f64, sg.b[2] as f64);
            let len = ((sg.b[0] - sg.a[0]) as f64).hypot((sg.b[1] - sg.a[1]) as f64);
            if len < 1e-9 {
                continue;
            }
            assert!(zb <= za + 1e-6, "Z goes down only: {:?} {:?}", sg.a, sg.b);
            assert!(
                za - zb <= len / turn + 1e-4,
                "at most step_z per turn: {:?} {:?}",
                sg.a,
                sg.b
            );
            assert!(zb >= -3.0 - 1e-6);
            if (za + 3.0).abs() < 1e-4 && (zb + 3.0).abs() < 1e-4 {
                flat += len;
            }
            z = zb;
        }
        assert!((z + 3.0).abs() < 1e-6, "ends at the depth");
        // the flat turn, no lead-out (#55)
        assert!((flat - turn).abs() < 0.1, "flat {flat} turn {turn}");
        let last = mv.iter().rposition(|m| m.g != 0).unwrap();
        assert!((mv[last].b[2] + 3.0).abs() < 1e-9, "ends at the bottom");
        for (x, y) in cut_points(&g, "(CONTOUR") {
            assert!(
                sq_dist(x, y, 0.0, 50.0) >= 3.0 - 1e-3,
                "cuts the part at ({x}, {y})"
            );
        }
    }

    /// #47 HELIX over tabs: where a tab is, Z never below its top (-2), with a ramp or a
    /// step; away from the tabs Z keeps going down.
    #[test]
    fn helice_et_attaches() {
        let d = tabbed(imp(&dxf(Some(4), &square(0.0, 0.0, 50.0))), 4);
        for shape in [TabShape::Rect, TabShape::Trapezoid] {
            let t = helix(with_tabs(4, shape));
            let g = gen_imp(&t, &common(), &d);
            let tabs = tab_points(&t, &common(), &d);
            assert_eq!(tabs.len(), 4);
            let near = |p: [f32; 3], w: f64| {
                tabs.iter()
                    .any(|(x, y)| (p[0] as f64 - x).hypot(p[1] as f64 - y) <= w)
            };
            let fs = feed_segs(&g);
            let mut ups = 0;
            let mut z_far = 0.0f64;
            for sg in &fs {
                for p in [sg.a, sg.b] {
                    if near(p, 2.5) {
                        assert!(
                            p[2] as f64 >= -2.0 - 1e-3,
                            "{shape:?}: under the tab top at {p:?}"
                        );
                    }
                }
                if sg.b[2] > sg.a[2] + 1e-4 {
                    ups += 1;
                    assert!(
                        sg.b[2] as f64 <= -2.0 + 1e-3,
                        "{shape:?}: up to the tab top only"
                    );
                }
                // far from the tabs (width + Ø + ramp), Z keeps going down
                if !near(sg.b, 5.5 + 1.0 + 0.5) {
                    assert!(
                        sg.b[2] as f64 <= z_far + 1e-4,
                        "{shape:?}: goes up away from a tab at {:?}",
                        sg.b
                    );
                    z_far = sg.b[2] as f64;
                }
            }
            assert!(ups >= 4, "{shape:?}: climbs over the tabs ({ups})");
            let plunges = fs
                .iter()
                .filter(|s| {
                    s.a[0] == s.b[0] && s.a[1] == s.b[1] && s.b[2] < s.a[2] - 1e-6 && s.a[2] > -1e-4
                })
                .count();
            assert_eq!(
                plunges, 1,
                "{shape:?}: one plunge from the top, then one helix"
            );
            if shape == TabShape::Rect {
                assert!(
                    fs.iter()
                        .filter(|s| s.b[2] > s.a[2] + 1e-4)
                        .all(|s| s.a[0] == s.b[0] && s.a[1] == s.b[1]),
                    "rectangular: straight up"
                );
            }
            // the last turn at -3 between the tabs
            assert!(fs
                .iter()
                .any(|s| (s.a[2] + 3.0).abs() < 1e-4 && (s.b[2] + 3.0).abs() < 1e-4));
        }
    }

    /// #47 HELIX: POCKET and ON LINE stay in passes, with a note.
    #[test]
    fn helice_poche_en_passes_note() {
        let ents = [square(0.0, 0.0, 50.0), line(10.0, 20.0, 40.0, 20.0)].concat();
        let d = imp(&dxf(Some(4), &ents));
        let g = gen_imp(&helix(import_tpl()), &common(), &d);
        assert!(
            g.warnings
                .iter()
                .any(|w| w.contains("HÉLICE") && w.contains("ON LINE")),
            "{:?}",
            g.warnings
        );
        let g = gen_imp(&import_tpl(), &common(), &d);
        assert!(
            !g.warnings.iter().any(|w| w.contains("HÉLICE")),
            "{:?}",
            g.warnings
        );
    }

    #[test]
    fn inserer_dans_un_programme() {
        let block: Vec<String> = [
            "(VPS poche)",
            "G21G90",
            "M3S1000",
            "G0X0Y0",
            "G1Z-1F100",
            "M5",
            "M30",
            "%",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let prog = "G21\nG0Z5\nG1X10F300\nM30";
        let (t, n) = insert_block(prog, &block, "poche", 3);
        let l: Vec<&str> = t.split('\n').collect();
        assert_eq!(n, 3);
        assert_eq!(l[3], "(--- VPS : poche ---)");
        assert_eq!(
            *l.last().unwrap(),
            "M30",
            "le M30 du programme reste à la fin"
        );
        assert_eq!(
            l.iter().filter(|x| x.contains("M30")).count(),
            1,
            "le M30 du bloc est retiré"
        );
        assert!(l.contains(&"M5"));
        let (t, n) = insert_block(prog, &block, "poche", 1);
        assert_eq!(n, 1);
        assert_eq!(t.split('\n').nth(1), Some("(--- VPS : poche ---)"));
        assert_eq!(t.split('\n').next_back(), Some("M30"));
        // empty program: the block alone
        let (t, _) = insert_block("", &block, "p", 0);
        assert!(t.starts_with("(--- VPS : p ---)"));
    }
}
