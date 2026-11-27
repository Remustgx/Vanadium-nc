//! GitHub bug report: sends the issue directly with `gh` when it is logged in, otherwise
//! opens the `.github/ISSUE_TEMPLATE/bug_report.yml` form pre-filled (version, firmware,
//! OS, description) in the browser, where the user reviews and submits it.

/// Project repository (`repository` field of Cargo.toml).
pub const REPO: &str = env!("CARGO_PKG_REPOSITORY");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Max length of a text field, to keep the address under ~8 KB.
const MAX_FIELD: usize = 1500;

/// Percent-encoding of a query value (UTF-8, RFC 3986).
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn cut(s: &str) -> &str {
    match s.char_indices().nth(MAX_FIELD) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// System name: `PRETTY_NAME` from /etc/os-release, then OS and architecture.
pub fn os_name() -> String {
    let pretty = std::fs::read_to_string("/etc/os-release").ok().and_then(|t| pretty_name(&t));
    let base = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    match pretty {
        Some(p) => format!("{p} ({base})"),
        None => base,
    }
}

fn pretty_name(os_release: &str) -> Option<String> {
    os_release
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim().trim_matches('"').to_string())
        .filter(|v| !v.is_empty())
}

/// Address of the pre-filled bug form. The title is taken from the description.
pub fn issue_url(firmware: &str, os: &str, description: &str) -> String {
    let description = cut(description.trim());
    let title = title_of(description);
    let mut url = format!("{REPO}/issues/new?template=bug_report.yml&labels=bug&title={}", encode(title.trim_end()));
    for (id, v) in [("version", VERSION), ("firmware", firmware), ("os", os), ("description", description)] {
        if !v.is_empty() {
            url += &format!("&{id}={}", encode(cut(v)));
        }
    }
    url
}

/// Issue title: "[Bug]" + first line of the description (80 characters max).
pub fn title_of(description: &str) -> String {
    let first = description.trim().lines().next().unwrap_or("").trim();
    format!("[Bug] {}", first.chars().take(80).collect::<String>()).trim_end().to_string()
}

/// Issue body sent by `gh`, with the same sections as the form.
pub fn issue_body(firmware: &str, os: &str, description: &str) -> String {
    let d = cut(description.trim());
    let d = if d.is_empty() { "_(to be completed / à compléter)_" } else { d };
    format!(
        "### What happens? / Que se passe-t-il ?\n\n{d}\n\n\
         ### VANADIUM NC version / Version de VANADIUM NC\n\n{VERSION}\n\n\
         ### Controller firmware / Firmware du contrôleur\n\n{}\n\n\
         ### OS / Système\n\n{}\n\n\
         _Sent from VANADIUM NC (REPORT A BUG) / Envoyé depuis VANADIUM NC_\n",
        cut(firmware),
        cut(os)
    )
}

/// `owner/repo` taken from the repository address.
fn repo_slug() -> &'static str {
    REPO.trim_end_matches('/').trim_start_matches("https://github.com/")
}

/// Creates the issue directly with `gh` (logged-in GitHub CLI). Blocking: run it
/// in a thread. Returns the address of the created issue, or the error (no gh, not logged in…).
pub fn send_with_gh(firmware: &str, os: &str, description: &str) -> Result<String, String> {
    let title = title_of(description);
    let body = issue_body(firmware, os, description);
    let run = |label: bool| {
        let mut c = std::process::Command::new("gh");
        c.args(["issue", "create", "--repo", repo_slug(), "--title", &title, "--body", &body]);
        if label {
            c.args(["--label", "bug"]);
        }
        c.stdin(std::process::Stdio::null()).env("GH_PROMPT_DISABLED", "1").env("NO_COLOR", "1").output()
    };
    let out = run(true).map_err(|e| format!("gh : {e}"))?;
    // repository without a "bug" label: try again without it
    let out = if !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("label") {
        run(false).map_err(|e| format!("gh : {e}"))?
    } else {
        out
    };
    if out.status.success() {
        let txt = String::from_utf8_lossy(&out.stdout);
        Ok(txt.lines().rev().find(|l| l.starts_with("https://")).unwrap_or(txt.trim()).trim().to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err.lines().find(|l| !l.trim().is_empty()).unwrap_or("gh : échec").trim().to_string())
    }
}

/// Opens the address in the desktop's default browser (`xdg-open`, then `gio open`).
/// Needed for snap or flatpak browsers, which egui's built-in opener misses silently.
pub fn open_in_browser(url: &str) -> Result<(), String> {
    let tries: &[(&str, &[&str])] = if cfg!(target_os = "macos") {
        &[("open", &[])]
    } else if cfg!(target_os = "windows") {
        &[("explorer", &[])]
    } else {
        &[("xdg-open", &[]), ("gio", &["open"])]
    };
    let mut last = String::from("aucun programme d'ouverture");
    for (prog, pre) in tries {
        match std::process::Command::new(prog)
            .args(*pre)
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(mut child) => {
                // wait in a separate thread: no zombie process, the interface doesn't block
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
            Err(e) => last = format!("{prog} : {e}"),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_pre_remplie() {
        assert_eq!(encode("a b/é&"), "a%20b%2F%C3%A9%26");
        let u = issue_url("GRBL 1.1l · 5 axes", "Ubuntu 25.10 (linux x86_64)", "[VPS] boutons cachés\ndétails");
        assert!(u.starts_with("https://github.com/Remustgx/Vanadium-nc/issues/new?template=bug_report.yml"), "{u}");
        assert!(u.contains("&version=0.1.0"));
        assert!(u.contains("&firmware=GRBL%201.1l%20%C2%B7%205%20axes"));
        assert!(u.contains("&title=%5BBug%5D%20%5BVPS%5D%20boutons%20cach%C3%A9s&"), "{u}");
        assert!(!u.contains(' ') && !u.contains('\n'));
        // empty description: no field, title "[Bug]"
        let v = issue_url("", "linux", "  ");
        assert!(!v.contains("description=") && !v.contains("firmware=") && v.contains("title=%5BBug%5D&"), "{v}");
        // very long description cut
        assert!(issue_url("", "", &"é".repeat(5000)).len() < 10_000);
    }

    #[test]
    fn corps_du_ticket() {
        assert_eq!(repo_slug(), "Remustgx/Vanadium-nc");
        assert_eq!(title_of("  [EDIT] ligne rouge\nsuite"), "[Bug] [EDIT] ligne rouge");
        assert_eq!(title_of(""), "[Bug]");
        let b = issue_body("GRBL 1.1l", "Ubuntu", "[EDIT] ligne rouge");
        assert!(b.contains("[EDIT] ligne rouge") && b.contains("GRBL 1.1l") && b.contains("Ubuntu") && b.contains(VERSION));
        assert!(issue_body("", "", " ").contains("à compléter"));
    }

    #[test]
    fn nom_du_systeme() {
        let t = "NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 25.10\"\nID=ubuntu\n";
        assert_eq!(pretty_name(t).as_deref(), Some("Ubuntu 25.10"));
        assert_eq!(pretty_name("ID=x"), None);
        assert!(os_name().contains(std::env::consts::OS));
    }
}
