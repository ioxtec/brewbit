use crate::progress::{Event, Stage};
use crate::{catalog::SignedIndex, managed};
use crate::{platform, settings::Preferences};
use brewbit_installer::{Product, product};
use serde::{Deserialize, Serialize};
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

#[derive(Clone, Deserialize, Serialize, Debug)]
pub struct Package {
    pub name: String,
    installed_versions: Vec<String>,
    current_version: String,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    cask: bool,
}

impl Package {
    pub fn eligible(&self) -> bool {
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

    pub fn versions(&self) -> String {
        format!(
            "{}  →  {}",
            self.installed_versions.join(", "),
            self.current_version
        )
    }

    pub fn is_app(&self) -> bool {
        self.cask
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
    Preview,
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
            Trigger::Verify | Trigger::Preview => Action::Report,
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

fn upgrade_one(
    plan: Plan,
    p: &Package,
    dynamic: Option<&SignedIndex>,
    run: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>,
    mut stage: impl FnMut(Stage),
) -> Result<()> {
    if p.name.starts_with('-') || p.name.is_empty() {
        return Err("Niepoprawna nazwa pakietu".into());
    }
    let fixed = p.managed_product().filter(|_| managed::active());
    let discovered = dynamic.filter(|i| p.detected(i).is_some());
    if fixed.is_none() && discovered.is_none() {
        stage(Stage::Upgrading);
        if p.cask {
            run(&["upgrade", "--cask", plan.flag(), &p.name])?;
        } else {
            run(&["upgrade", "--formula", &p.name])?;
        }
        return Ok(());
    }
    if let Some(item) = fixed {
        let target = item.target(&p.current_version).map_err(|e| e.to_string())?;
        if item.installed().map_err(|e| e.to_string())? >= target {
            return Err("Ambiguous installer version".into());
        }
    }
    let name = format!("homebrew/cask/{}", p.name);
    stage(Stage::Fetching);
    run(&["fetch", "--cask", &name])?;
    let path = run(&["--cache", "--cask", &name])?;
    let path = Path::new(
        std::str::from_utf8(&path)
            .map_err(|e| e.to_string())?
            .trim(),
    );
    stage(Stage::Installing);
    match (fixed, discovered) {
        (Some(item), _) => managed::install(item, path),
        (_, Some(data)) => managed::discovered(&p.name, path, &data.bytes),
        _ => unreachable!(),
    }
    .map_err(|e| e.to_string())
}

fn cycle_with_index(
    load_index: impl FnOnce() -> Option<SignedIndex>,
    mut send: impl FnMut(Event),
    plan: Plan,
    idle: impl FnOnce() -> bool,
    mut run: impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<Summary> {
    if plan.trigger != Trigger::Verify {
        run(&["update"])?;
    }
    send(Event::Scanning);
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
    let dynamic = data
        .as_ref()
        .filter(|_| managed::active() && managed::supports_catalog());
    send(Event::Queue(before.clone()));
    for (index, p) in before.iter().enumerate().filter(|(_, p)| p.eligible()) {
        let result = upgrade_one(plan, p, dynamic, &mut run, |stage| {
            send(Event::Step(index, stage))
        });
        if let Err(e) = result {
            installer_errors.push(format!("{} — {}", p.name, e));
            send(Event::Step(index, Stage::Failed));
        } else {
            send(Event::Step(index, Stage::Processed));
        }
    }
    let failed = !installer_errors.is_empty();
    send(Event::Verifying);
    let remaining = scan(plan, data.as_ref(), &mut run)?;
    let updated = before
        .into_iter()
        .filter(|p| {
            p.eligible()
                && !remaining
                    .iter()
                    .any(|r| r.name == p.name && r.cask == p.cask)
        })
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

// Migrate the last completed run once, before the next check rotates the old log.
pub fn previous_updates() -> Vec<Package> {
    let Ok(log) = fs::read_to_string(log_path()) else {
        return vec![];
    };
    if !log.trim_end().ends_with("Scan complete") {
        return vec![];
    }
    let mut scans = log.split("$ brew outdated --json").skip(1).filter_map(|s| {
        let (_, json) = s.split_once('\n')?;
        let report = serde_json::Deserializer::from_str(json)
            .into_iter::<Report>()
            .next()?
            .ok()?;
        let mut packages = report.formulae;
        packages.extend(report.casks.into_iter().map(|mut p| {
            p.cask = true;
            p
        }));
        Some(packages)
    });
    let (Some(mut before), Some(after)) = (scans.next(), scans.next()) else {
        return vec![];
    };
    before.retain(|p| {
        p.eligible()
            && !after
                .iter()
                .any(|r| p.name == r.name && p.cask == r.cask && !r.satisfied())
    });
    before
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

pub fn check(trigger: Trigger, prefs: Preferences, send: impl FnMut(Event)) -> Result<Summary> {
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
        send,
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
        cycle_with_index(|| None, |_| {}, plan, idle, run)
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
    fn preview_returns_the_queue_without_installing() {
        let mut plan = scheduled();
        plan.trigger = Trigger::Preview;
        let summary = cycle(
            plan,
            || true,
            |args| {
                assert_ne!(args[0], "upgrade");
                Ok(OLD.into())
            },
        )
        .unwrap();
        assert_eq!(summary.remaining.len(), 1);
        assert!(summary.updated.is_empty());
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
        assert_eq!(
            calls,
            ["upgrade --formula foo", "upgrade --cask --greedy demo"]
        );
    }

    #[test]
    fn progress_reports_partial_failures_in_order() {
        let mut events = vec![];
        let mixed = r#"{"formulae":[{"name":"foo","installed_versions":["1"],"current_version":"2"}],"casks":[{"name":"demo","installed_versions":["1"],"current_version":"2"}]}"#;
        let mut scans = 0;
        let summary = cycle_with_index(
            || None,
            |e| events.push(e),
            scheduled(),
            || true,
            |args| match args[0] {
                "outdated" => {
                    scans += 1;
                    Ok(if scans == 1 { mixed } else { OLD }.into())
                }
                "upgrade" if args.last() == Some(&"demo") => Err("failed".into()),
                _ => Ok(vec![]),
            },
        )
        .unwrap();
        assert!(matches!(
            events.as_slice(),
            [
                Event::Scanning,
                Event::Queue(_),
                Event::Step(0, Stage::Upgrading),
                Event::Step(0, Stage::Processed),
                Event::Step(1, Stage::Upgrading),
                Event::Step(1, Stage::Failed),
                Event::Verifying
            ]
        ));
        assert_eq!(summary.updated[0].name, "foo");
        assert_eq!(summary.remaining[0].name, "demo");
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
