//! Local snapshots of signed app bundles. Never execute a saved app to test it.
use crate::{
    catalog::SignedIndex,
    cleanup::{FileStamp, Result, disk_usage},
    i18n as tr,
    sources::{
        feeds,
        install::{compatible, swap, team},
        metadata,
    },
    uninstall,
};
use objc2_foundation::{NSString, NSUserDefaults, ns_string};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

const DAY: u64 = 86400;
pub const LIMITS: [u64; 3] = [1, 5, 10];
pub const DAYS: [u64; 3] = [7, 14, 30];
#[derive(Clone, Copy)]
pub struct Settings {
    pub enabled: bool,
    pub limit: usize,
    pub days: usize,
}
impl Settings {
    pub fn load() -> Self {
        let d = NSUserDefaults::standardUserDefaults();
        let index = |k: &NSString| match d.integerForKey(k) {
            1 => 0,
            3 => 2,
            _ => 1,
        };
        Self {
            enabled: d.boolForKey(ns_string!("RollbackEnabled")),
            limit: index(ns_string!("RollbackLimit")),
            days: index(ns_string!("RollbackDays")),
        }
    }
    pub fn save(self) {
        let d = NSUserDefaults::standardUserDefaults();
        d.setBool_forKey(self.enabled, ns_string!("RollbackEnabled"));
        d.setInteger_forKey((self.limit + 1) as isize, ns_string!("RollbackLimit"));
        d.setInteger_forKey((self.days + 1) as isize, ns_string!("RollbackDays"));
    }
    fn bytes(self) -> u64 {
        LIMITS[self.limit] * 1_000_000_000
    }
}
fn now() -> u64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_secs()
}
fn root() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join("Library/Application Support/Brewbit/Rollback.noindex"))
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
struct Identity {
    bundle: String,
    version: String,
}
fn identity(path: &Path) -> Option<Identity> {
    if path.is_symlink() || path.join("Contents/_MASReceipt").exists() {
        return None;
    }
    let info = metadata(path)?;
    let bundle = info.get("CFBundleIdentifier")?.as_string()?;
    let version = info.get("CFBundleShortVersionString")?.as_string()?;
    (uninstall::valid_id(bundle) && feeds::supported(version)).then(|| Identity {
        bundle: bundle.into(),
        version: version.into(),
    })
}
fn closed(bundle: &str) -> bool {
    objc2_app_kit::NSRunningApplication::runningApplicationsWithBundleIdentifier(
        &NSString::from_str(bundle),
    )
    .count()
        == 0
}
fn copy(from: &Path, to: &Path) -> Option<()> {
    let child = Command::new("/usr/bin/ditto")
        .arg(from)
        .arg(to)
        .spawn()
        .ok()?;
    crate::process::wait(child, 180)?.success().then_some(())
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Record {
    path: PathBuf,
    old: Identity,
    new: String,
    publisher: String,
    at: u64,
    cask: Option<String>,
}
impl Record {
    fn matches(&self, id: &Identity) -> bool {
        uninstall::in_applications(&self.path)
            && self.old.bundle == id.bundle
            && self.new == id.version
            && feeds::newer(&self.new, &self.old.version)
    }
}
pub struct Pending {
    temp: tempfile::TempDir,
    record: Record,
}
pub fn cask(token: &str, index: Option<&SignedIndex>) -> Option<Pending> {
    if !Settings::load().enabled {
        return None;
    }
    let entry = index?.index.casks.get(token)?;
    if !entry.available()
        || entry.artifact(":pkg").is_some()
        || entry.artifact(":installer").is_some()
    {
        return None;
    }
    capture(
        &Path::new("/Applications").join(entry.app()?),
        Some(token.into()),
    )
}
pub fn capture(path: &Path, cask: Option<String>) -> Option<Pending> {
    let config = Settings::load();
    if !config.enabled || !uninstall::in_applications(path) {
        return None;
    }
    let stamp = FileStamp::read(path)?;
    let old = identity(path)?;
    if !closed(&old.bundle) || disk_usage(path)? > config.bytes() {
        return None;
    }
    let publisher = team(path)?;
    let dir = root()?;
    let base = dir.parent()?;
    fs::create_dir_all(base).ok()?;
    FileStamp::read(base)?;
    fs::create_dir_all(&dir).ok()?;
    FileStamp::read(&dir)?;
    let temp = tempfile::Builder::new()
        .prefix("copy-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(dir)
        .ok()?;
    let app = temp.path().join("Previous.app");
    copy(path, &app)?;
    if !stamp.unchanged() || identity(&app)? != old || team(&app)? != publisher {
        return None;
    }
    Some(Pending {
        temp,
        record: Record {
            path: path.into(),
            old,
            new: String::new(),
            publisher,
            at: now(),
            cask,
        },
    })
}
pub fn finish(backup: Option<Pending>) {
    let Some(mut pending) = backup else { return };
    let r = &mut pending.record;
    let Some(new) = identity(&r.path) else { return };
    r.new = new.version.clone();
    if !r.matches(&new) || team(&r.path).as_ref() != Some(&r.publisher) {
        return;
    }
    let Ok(data) = serde_json::to_vec(r) else {
        return;
    };
    if fs::write(pending.temp.path().join("snapshot.json"), data).is_ok() {
        let _ = pending.temp.keep();
        prune();
    }
}

pub struct Item {
    dir: PathBuf,
    record: Record,
    bytes: u64,
    stamp: Option<FileStamp>,
    pub warning: bool,
}
impl Item {
    pub fn label(&self) -> String {
        let r = &self.record;
        format!(
            "{}{} · {} → {} · {}",
            if self.warning { "⚠ " } else { "" },
            r.path.file_stem().unwrap_or_default().to_string_lossy(),
            r.new,
            r.old.version,
            crate::cleanup::size(self.bytes)
        )
    }
    pub fn homebrew(&self) -> bool {
        self.record.cask.is_some()
    }
}
fn record(dir: &Path) -> Option<Record> {
    let file = dir.join("snapshot.json");
    if file.is_symlink() || !file.is_file() || file.metadata().ok()?.len() > 16384 {
        return None;
    }
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}
fn entries(root: &Path) -> Vec<Item> {
    if FileStamp::read(root).is_none() {
        return vec![];
    }
    let mut items: Vec<_> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let dir = f.path();
            if !f.file_name().to_str()?.starts_with("copy-") || !f.file_type().ok()?.is_dir() {
                return None;
            }
            let saved = dir.join("Previous.app");
            if saved.is_symlink() || !saved.is_dir() {
                return None;
            }
            let record = record(&dir)?;
            let bytes = disk_usage(&dir)?;
            Some(Item {
                dir,
                record,
                bytes,
                stamp: None,
                warning: false,
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.record.at));
    items
}
fn trim(items: Vec<Item>, now: u64, config: Settings) -> Vec<Item> {
    let mut left = config.bytes();
    items
        .into_iter()
        .filter(|item| {
            if now.saturating_sub(item.record.at) >= DAYS[config.days] * DAY || item.bytes > left {
                // Delete only our own files. Unknown siblings are never part of a snapshot.
                if FileStamp::read(&item.dir).is_some()
                    && record(&item.dir).as_ref() == Some(&item.record)
                {
                    let app = item.dir.join("Previous.app");
                    if !app.is_symlink() && fs::remove_dir_all(app).is_ok() {
                        let _ = fs::remove_file(item.dir.join("launch-failed"));
                        let _ = fs::remove_file(item.dir.join("snapshot.json"));
                        let _ = fs::remove_dir(&item.dir);
                    }
                }
                return false;
            }
            left -= item.bytes;
            true
        })
        .collect()
}
pub fn prune() {
    if let Some(dir) = root().filter(|p| p.is_dir()) {
        trim(entries(&dir), now(), Settings::load());
    }
}
pub fn list() -> Vec<Item> {
    let Some(dir) = root() else { return vec![] };
    let mut items = trim(entries(&dir), now(), Settings::load());
    items.retain_mut(|i| {
        let r = &i.record;
        if !uninstall::in_applications(&r.path)
            || !identity(&r.path).is_some_and(|id| r.matches(&id))
        {
            return false;
        }
        i.stamp = FileStamp::read(&r.path);
        i.warning = i.dir.join("launch-failed").is_file();
        i.stamp.is_some()
    });
    if !items.is_empty() {
        check_crashes(&mut items)
    }
    items.sort_by_key(|i| !i.warning);
    items
}

pub fn restore(item: Item) -> Result<String> {
    let r = &item.record;
    if !closed(&r.old.bundle) {
        return Err(tr::running_app().into());
    }
    let start = std::time::Instant::now();
    let result = restore_verified(&item);
    crate::activity::Entry::new(
        crate::activity::Kind::Install,
        &r.old.bundle,
        &format!("{} → {}", r.new, r.old.version),
        start,
        result.is_some(),
    )
    .save();
    result.ok_or(tr::rollback_denied())?;
    if !item.homebrew() {
        crate::policy::skip_restored(&r.old.bundle, &r.new);
    }
    Ok(tr::rollback_done().into())
}
fn restore_verified(item: &Item) -> Option<()> {
    let r = &item.record;
    let path = &r.path;
    let stamp = item.stamp.as_ref()?;
    if !stamp.unchanged()
        || !r.matches(&identity(path)?)
        || team(path)? != r.publisher
        || record(&item.dir)? != *r
    {
        return None;
    }
    let saved = item.dir.join("Previous.app");
    FileStamp::read(&saved)?;
    let stage = tempfile::Builder::new()
        .prefix(".brewbit-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(path.parent()?)
        .ok()?;
    let candidate = stage.path().join(path.file_name()?);
    copy(&saved, &candidate)?;
    if identity(&candidate)? != r.old
        || team(&candidate)? != r.publisher
        || metadata(&candidate)?.get("SUPublicEDKey") != metadata(path)?.get("SUPublicEDKey")
    {
        return None;
    }
    let os = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    let system = std::str::from_utf8(&os.stdout).ok()?.trim();
    if !os.status.success() || !feeds::supported(system) {
        return None;
    }
    compatible(&candidate, system)?;
    if !stamp.unchanged() || !closed(&r.old.bundle) || !r.matches(&identity(path)?) {
        return None;
    }
    exchange(stage, path, &candidate, || {
        identity(path).as_ref() == Some(&r.old)
            && identity(&candidate).is_some_and(|id| r.matches(&id))
    })
}

fn exchange(
    stage: tempfile::TempDir,
    path: &Path,
    candidate: &Path,
    verified: impl FnOnce() -> bool,
) -> Option<()> {
    swap(path, candidate)?;
    if !verified() {
        // If reversal fails, preserve both bundles for manual recovery.
        if swap(path, candidate).is_none() {
            let _ = stage.keep();
        }
        return None;
    }
    Some(())
}

// LaunchServices can reject a request before the app even starts.
pub fn rejected(path: PathBuf) {
    std::thread::spawn(move || {
        let Some(dir) = root() else { return };
        for item in entries(&dir) {
            if item.record.path == path
                && identity(&path).is_some_and(|id| item.record.matches(&id))
            {
                let _ = fs::File::create_new(item.dir.join("launch-failed"));
            }
        }
    });
}
fn crash_matches(header: &serde_json::Value, record: &Record, at: u64) -> bool {
    at >= record.at
        && header["bug_type"].as_str() == Some("309")
        && header["bundleID"].as_str() == Some(&record.old.bundle)
        && header["app_version"].as_str() == Some(&record.new)
}
fn check_crashes(items: &mut [Item]) {
    let Some(home) = std::env::home_dir() else {
        return;
    };
    let reports = home.join("Library/Logs/DiagnosticReports");
    for f in fs::read_dir(reports).into_iter().flatten().flatten() {
        let path = f.path();
        if path.extension().is_none_or(|s| s != "ips") || path.is_symlink() || !path.is_file() {
            continue;
        }
        let Some(at) = f
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|d| d.duration_since(UNIX_EPOCH).ok())
        else {
            continue;
        };
        if !items.iter().any(|i| at.as_secs() >= i.record.at) {
            continue;
        }
        let Ok(file) = fs::File::open(path) else {
            continue;
        };
        let mut buf = Vec::new();
        if file.take(8192).read_to_end(&mut buf).is_err() {
            continue;
        }
        let Ok(header) = serde_json::from_slice::<serde_json::Value>(
            buf.split(|b| *b == b'\n').next().unwrap_or_default(),
        ) else {
            continue;
        };
        for item in items.iter_mut() {
            item.warning |= crash_matches(&header, &item.record, at.as_secs())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example(at: u64) -> Record {
        Record {
            path: "/Applications/Example.app".into(),
            old: Identity {
                bundle: "org.example.Tool".into(),
                version: "1.0".into(),
            },
            new: "2.0".into(),
            publisher: "TEST".into(),
            at,
            cask: None,
        }
    }
    #[test]
    fn only_reverse_a_matching_upgrade() {
        let mut r = example(10);
        let mut id = Identity {
            bundle: r.old.bundle.clone(),
            version: "2.0".into(),
        };
        assert!(r.matches(&id));
        id.version = "3.0".into();
        assert!(!r.matches(&id));
        id.version = "2.0".into();
        id.bundle = "org.example.Other".into();
        assert!(!r.matches(&id));
        id.bundle = r.old.bundle.clone();
        r.path = "/tmp/Example.app".into();
        assert!(!r.matches(&id));
    }
    #[test]
    fn crash_must_match_app_release_and_time() {
        let r = example(123);
        let mut header =
            serde_json::json!({"bug_type":"309","bundleID":"org.example.Tool","app_version":"2.0"});
        assert!(crash_matches(&header, &r, 124));
        assert!(!crash_matches(&header, &r, 120));
        header["app_version"] = "1.0".into();
        assert!(!crash_matches(&header, &r, 124));
    }
    #[test]
    fn atomic_exchange_reverts_on_failed_verification() {
        for valid in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("Tool.app");
            let stage = tempfile::tempdir_in(dir.path()).unwrap();
            let saved = stage.path().join("Tool.app");
            for (p, s) in [(&path, "new"), (&saved, "old")] {
                fs::create_dir(p).unwrap();
                fs::write(p.join("version"), s).unwrap();
            }
            let result = exchange(stage, &path, &saved, || {
                assert_eq!(fs::read(path.join("version")).unwrap(), b"old");
                valid
            });
            assert_eq!(result.is_some(), valid);
            assert_eq!(
                fs::read(path.join("version")).unwrap(),
                if valid { b"old" } else { b"new" }
            );
        }
    }
    #[test]
    fn trim_by_age_and_size_only_in_recognized_snapshots() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let now = 20 * DAY;
        for (name, at) in [
            ("copy-a", now),
            ("copy-b", now - 1),
            ("copy-c", now - 7 * DAY),
        ] {
            let p = root.join(name);
            fs::create_dir_all(p.join("Previous.app")).unwrap();
            fs::write(
                p.join("snapshot.json"),
                serde_json::to_vec(&example(at)).unwrap(),
            )
            .unwrap();
        }
        fs::write(root.join("copy-b/other"), "unrelated").unwrap();
        std::os::unix::fs::symlink(root.join("copy-a"), root.join("copy-link")).unwrap();
        let mut items = entries(&root);
        assert_eq!(items.len(), 3);
        items[0].bytes = 999_999_999;
        items[1].bytes = 10;
        items[2].bytes = 1;
        let kept = trim(
            items,
            now,
            Settings {
                enabled: true,
                days: 0,
                limit: 0,
            },
        );
        assert_eq!(kept.len(), 1);
        assert!(root.join("copy-a/Previous.app").is_dir());
        assert!(root.join("copy-b/other").is_file());
        assert!(!root.join("copy-b/Previous.app").exists());
        assert!(!root.join("copy-c").exists());
        assert!(root.join("copy-link").is_symlink());
    }
    #[test]
    fn excludes_store_and_self() {
        let temp = tempfile::tempdir().unwrap();
        let app = temp.path().join("Tool.app");
        fs::create_dir_all(app.join("Contents")).unwrap();
        for (bundle, ok) in [("local.hoxim.brewbit", false), ("org.example.Tool", true)] {
            let mut info = plist::Dictionary::new();
            info.insert("CFBundleIdentifier".into(), bundle.into());
            info.insert("CFBundleShortVersionString".into(), "1.0".into());
            plist::Value::Dictionary(info)
                .to_file_xml(app.join("Contents/Info.plist"))
                .unwrap();
            assert_eq!(identity(&app).is_some(), ok);
        }
        fs::create_dir(app.join("Contents/_MASReceipt")).unwrap();
        assert!(identity(&app).is_none());
    }
}
