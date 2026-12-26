//! Manual cleanup only. Revalidate complete directory trees before moving to Trash.
use super::{DAY, FileStamp, Result, size, tr};
use crate::uninstall;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::NSString;
use std::{
    collections::HashSet,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Ghost,
    Stale,
    Installers,
    Xcode,
    Cargo,
    Npm,
    Docker,
}
impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Self::Ghost => tr::ghost_apps(),
            Self::Stale => tr::old_caches(),
            Self::Installers => tr::old_installers(),
            Self::Xcode => "Xcode · DerivedData",
            Self::Cargo => "Cargo · .crate",
            Self::Npm => "npm · _logs / _cacache",
            Self::Docker => "Docker Desktop · .log",
        }
    }
}
#[derive(Debug, PartialEq)]
pub struct Item {
    stamp: FileStamp,
    fingerprint: u64,
    pub bytes: u64,
    label: &'static str,
}

impl Item {
    pub fn row(&self) -> String {
        let name = self
            .stamp
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        format!(
            "{} · {} · {}",
            size(self.bytes),
            self.label,
            name.replace(['\n', '\r', '\t'], " ")
        )
    }
    pub fn path(&self) -> String {
        self.stamp.path.display().to_string()
    }
}

// Include nested metadata so a recently modified file in an old directory
// invalidates the entire proposal. Do not follow links or cross volumes.
struct Tree {
    digest: DefaultHasher,
    left: usize,
    bytes: u64,
    device: u64,
    now: SystemTime,
}
impl Tree {
    fn inspect(&mut self, path: &Path, depth: u8) -> Option<()> {
        if depth > 64 {
            return None;
        }
        self.left = self.left.checked_sub(1)?;
        let m = fs::symlink_metadata(path).ok()?;
        if m.dev() != self.device
            || !(m.is_dir() || m.is_file() && m.nlink() == 1)
            || self.now.duration_since(m.modified().ok()?).ok()?.as_secs() < 30 * DAY
            || self.now.duration_since(m.created().ok()?).ok()?.as_secs() < 30 * DAY
        {
            return None;
        }
        (
            path,
            m.ino(),
            m.len(),
            m.modified().ok()?,
            m.ctime(),
            m.ctime_nsec(),
        )
            .hash(&mut self.digest);
        self.bytes = self.bytes.checked_add(m.blocks().checked_mul(512)?)?;
        if m.is_dir() {
            let mut children = vec![];
            for entry in fs::read_dir(path).ok()? {
                if children.len() >= self.left {
                    return None;
                }
                children.push(entry.ok()?.path());
            }
            children.sort();
            for child in children {
                self.inspect(&child, depth + 1)?;
            }
        }
        Some(())
    }
}
fn candidate(path: &Path, label: &'static str, now: SystemTime) -> Option<Item> {
    let stamp = FileStamp::read(path)?;
    let mut tree = Tree {
        digest: DefaultHasher::new(),
        left: 100_000,
        bytes: 0,
        device: stamp.dev,
        now,
    };
    tree.inspect(path, 0)?;
    Some(Item {
        stamp,
        fingerprint: tree.digest.finish(),
        bytes: tree.bytes,
        label,
    })
}
fn registered(id: &str) -> bool {
    let id = NSString::from_str(id);
    NSWorkspace::sharedWorkspace()
        .URLsForApplicationsWithBundleIdentifier(&id)
        .count()
        != 0
        || NSRunningApplication::runningApplicationsWithBundleIdentifier(&id).count() != 0
}
fn children(dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.try_exists().map_err(|e| e.to_string())? {
        return Ok(vec![]);
    }
    if FileStamp::read(dir).is_none() {
        return Err(tr::clean_changed().into());
    }
    fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .map(|e| e.map(|f| f.path()).map_err(|e| e.to_string()))
        .collect()
}
fn installed(home: &Path) -> HashSet<String> {
    crate::catalog::local_apps(&[PathBuf::from("/Applications"), home.join("Applications")])
        .into_values()
        .flatten()
        .filter_map(|path| {
            crate::sources::metadata(&path)?
                .get("CFBundleIdentifier")?
                .as_string()
                .map(str::to_ascii_lowercase)
        })
        .collect()
}
fn local(
    home: &Path,
    kind: Category,
    now: SystemTime,
    known: impl Fn(&str) -> bool,
) -> Result<Vec<Item>> {
    let mut items = vec![];
    let mut add = |path: &Path, label| {
        if let Some(item) = candidate(path, label, now) {
            items.push(item);
        }
    };
    match kind {
        Category::Ghost | Category::Stale => {
            for dir in ["Caches", "Logs"] {
                for path in children(&home.join("Library").join(dir))? {
                    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    if path.is_dir() && uninstall::valid_id(name) && name.split('.').count() >= 3 {
                        if (kind == Category::Ghost) != known(name) {
                            add(&path, dir);
                        }
                    } else if kind == Category::Stale
                        && dir == "Logs"
                        && path.is_file()
                        && name.ends_with(".log")
                        && !name.starts_with("com.apple.")
                    {
                        add(&path, dir);
                    }
                }
            }
        }
        Category::Installers => {
            for path in children(&home.join("Downloads"))? {
                if path.is_file()
                    && path
                        .extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|ext| {
                            matches!(ext.to_ascii_lowercase().as_str(), "dmg" | "pkg")
                        })
                {
                    add(&path, "DMG / PKG");
                }
            }
        }
        Category::Xcode => {
            for path in children(&home.join("Library/Developer/Xcode/DerivedData"))? {
                if path.is_dir() {
                    add(&path, "Xcode");
                }
            }
        }
        Category::Cargo => {
            for path in children(&home.join(".cargo/registry/cache"))? {
                if !path.is_dir() || path.is_symlink() {
                    continue;
                }
                for file in children(&path)? {
                    if file.is_file() && file.extension().is_some_and(|s| s == "crate") {
                        add(&file, "Cargo");
                    }
                }
            }
        }
        Category::Docker | Category::Npm => {
            let (dir, label) = if kind == Category::Npm {
                (".npm/_logs", "npm")
            } else {
                (
                    "Library/Containers/com.docker.docker/Data/log/host",
                    "Docker",
                )
            };
            for path in children(&home.join(dir))? {
                if path.is_file() && path.extension().is_some_and(|s| s == "log") {
                    add(&path, label);
                }
            }
            if kind == Category::Npm {
                let cache = home.join(".npm/_cacache");
                if cache.is_dir() {
                    add(&cache, label);
                }
            }
        }
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.bytes));
    Ok(items)
}
pub fn scan(kind: Category) -> Result<Vec<Item>> {
    let home = std::env::home_dir().ok_or(tr::clean_changed())?;
    let ids = if matches!(kind, Category::Ghost | Category::Stale) {
        installed(&home)
    } else {
        HashSet::new()
    };
    local(&home, kind, SystemTime::now(), |name| {
        ids.contains(&name.to_ascii_lowercase()) || registered(name)
    })
}
pub fn apply(items: &[Item], kind: Category) -> Result<()> {
    if items.is_empty() {
        return Err(tr::clean_changed().into());
    }
    apply_checked(items, scan(kind)?, SystemTime::now(), uninstall::trash)
}
fn apply_checked(
    items: &[Item],
    current: Vec<Item>,
    now: SystemTime,
    mut trash: impl FnMut(&Path) -> bool,
) -> Result<()> {
    let current: std::collections::HashMap<_, _> = current
        .iter()
        .map(|i| (i.stamp.path.as_path(), i))
        .collect();
    if items
        .iter()
        .any(|i| current.get(i.stamp.path.as_path()).copied() != Some(i))
    {
        return Err(tr::clean_changed().into());
    }
    for item in items {
        let path = &item.stamp.path;
        if candidate(path, item.label, now).as_ref() != Some(item) {
            return Err(tr::clean_changed().into());
        }
        if !trash(path) {
            return Err(tr::trash_failure().into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::symlink, time::Duration};
    fn old() -> SystemTime {
        SystemTime::now() + Duration::from_secs(31 * DAY)
    }
    fn write(home: &Path, name: &str) -> PathBuf {
        let path = home.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "test").unwrap();
        path
    }
    #[test]
    fn ghosts_are_candidates_only_and_reinstallation_cancels() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        for id in [
            "org.vendor.removed",
            "org.vendor.present",
            "com.apple.system",
            "group.org.shared",
            "local.hoxim.brewbit",
        ] {
            write(&home, &format!("Library/Caches/{id}/cache"));
        }
        write(
            &home,
            "Library/Application Support/org.vendor.removed/user-data",
        );
        let known = |id: &str| id == "org.vendor.present";
        let ghosts = local(&home, Category::Ghost, old(), known).unwrap();
        assert_eq!(ghosts.len(), 1);
        assert!(ghosts[0].stamp.path.ends_with("org.vendor.removed"));
        assert_eq!(
            local(&home, Category::Stale, old(), known).unwrap().len(),
            1
        );
        let rescanned = local(&home, Category::Ghost, old(), |_| true).unwrap();
        assert!(apply_checked(&ghosts, rescanned, old(), |_| panic!()).is_err());
    }
    #[test]
    fn installer_scope_and_selection() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        for path in [
            "Downloads/a.DMG",
            "Downloads/b.pkg",
            "Downloads/unrelated.zip",
            "Downloads/folder/c.dmg",
            "Downloads/partial.pkg.download",
        ] {
            write(&home, path);
        }
        symlink(
            home.join("Downloads/a.DMG"),
            home.join("Downloads/link.pkg"),
        )
        .unwrap();
        let scan = |now| local(&home, Category::Installers, now, |_| false).unwrap();
        assert!(scan(SystemTime::now()).is_empty());
        let items = scan(old());
        assert_eq!(items.len(), 2);
        let mut seen = vec![];
        apply_checked(&items[..1], scan(old()), old(), |p| {
            seen.push(p.to_owned());
            true
        })
        .unwrap();
        assert_eq!(seen, vec![items[0].stamp.path.clone()]);
    }
    #[test]
    fn developer_targets_are_narrow_and_nested_changes_block_trash() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let file = write(&home, "Library/Developer/Xcode/DerivedData/App/Build/out");
        for name in [
            "Library/Developer/Xcode/Archives/private",
            ".cargo/registry/cache/index/a.crate",
            ".cargo/credentials.toml",
            ".npm/_logs/a.log",
            ".npmrc",
            "Library/Containers/com.docker.docker/Data/log/host/test.log",
            "Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw",
        ] {
            write(&home, name);
        }
        for kind in [
            Category::Xcode,
            Category::Npm,
            Category::Docker,
            Category::Cargo,
        ] {
            assert_eq!(local(&home, kind, old(), |_| false).unwrap().len(), 1);
        }
        let scan = || local(&home, Category::Xcode, old(), |_| false).unwrap();
        let items = scan();
        fs::write(file, "changed").unwrap();
        assert!(apply_checked(&items, scan(), old(), |_| panic!()).is_err());
        symlink(&home, items[0].stamp.path.join("redirect")).unwrap();
        assert!(scan().is_empty());
    }
}
