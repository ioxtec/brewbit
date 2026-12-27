use crate::brew;
use crate::i18n as tr;
use brewbit_installer::catalog::{self, Index, token_ok};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
};

pub struct SignedIndex {
    pub bytes: Vec<u8>,
    pub index: Index,
}

impl SignedIndex {
    pub fn load() -> Result<Self, String> {
        let dir = env::var_os("HOMEBREW_CACHE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env::var_os("HOME").unwrap_or_default())
                    .join("Library/Caches/Homebrew")
            })
            .join("api/internal");
        let mut files = fs::read_dir(dir)
            .map_err(|_| tr::missing_catalog())?
            .flatten()
            .filter(|f| {
                f.file_name()
                    .to_string_lossy()
                    .ends_with(".jws.json.payload")
                    && f.metadata().is_ok_and(|m| m.len() <= catalog::LIMIT as u64)
            })
            .collect::<Vec<_>>();
        files.sort_by_key(|f| std::cmp::Reverse(f.metadata().ok().and_then(|m| m.modified().ok())));
        for file in files {
            if let Ok(bytes) = fs::read(file.path())
                && let Ok(index) = catalog::verify(&bytes)
            {
                return Ok(Self { bytes, index });
            }
        }
        Err(tr::invalid_catalog().into())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Available,
    Installed,
    Adopt,
    Local,
    Standalone,
}

#[derive(Clone)]
pub struct App {
    pub token: String,
    pub repo: Option<String>,
    pub architecture: &'static str,
    pub category: usize,
    pub name: String,
    pub version: String,
    pub desc: String,
    pub homepage: String,
    pub status: Status,
    pub local_path: Option<PathBuf>,
    search: String,
}

#[derive(Default)]
pub struct Library {
    pub apps: Vec<App>,
    pub recent: crate::discovery::Recent,
    pub suggestions: usize,
    pub installed: usize,
}

pub(crate) fn local_apps(roots: &[PathBuf]) -> HashMap<String, Vec<PathBuf>> {
    let mut found: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for dir in roots {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.path().extension().is_some_and(|s| s == "app") && entry.path().is_dir() {
                found
                    .entry(entry.file_name().to_string_lossy().to_lowercase())
                    .or_default()
                    .push(entry.path());
            }
        }
    }
    found
}

fn adoptable(path: &Path) -> bool {
    !path.is_symlink()
        && path.join("Contents/Info.plist").is_file()
        && !path.join("Contents/_MASReceipt/receipt").exists()
}

pub fn load() -> Result<Library, String> {
    let mut lib = inventory()?;
    lib.recent = crate::discovery::record(&lib);
    Ok(lib)
}

pub fn inventory() -> Result<Library, String> {
    let signed = SignedIndex::load()?;
    let list = brew::command()?
        .args(["list", "--cask", "-1"])
        .output()
        .map_err(|e| e.to_string())?;
    if !list.status.success() {
        return Err(tr::read_apps().into());
    }
    let installed = String::from_utf8_lossy(&list.stdout)
        .lines()
        .map(str::to_owned)
        .collect();
    let roots = [
        PathBuf::from("/Applications"),
        PathBuf::from(env::var_os("HOME").unwrap_or_default()).join("Applications"),
    ];
    Ok(build(signed.index, installed, &roots))
}

