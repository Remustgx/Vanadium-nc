//! Shop data: part counters, timers, tool wear, maintenance, history.
//!
//! Kept in the data folder (`VANADIUM_DATA`, else SETTING, else the config
//! folder), written atomically: a temporary file, then a rename, so a power
//! cut during a write leaves the previous file intact.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Environment variable that forces the data folder (read-only Pi: a writable partition).
pub const DATA_ENV: &str = "VANADIUM_DATA";

/// Data folder: `VANADIUM_DATA`, else the folder chosen in SETTING, else the config folder.
pub fn data_dir(setting: &str) -> PathBuf {
    if let Some(v) = std::env::var_os(DATA_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(v);
    }
    if !setting.trim().is_empty() {
        return PathBuf::from(setting.trim());
    }
    crate::config::dir()
}

fn tmp_of(path: &Path) -> PathBuf {
    let mut n = path
        .file_name()
        .map(|f| f.to_os_string())
        .unwrap_or_default();
    n.push(".tmp");
    path.with_file_name(n)
}

/// Writes the temporary file next to `path` (flushed to the disk).
fn write_tmp(path: &Path, text: &str) -> std::io::Result<PathBuf> {
    use std::io::Write;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = tmp_of(path);
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    Ok(tmp)
}

/// Atomic write: the file is either the old one or the new one, never half written.
/// Like a plain write, it follows a link, refuses a read-only file and keeps its rights.
pub fn atomic_write(path: &Path, text: &str) -> std::io::Result<()> {
    let path = &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let old = std::fs::metadata(path).ok().map(|m| m.permissions());
    if old.as_ref().is_some_and(|p| p.readonly()) {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let tmp = write_tmp(path, text)?;
    if let Some(p) = old {
        let _ = std::fs::set_permissions(&tmp, p);
    }
    std::fs::rename(&tmp, path)?;
    // the rename itself on the disk (Linux)
    #[cfg(unix)]
    if let Some(d) = path.parent() {
        if let Ok(f) = std::fs::File::open(d) {
            let _ = f.sync_all();
        }
    }
    Ok(())
}

/// Copy kept of a data file that can't be read ("atelier.txt" → "atelier-illisible.txt"):
/// the new one is saved over it within a minute.
pub fn unreadable_of(path: &Path) -> PathBuf {
    let part = |s: Option<&std::ffi::OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
    path.with_file_name(format!(
        "{}-illisible.{}",
        part(path.file_stem()),
        part(path.extension())
    ))
}

/// Reads a key=value file (a leftover temporary file of a cut write is ignored).
pub fn read_kv(path: &Path) -> BTreeMap<String, String> {
    crate::config::read_lossy(path)
        .unwrap_or_default()
        .lines()
        // the name of a program may hold a '=', its count never does
        .filter_map(|l| match l.starts_with("prog.") {
            true => l.rsplit_once('='),
            false => l.split_once('='),
        })
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// Local date and time for the history: "2026-11-27 14:05:09".
pub fn now_local() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Seconds as "12 h 05 min" (counters) or "3 min 20 s" (short times).
pub fn fmt_hours(s: f64) -> String {
    let s = s.max(0.0) as u64;
    let (h, m) = (s / 3600, (s % 3600) / 60);
    if h > 0 {
        format!("{h} h {m:02} min")
    } else {
        format!("{m} min {:02} s", s % 60)
    }
}

/// Counters and timers of the shop (atelier.txt).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shop {
    /// Parts made (M30 / M2 reached normally), all programs.
    pub parts: u64,
    /// Parts by program name.
    pub by_prog: BTreeMap<String, u64>,
    /// Batch goal (0 = none) and parts of the current batch: CYCLE START stops at the goal.
    pub goal: u64,
    pub batch: u64,
    /// Total times (s): spindle on, connected (powered), machining (program running).
    pub spindle_s: f64,
    pub power_s: f64,
    pub cut_s: f64,
    /// Last time the spindle turned (Unix seconds, 0 = never).
    pub last_spindle: i64,
    /// Wear of each tool (by number).
    pub tools: BTreeMap<u32, ToolLife>,
    /// Maintenance reminders (the defaults are put once, then the operator's list).
    pub maint: Vec<Maint>,
    pub maint_init: bool,
}

/// What a maintenance interval counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    SpindleHours,
    PowerHours,
    CutHours,
    Days,
}

