//! GitHub reports (no local list): a BUG or a feature REQUEST becomes a GitHub issue.
//! With a logged-in `gh`, everything goes from the app: attached files are uploaded to
//! the `attachments` branch of the repository and shown in the issue. Without `gh`,
//! the pre-filled form (`.github/ISSUE_TEMPLATE/*.yml`) opens in the browser.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Project repository (`repository` field of Cargo.toml).
pub const REPO: &str = env!("CARGO_PKG_REPOSITORY");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Branch that holds the files attached to issues.
pub const BRANCH: &str = "attachments";
/// Largest file accepted as an attachment.
pub const MAX_FILE: u64 = 25 * 1024 * 1024;

/// Max length of a text field in the browser address, to keep it under ~8 KB.
const MAX_FIELD: usize = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bug,
    Request,
}

impl Kind {
    pub fn prefix(self) -> &'static str {
        match self {
            Kind::Bug => "[Bug]",
            Kind::Request => "[Request]",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Bug => "bug",
            Kind::Request => "enhancement",
        }
    }
    pub fn template(self) -> &'static str {
        match self {
            Kind::Bug => "bug_report.yml",
            Kind::Request => "feature_request.yml",
        }
    }
}

/// Everything that goes into one issue.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub kind: Option<Kind>,
    pub title: String,
    /// Bug: "What happens?"; request: "What would you like?" (form field `description`).
    pub text: String,
    /// Bug: steps to reproduce (`steps`).
    pub steps: String,
    /// Bug: expected result (`expected`).
    pub expected: String,
    /// Request: why / in which case (`why`).
    pub why: String,
    pub firmware: String,
    pub os: String,
    /// Console lines to include (bugs).
    pub console: Option<String>,
    pub files: Vec<PathBuf>,
}

/// Progress messages of a send, read by the interface.
#[derive(Debug)]
pub enum Progress {
    Step(String),
    Done(Result<Sent, String>),
}

#[derive(Debug)]
pub struct Sent {
    pub url: String,
    /// Files that could not be uploaded (no write access, too big...): to drop into the issue by hand.
    pub missing: Vec<PathBuf>,
}

impl Report {
    fn kind(&self) -> Kind {
        self.kind.unwrap_or(Kind::Bug)
    }

    /// Issue title: prefix + the title field, or the first line of the text (80 characters max).
    pub fn full_title(&self) -> String {
        let t = self.title.trim();
        let t = if t.is_empty() {
            self.text.trim().lines().next().unwrap_or("").trim()
        } else {
            t
        };
        format!(
            "{} {}",
            self.kind().prefix(),
            t.chars().take(80).collect::<String>()
        )
        .trim_end()
        .to_string()
    }

    /// Issue body in Markdown, same sections as the GitHub forms.
    /// `files`: (name, address) of the uploaded files; `missing`: names still to attach.
    pub fn body(&self, files: &[(String, String)], missing: &[String]) -> String {
        let text = self.text.trim();
        let text = if text.is_empty() {
            "_(to be completed / à compléter)_"
        } else {
            text
        };
        let mut b = String::new();
        // same headings and order as the GitHub forms (.github/ISSUE_TEMPLATE)
        for (head, v) in self.sections() {
            let v = v.trim();
            let v = if !v.is_empty() {
                v
            } else if head.starts_with("What") {
                text
            } else {
                "_No response_"
            };
            b += &format!("### {head}\n\n{v}\n\n");
        }
        if !files.is_empty() || !missing.is_empty() {
            b += "### Attachments / Fichiers joints\n\n";
            for (name, url) in files {
                if is_image(Path::new(name)) {
                    b += &format!("![{name}]({url})\n\n");
                } else {
                    b += &format!("- [{name}]({url})\n");
                }
            }
            for name in missing {
                b += &format!("- {name} _(to be attached / à joindre)_\n");
            }
            b += "\n";
        }
        if let Some(c) = self.console.as_deref().filter(|c| !c.trim().is_empty()) {
            b += &format!("### Console\n\n```text\n{}\n```\n\n", c.trim_end());
        }
        b += &format!(
            "### VANADIUM NC version / Version de VANADIUM NC\n\n{VERSION}\n\n\
             ### Controller firmware / Firmware du contrôleur\n\n{}\n\n\
             ### OS / Système\n\n{}\n\n\
             _Sent from VANADIUM NC (REPORT) / Envoyé depuis VANADIUM NC_\n",
            or_dash(&self.firmware),
            or_dash(&self.os)
        );
        b
    }

