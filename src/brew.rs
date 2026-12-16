use crate::{catalog::SignedIndex, managed};
use crate::{platform, settings::Preferences};
use brewbit_installer::{Product, product};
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
    #[serde(skip)]
    cask: bool,
}

impl Package {
    fn eligible(&self) -> bool {
        !self.pinned
    }

    fn managed_product(&self) -> Option<&'static Product> {
        if self.cask { product(&self.name) } else { None }
    }

    fn detected(&self, index: &SignedIndex) -> Option<(Vec<u32>, Vec<u32>)> {
        if self.managed_product().is_some() || !self.cask {
            return None;
        }
        let entry = index.index.casks.get(&self.name)?;
        if entry.version != self.current_version {
            return None;
        }
        let receipt = entry.direct_pkg()?;
        Some((
            brewbit_installer::receipt_version(receipt).ok()?,
            brewbit_installer::version(&entry.version).ok()?,
        ))
    }

    fn satisfied(&self) -> bool {
        if self.cask && self.name == "synology-drive" {
            // Different builds sometimes share the same package receipt version.
            let Some((_, build)) = self.current_version.split_once(',') else {
                return false;
            };
            let Ok(out) = Command::new("/usr/bin/plutil")
                .args([
                    "-extract",
                    "CFBundleVersion",
                    "raw",
                    "/Applications/Synology Drive Client.app/Contents/Info.plist",
                ])
                .output()
            else {
                return false;
            };
            if !out.status.success()
                || !matches!((String::from_utf8_lossy(&out.stdout).trim().parse::<u64>(),build.parse::<u64>()),(Ok(current),Ok(target)) if current>=target)
            {
                return false;
            }
        }
        // Vendor installers update macOS receipts, not Homebrew's Caskroom metadata.
        self.managed_product().is_some_and(|p| {
            matches!((p.installed(), p.target(&self.current_version)), (Ok(current),Ok(target)) if current >= target)
        })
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
    pub deferred: bool,
    pub installer_errors: Vec<String>,
}

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, PartialEq)]
pub enum Trigger {
    Verify,
    Scheduled,
    Manual,
}

#[derive(Clone, Copy)]
struct Plan {
    trigger: Trigger,
    prefs: Preferences,
}

#[derive(PartialEq, Debug)]
enum Action {
    Report,
    WaitForIdle,
    Install,
}

impl Plan {
    fn flag(self) -> &'static str {
        if self.prefs.include_self_updating {
            "--greedy"
        } else {
            "--greedy-latest"
        }
    }

    fn action(self, idle: impl FnOnce() -> bool) -> Action {
        match self.trigger {
            Trigger::Verify => Action::Report,
            Trigger::Manual => Action::Install,
            Trigger::Scheduled if !self.prefs.automatic => Action::Report,
            Trigger::Scheduled if self.prefs.idle_only && !idle() => Action::WaitForIdle,
            Trigger::Scheduled => Action::Install,
        }
    }
}

