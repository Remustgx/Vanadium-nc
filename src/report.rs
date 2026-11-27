//! Rapport de bug GitHub : adresse du formulaire `.github/ISSUE_TEMPLATE/bug_report.yml`
//! pré-remplie (version, firmware, OS, description). Rien n'est envoyé : le navigateur
//! ouvre le formulaire, l'utilisateur relit et valide lui-même.

/// Dépôt du projet (champ `repository` du Cargo.toml).
pub const REPO: &str = env!("CARGO_PKG_REPOSITORY");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Longueur max d'un champ texte, pour garder l'adresse sous ~8 ko.
const MAX_FIELD: usize = 1500;

/// Encodage « pourcent » d'une valeur de requête (UTF-8, RFC 3986).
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

/// Nom du système : `PRETTY_NAME` de /etc/os-release, puis OS et architecture.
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

/// Adresse du formulaire de bug pré-rempli. Le titre est tiré de la description.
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

/// Titre du ticket : « [Bug] » + première ligne de la description (80 caractères max).
pub fn title_of(description: &str) -> String {
    let first = description.trim().lines().next().unwrap_or("").trim();
    format!("[Bug] {}", first.chars().take(80).collect::<String>()).trim_end().to_string()
}

/// Corps du ticket envoyé par `gh`, avec les mêmes rubriques que le formulaire.
pub fn issue_body(firmware: &str, os: &str, description: &str) -> String {
    let d = cut(description.trim());
    let d = if d.is_empty() { "_(à compléter / to be completed)_" } else { d };
    format!(
        "### Que se passe-t-il ? / What happens?\n\n{d}\n\n\
         ### Version de VANADIUM NC\n\n{VERSION}\n\n\
         ### Firmware du contrôleur / Controller firmware\n\n{}\n\n\
         ### Système / OS\n\n{}\n\n\
         _Envoyé depuis VANADIUM NC (SIGNALER UN BUG) / Sent from VANADIUM NC_\n",
        cut(firmware),
        cut(os)
    )
}

/// `owner/repo` tiré de l'adresse du dépôt.
fn repo_slug() -> &'static str {
    REPO.trim_end_matches('/').trim_start_matches("https://github.com/")
}

/// Crée le ticket directement avec `gh` (GitHub CLI connecté). Bloquant : à lancer
/// dans un fil. Retourne l'adresse du ticket créé, ou l'erreur (gh absent, pas connecté…).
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
    // dépôt sans étiquette « bug » : on réessaie sans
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

/// Ouvre l'adresse dans le navigateur par défaut du bureau (`xdg-open`, puis `gio open`).
/// Sert pour les navigateurs en snap ou flatpak, que l'ouverture intégrée d'egui rate sans erreur.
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
                // attendre dans un fil à part : pas de processus zombie, pas de blocage de l'interface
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
        // description vide : pas de champ, titre « [Bug] »
        let v = issue_url("", "linux", "  ");
        assert!(!v.contains("description=") && !v.contains("firmware=") && v.contains("title=%5BBug%5D&"), "{v}");
        // très longue description coupée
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
