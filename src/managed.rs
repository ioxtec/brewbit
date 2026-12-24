use brewbit_installer::{MAX_BYTES, PRODUCTS, Product, SOCKET};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

pub fn active() -> bool {
    fs::symlink_metadata(SOCKET).is_ok_and(|s| s.uid() == 0 && s.file_type().is_socket())
}

pub fn probe() -> io::Result<()> {
    probe_with_timeout(Duration::from_secs(15))
}
pub fn probe_with_timeout(timeout: Duration) -> io::Result<()> {
    if !active() {
        return Err(io::Error::other("service unavailable"));
    }
    let mut connection = UnixStream::connect(SOCKET)?;
    connection.set_read_timeout(Some(timeout))?;
    connection.write_all(&[0xff; 9])?;
    let mut reply = [0];
    connection.read_exact(&mut reply)?;
    if reply != [1] {
        return Err(io::Error::other("service unavailable to this account"));
    }
    Ok(())
}

fn send_package(product: &Product, path: &Path) -> io::Result<()> {
    let index = PRODUCTS
        .iter()
        .position(|p| p.name == product.name)
        .ok_or_else(|| io::Error::other("unsupported product"))?;
    transfer(index as u8, path, None)
}

pub fn discovered(name: &str, path: &Path, bytes: &[u8]) -> io::Result<()> {
    if !brewbit_installer::catalog::token_ok(name)
        || bytes.len() > brewbit_installer::catalog::LIMIT
    {
        return Err(io::Error::other("invalid catalog request"));
    }
    transfer(0xfd, path, Some((name, bytes)))
}

fn transfer(index: u8, path: &Path, catalog: Option<(&str, &[u8])>) -> io::Result<()> {
    let mut pkg = File::open(path)?;
    let meta = pkg.metadata()?;
    if !meta.is_file() || !(1..=MAX_BYTES).contains(&meta.len()) || !active() {
        return Err(io::Error::other("invalid artifact or inactive service"));
    }
    let mut connection = UnixStream::connect(SOCKET)?;
    connection.set_read_timeout(Some(Duration::from_secs(1200)))?;
    connection.set_write_timeout(Some(Duration::from_secs(60)))?;
    connection.write_all(&[index])?;
    connection.write_all(&meta.len().to_be_bytes())?;
    if let Some((name, data)) = catalog {
        connection.write_all(&(data.len() as u32).to_be_bytes())?;
        connection.write_all(data)?;
        connection.write_all(&[name.len() as u8])?;
        connection.write_all(name.as_bytes())?;
    }
    io::copy(&mut pkg, &mut connection)?;
    connection.shutdown(std::net::Shutdown::Write)?;
    let mut reply = [0];
    connection.read_exact(&mut reply)?;
    if reply != [1] {
        return Err(io::Error::other(
            "installer rejected package or installation failed",
        ));
    }
    Ok(())
}

pub fn install(product: &Product, cache: &Path) -> io::Result<()> {
    let Some(entry) = product.image_entry else {
        return send_package(product, cache);
    };
    // Mount as the user, outside the system helper. Never recursively remove a mounted volume.
    let mount = tempfile::tempdir()?.keep();
    let attached = Command::new("/usr/bin/hdiutil")
        .args([
            "attach",
            "-readonly",
            "-nobrowse",
            "-noautoopen",
            "-mountpoint",
        ])
        .arg(&mount)
        .arg(cache)
        .stdin(Stdio::null())
        .output()?;
    if !attached.status.success() {
        let _ = fs::remove_dir(&mount);
        return Err(io::Error::other("could not mount image"));
    }
    let result = send_package(product, &mount.join(entry));
    let detached = Command::new("/usr/bin/hdiutil")
        .arg("detach")
        .arg(&mount)
        .output()?;
    if !detached.status.success() {
        return Err(io::Error::other("failed to detach image"));
    }
    let _ = fs::remove_dir(mount);
    result
}

pub fn installed() -> bool {
    Path::new("/Library/PrivilegedHelperTools/local.hoxim.brewbit.installer").exists()
}

pub fn supports_catalog() -> bool {
    installed()
        && Command::new("/usr/sbin/pkgutil")
            .env("LC_ALL", "C")
            .args(["--pkg-info", "local.hoxim.brewbit.installer"])
            .output()
            .is_ok_and(|out| {
                out.status.success()
                    && String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .any(|s| s.starts_with("version: 2."))
            })
}
