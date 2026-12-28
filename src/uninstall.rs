//! Homebrew owns casks. Standalone removal only moves the confirmed bundle to Trash.
use crate::{
    catalog::{App, Status},
    cleanup::{FileStamp, Result, brew_output, disk_usage},
    i18n as tr,
};
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSFileManager, NSString, NSURL};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub struct Plan {
    pub app: App,
    receipt: Option<String>,
    identity: Option<(FileStamp, String)>,
    pub extras: Vec<(FileStamp, u64)>,
    pub app_size: Option<u64>,
}

pub fn eligible(app: &App) -> bool {
    match app.status {
        Status::Installed => {
            app.token != "brewbit" && brewbit_installer::catalog::token_ok(&app.token)
        }
        Status::Standalone => {
            valid_id(&app.token) && app.local_path.as_deref().is_some_and(in_applications)
        }
        _ => false,
    }
}

pub(crate) fn in_applications(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "app")
        && path.parent().is_some_and(|dir| {
            dir == Path::new("/Applications")
                || std::env::home_dir().is_some_and(|home| dir == home.join("Applications"))
        })
}

pub(crate) fn valid_id(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    id.contains('.')
        && !id.starts_with("com.apple.")
        && !id.starts_with("group.")
        && !id.starts_with("local.hoxim.brewbit")
        && id
            .split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}
fn identity(path: &Path) -> Option<(FileStamp, String)> {
    if path.extension()?.to_str()? != "app" {
        return None;
    }
    let stamp = FileStamp::read(path)?;
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleIdentifier", "raw"])
        .arg(path.join("Contents/Info.plist"))
        .output()
        .ok()?;
    let id = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && valid_id(&id)).then_some((stamp, id))
}

fn private_files(library: &Path, id: &str) -> Vec<(FileStamp, u64)> {
    if !valid_id(id) {
        return vec![];
    }
    ["Caches", "Logs"]
        .iter()
        .filter_map(|dir| {
            let path = library.join(dir).join(id);
            let stamp = FileStamp::read(&path)?;
            if !path.is_dir() {
                return None;
            }
            Some((stamp, disk_usage(&path)?))
        })
        .collect()
}

fn exclusive(path: &Path, id: &str) -> bool {
    let urls = NSWorkspace::sharedWorkspace()
        .URLsForApplicationsWithBundleIdentifier(&NSString::from_str(id));
    urls.count() == 1
        && urls
            .objectAtIndex(0)
            .path()
            .is_some_and(|p| Path::new(&p.to_string()) == path)
}

fn receipt(token: &str) -> Result<String> {
    read_receipt(token, brew_output)
}

fn read_receipt(token: &str, run: impl FnOnce(&[&str]) -> Result<String>) -> Result<String> {
    if !brewbit_installer::catalog::token_ok(token) || token == "brewbit" {
        return Err(tr::unavailable().into());
    }
    let versions = run(&["list", "--cask", "--versions", token])?;
    versions
        .lines()
        .find(|line| {
            let mut words = line.split_whitespace();
            words.next() == Some(token) && words.next().is_some()
        })
        .map(str::to_owned)
        .ok_or_else(|| tr::clean_changed().into())
}

fn ensure_closed(id: Option<&str>, app: &App) -> Result<()> {
    if id.is_some_and(|s| {
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(s))
            .count()
            > 0
    }) || crate::policy::running(&[
        crate::policy::normalized(&app.name),
        crate::policy::normalized(&app.token),
    ]) {
        return Err(tr::running_app().into());
    }
    Ok(())
}

impl Plan {
    pub fn scan(app: App) -> Result<Self> {
        if !eligible(&app) {
            return Err(tr::unavailable().into());
        }
        let identity = app.local_path.as_deref().and_then(identity);
        let receipt = if app.status == Status::Standalone {
            if !identity
                .as_ref()
                .is_some_and(|(stamp, id)| id == &app.token && stamp.path.is_dir())
            {
                return Err(tr::clean_changed().into());
            }
            None
        } else {
            Some(receipt(&app.token)?)
        };
        ensure_closed(identity.as_ref().map(|(_, id)| id.as_str()), &app)?;
        let mut extras = vec![];
        if receipt.is_some()
            && let Some((stamp, id)) = &identity
            && exclusive(&stamp.path, id)
            && let Some(home) = std::env::var_os("HOME")
        {
            extras = private_files(&PathBuf::from(home).join("Library"), id);
        }
        let app_size = app.local_path.as_deref().and_then(disk_usage);
        Ok(Self {
            app,
            receipt,
            identity,
            extras,
            app_size,
        })
    }
    pub fn version(&self) -> &str {
        self.receipt.as_deref().unwrap_or(&self.app.version)
    }
    pub fn apply(self) -> Result<String> {
        if let Some(expected) = &self.receipt {
            if &receipt(&self.app.token)? != expected {
                return Err(tr::clean_changed().into());
            }
        } else if !crate::catalog::inventory()?.apps.iter().any(|a| {
            a.status == Status::Standalone
                && a.token == self.app.token
                && a.local_path == self.app.local_path
                && eligible(a)
        }) {
            return Err(tr::clean_changed().into());
        }
        if self.app.local_path.as_deref().and_then(identity) != self.identity
            || self
                .identity
                .as_ref()
                .is_some_and(|(stamp, id)| !self.extras.is_empty() && !exclusive(&stamp.path, id))
        {
            return Err(tr::clean_changed().into());
        }
        ensure_closed(self.identity.as_ref().map(|(_, id)| id.as_str()), &self.app)?;
        if self.receipt.is_some() {
            brew_output(&["uninstall", "--cask", &self.app.token])?;
            finish_removal(&self.extras, trash)?;
        } else {
            let (stamp, _) = self
                .identity
                .ok_or_else(|| tr::clean_changed().to_owned())?;
            trash_bundle(&stamp, trash)?;
        }
        Ok(format!("{} · {}", tr::remove_done(), self.app.name))
    }
}

