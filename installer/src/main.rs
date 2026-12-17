mod discovery;
mod validate;
use brewbit_installer::{MAX_BYTES, PRODUCTS};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
    },
    path::Path,
    process::Command,
    time::Duration,
};

unsafe extern "C" {
    fn launch_activate_socket(
        name: *const libc::c_char,
        fds: *mut *mut i32,
        count: *mut usize,
    ) -> i32;
}

fn listener() -> io::Result<UnixListener> {
    let mut fds = std::ptr::null_mut();
    let mut count = 0;
    // SAFETY: launchd returns an allocated array of owned listening descriptors.
    let code = unsafe { launch_activate_socket(c"Packages".as_ptr(), &mut fds, &mut count) };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code));
    }
    if count != 1 || fds.is_null() {
        return Err(io::Error::other("expected one launchd socket"));
    }
    let socket = unsafe { UnixListener::from_raw_fd(*fds) };
    unsafe { libc::free(fds.cast()) };
    Ok(socket)
}

fn receive(stream: &mut UnixStream) -> io::Result<()> {
    let mut uid = 0;
    let mut gid = 0;
    let owner = std::env::var("BREWBIT_OWNER_UID")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&uid| uid >= 501);
    // SAFETY: Both output pointers stay valid for this getsockopt-style call.
    if unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } != 0
        || Some(uid) != owner
        || uid == 0
    {
        return Err(io::Error::other("unrecognized client account"));
    }
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut header = [0u8; 9];
    stream.read_exact(&mut header)?;
    // A health check does not transfer a package or invoke the system installer.
    if header == [0xff; 9] {
        return Ok(());
    }
    let dynamic = if header[0] == 0xfd {
        let claim = discovery::read(stream)?;
        if PRODUCTS.iter().any(|p| p.receipt == claim.receipt) {
            return Err(io::Error::other("product requires pinned policy"));
        }
        Some(claim)
    } else {
        None
    };
    let fixed = PRODUCTS.get(header[0] as usize);
    if dynamic.is_none() && fixed.is_none() {
        return Err(io::Error::other("unsupported product"));
    }
    let len = u64::from_be_bytes(header[1..].try_into().unwrap());
    if !(1..=MAX_BYTES).contains(&len) {
        return Err(io::Error::other("invalid size"));
    }
    let dir = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/private/var/root")?;
    let pkg = dir.path().join("update.pkg");
    let mut output = File::create_new(&pkg)?;
    if io::copy(&mut stream.take(len), &mut output)? != len {
        return Err(io::Error::other("short transfer"));
    }
    drop(output);
    let (receipt, next) = if let Some(claim) = dynamic {
        discovery::check_hash(&pkg, &claim.sha)?;
        let team = discovery::installed_team(&claim.receipt)?;
        let next = validate::inspect_identity(dir.path(), &claim.receipt, &team)?;
        if next != claim.target {
            return Err(io::Error::other("catalog version mismatch"));
        }
        (claim.receipt, next)
    } else {
        let product = fixed.ok_or_else(|| io::Error::other("unsupported product"))?;
        (
            product.receipt.to_string(),
            validate::inspect(dir.path(), product)?,
        )
    };
    if !validate::newer(&next, &brewbit_installer::receipt_version(&receipt)?) {
        return Err(io::Error::other("same or older version"));
    }
    let result = Command::new("/usr/sbin/installer")
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .arg("-pkg")
        .arg(&pkg)
        .args(["-target", "/"])
        .status()?;
    if !result.success() || brewbit_installer::receipt_version(&receipt)? != next {
        return Err(io::Error::other("installation or receipt check failed"));
    }
    Ok(())
}

fn audit(name: &str, path: &Path) -> io::Result<()> {
    let product =
        brewbit_installer::product(name).ok_or_else(|| io::Error::other("unsupported product"))?;
    let dir = tempfile::tempdir()?;
    fs::copy(path, dir.path().join("update.pkg"))?;
    let next = validate::inspect(dir.path(), product)?;
    let current = product.installed()?;
    println!(
        "{name}: verified {next:?}, installed {current:?}, eligible: {}",
        validate::newer(&next, &current)
    );
    Ok(())
}

fn main() -> io::Result<()> {
    // SAFETY: geteuid has no input or memory preconditions.
    if unsafe { libc::geteuid() } != 0 {
        let args: Vec<_> = std::env::args().collect();
        if args.len() == 5 && args[1] == "--audit-catalog" {
            let claim = discovery::claim(&fs::read(&args[3])?, &args[2])?;
            let dir = tempfile::tempdir()?;
            let pkg = dir.path().join("update.pkg");
            fs::copy(&args[4], &pkg)?;
            discovery::check_hash(&pkg, &claim.sha)?;
            let team = discovery::installed_team(&claim.receipt)?;
            let next = validate::inspect_identity(dir.path(), &claim.receipt, &team)?;
            if next != claim.target {
                return Err(io::Error::other("catalog version mismatch"));
            }
            println!("Verified {}: {team}, {next:?}", claim.receipt);
            return Ok(());
        }
        if args.len() == 4 && args[1] == "--audit" {
            return audit(&args[2], Path::new(&args[3]));
        }
        return Err(io::Error::other("use --audit PRODUCT FILE"));
    }
    let socket = listener()?;
    socket.set_nonblocking(true)?;
    loop {
        let (mut client, _) = match socket.accept() {
            Ok(pair) => pair,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(e) => return Err(e),
        };
        client.set_nonblocking(false)?;
        let result = receive(&mut client);
        if let Err(e) = &result {
            eprintln!("Brewbit: {e}");
        }
        let _ = client.write_all(&[u8::from(result.is_ok())]);
    }
}