    /// (heading, text) of the fields of this kind, in the order of the GitHub form.
    fn sections(&self) -> Vec<(&'static str, &str)> {
        match self.kind() {
            Kind::Bug => vec![
                ("What happens? / Que se passe-t-il ?", &self.text),
                ("Steps to reproduce / Étapes pour reproduire", &self.steps),
                ("Expected result / Résultat attendu", &self.expected),
            ],
            Kind::Request => vec![
                (
                    "What would you like? / Quelle fonction voudrais-tu ?",
                    &self.text,
                ),
                (
                    "Why / in which case? / Pourquoi, dans quel cas ?",
                    &self.why,
                ),
            ],
        }
    }

    /// Form fields (`id` of .github/ISSUE_TEMPLATE/*.yml) of this kind, with their text.
    fn form_fields(&self) -> Vec<(&'static str, &str)> {
        match self.kind() {
            Kind::Bug => vec![
                ("description", self.text.trim()),
                ("steps", self.steps.trim()),
                ("expected", self.expected.trim()),
            ],
            Kind::Request => vec![("description", self.text.trim()), ("why", self.why.trim())],
        }
    }

    /// Whole report as text (title + body), copied to the clipboard with the browser form:
    /// nothing is lost if the address is cut or the browser does not open.
    pub fn clipboard_text(&self) -> String {
        let names: Vec<String> = self
            .files
            .iter()
            .map(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            })
            .collect();
        format!("{}\n\n{}", self.full_title(), self.body(&[], &names))
    }

    /// Address of the pre-filled form in the browser (files must then be dropped by hand).
    pub fn form_url(&self) -> String {
        let k = self.kind();
        let mut url = format!(
            "{REPO}/issues/new?template={}&labels={}&title={}",
            k.template(),
            k.label(),
            encode(&self.full_title())
        );
        let mut fields = vec![
            ("version", VERSION),
            ("firmware", self.firmware.as_str()),
            ("os", self.os.as_str()),
        ];
        fields.extend(self.form_fields());
        for (id, v) in fields {
            if !v.is_empty() {
                url += &format!("&{id}={}", encode(cut(v)));
            }
        }
        if let Some(c) = self.console.as_deref().filter(|c| !c.trim().is_empty()) {
            url += &format!("&log={}", encode(cut(c)));
        }
        url
    }
}

fn or_dash(s: &str) -> &str {
    if s.trim().is_empty() {
        "—"
    } else {
        s
    }
}

pub fn is_image(p: &Path) -> bool {
    let e = p
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        e.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg"
    )
}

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

/// Standard base64 (RFC 4648), for the GitHub contents API.
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// JSON string literal.
pub fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// File name safe for a path in the repository: letters, digits, `.`, `-`, `_`.
pub fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_matches('.').to_string();
    if s.is_empty() {
        "file".into()
    } else {
        s.chars().take(80).collect()
    }
}

/// System name: `PRETTY_NAME` from /etc/os-release, then OS and architecture.
pub fn os_name() -> String {
    let pretty = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| pretty_name(&t));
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

/// `owner/repo` taken from the repository address.
fn repo_slug() -> &'static str {
    REPO.trim_end_matches('/')
        .trim_start_matches("https://github.com/")
}

// ---------------------------------------------------------------------------
// gh (GitHub CLI)
// ---------------------------------------------------------------------------

/// Error of a send when GitHub CLI is not installed: the interface opens the browser form instead.
pub const GH_MISSING: &str = "gh absent";

/// Windows: a console tool (gh, curl) runs without opening a console window (#73).
pub(crate) fn hidden(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(c, 0x0800_0000); // CREATE_NO_WINDOW
    c
}

/// Runs `gh` with `args`, `input` on stdin. Returns stdout, or the first error line.
fn gh(args: &[&str], input: Option<&str>) -> Result<String, String> {
    let mut c = Command::new("gh");
    hidden(&mut c)
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            GH_MISSING.to_string()
        } else {
            format!("gh: {e}")
        }
    })?;
    if let Some(inp) = input {
        let mut stdin = child.stdin.take().ok_or("gh: stdin")?;
        stdin
            .write_all(inp.as_bytes())
            .map_err(|e| format!("gh: {e}"))?;
    }
    let out = child.wait_with_output().map_err(|e| format!("gh: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("gh: failed")
            .trim()
            .to_string())
    }
}

