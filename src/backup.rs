//! Optional file-based exchange. Never execute commands from synced files.
use crate::{
    activity,
    cleanup::{Result, brew_output},
    i18n as tr,
    settings::{HOURS, Preferences},
};
use objc2_foundation::{NSUserDefaults, ns_string};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const LIMIT: u64 = 1024 * 1024;
pub fn enabled() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("CloudSync"))
}
pub fn enable(on: bool) {
    let d = NSUserDefaults::standardUserDefaults();
    d.setBool_forKey(on, ns_string!("CloudSync"));
    d.setBool_forKey(false, ns_string!("CloudDirty"));
}
pub fn mark_changed(next: Preferences) {
    if enabled() && Schedule::from(next) != Schedule::from(Preferences::load()) {
        NSUserDefaults::standardUserDefaults().setBool_forKey(true, ns_string!("CloudDirty"));
    }
}
fn directory(cloud: bool) -> Result<PathBuf> {
    let home = std::env::home_dir().ok_or(tr::cloud_missing())?;
    let base = if cloud {
        let drive = home.join("Library/Mobile Documents/com~apple~CloudDocs");
        if !drive.is_dir() {
            return Err(tr::cloud_missing().into());
        }
        drive
    } else {
        home.join("Library/Application Support")
    };
    let path = base.join("Brewbit");
    if path.is_symlink() {
        return Err(tr::cloud_missing().into());
    }
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(path)
}
pub fn profile(index: usize) -> Result<PathBuf> {
    let file = ["Work.Brewfile", "Home.Brewfile", "Developer.Brewfile"]
        .get(index)
        .ok_or(tr::empty_list())?;
    let p = directory(enabled())?.join(file);
    if p.is_symlink() || (p.exists() && !p.is_file()) {
        return Err(tr::empty_list().into());
    }
    Ok(p)
}
fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    if path.is_symlink() || !path.is_file() {
        return Err(tr::cloud_missing().into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err(tr::file_limit().into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}
fn write(path: &Path, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err(tr::file_limit().into());
    }
    let mut f =
        tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(|e| e.to_string())?;
    f.write_all(&bytes).map_err(|e| e.to_string())?;
    f.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

// Keep presentation mode and Terminal authorization prompts device-local.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
struct Schedule {
    hours: usize,
    start: usize,
    end: usize,
    automatic: bool,
    ac_only: bool,
    night_only: bool,
    idle_only: bool,
    include_self_updating: bool,
}
impl Schedule {
    fn from(p: Preferences) -> Self {
        Self {
            hours: p.hours,
            start: p.start,
            end: p.end,
            automatic: p.automatic,
            ac_only: p.ac_only,
            night_only: p.night_only,
            idle_only: p.idle_only,
            include_self_updating: p.include_self_updating,
        }
    }
    fn apply(self, local: Preferences) -> Result<Preferences> {
        if !HOURS.contains(&self.hours) || self.start > 23 || self.end > 23 {
            return Err(tr::bad_schedule().into());
        }
        Ok(Preferences {
            hours: self.hours,
            start: self.start,
            end: self.end,
            automatic: self.automatic,
            ac_only: self.ac_only,
            night_only: self.night_only,
            idle_only: self.idle_only,
            include_self_updating: self.include_self_updating,
            ..local
        })
    }
}
fn schedule(path: &Path, local: Preferences, dirty: bool) -> Result<Preferences> {
    if path.is_symlink() {
        return Err(tr::bad_schedule().into());
    }
    if dirty || !path.try_exists().map_err(|e| e.to_string())? {
        write(path, &Schedule::from(local))?;
        return Ok(local);
    }
    read::<Schedule>(path)?.apply(local)
}
#[derive(Serialize, Deserialize)]
struct Snapshot {
    name: String,
    at: u64,
    apps: BTreeSet<String>,
    history: Vec<activity::Entry>,
}
fn snapshot() -> Result<Snapshot> {
    let mut apps = BTreeSet::new();
    for (flag, label) in [("--formula", "brew"), ("--cask", "cask")] {
        for line in brew_output(&["list", flag, "--versions"])?.lines() {
            apps.insert(format!("{label} · {line}"));
        }
    }
    let home = std::env::home_dir().ok_or(tr::cloud_missing())?;
    for folder in [PathBuf::from("/Applications"), home.join("Applications")] {
        if !folder.exists() {
            continue;
        }
        for file in fs::read_dir(folder).map_err(|e| e.to_string())? {
            let path = file.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|s| s == "app") && path.is_dir() {
                let label = crate::catalog::standalone(path.clone())
                    .map(|app| format!("{} {}", app.name, app.version))
                    .unwrap_or_else(|| path.file_stem().unwrap().to_string_lossy().into_owned());
                apps.insert(format!("App · {label}"));
            }
        }
    }
    let mut history = activity::load().map_err(|e| e.to_string())?;
    history.retain(|e| {
        matches!(
            e.kind,
            activity::Kind::Install | activity::Kind::Update | activity::Kind::Remove
        )
    });
    history.sort_by_key(|e| std::cmp::Reverse(e.at));
    history.truncate(100);
    let name = std::process::Command::new("/usr/sbin/scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or("Mac".into());
    Ok(Snapshot {
        name,
        at: std::time::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_secs(),
        apps,
        history,
    })
}
fn device() -> Result<String> {
    let d = NSUserDefaults::standardUserDefaults();
    let key = ns_string!("CloudDevice");
    if let Some(s) = d.stringForKey(key) {
        let id = s.to_string();
        if id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            return Ok(id);
        }
    }
    let out = std::process::Command::new("/usr/bin/uuidgen")
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(tr::cloud_missing().into());
    }
    let id = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    // SAFETY: NSString is a property-list value accepted by NSUserDefaults.
    unsafe { d.setObject_forKey(Some(&objc2_foundation::NSString::from_str(&id)), key) };
    Ok(id)
}
pub fn failed() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("CloudFailed"))
}

