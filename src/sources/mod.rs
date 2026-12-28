//! Additional providers are explicitly enabled and never enter Homebrew's upgrade queue.
mod archive;
pub(crate) mod feeds;
pub(crate) mod install;
pub mod ui;
use crate::{
    catalog::{self, Library, Status},
    i18n as tr,
};
use objc2_foundation::{NSUserDefaults, ns_string};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Default, Clone, Copy)]
pub struct Options {
    pub automatic: bool,
    store: bool,
    sparkle: bool,
    github: bool,
}
impl Options {
    pub fn load() -> Self {
        let defaults = NSUserDefaults::standardUserDefaults();
        Self {
            automatic: defaults.boolForKey(ns_string!("InstallOtherSources")),
            store: defaults.boolForKey(ns_string!("MonitorStore")),
            sparkle: defaults.boolForKey(ns_string!("MonitorSparkle")),
            github: defaults.boolForKey(ns_string!("MonitorGitHub")),
        }
    }
    fn save(self) {
        let defaults = NSUserDefaults::standardUserDefaults();
        defaults.setBool_forKey(self.automatic, ns_string!("InstallOtherSources"));
        defaults.setBool_forKey(self.store, ns_string!("MonitorStore"));
        defaults.setBool_forKey(self.sparkle, ns_string!("MonitorSparkle"));
        defaults.setBool_forKey(self.github, ns_string!("MonitorGitHub"));
    }
    pub fn enabled(self) -> bool {
        self.store || self.sparkle || self.github
    }
}

#[derive(Clone, Debug)]
enum Provider {
    Store(u64),
    Sparkle(PathBuf),
    GitHub(String, PathBuf),
}
#[derive(Clone, Debug)]
pub struct Update {
    pub bundle: String,
    pub name: String,
    pub current: String,
    pub latest: String,
    source: Provider,
}
impl Update {
    pub fn provider(&self) -> &'static str {
        match self.source {
            Provider::Store(_) => "App Store",
            Provider::Sparkle(_) => "Sparkle",
            Provider::GitHub(..) => "GitHub",
        }
    }
    pub fn open_hint(&self) -> String {
        if matches!(self.source, Provider::Sparkle(_)) {
            tr::launch(&self.name)
        } else {
            tr::open_source(format!("{} · {}", self.name, self.provider()))
        }
    }

    pub fn open(&self) -> bool {
        let mut open = Command::new("/usr/bin/open");
        match &self.source {
            Provider::Store(id) => open.arg(format!("macappstore://apps.apple.com/app/id{id}")),
            Provider::GitHub(repo, _) => {
                open.arg(format!("https://github.com/{repo}/releases/latest"))
            }
            Provider::Sparkle(path) => {
                if !path.is_dir()
                    || path.is_symlink()
                    || path.extension().is_none_or(|v| v != "app")
                {
                    return false;
                }
                if metadata(path)
                    .and_then(|d| d.get("CFBundleIdentifier")?.as_string().map(str::to_owned))
                    .as_deref()
                    != Some(&self.bundle)
                {
                    return false;
                }
                open.arg(path)
            }
        };
        open.status().is_ok_and(|s| s.success())
    }
}

#[derive(Default, Clone)]
pub struct Report {
    pub updates: Vec<Update>,
    pub notes: Vec<String>,
    checked: usize,
    pub waiting: HashSet<String>,
}

