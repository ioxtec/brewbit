//! Offline artwork for Homebrew formulae. No package inventory is sent over the network.
use objc2::{AnyThread, rc::Retained};
use objc2_app_kit::NSImage;
use objc2_foundation::NSData;
use std::cell::OnceCell;

macro_rules! artwork {
    ($path:literal) => {{
        thread_local! {
            static IMAGE: OnceCell<Option<Retained<NSImage>>> = const { OnceCell::new() };
        }
        IMAGE.with(|slot| {
            slot.get_or_init(|| {
                NSImage::initWithData(
                    NSImage::alloc(),
                    &NSData::with_bytes(include_bytes!(concat!("../assets/", $path))),
                )
            })
            .clone()
        })
    }};
}

fn project(token: &str) -> &str {
    let name = token.rsplit('/').next().unwrap_or(token);
    match name.split_once('@') {
        Some((base, version)) if version.starts_with(|c: char| c.is_ascii_digit()) => base,
        _ => name,
    }
}

pub fn image(token: &str) -> Option<Retained<NSImage>> {
    let name = project(token);
    let image = match name {
        "pipx" => artwork!("pipx.svg"),
        "llvm" => artwork!("llvm.png"),
        "node" => artwork!("devicon/nodejs.svg"),
        "python" => artwork!("devicon/python.svg"),
        "git" => artwork!("devicon/git.svg"),
        "go" => artwork!("devicon/go.svg"),
        "ruby" => artwork!("devicon/ruby.svg"),
        "postgresql" => artwork!("devicon/postgresql.svg"),
        "docker" => artwork!("devicon/docker.svg"),
        "rust" => artwork!("devicon/rust.svg"),
        "gh" => artwork!("devicon/github.svg"),
        "neovim" => artwork!("devicon/neovim.svg"),
        "redis" => artwork!("devicon/redis.svg"),
        "mysql" => artwork!("devicon/mysql.svg"),
        "kubernetes-cli" => artwork!("devicon/kubernetes.svg"),
        "php" => artwork!("devicon/php.svg"),
        "openjdk" => artwork!("devicon/java.svg"),
        _ => None,
    }?;
    if matches!(name, "rust" | "gh") {
        image.setTemplate(true);
    }
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versioned_formulae_use_their_project_artwork() {
        assert_eq!(project("llvm@19"), "llvm");
        assert_eq!(project("homebrew/core/python@3.14"), "python");
        assert_eq!(project("node@nightly"), "node@nightly");
        assert_eq!(project("git-lfs"), "git-lfs");
    }
}
