//! Settings and tool table, saved in ~/.config/grbl-sender/.

use crate::keys::KeyMap;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct ProbeParams {
    pub tip_d: f64,   // ball / tip diameter
    pub fast: f64,    // feed of the 1st probe (mm/min)
    pub slow: f64,    // feed of the 2nd, precise probe (mm/min)
    pub dist: f64,    // max probing distance
    pub backoff: f64, // back-off between the 2 probes
    pub clear: f64,   // Z clearance above the top
    pub depth: f64,   // depth below the top to probe the sides
    pub out: f64,     // XY clearance to go around an edge
    pub plate: f64,   // touch plate thickness (0 = 3D probe)
    pub dia_est: f64, // approximate diameter (bore / boss)
    pub wcs: usize,   // target work offset: 1 = G54 ... 6 = G59
}

impl Default for ProbeParams {
    fn default() -> Self {
        Self {
            tip_d: 2.0,
            fast: 150.0,
            slow: 25.0,
            dist: 15.0,
            backoff: 1.0,
            clear: 5.0,
            depth: 5.0,
            out: 15.0,
            plate: 0.0,
            dia_est: 20.0,
            wcs: 1,
        }
    }
}

/// Settings of a machine VANADIUM drives itself (Mach3 USB board), in the settings folder.
/// Its exports have the same extension (`.vnc` is taken: remote desktops, GibbsCAM).
pub const MACHINE_FILE: &str = "machine.vcnc";

/// Kind of machine (#40): it chooses the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MachineType {
    #[default]
    Mill,
    Plasma,
    /// X and Z, X shown in diameter (#16).
    Lathe,
}

impl MachineType {
    pub fn id(self) -> &'static str {
        match self {
            Self::Mill => "mill",
            Self::Plasma => "plasma",
            Self::Lathe => "lathe",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        [Self::Mill, Self::Plasma, Self::Lathe]
            .into_iter()
            .find(|m| m.id() == s)
    }

    /// Text kept in the board (`$I=`): at most 20 characters (FluidNC).
    pub fn board_text(self) -> String {
        format!("{BOARD_MARK}{}", self.id().to_uppercase())
    }

    pub fn from_board(s: &str) -> Option<Self> {
        Self::from_id(
            &s.trim()
                .to_uppercase()
                .strip_prefix(BOARD_MARK)?
                .to_lowercase(),
        )
    }

    pub fn name(self) -> String {
        match self {
            Self::Mill => crate::t!("FRAISEUSE", "MILL"),
            Self::Plasma => "PLASMA".into(),
            Self::Lathe => crate::t!("TOUR", "LATHE"),
        }
    }
}

const BOARD_MARK: &str = "VANADIUM:";

/// Boards already seen and their type (#40), in the data folder: `usb 2341:0043 ABC=plasma`.
pub type Machines = BTreeMap<String, MachineType>;

const MACHINES_FILE: &str = "machines.txt";

pub fn load_machines(dir: &Path) -> Machines {
    crate::shop::read_kv(&dir.join(MACHINES_FILE))
        .into_iter()
        .filter_map(|(k, v)| Some((k, MachineType::from_id(&v)?)))
        .collect()
}

pub fn save_machines(dir: &Path, m: &Machines) -> std::io::Result<()> {
    let t: String = m.iter().map(|(k, v)| format!("{k}={}\n", v.id())).collect();
    crate::shop::atomic_write(&dir.join(MACHINES_FILE), &t)
}

/// Plasma cut settings (#40), in mm, mm/min and s.
#[derive(Clone, Debug, PartialEq)]
pub struct CutParams {
    /// Width of the cut.
    pub kerf: f64,
    pub feed: f64,
    /// Torch height above the sheet and wait while piercing.
    pub pierce_h: f64,
    pub pierce_s: f64,
    /// Torch height above the sheet while cutting.
    pub cut_h: f64,
}

impl Default for CutParams {
    fn default() -> Self {
        Self {
            kerf: 1.5,
            feed: 2500.0,
            pierce_h: 3.8,
            pierce_s: 0.5,
            cut_h: 1.5,
        }
    }
}

/// One line of the plasma cut chart: a material and a thickness.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutRow {
    pub name: String,
    /// Sheet thickness, mm. 0: not filled in yet.
    pub thick: f64,
    /// Current to set on the plasma unit, a reminder only. 0: not filled in.
    pub amps: f64,
    pub p: CutParams,
}

