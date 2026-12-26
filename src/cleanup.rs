//! A dry run authorizes no changes. Recheck the selected group immediately before use.
pub mod review;
use crate::activity::{Entry, Kind as Action};
use crate::{brew, i18n as tr};
use objc2_foundation::{NSUserDefaults, ns_string};
use std::time::Instant;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const DAY: u64 = 86400;
pub type Result<T> = std::result::Result<T, String>;

pub fn size(bytes: u64) -> String {
    let mut n = bytes as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if n < 1000. || unit == "TB" {
            return format!("{n:.1} {unit}");
        }
        n /= 1000.;
    }
    unreachable!()
}

pub fn brew_output(args: &[&str]) -> Result<String> {
    let out = brew::command()?
        .args(args)
        .env("HOMEBREW_NO_AUTOREMOVE", "1")
        .env("HOMEBREW_NO_INSTALL_CLEANUP", "1")
        .env("HOMEBREW_NO_COLOR", "1")
        .env("HOMEBREW_NO_ENV_HINTS", "1")
        .env("HOMEBREW_NO_ANALYTICS", "1")
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "{}\n{}",
            tr::brew_error(args[0]),
            String::from_utf8_lossy(&out.stderr)
                .chars()
                .take(500)
                .collect::<String>()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub path: PathBuf,
    dev: u64,
    ino: u64,
    links: u64,
    modified: SystemTime,
    pub bytes: u64,
}
impl FileStamp {
    pub fn read(path: &Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        if (!meta.is_file() && !meta.is_dir()) || path.canonicalize().ok()? != path {
            return None;
        }
        Some(Self {
            path: path.to_owned(),
            dev: meta.dev(),
            ino: meta.ino(),
            links: meta.nlink(),
            modified: meta.modified().ok()?,
            bytes: meta.len(),
        })
    }
    pub fn unchanged(&self) -> bool {
        Self::read(&self.path).as_ref() == Some(self)
    }
}
pub fn disk_usage(path: &Path) -> Option<u64> {
    if !path.is_absolute() || path.is_symlink() {
        return None;
    }
    let out = std::process::Command::new("/usr/bin/du")
        .arg("-sk")
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}

