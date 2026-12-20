use crate::brew::{Package, Summary};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    Waiting,
    Fetching,
    Installing,
    Upgrading,
    Processed,
    Failed,
    Pinned,
    Updated,
}

pub enum Event {
    Scanning,
    Queue(Vec<Package>),
    Step(usize, Stage),
    Verifying,
}

#[derive(Default, Serialize, Deserialize)]
pub struct History {
    pub packages: Vec<Package>,
    pub date: String,
}

pub fn date(log: Option<PathBuf>) -> String {
    let mut cmd = std::process::Command::new("/bin/date");
    if let Some(path) = log {
        cmd.arg("-r").arg(path);
    }
    cmd.arg("+%d.%m · %H:%M")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

impl History {
    fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
            .join("Library/Application Support/Brewbit/last-updates.json")
    }
    pub fn load() -> Self {
        if let Some(h) = fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
        {
            return h;
        }
        let h = Self {
            packages: crate::brew::previous_updates(),
            date: date(Some(crate::brew::log_path())),
        };
        if !h.packages.is_empty() {
            let _ = h.save();
        }
        h
    }
    pub fn save(&self) -> std::io::Result<()> {
        use std::io::Write;
        let path = Self::path();
        let parent = path.parent().unwrap();
        fs::create_dir_all(parent)?;
        let mut f = tempfile::NamedTempFile::new_in(parent)?;
        f.write_all(&serde_json::to_vec(self)?)?;
        f.persist(path)?;
        Ok(())
    }
}

#[derive(Default)]
pub struct Dashboard {
    pub installing: Option<String>,
    pub title: String,
    pub subtitle: String,
    pub queue: Vec<(Package, Stage)>,
    pub history: History,
    pub busy: bool,
    pub admin: bool,
    pub error: bool,
    pub running: bool,
}

impl Dashboard {
    pub fn begin(&mut self, title: &str, checking: bool) {
        self.installing = None;
        self.title = title.into();
        self.subtitle = if checking {
            "Odświeżam dane Homebrew".into()
        } else {
            "Katalog aplikacji".into()
        };
        self.busy = true;
        self.error = false;
        self.admin = false;
        self.running = false;
    }

    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Scanning => self.subtitle = "Szukam nowszych wersji…".into(),
            Event::Queue(packages) => {
                self.queue = packages
                    .into_iter()
                    .map(|p| {
                        let stage = if p.eligible() {
                            Stage::Waiting
                        } else {
                            Stage::Pinned
                        };
                        (p, stage)
                    })
                    .collect();
                self.running = true;
                self.title = "Aktualizowanie".into();
            }
            Event::Step(i, stage) => {
                if let Some((p, s)) = self.queue.get_mut(i) {
                    *s = stage;
                    let label = match stage {
                        Stage::Fetching => "Pobieram",
                        Stage::Installing => "Instaluję",
                        Stage::Upgrading => "Aktualizuję",
                        Stage::Failed => "Błąd",
                        _ => "Przetworzono",
                    };
                    self.subtitle = format!("{label} · {}", p.name);
                }
            }
            Event::Verifying => self.subtitle = "Sprawdzam zainstalowane wersje…".into(),
        }
    }

    pub fn count(&self) -> (usize, usize) {
        let total = self.queue.iter().filter(|(p, _)| p.eligible()).count();
        let done = self
            .queue
            .iter()
            .filter(|(_, s)| matches!(s, Stage::Processed | Stage::Failed))
            .count();
        (done, total)
    }

    pub fn finish(&mut self, result: &Result<Summary, String>, time: &str) {
        self.running = false;
        self.installing = None;
        self.busy = false;
        let s = match result {
            Ok(s) => s,
            Err(e) => {
                self.title = "Nie udało się sprawdzić".into();
                self.subtitle = e.clone();
                self.error = true;
                self.queue.clear();
                return;
            }
        };
        self.error = s.failed;
        self.admin = s.needs_admin;
        self.queue = s
            .remaining
            .iter()
            .map(|p| {
                let stage = if !p.eligible() {
                    Stage::Pinned
                } else if s
                    .installer_errors
                    .iter()
                    .any(|e| e.starts_with(&format!("{} — ", p.name)))
                {
                    Stage::Failed
                } else {
                    Stage::Waiting
                };
                (p.clone(), stage)
            })
            .collect();
        let (_, total) = self.count();
        self.title = if s.needs_admin {
            "Wymagana autoryzacja".into()
        } else if s.failed {
            "Błąd aktualizacji".into()
        } else if total > 0 {
            format!("Do aktualizacji: {total}")
        } else if !self.queue.is_empty() {
            "Pozostały blokady wersji".into()
        } else {
            "Wszystko aktualne".into()
        };
        self.subtitle = if s.deferred {
            "Instalacja po 10 min bez używania Maca".into()
        } else if s.needs_admin {
            "Dokończ instalację w Terminalu".into()
        } else if s.failed {
            "Szczegóły w dzienniku".into()
        } else {
            format!("Sprawdzono o {time}")
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(pinned: bool) -> Package {
        serde_json::from_value(serde_json::json!({"name":"example","installed_versions":["1"],"current_version":"2","pinned":pinned})).unwrap()
    }
    #[test]
    fn pinned_items_do_not_advance_the_meter() {
        let mut d = Dashboard::default();
        d.apply(Event::Queue(vec![item(true), item(false), item(false)]));
        assert_eq!(d.count(), (0, 2));
        d.apply(Event::Step(1, Stage::Processed));
        d.apply(Event::Step(2, Stage::Installing));
        assert_eq!(d.count(), (1, 2));
        d.apply(Event::Step(2, Stage::Failed));
        assert_eq!(d.count(), (2, 2));
        assert_eq!(d.queue[0].1, Stage::Pinned);
    }
    #[test]
    fn history_never_counts_as_pending() {
        let mut d = Dashboard::default();
        d.history.packages.push(item(false));
        d.finish(
            &Ok(Summary {
                updated: vec![],
                remaining: vec![],
                failed: false,
                needs_admin: false,
                deferred: false,
                installer_errors: vec![],
            }),
            "06:05",
        );
        assert_eq!(d.count(), (0, 0));
        assert_eq!(d.history.packages.len(), 1);
        assert!(!d.busy);
    }
}
