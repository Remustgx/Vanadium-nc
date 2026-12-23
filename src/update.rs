//! In-app updates from the GitHub releases: check the latest version, download the
//! package of this system, replace the program and restart.
//! Uses `gh` when it is logged in (works with a private repository), otherwise the public
//! GitHub API with `curl` (Linux, macOS and Windows 10+ have it).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Set for the program started after an update: the version it replaced.
pub const UPDATED_FROM: &str = "VANADIUM_UPDATED_FROM";

/// Latest release on GitHub.
#[derive(Clone, Debug, PartialEq)]
pub struct Latest {
    pub tag: String,
    pub version: String,
    /// Package for this system: (file name, download address).
    pub asset: Option<(String, String)>,
    /// Its size in bytes (progress of the download).
    pub size: Option<u64>,
    /// Release notes (Markdown written on GitHub), for the what's new window (#50).
    pub notes: String,
}

/// How this copy of VANADIUM NC was installed: decides what an update downloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Install {
    /// Unpacked archive (.tar.gz / .zip) or the Windows installer (user folder):
    /// the program file is replaced.
    Archive,
    /// Debian package (/usr/bin): the new .deb is installed with pkexec (password).
    Deb,
    /// AppImage ($APPIMAGE): the file itself is replaced.
    AppImage,
}

/// This program's installation.
pub fn install_kind() -> Install {
    if cfg!(target_os = "linux") {
        if std::env::var_os("APPIMAGE").is_some() {
            return Install::AppImage;
        }
        if std::env::current_exe().is_ok_and(|e| e.starts_with("/usr/")) {
            return Install::Deb;
        }
    }
    Install::Archive
}

/// End of the package name for this system (see .github/workflows/release.yml).
pub fn asset_suffix() -> &'static str {
    suffix_for(
        install_kind(),
        cfg!(target_os = "windows"),
        cfg!(target_os = "macos"),
        cfg!(target_arch = "aarch64"),
    )
}

fn suffix_for(kind: Install, windows: bool, macos: bool, arm: bool) -> &'static str {
    match kind {
        Install::Deb if arm => "_arm64.deb",
        Install::Deb => "_amd64.deb",
        Install::AppImage if arm => "-aarch64.AppImage",
        Install::AppImage => "-x86_64.AppImage",
        Install::Archive if windows => "windows-x86_64.zip",
        Install::Archive if macos => "macos-universal.tar.gz",
        Install::Archive if arm => "linux-arm64-raspberry-pi.tar.gz",
        Install::Archive => "linux-x86_64.tar.gz",
    }
}

/// `other` is a newer version than `cur` ("0.1.10" > "0.1.9").
pub fn newer(cur: &str, other: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v')
            .split(['.', '-'])
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    parse(other) > parse(cur)
}

/// Every string value of `"key": "value"` in a JSON text (enough for the GitHub API reply).
fn json_strings(json: &str, key: &str) -> Vec<String> {
    let pat = format!("\"{key}\"");
    let mut out = Vec::new();
    let mut rest = json;
    while let Some(i) = rest.find(&pat) {
        rest = &rest[i + pat.len()..];
        let r = rest.trim_start();
        let Some(r) = r.strip_prefix(':') else {
            continue;
        };
        let r = r.trim_start();
        let Some(r) = r.strip_prefix('"') else {
            continue;
        };
        let mut v = String::new();
        let mut esc = false;
        let mut chars = r.chars();
        while let Some(c) = chars.next() {
            match (esc, c) {
                (true, c) => {
                    match c {
                        'n' => v.push('\n'),
                        'r' => v.push('\r'),
                        't' => v.push('\t'),
                        'u' => {
                            let hex: String = chars.by_ref().take(4).collect();
                            v.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                        }
                        c => v.push(c),
                    }
                    esc = false;
                }
                (false, '\\') => esc = true,
                (false, '"') => break,
                (false, c) => v.push(c),
            }
        }
        out.push(v);
    }
    out
}