impl CutRow {
    fn to_text(&self) -> String {
        let p = &self.p;
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            plain(&self.name),
            self.thick,
            self.amps,
            p.kerf,
            p.feed,
            p.pierce_h,
            p.pierce_s,
            p.cut_h
        )
    }

    /// None: damaged line. A cut value of 0 or less is refused by the generator: default.
    fn from_text(t: &str) -> Option<Self> {
        let (name, rest) = t.split_once('|')?;
        let v: Vec<f64> = rest
            .split('|')
            .map(|x| x.trim().parse().ok().filter(|v: &f64| v.is_finite()))
            .collect::<Option<_>>()?;
        let [thick, amps, kerf, feed, pierce_h, pierce_s, cut_h] = v[..] else {
            return None;
        };
        let d = CutParams::default();
        let pos = |v: f64, def: f64| if v > 0.0 { v } else { def };
        Some(Self {
            name: name.trim().into(),
            thick: thick.max(0.0),
            amps: amps.max(0.0),
            p: CutParams {
                kerf: pos(kerf, d.kerf),
                feed: pos(feed, d.feed),
                pierce_h: pos(pierce_h, d.pierce_h),
                pierce_s: pierce_s.max(0.0),
                cut_h: pos(cut_h, d.cut_h),
            },
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// None: never answered (asked at the connection), the interface is the mill's.
    pub machine: Option<MachineType>,
    /// Plasma cut chart, never empty, and its line in use.
    pub chart: Vec<CutRow>,
    pub cut_sel: usize,
    /// Lathe tools, never empty, and the one in place.
    pub turn_tools: Vec<TurnTool>,
    pub turn_sel: usize,
    /// None: no lathe tool measured.
    pub turn_zero: Option<TurnZero>,
    pub inch: bool,
    pub jog_feed: f64,
    /// GO TO (JOG page): stop this far (mm) inside the machine travel.
    pub goto_margin: f64,
    pub handle_feed: f64,
    /// Handwheel: delay without a click before the jog cancel (ms).
    pub handle_stop_ms: f64,
    /// Return from an operator pause: Z clearance above the pause point (mm),
    /// slow feed of the last Z approach (mm/min), spindle spin-up dwell (s).
    pub pause_clear: f64,
    pub pause_slow: f64,
    pub pause_dwell: f64,
    /// DRY RUN: last Z offset above the work zero (mm) (#31).
    pub dry_z: f64,
    pub tc_pos: [f64; 3],   // tool change position (machine, mm)
    pub safe_z: f64,        // safe machine Z (G53) for restarts
    pub z_ref: Option<f64>, // reference machine Z for TOOL OFFSET MEASURE
    pub env_min: [f64; 3],
    pub env_max: [f64; 3],
    /// Rotary axes A, B, C: continuous rotation (shown modulo 360°) or limited
    /// by software stops `rot_min` / `rot_max` (machine, degrees).
    pub rot_cont: [bool; 3],
    pub rot_min: [f64; 3],
    pub rot_max: [f64; 3],
    /// Screen density, points per mm (touch sizes: buttons >= 15 mm, 3 mm apart).
    /// 3.87 = the 58-point buttons of the interface are 15 mm.
    pub px_per_mm: f32,
    pub rapid: f64,
    pub rpm: f64,
    pub restart_clear: f64,
    pub parts: u64,
    pub last_dir: String,
    pub current_tool: u32,
    /// Automatic changer (#15): number of pockets, 0 = none.
    pub atc_pockets: u32,
    /// Empty pockets.
    pub atc_empty: Vec<u32>,
    /// Lengths: Some(true) = measured by the macro of the board, Some(false) = table.
    pub atc_board_h: Option<bool>,
    /// Length measured by the board for the tool in the spindle.
    pub atc_h: Option<f64>,
    /// Maximum time of a change (s).
    pub atc_timeout: f64,
    /// Change interrupted: the tool in the spindle is not known.
    pub atc_unknown: bool,
    /// M6 left to the controller when it has its own tool change (grblHAL TC);
    /// off: VANADIUM pauses the program and runs its tool change.
    pub m6_native: bool,
    /// Machine warm-up (WARM-UP macro) proposed at CYCLE START when on (#51),
    /// after this many hours without spindle; minutes per step ({STEP_S} of the macro).
    pub warmup_on: bool,
    pub warmup_after_h: f64,
    pub warmup_step_min: f64,
    /// VPS: warn when a HELIX hole helix is steeper than 3° (#70).
    pub vps_helix_warn: bool,
    pub probe: ProbeParams,
    /// Machine folder: LIST PROG programs.
    pub prog_dir: String,
    /// Shop data folder (counters, tool wear, history); empty = config folder.
    /// `VANADIUM_DATA` overrides it (read-only Pi).
    pub data_dir: String,
    /// Descriptions in English (buttons are always in English).
    pub english: bool,
    /// Lathe: X shown in diameter.
    pub lathe_dia: bool,
    /// Write the keyboard shortcut on buttons.
    pub show_keys: bool,
    /// Mode keys (EDIT, MEMORY...) in a column on the right instead of the left.
    pub nav_right: bool,
    /// Window on the whole screen (F11), also at the next start.
    pub fullscreen: bool,
    pub keys: KeyMap,
    /// POWER UP screen (homing) after each connection.
    pub power_up: bool,
    /// Last port and baud rate used (restored at startup).
    pub port: String,
    pub baud: u32,
    /// Address of a networked grblHAL board (NETWORK (TCP) port).
    pub tcp_addr: String,
    /// Machine travel read from the controller ($130-$132) on each connection.
    pub env_auto: bool,
    /// Spindle range (rpm); in AUTO, read from the controller ($30 max, $31 min).
    pub spindle_auto: bool,
    pub spindle_min: f64,
    pub spindle_max: f64,
    /// Next serial number engraved by `G47 P1` (#26).
    pub serial: u32,
    /// Last version started: its release notes are shown once at the first start of a new one (#50).
    pub seen_version: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            machine: None,
            chart: vec![CutRow::default()],
            cut_sel: 0,
            turn_tools: vec![
                TurnTool::new(1, TurnKind::Turn),
                TurnTool::new(2, TurnKind::Thread),
                TurnTool::new(3, TurnKind::Drill),
            ],
            turn_sel: 0,
            turn_zero: None,
            inch: false,
            jog_feed: 1000.0,
            goto_margin: 2.0,
            handle_feed: 600.0,
            handle_stop_ms: 100.0,
            pause_clear: 5.0,
            pause_slow: 100.0,
            pause_dwell: 3.0,
            dry_z: 10.0,
            tc_pos: [-2.0, -2.0, -2.0],
            safe_z: -2.0,
            z_ref: None,
            env_min: [-300.0, -300.0, -100.0],
            rot_cont: [true; 3],
            rot_min: [-360.0; 3],
            rot_max: [360.0; 3],
            px_per_mm: 58.0 / 15.0,
            env_max: [0.0, 0.0, 0.0],
            rapid: 3000.0,
            rpm: 12000.0,
            restart_clear: 5.0,
            parts: 0,
            last_dir: home().to_string_lossy().to_string(),
            current_tool: 0,
            atc_pockets: 0,
            atc_empty: vec![],
            atc_board_h: None,
            atc_h: None,
            atc_timeout: 180.0,
            atc_unknown: false,
            m6_native: false,
            warmup_on: true,
            warmup_after_h: 4.0,
            warmup_step_min: 2.0,
            vps_helix_warn: true,
            probe: ProbeParams::default(),
            prog_dir: default_prog_dir(),
            data_dir: String::new(),
            english: true,
            lathe_dia: true,
            show_keys: true,
            nav_right: false,
            fullscreen: false,
            keys: KeyMap::default(),
            power_up: true,
            port: String::new(),
            baud: 115200,
            tcp_addr: "192.168.5.1:23".into(),
            env_auto: true,
            spindle_auto: true,
            spindle_min: 0.0,
            spindle_max: 24000.0,
            serial: 1,
            seen_version: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub num: u32,
    pub desc: String,
    pub dia: f64,
    pub h: f64,
    /// Number of teeth (flutes).
    pub flutes: u32,
    /// Tool material (carbide, HSS...).
    pub material: String,
    /// Diameter wear (mm), added to the diameter for G41 / G42 (#32).
    pub dia_wear: f64,
    /// Length wear (mm), added to H for G43.1 (#32).
    pub h_wear: f64,
    /// Length of the flutes, and how far the tool sticks out of the collet nut (mm);
    /// 0: not given. For the simulation of the work plan.
    pub cut_len: f64,
    pub stick: f64,
}

impl Tool {
    /// Tool length applied with G43.1: H + length wear.
    pub fn length(&self) -> f64 {
        self.h + self.h_wear
    }
}

/// Lathe tools (#16), in their own table: the mill's cutters mean nothing on a lathe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TurnKind {
    Turn,
    Bore,
    Groove,
    Thread,
    Drill,
}

impl TurnKind {
    pub const ALL: [Self; 5] = [
        Self::Turn,
        Self::Bore,
        Self::Groove,
        Self::Thread,
        Self::Drill,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Turn => "turn",
            Self::Bore => "bore",
            Self::Groove => "groove",
            Self::Thread => "thread",
            Self::Drill => "drill",
        }
    }

    pub fn name(self) -> String {
        match self {
            Self::Turn => crate::t!("Tournage extérieur", "Turning"),
            Self::Bore => crate::t!("Alésage", "Boring"),
            Self::Groove => crate::t!("Gorge / tronçonnage", "Grooving / parting"),
            Self::Thread => crate::t!("Filetage", "Threading"),
            Self::Drill => crate::t!("Foret", "Drill"),
        }
    }

    /// What `TurnTool::size` is.
    pub fn size_name(self) -> String {
        match self {
            Self::Turn | Self::Bore => crate::t!("Rayon de bec", "Nose radius"),
            Self::Groove => crate::t!("Largeur", "Width"),
            Self::Thread => "Angle".into(),
            Self::Drill => crate::t!("Diamètre", "Diameter"),
        }
    }

    /// Size given when the kind is chosen.
    pub fn size(self) -> f64 {
        match self {
            Self::Turn | Self::Bore => 0.4,
            Self::Groove => 3.0,
            Self::Thread => 60.0,
            Self::Drill => 10.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TurnTool {
    pub num: u32,
    pub kind: TurnKind,
    /// mm, or degrees for a threading tool.
    pub size: f64,
    pub material: String,
    pub desc: String,
    /// Measured geometry, X (radius) and Z in mm: machine position of the work zero when
    /// this tool is in place. Only the difference between two tools means something in Z.
    pub geo: [Option<f64>; 2],
}

/// Lathe work zero: the tool it is right for, axis by axis (X, Z).
#[derive(Clone, Debug, PartialEq)]
pub struct TurnZero {
    /// Row of the work offset (0 = G54), and its X (radius) and Z in mm.
    pub wcs: usize,
    pub val: [f64; 2],
    pub num: [u32; 2],
    pub geo: [Option<f64>; 2],
}

fn opt_text(v: Option<f64>) -> String {
    v.map_or(String::new(), |v| v.to_string())
}

/// "" = None; anything else must be a number.
fn opt_num(t: &str) -> Option<Option<f64>> {
    match t {
        "" => Some(None),
        t => t.parse().ok().filter(|v: &f64| v.is_finite()).map(Some),
    }
}

impl TurnZero {
    fn to_text(&self) -> String {
        let (v, n, g) = (self.val, self.num, self.geo.map(opt_text));
        format!(
            "{}|{}|{}|{}|{}|{}|{}",
            self.wcs, v[0], v[1], n[0], n[1], g[0], g[1]
        )
    }

    fn from_text(t: &str) -> Option<Self> {
        let v: Vec<&str> = t.split('|').map(str::trim).collect();
        let [wcs, x, z, nx, nz, gx, gz] = v[..] else {
            return None;
        };
        Some(Self {
            wcs: wcs.parse().ok().filter(|n| *n < 9)?,
            val: [opt_num(x)??, opt_num(z)??],
            num: [nx.parse().ok()?, nz.parse().ok()?],
            geo: [opt_num(gx)?, opt_num(gz)?],
        })
    }
}

impl TurnTool {
    pub fn new(num: u32, kind: TurnKind) -> Self {
        Self {
            num,
            kind,
            size: kind.size(),
            material: "Carbure".into(),
            desc: String::new(),
            geo: [None; 2],
        }
    }

    fn to_text(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}",
            self.num,
            self.kind.id(),
            self.size,
            self.material,
            plain(&self.desc),
            opt_text(self.geo[0]),
            opt_text(self.geo[1])
        )
    }

    fn from_text(t: &str) -> Option<Self> {
        let v: Vec<&str> = t.split('|').map(str::trim).collect();
        // 0.2.1: no measure
        let (v, geo) = match v[..] {
            [.., x, z] if v.len() == 7 => (&v[..5], [opt_num(x)?, opt_num(z)?]),
            _ => (&v[..], [None; 2]),
        };
        let [num, kind, size, material, desc] = *v else {
            return None;
        };
        Some(Self {
            num: num.parse().ok()?,
            kind: TurnKind::ALL.into_iter().find(|k| k.id() == kind)?,
            size: size
                .parse()
                .ok()
                .filter(|v: &f64| v.is_finite() && *v >= 0.0)?,
            material: material.into(),
            desc: desc.into(),
            geo,
        })
    }
}

/// Text typed by hand, without the separators of the lists of settings.txt.
fn plain(t: &str) -> String {
    t.replace(['|', ';', '\n', '\r'], " ").trim().to_string()
}

/// Materials offered in the TOOL table.
pub const TOOL_MATERIALS: [&str; 6] = [
    "Carbure",
    "Carbure revêtu",
    "HSS",
    "HSS-Co (cobalt)",
    "Diamant (PCD)",
    "Autre",
];

/// Default programs folder: ~/grbl-programmes
pub fn default_prog_dir() -> String {
    home().join("grbl-programmes").to_string_lossy().to_string()
}

/// Home folder: HOME (Linux, macOS) or USERPROFILE (Windows).
pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn dir() -> PathBuf {
    home().join(".config").join("grbl-sender")
}

fn f3(v: &[f64; 3]) -> String {
    format!("{},{},{}", v[0], v[1], v[2])
}

fn p3(s: &str) -> Option<[f64; 3]> {
    let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

impl Settings {
    pub fn lathe(&self) -> bool {
        self.machine == Some(MachineType::Lathe)
    }

    /// Line of the cut chart in use.
    pub fn cut(&self) -> &CutRow {
        &self.chart[self.cut_sel.min(self.chart.len() - 1)]
    }

    /// Lathe tool in place.
    pub fn turn_tool(&self) -> &TurnTool {
        &self.turn_tools[self.turn_sel.min(self.turn_tools.len() - 1)]
    }

    pub fn plasma(&self) -> bool {
        self.machine == Some(MachineType::Plasma)
    }

    pub fn to_text(&self) -> String {
        let p = &self.probe;
        let z_ref = self.z_ref.map(|v| v.to_string()).unwrap_or_default();
        let mut s = format!(
            "inch={}\njog_feed={}\nhandle_feed={}\ntc_pos={}\nsafe_z={}\nz_ref={}\nenv_min={}\nenv_max={}\nrapid={}\nrpm={}\nrestart_clear={}\nparts={}\nlast_dir={}\ncurrent_tool={}\n\
             p_tip_d={}\np_fast={}\np_slow={}\np_dist={}\np_backoff={}\np_clear={}\np_depth={}\np_out={}\np_plate={}\np_dia_est={}\np_wcs={}\n",
            self.inch, self.jog_feed, self.handle_feed, f3(&self.tc_pos), self.safe_z, z_ref,
            f3(&self.env_min), f3(&self.env_max), self.rapid, self.rpm, self.restart_clear, self.parts,
            self.last_dir, self.current_tool, p.tip_d, p.fast, p.slow, p.dist, p.backoff, p.clear,
            p.depth, p.out, p.plate, p.dia_est, p.wcs
        );
        s += &format!(
            "prog_dir={}\nenglish={}\nshow_keys={}\ngoto_margin={}\nnav_right={}\nfullscreen={}\n",
            self.prog_dir,
            self.english,
            self.show_keys,
            self.goto_margin,
            self.nav_right,
            self.fullscreen
        );
        s += &format!(
            "handle_stop_ms={}\nm6_native={}\ndata_dir={}\n",
            self.handle_stop_ms, self.m6_native, self.data_dir
        );
        s += &format!(
            "warmup_on={}\nwarmup_after_h={}\nwarmup_step_min={}\n",
            self.warmup_on, self.warmup_after_h, self.warmup_step_min
        );
        s += &format!(
            "pause_clear={}\npause_slow={}\npause_dwell={}\ndry_z={}\n",
            self.pause_clear, self.pause_slow, self.pause_dwell, self.dry_z
        );
        s += &format!("power_up={}\nport={}\nbaud={}\ntcp_addr={}\nenv_auto={}\nspindle_auto={}\nspindle_min={}\nspindle_max={}\n", self.power_up, self.port, self.baud, self.tcp_addr, self.env_auto, self.spindle_auto, self.spindle_min, self.spindle_max);
        let b3 = |v: &[bool; 3]| format!("{},{},{}", v[0], v[1], v[2]);
        s += &format!(
            "rot_cont={}\nrot_min={}\nrot_max={}\npx_per_mm={}\n",
            b3(&self.rot_cont),
            f3(&self.rot_min),
            f3(&self.rot_max),
            self.px_per_mm
        );
        s += &format!(
            "serial={}\nseen_version={}\nvps_helix_warn={}\n",
            self.serial, self.seen_version, self.vps_helix_warn
        );
        s += &format!(
            "atc_pockets={}\natc_empty={}\natc_board_h={}\natc_h={}\natc_timeout={}\natc_unknown={}\nlathe_dia={}\nmachine_type={}\ncut_sel={}\ncut_chart={}\nturn_zero={}\nturn_sel={}\nturn_tools={}\n",
            self.atc_pockets,
            self.atc_empty
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(","),
            self.atc_board_h.map_or(String::new(), |v| v.to_string()),
            self.atc_h.map_or(String::new(), |v| v.to_string()),
            self.atc_timeout,
            self.atc_unknown,
            self.lathe_dia,
            self.machine.map_or("", MachineType::id),
            self.cut_sel,
            self.chart
                .iter()
                .map(CutRow::to_text)
                .collect::<Vec<_>>()
                .join(";"),
            self.turn_zero
                .as_ref()
                .map_or(String::new(), TurnZero::to_text),
            self.turn_sel,
            self.turn_tools
                .iter()
                .map(TurnTool::to_text)
                .collect::<Vec<_>>()
                .join(";")
        );
        s += &self.keys.to_text();
        s
    }

    pub fn from_text(t: &str) -> Self {
        let m: HashMap<&str, &str> = t
            .lines()
            .filter_map(|l| l.split_once('='))
            .map(|(k, v)| (k.trim(), v.trim()))
            .collect();
        let d = Self::default();
        let f = |k: &str, def: f64| m.get(k).and_then(|v| v.parse().ok()).unwrap_or(def);
        let v3 = |k: &str, def: [f64; 3]| m.get(k).and_then(|v| p3(v)).unwrap_or(def);
        let dp = ProbeParams::default();
        let mut chart: Vec<CutRow> = m.get("cut_chart").map_or(vec![], |v| {
            v.split(';').filter_map(CutRow::from_text).collect()
        });
        if chart.is_empty() {
            // 0.2.0: one set of cut settings, it becomes the first line
            let p = CutParams::default();
            chart.extend(CutRow::from_text(&format!(
                "|0|0|{}|{}|{}|{}|{}",
                f("cut_kerf", p.kerf),
                f("cut_feed", p.feed),
                f("cut_pierce_h", p.pierce_h),
                f("cut_pierce_s", p.pierce_s),
                f("cut_h", p.cut_h)
            )));
        }
        if chart.is_empty() {
            chart.push(CutRow::default());
        }
        let turn_tools = m
            .get("turn_tools")
            .map(|v| v.split(';').filter_map(TurnTool::from_text).collect())
            .filter(|v: &Vec<_>| !v.is_empty())
            .unwrap_or(d.turn_tools);
        Self {
            turn_sel: (f("turn_sel", 0.0).max(0.0) as usize).min(turn_tools.len() - 1),
            turn_tools,
            turn_zero: m.get("turn_zero").and_then(|v| TurnZero::from_text(v)),
            machine: m.get("machine_type").and_then(|v| MachineType::from_id(v)),
            cut_sel: (f("cut_sel", 0.0).max(0.0) as usize).min(chart.len() - 1),
            chart,
            inch: m.get("inch").map(|v| *v == "true").unwrap_or(d.inch),
            jog_feed: f("jog_feed", d.jog_feed),
            goto_margin: f("goto_margin", d.goto_margin),
            handle_feed: f("handle_feed", d.handle_feed),
            handle_stop_ms: f("handle_stop_ms", d.handle_stop_ms).clamp(20.0, 1000.0),
            pause_clear: f("pause_clear", d.pause_clear).max(0.0),
            pause_slow: f("pause_slow", d.pause_slow).max(1.0),
            pause_dwell: f("pause_dwell", d.pause_dwell).max(0.0),
            dry_z: Some(f("dry_z", d.dry_z))
                .filter(|v| *v > 0.0)
                .unwrap_or(d.dry_z),
            tc_pos: v3("tc_pos", d.tc_pos),
            safe_z: f("safe_z", d.safe_z),
            z_ref: m.get("z_ref").and_then(|v| v.parse().ok()),
            env_min: v3("env_min", d.env_min),
            rot_cont: m
                .get("rot_cont")
                .map(|v| {
                    v.split(',')
                        .map(|x| x.trim() != "false")
                        .collect::<Vec<_>>()
                })
                .filter(|v| v.len() == 3)
                .map_or(d.rot_cont, |v| [v[0], v[1], v[2]]),
            rot_min: v3("rot_min", d.rot_min),
            rot_max: v3("rot_max", d.rot_max),
            px_per_mm: (f("px_per_mm", d.px_per_mm as f64) as f32).clamp(1.0, 20.0),
            env_max: v3("env_max", d.env_max),
            rapid: f("rapid", d.rapid),
            rpm: f("rpm", d.rpm),
            restart_clear: f("restart_clear", d.restart_clear),
            parts: m.get("parts").and_then(|v| v.parse().ok()).unwrap_or(0),
            last_dir: m
                .get("last_dir")
                .map(|v| v.to_string())
                .unwrap_or(d.last_dir),
            atc_pockets: f("atc_pockets", 0.0).clamp(0.0, 32.0) as u32,
            atc_empty: m.get("atc_empty").map_or(vec![], |v| {
                v.split(',').filter_map(|x| x.trim().parse().ok()).collect()
            }),
            atc_board_h: m.get("atc_board_h").and_then(|v| v.parse().ok()),
            atc_h: m.get("atc_h").and_then(|v| v.parse().ok()),
            atc_timeout: f("atc_timeout", d.atc_timeout).clamp(10.0, 900.0),
            atc_unknown: m.get("atc_unknown").is_some_and(|v| *v == "true"),
            current_tool: m
                .get("current_tool")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            m6_native: m.get("m6_native").is_some_and(|v| *v == "true"),
            data_dir: m.get("data_dir").map(|v| v.to_string()).unwrap_or_default(),
            // older files: warmup_after_h=0 meant "never" (#51)
            warmup_on: m
                .get("warmup_on")
                .map_or(f("warmup_after_h", 1.0) > 0.0, |v| *v != "false"),
            warmup_after_h: Some(f("warmup_after_h", d.warmup_after_h))
                .filter(|h| *h > 0.0)
                .unwrap_or(d.warmup_after_h),
            warmup_step_min: f("warmup_step_min", d.warmup_step_min).max(0.05),
            vps_helix_warn: m
                .get("vps_helix_warn")
                .map(|v| *v != "false")
                .unwrap_or(true),
            lathe_dia: m.get("lathe_dia").is_none_or(|v| *v != "false"),
            english: m.get("english").map(|v| *v != "false").unwrap_or(true),
            show_keys: m.get("show_keys").map(|v| *v == "true").unwrap_or(true),
            nav_right: m.get("nav_right").map(|v| *v == "true").unwrap_or(false),
            fullscreen: m.get("fullscreen").is_some_and(|v| *v == "true"),
            keys: KeyMap::from_lines(|k| m.get(k).copied()),
            power_up: m.get("power_up").map(|v| *v != "false").unwrap_or(true),
            port: m.get("port").map(|v| v.to_string()).unwrap_or_default(),
            baud: m.get("baud").and_then(|v| v.parse().ok()).unwrap_or(115200),
            env_auto: m.get("env_auto").map(|v| *v != "false").unwrap_or(true),
            spindle_auto: m.get("spindle_auto").map(|v| *v != "false").unwrap_or(true),
            spindle_min: f("spindle_min", d.spindle_min),
            spindle_max: f("spindle_max", d.spindle_max),
            serial: m
                .get("serial")
                .and_then(|v| v.parse().ok())
                .unwrap_or(d.serial),
            seen_version: m
                .get("seen_version")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            tcp_addr: m
                .get("tcp_addr")
                .filter(|v| !v.is_empty())
                .map(|v| v.to_string())
                .unwrap_or_else(|| "192.168.5.1:23".into()),
            prog_dir: m
                .get("prog_dir")
                .filter(|v| !v.is_empty())
                .map(|v| v.to_string())
                .unwrap_or(d.prog_dir.clone()),
            probe: ProbeParams {
                tip_d: f("p_tip_d", dp.tip_d),
                fast: f("p_fast", dp.fast),
                slow: f("p_slow", dp.slow),
                dist: f("p_dist", dp.dist),
                backoff: f("p_backoff", dp.backoff),
                clear: f("p_clear", dp.clear),
                depth: f("p_depth", dp.depth),
                out: f("p_out", dp.out),
                plate: f("p_plate", dp.plate),
                dia_est: f("p_dia_est", dp.dia_est),
                wcs: m.get("p_wcs").and_then(|v| v.parse().ok()).unwrap_or(1),
            },
        }
    }
}

pub fn default_tools() -> Vec<Tool> {
    vec![
        Tool {
            num: 1,
            desc: "Fraise 1/4 po".into(),
            dia: 6.35,
            h: 0.0,
            flutes: 2,
            material: "Carbure".into(),
            dia_wear: 0.0,
            h_wear: 0.0,
            cut_len: 0.0,
            stick: 0.0,
        },
        Tool {
            num: 2,
            desc: "Fraise 1/8 po".into(),
            dia: 3.175,
            h: 0.0,
            flutes: 2,
            material: "Carbure".into(),
            dia_wear: 0.0,
            h_wear: 0.0,
            cut_len: 0.0,
            stick: 0.0,
        },
        Tool {
            num: 3,
            desc: "Foret à centrer 90°".into(),
            dia: 6.0,
            h: 0.0,
            flutes: 2,
            material: "HSS".into(),
            dia_wear: 0.0,
            h_wear: 0.0,
            cut_len: 0.0,
            stick: 0.0,
        },
    ]
}

/// One line per tool: `num;dia;h;teeth;material;dia_wear;h_wear;description`, then
/// `vps;num;cut_len;stick` for the lengths given: older versions skip those lines.
pub fn tools_to_text(tools: &[Tool]) -> String {
    let clean = |t: &str| t.replace([';', '\n'], " ");
    tools
        .iter()
        .map(|t| {
            format!(
                "{};{};{};{};{};{};{};{}\n",
                t.num,
                t.dia,
                t.h,
                t.flutes,
                clean(&t.material),
                t.dia_wear,
                t.h_wear,
                clean(&t.desc)
            )
        })
        .chain(
            tools
                .iter()
                .filter(|t| t.cut_len > 0.0 || t.stick > 0.0)
                .map(|t| format!("vps;{};{};{}\n", t.num, t.cut_len, t.stick)),
        )
        .collect()
}

/// Also reads the formats without wear (`num;dia;h;teeth;material;description`, wear 0)
/// and the old 4-field one (`num;dia;h;description`).
pub fn tools_from_text(t: &str) -> Vec<Tool> {
    let mut tools: Vec<Tool> = t
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            let num = f.first()?.trim().parse().ok()?;
            let dia = f.get(1)?.trim().parse().ok()?;
            let h = f.get(2)?.trim().parse().ok()?;
            let new_fmt = f.len() >= 6 && f[3].trim().parse::<u32>().is_ok();
            // the description never has a ';': 8 fields = with the wear (#32)
            let wear = (f.len() == 8)
                .then(|| {
                    Some((
                        f[5].trim().parse::<f64>().ok()?,
                        f[6].trim().parse::<f64>().ok()?,
                    ))
                })
                .flatten();
            Some(if new_fmt {
                let (dia_wear, h_wear, desc) = match wear {
                    Some((d, w)) => (d, w, f[7].to_string()),
                    _ => (0.0, 0.0, f[5..].join(" ")),
                };
                Tool {
                    num,
                    dia,
                    h,
                    flutes: f[3].trim().parse().unwrap_or(2),
                    material: f[4].trim().to_string(),
                    desc,
                    dia_wear,
                    h_wear,
                    cut_len: 0.0,
                    stick: 0.0,
                }
            } else {
                Tool {
                    num,
                    dia,
                    h,
                    flutes: 2,
                    material: "Carbure".into(),
                    desc: f.get(3..).map(|r| r.join(" ")).unwrap_or_default(),
                    dia_wear: 0.0,
                    h_wear: 0.0,
                    cut_len: 0.0,
                    stick: 0.0,
                }
            })
        })
        .collect();
    for l in t.lines().filter_map(|l| l.strip_prefix("vps;")) {
        let v: Vec<f64> = l.split(';').filter_map(|v| v.trim().parse().ok()).collect();
        let [num, cut, stick] = v[..] else { continue };
        if let Some(t) = tools.iter_mut().find(|t| t.num as f64 == num) {
            (t.cut_len, t.stick) = (cut.max(0.0), stick.max(0.0));
        }
    }
    tools
}