/// `gh api` call with a JSON body; `jq` picks the returned field.
fn gh_api(method: &str, endpoint: &str, json: &str, jq: &str) -> Result<String, String> {
    gh(
        &["api", "-X", method, endpoint, "--input", "-", "--jq", jq],
        Some(json),
    )
}

/// Commit identity: the noreply address of the logged-in account (never a personal email).
fn identity() -> Result<String, String> {
    let who = gh(
        &["api", "user", "--jq", r#"(.id|tostring) + " " + .login"#],
        None,
    )?;
    let (id, login) = who.split_once(' ').ok_or("gh: user?")?;
    Ok(format!(
        r#"{{"name":{},"email":{}}}"#,
        json_str(login),
        json_str(&format!("{id}+{login}@users.noreply.github.com"))
    ))
}

/// Creates the `attachments` branch (with no code, just a README) if it doesn't exist.
fn ensure_branch(who: &str) -> Result<(), String> {
    let slug = repo_slug();
    if gh(
        &[
            "api",
            &format!("repos/{slug}/branches/{BRANCH}"),
            "--jq",
            ".name",
        ],
        None,
    )
    .is_ok()
    {
        return Ok(());
    }
    let readme = "Files attached to VANADIUM NC issues (sent by the app's REPORT window).\\n";
    let tree = gh_api(
        "POST",
        &format!("repos/{slug}/git/trees"),
        &format!(
            r#"{{"tree":[{{"path":"README.md","mode":"100644","type":"blob","content":"{readme}"}}]}}"#
        ),
        ".sha",
    )?;
    let commit = gh_api(
        "POST",
        &format!("repos/{slug}/git/commits"),
        &format!(
            r#"{{"message":"Attachments branch","tree":{},"parents":[],"author":{who},"committer":{who}}}"#,
            json_str(&tree)
        ),
        ".sha",
    )?;
    gh_api(
        "POST",
        &format!("repos/{slug}/git/refs"),
        &format!(
            r#"{{"ref":"refs/heads/{BRANCH}","sha":{}}}"#,
            json_str(&commit)
        ),
        ".ref",
    )?;
    Ok(())
}

/// Uploads one file to the `attachments` branch; returns its download address.
fn upload(path: &Path, n: usize, who: &str) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > MAX_FILE {
        return Err(format!("> {} MB", MAX_FILE / 1024 / 1024));
    }
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let stamp = web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let name = safe_name(
        &path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
    );
    let dest = format!("{stamp}-{n}-{name}");
    let json = format!(
        r#"{{"message":{},"branch":"{BRANCH}","content":"{}","author":{who},"committer":{who}}}"#,
        json_str(&format!("Attachment {dest}")),
        base64(&data)
    );
    gh_api(
        "PUT",
        &format!("repos/{}/contents/{dest}", repo_slug()),
        &json,
        ".content.download_url",
    )
}

/// Sends the report with `gh` (blocking: run it in a thread). Progress goes to `tx`.
pub fn send(r: Report, tx: std::sync::mpsc::Sender<Progress>) {
    let res = send_inner(&r, &tx);
    let _ = tx.send(Progress::Done(res));
}

fn send_inner(r: &Report, tx: &std::sync::mpsc::Sender<Progress>) -> Result<Sent, String> {
    let step = |s: String| {
        let _ = tx.send(Progress::Step(s));
    };
    let mut files: Vec<(String, String)> = Vec::new();
    let mut missing: Vec<PathBuf> = Vec::new();
    if !r.files.is_empty() {
        step("GitHub…".into());
        // no write access (or no network): the text still goes, files are attached by hand
        let ready = identity().and_then(|who| ensure_branch(&who).map(|_| who));
        match ready {
            Ok(who) => {
                for (i, p) in r.files.iter().enumerate() {
                    step(format!(
                        "⬆ {}/{} {}",
                        i + 1,
                        r.files.len(),
                        p.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default()
                    ));
                    match upload(p, i + 1, &who) {
                        Ok(url) => files.push((
                            p.file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default(),
                            url,
                        )),
                        Err(e) => {
                            step(format!("✕ {}: {e}", p.display()));
                            missing.push(p.clone());
                        }
                    }
                }
            }
            Err(e) => {
                step(format!("✕ {e}"));
                missing = r.files.clone();
            }
        }
    }
    step("Issue…".into());
    let names: Vec<String> = missing
        .iter()
        .map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        })
        .collect();
    let body = r.body(&files, &names);
    let title = r.full_title();
    let label = r.kind().label();
    let create = |with_label: bool| {
        let mut a = vec![
            "issue",
            "create",
            "--repo",
            repo_slug(),
            "--title",
            &title,
            "--body-file",
            "-",
        ];
        if with_label {
            a.extend(["--label", label]);
        }
        gh(&a, Some(&body))
    };
    // repository without that label: try again without it
    let out = match create(true) {
        Err(e) if e.contains("label") => create(false)?,
        o => o?,
    };
    let url = out
        .lines()
        .rev()
        .find(|l| l.starts_with("https://"))
        .unwrap_or(&out)
        .trim()
        .to_string();
    Ok(Sent { url, missing })
}