/// Reads the reply of `GET /repos/{owner}/{repo}/releases/latest`.
pub fn parse_latest(json: &str) -> Option<Latest> {
    let tag = json_strings(json, "tag_name").into_iter().next()?;
    let suffix = asset_suffix();
    let asset = json_strings(json, "browser_download_url")
        .into_iter()
        .find(|u| u.ends_with(suffix))
        .map(|u| (u.rsplit('/').next().unwrap_or("").to_string(), u));
    let size = asset.as_ref().and_then(|(_, u)| asset_size(json, u));
    let notes = json_strings(json, "body")
        .into_iter()
        .next()
        .unwrap_or_default()
        .replace("\r\n", "\n");
    Some(Latest {
        version: tag.trim_start_matches('v').to_string(),
        tag,
        asset,
        size,
        notes,
    })
}

/// `"size": n` of the asset whose download address is `url`: the last size before it
/// (GitHub writes "size" before "browser_download_url" in each asset).
fn asset_size(json: &str, url: &str) -> Option<u64> {
    let head = &json[..json.find(url)?];
    let r = head[head.rfind("\"size\"")? + 6..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start();
    r[..r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len())]
        .parse()
        .ok()
}

/// Releases page: the update can always be done by hand from there.
pub fn releases_url() -> String {
    format!(
        "{}/releases/latest",
        crate::report::REPO.trim_end_matches('/')
    )
}

/// What the operator can do about a failed update (the raw error is shown too).
pub fn failure_help(err: &str) -> String {
    let e = err.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| e.contains(x));
    let why = if has(&["curl: no such file"]) {
        // #50: a fresh Debian has neither gh nor curl
        crate::t!(
            "Le programme curl manque : installe-le (sudo apt install curl), puis réessaie.",
            "The curl program is missing: install it (sudo apt install curl), then try again."
        )
    } else if has(&[
        "could not resolve",
        "failed to connect",
        "timed out",
        "network is unreachable",
        "connection refused",
        "could not connect",
    ]) {
        crate::t!(
            "Pas de connexion à GitHub : vérifie internet, puis réessaie.",
            "No connection to GitHub: check the internet, then try again."
        )
    } else if has(&["dismissed", "not authorized", "authentication", "pkexec"]) {
        crate::t!("Le mot de passe a été refusé ou la fenêtre fermée : relance UPDATE et entre ton mot de passe.", "The password was refused or the window closed: run UPDATE again and enter your password.")
    } else if has(&[
        "could not get lock",
        "dpkg was interrupted",
        "lock-frontend",
    ]) {
        crate::t!("Le gestionnaire de paquets est occupé (mise à jour du système en cours) : attends la fin, puis réessaie.", "The package manager is busy (system update running): wait for it to finish, then try again.")
    } else if has(&["no space", "os error 28"]) {
        crate::t!(
            "Le disque est plein : libère de la place, puis réessaie.",
            "The disk is full: free some space, then try again."
        )
    } else if has(&[
        "permission denied",
        "access is denied",
        "os error 13",
        "os error 5",
        "read-only",
    ]) {
        crate::t!(
            "Pas le droit de remplacer le programme à cet endroit.",
            "No permission to replace the program in this folder."
        )
    } else if has(&["no package for this system"]) {
        crate::t!(
            "Pas de paquet pour ce système dans cette version.",
            "No package for this system in this version."
        )
    } else {
        crate::t!(
            "La mise à jour automatique n'a pas marché.",
            "The automatic update did not work."
        )
    };
    crate::t!(
        "{why}\nTu peux aussi installer la nouvelle version à la main : {}\nSi le problème revient : bouton REPORT.",
        "{why}\nYou can also install the new version by hand: {}\nIf it keeps happening: REPORT button.",
        releases_url()
    )
}

fn slug() -> &'static str {
    crate::report::REPO
        .trim_end_matches('/')
        .trim_start_matches("https://github.com/")
}