fn mas() -> Option<&'static str> {
    ["/opt/homebrew/bin/mas", "/usr/local/bin/mas"]
        .into_iter()
        .find(|p| Path::new(p).is_file())
}
#[derive(serde::Deserialize)]
struct StoreApp {
    #[serde(rename = "adamID")]
    id: u64,
    #[serde(rename = "bundleID")]
    bundle: String,
    name: String,
    version: String,
    #[serde(rename = "newVersion")]
    latest: String,
}
fn store_rows(data: &[u8]) -> Option<Vec<StoreApp>> {
    serde_json::Deserializer::from_slice(data)
        .into_iter::<StoreApp>()
        .collect::<Result<Vec<_>, _>>()
        .ok()
}
fn store() -> Option<Vec<StoreApp>> {
    use std::io::{Read, Seek};
    let mut file = tempfile::tempfile().ok()?;
    let child = Command::new(mas()?)
        .args(["outdated", "--json"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(file.try_clone().ok()?)
        .spawn()
        .ok()?;
    if !crate::process::wait(child, 30)?.success() {
        return None;
    }
    file.rewind().ok()?;
    let mut bytes = vec![];
    file.take(8_000_001).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 8_000_000 {
        return None;
    }
    store_rows(&bytes)
}

pub(crate) fn metadata(path: &Path) -> Option<plist::Dictionary> {
    let file = path.join("Contents/Info.plist");
    if path.is_symlink() || !file.is_file() || file.metadata().ok()?.len() > 2_000_000 {
        return None;
    }
    plist::Value::from_file(file).ok()?.into_dictionary()
}

fn owned(lib: &Library) -> HashSet<PathBuf> {
    lib.apps
        .iter()
        .filter(|a| a.status == Status::Installed)
        .filter_map(|a| a.local_path.clone())
        .collect()
}

fn merge_store(rows: Vec<StoreApp>, seen: &mut HashSet<String>, report: &mut Report) {
    let mut ids = HashSet::new();
    for row in rows {
        if row.id == 0
            || row.bundle.is_empty()
            || row.name.trim().is_empty()
            || row.latest.is_empty()
            || row.version.is_empty()
            || row.latest == row.version
            || !ids.insert(row.id)
            || !seen.insert(row.bundle.clone())
        {
            continue;
        }
        report.updates.push(Update {
            bundle: row.bundle,
            name: row.name,
            current: row.version,
            latest: row.latest,
            source: Provider::Store(row.id),
        });
    }
}

struct Candidate {
    bundle: String,
    path: PathBuf,
    name: String,
    current: String,
    feed: Option<String>,
    same_build: bool,
    repo: Option<String>,
}
fn candidates(lib: &Library, seen: &mut HashSet<String>) -> Vec<Candidate> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::home_dir() {
        roots.push(home.join("Applications"));
    }
    discover(lib, seen, &roots)
}

fn discover(lib: &Library, seen: &mut HashSet<String>, roots: &[PathBuf]) -> Vec<Candidate> {
    let paths = catalog::local_apps(roots);
    let managed = owned(lib);
    let mut repos: HashMap<&PathBuf, HashSet<&String>> = HashMap::new();
    for app in &lib.apps {
        if let (Some(path), Some(repo)) = (&app.local_path, &app.repo) {
            repos.entry(path).or_default().insert(repo);
        }
    }
    let mut apps = Vec::new();
    let mut store_bundles = HashSet::new();
    for paths in paths.values() {
        for path in paths {
            let Some(info) = metadata(path) else { continue };
            let get = |key: &str| info.get(key)?.as_string().map(str::to_owned);
            let Some(id) = get("CFBundleIdentifier") else {
                continue;
            };
            if id == "local.hoxim.brewbit" || managed.contains(path) || paths.len() != 1 {
                seen.insert(id);
                continue;
            }
            if path.join("Contents/_MASReceipt/receipt").exists() {
                store_bundles.insert(id);
                continue;
            }
            let Some(current) = get("CFBundleShortVersionString") else {
                continue;
            };
            let Some(name) = path.file_stem().and_then(|n| n.to_str()) else {
                continue;
            };
            let feed = get("SUFeedURL").filter(|s| s.starts_with("https://"));
            let repo = repos
                .get(path)
                .filter(|r| r.len() == 1)
                .and_then(|r| r.iter().next())
                .map(|r| (*r).clone());
            if feed.is_some() || repo.is_some() {
                apps.push(Candidate {
                    bundle: id,
                    path: path.clone(),
                    name: name.into(),
                    same_build: get("CFBundleVersion").as_ref() == Some(&current),
                    current,
                    feed,
                    repo,
                });
            }
        }
    }
    apps.sort_by_key(|c| (c.feed.is_none(), c.path.clone()));
    apps.into_iter()
        .filter(|c| !store_bundles.contains(&c.bundle) && seen.insert(c.bundle.clone()))
        .collect()
}

fn probe(app: &Candidate, options: Options, system: &str) -> Option<(String, Provider)> {
    if !feeds::supported(&app.current) {
        return None;
    }
    if options.sparkle
        && let Some(feed) = &app.feed
        && let Some(latest) = feeds::appcast(feed, system, app.same_build)
    {
        return Some((latest, Provider::Sparkle(app.path.clone())));
    }
    if options.github
        && let Some(repo) = &app.repo
    {
        return Some((
            feeds::release(repo)?,
            Provider::GitHub(repo.clone(), app.path.clone()),
        ));
    }
    None
}

pub fn scan(lib: &Library, options: Options) -> Report {
    let mut report = Report::default();
    let mut seen = HashSet::from(["local.hoxim.brewbit".to_owned()]);
    let apps = candidates(lib, &mut seen);
    if options.store {
        match store() {
            Some(rows) => merge_store(rows, &mut seen, &mut report),
            None => report.notes.push(
                if mas().is_none() {
                    tr::mas_missing()
                } else {
                    tr::mas_failed()
                }
                .into(),
            ),
        }
    }
    let system = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let enabled: Vec<_> = apps
        .into_iter()
        .filter(|c| options.sparkle && c.feed.is_some() || options.github && c.repo.is_some())
        .collect();
    let mut missed = Vec::new();
    let start = Instant::now();
    for (offset, batch) in enabled.chunks(4).enumerate() {
        if start.elapsed() > Duration::from_secs(30) {
            missed.extend(&enabled[offset * 4..]);
            break;
        }
        std::thread::scope(|scope| {
            let workers: Vec<_> = batch
                .iter()
                .map(|app| scope.spawn(|| probe(app, options, &system)))
                .collect();
            for (app, worker) in batch.iter().zip(workers) {
                if let Ok(Some((latest, source))) = worker.join() {
                    report.checked += 1;
                    if feeds::newer(&latest, &app.current) {
                        report.updates.push(Update {
                            bundle: app.bundle.clone(),
                            name: app.name.clone(),
                            current: app.current.clone(),
                            latest,
                            source,
                        });
                    }
                } else {
                    missed.push(app);
                }
            }
        });
    }
    for app in missed.iter().take(5) {
        let provider = match (
            options.sparkle && app.feed.is_some(),
            options.github && app.repo.is_some(),
        ) {
            (true, true) => "Sparkle / GitHub",
            (true, false) => "Sparkle",
            _ => "GitHub",
        };
        report.notes.push(format!(
            "{} · {} · {}",
            app.name,
            provider,
            tr::check_failed()
        ));
    }
    if !missed.is_empty() {
        report
            .notes
            .push(tr::feeds_partial(report.checked, enabled.len()));
    }
    report.updates.sort_by_key(|u| u.name.to_lowercase());
    report
}

impl Report {
    pub fn visible(&self) -> bool {
        !self.updates.is_empty() || !self.notes.is_empty()
    }
    pub fn unavailable() -> Self {
        Self {
            notes: vec![tr::catalog_error().into()],
            ..Self::default()
        }
    }
    pub fn exclude_managed(&mut self, lib: &Library) {
        let names: HashSet<_> = lib
            .apps
            .iter()
            .filter(|a| a.status == Status::Installed)
            .flat_map(|app| {
                [
                    app.name.to_lowercase(),
                    app.token.to_lowercase(),
                    app.local_path
                        .as_ref()
                        .and_then(|p| p.file_stem())
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase(),
                ]
            })
            .collect();
        self.updates
            .retain(|u| !names.contains(&u.name.to_lowercase()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mas_stream_deduplicates_by_bundle_and_store_id() {
        let data=br#"{"adamID":123,"bundleID":"org.example.demo","name":"Demo","version":"1","newVersion":"2"}
        {"adamID":123,"bundleID":"org.example.other","name":"Demo","version":"1","newVersion":"2"}
        {"adamID":456,"bundleID":"org.example.demo","name":"Demo","version":"1","newVersion":"2"}
        {"adamID":888,"bundleID":"org.example.managed","name":"Managed","version":"1","newVersion":"2"}"#;
        let mut report = Report::default();
        merge_store(
            store_rows(data).unwrap(),
            &mut HashSet::from(["org.example.managed".into()]),
            &mut report,
        );
        assert_eq!(report.updates.len(), 1);
        assert_eq!(report.updates[0].name, "Demo");
        assert!(store_rows(b"invalid data").is_none());
        assert!(store_rows(b"").unwrap().is_empty());
    }
    #[test]
    fn ignores_store_receipts_brewbit_and_duplicate_bundles() {
        let dir = tempfile::tempdir().unwrap();
        for (name, id) in [
            ("Demo", "test.demo"),
            ("Copy", "test.demo"),
            ("Store", "test.store"),
            ("Brewbit", "local.hoxim.brewbit"),
        ] {
            let root = dir.path().join(format!("{name}.app/Contents"));
            std::fs::create_dir_all(&root).unwrap();
            let mut info = plist::Dictionary::new();
            for (key, value) in [
                ("CFBundleIdentifier", id),
                ("CFBundleShortVersionString", "1.0"),
                ("SUFeedURL", "https://example.org/appcast.xml"),
            ] {
                info.insert(key.into(), value.into());
            }
            plist::Value::Dictionary(info)
                .to_file_binary(root.join("Info.plist"))
                .unwrap();
            if name == "Store" {
                std::fs::create_dir(root.join("_MASReceipt")).unwrap();
                std::fs::write(root.join("_MASReceipt/receipt"), b"receipt").unwrap();
            }
        }
        let apps = discover(
            &Library::default(),
            &mut HashSet::new(),
            &[dir.path().into()],
        );
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].current, "1.0");

        // A managed copy also suppresses another bundle with the same identifier.
        let index = serde_json::from_value(serde_json::json!({
            "metadata":{"generated_at":1},"casks":{
                "demo":{"names":["Demo"],"version":"1.0","tap_string":"homebrew/cask",
                    "raw_artifacts":[[":app",["Demo.app"]]]}
            }
        }))
        .unwrap();
        let roots = [dir.path().to_owned()];
        let lib = catalog::build(index, HashSet::from(["demo".into()]), &roots);
        assert!(discover(&lib, &mut HashSet::new(), &roots).is_empty());
    }
    #[test]
    fn external_updates_do_not_enable_brew_upgrade() {
        let mut dashboard = crate::progress::Dashboard::default();
        dashboard.sources.updates.push(Update {
            bundle: "test.demo".into(),
            name: "Demo".into(),
            current: "1".into(),
            latest: "2".into(),
            source: Provider::Store(1),
        });
        assert_eq!(dashboard.count(), (0, 0));
        assert!(dashboard.sources.visible());
    }
}