/// Opens the address in the default browser.
/// Linux: `xdg-open`, then `gio open` (snap or flatpak browsers, which the generic
/// opener can miss silently), then the `webbrowser` crate.
/// Windows / macOS: the `webbrowser` crate (ShellExecute / `open`). Never `explorer.exe`:
/// with a long address full of `&` it opens the Documents folder instead (#3).
#[cfg(target_arch = "wasm32")]
pub fn open_in_browser(url: &str) -> Result<(), String> {
    web_sys::window()
        .and_then(|w| w.open_with_url_and_target(url, "_blank").ok().flatten())
        .map(|_| ())
        .ok_or_else(|| "window.open".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open_in_browser(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err(format!("not a web address: {url}"));
    }
    let mut last = String::from("no opener program");
    if cfg!(all(unix, not(target_os = "macos"))) {
        for (prog, pre) in [("xdg-open", &[][..]), ("gio", &["open"][..])] {
            match Command::new(prog)
                .args(pre)
                .arg(url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(mut child) => {
                    // wait in a separate thread: no zombie process, the interface doesn't block
                    std::thread::spawn(move || child.wait());
                    return Ok(());
                }
                Err(e) => last = format!("{prog}: {e}"),
            }
        }
    }
    webbrowser::open(url).map_err(|e| format!("{last}; webbrowser: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rep(kind: Kind, title: &str, text: &str) -> Report {
        Report {
            kind: Some(kind),
            title: title.into(),
            text: text.into(),
            firmware: "GRBL 1.1l · 5 axes".into(),
            os: "Ubuntu 25.10".into(),
            ..Default::default()
        }
    }

    #[test]
    fn titre_et_corps() {
        assert_eq!(repo_slug(), "Remustgx/Vanadium-nc");
        assert_eq!(
            rep(Kind::Bug, "", "  [EDIT] ligne rouge\nsuite").full_title(),
            "[Bug] [EDIT] ligne rouge"
        );
        assert_eq!(
            rep(Kind::Request, "Mode sombre", "détails").full_title(),
            "[Request] Mode sombre"
        );
        assert_eq!(rep(Kind::Bug, "", "").full_title(), "[Bug]");
        let mut r = rep(Kind::Bug, "t", "le texte");
        r.console = Some("ok\nerror:5".into());
        let b = r.body(
            &[
                ("vue.png".into(), "https://x/vue.png".into()),
                ("log.txt".into(), "https://x/log.txt".into()),
            ],
            &["gros.mp4".into()],
        );
        assert!(
            b.contains("le texte")
                && b.contains("GRBL 1.1l")
                && b.contains("Ubuntu")
                && b.contains(VERSION)
        );
        assert!(
            b.contains("![vue.png](https://x/vue.png)")
                && b.contains("- [log.txt](https://x/log.txt)")
                && b.contains("gros.mp4 _(to be attached")
        );
        assert!(b.contains("```text\nok\nerror:5\n```"));
        assert!(rep(Kind::Request, "", "")
            .body(&[], &[])
            .contains("What would you like?"));
        assert!(!rep(Kind::Bug, "", "x")
            .body(&[], &[])
            .contains("Attachments"));
    }

    /// #5: each field goes to the matching field of the GitHub form, by kind.
    #[test]
    fn champs_selon_le_type() {
        let mut b = rep(Kind::Bug, "t", "ça plante");
        b.steps = "1. ouvrir\n2. cliquer".into();
        b.expected = "ça marche".into();
        b.why = "ignoré pour un bogue".into();
        let body = b.body(&[], &[]);
        let at = |s: &str| body.find(s).unwrap_or_else(|| panic!("{s} in {body}"));
        assert!(
            at("### What happens?") < at("ça plante")
                && at("ça plante") < at("### Steps to reproduce")
        );
        assert!(
            at("1. ouvrir\n2. cliquer") < at("### Expected result")
                && at("### Expected result") < at("ça marche")
        );
        assert!(!body.contains("ignoré") && !body.contains("Why / in which case"));
        let u = b.form_url();
        assert!(
            u.contains("&description=%C3%A7a%20plante")
                && u.contains("&steps=1.%20ouvrir%0A2.%20cliquer")
                && u.contains("&expected=%C3%A7a%20marche"),
            "{u}"
        );
        assert!(!u.contains("&why="));

        let mut r = rep(Kind::Request, "t", "un mode tour");
        r.why = "pour fileter".into();
        r.steps = "ignoré".into();
        let body = r.body(&[], &[]);
        assert!(
            body.find("### What would you like?").unwrap() < body.find("un mode tour").unwrap()
        );
        assert!(
            body.contains("### Why / in which case? / Pourquoi, dans quel cas ?\n\npour fileter")
        );
        assert!(!body.contains("Steps") && !body.contains("ignoré"));
        let u = r.form_url();
        assert!(
            u.contains("template=feature_request.yml")
                && u.contains("&why=pour%20fileter")
                && !u.contains("&steps="),
            "{u}"
        );
        // empty optional field: like GitHub
        assert!(rep(Kind::Bug, "t", "x")
            .body(&[], &[])
            .contains("### Expected result / Résultat attendu\n\n_No response_"));
    }

    #[test]
    fn adresse_du_formulaire() {
        assert_eq!(encode("a b/é&"), "a%20b%2F%C3%A9%26");
        let u = rep(Kind::Bug, "", "[VPS] boutons cachés").form_url();
        assert!(u.starts_with("https://github.com/Remustgx/Vanadium-nc/issues/new?template=bug_report.yml&labels=bug&title=%5BBug%5D%20%5BVPS%5D"), "{u}");
        assert!(
            u.contains(&format!("&version={VERSION}"))
                && u.contains("&firmware=GRBL%201.1l%20%C2%B7%205%20axes")
        );
        let v = rep(Kind::Request, "Idée", "x").form_url();
        assert!(
            v.contains(
                "template=feature_request.yml&labels=enhancement&title=%5BRequest%5D%20Id%C3%A9e"
            ),
            "{v}"
        );
        assert!(
            !v.contains(' ') && rep(Kind::Bug, "", &"é".repeat(5000)).form_url().len() < 10_000
        );
    }

    /// #3: the whole report goes to the clipboard (nothing lost if the address is cut),
    /// and only web addresses are handed to the opener.
    #[test]
    fn repli_sans_gh() {
        let mut r = rep(Kind::Bug, "Titre", &"long ".repeat(2000));
        r.files = vec!["/tmp/vue.png".into()];
        let c = r.clipboard_text();
        assert!(c.starts_with("[Bug] Titre\n\n### What happens?"));
        assert!(
            c.contains(&"long ".repeat(2000).trim().to_string()),
            "full text, not cut like the address"
        );
        assert!(c.contains("vue.png _(to be attached"));
        assert!(
            open_in_browser("/home/x/Documents").is_err(),
            "never a file path"
        );
        assert_eq!(GH_MISSING, "gh absent");
    }

    #[test]
    fn encodages() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xff, 0xfe, 0x00, 0x10]), "//4AEA==");
        assert_eq!(json_str("a\"b\\c\nd\u{1}"), r#""a\"b\\c\nd\u0001""#);
        assert_eq!(
            safe_name("Capture d'écran 2026.png"),
            "Capture_d__cran_2026.png"
        );
        assert_eq!(safe_name(".."), "file");
        assert!(is_image(Path::new("a.PNG")) && !is_image(Path::new("a.nc")));
    }

    #[test]
    fn nom_du_systeme() {
        let t = "NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 25.10\"\nID=ubuntu\n";
        assert_eq!(pretty_name(t).as_deref(), Some("Ubuntu 25.10"));
        assert_eq!(pretty_name("ID=x"), None);
        assert!(os_name().contains(std::env::consts::OS));
    }
}
