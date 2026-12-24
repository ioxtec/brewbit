//! Read a small declarative Brewfile subset. Never evaluate Ruby from a shared file.
use crate::{
    cleanup::{Result, brew_output},
    i18n as tr,
};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Write},
    path::Path,
};

const LIMIT: u64 = 512 * 1024;
const MAX_PACKAGES: usize = 4096;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Package {
    cask: bool,
    name: String,
}

impl Package {
    fn new(cask: bool, name: &str) -> Option<Self> {
        let parts = name.split('/');
        if name.len() > 255
            || !matches!(parts.clone().count(), 1 | 3)
            || name.ends_with(".rb")
            || !parts.into_iter().all(|part| {
                part.starts_with(|c: char| c.is_ascii_alphanumeric())
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.+@".contains(&b))
            })
        {
            return None;
        }
        Some(Self {
            cask,
            name: name.into(),
        })
    }

    fn flag(&self) -> &'static str {
        if self.cask { "--cask" } else { "--formula" }
    }
    pub fn line(&self) -> String {
        let kind = if self.cask { "cask" } else { "brew" };
        format!("{kind} \"{}\"", self.name)
    }
}

fn inventory() -> Result<BTreeSet<Package>> {
    let mut packages = BTreeSet::new();
    for (cask, flag) in [(false, "--formula"), (true, "--cask")] {
        for name in brew_output(&["list", flag, "--full-name"])?.lines() {
            packages.insert(Package::new(cask, name).ok_or_else(|| tr::invalid_entry(name))?);
        }
    }
    Ok(packages)
}

fn parse(text: &str) -> Result<BTreeSet<Package>> {
    let mut packages = BTreeSet::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let entry = line
            .split_once(char::is_whitespace)
            .and_then(|(kind, name)| {
                let cask = match kind {
                    "brew" => false,
                    "cask" => true,
                    _ => return None,
                };
                Package::new(cask, name.trim().strip_prefix('"')?.strip_suffix('"')?)
            });
        packages.insert(entry.ok_or_else(|| tr::bad_line(n + 1))?);
        if packages.len() > MAX_PACKAGES {
            return Err(tr::file_limit().into());
        }
    }
    Ok(packages)
}

fn write_list(path: &Path, packages: &BTreeSet<Package>) -> Result<()> {
    if packages.is_empty() {
        return Err(tr::empty_list().into());
    }
    let mut text = String::from("# Brewbit · Homebrew\n");
    for package in packages {
        text.push_str(&package.line());
        text.push('\n');
    }
    if packages.len() > MAX_PACKAGES || text.len() as u64 > LIMIT {
        return Err(tr::file_limit().into());
    }
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))
        .map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn export(path: &Path) -> Result<String> {
    let packages = inventory()?;
    write_list(path, &packages)?;
    Ok(tr::exported(packages.len(), path.display()))
}

pub fn missing(path: &Path) -> Result<Vec<Package>> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err(tr::empty_list().into());
    }
    let mut text = String::new();
    file.take(LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > LIMIT {
        return Err(tr::file_limit().into());
    }
    let packages = parse(&text)?;
    if packages.is_empty() {
        return Err(tr::empty_list().into());
    }
    Ok(packages.difference(&inventory()?).cloned().collect())
}

pub fn restore(selected: Vec<Package>) -> Result<String> {
    let mut entries = Vec::new();
    let summary = install_missing(selected, &inventory()?, |args| {
        let start = std::time::Instant::now();
        let result = brew_output(args);
        entries.push(crate::activity::Entry::new(
            crate::activity::Kind::Install,
            args[2],
            "",
            start,
            result.is_ok(),
        ));
        result
    });
    crate::activity::record(entries);
    Ok(summary)
}

fn install_missing(
    selected: Vec<Package>,
    installed: &BTreeSet<Package>,
    mut run: impl FnMut(&[&str]) -> Result<String>,
) -> String {
    let mut count = 0;
    let mut errors = Vec::new();
    for package in selected {
        if installed.contains(&package) {
            continue;
        }
        match run(&["install", package.flag(), &package.name]) {
            Ok(_) => count += 1,
            Err(error) => errors.push(format!("{} — {}", package.name, error)),
        }
    }
    let mut summary = tr::restored(count, errors.len());
    for error in errors.iter().take(3) {
        summary.push_str(&format!(
            "\n\n{}",
            error.chars().take(180).collect::<String>()
        ));
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a Mac with Homebrew packages installed"]
    fn local_inventory_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Brewfile");
        export(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        println!("Exported {} packages", parse(&text).unwrap().len());
        assert!(missing(&path).unwrap().is_empty());
        std::fs::write(
            &path,
            format!("{text}cask \"brewbit-migration-test-fixture\"\n"),
        )
        .unwrap();
        assert_eq!(
            missing(&path).unwrap(),
            vec![Package::new(true, "brewbit-migration-test-fixture").unwrap()]
        );
    }

    #[test]
    fn restore_skips_installed_and_continues_after_failure() {
        let installed = parse(r#"brew "git""#).unwrap();
        let selected = parse("brew \"git\"\nbrew \"node@22\"\ncask \"org/tools/app\"").unwrap();
        let mut calls = vec![];
        let summary = install_missing(selected.into_iter().collect(), &installed, |args| {
            calls.push(args.join(" "));
            if calls.len() == 1 {
                Err("fixture error".into())
            } else {
                Ok(String::new())
            }
        });
        assert_eq!(
            calls,
            ["install --formula node@22", "install --cask org/tools/app"]
        );
        assert!(summary.starts_with(&tr::restored(1, 1)));
        assert!(summary.contains("fixture error"));
    }

    #[test]
    fn round_trip_preserves_kind_and_tap() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Brewfile");
        let packages = parse("# note\nbrew \"node@22\"\ncask \"org/tools/my-app\"\nbrew \"node@22\"\ncask \"node@22\"").unwrap();
        assert_eq!(packages.len(), 3);
        write_list(&path, &packages).unwrap();
        assert_eq!(
            parse(&std::fs::read_to_string(path).unwrap()).unwrap(),
            packages
        );
    }
    #[test]
    fn rejects_executable_or_unsupported_entries() {
        for entry in [
            "system('id')",
            "tap \"abc/def\"",
            "brew \"--force\"",
            "brew \"a/../b\"",
            "cask \"a.rb\"",
            "brew \"#{cmd}\"",
            "brew \"a\"; exit",
            "brew \"a b\"",
            "brew \"/tmp/file\"",
        ] {
            assert!(parse(&format!("brew \"git\"\n{entry}")).is_err());
        }
    }
    #[test]
    fn empty_export_does_not_replace_backup() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), "original").unwrap();
        assert!(write_list(file.path(), &BTreeSet::new()).is_err());
        assert_eq!(std::fs::read_to_string(file.path()).unwrap(), "original");
    }
}
