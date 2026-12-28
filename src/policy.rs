//! Package rules are local to Brewbit. Homebrew's own pins always win.
use crate::{brew::Package, catalog::SignedIndex, i18n as tr};
use objc2_foundation::{NSString, NSUserDefaults, ns_string};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    name: String,
    cask: bool,
    version: Option<String>,
}
impl Rule {
    pub fn new(p: &Package, skip: bool) -> Self {
        Self {
            name: p.name.clone(),
            cask: p.is_app(),
            version: skip.then(|| p.current_version.clone()),
        }
    }
    pub fn external(u: &crate::sources::Update, skip: bool) -> Self {
        Self {
            name: format!("app:{}", u.bundle),
            cask: true,
            version: skip.then(|| u.latest.clone()),
        }
    }
    pub fn excludes(&self, u: &crate::sources::Update) -> bool {
        self.name.strip_prefix("app:") == Some(u.bundle.as_str())
            && self.version.as_ref().is_none_or(|v| v == &u.latest)
    }
    pub fn matches(&self, p: &Package) -> bool {
        self.name == p.name
            && self.cask == p.is_app()
            && self
                .version
                .as_ref()
                .is_none_or(|v| v == &p.current_version)
    }
    pub fn title(&self) -> String {
        if let Some(id) = self.name.strip_prefix("app:") {
            return format!(
                "{} · {}",
                id,
                self.version.as_deref().unwrap_or(tr::pinned())
            );
        }
        let kind = if self.cask { "cask" } else { "formula" };
        format!(
            "{} · {} · {}",
            self.name,
            kind,
            self.version.as_deref().unwrap_or(tr::pinned())
        )
    }
}
pub fn rules() -> Result<Vec<Rule>, String> {
    let d = NSUserDefaults::standardUserDefaults();
    let Some(value) = d.stringForKey(ns_string!("PackageRules")) else {
        return Ok(vec![]);
    };
    serde_json::from_str(&value.to_string()).map_err(|e| e.to_string())
}
pub fn skip_restored(bundle: &str, version: &str) {
    let rule = Rule {
        name: format!("app:{bundle}"),
        cask: true,
        version: Some(version.into()),
    };
    if rules().is_ok_and(|list| !list.contains(&rule)) {
        toggle(rule)
    }
}
pub fn toggle(rule: Rule) {
    let Ok(mut list) = rules() else { return };
    if list.contains(&rule) {
        list.retain(|r| r != &rule)
    } else {
        list.push(rule)
    }
    // SAFETY: NSString is a property-list value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(&serde_json::to_string(&list).unwrap())),
            ns_string!("PackageRules"),
        );
    }
}

pub(crate) fn normalized(name: &str) -> String {
    name.trim_end_matches(".app")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
pub fn names(p: &Package, index: Option<&SignedIndex>) -> Vec<String> {
    if !p.is_app() {
        return vec![];
    }
    let token = p.name.rsplit('/').next().unwrap_or_default();
    let mut names = vec![
        normalized(token),
        normalized(token.trim_end_matches("-app")),
    ];
    if let Some(entry) = index.and_then(|i| i.index.casks.get(token)) {
        if let Some(file) = entry.app() {
            names.push(normalized(file))
        }
        names.extend(entry.names.iter().map(|n| normalized(n)));
    }
    names
}
pub fn running(names: &[String]) -> bool {
    if names.is_empty() {
        return false;
    }
    let apps = objc2_app_kit::NSWorkspace::sharedWorkspace().runningApplications();
    (0..apps.count()).any(|i| {
        let app = apps.objectAtIndex(i);
        app.bundleURL()
            .and_then(|u| u.lastPathComponent())
            .is_some_and(|s| names.contains(&normalized(&s.to_string())))
            || app
                .localizedName()
                .is_some_and(|s| names.contains(&normalized(&s.to_string())))
    })
}

pub fn transient(stderr: &[u8]) -> bool {
    let msg = String::from_utf8_lossy(stderr).to_ascii_lowercase();
    [
        "timed out",
        "connection reset",
        "could not resolve host",
        "temporary failure",
        "failed to connect",
        "http 503",
        "error: 503",
        "error: 429",
        "network is unreachable",
    ]
    .iter()
    .any(|m| msg.contains(m))
}

pub fn backoff(attempt: usize) -> Option<std::time::Duration> {
    [5, 15, 45]
        .get(attempt)
        .map(|minutes| std::time::Duration::from_secs(minutes * 60))
}
#[test]
fn retry_limit() {
    assert_eq!(backoff(0).unwrap().as_secs(), 300);
    assert_eq!(backoff(2).unwrap().as_secs(), 2700);
    assert_eq!(backoff(3), None);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_skip_and_persistent_pin() {
        let mut p: Package = serde_json::from_str(
            r#"{"name":"foo","installed_versions":["1"],"current_version":"2,3"}"#,
        )
        .unwrap();
        let pin = Rule::new(&p, false);
        let skip = Rule::new(&p, true);
        assert!(skip.matches(&p));
        p.current_version = "2,4".into();
        assert!(!skip.matches(&p));
        assert!(pin.matches(&p));
        assert_eq!(normalized("Google Chrome.app"), normalized("google-chrome"));
    }
    #[test]
    fn network_only() {
        assert!(transient(b"Connection timed out"));
        assert!(!transient(b"sudo: a password is required"));
        assert!(!transient(b"SHA256 mismatch"));
    }
}