fn scan(
    plan: Plan,
    index: Option<&SignedIndex>,
    run: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<Vec<Package>> {
    let json = run(&["outdated", "--json", plan.flag()])?;
    let mut report: Report = serde_json::from_slice(&json)
        .map_err(|e| format!("Nieprawidłowy raport Homebrew ({e})"))?;
    for item in &mut report.casks {
        item.cask = true;
    }
    report.casks.retain(|p| {
        !(p.satisfied()
            || index
                .and_then(|i| p.detected(i))
                .is_some_and(|(v, t)| v >= t))
    });
    report.formulae.append(&mut report.casks);
    Ok(report.formulae)
}

fn upgrade(
    plan: Plan,
    before: &[Package],
    index: Option<&SignedIndex>,
    errors: &mut Vec<String>,
    run: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> bool {
    let mut failed = false;
    let dynamic = index.filter(|_| managed::active() && managed::supports_catalog());
    let mut casks = vec!["upgrade", "--cask", plan.flag()];
    if before.iter().any(|p| !p.cask && p.eligible()) {
        failed |= run(&["upgrade", "--formula"]).is_err();
    }
    for p in before.iter().filter(|p| p.cask && p.eligible()) {
        if let Some(item) = p.managed_product().filter(|_| managed::active()) {
            let result = (|| {
                let target = item.target(&p.current_version).map_err(|e| e.to_string())?;
                if item.installed().map_err(|e| e.to_string())? >= target {
                    return Err(String::from("Ambiguous installer version"));
                }
                run(&["fetch", "--cask", item.name])?;
                let path = run(&["--cache", "--cask", item.name])?;
                let path = std::str::from_utf8(&path)
                    .map_err(|e| e.to_string())?
                    .trim();
                managed::install(item, Path::new(path)).map_err(|e| e.to_string())
            })();
            if let Err(e) = result {
                errors.push(format!("{} — {}", p.name, e));
                failed = true;
            }
        } else if let Some(data) = dynamic.filter(|i| p.detected(i).is_some()) {
            let result = (|| {
                let name = format!("homebrew/cask/{}", p.name);
                run(&["fetch", "--cask", &name])?;
                let path = run(&["--cache", "--cask", &name])?;
                let path = std::str::from_utf8(&path)
                    .map_err(|e| e.to_string())?
                    .trim();
                managed::discovered(&p.name, Path::new(path), &data.bytes)
                    .map_err(|e| e.to_string())
            })();
            if let Err(e) = result {
                errors.push(format!("{} — {}", p.name, e));
                failed = true;
            }
        } else if p.name.starts_with('-') || p.name.is_empty() {
            failed = true;
        } else {
            casks.push(&p.name);
        }
    }
    if casks.len() > 3 {
        failed |= run(&casks).is_err();
    }
    failed
}

fn cycle_with_index(
    load_index: impl FnOnce() -> Option<SignedIndex>,
    plan: Plan,
    idle: impl FnOnce() -> bool,
    mut run: impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<Summary> {
    if plan.trigger != Trigger::Verify {
        run(&["update"])?;
    }
    let data = load_index();
    let before = scan(plan, data.as_ref(), &mut run)?;
    let available = before.iter().any(Package::eligible);
    let action = plan.action(idle);
    if action != Action::Install || !available {
        return Ok(Summary {
            updated: vec![],
            remaining: before,
            failed: false,
            needs_admin: false,
            deferred: available && action == Action::WaitForIdle,
            installer_errors: Vec::new(),
        });
    }
    // A partial upgrade can succeed for some packages. Always check the result again.
    let mut installer_errors = Vec::new();
    let failed = upgrade(
        plan,
        &before,
        data.as_ref(),
        &mut installer_errors,
        &mut run,
    );
    let remaining = scan(plan, data.as_ref(), &mut run)?;
    let updated = before
        .into_iter()
        .filter(|p| p.eligible() && !remaining.iter().any(|r| r.name == p.name))
        .collect();
    Ok(Summary {
        updated,
        remaining,
        failed,
        needs_admin: false,
        deferred: false,
        installer_errors,
    })
}

pub fn log_path() -> PathBuf {
    PathBuf::from(env::var_os("HOME").expect("macOS home directory"))
        .join("Library/Logs/Brewbit.log")
}

pub fn requires_admin(stderr: &[u8]) -> bool {
    String::from_utf8_lossy(stderr).lines().any(|line| {
        line.starts_with("sudo: a terminal is required")
            || line.starts_with("sudo: a password is required")
            || line.starts_with("sudo: no tty present")
    })
}

pub fn command() -> Result<Command> {
    let brew = ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
        .into_iter()
        .find(|p| Path::new(p).is_file())
        .ok_or("Nie znaleziono Homebrew")?;
    let mut cmd = Command::new(brew);
    cmd.env(
        "PATH",
        "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
    )
    .env("HOMEBREW_NO_AUTO_UPDATE", "1")
    .env("GIT_TERMINAL_PROMPT", "0")
    .env_remove("HOMEBREW_UPGRADE_GREEDY")
    .env_remove("HOMEBREW_UPGRADE_AUTO_UPDATES_CASKS")
    .stdin(Stdio::null())
    .env("LC_MESSAGES", "C");
    Ok(cmd)
}

pub fn check(trigger: Trigger, prefs: Preferences) -> Result<Summary> {
    let path = if trigger == Trigger::Verify {
        log_path().with_file_name("Brewbit-verify.log")
    } else {
        log_path()
    };
    let io_error = |e: std::io::Error| e.to_string();
    fs::create_dir_all(path.parent().unwrap()).map_err(io_error)?;
    let mut log = File::create(path).map_err(io_error)?;
    let mut needs_admin = false;
    let mut result = cycle_with_index(
        || SignedIndex::load().ok(),
        Plan { trigger, prefs },
        platform::idle,
        |args| {
            writeln!(log, "$ brew {}", args.join(" ")).map_err(io_error)?;
            let output = command()?.args(args).output().map_err(io_error)?;
            log.write_all(&output.stderr).map_err(io_error)?;
            if args[0] == "upgrade" && !output.status.success() {
                needs_admin |= requires_admin(&output.stderr);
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
        },
    );
    if let Ok(summary) = &result {
        for error in &summary.installer_errors {
            writeln!(log, "Installer: {error}").map_err(io_error)?;
        }
    }
    let status = match &mut result {
        Ok(summary) if needs_admin && summary.remaining.iter().any(Package::eligible) => {
            summary.needs_admin = true;
            "Administrator authentication required"
        }
        Ok(summary) if summary.deferred => "Waiting for idle",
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
    fn cycle(
        plan: Plan,
        idle: impl FnOnce() -> bool,
        run: impl FnMut(&[&str]) -> Result<Vec<u8>>,
    ) -> Result<Summary> {
        cycle_with_index(|| None, plan, idle, run)
    }
    fn scheduled() -> Plan {
        Plan {
            trigger: Trigger::Scheduled,
            prefs: Preferences {
                hours: 6,
                automatic: true,
                idle_only: true,
                include_self_updating: true,
                open_terminal: false,
            },
        }
    }

    #[test]
    fn idle_and_manual_policy() {
        let mut plan = scheduled();
        assert_eq!(plan.flag(), "--greedy");
        let summary = cycle(
            plan,
            || false,
            |args| {
                assert_ne!(args[0], "upgrade");
                Ok(OLD.into())
            },
        )
        .unwrap();
        assert!(summary.deferred);
        plan.prefs.automatic = false;
        assert_eq!(plan.action(|| true), Action::Report);
        plan.trigger = Trigger::Manual;
        assert_eq!(plan.action(|| false), Action::Install);
        plan.prefs.include_self_updating = false;
        assert_eq!(plan.flag(), "--greedy-latest");
    }

    #[test]
    fn background_policy_respects_activity() {
        let mut plan = scheduled();
        assert_eq!(plan.action(|| true), Action::Install);
        assert_eq!(plan.action(|| false), Action::WaitForIdle);
        plan.prefs.idle_only = false;
        assert_eq!(plan.action(|| false), Action::Install);
        plan.trigger = Trigger::Verify;
        assert_eq!(plan.action(|| true), Action::Report);
    }

    #[test]
    fn includes_unversioned_casks_reported_by_homebrew() {
        let mut upgraded = false;
        cycle(
            scheduled(),
            || true,
            |args| {
                if args[0] != "update" {
                    assert!(args.contains(&"--greedy"));
                }
                if args[0] == "upgrade" {
                    upgraded = true;
                }
                Ok(OLD.replace("\"2\"", "\"latest\"").into())
            },
        )
        .unwrap();
        assert!(upgraded);
    }
    const EMPTY: &str = r#"{"formulae":[],"casks":[]}"#;
    const OLD: &str = r#"{"formulae":[],"casks":[{"name":"demo","installed_versions":["1"],"current_version":"2","pinned":false}]}"#;

    #[test]
    fn groups_formulae_and_targets_only_selected_casks() {
        let mut calls = vec![];
        let mixed = r#"{"formulae":[{"name":"foo","installed_versions":["1"],"current_version":"2"}],"casks":[{"name":"demo","installed_versions":["1"],"current_version":"2"},{"name":"skip","installed_versions":["1"],"current_version":"2","pinned":true}]}"#;
        cycle(
            scheduled(),
            || true,
            |args| {
                if args[0] == "upgrade" {
                    calls.push(args.join(" "));
                }
                Ok(mixed.into())
            },
        )
        .unwrap();
        assert_eq!(calls, ["upgrade --formula", "upgrade --cask --greedy demo"]);
    }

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
        let summary = cycle(
            scheduled(),
            || true,
            |args| {
                let (cmd, data) = steps.next().unwrap();
                assert_eq!(args[0], cmd);
                Ok(data.into())
            },
        )
        .unwrap();
        assert_eq!(summary.updated.len(), 1);
        assert!(summary.remaining.is_empty());
    }

    #[test]
    fn skips_blocked_or_read_only() {
        for (verify, data) in [
            (true, OLD.to_owned()),
            (false, OLD.replace("false", "true")),
            (false, EMPTY.to_owned()),
        ] {
            cycle(
                Plan {
                    trigger: if verify {
                        Trigger::Verify
                    } else {
                        Trigger::Scheduled
                    },
                    ..scheduled()
                },
                || true,
                |args| {
                    assert!(args[0] == "outdated" || (!verify && args[0] == "update"));
                    Ok(data.as_bytes().into())
                },
            )
            .unwrap();
        }
    }

    #[test]
    fn errors_do_not_mean_up_to_date() {
        assert!(cycle(scheduled(), || true, |_| Ok(b"{}".to_vec())).is_err());
        assert!(
            cycle(
                scheduled(),
                || true,
                |args| {
                    assert_eq!(args[0], "update");
                    Err("offline".into())
                }
            )
            .is_err()
        );
        let summary = cycle(
            scheduled(),
            || true,
            |args| {
                if args[0] == "upgrade" {
                    Err("failed".into())
                } else {
                    Ok(OLD.into())
                }
            },
        )
        .unwrap();
        assert!(summary.failed && summary.remaining.len() == 1 && summary.updated.is_empty());
    }
}