fn run(prog: &str, args: &[&str]) -> Result<String, String> {
    let out = crate::report::hidden(&mut Command::new(prog))
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{prog}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        let e = String::from_utf8_lossy(&out.stderr);
        Err(format!(
            "{prog}: {}",
            e.lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("failed")
                .trim()
        ))
    }
}

/// What the install thread tells the interface.
pub enum Progress {
    /// Current step; `frac`: part of the download done (0 to 1), when known.
    Step { text: String, frac: Option<f32> },
    /// End: the program to start again, or the error.
    Done(Result<PathBuf, String>),
}

/// Download that tells its progress: the size of the file is read while `prog` runs.
fn download(
    prog: &str,
    args: &[&str],
    file: &Path,
    total: Option<u64>,
    tx: &std::sync::mpsc::Sender<Progress>,
) -> Result<(), String> {
    let mut child = crate::report::hidden(&mut Command::new(prog))
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{prog}: {e}"))?;
    loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            if st.success() {
                return Ok(());
            }
            let mut err = String::new();
            if let Some(mut e) = child.stderr.take() {
                let _ = std::io::Read::read_to_string(&mut e, &mut err);
            }
            return Err(format!(
                "{prog}: {}",
                err.lines()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("failed")
                    .trim()
            ));
        }
        let done = std::fs::metadata(file).map_or(0, |m| m.len());
        let mb = |b: u64| b as f64 / 1e6;
        let text = match total {
            Some(t) => crate::t!(
                "Téléchargement : {:.1} / {:.1} Mo",
                "Downloading: {:.1} / {:.1} MB",
                mb(done),
                mb(t)
            ),
            None => crate::t!(
                "Téléchargement : {:.1} Mo",
                "Downloading: {:.1} MB",
                mb(done)
            ),
        };
        let _ = tx.send(Progress::Step {
            text,
            frac: total
                .filter(|t| *t > 0)
                .map(|t| (done as f32 / t as f32).min(1.0)),
        });
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Latest release (blocking: run it in a thread).
pub fn check() -> Result<Latest, String> {
    let api = format!("repos/{}/releases/latest", slug());
    let json = run("gh", &["api", &api]).or_else(|e1| {
        run(
            "curl",
            &[
                "-fsSL",
                "-H",
                "Accept: application/vnd.github+json",
                &format!("https://api.github.com/{api}"),
            ],
        )
        .map_err(|e2| format!("{e1} / {e2}"))
    })?;
    parse_latest(&json).ok_or_else(|| "GitHub: no release".to_string())
}

/// A download cut short is never installed: the size GitHub gives must match.
fn complete(file: &Path, size: Option<u64>) -> Result<(), String> {
    let got = std::fs::metadata(file).map_or(0, |m| m.len());
    match size.filter(|n| *n != got) {
        Some(n) => Err(format!("download incomplete: {got} / {n} bytes")),
        None => Ok(()),
    }
}

/// The program file inside the unpacked package.
fn find_binary(dir: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "vanadium-nc.exe"
    } else {
        "vanadium-nc"
    };
    let rd = std::fs::read_dir(dir).ok()?;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(b) = find_binary(&p) {
                return Some(b);
            }
        } else if p.file_name().is_some_and(|n| n == name) {
            return Some(p);
        }
    }
    None
}