fn trash_bundle(stamp: &FileStamp, move_to_trash: impl FnOnce(&Path) -> bool) -> Result<()> {
    if !stamp.unchanged() || !stamp.path.is_dir() {
        return Err(tr::clean_changed().into());
    }
    if !move_to_trash(&stamp.path) {
        return Err(tr::trash_failed().into());
    }
    Ok(())
}

pub(crate) fn trash(path: &Path) -> bool {
    let Some(name) = path.to_str() else {
        return false;
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(name));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .is_ok()
}

fn finish_removal(extras: &[(FileStamp, u64)], mut trash: impl FnMut(&Path) -> bool) -> Result<()> {
    for (stamp, _) in extras {
        if stamp.path.try_exists().is_ok_and(|exists| !exists) {
            continue;
        }
        if !stamp.unchanged() || !trash(&stamp.path) {
            return Err(tr::extra_failed().into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    #[test]
    fn standalone_removal_is_limited_to_application_roots() {
        assert!(in_applications(Path::new("/Applications/Example.app")));
        for path in [
            "/Applications/a/b.app",
            "/Applications/a.app/Contents/Helper.app",
            "/System/Applications/Notes.app",
            "/tmp/Example.app",
            "/Applications/document",
        ] {
            assert!(!in_applications(Path::new(path)));
        }
        for id in [
            "com.apple.Safari",
            "COM.APPLE.Finder",
            "local.hoxim.brewbit",
            "../other",
        ] {
            assert!(!valid_id(id));
        }
    }

    #[test]
    fn trash_only_the_confirmed_bundle_and_refuse_replacements() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join("App.app");
        fs::create_dir(&path).unwrap();
        let stamp = FileStamp::read(&path).unwrap();
        assert!(trash_bundle(&stamp, |_| false).is_err());
        let moved = root.join("FakeTrash");
        trash_bundle(&stamp, |p| fs::rename(p, &moved).is_ok()).unwrap();
        assert!(moved.is_dir());
        fs::create_dir(&path).unwrap();
        assert!(trash_bundle(&stamp, |_| panic!("changed bundle")).is_err());
        fs::rename(&path, root.join("Replacement.app")).unwrap();
        symlink(&moved, &path).unwrap();
        assert!(trash_bundle(&stamp, |_| panic!("symlink")).is_err());
    }

    #[test]
    fn checks_only_the_selected_cask() {
        let receipt = read_receipt("demo", |args| {
            assert_eq!(args, ["list", "--cask", "--versions", "demo"]);
            Ok("demo 2.0".into())
        })
        .unwrap();
        assert_eq!(receipt, "demo 2.0");
        for bad in ["--force", "../demo", "brewbit", ""] {
            assert!(read_receipt(bad, |_| panic!("unexpected command")).is_err());
        }
        for wrong in ["demo@beta 2.0", "demo", ""] {
            assert!(read_receipt("demo", |_| Ok(wrong.to_owned())).is_err());
        }
    }

    #[test]
    fn excludes_shared_and_user_data() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let id = "org.example.demo";
        for name in [
            "Documents",
            "Application Support",
            "Group Containers",
            "Containers",
            "Preferences",
            "Caches",
            "Logs",
        ] {
            fs::create_dir_all(root.join(name).join(id)).unwrap();
        }
        let extras = private_files(&root, id);
        assert_eq!(extras.len(), 2);
        let mut moved = vec![];
        finish_removal(&extras[..1], |p| {
            moved.push(p.to_owned());
            true
        })
        .unwrap();
        assert_eq!(moved, [root.join("Caches").join(id)]);
        assert!(root.join("Documents").join(id).exists());
        for bad in [
            "../Documents",
            "com.apple.Safari",
            "group.org.demo",
            "local.hoxim.brewbit",
            "com./a",
            "org..bad",
        ] {
            assert!(!valid_id(bad));
        }
    }
    #[test]
    fn replaced_directory_is_never_trashed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let folder = root.join("Caches/org.example.demo");
        fs::create_dir_all(&folder).unwrap();
        let preview = private_files(&root, "org.example.demo");
        fs::rename(&folder, root.join("Documents")).unwrap();
        symlink(root.join("Documents"), folder).unwrap();
        assert!(private_files(&root, "org.example.demo").is_empty());
        assert!(finish_removal(&preview, |_| panic!("must not trash")).is_err());
    }
}