pub fn sync() -> Result<PathBuf> {
    let result = exchange();
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(result.is_err(), ns_string!("CloudFailed"));
    result
}

fn exchange() -> Result<PathBuf> {
    let dir = directory(true)?;
    let path = dir.join(format!("Mac-{}.json", device()?));
    let current = snapshot()?;
    let local = Preferences::load();
    let d = NSUserDefaults::standardUserDefaults();
    let dirty = ns_string!("CloudDirty");
    let prefs = schedule(&dir.join("Schedule-v1.json"), local, d.boolForKey(dirty))?;
    write(&path, &current)?;
    if prefs != local {
        prefs.save()
    }
    d.setBool_forKey(false, dirty);

    Ok(path)
}
pub fn scheduled() {
    if let Err(error) = sync() {
        eprintln!("Brewbit sync: {error}")
    }
}
pub struct Comparison {
    pub title: String,
    pub rows: Vec<String>,
}
fn differences(a: &Snapshot, b: &Snapshot, rows: &mut Vec<String>) {
    rows.push(format!(
        "{} · {}",
        a.name,
        crate::progress::date(Some(a.at.to_string().into()))
    ));
    for app in a.apps.difference(&b.apps) {
        rows.push(format!("+ {app}"))
    }
    rows.push(format!("{} · {}", tr::activity_title(), a.name));
    let fmt = objc2_foundation::NSDateFormatter::new();
    fmt.setDateFormat(Some(ns_string!("dd.MM · HH:mm")));
    for e in a.history.iter().take(100) {
        let status = match e.status {
            activity::Status::Success => "✓",
            activity::Status::Failed => "✕",
            activity::Status::Unverified => "?",
        };
        rows.push(format!(
            "{} · {} {} · {} {}",
            fmt.stringFromDate(&objc2_foundation::NSDate::dateWithTimeIntervalSince1970(
                e.at as f64
            )),
            status,
            crate::activity_ui::action(e.kind),
            e.name,
            e.version
        ));
    }
}
pub fn compare() -> Result<Vec<Comparison>> {
    let path = sync()?;
    reports(&path)
}
fn reports(path: &Path) -> Result<Vec<Comparison>> {
    let local: Snapshot = read(path)?;
    let mut reports = vec![];
    for file in fs::read_dir(path.parent().unwrap()).map_err(|e| e.to_string())? {
        let other = file.map_err(|e| e.to_string())?.path();
        if other == path
            || !other
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("Mac-") && s.ends_with(".json"))
        {
            continue;
        }
        if reports.len() >= 32 {
            return Err(tr::file_limit().into());
        }
        let peer: Snapshot = read(&other)?;
        let mut rows = vec![];
        differences(&local, &peer, &mut rows);
        differences(&peer, &local, &mut rows);
        reports.push(Comparison {
            title: format!("{} ↔ {}", local.name, peer.name),
            rows,
        });
    }
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn prefs() -> Preferences {
        Preferences {
            hours: 6,
            start: 1,
            end: 6,
            automatic: false,
            ac_only: true,
            night_only: true,
            idle_only: true,
            include_self_updating: true,
            open_terminal: false,
            presentation: false,
        }
    }
    #[test]
    fn schedule_exchange_keeps_local_controls() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs");
        let home = prefs();
        let work = Preferences {
            hours: 12,
            open_terminal: true,
            presentation: true,
            ..home
        };
        assert_eq!(schedule(&path, home, false).unwrap(), home);
        assert_eq!(
            schedule(&path, work, false).unwrap(),
            Preferences { hours: 6, ..work }
        );
        schedule(&path, work, true).unwrap();
        assert_eq!(
            schedule(&path, home, false).unwrap(),
            Preferences { hours: 12, ..home }
        );
    }
    #[test]
    fn reject_invalid_schedules_without_rewriting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs");
        for p in [
            Preferences {
                hours: 0,
                ..prefs()
            },
            Preferences { end: 24, ..prefs() },
        ] {
            write(&path, &Schedule::from(p)).unwrap();
            let old = fs::read(&path).unwrap();
            assert!(schedule(&path, prefs(), false).is_err());
            assert_eq!(fs::read(&path).unwrap(), old);
        }
    }
    #[test]
    fn refuse_links_and_oversize_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs");
        let link = dir.path().join("link");
        schedule(&path, prefs(), false).unwrap();
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(schedule(&link, prefs(), true).is_err());
        assert!(read::<Schedule>(&link).is_err());
        fs::write(&path, vec![0; LIMIT as usize + 1]).unwrap();
        assert!(read::<Schedule>(&path).is_err());
    }
    #[test]
    fn compare_two_macs_and_ignore_shared_versions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Mac-one.json");
        let mut s = Snapshot {
            name: "Home".into(),
            at: 1700000000,
            apps: BTreeSet::from(["Shared".into(), "Tool 1".into()]),
            history: vec![],
        };
        write(&path, &s).unwrap();
        assert!(reports(&path).unwrap().is_empty());
        s.name = "Work".into();
        s.apps.remove("Tool 1");
        s.apps.insert("Tool 2".into());
        s.history.push(activity::Entry::new(
            activity::Kind::Install,
            "Editor",
            "1",
            std::time::Instant::now(),
            true,
        ));
        write(&dir.path().join("Mac-two.json"), &s).unwrap();
        let r = reports(&path).unwrap();
        assert_eq!(r[0].title, "Home ↔ Work");
        let text = r[0].rows.join("\n");
        assert!(!text.contains("Shared"));
        assert!(text.find("+ Tool 1").unwrap() < text.find("+ Tool 2").unwrap());
        assert!(text.contains("Editor"));
    }
}
