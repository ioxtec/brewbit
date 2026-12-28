//! Local activity ledger. Keep it separate from the panel's last successful batch.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const WINDOW: u64 = 30 * 86400;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Update,
    Check,
    Install,
    Remove,
    Cleanup,
    Trash,
    Dependencies,
    Downloads,
    Monthly,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Status {
    Success,
    Failed,
    Unverified,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Entry {
    pub at: u64,
    pub kind: Kind,
    pub name: String,
    pub version: String,
    pub status: Status,
    pub millis: u64,
    pub bytes: Option<u64>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Entry {
    pub fn new(kind: Kind, name: &str, version: &str, start: Instant, ok: bool) -> Self {
        Self {
            at: now(),
            kind,
            name: name.into(),
            version: version.into(),
            status: if ok { Status::Success } else { Status::Failed },
            millis: start.elapsed().as_millis() as u64,
            bytes: None,
        }
    }

    pub fn save(self) {
        record(vec![self]);
    }
}

fn path() -> io::Result<PathBuf> {
    Ok(std::env::home_dir()
        .ok_or_else(|| io::Error::other("Missing home directory"))?
        .join("Library/Application Support/Brewbit/activity.json"))
}

fn read(file: &Path) -> io::Result<Vec<Entry>> {
    match fs::read(file) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn append(file: &Path, entries: Vec<Entry>, time: u64) -> io::Result<()> {
    let dir = file.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut all = read(file)?;
    all.extend(entries);
    all.retain(|e| e.at >= time.saturating_sub(WINDOW));
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut temp, &all)?;
    temp.persist(file)?;
    Ok(())
}

// The menu serializes all jobs through one worker. A failed log write must never retry an install.
pub fn record(entries: Vec<Entry>) {
    if entries.is_empty() {
        return;
    }
    match path().and_then(|p| append(&p, entries, now())) {
        Ok(()) => crate::dashboard::refresh_widget(),
        Err(e) => eprintln!("Cannot save activity: {e}"),
    }
}

fn recent(mut entries: Vec<Entry>, time: u64) -> Vec<Entry> {
    entries.retain(|e| (time.saturating_sub(WINDOW)..=time).contains(&e.at));
    entries.reverse();
    entries.sort_by_key(|e| std::cmp::Reverse(e.at));
    entries
}

pub fn load() -> io::Result<Vec<Entry>> {
    Ok(recent(read(&path()?)?, now()))
}

#[derive(Default)]
pub struct Totals {
    pub updates: usize,
    pub failed: usize,
    pub millis: u64,
    pub bytes: u64,
}

pub fn totals(entries: &[Entry]) -> Totals {
    let mut t = Totals::default();
    for e in entries {
        t.updates += usize::from(e.kind == Kind::Update && e.status == Status::Success);
        t.failed += usize::from(e.status == Status::Failed);
        t.millis = t.millis.saturating_add(e.millis);
        if e.status == Status::Success {
            t.bytes = t.bytes.saturating_add(e.bytes.unwrap_or_default());
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(at: u64) -> Entry {
        Entry {
            at,
            kind: Kind::Update,
            name: "demo".into(),
            version: "1 → 2".into(),
            status: Status::Success,
            millis: 100,
            bytes: None,
        }
    }

    #[test]
    fn rolling_window_and_order() {
        let list = recent(
            vec![event(4), event(5), event(WINDOW + 6), event(WINDOW + 5)],
            WINDOW + 5,
        );
        assert_eq!(
            list.iter().map(|e| e.at).collect::<Vec<_>>(),
            [WINDOW + 5, 5]
        );
    }

    #[test]
    fn totals_count_only_verified_updates_and_successful_cleanup() {
        let list = [
            event(1),
            Entry {
                status: Status::Unverified,
                ..event(2)
            },
            Entry {
                kind: Kind::Downloads,
                bytes: Some(22),
                ..event(3)
            },
            Entry {
                status: Status::Failed,
                bytes: Some(99),
                ..event(4)
            },
        ];
        let t = totals(&list);
        assert_eq!((t.updates, t.failed, t.bytes, t.millis), (1, 1, 22, 400));
    }

    #[test]
    fn append_prunes_old_entries_and_preserves_damaged_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("activity.json");
        append(&file, vec![event(1), event(10)], 10).unwrap();
        append(&file, vec![event(WINDOW + 3)], WINDOW + 3).unwrap();
        let list = read(&file).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].version, "1 → 2");
        fs::write(&file, b"broken").unwrap();
        assert!(append(&file, vec![event(8)], 8).is_err());
        assert_eq!(fs::read(file).unwrap(), b"broken");
    }
}
