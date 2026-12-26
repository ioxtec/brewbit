//! Extract a single application into a fresh private directory. Links are
//! created last so no archive entry can write through a previous link.
use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Component, Path, PathBuf},
};

fn safe_link(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

pub(super) fn unpack(zip: &Path, root: &Path) -> Option<PathBuf> {
    let mut archive = zip::ZipArchive::new(File::open(zip).ok()?).ok()?;
    if archive.len() > 50_000 {
        return None;
    }
    let mut links = Vec::new();
    let mut remaining = 2_147_483_648u64;
    let mut bundle = None;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).ok()?;
        let relative = entry.enclosed_name()?;
        if relative.starts_with("__MACOSX") {
            continue;
        }
        if !safe_link(&relative) {
            return None;
        }
        let first = Path::new(relative.components().next()?.as_os_str());
        if first.extension()? != "app" || bundle.get_or_insert_with(|| first.to_owned()) != first {
            return None;
        }
        let dest = root.join(&relative);
        if entry.is_symlink() {
            if entry.size() > 4096 {
                return None;
            }
            let mut value = String::new();
            entry.take(4097).read_to_string(&mut value).ok()?;
            if !safe_link(Path::new(&value)) || value.len() > 4096 {
                return None;
            }
            links.push((value, dest));
        } else if entry.is_dir() {
            fs::create_dir_all(dest).ok()?;
        } else {
            remaining = remaining.checked_sub(entry.size())?;
            fs::create_dir_all(dest.parent()?).ok()?;
            let mut file = File::create_new(dest).ok()?;
            let size = entry.size();
            if io::copy(&mut (&mut entry).take(size + 1), &mut file).ok()? != size {
                return None;
            }
            let mode = if entry.unix_mode().unwrap_or_default() & 0o111 != 0 {
                0o755
            } else {
                0o644
            };
            file.set_permissions(fs::Permissions::from_mode(mode))
                .ok()?;
        }
    }
    for (value, dest) in links {
        symlink(value, dest).ok()?;
    }
    let app = root.join(bundle?);
    (app.is_dir() && !app.is_symlink()).then_some(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_external_links() {
        assert!(safe_link(Path::new("Versions/Current/Foo")));
        for target in ["../other", "a/../../other", "/tmp/x", ""] {
            assert!(!safe_link(Path::new(target)));
        }
    }
}
