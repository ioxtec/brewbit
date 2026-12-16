//! Automatic enrollment for direct, single-receipt packages in the signed Homebrew index.
use brewbit_installer::{catalog, product, version};
use ring::digest::{Context, SHA256};
use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Claim {
    pub receipt: String,
    pub target: Vec<u32>,
    pub sha: String,
}

pub fn read(input: &mut impl Read) -> io::Result<Claim> {
    let mut size = [0; 4];
    input.read_exact(&mut size)?;
    let len = u32::from_be_bytes(size) as usize;
    if len > catalog::LIMIT {
        return Err(io::Error::other("catalog too large"));
    }
    let mut bytes = vec![0; len];
    input.read_exact(&mut bytes)?;
    let mut n = [0];
    input.read_exact(&mut n)?;
    let mut token = vec![0; n[0] as usize];
    input.read_exact(&mut token)?;
    claim(
        &bytes,
        std::str::from_utf8(&token).map_err(io::Error::other)?,
    )
}

pub fn claim(bytes: &[u8], token: &str) -> io::Result<Claim> {
    let invalid = || io::Error::other("not an eligible Homebrew package");
    let index = catalog::verify(bytes)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs();
    if !catalog::token_ok(token)
        || !matches!(
            now.checked_sub(index.metadata.generated_at),
            Some(0..=172800)
        )
    {
        return Err(invalid());
    }
    let entry = index.casks.get(token).ok_or_else(invalid)?;
    let receipt = entry.direct_pkg().ok_or_else(invalid)?;
    if product(token).is_none()
        && brewbit_installer::PRODUCTS
            .iter()
            .any(|p| p.receipt == receipt)
    {
        return Err(invalid());
    }
    Ok(Claim {
        receipt: receipt.to_owned(),
        target: version(&entry.version)?,
        sha: entry.sha256.as_str().ok_or_else(invalid)?.to_owned(),
    })
}

pub fn check_hash(path: &Path, expected: &str) -> io::Result<()> {
    let mut ctx = Context::new(&SHA256);
    let mut f = File::open(path)?;
    let mut block = [0; 65536];
    loop {
        let n = f.read(&mut block)?;
        if n == 0 {
            break;
        }
        ctx.update(&block[..n]);
    }
    let hash = ctx
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if hash != expected {
        return Err(io::Error::other("Homebrew checksum mismatch"));
    }
    Ok(())
}

pub fn installed_team(receipt: &str) -> io::Result<String> {
    let invalid = || io::Error::other("cannot verify installed app identity");
    let files = Command::new("/usr/sbin/pkgutil")
        .env_clear()
        .args(["--files", receipt])
        .output()?;
    if !files.status.success() {
        return Err(invalid());
    }
    let info = Command::new("/usr/sbin/pkgutil")
        .env_clear()
        .env("LC_ALL", "C")
        .args(["--pkg-info", receipt])
        .output()?;
    let fields = String::from_utf8_lossy(&info.stdout);
    if !info.status.success() || !fields.lines().any(|s| s == "volume: /") {
        return Err(invalid());
    }
    let prefix = match fields.lines().find_map(|s| s.strip_prefix("location: ")) {
        Some("Applications" | "/Applications") => "",
        Some("" | "/") => "Applications/",
        _ => return Err(invalid()),
    };
    let output = String::from_utf8_lossy(&files.stdout);
    let mut apps = output.lines().filter_map(|s| {
        let name = s.strip_prefix(prefix)?;
        (name.ends_with(".app") && !name.contains('/')).then_some(name)
    });
    let name = apps.next().ok_or_else(invalid)?;
    if apps.next().is_some() {
        return Err(invalid());
    }
    let path = Path::new("/Applications").join(name);
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_dir() || metadata.uid() != 0 || metadata.mode() & 0o022 != 0 {
        return Err(invalid());
    }
    let verified = Command::new("/usr/bin/codesign")
        .env_clear()
        .args(["--verify", "--strict", "-R", "=anchor apple generic"])
        .arg(&path)
        .output()?;
    if !verified.status.success() {
        return Err(invalid());
    }
    let details = Command::new("/usr/bin/codesign")
        .env_clear()
        .arg("-dv")
        .arg(path)
        .output()?;
    let team = String::from_utf8_lossy(&details.stderr)
        .lines()
        .find_map(|s| s.strip_prefix("TeamIdentifier="))
        .ok_or_else(invalid)?
        .to_owned();
    if !details.status.success()
        || team.len() != 10
        || !team
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return Err(invalid());
    }
    Ok(team)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_frames_before_unpacking() {
        assert!(read(&mut u32::MAX.to_be_bytes().as_slice()).is_err());
        assert!(read(&mut [0, 0, 0, 1, 1, 4, 0].as_slice()).is_err());
    }
    #[test]
    fn rejects_altered_packages() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("input");
        fs::write(&path, b"abc").unwrap();
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        check_hash(&path, digest).unwrap();
        fs::write(&path, b"abcd").unwrap();
        assert!(check_hash(&path, digest).is_err());
    }
}
