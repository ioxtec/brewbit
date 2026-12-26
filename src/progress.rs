use crate::brew::{Package, Summary};
use crate::i18n as tr;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    Running,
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
    Sources,
    SecurityProgress(String),
    SourceUpdate(String),
    QueuedInstall(String, String),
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
    pub sources: crate::sources::Report,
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
            tr::refresh_brew().into()
        } else {
            tr::app_catalog().into()
        };
        self.busy = true;
        self.error = false;
        self.admin = false;
        self.running = false;
    }

    pub fn apply(&mut self, event: Event) {
        match event {
            Event::QueuedInstall(token, name) => {
                self.installing = Some(token);
                self.subtitle = tr::installing_app(&name);
            }
            Event::SourceUpdate(name) => {
                self.subtitle = tr::installing_app(&name);
            }
            Event::Sources => {
                self.running = false;
                self.title = tr::sources_title().into();
                self.subtitle = tr::sources_scanning().into();
            }
            Event::SecurityProgress(text) => self.subtitle = text,
            Event::Scanning => self.subtitle = tr::looking().into(),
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
                self.title = tr::updating().into();
            }
            Event::Step(i, stage) => {
                if let Some((p, s)) = self.queue.get_mut(i) {
                    *s = stage;
                    let label = match stage {
                        Stage::Running => tr::running_app(),
                        Stage::Fetching => tr::fetching(),
                        Stage::Installing => tr::installing(),
                        Stage::Upgrading => tr::upgrading(),
                        Stage::Failed => tr::error(),
                        _ => tr::processed(),
                    };
                    self.subtitle = format!("{label} · {}", p.name);
                }
            }
            Event::Verifying => self.subtitle = tr::verifying().into(),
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
                self.title = tr::check_failed().into();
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
                } else if !p.waiting_for.is_empty() {
                    Stage::Running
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
        let total = total + self.sources.updates.len();
        self.title = if s.needs_admin {
            tr::auth_required().into()
        } else if s.failed {
            tr::update_failed().into()
        } else if total > 0 {
            tr::pending(total)
        } else if !self.queue.is_empty() {
            tr::pinned_left().into()
        } else if !self.sources.notes.is_empty() {
            tr::sources_partial().into()
        } else {
            tr::current().into()
        };
        self.subtitle = if let Some(reason) = s.deferred {
            use crate::brew::Wait;
            match reason {
                Wait::Idle => tr::waiting_idle().into(),
                Wait::Power => tr::waiting_power().into(),
                Wait::Running => tr::running_app().into(),
                Wait::Presentation => tr::presentation().into(),
                Wait::Night(start, end) => {
                    format!("{} {start:02}:00–{end:02}:00", tr::waiting_night())
                }
            }
        } else if s.needs_admin {
            tr::finish_terminal().into()
        } else if s.failed {
            tr::details().into()
        } else {
            tr::checked(time)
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
                deferred: None,
                installer_errors: vec![],
            }),
            "06:05",
        );
        assert_eq!(d.count(), (0, 0));
        assert_eq!(d.history.packages.len(), 1);
        assert!(!d.busy);
    }
}
