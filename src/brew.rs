use crate::activity::{self, Entry, Kind, Status};
use crate::i18n as tr;
use crate::progress::{Event, Stage};
use crate::{catalog::SignedIndex, managed};
use crate::{platform, settings::Preferences};
use brewbit_installer::{Product, product};
use serde::{Deserialize, Serialize};
use std::time::Instant;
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
    #[serde(skip)]
    pub waiting_for: Vec<String>,
    pub(crate) installed_versions: Vec<String>,
    #[serde(skip)]
    pub security: u8,
    pub current_version: String,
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
    pub deferred: Option<Wait>,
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
    security: bool,
    is_running: fn(&[String]) -> bool,
    trigger: Trigger,
    prefs: Preferences,
}

#[derive(PartialEq, Debug)]
enum Action {
    Report,
    Wait(Wait),
    Install,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Wait {
    Running,
    Presentation,
    Night(usize, usize),
    Power,
    Idle,
}

pub fn blocker(prefs: Preferences, idle: impl FnOnce() -> bool) -> Option<Wait> {
    conditions(
        prefs,
        || platform::night_window(prefs.start, prefs.end),
        platform::on_ac,
        idle,
    )
}

fn conditions(
    prefs: Preferences,
    night: impl FnOnce() -> bool,
    ac: impl FnOnce() -> bool,
    idle: impl FnOnce() -> bool,
) -> Option<Wait> {
    if prefs.paused() {
        Some(Wait::Presentation)
    } else if prefs.night_only && !night() {
        Some(Wait::Night(prefs.start, prefs.end))
    } else if prefs.ac_only && !ac() {
        Some(Wait::Power)
    } else if prefs.idle_only && !idle() {
        Some(Wait::Idle)
    } else {
        None
    }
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
            Trigger::Scheduled => blocker(self.prefs, idle).map_or(Action::Install, Action::Wait),
        }
    }
}

