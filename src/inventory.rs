//! Read-only, on-demand inventory of top-level application bundles.
use crate::{
    catalog::{Library, Status},
    cleanup, i18n as tr,
};
use objc2_foundation::{NSDate, NSDateFormatter, ns_string};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Command,
    thread::JoinHandle,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
pub struct Item {
    id: Option<String>,
    version: Option<String>,
    bytes: Option<u64>,
    added: Option<SystemTime>,
    last: Option<SystemTime>,
    uses: Option<u64>,
    intel: bool,
    duplicate: bool,
}

fn intel_only(archs: &str) -> bool {
    archs
        .split_whitespace()
        .any(|a| a == "x86_64" || a == "x86_64h")
        && !archs.split_whitespace().any(|a| a.starts_with("arm64"))
}
fn architecture(path: &Path, info: &plist::Dictionary) -> Option<bool> {
    let name = info.get("CFBundleExecutable")?.as_string()?;
    if Path::new(name).file_name()? != name {
        return None;
    }
    let exe = path.join("Contents/MacOS").join(name);
    if !exe.is_file() || exe.is_symlink() {
        return None;
    }
    let output = Command::new("/usr/bin/lipo")
        .arg("-archs")
        .arg(exe)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| intel_only(&String::from_utf8_lossy(&output.stdout)))
}
fn spotlight(path: &Path) -> Option<plist::Dictionary> {
    let out = Command::new("/usr/bin/mdls")
        .args([
            "-name",
            "kMDItemUseCount",
            "-name",
            "kMDItemLastUsedDate",
            "-name",
            "kMDItemDateAdded",
            "-plist",
            "-",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    plist::Value::from_reader_xml(&out.stdout[..])
        .ok()?
        .into_dictionary()
}
impl Item {
    fn read(path: &Path) -> Self {
        let md = spotlight(path).unwrap_or_default();
        let info = crate::sources::metadata(path).unwrap_or_default();
        let date = |key: &str| md.get(key)?.as_date().map(SystemTime::from);
        Self {
            version: info
                .get("CFBundleShortVersionString")
                .and_then(|v| v.as_string())
                .map(str::to_owned),
            id: info
                .get("CFBundleIdentifier")
                .and_then(|v| v.as_string())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            bytes: cleanup::disk_usage(path),
            added: date("kMDItemDateAdded"),
            last: date("kMDItemLastUsedDate"),
            uses: md
                .get("kMDItemUseCount")
                .and_then(|v| v.as_unsigned_integer()),
            intel: architecture(path, &info).unwrap_or(false),
            duplicate: false,
        }
    }
    fn days(&self, now: SystemTime) -> Option<u64> {
        Some(now.duration_since(self.last?).ok()?.as_secs() / 86400)
    }
    pub fn lines(&self, source: &str, version: &str) -> (String, String, String, bool) {
        let format = NSDateFormatter::new();
        format.setDateFormat(Some(ns_string!("dd.MM.yy")));
        let date = |time: Option<SystemTime>| {
            time.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| {
                    format
                        .stringFromDate(&NSDate::dateWithTimeIntervalSince1970(d.as_secs_f64()))
                        .to_string()
                })
                .unwrap_or_else(|| "—".into())
        };
        let mut flags = Vec::new();
        if self.duplicate {
            flags.push(tr::inventory_duplicate());
        }
        if self.intel {
            flags.push("Rosetta");
        }
        let mut stats = vec![
            source.to_owned(),
            self.version.as_deref().unwrap_or(version).to_owned(),
            self.bytes.map(cleanup::size).unwrap_or_else(|| "—".into()),
        ];
        if let Some(n) = self.uses {
            stats.push(tr::inventory_uses(n));
        }
        let days = self.days(SystemTime::now());
        let mut dates = tr::inventory_dates(date(self.added), date(self.last));
        if let Some(n) = days.filter(|n| *n >= 30) {
            dates.push_str(&format!(" · {}", tr::inventory_days(n)));
        }
        (
            flags.join(" · "),
            stats.join(" · "),
            dates,
            days.is_some_and(|n| n >= 30),
        )
    }
}
type Items = HashMap<PathBuf, Item>;
fn duplicates(items: &mut Items) {
    let mut ids = HashMap::new();
    for id in items.values().filter_map(|i| i.id.as_ref()) {
        *ids.entry(id.clone()).or_insert(0) += 1;
    }
    for item in items.values_mut() {
        item.duplicate = item.id.as_ref().is_some_and(|id| ids[id] > 1);
    }
}
#[derive(Default)]
pub struct Inventory {
    items: Items,
    job: Option<JoinHandle<Items>>,
    stale: bool,
    pub order: usize,
    pub threshold: u64,
}
impl Inventory {
    pub fn invalidate(&mut self) {
        self.items.clear();
        self.stale = self.job.is_some();
    }
    pub fn start(&mut self, lib: &Library) {
        if self.job.is_some() || !self.items.is_empty() {
            return;
        }
        let paths: HashSet<_> = lib
            .apps
            .iter()
            .filter(|a| matches!(a.status, Status::Installed | Status::Standalone))
            .filter_map(|a| a.local_path.clone())
            .collect();
        if paths.is_empty() {
            return;
        }
        self.job = Some(std::thread::spawn(move || {
            let mut items = paths
                .into_iter()
                .map(|p| {
                    let row = Item::read(&p);
                    (p, row)
                })
                .collect();
            duplicates(&mut items);
            items
        }));
    }
    pub fn pending(&self) -> bool {
        self.job.is_some()
    }
    pub fn poll(&mut self) -> bool {
        if !self.job.as_ref().is_some_and(|j| j.is_finished()) {
            return false;
        }
        let items = self.job.take().unwrap().join().unwrap_or_default();
        if !std::mem::take(&mut self.stale) {
            self.items = items;
        }
        true
    }
    pub fn get(&self, path: Option<&Path>) -> Option<&Item> {
        self.items.get(path?)
    }
    pub fn arrange(&self, ids: &mut Vec<usize>, lib: &Library) {
        let row = |i: usize| self.get(lib.apps[i].local_path.as_deref());
        if self.threshold > 0 && !self.pending() {
            let now = SystemTime::now();
            ids.retain(|&i| {
                row(i)
                    .and_then(|v| v.days(now))
                    .is_some_and(|d| d >= self.threshold)
            });
        }
        if self.order == 0 {
            ids.sort_by_cached_key(|&i| lib.apps[i].name.to_lowercase());
        } else {
            ids.sort_by_key(|&i| {
                Reverse(row(i).and_then(|v| if self.order == 1 { v.bytes } else { v.uses }))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn universal_is_native() {
        assert!(intel_only("x86_64"));
        for arch in ["arm64", "arm64e x86_64", "x86_64 arm64", "i386", ""] {
            assert!(!intel_only(arch));
        }
    }
    #[test]
    fn duplicate_ids_only() {
        let mut rows: Items = [Some("a"), Some("a"), None, None, Some("b")]
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                (
                    PathBuf::from(i.to_string()),
                    Item {
                        id: id.map(String::from),
                        ..Default::default()
                    },
                )
            })
            .collect();
        duplicates(&mut rows);
        assert_eq!(rows.values().filter(|r| r.duplicate).count(), 2);
    }
    #[test]
    fn missing_or_future_usage_is_unknown() {
        let mut item = Item::default();
        assert_eq!(item.days(UNIX_EPOCH), None);
        item.last = Some(SystemTime::now());
        assert_eq!(item.days(UNIX_EPOCH), None);
        item.last = Some(UNIX_EPOCH);
        for n in [29, 30, 59, 60, 89, 90] {
            assert_eq!(
                item.days(UNIX_EPOCH + std::time::Duration::from_secs(n * 86400)),
                Some(n)
            );
        }
    }

    #[test]
    fn sort_and_filter_preserve_missing_values() {
        let root = tempfile::tempdir().unwrap();
        let mut inventory = Inventory::default();
        for (name, size, uses, age) in [
            ("A", Some(30), Some(2), Some(61)),
            ("B", Some(10), Some(8), Some(31)),
            ("C", None, None, None),
        ] {
            let path = root.path().join(format!("{name}.app"));
            std::fs::create_dir_all(path.join("Contents")).unwrap();
            plist::to_file_xml(
                path.join("Contents/Info.plist"),
                &HashMap::from([("CFBundleIdentifier", name)]),
            )
            .unwrap();
            inventory.items.insert(
                path,
                Item {
                    bytes: size,
                    uses,
                    last: age.map(|n: u64| {
                        SystemTime::now() - std::time::Duration::from_secs(n * 86400)
                    }),
                    ..Default::default()
                },
            );
        }
        let index = serde_json::from_str(r#"{"metadata":{"generated_at":1},"casks":{}}"#).unwrap();
        let lib = crate::catalog::build(index, HashSet::new(), &[root.path().to_owned()]);
        for (order, threshold, expected) in [
            (0, 0, "ABC"),
            (1, 0, "ABC"),
            (2, 0, "BAC"),
            (2, 30, "BA"),
            (2, 60, "A"),
            (2, 90, ""),
        ] {
            inventory.order = order;
            inventory.threshold = threshold;
            let mut ids = lib.results("", Some(Status::Installed));
            inventory.arrange(&mut ids, &lib);
            assert_eq!(
                ids.iter()
                    .map(|&i| lib.apps[i].name.as_str())
                    .collect::<String>(),
                expected
            );
        }
    }

    #[test]
    #[ignore = "Requires a Spotlight-indexed local Mac application"]
    fn indexed_bundle() {
        let path = PathBuf::from(std::env::var("INVENTORY_APP").unwrap());
        let item = Item::read(&path);
        assert!(item.bytes.is_some_and(|n| n > 0));
        assert!(
            item.id.is_some() && item.added.is_some() && item.last.is_some() && item.uses.is_some()
        );
        assert!(!item.lines("Local", "").2.contains('—'));
    }
}
