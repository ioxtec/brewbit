use serde::Deserialize;
use std::{
    env,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Deserialize)]
struct Report {
    formulae: Vec<Package>,
    casks: Vec<Package>,
}

#[derive(Deserialize, Debug)]
pub struct Package {
    name: String,
    installed_versions: Vec<String>,
    current_version: String,
    #[serde(default)]
    pinned: bool,
}

impl Package {
    fn eligible(&self) -> bool {
        !self.pinned && self.current_version != "latest"
    }

    pub fn description(&self) -> String {
        let suffix = if self.pinned { " (blokada)" } else { "" };
        format!(
            "{}   {} → {}{}",
            self.name,
            self.installed_versions.join(", "),
            self.current_version,
            suffix
        )
    }
}

pub struct Summary {
    pub updated: Vec<Package>,
    pub remaining: Vec<Package>,
    pub failed: bool,
    pub needs_admin: bool,
}

type Result<T> = std::result::Result<T, String>;

fn scan(run: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>) -> Result<Vec<Package>> {
    let json = run(&["outdated", "--json", "--greedy-auto-updates"])?;
    let mut report: Report = serde_json::from_slice(&json)
        .map_err(|e| format!("Nieprawidłowy raport Homebrew ({e})"))?;
    report.formulae.append(&mut report.casks);
    Ok(report.formulae)
}

fn cycle(verify: bool, mut run: impl FnMut(&[&str]) -> Result<Vec<u8>>) -> Result<Summary> {
    if !verify {
        run(&["update"])?;
    }
    let before = scan(&mut run)?;
    if verify || !before.iter().any(Package::eligible) {
        return Ok(Summary {
            updated: vec![],
            remaining: before,
            failed: false,
            needs_admin: false,
        });
    }
    // A partial upgrade can succeed for some packages. Always check the result again.
    let failed = run(&["upgrade", "--greedy-auto-updates"]).is_err();
    let remaining = scan(&mut run)?;
    let updated = before
        .into_iter()
        .filter(|p| p.eligible() && !remaining.iter().any(|r| r.name == p.name))
        .collect();
    Ok(Summary {
        updated,
        remaining,
        failed,
        needs_admin: false,
    })
}

pub fn log_path() -> PathBuf {
    PathBuf::from(env::var_os("HOME").expect("macOS home directory"))
        .join("Library/Logs/Brewbit.log")
}

fn requires_admin(stderr: &[u8]) -> bool {
    String::from_utf8_lossy(stderr).lines().any(|line| {
        line.starts_with("sudo: a terminal is required")
            || line.starts_with("sudo: a password is required")
            || line.starts_with("sudo: no tty present")
    })
}

pub fn check(verify: bool) -> Result<Summary> {
    let brew = ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
        .into_iter()
        .find(|p| Path::new(p).is_file())
        .ok_or("Nie znaleziono Homebrew")?;
    let path = if verify {
        log_path().with_file_name("Brewbit-verify.log")
    } else {
        log_path()
    };
    let io_error = |e: std::io::Error| e.to_string();
    fs::create_dir_all(path.parent().unwrap()).map_err(io_error)?;
    let mut log = File::create(path).map_err(io_error)?;
    let mut needs_admin = false;
    let mut result = cycle(verify, |args| {
        writeln!(log, "$ brew {}", args.join(" ")).map_err(io_error)?;
        let output = Command::new(brew)
            .args(args)
            .env(
                "PATH",
                "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
            )
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env_remove("HOMEBREW_UPGRADE_GREEDY")
            .stdin(Stdio::null())
            .env("LC_MESSAGES", "C")
            .output()
            .map_err(io_error)?;
        log.write_all(&output.stderr).map_err(io_error)?;
        if args[0] == "upgrade" && !output.status.success() {
            needs_admin = requires_admin(&output.stderr);
        }
        writeln!(
            log,
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            output.status
        )
        .map_err(io_error)?;
        if !output.status.success() {
            return Err(format!("Błąd polecenia brew {}", args[0]));
        }
        Ok(output.stdout)
    });
    let status = match &mut result {
        Ok(summary) if needs_admin && summary.remaining.iter().any(Package::eligible) => {
            summary.needs_admin = true;
            "Administrator authentication required"
        }
        Ok(summary) if summary.failed => "Upgrade failed",
        Ok(_) => "Scan complete",
        Err(_) => "Scan failed",
    };
    writeln!(log, "{status}").map_err(io_error)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    const EMPTY: &str = r#"{"formulae":[],"casks":[]}"#;
    const OLD: &str = r#"{"formulae":[],"casks":[{"name":"demo","installed_versions":["1"],"current_version":"2","pinned":false}]}"#;

    #[test]
    fn recognizes_noninteractive_sudo_errors() {
        assert!(requires_admin(b"Fetching tailscale-app\nsudo: a terminal is required to read the password; either use the -S option"));
        assert!(requires_admin(b"sudo: a password is required\n"));
        assert!(!requires_admin(b"Error: download failed"));
        assert!(!requires_admin(b"Uninstalling packages with sudo"));
    }

    #[test]
    fn verifies_upgrade() {
        let mut steps = [
            ("update", ""),
            ("outdated", OLD),
            ("upgrade", ""),
            ("outdated", EMPTY),
        ]
        .into_iter();
        let summary = cycle(false, |args| {
            let (cmd, data) = steps.next().unwrap();
            assert_eq!(args[0], cmd);
            Ok(data.into())
        })
        .unwrap();
        assert_eq!(summary.updated.len(), 1);
        assert!(summary.remaining.is_empty());
    }

    #[test]
    fn skips_blocked_or_read_only() {
        for (verify, data) in [
            (true, OLD.to_owned()),
            (false, OLD.replace("false", "true")),
            (false, OLD.replace("\"2\"", "\"latest\"")),
            (false, EMPTY.to_owned()),
        ] {
            cycle(verify, |args| {
                assert!(args[0] == "outdated" || (!verify && args[0] == "update"));
                Ok(data.as_bytes().into())
            })
            .unwrap();
        }
    }

    #[test]
    fn errors_do_not_mean_up_to_date() {
        assert!(cycle(false, |_| Ok(b"{}".to_vec())).is_err());
        assert!(
            cycle(false, |args| {
                assert_eq!(args[0], "update");
                Err("offline".into())
            })
            .is_err()
        );
        let summary = cycle(false, |args| {
            if args[0] == "upgrade" {
                Err("failed".into())
            } else {
                Ok(OLD.into())
            }
        })
        .unwrap();
        assert!(summary.failed && summary.remaining.len() == 1 && summary.updated.is_empty());
    }
}
