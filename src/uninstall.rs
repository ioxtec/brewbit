//! Keep the Homebrew uninstall and the optional, reversible user cleanup separate.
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
    receipt: String,
    identity: Option<(FileStamp, String)>,
    pub extras: Vec<(FileStamp, u64)>,
    pub app_size: Option<u64>,
}

fn valid_id(id: &str) -> bool {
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
        if app.status != Status::Installed {
            return Err(tr::unavailable().into());
        }
        let receipt = receipt(&app.token)?;
        let identity = app.local_path.as_deref().and_then(identity);
        ensure_closed(identity.as_ref().map(|(_, id)| id.as_str()), &app)?;
        let mut extras = vec![];
        if let Some((stamp, id)) = &identity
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
        &self.receipt
    }
    pub fn apply(self) -> Result<String> {
        if receipt(&self.app.token)? != self.receipt {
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
        brew_output(&["uninstall", "--cask", &self.app.token])?;
        finish_removal(&self.extras, |path| {
            let Some(name) = path.to_str() else {
                return false;
            };
            let url = NSURL::fileURLWithPath(&NSString::from_str(name));
            NSFileManager::defaultManager()
                .trashItemAtURL_resultingItemURL_error(&url, None)
                .is_ok()
        })?;
        Ok(format!("{} · {}", tr::remove_done(), self.app.name))
    }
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
