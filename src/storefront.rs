//! Curated labels are hints. Only an available entry in the local catalog can be queued.
use crate::{
    catalog::{self, App, Library, Status},
    i18n as tr,
};
use objc2_foundation::{NSString, NSUserDefaults, ns_string};
use std::collections::BTreeSet;

const CREATIVE: &[&str] = &[
    "krita", "inkscape", "gimp", "blender", "audacity", "kdenlive", "shotcut", "obs",
];
const OFFICE: &[&str] = &[
    "libreoffice",
    "onlyoffice",
    "joplin",
    "thunderbird",
    "zotero",
    "calibre",
    "todoist",
    "trello",
    "slack",
];
const TOOLS: &[&str] = &[
    "iterm2",
    "rectangle",
    "keepingyouawake",
    "maccy",
    "keka",
    "firefox",
    "vlc",
    "iina",
    "bitwarden",
    "signal",
    "visual-studio-code",
];
const OPEN: &[&str] = &[
    "firefox",
    "vlc",
    "iina",
    "rectangle",
    "iterm2",
    "libreoffice",
    "joplin",
    "zotero",
    "calibre",
    "thunderbird",
    "maccy",
    "keepingyouawake",
    "signal",
    "bitwarden",
];

pub fn alternative(token: &str) -> Option<&'static str> {
    Some(match token {
        "krita" | "gimp" => "Photoshop",
        "inkscape" => "Illustrator",
        "blender" => "Cinema 4D",
        "audacity" => "Audition",
        "kdenlive" | "shotcut" => "Premiere Pro",
        "libreoffice" | "onlyoffice" => "Microsoft 365",
        "rectangle" => "Magnet",
        "bitwarden" => "1Password",
        "thunderbird" => "Outlook",
        _ => return None,
    })
}

pub fn filters() -> [&'static str; 9] {
    [
        tr::all_apps(),
        tr::saved_apps(),
        tr::install_queue(),
        tr::free_apps(),
        tr::open_apps(),
        tr::alternatives(),
        tr::creative_apps(),
        tr::office_apps(),
        tr::daily_apps(),
    ]
}

#[derive(Default)]
pub struct Shelf {
    pub favorites: BTreeSet<String>,
    pub queue: Vec<String>,
}
impl Shelf {
    pub fn load() -> Self {
        let favorites = NSUserDefaults::standardUserDefaults()
            .stringForKey(ns_string!("CatalogFavorites"))
            .and_then(|v| serde_json::from_str(&v.to_string()).ok())
            .unwrap_or_default();
        Self {
            favorites,
            ..Default::default()
        }
    }
    pub fn favorite(&mut self, token: &str) {
        if !self.favorites.remove(token) {
            self.favorites.insert(token.into());
        }
        let value = NSString::from_str(&serde_json::to_string(&self.favorites).unwrap());
        // SAFETY: NSString is a property-list value.
        unsafe {
            NSUserDefaults::standardUserDefaults()
                .setObject_forKey(Some(&value), ns_string!("CatalogFavorites"));
        }
    }
    pub fn toggle(&mut self, app: &App) {
        if app.status != Status::Available {
            return;
        }
        if let Some(i) = self.queue.iter().position(|t| t == &app.token) {
            self.queue.remove(i);
        } else {
            self.queue.push(app.token.clone());
        }
    }
    pub fn reconcile(&mut self, lib: &Library) {
        if self.queue.is_empty() {
            return;
        }
        let available: std::collections::HashSet<_> = lib
            .apps
            .iter()
            .filter(|a| a.status == Status::Available)
            .map(|a| &a.token)
            .collect();
        self.queue.retain(|t| available.contains(t));
    }
    pub fn matches(&self, index: isize, t: &str) -> bool {
        let open = CREATIVE.contains(&t) || OPEN.contains(&t);
        match index {
            1 => self.favorites.contains(t),
            2 => self.queue.iter().any(|q| q == t),
            3 => {
                open || [
                    "keka",
                    "google-chrome",
                    "visual-studio-code",
                    "onlyoffice",
                    "appcleaner",
                ]
                .contains(&t)
            }
            4 => open,
            5 => alternative(t).is_some(),
            6 => CREATIVE.contains(&t),
            7 => OFFICE.contains(&t),
            8 => TOOLS.contains(&t),
            _ => true,
        }
    }
}

pub fn run(batch: Vec<App>, progress: impl FnMut(String, String)) -> String {
    process(
        &batch,
        progress,
        catalog::inventory,
        catalog::install_queued,
    )
}
fn process(
    batch: &[App],
    mut progress: impl FnMut(String, String),
    mut inventory: impl FnMut() -> Result<Library, String>,
    mut install: impl FnMut(&App) -> Result<String, String>,
) -> String {
    let mut failures = vec![];
    for (i, app) in batch.iter().enumerate() {
        progress(
            app.token.clone(),
            format!("{}/{} · {}", i + 1, batch.len(), app.name),
        );
        let result = inventory().and_then(|lib| {
            let fresh = lib
                .apps
                .iter()
                .find(|a| {
                    app.status == Status::Available
                        && a.token == app.token
                        && a.version == app.version
                        && a.status == Status::Available
                })
                .ok_or(tr::changed())?;
            install(fresh)
        });
        if let Err(e) = result {
            failures.push(format!("{} · {e}", app.name));
        }
    }
    let summary = tr::queue_result(batch.len() - failures.len(), batch.len());
    if failures.is_empty() {
        summary
    } else {
        format!("{summary} · {}", failures.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_licenses_are_not_classified() {
        let s = Shelf::default();
        assert!(!s.matches(3, "unknown") && !s.matches(4, "unknown"));
        assert!(s.matches(3, "google-chrome") && !s.matches(4, "google-chrome"));
        assert!(s.matches(4, "krita") && s.matches(5, "krita") && s.matches(6, "krita"));
        assert!(s.matches(7, "libreoffice") && s.matches(8, "rectangle"));
    }

    fn sample() -> Library {
        let index=serde_json::from_str(r#"{"metadata":{"generated_at":1},"casks":{"krita":{"names":["Krita"],"version":"1.0","tap_string":"homebrew/cask","raw_artifacts":[[":app",["Krita.app"]]]}}}"#).unwrap();
        catalog::build(index, Default::default(), &[])
    }
    #[test]
    fn queue_toggle_and_reconciliation() {
        let mut lib = sample();
        let mut s = Shelf::default();
        s.toggle(&lib.apps[0]);
        assert!(s.matches(2, "krita"));
        s.toggle(&lib.apps[0]);
        assert!(s.queue.is_empty());
        s.toggle(&lib.apps[0]);
        lib.apps[0].status = Status::Adopt;
        s.reconcile(&lib);
        s.toggle(&lib.apps[0]);
        assert!(s.queue.is_empty());
    }
    #[test]
    fn queue_skips_changes_and_continues_after_failure() {
        let app = sample().apps.remove(0);
        let mut changed = app.clone();
        changed.version = "0".into();
        let mut calls = 0;
        let mut events = vec![];
        let summary = process(
            &[changed, app.clone(), app],
            |_, e| events.push(e),
            || Ok(sample()),
            |_| {
                calls += 1;
                if calls == 1 {
                    Err("offline".into())
                } else {
                    Ok(String::new())
                }
            },
        );
        assert_eq!(calls, 2);
        assert_eq!(events.len(), 3);
        assert!(summary.starts_with(&tr::queue_result(1, 3)) && summary.contains("offline"));
    }
}