/// Downloads and unpacks the package, then replaces the running program; the steps
/// go to `tx`. Returns the program to start again. Blocking: run it in a thread.
pub fn install(l: &Latest, tx: &std::sync::mpsc::Sender<Progress>) -> Result<PathBuf, String> {
    let (name, url) = l
        .asset
        .clone()
        .ok_or_else(|| format!("no package for this system ({})", asset_suffix()))?;
    // in the user's own folder: /tmp is shared on Linux, another account could put its
    // own package there between the download and the install (installed as root for a .deb)
    let tmp = crate::config::dir().join("update");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let file = tmp.join(&name);
    let t = tmp.to_string_lossy().to_string();
    // gh first (private repository), then a plain download (public)
    let f = file.to_string_lossy().to_string();
    download(
        "gh",
        &[
            "release",
            "download",
            &l.tag,
            "--repo",
            slug(),
            "--pattern",
            &name,
            "--dir",
            &t,
            "--clobber",
        ],
        &file,
        l.size,
        tx,
    )
    .or_else(|_| download("curl", &["-fsSL", "-o", &f, &url], &file, l.size, tx))?;
    if !file.is_file() {
        return Err(format!("download failed: {name}"));
    }
    complete(&file, l.size)?;
    let step = |text: String| {
        let _ = tx.send(Progress::Step {
            text,
            frac: Some(1.0),
        });
    };
    match install_kind() {
        // Debian package: the system installs it (graphical password prompt)
        Install::Deb => {
            step(crate::t!(
                "Installation du paquet (mot de passe demandé)…",
                "Installing the package (password asked)…"
            ));
            run(
                "pkexec",
                &[
                    "apt-get",
                    "install",
                    "-y",
                    "--allow-downgrades",
                    &file.to_string_lossy(),
                ],
            )?;
            return std::env::current_exe().map_err(|e| e.to_string());
        }
        // AppImage: the downloaded file replaces the one that is running
        Install::AppImage => {
            step(crate::t!("Installation…", "Installing…"));
            let target = PathBuf::from(std::env::var_os("APPIMAGE").ok_or("APPIMAGE?")?);
            replace(&file, &target)?;
            return Ok(target);
        }
        Install::Archive => {}
    }
    step(crate::t!("Installation…", "Installing…"));
    // tar unpacks .tar.gz everywhere and .zip on Windows 10+
    let flags = if name.ends_with(".zip") {
        "-xf"
    } else {
        "-xzf"
    };
    run("tar", &[flags, &file.to_string_lossy(), "-C", &t])?;
    let new = find_binary(&tmp).ok_or("program not found in the package")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    replace(&new, &exe)?;
    // macOS: the app bundle is signed (ad hoc); a new program inside breaks the
    // signature and Apple Silicon would call the app "damaged": sign it again
    if cfg!(target_os = "macos") {
        if let Some(app) = exe
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
        {
            let _ = run(
                "codesign",
                &["--force", "--deep", "--sign", "-", &app.to_string_lossy()],
            );
        }
    }
    Ok(exe)
}

#[cfg(unix)]
fn replace(new: &Path, exe: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    // copy next to the program, then rename over it (the running program keeps its old file)
    let staged = exe.with_file_name(".vanadium-nc.new");
    std::fs::copy(new, &staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    std::fs::rename(&staged, exe).map_err(|e| format!("{}: {e}", exe.display()))
}

#[cfg(windows)]
fn replace(new: &Path, exe: &Path) -> Result<(), String> {
    // a running .exe can't be overwritten, but it can be renamed
    let old = exe.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("{}: {e}", exe.display()))?;
    std::fs::copy(new, exe).map(|_| ()).map_err(|e| {
        // copy refused (antivirus, disk full): the old program goes back, never none at all
        let _ = std::fs::remove_file(exe);
        let _ = std::fs::rename(&old, exe);
        format!("{}: {e}", exe.display())
    })
}

#[cfg(not(any(unix, windows)))]
fn replace(_new: &Path, _exe: &Path) -> Result<(), String> {
    Err("no update in the web version".into())
}

/// Message of the program started after an update (`from`: the version it replaced).
pub fn updated_note(from: Option<&str>) -> Option<String> {
    let from = from.filter(|f| *f != VERSION)?;
    Some(crate::t!(
        "✅ Mise à jour réussie : {from} → {}",
        "✅ Update done: {from} → {}",
        VERSION
    ))
}

/// Linux: once apt has replaced the running program, current_exe() reads
/// "/usr/bin/vanadium-nc (deleted)"; the new file is at the path without that end.
fn live_path(exe: &Path) -> PathBuf {
    let s = exe.to_string_lossy();
    match s.strip_suffix(" (deleted)") {
        Some(p) if !exe.exists() => PathBuf::from(p),
        _ => exe.to_path_buf(),
    }
}