pub(crate) fn build(index: Index, mut installed: HashSet<String>, roots: &[PathBuf]) -> Library {
    let local = local_apps(roots);
    let managed_names: HashSet<_> = installed
        .iter()
        .filter_map(|t| index.casks.get(t)?.app().map(str::to_lowercase))
        .collect();
    let mut choices = HashMap::new();
    for (token, c) in &index.casks {
        if c.available()
            && !token.contains('@')
            && let Some(file) = c.app()
        {
            *choices.entry(file.to_lowercase()).or_insert(0usize) += 1;
        }
    }
    let mut lib = Library {
        installed: installed.len(),
        ..Default::default()
    };
    for (token, c) in index.casks {
        let known = installed.remove(&token);
        if !token_ok(&token) || (!known && !c.available()) {
            continue;
        }
        let name = c.names.first().cloned().unwrap_or_else(|| token.clone());
        let file = c.app().unwrap_or_default().to_lowercase();
        let directory = local
            .get(&file)
            .or_else(|| {
                known
                    .then(|| local.get(&format!("{}.app", name.to_lowercase())))
                    .flatten()
            })
            .filter(|paths| paths.len() == 1)
            .map(|paths| paths[0].clone());
        let status = if known {
            Status::Installed
        } else if let Some(paths) = local.get(&file) {
            let path = &paths[0];
            if paths.len() == 1
                && !managed_names.contains(&file)
                && choices.get(&file) == Some(&1)
                && !token.contains('@')
                && c.raw_artifacts.iter().filter(|a| a[0] == ":app").count() == 1
                && c.artifact(":pkg").is_none()
                && c.artifact(":installer").is_none()
                && adoptable(path)
            {
                lib.suggestions += 1;
                Status::Adopt
            } else {
                Status::Local
            }
        } else {
            Status::Available
        };
        let search = format!("{} {}", token, c.names.join(" ")).to_lowercase();
        let url = c
            .url_args
            .first()
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        lib.apps.push(App {
            repo: crate::discovery::repo(url)
                .or_else(|| c.homepage.as_deref().and_then(crate::discovery::repo)),
            architecture: crate::discovery::arch(&c.depends_on_args, url),
            category: crate::discovery::category(c.desc.as_deref().unwrap_or_default()),
            token,
            name,
            version: c.version,
            desc: c.desc.unwrap_or_default(),
            homepage: c.homepage.unwrap_or_default(),
            status,
            local_path: directory,
            search,
        });
    }
    for token in installed {
        lib.apps.push(App {
            repo: None,
            architecture: tr::missing_info(),
            category: 12,
            search: token.to_lowercase(),
            name: token.clone(),
            token,
            version: String::new(),
            desc: tr::external().into(),
            homepage: String::new(),
            status: Status::Installed,
            local_path: None,
        });
    }
    // Add physical bundles only to Installed. Keep adoption and catalog entries separate.
    let managed: HashSet<_> = lib
        .apps
        .iter()
        .filter(|a| a.status == Status::Installed)
        .filter_map(|a| a.local_path.clone())
        .collect();
    for path in local.into_values().flatten() {
        if managed.contains(&path) || path.is_symlink() {
            continue;
        }
        if let Some(app) = standalone(path) {
            lib.apps.push(app);
            lib.installed += 1;
        }
    }
    lib
}

pub(crate) fn standalone(path: PathBuf) -> Option<App> {
    let file = path.join("Contents/Info.plist");
    if file.is_symlink() || !file.is_file() || file.metadata().ok()?.len() > 2_000_000 {
        return None;
    }
    let info = plist::Value::from_file(file).ok()?.into_dictionary()?;
    let field = |key: &str| info.get(key)?.as_string();
    let token = field("CFBundleIdentifier")?.to_owned();
    let name = path.file_stem()?.to_str()?.to_owned();
    let version = field("CFBundleShortVersionString")
        .or_else(|| field("CFBundleVersion"))
        .unwrap_or_default()
        .to_owned();
    let source = if path.join("Contents/_MASReceipt/receipt").is_file() {
        "App Store"
    } else {
        tr::local()
    };
    Some(App {
        search: format!("{name} {token} {source}").to_lowercase(),
        token,
        name,
        version,
        desc: source.into(),
        local_path: Some(path),
        repo: None,
        architecture: tr::missing_info(),
        category: 12,
        homepage: String::new(),
        status: Status::Standalone,
    })
}

impl Library {
    pub fn results(&self, query: &str, status: Option<Status>) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let mut ids = self
            .apps
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                let visible = match status {
                    Some(Status::Installed) => {
                        matches!(a.status, Status::Installed | Status::Standalone)
                    }
                    Some(s) => a.status == s,
                    None => a.status != Status::Standalone,
                };
                visible && a.search.contains(&q)
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if status == Some(Status::Installed) {
            ids.sort_by_cached_key(|&i| self.apps[i].name.to_lowercase());
        }
        if !q.is_empty() {
            ids.sort_by_key(|&i| {
                let a = &self.apps[i];
                if a.token == q || a.name.to_lowercase() == q {
                    0
                } else if a.search.starts_with(&q) {
                    1
                } else {
                    2
                }
            });
        }
        ids
    }
}