fn downloads() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").ok_or(tr::missing_dir())?;
    Ok(PathBuf::from(home).join("Library/Caches/Homebrew/downloads"))
}
fn stale(root: &Path, now: SystemTime, manual: bool) -> Result<Vec<FileStamp>> {
    if !root.try_exists().map_err(|e| e.to_string())? {
        return Ok(vec![]);
    }
    if !root.is_absolute() || root.canonicalize().ok().as_deref() != Some(root) {
        return Err(tr::clean_changed().into());
    }
    let mut list = vec![];
    for file in fs::read_dir(root).map_err(|e| e.to_string())?.flatten() {
        let path = file.path();
        let Some((hash, name)) = path
            .file_name()
            .and_then(|v| v.to_str())
            .and_then(|v| v.split_once("--"))
        else {
            continue;
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) || name.is_empty() {
            continue;
        }
        let partial = name.ends_with(".incomplete");
        if partial && !manual {
            continue;
        }
        let Ok(meta) = path.symlink_metadata() else {
            continue;
        };
        if !meta.is_file() || meta.nlink() != 1 {
            continue;
        }
        let Some(stamp) = FileStamp::read(&path) else {
            continue;
        };
        let days = if partial { 7 } else { 120 };
        if now
            .duration_since(stamp.modified)
            .is_ok_and(|d| d.as_secs() > days * DAY)
        {
            list.push(stamp)
        }
    }
    list.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(list)
}
fn delete_files(files: &[FileStamp]) -> Result<()> {
    if files.iter().any(|f| !f.unchanged()) {
        return Err(tr::clean_changed().into());
    }
    for file in files {
        if !file.unchanged() {
            return Err(tr::clean_changed().into());
        }
        fs::remove_file(&file.path).map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn due(now: u64, last: u64) -> bool {
    last > 0 && now.saturating_sub(last) >= 30 * DAY
}

pub fn configure_monthly(enabled: bool) {
    let d = NSUserDefaults::standardUserDefaults();
    let key = ns_string!("MonthlyCleanup");
    if enabled && !d.boolForKey(key) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        d.setInteger_forKey(now.as_secs() as isize, ns_string!("LastCacheCleanup"));
    }
    d.setBool_forKey(enabled, key);
}

pub fn monthly() -> Result<()> {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = ns_string!("LastCacheCleanup");
    let now = SystemTime::now();
    let stamp = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    if defaults.boolForKey(ns_string!("MonthlyCleanup"))
        && due(stamp, defaults.integerForKey(key) as u64)
    {
        let start = Instant::now();
        let result = downloads()
            .and_then(|root| stale(&root, now, false))
            .and_then(|files| {
                delete_files(&files)?;
                Ok(files.iter().map(|f| f.bytes).sum::<u64>())
            });
        let mut entry = Entry::new(Action::Monthly, "", "", start, result.is_ok());
        entry.bytes = result.as_ref().ok().copied();
        entry.save();
        result?;
        defaults.setInteger_forKey(stamp as isize, key);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Brew,
    Deps,
    Downloads,
}
impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Brew => tr::brew_clean(),
            Self::Deps => tr::unused_deps(),
            Self::Downloads => tr::stale_files(),
        }
    }
}
#[derive(PartialEq, Debug)]
pub struct Group {
    pub kind: Kind,
    pub rows: Vec<String>,
    pub estimate: String,
    files: Vec<FileStamp>,
    raw: String,
    dependency_bytes: u64,
}
fn dependency_names(raw: &str) -> Result<Vec<&str>> {
    if raw.is_empty() {
        return Ok(vec![]);
    }
    let mut lines = raw.lines();
    let count = lines
        .next()
        .and_then(|s| s.split_once("Would autoremove "))
        .and_then(|(_, s)| s.split_whitespace().next()?.parse::<usize>().ok());
    let names = lines.filter(|s| !s.trim().is_empty()).collect::<Vec<_>>();
    if count != Some(names.len())
        || names
            .iter()
            .any(|name| !name.split('/').all(brewbit_installer::catalog::token_ok))
    {
        return Err(tr::clean_changed().into());
    }
    Ok(names)
}
impl Group {
    pub fn scan(kind: Kind) -> Result<Self> {
        let mut group = Self {
            kind,
            rows: vec![],
            estimate: String::new(),
            files: vec![],
            raw: String::new(),
            dependency_bytes: 0,
        };
        match kind {
            Kind::Brew => {
                let raw = brew_output(&["cleanup", "--dry-run", "--prune=120"])?;
                for line in raw.lines() {
                    if let Some((_, amount)) = line.split_once("would free approximately ") {
                        group.estimate =
                            amount.split_whitespace().next().unwrap_or_default().into();
                    } else if line.starts_with("Would ") {
                        group
                            .rows
                            .push(line.trim_start_matches("Would remove: ").into())
                    }
                }
                group.raw = raw;
            }
            Kind::Deps => {
                let raw = brew_output(&["autoremove", "--dry-run"])?;
                let names = dependency_names(&raw)?;
                let mut total = 0;
                if !names.is_empty() {
                    let cellar = PathBuf::from(brew_output(&["--cellar"])?);
                    for name in names {
                        let path = cellar.join(name.rsplit('/').next().unwrap());
                        let bytes = disk_usage(&path).ok_or(tr::clean_changed())?;
                        total += bytes;
                        group.rows.push(format!("{name} · {}", size(bytes)));
                    }
                }
                group.dependency_bytes = total;
                group.estimate = size(total);
                group.raw = raw;
            }
            Kind::Downloads => {
                group.files = stale(&downloads()?, SystemTime::now(), true)?;
                group.estimate = size(group.files.iter().map(|f| f.bytes).sum());
                for f in &group.files {
                    group.rows.push(format!(
                        "{} · {}",
                        size(f.bytes),
                        f.path
                            .file_name()
                            .unwrap()
                            .to_string_lossy()
                            .split_once("--")
                            .unwrap()
                            .1
                    ));
                }
            }
        }
        Ok(group)
    }
    pub fn apply(self) -> Result<String> {
        let start = Instant::now();
        let result = self.execute();
        let kind = match self.kind {
            Kind::Brew => Action::Cleanup,
            Kind::Deps => Action::Dependencies,
            Kind::Downloads => Action::Downloads,
        };
        let mut entry = Entry::new(kind, "", "", start, result.is_ok());
        entry.bytes = result.as_ref().ok().copied().flatten();
        entry.save();
        result?;
        Ok(format!("{} · {}", tr::clean_done(), self.kind.title()))
    }