/// Full text used to know whether to save again.
pub fn snapshot(s: &Settings, tools: &[Tool]) -> String {
    format!("{}\n---\n{}", s.to_text(), tools_to_text(tools))
}

/// Settings, tool table, and true when tools.txt gave no tool (kept aside as
/// [`UNREADABLE_TOOLS`], the default table is used).
pub fn load() -> (Settings, Vec<Tool>, bool) {
    load_from(&dir())
}

/// Copy of a tools.txt that gave no tool.
pub const UNREADABLE_TOOLS: &str = "tools-illisible.txt";

/// Reads a text file even with a stray non-UTF-8 byte (edited with a Windows editor
/// in another encoding): only that character is lost, not the whole file.
pub fn read_lossy(p: &Path) -> Option<String> {
    std::fs::read(p)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

pub fn load_from(d: &Path) -> (Settings, Vec<Tool>, bool) {
    let s = read_lossy(&d.join("settings.txt"))
        .map(|t| Settings::from_text(&t))
        .unwrap_or_default();
    let file = d.join("tools.txt");
    let mut lost = false;
    let tools = match read_lossy(&file).map(|t| tools_from_text(&t)) {
        Some(v) if !v.is_empty() => v,
        found => {
            // a table that gives no tool is kept aside: the defaults are saved over it
            // a few seconds later, the operator's lengths would be lost
            if found.is_some() {
                lost = std::fs::copy(&file, d.join(UNREADABLE_TOOLS)).is_ok();
            }
            default_tools()
        }
    };
    (s, tools, lost)
}

pub fn save(s: &Settings, tools: &[Tool]) -> std::io::Result<()> {
    let d = dir();
    std::fs::create_dir_all(&d)?;
    // atomic: a power cut never leaves a half-written file
    crate::shop::atomic_write(&d.join("settings.txt"), &s.to_text())?;
    crate::shop::atomic_write(&d.join("tools.txt"), &tools_to_text(tools))
}

/// Macro edited by the user (~/.config/grbl-sender/macros/<name>.nc), or None.
pub fn load_macro(name: &str) -> Option<String> {
    read_lossy(&dir().join("macros").join(format!("{name}.nc")))
}

pub fn save_macro(name: &str, text: &str) -> std::io::Result<()> {
    let d = dir().join("macros");
    crate::shop::atomic_write(&d.join(format!("{name}.nc")), text)
}

/// Custom macros M100-M199 (#19) found in the macros folder.
pub fn load_user_macros() -> std::collections::BTreeMap<u32, crate::core::usermacro::UserMacro> {
    use crate::core::usermacro::{from_file, num_of_id};
    let mut out = std::collections::BTreeMap::new();
    let Ok(rd) = std::fs::read_dir(dir().join("macros")) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Some(n) = p.file_stem().and_then(|s| s.to_str()).and_then(num_of_id) else {
            continue;
        };
        if p.extension().is_some_and(|x| x == "nc") {
            if let Some(t) = read_lossy(&p) {
                out.insert(n, from_file(n, &t));
            }
        }
    }
    out
}

