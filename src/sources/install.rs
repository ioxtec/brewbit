//! External providers never run installers from a release or request elevation.
use super::{
    Library, Options, Provider, Report, Status, Update, archive, feeds, mas, metadata, tr,
};
use crate::{
    activity::{Entry, Kind},
    brew::{self, Trigger, Wait},
    cleanup::FileStamp,
    policy,
    settings::Preferences,
};
use std::os::unix::fs::PermissionsExt;
use std::{
    ffi::CString,
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};

impl Options {
    pub fn allows(self, trigger: Trigger, automatic: bool) -> bool {
        self.enabled()
            && self.automatic
            && (trigger == Trigger::Manual || (trigger == Trigger::Scheduled && automatic))
    }
}
impl Update {
    pub fn allowed(&self) -> bool {
        policy::rules().is_ok_and(|rules| !rules.iter().any(|r| r.excludes(self)))
    }
    fn running(&self) -> bool {
        objc2_app_kit::NSRunningApplication::runningApplicationsWithBundleIdentifier(
            &objc2_foundation::NSString::from_str(&self.bundle),
        )
        .count()
            > 0
    }
    fn target<'a>(&self, lib: &'a Library) -> Option<&'a Path> {
        if self.bundle.is_empty()
            || self.bundle == "local.hoxim.brewbit"
            || !feeds::newer(&self.latest, &self.current)
        {
            return None;
        }
        let mut matches = lib
            .apps
            .iter()
            .filter(|a| a.status == Status::Standalone && a.token == self.bundle);
        let path = matches.next()?.local_path.as_deref()?;
        if matches.next().is_some()
            || path.extension()? != "app"
            || !matches_version(path, self, &self.current)
        {
            return None;
        }
        let store = path.join("Contents/_MASReceipt/receipt").exists();
        match &self.source {
            Provider::Store(id) if store && *id > 0 => Some(path),
            Provider::Sparkle(p) | Provider::GitHub(_, p) if !store && p == path => Some(path),
            _ => None,
        }
    }
}
impl Report {
    pub fn can_install(&self) -> bool {
        Options::load().automatic && self.updates.iter().any(Update::allowed)
    }
    pub fn waiting_on_apps(&self) -> bool {
        !self.waiting.is_empty()
            && self
                .updates
                .iter()
                .filter(|u| self.waiting.contains(&u.bundle))
                .all(Update::running)
    }
    pub fn apply(
        &mut self,
        lib: &Library,
        prefs: Preferences,
        manual: bool,
        deferred: &mut Option<Wait>,
        mut progress: impl FnMut(String),
    ) -> bool {
        let mut changed = false;
        self.updates.retain(|u| {
            if !u.allowed() {
                return true;
            }
            let fallback = || format!("{} · {} · {}", u.name, u.provider(), tr::manual_source());
            let Some(path) = u.target(lib) else {
                self.notes.push(fallback());
                return true;
            };
            let blocked = || {
                if manual {
                    None
                } else {
                    brew::blocker(prefs, crate::platform::idle)
                }
            };
            if let Some(reason) = blocked() {
                *deferred = Some(reason);
                return true;
            }
            if u.running() {
                self.waiting.insert(u.bundle.clone());
                deferred.get_or_insert(Wait::Running);
                return true;
            }
            let start = Instant::now();
            progress(u.name.clone());
            let result = match &u.source {
                Provider::Store(id) => store_update(*id, path, u),
                _ => replace(path, u, || {
                    blocked().is_none() && u.allowed() && !u.running()
                }),
            };
            if result.is_none() {
                if let Some(reason) = blocked() {
                    *deferred = Some(reason);
                    return true;
                }
                if u.running() {
                    self.waiting.insert(u.bundle.clone());
                    deferred.get_or_insert(Wait::Running);
                    return true;
                }
            }
            let ok = result.is_some();
            Entry::new(Kind::Update, &u.name, &u.latest, start, ok).save();
            changed |= ok;
            if !ok {
                self.notes.push(fallback());
            }
            !ok
        });
        changed
    }
}

fn matches_version(path: &Path, u: &Update, version: &str) -> bool {
    metadata(path).is_some_and(|info| {
        let get = |key: &str| info.get(key)?.as_string();
        get("CFBundleIdentifier") == Some(&u.bundle)
            && get("CFBundleShortVersionString") == Some(version)
    })
}

fn store_update(id: u64, path: &Path, u: &Update) -> Option<()> {
    let mut cmd = Command::new(mas()?);
    cmd.args(["update", "--inaccurate", "--check-min-os", &id.to_string()])
        .env("SUDO_ASKPASS", "/usr/bin/false")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: setsid is async-signal-safe and detaches any controlling terminal.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let status = crate::process::wait(cmd.spawn().ok()?, 600)?;
    (status.success() && matches_version(path, u, &u.latest)).then_some(())
}