pub fn install(app: &App) -> Result<String, String> {
    install_recorded(app, true)
}
pub fn install_queued(app: &App) -> Result<String, String> {
    if app.status != Status::Available {
        return Err(tr::unavailable().into());
    }
    install_recorded(app, false)
}
fn install_recorded(app: &App, interactive: bool) -> Result<String, String> {
    use crate::activity::{Entry, Kind, Status};
    let start = std::time::Instant::now();
    let mut external = false;
    let result = install_inner(app, &mut external, interactive);
    let mut entry = Entry::new(
        Kind::Install,
        &app.token,
        &app.version,
        start,
        result.is_ok(),
    );
    if external && result.is_ok() {
        entry.status = Status::Unverified;
    }
    entry.save();
    result
}

fn install_inner(app: &App, external: &mut bool, interactive: bool) -> Result<String, String> {
    if !token_ok(&app.token) || !matches!(app.status, Status::Available | Status::Adopt) {
        return Err(tr::unavailable().into());
    }
    let mut cmd = brew::command()?;
    cmd.args(["install", "--cask"]);
    if app.status == Status::Adopt {
        let path = app
            .local_path
            .as_ref()
            .filter(|p| adoptable(p))
            .ok_or(tr::changed())?;
        let dir = path.parent().ok_or(tr::missing_dir())?;
        cmd.arg("--adopt")
            .arg(format!("--appdir={}", dir.display()));
    }
    let output = cmd
        .arg(format!("homebrew/cask/{}", app.token))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    let authorization = app.status == Status::Available && brew::requires_admin(&output.stderr);
    let path = brew::log_path().with_file_name("Brewbit-install.log");
    let _ = fs::write(&path, [output.stdout, output.stderr].concat());
    if authorization && !output.status.success() {
        if !interactive {
            return Err(tr::auth_required().into());
        }
        *external = true;
        return interactive_install(&app.token).map_err(|e| e.to_string());
    }
    if !output.status.success() {
        return Err(if app.status == Status::Adopt {
            tr::adopt_error()
        } else {
            tr::install_error()
        }
        .into());
    }
    Ok(tr::managed(&app.name))
}

