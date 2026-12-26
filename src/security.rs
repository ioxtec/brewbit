//! Homebrew advisory data is a scheduling hint, never permission to install.
pub mod privacy;
use crate::process::wait;
use crate::{
    brew::{self, Package},
    i18n as tr,
};
use objc2_foundation::{NSUserDefaults, ns_string};
use serde::Deserialize;
use std::{
    collections::HashMap,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Deserialize, Debug)]
struct Advisory {
    id: String,
    severity: String,
    fixed_versions: Vec<String>,
}

impl Advisory {
    fn rank(&self) -> u8 {
        match self.severity.as_str() {
            "CRITICAL" => 5,
            "HIGH" => 4,
            "MEDIUM" => 3,
            "LOW" => 2,
            _ => 1,
        }
    }
}

#[derive(Deserialize, Debug)]
struct Finding {
    formula: String,
    version: Option<String>,
    vulnerabilities: Vec<Advisory>,
}

#[derive(Deserialize, Debug)]
struct Scan {
    findings: Vec<Finding>,
    checked: usize,
    complete: bool,
    outdated_without_sbom: Vec<String>,
}

impl Scan {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let mut scan: Self = serde_json::from_slice(bytes).ok()?;
        scan.findings.retain(|f| {
            !f.vulnerabilities.is_empty()
                && f.version.is_some()
                && !scan.outdated_without_sbom.contains(&f.formula)
        });
        scan.findings
            .sort_by_key(|f| std::cmp::Reverse(f.vulnerabilities.iter().map(Advisory::rank).max()));
        Some(scan)
    }

    fn prioritize(&self, packages: &mut [Package]) {
        // Homebrew appends a numeric packaging revision to upstream versions.
        let matches = |installed: &str, upstream: &str| {
            installed == upstream
                || installed.rsplit_once('_').is_some_and(|(v, r)| {
                    v == upstream && !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit())
                })
        };
        for p in packages.iter_mut().filter(|p| !p.is_app()) {
            let Some(f) = self.findings.iter().find(|f| {
                f.formula == p.name
                    && f.version.as_ref().is_some_and(|version| {
                        p.installed_versions.iter().any(|v| matches(v, version))
                    })
            }) else {
                continue;
            };
            p.security = f
                .vulnerabilities
                .iter()
                .map(|v| {
                    let exact = v
                        .fixed_versions
                        .iter()
                        .any(|fix| matches(&p.current_version, fix));
                    v.rank() + if exact { 10 } else { 0 }
                })
                .max()
                .unwrap_or_default();
        }
        packages.sort_by_key(|p| std::cmp::Reverse(p.security));
    }
}

// Homebrew exits with status 1 when it reports open vulnerabilities. Require its
// structured report and bound the wait so a network outage cannot block upgrades.
fn scan() -> Option<Scan> {
    let output = tempfile::tempfile().ok()?;
    let child = brew::command()
        .ok()?
        .args(["vulns", "--json"])
        .env("HOMEBREW_NO_ANALYTICS", "1")
        .stderr(Stdio::null())
        .stdout(output.try_clone().ok()?)
        .spawn()
        .ok()?;
    if !matches!(wait(child, 60)?.code(), Some(0 | 1)) {
        return None;
    }
    use std::io::Seek;
    let mut output = output;
    output.rewind().ok()?;
    let mut data = Vec::new();
    output.take(16 * 1024 * 1024).read_to_end(&mut data).ok()?;
    Scan::parse(&data)
}

static LAST: Mutex<Option<(Instant, Scan)>> = Mutex::new(None);

pub fn automatic() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("AutomaticOSV"))
}
pub fn configure(enabled: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(enabled, ns_string!("AutomaticOSV"));
}

pub fn prioritize(packages: &mut [Package], refresh: bool) {
    if !packages.iter().any(|p| !p.is_app()) {
        return;
    }
    if let Ok(cache) = LAST.lock()
        && let Some((at, scan)) = cache.as_ref()
        && at.elapsed() < Duration::from_secs(6 * 3600)
    {
        scan.prioritize(packages);
        return;
    }
    if refresh
        && automatic()
        && let Some(scan) = scan()
    {
        scan.prioritize(packages);
        if let Ok(mut cache) = LAST.lock() {
            *cache = Some((Instant::now(), scan));
        }
    }
}