impl Basis {
    pub const ALL: [Basis; 4] = [
        Basis::SpindleHours,
        Basis::PowerHours,
        Basis::CutHours,
        Basis::Days,
    ];
    fn key(self) -> &'static str {
        match self {
            Basis::SpindleHours => "spindle",
            Basis::PowerHours => "power",
            Basis::CutHours => "cut",
            Basis::Days => "days",
        }
    }
    fn from_key(k: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|b| b.key() == k)
            .unwrap_or(Basis::CutHours)
    }
    pub fn label(self) -> String {
        match self {
            Basis::SpindleHours => crate::t!("heures de broche", "spindle hours"),
            Basis::PowerHours => crate::t!("heures sous tension", "powered hours"),
            Basis::CutHours => crate::t!("heures d'usinage", "machining hours"),
            Basis::Days => crate::t!("jours", "days"),
        }
    }
}

/// A maintenance reminder: due every `interval` (hours or days) of `basis`.
#[derive(Clone, Debug, PartialEq)]
pub struct Maint {
    pub name: String,
    pub basis: Basis,
    pub interval: f64,
    pub instructions: String,
    /// Counter at the last "done": seconds of the basis, or Unix seconds for days.
    pub last: f64,
}

impl Shop {
    /// Current value of a basis (seconds, or Unix seconds for days).
    fn basis_now(&self, b: Basis, now: i64) -> f64 {
        match b {
            Basis::SpindleHours => self.spindle_s,
            Basis::PowerHours => self.power_s,
            Basis::CutHours => self.cut_s,
            Basis::Days => now as f64,
        }
    }

    /// Part of the interval used (1.0 = due).
    pub fn maint_level(&self, m: &Maint, now: i64) -> f64 {
        let unit = if m.basis == Basis::Days {
            86400.0
        } else {
            3600.0
        };
        if m.interval <= 0.0 {
            return 0.0;
        }
        (self.basis_now(m.basis, now) - m.last).max(0.0) / unit / m.interval
    }

    /// Names of the reminders that are due.
    pub fn maint_due(&self, now: i64) -> Vec<String> {
        self.maint
            .iter()
            .filter(|m| self.maint_level(m, now) >= 1.0)
            .map(|m| m.name.clone())
            .collect()
    }

    /// "Done": the counter of the reminder starts again from now.
    pub fn maint_done(&mut self, i: usize, now: i64) {
        if let Some(b) = self.maint.get(i).map(|m| m.basis) {
            let v = self.basis_now(b, now);
            self.maint[i].last = v;
        }
    }

    /// Default reminders, put once (first start), with their counters from now.
    pub fn maint_defaults(&mut self, now: i64) {
        if self.maint_init {
            return;
        }
        self.maint_init = true;
        let d = |name: String, basis: Basis, interval: f64, instructions: String| Maint {
            name,
            basis,
            interval,
            instructions,
            last: 0.0,
        };
        self.maint = vec![
            d(
                crate::t!("Graisser les vis", "Grease the screws"),
                Basis::CutHours,
                50.0,
                crate::t!(
                    "Graisse légère sur les vis et écrous, faire tourner sur toute la course.",
                    "Light grease on screws and nuts, run over the full travel."
                ),
            ),
            d(
                crate::t!("Nettoyer les rails", "Clean the rails"),
                Basis::CutHours,
                20.0,
                crate::t!(
                    "Enlever copeaux et poussière, essuyer, une goutte d'huile.",
                    "Remove chips and dust, wipe, a drop of oil."
                ),
            ),
            d(
                crate::t!("Vérifier les courroies", "Check the belts"),
                Basis::Days,
                30.0,
                crate::t!(
                    "Tension, usure des dents, poulies serrées.",
                    "Tension, teeth wear, pulleys tight."
                ),
            ),
            d(
                crate::t!("Vider l'aspirateur", "Empty the dust collector"),
                Basis::CutHours,
                10.0,
                crate::t!(
                    "Vider le bac et nettoyer le filtre.",
                    "Empty the bin and clean the filter."
                ),
            ),
        ];
        for i in 0..self.maint.len() {
            self.maint_done(i, now);
        }
    }
}