    fn execute(&self) -> Result<Option<u64>> {
        if self.rows.is_empty() || Self::scan(self.kind)? != *self {
            return Err(tr::clean_changed().into());
        }
        match self.kind {
            Kind::Brew => {
                let output = brew_output(&["cleanup", "--prune=120"])?;
                Ok(reclaimed(&output))
            }
            Kind::Deps => {
                brew_output(&["autoremove"])?;
                Ok(Some(self.dependency_bytes))
            }
            Kind::Downloads => {
                delete_files(&self.files)?;
                Ok(Some(self.files.iter().map(|f| f.bytes).sum()))
            }
        }
    }
}

// Homebrew reports decimal units rounded to one digit after an actual cleanup.
fn reclaimed(output: &str) -> Option<u64> {
    let amount = output
        .split_once("has freed approximately ")?
        .1
        .split_whitespace()
        .next()?;
    let (value, unit) = amount.split_at(amount.find(char::is_alphabetic)?);
    let factor = match unit {
        "B" => 1.,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        _ => return None,
    };
    let bytes = value.parse::<f64>().ok()? * factor;
    (bytes.is_finite() && bytes >= 0.).then(|| bytes.round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::symlink, time::Duration};
    fn aged(root: &Path, name: &str, days: u64) -> PathBuf {
        let file = root.join(format!("{}--{name}", "a".repeat(64)));
        fs::File::create(&file)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(DAY * days))
            .unwrap();
        file
    }
    #[test]
    fn cleanup_requires_actual_summary() {
        assert_eq!(
            reclaimed("This operation would free approximately 5MB of disk space."),
            None
        );
        assert_eq!(
            reclaimed("This operation has freed approximately 1.2GB of disk space."),
            Some(1_200_000_000)
        );
        assert_eq!(reclaimed("unexpected"), None);
    }
    #[test]
    fn scheduled_cleanup_is_scoped() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let old = aged(&root, "bottle.tar.gz", 121);
        let partial = aged(&root, "archive.incomplete", 130);
        let recent = aged(&root, "new.zip", 119);
        let foreign = root.join("notes.txt");
        fs::write(&foreign, "mine").unwrap();
        let link = root.join(format!("{}--link.zip", "2".repeat(64)));
        symlink(&foreign, &link).unwrap();
        let manual = stale(&root, SystemTime::now(), true).unwrap();
        assert_eq!(manual.len(), 2);
        let scheduled = stale(&root, SystemTime::now(), false).unwrap();
        assert_eq!(scheduled.len(), 1);
        delete_files(&scheduled).unwrap();
        assert!(!old.exists());
        assert!(partial.exists() && recent.exists() && link.is_symlink() && foreign.exists());
    }
    #[test]
    fn stale_selection_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = aged(&root, "item.zip", 140);
        let preview = stale(&root, SystemTime::now(), true).unwrap();
        fs::write(&file, b"new download").unwrap();
        assert!(delete_files(&preview).is_err());
        assert!(file.exists());
        symlink(&root, root.join("redirect")).unwrap();
        assert!(stale(&root.join("redirect"), SystemTime::now(), true).is_err());
    }
    #[test]
    fn skips_hard_links_and_new_incomplete_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = aged(&root, "bottle.zip", 140);
        let preview = stale(&root, SystemTime::now(), true).unwrap();
        fs::hard_link(&file, root.join("other")).unwrap();
        aged(&root, "app.zip.incomplete", 6);
        assert!(delete_files(&preview).is_err());
        assert!(stale(&root, SystemTime::now(), true).unwrap().is_empty());
    }
    #[test]
    fn interval_and_clock_changes() {
        assert!(!due(10, 0));
        assert!(!due(5, 10));
        assert!(!due(30 * DAY, 1));
        assert!(due(30 * DAY + 1, 1));
    }
    #[test]
    fn deps_must_match_count() {
        assert_eq!(
            dependency_names("==> Would autoremove 2 unneeded formulae:\nfoo\na/b/bar@2").unwrap(),
            ["foo", "a/b/bar@2"]
        );
        assert!(dependency_names("==> Would autoremove 2 unneeded formulae:\nfoo").is_err());
        assert!(dependency_names("unrecognized report").is_err());
        assert!(dependency_names("").unwrap().is_empty());
    }
}
