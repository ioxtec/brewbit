use brewbit_installer::{Product, version};
use std::{fs, io, path::Path, process::Command};

pub fn newer(next: &[u32], current: &[u32]) -> bool {
    !current.is_empty() && next > current
}

fn trust(output: &str, signer: &str) -> bool {
    let origin = format!("origin=Developer ID Installer: {signer}");
    output
        .lines()
        .any(|line| line == "source=Notarized Developer ID")
        && output.lines().any(|line| {
            if signer.len() == 10 {
                line.starts_with("origin=Developer ID Installer: ")
                    && line.ends_with(&format!(" ({signer})"))
            } else {
                line == origin
            }
        })
}

fn package_version(xml: &str, receipt: &str) -> io::Result<Vec<u32>> {
    let doc = roxmltree::Document::parse(xml).map_err(io::Error::other)?;
    let root = doc.root_element();
    if !root.has_tag_name("pkg-info") || root.attribute("identifier") != Some(receipt) {
        return Err(io::Error::other("unexpected package identity"));
    }
    version(root.attribute("version").unwrap_or_default())
}

// The input is already a private copy. Never evaluate an installer outside that directory.
pub fn inspect(dir: &Path, product: &Product) -> io::Result<Vec<u32>> {
    inspect_identity(dir, product.receipt, product.signer)
}
pub fn inspect_identity(dir: &Path, receipt: &str, signer: &str) -> io::Result<Vec<u32>> {
    let pkg = dir.join("update.pkg");
    let assessment = Command::new("/usr/sbin/spctl")
        .env_clear()
        .env("LC_ALL", "C")
        .args(["--assess", "--type", "install", "-vv"])
        .arg(&pkg)
        .output()?;
    if !assessment.status.success() || !trust(&String::from_utf8_lossy(&assessment.stderr), signer)
    {
        return Err(io::Error::other("notarization or publisher check failed"));
    }
    let list = Command::new("/usr/bin/xar")
        .env_clear()
        .args(["-tf"])
        .arg(&pkg)
        .output()?;
    let listing = String::from_utf8_lossy(&list.stdout);
    let entries: Vec<_> = listing
        .lines()
        .filter(|s| s.rsplit('/').next() == Some("PackageInfo"))
        .collect();
    if !list.status.success()
        || entries.len() != 1
        || entries[0]
            .split('/')
            .any(|s| s.is_empty() || s == ".." || s == ".")
    {
        return Err(io::Error::other("expected exactly one package"));
    }
    let out = Command::new("/usr/bin/xar")
        .env_clear()
        .current_dir(dir)
        .arg("-xf")
        .arg(&pkg)
        .arg(".*PackageInfo$")
        .output()?;
    if !out.status.success() {
        return Err(io::Error::other("package metadata unavailable"));
    }
    let info = dir.join(entries[0]).canonicalize()?;
    if !info.starts_with(dir.canonicalize()?) || fs::metadata(&info)?.len() > 8 * 1024 * 1024 {
        return Err(io::Error::other("invalid metadata path or size"));
    }
    package_version(&fs::read_to_string(info)?, receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use brewbit_installer::PRODUCTS;
    #[test]
    fn only_upgrades_installed_products() {
        assert!(!newer(&[2], &[]));
        assert!(!newer(&[1, 9], &[1, 10]));
        assert!(!newer(&[2], &[2]));
        assert!(newer(&[2, 1], &[2]));
    }
    #[test]
    fn rejects_wrong_publisher_and_missing_notarization() {
        let signed = "source=Notarized Developer ID\norigin=Developer ID Installer: Tailscale Inc. (W5364U7YZB)";
        assert!(trust(signed, PRODUCTS[0].signer));
        assert!(trust(signed, "W5364U7YZB"));
        assert!(!trust(signed, "W5364U7YZA"));
        assert!(!trust(signed, PRODUCTS[1].signer));
        assert!(!trust(
            &signed.replace("Notarized ", ""),
            PRODUCTS[0].signer
        ));
    }
    #[test]
    fn rejects_other_products() {
        let xml = r#"<pkg-info identifier="com.tailscale.ipn.macsys" version="1.106.6"/>"#;
        assert!(package_version(xml, PRODUCTS[1].receipt).is_err());
        assert_eq!(
            package_version(xml, PRODUCTS[0].receipt).unwrap(),
            vec![1, 106, 6]
        );
    }
}