/// Starts the new program (the caller then quits).
pub fn restart(exe: &Path) -> Result<(), String> {
    // the new program says the update worked (see App::build)
    Command::new(live_path(exe))
        .env(UPDATED_FROM, VERSION)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redemarrage_apres_remplacement() {
        assert_eq!(
            live_path(Path::new("/usr/bin/vanadium-nc (deleted)")),
            PathBuf::from("/usr/bin/vanadium-nc")
        );
        assert_eq!(
            live_path(Path::new("/opt/vanadium-nc")),
            PathBuf::from("/opt/vanadium-nc")
        );
    }

    #[test]
    fn versions_et_reponse_github() {
        assert!(newer("0.1.1", "0.1.2") && newer("0.1.9", "v0.1.10") && newer("0.9.0", "1.0.0"));
        assert!(!newer("0.1.1", "0.1.1") && !newer("0.2.0", "0.1.9"));
        let json = r#"{"url":"x","tag_name":"v0.2.0","name":"VANADIUM NC 0.2.0","assets":[
            {"name":"a","browser_download_url":"https://github.com/o/r/releases/download/v0.2.0/vanadium-nc-0.2.0-windows-x86_64.zip"},
            {"name":"b","browser_download_url":"https://github.com/o/r/releases/download/v0.2.0/vanadium-nc-0.2.0-linux-x86_64.tar.gz"},
            {"name":"c","browser_download_url":"https://github.com/o/r/releases/download/v0.2.0/vanadium-nc-0.2.0-macos-universal.tar.gz"},
            {"name":"d","browser_download_url":"https://github.com/o/r/releases/download/v0.2.0/vanadium-nc-0.2.0-linux-arm64-raspberry-pi.tar.gz"}]}"#;
        let l = parse_latest(json).unwrap();
        assert_eq!((l.tag.as_str(), l.version.as_str()), ("v0.2.0", "0.2.0"));
        let (name, url) = l.asset.unwrap();
        assert!(name.ends_with(asset_suffix()) && url.ends_with(&name));
        assert_eq!(json_strings(r#"{"a" : "x\"y"}"#, "a"), vec!["x\"y"]);
        assert!(parse_latest("{}").is_none());
    }

    /// Size of the package read in the GitHub reply (progress of the download).
    #[test]
    fn taille_du_paquet() {
        let suffix = asset_suffix();
        let json = format!(
            r#"{{"tag_name":"v0.2.0","assets":[
            {{"name":"x","uploader":{{"login":"a"}},"size":111,"browser_download_url":"https://github.com/o/r/releases/download/v0.2.0/other.zip"}},
            {{"name":"y","uploader":{{"login":"a"}},"size":12345678,"browser_download_url":"https://github.com/o/r/releases/download/v0.2.0/vanadium-nc-0.2.0{suffix}"}}]}}"#
        );
        assert_eq!(parse_latest(&json).unwrap().size, Some(12345678));
    }

    /// A failed update says what to do, not only the raw error.
    #[test]
    fn aide_en_cas_d_echec() {
        let h = |e: &str| failure_help(e);
        assert!(h("curl: (6) Could not resolve host: github.com").contains("internet"));
        assert!(
            h("pkexec: Error executing command as another user: Request dismissed")
                .contains("mot de passe")
        );
        assert!(h("apt-get: E: Could not get lock /var/lib/dpkg/lock-frontend").contains("occupé"));
        assert!(h("/usr/bin/vanadium-nc: Permission denied (os error 13)").contains("droit"));
        assert!(h("No space left on device (os error 28)").contains("disque"));
        assert!(h("no package for this system (_amd64.deb)").contains("paquet"));
        // always the way to do it by hand
        for e in ["curl: (6) Could not resolve host", "something odd"] {
            assert!(h(e).contains("/releases"), "{e}");
        }
    }

    /// The program started after an update says it worked (and only then).
    #[test]
    fn message_de_reussite() {
        assert!(
            updated_note(Some("0.0.1")).is_some_and(|m| m.contains("0.0.1") && m.contains(VERSION))
        );
        assert!(updated_note(None).is_none());
        assert!(
            updated_note(Some(VERSION)).is_none(),
            "same version: nothing was updated"
        );
    }

    /// #50: on a fresh Debian, neither gh nor curl is there (Ubuntu has curl): the check
    /// failed and nothing said so. The .deb now pulls curl and pkexec, and a missing tool
    /// is explained.
    #[cfg(unix)] // the text of the error is the one of the system
    #[test]
    fn debian_outils_manquants() {
        let script = include_str!("../packaging/linux/build-deb.sh");
        let dep = script
            .lines()
            .find(|l| l.starts_with("Depends:"))
            .expect("Depends");
        assert!(dep.contains("curl") && dep.contains("pkexec"), "{dep}");
        // what check() returns when both programs are missing
        let e1 = run("vanadium-nc-absent-gh", &[]).unwrap_err();
        let e2 = run("vanadium-nc-absent-curl", &[]).unwrap_err();
        assert!(
            e1.contains("No such file or directory") && e2.contains("No such file or directory"),
            "{e1}"
        );
        let h = failure_help("gh: No such file or directory (os error 2) / curl: No such file or directory (os error 2)");
        assert!(h.contains("sudo apt install curl"), "{h}");
    }

    /// Release notes of the reply (what's new window): JSON escapes decoded.
    #[test]
    fn notes_de_version() {
        let l = parse_latest(r###"{"tag_name":"v0.2.0","body":"## Nouveaut\u00e9s \u26a0\r\n- **A** (#1)\n\t*B*"}"###).unwrap();
        assert_eq!(l.notes, "## Nouveautés ⚠\n- **A** (#1)\n\t*B*");
        assert_eq!(parse_latest(r#"{"tag_name":"v0.2.0"}"#).unwrap().notes, "");
    }

    /// The package an update downloads follows the installation.
    #[test]
    fn paquet_selon_installation() {
        assert_eq!(suffix_for(Install::Deb, false, false, false), "_amd64.deb");
        assert_eq!(suffix_for(Install::Deb, false, false, true), "_arm64.deb");
        assert_eq!(
            suffix_for(Install::AppImage, false, false, false),
            "-x86_64.AppImage"
        );
        assert_eq!(
            suffix_for(Install::Archive, true, false, false),
            "windows-x86_64.zip"
        );
        assert_eq!(
            suffix_for(Install::Archive, false, true, true),
            "macos-universal.tar.gz"
        );
        assert_eq!(
            suffix_for(Install::Archive, false, false, true),
            "linux-arm64-raspberry-pi.tar.gz"
        );
        // release assets: the .deb of the Pi is not taken for a PC, the setup.exe never
        let urls = [
            "vanadium-nc_0.2.0_arm64.deb",
            "vanadium-nc_0.2.0_amd64.deb",
            "vanadium-nc-0.2.0-windows-x86_64-setup.exe",
            "vanadium-nc-0.2.0-windows-x86_64.zip",
        ];
        let pick = |suffix: &str| urls.iter().find(|u| u.ends_with(suffix)).copied();
        assert_eq!(pick("_amd64.deb"), Some("vanadium-nc_0.2.0_amd64.deb"));
        assert_eq!(
            pick("windows-x86_64.zip"),
            Some("vanadium-nc-0.2.0-windows-x86_64.zip")
        );
        // from the build folder (cargo): an archive install
        assert_eq!(install_kind(), Install::Archive);
    }

    /// Vérifs 2026-12-05: a package shorter than the size GitHub gives is refused.
    #[test]
    fn paquet_incomplet_refuse() {
        let f = std::env::temp_dir().join(format!("vanadium-upd-{}.bin", std::process::id()));
        std::fs::write(&f, [0u8; 100]).unwrap();
        assert!(complete(&f, Some(100)).is_ok());
        assert!(complete(&f, None).is_ok());
        assert!(complete(&f, Some(12_345_678))
            .unwrap_err()
            .contains("incomplete"));
        let _ = std::fs::remove_file(&f);
    }
}
