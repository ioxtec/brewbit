//! Pinned product exceptions, signed catalog and macOS receipt identities.
pub mod catalog;
use std::{io, process::Command};

pub const SOCKET: &str = "/private/var/run/local.hoxim.brewbit.sock";
pub const MAX_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct Product {
    pub name: &'static str,
    pub receipt: &'static str,
    pub signer: &'static str,
    pub image_entry: Option<&'static str>,
}

pub const PRODUCTS: &[Product] = &[
    Product {
        name: "tailscale-app",
        receipt: "com.tailscale.ipn.macsys",
        signer: "Tailscale Inc. (W5364U7YZB)",
        image_entry: None,
    },
    Product {
        name: "nordvpn",
        receipt: "com.nordvpn.macos",
        signer: "Nordvpn S.A. (W5W395V82Y)",
        image_entry: None,
    },
    Product {
        name: "adguard",
        receipt: "com.adguard.mac.adguard-pkg",
        signer: "Adguard Software Limited (TC3Q7MAJXF)",
        image_entry: Some("AdGuard.pkg"),
    },
    Product {
        name: "synology-drive",
        receipt: "com.synology.CloudStation",
        signer: "Synology Inc. (X85BAK35Y4)",
        image_entry: Some("Install Synology Drive Client.pkg"),
    },
    Product {
        name: "temurin",
        receipt: "net.temurin.27.jdk",
        signer: "Eclipse Foundation, Inc. (JCDTMS22B4)",
        image_entry: None,
    },
];

pub fn product(name: &str) -> Option<&'static Product> {
    PRODUCTS.iter().find(|p| p.name == name)
}

pub fn version(value: &str) -> io::Result<Vec<u32>> {
    let mut parts = value
        .split(['.', '+'])
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| io::Error::other("invalid version"))?;
    while parts.last() == Some(&0) {
        parts.pop();
    }
    if parts.is_empty() || parts.len() > 10 {
        return Err(io::Error::other("unsupported version"));
    }
    Ok(parts)
}

impl Product {
    pub fn installed(&self) -> io::Result<Vec<u32>> {
        receipt_version(self.receipt)
    }
}
pub fn receipt_version(receipt: &str) -> io::Result<Vec<u32>> {
    let out = Command::new("/usr/sbin/pkgutil")
        .env_clear()
        .env("LC_ALL", "C")
        .args(["--pkg-info", receipt])
        .output()?;
    if !out.status.success() {
        return Err(io::Error::other("missing installed receipt"));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let value = text
        .lines()
        .find_map(|s| s.strip_prefix("version: "))
        .ok_or_else(|| io::Error::other("missing receipt version"))?;
    version(value)
}

impl Product {
    pub fn target(&self, brew: &str) -> io::Result<Vec<u32>> {
        let invalid = || io::Error::other("unknown Homebrew version format");
        match self.name {
            "adguard" => version(brew.rsplit_once('.').ok_or_else(invalid)?.1),
            "synology-drive" => {
                let mut v = version(brew.split_once(',').ok_or_else(invalid)?.0)?;
                if v.first() != Some(&4) {
                    return Err(invalid());
                }
                v[0] = 8;
                Ok(v)
            }
            "temurin" => version(&brew.replace(',', "+")),
            _ => version(brew),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compares_numerically() {
        assert!(version("1.10").unwrap() > version("1.9.9").unwrap());
        assert_eq!(version("1.0").unwrap(), version("1").unwrap());
        assert!(version("1.4-dev").is_err());
    }
    #[test]
    fn maps_receipts() {
        for (name, brew, receipt) in [
            ("temurin", "27.0.1.1,4", "27.0.1.1+4"),
            ("adguard", "2.20.5.2645", "2645"),
            ("synology-drive", "4.2.1,20062", "8.2.1"),
        ] {
            assert_eq!(
                product(name).unwrap().target(brew).unwrap(),
                version(receipt).unwrap()
            );
        }
    }
}