#[derive(Deserialize)]
struct Inventory {
    formulae: Vec<Item>,
    casks: Vec<Item>,
}
#[derive(Deserialize)]
struct Item {
    #[serde(flatten)]
    identity: Identity,
    deprecated: bool,
    disabled: bool,
    deprecation_reason: Option<String>,
    disable_reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Identity {
    Cask { token: String },
    Formula { name: String },
}

impl Item {
    fn name(&self) -> &str {
        match &self.identity {
            Identity::Cask { token } => token,
            Identity::Formula { name } => name,
        }
    }
    fn issue(&self) -> Option<String> {
        let state = if self.disabled {
            tr::sec_disabled()
        } else if self.deprecated {
            tr::sec_deprecated()
        } else {
            return None;
        };
        let reason = self
            .disable_reason
            .as_deref()
            .or(self.deprecation_reason.as_deref())
            .unwrap_or_default();
        let label = match reason.trim_start_matches(':') {
            "unmaintained" | "discontinued" | "abandoned" => tr::sec_abandoned(),
            "fails_gatekeeper_check" => tr::sec_gatekeeper(),
            _ => reason,
        };
        Some(if label.is_empty() {
            state.into()
        } else {
            format!("{state} · {label}")
        })
    }
}

pub struct Report {
    pub coverage: Vec<String>,
    pub completed: bool,
    pub rows: Vec<String>,
}

fn app_paths() -> HashMap<String, Vec<PathBuf>> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::home_dir() {
        roots.push(home.join("Applications"));
    }
    crate::catalog::local_apps(&roots)
}

fn signature_issue(message: &str) -> &'static str {
    if message.contains("resource fork, Finder information") {
        tr::sec_metadata()
    } else if message.contains("a sealed resource is missing or invalid") {
        tr::sec_resource()
    } else {
        tr::sec_signature()
    }
}

fn signature(path: &std::path::Path) -> Option<Result<(), &'static str>> {
    use std::io::Seek;
    let mut diagnostic = tempfile::tempfile().ok()?;
    let child = Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict", "--deep"])
        .arg(path)
        .stdout(Stdio::null())
        .stderr(diagnostic.try_clone().ok()?)
        .spawn()
        .ok()?;
    match wait(child, 30)?.code()? {
        0 => Some(Ok(())),
        1 => {
            diagnostic.rewind().ok()?;
            let mut data = Vec::new();
            diagnostic.take(4096).read_to_end(&mut data).ok()?;
            Some(Err(signature_issue(&String::from_utf8_lossy(&data))))
        }
        _ => None,
    }
}

fn signatures(report: &mut Report, mut progress: impl FnMut(String)) {
    if signature(std::path::Path::new("/usr/bin/true")) != Some(Ok(())) {
        report.coverage.push(tr::sec_no_trust().into());
        report.completed = false;
        return;
    }
    let mut paths: Vec<_> = app_paths().into_values().flatten().collect();
    paths.sort();
    let mut checked = 0;
    for (i, path) in paths.iter().enumerate() {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        progress(format!("{}/{} · {name}", i + 1, paths.len()));
        let Some(stamp) = crate::cleanup::FileStamp::read(path) else {
            continue;
        };
        let Some(valid) = signature(path) else {
            continue;
        };

        let warning = if let Err(issue) = valid {
            Some(issue.to_owned())
        } else if let Some(info) = crate::sources::metadata(path)
            && let Some(id) = info.get("CFBundleIdentifier").and_then(|v| v.as_string())
        {
            let mut identity = privacy::identity_for(path, id);
            if !stamp.unchanged() {
                continue;
            }
            privacy::record(&mut identity, id);
            if identity.team.is_none() {
                Some(tr::no_publisher().into())
            } else {
                identity.warning
            }
        } else {
            Some(tr::no_publisher().into())
        };
        if !stamp.unchanged() {
            continue;
        }
        checked += 1;
        if let Some(issue) = warning {
            report.rows.push(format!("{name} · {issue}"));
        }
    }
    report
        .coverage
        .push(tr::sec_signatures(checked, paths.len()));
    if checked < paths.len() || checked == 0 {
        report.completed = false;
    }
}