fn succeeds(tool: &str, args: &[&str], path: &Path) -> Option<()> {
    let child = Command::new(tool)
        .args(args)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    crate::process::wait(child, 90)?.success().then_some(())
}
pub(crate) fn team(path: &Path) -> Option<String> {
    succeeds(
        "/usr/bin/codesign",
        &[
            "--verify",
            "--strict",
            "--deep",
            "-R=anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists",
        ],
        path,
    )?;
    let output = Command::new("/usr/bin/codesign")
        .args(["-dv", "--verbose=4"])
        .arg(path)
        .output()
        .ok()?;
    let text = std::str::from_utf8(&output.stderr).ok()?;
    let id = text
        .lines()
        .find_map(|s| s.strip_prefix("TeamIdentifier="))?;
    (output.status.success() && id.len() == 10 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| id.into())
}
pub(crate) fn compatible(path: &Path, system: &str) -> Option<()> {
    let info = metadata(path)?;
    if info.get("CFBundlePackageType")?.as_string()? != "APPL" {
        return None;
    }
    if let Some(min) = info.get("LSMinimumSystemVersion") {
        let min = min.as_string()?;
        if !feeds::supported(min) || feeds::newer(min, system) {
            return None;
        }
    }
    let exe = info.get("CFBundleExecutable")?.as_string()?;
    if Path::new(exe).file_name()? != exe {
        return None;
    }
    let bin = path.join("Contents/MacOS").join(exe);
    succeeds("/usr/bin/lipo", &["-verify_arch", "arm64"], &bin)?;
    succeeds("/usr/sbin/spctl", &["--assess", "--type", "execute"], path)
}
pub(crate) fn swap(a: &Path, b: &Path) -> Option<()> {
    let a = CString::new(a.as_os_str().as_encoded_bytes()).ok()?;
    let b = CString::new(b.as_os_str().as_encoded_bytes()).ok()?;
    // SAFETY: Both NUL-terminated paths live through this atomic filesystem operation.
    (unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } == 0).then_some(())
}
fn replace(path: &Path, u: &Update, ready: impl Fn() -> bool) -> Option<()> {
    let original = FileStamp::read(path)?;
    let publisher = team(path)?;
    let info = metadata(path)?;
    let os = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    let system = std::str::from_utf8(&os.stdout).ok()?.trim();
    if !feeds::supported(system) {
        return None;
    }
    let asset = match &u.source {
        Provider::Sparkle(_) => feeds::sparkle_asset(&info, system, &u.latest)?,
        Provider::GitHub(repo, _)
            if !info.contains_key("SUFeedURL") && !info.contains_key("SUPublicEDKey") =>
        {
            feeds::github_asset(repo, &u.latest)?
        }
        _ => return None,
    };
    let stage = tempfile::Builder::new()
        .prefix(".brewbit-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(path.parent()?)
        .ok()?;
    let zip = stage.path().join("download.zip");
    asset.download(&zip)?;
    let app = archive::unpack(&zip, stage.path())?;
    if !matches_version(&app, u, &u.latest)
        || team(&app)? != publisher
        || info.get("SUPublicEDKey") != metadata(&app)?.get("SUPublicEDKey")
    {
        return None;
    }
    compatible(&app, system)?;
    let backup = crate::rollback::capture(path, None);
    if !original.unchanged() || !matches_version(path, u, &u.current) || !ready() {
        return None;
    }
    swap(path, &app)?;
    if !matches_version(path, u, &u.latest) || !matches_version(&app, u, &u.current) {
        let _ = stage.keep();
        swap(path, &app)?;
        return None;
    }
    crate::rollback::finish(backup);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitoring_never_implies_installation() {
        let mut opt = Options {
            store: true,
            ..Default::default()
        };
        assert!(!opt.allows(Trigger::Manual, true));
        assert!(!opt.allows(Trigger::Scheduled, true));
        opt.automatic = true;
        assert!(!opt.allows(Trigger::Preview, true));
        assert!(!opt.allows(Trigger::Verify, true));
        assert!(!opt.allows(Trigger::Scheduled, false));
        assert!(opt.allows(Trigger::Scheduled, true));
        assert!(opt.allows(Trigger::Manual, false));
    }
    #[test]
    fn rules_follow_bundle_across_providers() {
        let mut u = Update {
            bundle: "test.app".into(),
            name: "Example".into(),
            current: "1".into(),
            latest: "2".into(),
            source: Provider::Store(1),
        };
        let skip = policy::Rule::external(&u, true);
        let pin = policy::Rule::external(&u, false);
        u.source = Provider::Sparkle("Example.app".into());
        assert!(skip.excludes(&u));
        u.latest = "3".into();
        assert!(!skip.excludes(&u));
        assert!(pin.excludes(&u));
        u.bundle = "other.app".into();
        assert!(!pin.excludes(&u));
    }
    #[test]
    fn swaps_only_existing_bundles() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("A.app");
        let b = dir.path().join("B.app");
        std::fs::create_dir(&a).unwrap();
        std::fs::write(a.join("original"), "1").unwrap();
        assert!(swap(&a, &b).is_none());
        std::fs::create_dir(&b).unwrap();
        swap(&a, &b).unwrap();
        assert!(b.join("original").exists());
        swap(&a, &b).unwrap();
        assert!(a.join("original").exists());
    }
}