/// Tool life: cutting time (spindle on and feeding) and uses (M6 to this tool),
/// each with an optional limit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolLife {
    pub cut_s: f64,
    pub uses: u64,
    /// Limits: minutes of cutting, number of uses (0 = none).
    pub limit_min: f64,
    pub limit_uses: u64,
}

impl ToolLife {
    /// Wear 0..1+ (highest of the two limits); None without a limit.
    pub fn wear(&self) -> Option<f64> {
        let a = (self.limit_min > 0.0).then(|| self.cut_s / 60.0 / self.limit_min);
        let b = (self.limit_uses > 0).then(|| self.uses as f64 / self.limit_uses as f64);
        match (a, b) {
            (Some(x), Some(y)) => Some(x.max(y)),
            (x, y) => x.or(y),
        }
    }
}

/// Warning from 90 %, alarm at 100 %.
pub const WEAR_WARN: f64 = 0.9;

pub const SHOP_FILE: &str = "atelier.txt";

impl Shop {
    pub fn to_text(&self) -> String {
        let mut s = format!(
            "parts={}\ngoal={}\nbatch={}\nspindle_s={:.0}\npower_s={:.0}\ncut_s={:.0}\nlast_spindle={}\n",
            self.parts, self.goal, self.batch, self.spindle_s, self.power_s, self.cut_s, self.last_spindle
        );
        for (k, v) in &self.by_prog {
            s += &format!("prog.{k}={v}\n");
        }
        s += &format!("maint_init={}\n", self.maint_init);
        for (i, m) in self.maint.iter().enumerate() {
            s += &format!(
                "maint.{i}.name={}\nmaint.{i}.basis={}\nmaint.{i}.interval={}\nmaint.{i}.last={:.0}\nmaint.{i}.instructions={}\n",
                m.name.replace('\n', " "),
                m.basis.key(),
                m.interval,
                m.last,
                m.instructions.replace('\n', " ")
            );
        }
        for (n, t) in &self.tools {
            s += &format!("tool.{n}.cut_s={:.0}\ntool.{n}.uses={}\ntool.{n}.limit_min={}\ntool.{n}.limit_uses={}\n", t.cut_s, t.uses, t.limit_min, t.limit_uses);
        }
        s
    }