// Only a user-confirmed first installation can enter this path. The privileged
// update service deliberately refuses to install a new product.
fn interactive_install(token: &str) -> std::io::Result<String> {
    use std::{io::Write, os::unix::fs::PermissionsExt, process::Command};
    if !token_ok(token) {
        return Err(std::io::Error::other(tr::invalid_name()));
    }
    let mut job = tempfile::Builder::new()
        .prefix("Brewbit-")
        .suffix(".command")
        .tempfile()?;
    writeln!(job, "#!/bin/bash")?;
    writeln!(job, r#"/bin/rm -f -- "$0""#)?;
    writeln!(
        job,
        "export PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
    )?;
    writeln!(job, "exec brew install --cask 'homebrew/cask/{token}'")?;
    job.as_file()
        .set_permissions(fs::Permissions::from_mode(0o700))?;
    let path = job.into_temp_path();
    if !Command::new("/usr/bin/open")
        .args(["-b", "com.apple.Terminal"])
        .arg(&path)
        .status()?
        .success()
    {
        return Err(std::io::Error::other(tr::cannot_open()));
    }
    path.keep().map_err(|e| e.error)?;
    Ok(tr::first_install().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    fn fixture() -> (TempDir, Index) {
        let dir = tempfile::tempdir().unwrap();
        let contents = dir.path().join("Sample.app/Contents");
        fs::create_dir_all(&contents).unwrap();
        fs::write(contents.join("Info.plist"), "sample").unwrap();
        let index=serde_json::from_value(json!({"metadata":{"generated_at":1},"casks":{
            "sample":{"names":["Sample Player"],"version":"1.0","tap_string":"homebrew/cask","raw_artifacts":[[":app",["Sample.app"]]]},
            "sample@beta":{"names":["Sample Beta"],"version":"2.0","tap_string":"homebrew/cask","raw_artifacts":[[":app",["Sample.app"]]]}
        }})).unwrap();
        (dir, index)
    }

    #[test]
    fn installed_includes_unlisted_and_store_bundles_once_without_polluting_catalog() {
        let (dir, index) = fixture();
        for name in ["Sample", "Unlisted", "Store"] {
            let contents = dir.path().join(format!("{name}.app/Contents"));
            fs::create_dir_all(&contents).unwrap();
            let info = HashMap::from([
                ("CFBundleIdentifier", format!("org.example.{name}")),
                ("CFBundleShortVersionString", "3.4".into()),
            ]);
            plist::to_file_xml(contents.join("Info.plist"), &info).unwrap();
            if name == "Store" {
                fs::create_dir(contents.join("_MASReceipt")).unwrap();
                fs::write(contents.join("_MASReceipt/receipt"), "").unwrap();
            }
        }
        std::os::unix::fs::symlink(
            dir.path().join("Unlisted.app"),
            dir.path().join("Alias.app"),
        )
        .unwrap();
        let roots = [dir.path().to_owned()];
        let lib = build(index, HashSet::from(["sample".into()]), &roots);
        let installed = lib.results("", Some(Status::Installed));
        assert_eq!(installed.len(), 3);
        assert_eq!(lib.installed, installed.len());
        assert_eq!(lib.results("", None).len(), 2);
        let local = &lib.apps[lib.results("unLIST", Some(Status::Installed))[0]];
        assert_eq!(local.version, "3.4");
        assert_eq!(local.status, Status::Standalone);
        assert_eq!(
            lib.apps[lib.results("store", Some(Status::Installed))[0]].desc,
            "App Store"
        );
        let (_, index) = fixture();
        let unmanaged = build(index, HashSet::new(), &roots);
        assert_eq!(
            unmanaged.results("sample", Some(Status::Installed)).len(),
            1
        );
        assert_eq!(unmanaged.results("sample", Some(Status::Adopt)).len(), 1);
    }

    #[test]
    fn catalog_sections_intersect_with_the_current_search() {
        let (_dir, index) = fixture();
        let lib = build(index, HashSet::new(), &[]);
        let ranks = HashMap::from([("sample".into(), 200), ("sample@beta".into(), 5)]);
        let updates = HashMap::from([("sample@beta".into(), "1 → 2".into())]);
        let recent = HashMap::from([("sample".into(), 30)]);
        let section = |number, query: &str| {
            let mut ids = lib.results(query, None);
            crate::discovery::narrow(&mut ids, &lib.apps, number, &ranks, &recent, &updates);
            ids.into_iter()
                .map(|i| lib.apps[i].token.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(section(1, ""), ["sample@beta", "sample"]);
        assert_eq!(section(2, ""), ["sample"]);
        assert!(section(2, "beta").is_empty());
        assert_eq!(section(4, ""), ["sample@beta"]);
        assert_eq!(section(12, "beta"), ["sample@beta"]);
    }
    #[test]
    fn suggests_only_stable_unmanaged_copy() {
        let (dir, index) = fixture();
        let lib = build(index, HashSet::new(), &[dir.path().into()]);
        let ids = lib.results("PLAYER", Some(Status::Adopt));
        assert_eq!(ids.len(), 1);
        assert_eq!(lib.apps[ids[0]].token, "sample");
        assert_eq!(lib.results("sample", None).len(), 2);
    }
    #[test]
    fn recognizes_new_installations_and_blocks_conflicting_editions() {
        let (dir, index) = fixture();
        let lib = build(
            index,
            HashSet::from(["sample@beta".into()]),
            &[dir.path().into()],
        );
        assert_eq!(lib.suggestions, 0);
        let beta = lib.results("beta", Some(Status::Installed));
        assert_eq!(beta.len(), 1);
        assert_eq!(
            lib.apps[beta[0]].local_path,
            Some(dir.path().join("Sample.app"))
        );
    }
    #[test]
    fn excludes_store_apps_and_duplicates() {
        let (dir, index) = fixture();
        let receipt = dir.path().join("Sample.app/Contents/_MASReceipt");
        fs::create_dir(&receipt).unwrap();
        fs::write(receipt.join("receipt"), "").unwrap();
        assert_eq!(
            build(index, HashSet::new(), &[dir.path().into()]).suggestions,
            0
        );
        let (dir, index) = fixture();
        assert_eq!(
            build(
                index,
                HashSet::new(),
                &[dir.path().into(), dir.path().into()]
            )
            .suggestions,
            0
        );
    }
}
