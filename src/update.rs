//! In-app updates from the GitHub releases: check the latest version, download the
//! package of this system, replace the program and restart.
//! Uses `gh` when it is logged in (works with a private repository), otherwise the public
//! GitHub API with `curl` (Linux, macOS and Windows 10+ have it).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Latest release on GitHub.
#[derive(Clone, Debug, PartialEq)]
pub struct Latest {
    pub tag: String,
    pub version: String,
    /// Package for this system: (file name, download address).
    pub asset: Option<(String, String)>,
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
    suffix_for(install_kind(), cfg!(target_os = "windows"), cfg!(target_os = "macos"), cfg!(target_arch = "aarch64"))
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
    let parse = |v: &str| -> Vec<u64> { v.trim_start_matches('v').split(['.', '-']).map(|p| p.parse().unwrap_or(0)).collect() };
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
        let Some(r) = r.strip_prefix(':') else { continue };
        let r = r.trim_start();
        let Some(r) = r.strip_prefix('"') else { continue };
        let mut v = String::new();
        let mut esc = false;
        for c in r.chars() {
            match (esc, c) {
                (true, c) => {
                    v.push(c);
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
    let asset = json_strings(json, "browser_download_url").into_iter().find(|u| u.ends_with(suffix)).map(|u| (u.rsplit('/').next().unwrap_or("").to_string(), u));
    Some(Latest { version: tag.trim_start_matches('v').to_string(), tag, asset })
}

fn slug() -> &'static str {
    crate::report::REPO.trim_end_matches('/').trim_start_matches("https://github.com/")
}

fn run(prog: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(prog)
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{prog}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        let e = String::from_utf8_lossy(&out.stderr);
        Err(format!("{prog}: {}", e.lines().find(|l| !l.trim().is_empty()).unwrap_or("failed").trim()))
    }
}

/// Latest release (blocking: run it in a thread).
pub fn check() -> Result<Latest, String> {
    let api = format!("repos/{}/releases/latest", slug());
    let json = run("gh", &["api", &api]).or_else(|e1| run("curl", &["-fsSL", "-H", "Accept: application/vnd.github+json", &format!("https://api.github.com/{api}")]).map_err(|e2| format!("{e1} / {e2}")))?;
    parse_latest(&json).ok_or_else(|| "GitHub: no release".to_string())
}

/// The program file inside the unpacked package.
fn find_binary(dir: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "vanadium-nc.exe" } else { "vanadium-nc" };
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

/// Downloads and unpacks the package, then replaces the running program.
/// Returns the program to start again. Blocking: run it in a thread.
pub fn install(l: &Latest) -> Result<PathBuf, String> {
    let (name, url) = l.asset.clone().ok_or_else(|| format!("no package for this system ({})", asset_suffix()))?;
    let tmp = std::env::temp_dir().join(format!("vanadium-nc-update-{}", l.version));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let file = tmp.join(&name);
    let t = tmp.to_string_lossy().to_string();
    // gh first (private repository), then a plain download (public)
    run("gh", &["release", "download", &l.tag, "--repo", slug(), "--pattern", &name, "--dir", &t, "--clobber"])
        .or_else(|_| run("curl", &["-fL", "-o", &file.to_string_lossy(), &url]))?;
    if !file.is_file() {
        return Err(format!("download failed: {name}"));
    }
    match install_kind() {
        // Debian package: the system installs it (graphical password prompt)
        Install::Deb => {
            run("pkexec", &["apt-get", "install", "-y", "--allow-downgrades", &file.to_string_lossy()])?;
            return std::env::current_exe().map_err(|e| e.to_string());
        }
        // AppImage: the downloaded file replaces the one that is running
        Install::AppImage => {
            let target = PathBuf::from(std::env::var_os("APPIMAGE").ok_or("APPIMAGE?")?);
            replace(&file, &target)?;
            return Ok(target);
        }
        Install::Archive => {}
    }
    // tar unpacks .tar.gz everywhere and .zip on Windows 10+
    let flags = if name.ends_with(".zip") { "-xf" } else { "-xzf" };
    run("tar", &[flags, &file.to_string_lossy(), "-C", &t])?;
    let new = find_binary(&tmp).ok_or("program not found in the package")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    replace(&new, &exe)?;
    // macOS: the app bundle is signed (ad hoc); a new program inside breaks the
    // signature and Apple Silicon would call the app "damaged": sign it again
    if cfg!(target_os = "macos") {
        if let Some(app) = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")) {
            let _ = run("codesign", &["--force", "--deep", "--sign", "-", &app.to_string_lossy()]);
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
    std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    std::fs::rename(&staged, exe).map_err(|e| format!("{}: {e}", exe.display()))
}

#[cfg(windows)]
fn replace(new: &Path, exe: &Path) -> Result<(), String> {
    // a running .exe can't be overwritten, but it can be renamed
    let old = exe.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("{}: {e}", exe.display()))?;
    std::fs::copy(new, exe).map(|_| ()).map_err(|e| format!("{}: {e}", exe.display()))
}

#[cfg(not(any(unix, windows)))]
fn replace(_new: &Path, _exe: &Path) -> Result<(), String> {
    Err("no update in the web version".into())
}

/// Starts the new program (the caller then quits).
pub fn restart(exe: &Path) -> Result<(), String> {
    Command::new(exe).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// The package an update downloads follows the installation.
    #[test]
    fn paquet_selon_installation() {
        assert_eq!(suffix_for(Install::Deb, false, false, false), "_amd64.deb");
        assert_eq!(suffix_for(Install::Deb, false, false, true), "_arm64.deb");
        assert_eq!(suffix_for(Install::AppImage, false, false, false), "-x86_64.AppImage");
        assert_eq!(suffix_for(Install::Archive, true, false, false), "windows-x86_64.zip");
        assert_eq!(suffix_for(Install::Archive, false, true, true), "macos-universal.tar.gz");
        assert_eq!(suffix_for(Install::Archive, false, false, true), "linux-arm64-raspberry-pi.tar.gz");
        // release assets: the .deb of the Pi is not taken for a PC, the setup.exe never
        let urls = ["vanadium-nc_0.2.0_arm64.deb", "vanadium-nc_0.2.0_amd64.deb", "vanadium-nc-0.2.0-windows-x86_64-setup.exe", "vanadium-nc-0.2.0-windows-x86_64.zip"];
        let pick = |suffix: &str| urls.iter().find(|u| u.ends_with(suffix)).copied();
        assert_eq!(pick("_amd64.deb"), Some("vanadium-nc_0.2.0_amd64.deb"));
        assert_eq!(pick("windows-x86_64.zip"), Some("vanadium-nc-0.2.0-windows-x86_64.zip"));
        // from the build folder (cargo): an archive install
        assert_eq!(install_kind(), Install::Archive);
    }
}