/// Goes back to the default macro.
pub fn delete_macro(name: &str) -> std::io::Result<()> {
    let p = dir().join("macros").join(format!("{name}.nc"));
    if p.exists() {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::field_reassign_with_default)] // one field per line reads better here
    fn aller_retour() {
        let mut s = Settings::default();
        s.inch = true;
        s.z_ref = Some(-12.5);
        s.tc_pos = [-1.0, -2.0, -3.0];
        s.probe.wcs = 3;
        s.prog_dir = "/tmp/progs".into();
        s.english = false;
        s.show_keys = false;
        s.nav_right = true;
        s.fullscreen = true;
        s.dry_z = 12.5;
        s.serial = 42;
        s.seen_version = "0.1.8".into();
        s.warmup_on = false;
        s.vps_helix_warn = false;
        s.machine = Some(MachineType::Plasma);
        s.chart[0].p.kerf = 1.2;
        s.chart[0].p.pierce_s = 0.0;
        s.chart.push(CutRow {
            name: "Acier = doux".into(),
            thick: 6.35,
            amps: 45.0,
            p: CutParams::default(),
        });
        s.cut_sel = 1;
        s.turn_tools.remove(0);
        s.turn_tools[1].desc = "HSS = bleu".into();
        s.turn_tools[1].size = 8.5;
        s.turn_sel = 1;
        s.turn_tools[0].geo = [None, Some(-12.25)];
        s.turn_zero = Some(TurnZero {
            wcs: 1,
            val: [-150.5, -50.0],
            num: [3, 2],
            geo: [None, Some(-12.25)],
        });
        s.keys.set(
            crate::keys::Action::CycleStart,
            0,
            crate::keys::Combo::parse("Ctrl+Enter"),
        );
        assert_eq!(Settings::from_text(&s.to_text()), s);
        let t = default_tools();
        assert_eq!(tools_from_text(&tools_to_text(&t)), t);
    }

    /// Old settings with warmup_after_h=0 ("never") load as OFF (#51).
    #[test]
    fn ancien_rechauffement_zero() {
        let s = Settings::from_text("warmup_after_h=0\nwarmup_step_min=2\n");
        assert!(!s.warmup_on);
        assert!(
            s.warmup_after_h > 0.0,
            "back to the default delay for when it is turned on"
        );
        assert!(Settings::from_text("warmup_after_h=6\n").warmup_on);
        assert!(Settings::from_text("").warmup_on, "on by default");
    }

    /// #70: the VPS helix slope warning is on in an older file without the field.
    #[test]
    fn ancien_avertissement_helice() {
        assert!(Settings::from_text("warmup_on=true\n").vps_helix_warn);
        assert!(!Settings::from_text("vps_helix_warn=false\n").vps_helix_warn);
    }

    /// #40: an older file (or an unknown value) has no type: mill interface, question asked.
    #[test]
    fn ancien_fichier_fraiseuse() {
        for t in ["inch=false\n", "machine_type=\n", "machine_type=robot\n"] {
            let s = Settings::from_text(t);
            assert_eq!(s.machine, None, "{t}");
            assert_eq!(s.machine.unwrap_or_default(), MachineType::Mill);
            assert!(!s.plasma());
        }
        let s = Settings::from_text("machine_type=lathe\ncut_kerf=0\n");
        assert_eq!(s.machine, Some(MachineType::Lathe));
        assert!(!s.plasma(), "lathe: mill interface for now (#16)");
        assert_eq!(s.cut().p, CutParams::default());
    }

    /// The single set of 0.2.0 becomes the first line; a damaged file never empties the chart.
    #[test]
    fn charte_de_coupe() {
        let s = Settings::from_text("cut_kerf=1.1\ncut_feed=900\ncut_pierce_s=0\n");
        assert_eq!((s.chart.len(), s.cut_sel), (1, 0));
        let p = &s.cut().p;
        assert_eq!((p.kerf, p.feed, p.pierce_s), (1.1, 900.0, 0.0));
        assert_eq!(p.cut_h, CutParams::default().cut_h);

        let t =
            "cut_sel=9\ncut_chart=Acier|3|45|1.5|2500|3.8|0.5|1.5;abîmé|3;Alu|6|45|0|NaN|1|1|1\n";
        let s = Settings::from_text(t);
        assert_eq!(s.chart.len(), 1, "damaged lines dropped");
        assert_eq!((s.cut_sel, s.cut().thick), (0, 3.0));
        for t in ["cut_chart=\n", "cut_chart=;;\n", "cut_kerf=inf\n"] {
            assert_eq!(Settings::from_text(t).chart, [CutRow::default()], "{t}");
        }
        let s = Settings::from_text("turn_sel=7\nturn_tools=4|drill|8.5|HSS|;5|laser|1|HSS|;x\n");
        assert_eq!((s.turn_tools.len(), s.turn_tool().num), (1, 4));
        assert_eq!(Settings::from_text("turn_tools=;\n").turn_tools.len(), 3);
        // a name can't break the file
        let mut s = Settings::default();
        s.chart[0].name = "a|b;c\nd".into();
        assert_eq!(Settings::from_text(&s.to_text()).chart[0].name, "a b c d");
    }

    #[test]
    fn machines_connues() {
        use MachineType::{Lathe, Mill, Plasma};
        for m in [Mill, Plasma, Lathe] {
            assert!(m.board_text().len() <= 20, "FluidNC limit");
            assert_eq!(MachineType::from_board(&m.board_text()), Some(m));
        }
        assert_eq!(MachineType::from_board("MA MACHINE"), None);
        let d = std::env::temp_dir().join(format!("vanadium-machines-{}", std::process::id()));
        let m: Machines = [("usb 2341:0043 A1".into(), Plasma), ("sim X".into(), Mill)].into();
        save_machines(&d, &m).unwrap();
        assert_eq!(load_machines(&d), m);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ancien_format_outils() {
        let v = tools_from_text("1;6.35;0.5;Fraise 1/4 po 2 dents\n2;3;0;\n");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].desc, "Fraise 1/4 po 2 dents");
        assert_eq!((v[0].flutes, v[0].material.as_str()), (2, "Carbure"));
        assert!((v[0].h - 0.5).abs() < 1e-12);
        let mut n = v[0].clone();
        n.flutes = 4;
        n.material = "HSS".into();
        assert_eq!(tools_from_text(&tools_to_text(&[n.clone()])), vec![n]);
    }

    /// Wear (#32): saved, read back, 0 in a file without it; G43.1 = H + length wear.
    #[test]
    fn usure_outils() {
        let v = tools_from_text("1;6;0.5;2;Carbure;Fraise 6\n");
        assert_eq!(
            (v[0].dia_wear, v[0].h_wear, v[0].desc.as_str()),
            (0.0, 0.0, "Fraise 6")
        );
        let mut t = v[0].clone();
        t.dia_wear = -0.05;
        t.h_wear = 0.02;
        let old = tools_to_text(&[t.clone()]);
        (t.cut_len, t.stick) = (18.0, 32.5);
        let new = tools_to_text(&[t.clone()]);
        assert_eq!(
            new,
            format!("{old}vps;1;18;32.5\n"),
            "the line of the tool is the same"
        );
        assert_eq!(
            tools_from_text(&tools_to_text(&[t.clone()])),
            vec![t.clone()]
        );
        assert!((t.length() - 0.52).abs() < 1e-12);
        // description with numbers only: still the 6-field format
        let v = tools_from_text("2;3;0;2;HSS;12\n");
        assert_eq!((v[0].desc.as_str(), v[0].dia_wear), ("12", 0.0));
    }

    /// Vérifs 2026-12-05: a tools.txt with a byte from another encoding is read (only that
    /// character is lost); a table that gives no tool is kept aside before the defaults are
    /// saved over it.
    #[test]
    fn table_d_outils_abimee() {
        let d = std::env::temp_dir().join(format!("vanadium-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut b = b"1;6;42.5;3;Carbure;0;0;Fraise ".to_vec();
        b.push(0xE9); // é in Latin-1
        b.extend_from_slice(b"bauche\n");
        std::fs::write(d.join("tools.txt"), &b).unwrap();
        let (_, t, lost) = load_from(&d);
        assert!(!lost);
        assert_eq!((t.len(), t[0].h), (1, 42.5));
        std::fs::write(d.join("tools.txt"), "n'importe quoi\n").unwrap();
        let (_, t, lost) = load_from(&d);
        assert!(lost);
        assert_eq!(t, default_tools());
        assert!(d.join(UNREADABLE_TOOLS).is_file());
        // no file at all: first start, nothing to keep
        let _ = std::fs::remove_file(d.join("tools.txt"));
        assert!(!load_from(&d).2);
        let _ = std::fs::remove_dir_all(&d);
    }
}
