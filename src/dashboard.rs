//! Build the dashboard locally. Only daily totals cross the widget boundary.
use crate::{
    activity::{self, Entry, Kind, Status},
    cleanup::Result,
    i18n as tr, security,
};
use objc2_foundation::{MainThreadMarker, NSBundle, NSFileManager, NSString, ns_string};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    ffi::CString,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Default, Serialize)]
struct Day {
    updates: u64,
    bytes: u64,
    failed: u64,
}
#[derive(Serialize)]
struct Change<'a> {
    at: u64,
    name: &'a str,
    version: &'a str,
}
#[derive(Serialize)]
struct Snapshot {
    at: u64,
    days: BTreeMap<String, Day>,
}

fn day(at: u64) -> Option<String> {
    let seconds: libc::time_t = at.try_into().ok()?;
    let mut tm = std::mem::MaybeUninit::uninit();
    // SAFETY: localtime_r writes the caller-provided structure on success.
    let t = unsafe { libc::localtime_r(&seconds, tm.as_mut_ptr()).as_ref()? };
    Some(format!(
        "{:04}-{:02}-{:02}",
        t.tm_year + 1900,
        t.tm_mon + 1,
        t.tm_mday
    ))
}
fn summarize(events: &[Entry], at: u64) -> Snapshot {
    let mut days = BTreeMap::<String, Day>::new();
    for e in events
        .iter()
        .filter(|e| e.at <= at && at - e.at <= 30 * 86400)
    {
        let Some(key) = day(e.at) else { continue };
        let d = days.entry(key).or_default();
        if e.status == Status::Success {
            d.updates += u64::from(e.kind == Kind::Update);
            d.bytes = d.bytes.saturating_add(e.bytes.unwrap_or_default());
        } else if e.status == Status::Failed {
            d.failed += 1
        }
    }
    Snapshot { at, days }
}
fn now() -> u64 {
    std::time::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs()
}
fn container() -> Option<PathBuf> {
    let group = NSBundle::mainBundle()
        .objectForInfoDictionaryKey(ns_string!("BrewbitWidgetGroup"))?
        .downcast::<NSString>()
        .ok()?;
    let url = NSFileManager::defaultManager()
        .containerURLForSecurityApplicationGroupIdentifier(&group)?;
    Some(PathBuf::from(url.path()?.to_string()))
}
fn publish(dir: &Path, snapshot: &Snapshot) -> std::io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut file, snapshot)?;
    file.persist(dir.join("summary.json"))?;
    Ok(())
}
pub fn refresh_widget() {
    if let Some(dir) = container()
        && let Ok(events) = activity::load()
        && let Err(e) = publish(&dir, &summarize(&events, now()))
    {
        eprintln!("Cannot refresh Brewbit widget: {e}");
    }
}
fn agents() -> Vec<String> {
    let mut roots = vec![PathBuf::from("/Library/LaunchAgents")];
    if let Some(home) = std::env::home_dir() {
        roots.push(home.join("Library/LaunchAgents"))
    }
    let mut labels: Vec<_> = roots
        .into_iter()
        .flat_map(|p| fs::read_dir(p).into_iter().flatten().flatten())
        .filter_map(|e| {
            let p = e.path();
            if p.extension()? != "plist" {
                return None;
            }
            Some(p.file_stem()?.to_string_lossy().into_owned())
        })
        .collect();
    labels.sort();
    labels.dedup();
    labels
}
pub fn load() -> Result<String> {
    let events = activity::load().map_err(|e| e.to_string())?;
    let mut report = security::Report {
        coverage: vec![],
        rows: vec![],
        completed: true,
    };
    security::privacy::protections(&mut report);
    let changes: Vec<_> = events
        .iter()
        .filter(|e| {
            e.status == Status::Success
                && (e.kind == Kind::Update || (e.kind == Kind::Install && e.version.contains('→')))
        })
        .map(|e| Change {
            at: e.at,
            name: &e.name,
            version: &e.version,
        })
        .collect();
    let value = serde_json::json!({
        "summary": summarize(&events, now()),
        "changes": changes,
        "guards": report.coverage,
        "agents": agents(),
        "login": crate::platform::login_status() == 1
    });
    Ok(value.to_string())
}

type Present = unsafe extern "C" fn(*const libc::c_char) -> bool;
type Search = unsafe extern "C" fn(bool) -> bool;
struct Interface {
    present: Present,
    search: Search,
}
fn interface() -> Option<&'static Interface> {
    static FUNCTION: OnceLock<Option<Interface>> = OnceLock::new();
    FUNCTION
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let contents = exe.parent()?.parent()?;
            if contents.file_name()? != "Contents" {
                return None;
            }
            let path = contents.join("Frameworks/BrewbitDashboard.dylib");
            if path.is_symlink() || !path.is_file() {
                return None;
            }
            let path = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
            // SAFETY: Load only the embedded library, and keep it resident for the window lifetime.
            unsafe {
                let handle = libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
                if handle.is_null() {
                    return None;
                }
                let symbol = libc::dlsym(handle, c"BrewbitShowDashboard".as_ptr());
                let search = libc::dlsym(handle, c"BrewbitSearchControl".as_ptr());
                if symbol.is_null() || search.is_null() {
                    return None;
                }
                Some(Interface {
                    present: std::mem::transmute::<*mut libc::c_void, Present>(symbol),
                    search: std::mem::transmute::<*mut libc::c_void, Search>(search),
                })
            }
        })
        .as_ref()
}
pub fn search(_mtm: MainThreadMarker, show: bool) -> bool {
    // SAFETY: The command runs on the main thread and passes only a C boolean.
    interface().is_some_and(|ui| unsafe { (ui.search)(show) })
}
pub fn show(_mtm: MainThreadMarker, json: String) -> Result<()> {
    let present = interface().ok_or(tr::dashboard_error())?.present;
    let data = CString::new(json).map_err(|e| e.to_string())?;
    // SAFETY: Swift decodes the JSON synchronously on the AppKit main thread.
    if unsafe { present(data.as_ptr()) } {
        Ok(())
    } else {
        Err(tr::dashboard_error().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(kind: Kind, status: Status, at: u64) -> Entry {
        Entry {
            at,
            kind,
            status,
            name: "PrivateApp".into(),
            version: "secret".into(),
            bytes: Some(40),
            millis: 1,
        }
    }
    #[test]
    fn only_confirmed_updates_and_successful_bytes() {
        let t = 1_800_000_000;
        let s = summarize(
            &[
                event(Kind::Update, Status::Success, t),
                event(Kind::Check, Status::Failed, t),
                event(Kind::Update, Status::Unverified, t),
                event(Kind::Cleanup, Status::Success, t),
                event(Kind::Update, Status::Success, t + 1),
                event(Kind::Update, Status::Success, t - 31 * 86400),
            ],
            t,
        );
        let d = &s.days[&day(t).unwrap()];
        assert_eq!((d.updates, d.failed, d.bytes), (1, 1, 80));
        assert_eq!(s.days.len(), 1);
    }
    #[test]
    fn widget_gets_only_totals() {
        let temp = tempfile::tempdir().unwrap();
        let events = [event(Kind::Update, Status::Success, 12345)];
        publish(temp.path(), &summarize(&events, 12345)).unwrap();
        let json = fs::read_to_string(temp.path().join("summary.json")).unwrap();
        assert!(!json.contains("PrivateApp") && !json.contains("secret"));
        publish(temp.path(), &summarize(&[], 12346)).unwrap();
        assert!(
            !fs::read_to_string(temp.path().join("summary.json"))
                .unwrap()
                .contains("updates")
        );
    }
}
