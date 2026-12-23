//! Linux: serial port refused (Permission denied). The user is added to the dialout
//! group (for good, at the next login) and a udev rule gives the USB serial ports to
//! the user sitting at the screen (uaccess: at once, no logout).

/// udev rule; before 73-seat-late.rules, which turns the uaccess tag into an ACL.
pub const RULE_FILE: &str = "/etc/udev/rules.d/70-vanadium-nc-serial.rules";
pub const RULE: &str = "# VANADIUM NC : ports série USB pour l'utilisateur devant l'écran\n\
SUBSYSTEM==\"tty\", KERNEL==\"ttyUSB[0-9]*|ttyACM[0-9]*\", TAG+=\"uaccess\"\n\
# carte Mach3 USB (RNR)\n\
SUBSYSTEM==\"hidraw\", ATTRS{idVendor}==\"a720\", ATTRS{idProduct}==\"f803\", TAG+=\"uaccess\"\n";

/// Port named in a link error when Linux refused it (link.rs: "Impossible d'ouvrir {n} : {e}").
pub fn denied_port(err: &str) -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let rest = err.strip_prefix("Impossible d'ouvrir ")?;
    let (port, why) = rest.split_once(" : ")?;
    (port.starts_with("/dev/") && why.to_lowercase().contains("permission denied"))
        .then(|| port.to_string())
}

/// Root script run by pkexec: $1 user, $2 rule, $3 rule file, $4 port.
const SCRIPT: &str = "usermod -aG dialout \"$1\" && printf '%s' \"$2\" > \"$3\" \
&& udevadm control --reload-rules && udevadm trigger --subsystem-match=tty --subsystem-match=hidraw --action=change \
&& udevadm settle; setfacl -m u:\"$1\":rw \"$4\" 2>/dev/null; exit 0";

fn args<'a>(user: &'a str, port: &'a str) -> Vec<&'a str> {
    vec!["sh", "-c", SCRIPT, "sh", user, RULE, RULE_FILE, port]
}

/// Asks the password (pkexec) and gives the port; blocks until done.
#[cfg(not(target_arch = "wasm32"))]
pub fn grant(port: &str) -> Result<(), String> {
    let out = std::process::Command::new("id").arg("-un").output();
    let user = out
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|u| !u.is_empty())
        .or_else(|| std::env::var("USER").ok())
        .ok_or("user?")?;
    let out = std::process::Command::new("pkexec")
        .args(args(&user, port))
        .output()
        .map_err(|e| format!("pkexec: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if e.is_empty() {
            format!("pkexec: {}", out.status)
        } else {
            e
        })
    }
}

#[cfg(target_arch = "wasm32")]
pub fn grant(_port: &str) -> Result<(), String> {
    Err("web".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "linux")]
    fn port_refuse_reconnu() {
        assert_eq!(
            denied_port("Impossible d'ouvrir /dev/ttyUSB0 : Permission denied").as_deref(),
            Some("/dev/ttyUSB0")
        );
        assert_eq!(
            denied_port("Impossible d'ouvrir /dev/ttyACM1 : Permission denied (os error 13)")
                .as_deref(),
            Some("/dev/ttyACM1")
        );
        assert_eq!(
            denied_port("Impossible d'ouvrir /dev/ttyUSB0 : Device or resource busy"),
            None
        );
        assert_eq!(
            denied_port("Impossible de joindre 1.2.3.4 : Permission denied"),
            None
        );
    }

    /// The script really runs: user, rule and port arrive as arguments, never in the
    /// command text (a user name can't break out).
    #[test]
    #[cfg(unix)]
    fn script_et_regle() {
        assert!(
            RULE.contains("TAG+=\"uaccess\"") && RULE.contains("ttyUSB") && RULE.contains("ttyACM")
        );
        assert!(RULE_FILE.contains("/70-"), "avant 73-seat-late.rules");
        let a = args("x; rm -rf /", "/dev/ttyUSB0");
        assert_eq!(a[4], "x; rm -rf /");
        assert!(!a[2].contains("ttyUSB0"));
        // dry run of the script with harmless commands in place of the root ones
        let dir = std::env::temp_dir().join(format!("vanadium-port-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for c in ["usermod", "udevadm", "setfacl"] {
            let p = dir.join(c);
            std::fs::write(
                &p,
                "#!/bin/sh\necho \"$0 $*\" >> \"$(dirname \"$0\")/log\"\n",
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let rule = dir.join("rule");
        let mut a = args("bob", "/dev/ttyUSB0");
        let r = rule.to_string_lossy().to_string();
        a[6] = &r;
        let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
        let st = std::process::Command::new(a[0])
            .args(&a[1..])
            .env("PATH", path)
            .status()
            .unwrap();
        assert!(st.success());
        assert_eq!(std::fs::read_to_string(&rule).unwrap(), RULE);
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        assert!(log.contains("usermod -aG dialout bob"), "{log}");
        assert!(log.contains("setfacl -m u:bob:rw /dev/ttyUSB0"), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