    pub fn from_kv(m: &BTreeMap<String, String>) -> Self {
        let u = |k: &str| m.get(k).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let f = |k: &str| m.get(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        Self {
            parts: u("parts"),
            goal: u("goal"),
            batch: u("batch"),
            spindle_s: f("spindle_s"),
            power_s: f("power_s"),
            cut_s: f("cut_s"),
            last_spindle: m
                .get("last_spindle")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            by_prog: m
                .iter()
                .filter_map(|(k, v)| Some((k.strip_prefix("prog.")?.to_string(), v.parse().ok()?)))
                .collect(),
            maint_init: m.get("maint_init").is_some_and(|v| v == "true"),
            maint: {
                let mut v: Vec<Maint> = Vec::new();
                for i in 0.. {
                    let g = |f: &str| m.get(&format!("maint.{i}.{f}")).cloned();
                    let Some(name) = g("name") else { break };
                    v.push(Maint {
                        name,
                        basis: Basis::from_key(&g("basis").unwrap_or_default()),
                        interval: g("interval").and_then(|x| x.parse().ok()).unwrap_or(0.0),
                        last: g("last").and_then(|x| x.parse().ok()).unwrap_or(0.0),
                        instructions: g("instructions").unwrap_or_default(),
                    });
                }
                v
            },
            tools: {
                let mut t: BTreeMap<u32, ToolLife> = BTreeMap::new();
                for (k, v) in m {
                    let Some(rest) = k.strip_prefix("tool.") else {
                        continue;
                    };
                    let Some((n, field)) = rest.split_once('.') else {
                        continue;
                    };
                    let Ok(n) = n.parse::<u32>() else { continue };
                    let e = t.entry(n).or_default();
                    match field {
                        "cut_s" => e.cut_s = v.parse().unwrap_or(0.0),
                        "uses" => e.uses = v.parse().unwrap_or(0),
                        "limit_min" => e.limit_min = v.parse().unwrap_or(0.0),
                        "limit_uses" => e.limit_uses = v.parse().unwrap_or(0),
                        _ => {}
                    }
                }
                t
            },
        }
    }

    /// None: no file, or unreadable (true: a copy was kept, see [`unreadable_of`]).
    pub fn load(dir: &Path) -> (Option<Self>, bool) {
        let f = dir.join(SHOP_FILE);
        if !f.exists() {
            return (None, false);
        }
        let kv = read_kv(&f);
        if kv.contains_key("parts") {
            return (Some(Self::from_kv(&kv)), false);
        }
        (None, std::fs::copy(&f, unreadable_of(&f)).is_ok())
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        atomic_write(&dir.join(SHOP_FILE), &self.to_text())
    }

    /// Program ended normally on M30 / M2: one more part.
    pub fn part_done(&mut self, prog: &str) {
        self.parts += 1;
        self.batch += 1;
        *self.by_prog.entry(prog.to_string()).or_default() += 1;
    }

    /// Batch goal reached: CYCLE START blocked until the batch is reset.
    pub fn goal_reached(&self) -> bool {
        self.goal > 0 && self.batch >= self.goal
    }
}

/// One line of the history: alarm, error, stop, blocked program, tool, pause...
#[derive(Clone, Debug, PartialEq)]
pub struct HistEntry {
    /// Local date and time "2026-11-27 14:05:09".
    pub date: String,
    pub kind: String,
    pub code: u32,
    pub text: String,
    /// Program in MEMORY and its line (1..) when it happened, if it was running.
    pub prog: String,
    pub line: Option<usize>,
    /// Machine position (mm).
    pub mpos: [f64; 3],
}

pub const HIST_FILE: &str = "historique.csv";
/// Oldest entries removed beyond this.
pub const HIST_MAX: usize = 1000;
const HIST_HEAD: &str = "date,type,code,programme,ligne,x,y,z,message";

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Splits CSV text into records (quoted fields with commas, quotes, line breaks).
fn csv_records(text: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let (mut rec, mut field, mut q) = (Vec::new(), String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match (c, q) {
            ('"', true) if it.peek() == Some(&'"') => {
                field.push('"');
                it.next();
            }
            ('"', _) => q = !q,
            (',', false) => rec.push(std::mem::take(&mut field)),
            ('\r', false) => {}
            ('\n', false) => {
                rec.push(std::mem::take(&mut field));
                out.push(std::mem::take(&mut rec));
            }
            (c, _) => field.push(c),
        }
    }
    if !field.is_empty() || !rec.is_empty() {
        rec.push(field);
        out.push(rec);
    }
    out
}

/// History as CSV (header, oldest first): also the export file.
pub fn hist_to_csv(h: &[HistEntry]) -> String {
    let mut s = format!("{HIST_HEAD}\n");
    for e in h {
        let line = e.line.map(|l| l.to_string()).unwrap_or_default();
        s += &format!(
            "{},{},{},{},{},{:.3},{:.3},{:.3},{}\n",
            csv_field(&e.date),
            csv_field(&e.kind),
            e.code,
            csv_field(&e.prog),
            line,
            e.mpos[0],
            e.mpos[1],
            e.mpos[2],
            csv_field(&e.text)
        );
    }
    s
}

/// Reads the history file (damaged lines are skipped).
pub fn hist_from_csv(text: &str) -> Vec<HistEntry> {
    csv_records(text)
        .into_iter()
        .skip(1)
        .filter(|r| r.len() == 9)
        .map(|r| HistEntry {
            date: r[0].clone(),
            kind: r[1].clone(),
            code: r[2].parse().unwrap_or(0),
            prog: r[3].clone(),
            line: r[4].parse().ok(),
            mpos: [
                r[5].parse().unwrap_or(0.0),
                r[6].parse().unwrap_or(0.0),
                r[7].parse().unwrap_or(0.0),
            ],
            text: r[8].clone(),
        })
        .collect()
}

/// The history, and true if the file was unreadable (a copy was kept).
pub fn hist_load(dir: &Path) -> (Vec<HistEntry>, bool) {
    let f = dir.join(HIST_FILE);
    let text = crate::config::read_lossy(&f).unwrap_or_default();
    let mut h = hist_from_csv(&text);
    trim_hist(&mut h);
    let lost = h.is_empty() && f.exists() && text.trim() != HIST_HEAD;
    (h, lost && std::fs::copy(&f, unreadable_of(&f)).is_ok())
}

pub fn hist_save(dir: &Path, h: &[HistEntry]) -> std::io::Result<()> {
    atomic_write(&dir.join(HIST_FILE), &hist_to_csv(h))
}

/// At most `HIST_MAX` entries: the oldest go.
pub fn trim_hist(h: &mut Vec<HistEntry>) {
    if h.len() > HIST_MAX {
        let n = h.len() - HIST_MAX;
        h.drain(..n);
    }
}

pub fn unix_now() -> i64 {
    chrono::Local::now().timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vanadium-shop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn ecriture_atomique() {
        let d = tmpdir("atomic");
        let f = d.join("atelier.txt");
        atomic_write(&f, "parts=1\n").unwrap();
        assert_eq!(read_kv(&f).get("parts").map(String::as_str), Some("1"));
        // power cut during the next write: the temporary file is written, the rename never happens
        let tmp = write_tmp(&f, "parts=2\nhalf").unwrap();
        assert!(tmp.exists());
        assert_eq!(
            read_kv(&f).get("parts").map(String::as_str),
            Some("1"),
            "the file is intact"
        );
        // next normal write replaces the leftover
        atomic_write(&f, "parts=3\n").unwrap();
        assert_eq!(read_kv(&f).get("parts").map(String::as_str), Some("3"));
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// An unreadable file is kept aside; one odd byte or a '=' in a name loses nothing.
    #[test]
    fn fichiers_illisibles_gardes() {
        let d = tmpdir("illisible");
        assert_eq!(Shop::load(&d), (None, false), "no file yet");
        let mut s = Shop::default();
        s.part_done("piece=2.nc");
        s.save(&d).unwrap();
        assert_eq!(Shop::load(&d), (Some(s), false));
        assert_eq!(hist_load(&d), (vec![], false));
        hist_save(&d, &[]).unwrap();
        assert_eq!(hist_load(&d), (vec![], false), "empty history: normal");
        // Latin-1 accent: only that letter is lost
        std::fs::write(d.join(SHOP_FILE), b"parts=7\nprog.pi\xe8ce.nc=7\n").unwrap();
        assert_eq!(Shop::load(&d).0.unwrap().parts, 7);
        for (file, kept) in [
            (SHOP_FILE, "atelier-illisible.txt"),
            (HIST_FILE, "historique-illisible.csv"),
        ] {
            std::fs::write(d.join(file), [0u8; 40]).unwrap();
            let lost = match file {
                SHOP_FILE => Shop::load(&d) == (None, true),
                _ => hist_load(&d) == (vec![], true),
            };
            assert!(lost, "{file}");
            assert_eq!(std::fs::read(d.join(kept)).unwrap(), [0u8; 40]);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Saving a program goes through a link and leaves a read-only file alone.
    #[cfg(unix)]
    #[test]
    fn ecriture_atomique_lien_et_lecture_seule() {
        let d = tmpdir("lien");
        let (f, l) = (d.join("a.nc"), d.join("lien.nc"));
        atomic_write(&f, "1").unwrap();
        std::os::unix::fs::symlink(&f, &l).unwrap();
        atomic_write(&l, "2").unwrap();
        assert!(l.is_symlink());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "2");
        let mut p = std::fs::metadata(&f).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&f, p).unwrap();
        assert!(atomic_write(&f, "3").is_err());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "2");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dossier_des_donnees() {
        // no environment change here (tests run in parallel): SETTING then default
        if std::env::var_os(DATA_ENV).is_none() {
            assert_eq!(
                data_dir("/mnt/ssd/vanadium"),
                PathBuf::from("/mnt/ssd/vanadium")
            );
            assert_eq!(data_dir("  "), crate::config::dir());
        }
        assert_eq!(now_local().len(), 19);
        assert_eq!(fmt_hours(3725.0), "1 h 02 min");
        assert_eq!(fmt_hours(200.0), "3 min 20 s");
    }

    #[test]
    fn compteurs_aller_retour() {
        let mut s = Shop {
            goal: 2,
            ..Default::default()
        };
        s.part_done("a.nc");
        assert!(!s.goal_reached());
        s.part_done("a.nc");
        s.part_done("b c.nc");
        assert!(s.goal_reached());
        s.spindle_s = 3600.4;
        let back = Shop::from_kv(
            &s.to_text()
                .lines()
                .filter_map(|l| l.split_once('='))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        );
        assert_eq!(back.parts, 3);
        assert_eq!(back.by_prog.get("a.nc"), Some(&2));
        assert_eq!(back.by_prog.get("b c.nc"), Some(&1));
        assert_eq!((back.goal, back.batch), (2, 3));
        assert_eq!(back.spindle_s, 3600.0);
    }

    #[test]
    fn usure_des_outils() {
        let mut s = Shop::default();
        let t = s.tools.entry(5).or_default();
        assert_eq!(t.wear(), None, "no limit: no wear");
        t.limit_min = 10.0;
        t.cut_s = 9.0 * 60.0;
        assert!((t.wear().unwrap() - 0.9).abs() < 1e-9);
        t.limit_uses = 4;
        t.uses = 4;
        assert_eq!(t.wear(), Some(1.0), "the highest of the two");
        let back = Shop::from_kv(
            &s.to_text()
                .lines()
                .filter_map(|l| l.split_once('='))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        );
        assert_eq!(back.tools.get(&5), s.tools.get(&5));
    }

    #[test]
    fn historique_csv() {
        let e = |i: usize, text: &str| HistEntry {
            date: format!("2026-11-27 10:00:{i:02}"),
            kind: "ALARME".into(),
            code: 2,
            text: text.into(),
            prog: "pièce, v2.nc".into(),
            line: Some(12),
            mpos: [-1.5, -2.25, -3.0],
        };
        let h = vec![
            e(1, "Limite logicielle"),
            e(2, "texte avec \"guillemets\", virgule\net retour"),
        ];
        let csv = hist_to_csv(&h);
        assert!(csv.starts_with("date,type,code,programme,ligne,x,y,z,message\n"));
        assert_eq!(
            csv_records(&csv).len(),
            3,
            "header + 2 records, the line break stays inside its field"
        );
        assert_eq!(hist_from_csv(&csv), h);
        // damaged line skipped, no panic
        assert_eq!(hist_from_csv(&format!("{csv}garbage,1\n")).len(), 2);
        let mut big: Vec<HistEntry> = (0..1005).map(|i| e(i % 60, "x")).collect();
        trim_hist(&mut big);
        assert_eq!(big.len(), HIST_MAX);
    }

    /// Due after the simulated interval; "done" starts again; days counted too.
    #[test]
    fn entretien_du_et_fait() {
        let now = 1_800_000_000;
        let mut s = Shop::default();
        s.maint_defaults(now);
        assert_eq!(s.maint.len(), 4);
        assert!(s.maint_due(now).is_empty());
        // 9 h of machining: nothing due; 21 h: rails (20 h) and dust collector (10 h)
        s.cut_s = 9.0 * 3600.0;
        assert!(s.maint_due(now).is_empty());
        s.cut_s = 21.0 * 3600.0;
        let due = s.maint_due(now);
        assert_eq!(due.len(), 2, "{due:?}"); // rails (20 h) and dust collector (10 h)
        let i = s.maint.iter().position(|m| m.interval == 20.0).unwrap();
        s.maint_done(i, now);
        assert_eq!(s.maint_due(now).len(), 1);
        // belts: 30 days later
        assert!(s
            .maint_due(now + 31 * 86400)
            .iter()
            .any(|n| n.contains("ourroie") || n.contains("elt")));
        // kept, and the defaults are not put back
        let back = Shop::from_kv(
            &s.to_text()
                .lines()
                .filter_map(|l| l.split_once('='))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        );
        assert_eq!(back.maint, s.maint);
        let mut empty = Shop {
            maint_init: true,
            ..Default::default()
        };
        empty.maint_defaults(now);
        assert!(empty.maint.is_empty(), "an emptied list stays empty");
    }
}
