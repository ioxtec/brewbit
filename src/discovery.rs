//! Discovery data is display-only and never supplies install targets.
use crate::catalog::{App, Library};
use crate::i18n as tr;
use std::{collections::HashMap, fs, process::Command, time::SystemTime};

pub type Ranks = HashMap<String, usize>;
pub type Recent = HashMap<String, u64>;
const MONTH: u64 = 30 * 86400;

pub fn sections() -> [(&'static str, &'static str); 13] {
    [
        (tr::discover(), "sparkles"),
        (tr::popular(), "chart.bar.fill"),
        (tr::recent_apps(), "clock"),
        (tr::installed(), "square.grid.2x2"),
        (tr::pending_apps(), "arrow.down.circle"),
        (tr::suggestions(), "arrow.triangle.swap"),
        (tr::development(), "chevron.left.forwardslash.chevron.right"),
        (tr::design(), "paintbrush"),
        (tr::media(), "play.rectangle"),
        (tr::network(), "globe"),
        (tr::productivity(), "checkmark.circle"),
        (tr::utilities(), "wrench.and.screwdriver"),
        (tr::other_apps(), "ellipsis.circle"),
    ]
}
pub fn category(description: &str) -> usize {
    let text = description.to_lowercase();
    let groups: &[&[&str]] = &[
        &[
            "developer",
            "development",
            "code editor",
            "programming",
            "database",
            "terminal",
            "debugger",
            "compiler",
            "git client",
            "command-line",
            "ide for",
        ],
        &[
            "design",
            "drawing",
            "image editor",
            "photo",
            "graphics",
            "illustration",
            "vector",
            "3d model",
            "font ",
        ],
        &[
            "music",
            "video",
            "audio",
            "streaming",
            "podcast",
            "media player",
            "movie",
            "sound",
        ],
        &[
            "browser", "web ", "email", "messag", "chat", "vpn", "network", "internet", "download",
            "torrent",
        ],
        &[
            "productivity",
            "task",
            "notes",
            "calendar",
            "writing",
            "office",
            "document",
            "markdown",
            "to-do",
            "pdf",
            "time tracking",
        ],
        &[
            "utility",
            "utilities",
            "system",
            "monitor",
            "keyboard",
            "window",
            "manager",
            "macos",
            "files",
            "backup",
            "password",
            "tool",
            "clipboard",
            "menu bar",
        ],
    ];
    6 + groups
        .iter()
        .position(|g| g.iter().any(|k| text.contains(k)))
        .unwrap_or(groups.len())
}

pub fn fetch(url: &str, limit: usize) -> Option<Vec<u8>> {
    let result = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "-fs",
            "--proto",
            "=https",
            "--max-time",
            "6",
            "--max-filesize",
            &limit.to_string(),
            "-A",
            "Brewbit/0.4",
            url,
        ])
        .output()
        .ok()?;
    (result.status.success() && result.stdout.len() <= limit).then_some(result.stdout)
}
pub fn popular() -> Option<Ranks> {
    let data = fetch(
        "https://formulae.brew.sh/api/analytics/cask-install/30d.json",
        4_000_000,
    )?;
    let value: serde_json::Value = serde_json::from_slice(&data).ok()?;
    let ranks: Ranks = value["items"]
        .as_array()?
        .iter()
        .filter_map(|v| {
            Some((
                v["cask"].as_str()?.to_owned(),
                v["number"].as_u64()? as usize,
            ))
        })
        .collect();
    (!ranks.is_empty()).then_some(ranks)
}

fn snapshot<'a>(tokens: impl Iterator<Item = &'a str>, old: Option<&Recent>, now: u64) -> Recent {
    tokens
        .map(|token| {
            let first = old.map_or(0, |map| map.get(token).copied().unwrap_or(now));
            (token.to_owned(), first)
        })
        .collect()
}
pub fn record(lib: &Library) -> Recent {
    let Some(home) = std::env::var_os("HOME") else {
        return Recent::new();
    };
    let dir = std::path::PathBuf::from(home).join("Library/Application Support/Brewbit");
    let path = dir.join("catalog-seen.json");
    let old: Option<Recent> = fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut map = snapshot(
        lib.apps
            .iter()
            .filter(|a| a.status != crate::catalog::Status::Standalone && !a.version.is_empty())
            .map(|a| a.token.as_str()),
        old.as_ref(),
        now,
    );
    if !map.is_empty()
        && old.as_ref() != Some(&map)
        && fs::create_dir_all(&dir).is_ok()
        && let Ok(mut file) = tempfile::NamedTempFile::new_in(&dir)
        && serde_json::to_writer(&mut file, &map).is_ok()
    {
        let _ = file.persist(path);
    }
    map.retain(|_, t| *t > 0 && now.saturating_sub(*t) < MONTH);
    map
}

pub fn repo(url: &str) -> Option<String> {
    let mut parts = url.strip_prefix("https://github.com/")?.split('/');
    let owner = parts.next()?;
    let name = parts.next()?.trim_end_matches(".git");
    let valid = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    (valid(owner) && valid(name)).then(|| format!("{owner}/{name}"))
}

pub fn arch(dep: &serde_json::Value, url: &str) -> &'static str {
    let u = url.to_ascii_lowercase();
    match dep[":arch"].as_str() {
        Some(":arm64") => "Apple Silicon",
        Some(":x86_64") => "Intel",
        _ if u.contains("universal") => "Universal",
        _ if u.contains("arm64") || u.contains("aarch64") => "Apple Silicon",
        _ if u.contains("x86_64") || u.contains("x64") => "Intel",
        _ => tr::missing_info(),
    }
}
pub fn narrow(
    ids: &mut Vec<usize>,
    apps: &[App],
    section: usize,
    ranks: &Ranks,
    recent: &Recent,
    updates: &HashMap<String, String>,
) {
    match section {
        1 => {
            let mut available = apps
                .iter()
                .filter_map(|app| ranks.get(&app.token).copied())
                .collect::<Vec<_>>();
            available.sort_unstable();
            let cutoff = available.get(99).copied().unwrap_or(usize::MAX);
            ids.retain(|i| ranks.get(&apps[*i].token).is_some_and(|r| *r <= cutoff));
            ids.sort_by_key(|i| ranks[&apps[*i].token]);
        }
        2 => {
            ids.retain(|i| recent.contains_key(&apps[*i].token));
            ids.sort_by_key(|i| std::cmp::Reverse(recent[&apps[*i].token]));
        }
        4 => ids.retain(|i| updates.contains_key(&apps[*i].token)),
        6.. => ids.retain(|i| apps[*i].category == section),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn baseline_is_not_new() {
        let baseline = snapshot(["a"].into_iter(), None, 10);
        let next = snapshot(["a", "b"].into_iter(), Some(&baseline), 20);
        assert_eq!(next["a"], 0);
        assert_eq!(next["b"], 20);
    }
    #[test]
    fn github_hosts_and_paths() {
        assert_eq!(
            repo("https://github.com/org/app/releases").as_deref(),
            Some("org/app")
        );
        for bad in [
            "https://github.com.fake/foo/bar",
            "https://github.com/../app",
            "https://github.com/a/b?c",
        ] {
            assert_eq!(repo(bad), None);
        }
    }
    #[test]
    fn sections_classify_specific_terms_first() {
        assert_eq!(category("Video editing tool"), 8);
        assert_eq!(category("Code editor"), 6);
        assert_eq!(category(""), 12);
    }
}
