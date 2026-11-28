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
    let mut n = path.file_name().map(|f| f.to_os_string()).unwrap_or_default();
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
pub fn atomic_write(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = write_tmp(path, text)?;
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

/// Reads a key=value file (a leftover temporary file of a cut write is ignored).
pub fn read_kv(path: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('='))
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
            last_spindle: m.get("last_spindle").and_then(|v| v.parse().ok()).unwrap_or(0),
            by_prog: m.iter().filter_map(|(k, v)| Some((k.strip_prefix("prog.")?.to_string(), v.parse().ok()?))).collect(),
            tools: {
                let mut t: BTreeMap<u32, ToolLife> = BTreeMap::new();
                for (k, v) in m {
                    let Some(rest) = k.strip_prefix("tool.") else { continue };
                    let Some((n, field)) = rest.split_once('.') else { continue };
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

    pub fn load(dir: &Path) -> Option<Self> {
        let f = dir.join(SHOP_FILE);
        f.exists().then(|| Self::from_kv(&read_kv(&f)))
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
            mpos: [r[5].parse().unwrap_or(0.0), r[6].parse().unwrap_or(0.0), r[7].parse().unwrap_or(0.0)],
            text: r[8].clone(),
        })
        .collect()
}

pub fn hist_load(dir: &Path) -> Vec<HistEntry> {
    let mut h = hist_from_csv(&std::fs::read_to_string(dir.join(HIST_FILE)).unwrap_or_default());
    trim_hist(&mut h);
    h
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
        assert_eq!(read_kv(&f).get("parts").map(String::as_str), Some("1"), "the file is intact");
        // next normal write replaces the leftover
        atomic_write(&f, "parts=3\n").unwrap();
        assert_eq!(read_kv(&f).get("parts").map(String::as_str), Some("3"));
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dossier_des_donnees() {
        // no environment change here (tests run in parallel): SETTING then default
        if std::env::var_os(DATA_ENV).is_none() {
            assert_eq!(data_dir("/mnt/ssd/vanadium"), PathBuf::from("/mnt/ssd/vanadium"));
            assert_eq!(data_dir("  "), crate::config::dir());
        }
        assert_eq!(now_local().len(), 19);
        assert_eq!(fmt_hours(3725.0), "1 h 02 min");
        assert_eq!(fmt_hours(200.0), "3 min 20 s");
    }

    #[test]
    fn compteurs_aller_retour() {
        let mut s = Shop { goal: 2, ..Default::default() };
        s.part_done("a.nc");
        assert!(!s.goal_reached());
        s.part_done("a.nc");
        s.part_done("b c.nc");
        assert!(s.goal_reached());
        s.spindle_s = 3600.4;
        let back = Shop::from_kv(&s.to_text().lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect());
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
        let back = Shop::from_kv(&s.to_text().lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect());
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
        let h = vec![e(1, "Limite logicielle"), e(2, "texte avec \"guillemets\", virgule\net retour")];
        let csv = hist_to_csv(&h);
        assert!(csv.starts_with("date,type,code,programme,ligne,x,y,z,message\n"));
        assert_eq!(csv_records(&csv).len(), 3, "header + 2 records, the line break stays inside its field");
        assert_eq!(hist_from_csv(&csv), h);
        // damaged line skipped, no panic
        assert_eq!(hist_from_csv(&format!("{csv}garbage,1\n")).len(), 2);
        let mut big: Vec<HistEntry> = (0..1005).map(|i| e(i % 60, "x")).collect();
        trim_hist(&mut big);
        assert_eq!(big.len(), HIST_MAX);
    }
}