pub fn audit(online: bool, progress: impl FnMut(String)) -> Report {
    let mut report = Report {
        coverage: vec![],
        completed: false,
        rows: vec![],
    };
    if online {
        if let Some(scan) = scan() {
            report.completed =
                scan.checked > 0 && scan.complete && scan.outdated_without_sbom.is_empty();
            report.coverage.push(tr::sec_checked(scan.checked));
            if !scan.complete || !scan.outdated_without_sbom.is_empty() {
                report.coverage.push(tr::sec_partial().into());
            }
            for finding in &scan.findings {
                for v in &finding.vulnerabilities {
                    let fix = if v.fixed_versions.is_empty() {
                        String::new()
                    } else {
                        format!(" · {} {}", tr::sec_fixed(), v.fixed_versions.join(", "))
                    };
                    report.rows.push(format!(
                        "{} {} · {} · {}{}",
                        finding.formula,
                        finding.version.as_deref().unwrap_or_default(),
                        v.severity,
                        v.id,
                        fix
                    ));
                }
            }
            if let Ok(mut cache) = LAST.lock() {
                *cache = Some((Instant::now(), scan));
            }
        } else {
            report.coverage.push(tr::sec_unavailable().into());
        }
    } else {
        report.coverage.push(tr::sec_offline().into());
    }
    let inventory = crate::cleanup::brew_output(&["info", "--installed", "--json=v2"])
        .ok()
        .and_then(|raw| serde_json::from_str::<Inventory>(&raw).ok());
    if let Some(inv) = inventory {
        report.completed = !online || report.completed;
        report
            .coverage
            .push(tr::sec_support(inv.formulae.len() + inv.casks.len()));
        for item in inv.formulae.iter().chain(&inv.casks) {
            if let Some(issue) = item.issue() {
                report.rows.push(format!("{} · {issue}", item.name()));
            }
        }
    } else {
        report.completed = false;
        report.coverage.push(tr::sec_no_inventory().into());
    }
    privacy::protections(&mut report);
    signatures(&mut report, progress);
    report.rows.sort();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn package(name: &str, cask: bool, pinned: bool) -> Package {
        serde_json::from_value(json!({"name":name,"installed_versions":["1"],"current_version":"2","cask":cask,"pinned":pinned})).unwrap()
    }

    fn sample() -> Scan {
        let finding = |name: &str, version: &str, severity: &str, fix: &str| {
            json!({
                "formula":name,"version":version,"vulnerabilities":[{"id":"TEST-1","severity":severity,"fixed_versions":[fix]}]
            })
        };
        let data = json!({"checked":7,"complete":false,"outdated_without_sbom":["unknown"],
            "findings":[finding("unknown","1","HIGH","2"),finding("stale","0","HIGH","2"),
                finding("pinned","1","HIGH","2"),finding("urgent","1","CRITICAL","2"),
                finding("open","1","CRITICAL","3"),
                {"formula":"patched","version":"1","vulnerabilities":[],"patched":[{"id":"TEST-2"}]}]});
        Scan::parse(&serde_json::to_vec(&data).unwrap()).unwrap()
    }

    #[test]
    fn exact_fixes_first_without_overriding_pins_or_confusing_casks() {
        let mut packages = vec![
            package("normal", false, false),
            package("open", false, false),
            package("pinned", false, true),
            package("urgent", true, false),
            package("urgent", false, false),
            package("stale", false, false),
            package("unknown", false, false),
            package("patched", false, false),
        ];
        packages[3].current_version = "2_1".into();
        packages[4].installed_versions = vec!["1_3".into()];
        packages[4].current_version = "2_1".into();
        sample().prioritize(&mut packages);
        assert_eq!(
            packages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            [
                "urgent", "pinned", "open", "normal", "urgent", "stale", "unknown", "patched"
            ]
        );
        assert!(!packages[0].is_app());
        assert!(!packages[1].eligible());
        assert!(packages[3..].iter().all(|p| p.security == 0));
    }

    #[test]
    fn distinguishes_signature_diagnostics() {
        assert_eq!(
            signature_issue(
                "App: resource fork, Finder information, or similar detritus not allowed"
            ),
            tr::sec_metadata()
        );
        assert_eq!(
            signature_issue("App: a sealed resource is missing or invalid"),
            tr::sec_resource()
        );
        assert_eq!(signature_issue("unexpected"), tr::sec_signature());
    }

    #[test]
    fn incomplete_data_is_not_a_clean_report() {
        assert!(Scan::parse(b"{}").is_none());
        assert!(Scan::parse(b"unsupported command").is_none());
        let scan = sample();
        assert!(!scan.complete);
        assert!(
            !scan
                .findings
                .iter()
                .any(|f| f.formula == "unknown" || f.formula == "patched")
        );
    }

    #[test]
    fn cask_name_is_an_array_and_token_identifies_it() {
        let inventory:Inventory=serde_json::from_value(json!({
            "formulae":[{"name":"foo","disabled":false,"deprecated":false}],
            "casks":[{"token":"bar","name":["Bar"],"disabled":true,"deprecated":false,"disable_reason":"discontinued"}]
        })).unwrap();
        assert!(inventory.formulae[0].issue().is_none());
        assert_eq!(inventory.casks[0].name(), "bar");
        assert!(
            inventory.casks[0]
                .issue()
                .unwrap()
                .contains(tr::sec_abandoned())
        );
    }

    #[test]
    #[ignore = "requires local Homebrew metadata and installed macOS applications"]
    fn local_audit_without_osv() {
        let mut scanned = 0;
        let report = audit(false, |_| scanned += 1);
        assert!(scanned > 0);
        let mut totals = std::collections::BTreeMap::new();
        for row in &report.rows {
            let kind = if row.contains(tr::no_publisher()) {
                "publisher unknown"
            } else if row.contains(tr::team_changed()) {
                "team changed"
            } else if row.contains(tr::sec_deprecated()) || row.contains(tr::sec_disabled()) {
                "Homebrew support"
            } else if row.contains(tr::guard_off()) {
                "system protection"
            } else {
                "signature diagnostics"
            };
            *totals.entry(kind).or_insert(0) += 1;
        }
        println!("{scanned} candidates · {totals:?}");
        println!(
            "{} checks · {} warnings",
            report.coverage.len(),
            report.rows.len()
        );
        assert_eq!(report.coverage[0], tr::sec_offline());
        assert!(report.coverage.iter().any(|s| s.starts_with("FileVault")));
    }
}