fn scan(
    plan: Plan,
    index: Option<&SignedIndex>,
    run: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<Vec<Package>> {
    let json = run(&["outdated", "--json", plan.flag()])?;
    parse_report(&json, index, &crate::policy::rules()?)
}

fn parse_report(
    json: &[u8],
    index: Option<&SignedIndex>,
    rules: &[crate::policy::Rule],
) -> Result<Vec<Package>> {
    let mut report: Report = serde_json::from_slice(json).map_err(tr::report_error)?;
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

    for p in &mut report.formulae {
        p.pinned |= rules.iter().any(|rule| rule.matches(p));
    }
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
        return Err(tr::invalid_name().into());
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
            return Err(tr::ambiguous().into());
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
    if (plan.is_running)(&crate::policy::names(p, dynamic)) {
        return Err(tr::running_app().into());
    }
    stage(Stage::Installing);
    match (fixed, discovered) {
        (Some(item), _) => managed::install(item, path),
        (_, Some(data)) => managed::discovered(&p.name, path, &data.bytes),
        _ => unreachable!(),
    }
    .map_err(|e| e.to_string())
}

fn cycle_with_index(
    attempts: &mut Vec<(Entry, bool)>,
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
    let mut before = scan(plan, data.as_ref(), &mut run)?;
    if plan.security {
        crate::security::prioritize(&mut before, plan.trigger != Trigger::Verify);
    }
    let available = before.iter().any(Package::eligible);
    let action = plan.action(idle);
    if action != Action::Install || !available {
        return Ok(Summary {
            updated: vec![],
            remaining: before,
            failed: false,
            needs_admin: false,
            deferred: match action {
                Action::Wait(reason) if available => Some(reason),
                _ => None,
            },
            installer_errors: Vec::new(),
        });
    }
    // A partial upgrade can succeed for some packages. Always check the result again.
    let mut installer_errors = Vec::new();
    let dynamic = data
        .as_ref()
        .filter(|_| managed::active() && managed::supports_catalog());
    let mut waiting = std::collections::HashMap::new();
    send(Event::Queue(before.clone()));
    for (index, p) in before.iter().enumerate().filter(|(_, p)| p.eligible()) {
        let names = crate::policy::names(p, data.as_ref());
        if (plan.is_running)(&names) {
            waiting.insert(p.name.clone(), names);
            send(Event::Step(index, Stage::Running));
            continue;
        }
        let start = Instant::now();
        let backup = if plan.security && p.cask {
            crate::rollback::cask(&p.name, data.as_ref())
        } else {
            None
        };
        if backup.is_some() && (plan.is_running)(&names) {
            waiting.insert(p.name.clone(), names);
            send(Event::Step(index, Stage::Running));
            continue;
        }
        let result = upgrade_one(plan, p, dynamic, &mut run, |stage| {
            send(Event::Step(index, stage))
        });
        if let Err(e) = result {
            if e == tr::running_app() {
                waiting.insert(p.name.clone(), names);
                send(Event::Step(index, Stage::Running));
                continue;
            }
            attempts.push((
                Entry::new(Kind::Update, &p.name, &p.versions(), start, false),
                p.cask,
            ));
            installer_errors.push(format!("{} — {}", p.name, e));
            send(Event::Step(index, Stage::Failed));
        } else {
            crate::rollback::finish(backup);
            let mut entry = Entry::new(Kind::Update, &p.name, &p.versions(), start, true);
            entry.status = Status::Unverified;
            attempts.push((entry, p.cask));
            send(Event::Step(index, Stage::Processed));
        }
    }
    let failed = !installer_errors.is_empty();
    send(Event::Verifying);
    let mut remaining = scan(plan, data.as_ref(), &mut run)?;
    if plan.security {
        crate::security::prioritize(&mut remaining, false);
    }
    for item in remaining.iter_mut().filter(|p| p.cask) {
        if let Some(names) = waiting.get(&item.name) {
            item.waiting_for = names.clone();
        }
    }
    let running = remaining.iter().any(|p| !p.waiting_for.is_empty());
    for (entry, cask) in attempts.iter_mut() {
        if entry.status == Status::Unverified {
            entry.status = if remaining
                .iter()
                .any(|r| r.name == entry.name && r.cask == *cask)
            {
                Status::Failed
            } else {
                Status::Success
            };
        }
    }
    let updated = before
        .into_iter()
        .filter(|p| {
            p.eligible()
                && !(p.cask && waiting.contains_key(&p.name))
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
        deferred: (running && !failed).then_some(Wait::Running),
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
        .ok_or(tr::missing_brew())?;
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

pub fn check(
    trigger: Trigger,
    prefs: Preferences,
    send: impl FnMut(Event),
    retryable: &mut bool,
) -> Result<Summary> {
    let path = if trigger == Trigger::Verify {
        log_path().with_file_name("Brewbit-verify.log")
    } else {
        log_path()
    };
    let io_error = |e: std::io::Error| e.to_string();
    fs::create_dir_all(path.parent().unwrap()).map_err(io_error)?;
    let mut log = File::create(path).map_err(io_error)?;
    let mut needs_admin = false;
    let mut failures = Vec::new();
    let mut attempts = Vec::new();
    let start = Instant::now();
    let mut result = cycle_with_index(
        &mut attempts,
        || SignedIndex::load().ok(),
        send,
        Plan {
            trigger,
            prefs,
            security: true,
            is_running: crate::policy::running,
        },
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
                failures.push(crate::policy::transient(&output.stderr));
                return Err(tr::brew_error(args[0]));
            }
            Ok(output.stdout)
        },
    );
    if trigger != Trigger::Verify {
        let mut entries: Vec<_> = attempts.into_iter().map(|(entry, _)| entry).collect();
        if result.is_err() {
            let mut check = Entry::new(Kind::Check, "", "", start, false);
            check.millis = check
                .millis
                .saturating_sub(entries.iter().map(|e| e.millis).sum());
            entries.push(check);
        }
        activity::record(entries);
    }
    if let Ok(summary) = &result {
        for error in &summary.installer_errors {
            writeln!(log, "Installer: {error}").map_err(io_error)?;
        }
    }
    *retryable = !needs_admin
        && !failures.is_empty()
        && failures.iter().all(|v| *v)
        && match &result {
            Err(_) => true,
            Ok(s) => s.installer_errors.len() == failures.len(),
        };
    let status = match &mut result {
        Ok(summary) if needs_admin && summary.remaining.iter().any(Package::eligible) => {
            summary.needs_admin = true;
            "Administrator authentication required"
        }
        Ok(summary) if summary.deferred.is_some() => "Waiting for installation conditions",
        Ok(summary) if summary.failed => "Upgrade failed",
        Ok(_) => "Scan complete",
        Err(_) => "Scan failed",
    };
    writeln!(log, "{status}").map_err(io_error)?;
    result
}

pub fn terminal() -> Result<()> {
    use std::process::Stdio;
    let plan = Plan {
        security: true,
        is_running: crate::policy::running,
        trigger: Trigger::Manual,
        prefs: Preferences::load(),
    };
    let index = SignedIndex::load().ok();
    let mut packages = scan(plan, index.as_ref(), &mut |args| {
        let out = command()?
            .args(args)
            .stderr(Stdio::inherit())
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(tr::brew_error(args[0]));
        }
        Ok(out.stdout)
    })?;
    crate::security::prioritize(&mut packages, true);
    let mut failed = false;
    for p in packages.iter().filter(|p| p.eligible()) {
        if p.name.starts_with('-') || p.name.is_empty() {
            return Err(tr::invalid_name().into());
        }
        if (plan.is_running)(&crate::policy::names(p, index.as_ref())) {
            println!("{} · {}", p.name, tr::running_app());
            continue;
        }
        let mut cmd = command()?;
        cmd.stdin(Stdio::inherit()).arg("upgrade");
        if p.cask {
            cmd.args(["--cask", plan.flag()]);
        } else {
            cmd.arg("--formula");
        }
        failed |= !cmd
            .arg(&p.name)
            .status()
            .map_err(|e| e.to_string())?
            .success();
    }
    if failed {
        Err(tr::terminal_failed().into())
    } else {
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn cycle(
        plan: Plan,
        idle: impl FnOnce() -> bool,
        run: impl FnMut(&[&str]) -> Result<Vec<u8>>,
    ) -> Result<Summary> {
        cycle_with_index(&mut vec![], || None, |_| {}, plan, idle, run)
    }
    fn scheduled() -> Plan {
        Plan {
            security: false,
            is_running: |_| false,
            trigger: Trigger::Scheduled,
            prefs: Preferences {
                hours: 6,
                start: 1,
                end: 6,
                presentation: false,
                ac_only: false,
                night_only: false,
                automatic: true,
                idle_only: true,
                include_self_updating: true,
                open_terminal: false,
            },
        }
    }

    #[test]
    fn installation_conditions_combine_and_manual_bypasses_them() {
        let mut plan = scheduled();
        plan.prefs.night_only = true;
        plan.prefs.ac_only = true;
        let check = |night, ac, idle| conditions(plan.prefs, || night, || ac, || idle);
        assert_eq!(check(false, true, true), Some(Wait::Night(1, 6)));
        assert_eq!(check(true, false, true), Some(Wait::Power));
        assert_eq!(check(true, true, false), Some(Wait::Idle));
        assert_eq!(check(true, true, true), None);
        plan.trigger = Trigger::Manual;
        assert_eq!(plan.action(|| false), Action::Install);
    }
    #[test]
    fn running_apps_wait_for_a_fresh_scan() {
        let mut plan = scheduled();
        plan.is_running = |names| names.iter().any(|name| name == "demo");
        let s = cycle(
            plan,
            || true,
            |args| {
                assert_ne!(args[0], "upgrade");
                Ok(OLD.into())
            },
        )
        .unwrap();
        assert_eq!(s.deferred, Some(Wait::Running));
        assert!(!s.remaining[0].waiting_for.is_empty());
        assert!(s.updated.is_empty());
        let next = cycle(
            scheduled(),
            || true,
            |args| {
                assert_ne!(args[0], "upgrade");
                Ok(EMPTY.into())
            },
        )
        .unwrap();
        assert!(next.remaining.is_empty());
        assert!(next.deferred.is_none());
    }
    #[test]
    fn presentation_blocks_automatic_installation() {
        let mut plan = scheduled();
        plan.prefs.presentation = true;
        assert_eq!(plan.action(|| true), Action::Wait(Wait::Presentation));
    }
    #[test]
    fn rule_scope_in_shared_terminal_and_background_scan() {
        let app = parse_report(OLD.as_bytes(), None, &[]).unwrap().remove(0);
        let rule = crate::policy::Rule::new(&app, true);
        let report = |data: &str| {
            parse_report(data.as_bytes(), None, std::slice::from_ref(&rule))
                .unwrap()
                .remove(0)
        };
        assert!(!report(OLD).eligible());
        assert!(report(r#"{"casks":[],"formulae":[{"name":"demo","installed_versions":["1"],"current_version":"2"}]}"#).eligible());
        assert!(report(&OLD.replace("2", "3")).eligible());
        assert!(!report(&OLD.replace("2", "3").replace("false", "true")).eligible());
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
        assert_eq!(summary.deferred, Some(Wait::Idle));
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
        assert_eq!(plan.action(|| false), Action::Wait(Wait::Idle));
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
    fn history_excludes_deferred_updates() {
        let mut attempts = vec![];
        let mut plan = scheduled();
        plan.is_running = |_| true;
        cycle_with_index(
            &mut attempts,
            || None,
            |_| {},
            plan,
            || true,
            |args| match args[0] {
                "outdated" => Ok(OLD.into()),
                "update" => Ok(vec![]),
                _ => panic!("unexpected install"),
            },
        )
        .unwrap();
        assert!(attempts.is_empty());
    }

    #[test]
    fn history_requires_a_successful_followup_scan() {
        for failed_scan in [true, false] {
            let mut attempts = vec![];
            let mut scans = 0;
            let result = cycle_with_index(
                &mut attempts,
                || None,
                |_| {},
                scheduled(),
                || true,
                |args| {
                    if args[0] != "outdated" {
                        return Ok(vec![]);
                    }
                    scans += 1;
                    if scans == 2 && failed_scan {
                        return Err("offline".into());
                    }
                    Ok(OLD.into())
                },
            );
            assert_eq!(result.is_err(), failed_scan);
            assert_eq!(attempts.len(), 1);
            assert_eq!(
                attempts[0].0.status,
                if failed_scan {
                    Status::Unverified
                } else {
                    Status::Failed
                }
            );
        }
    }

    #[test]
    fn progress_reports_partial_failures_in_order() {
        let mut events = vec![];
        let mixed = r#"{"formulae":[{"name":"foo","installed_versions":["1"],"current_version":"2"}],"casks":[{"name":"demo","installed_versions":["1"],"current_version":"2"}]}"#;
        let mut scans = 0;
        let mut attempts = vec![];
        let summary = cycle_with_index(
            &mut attempts,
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
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0].0.status, Status::Success);
        assert_eq!(attempts[1].0.status, Status::Failed);
        assert_eq!(attempts[0].0.version, "1  →  2");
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
