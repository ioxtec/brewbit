//! Homebrew's PS512-signed cache. Only authenticated records become install candidates.
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use ring::signature::{RSA_PSS_2048_8192_SHA512, UnparsedPublicKey};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, io};

pub const LIMIT: usize = 48 * 1024 * 1024;

#[derive(Deserialize)]
struct Header {
    protected: String,
    signature: String,
}
#[derive(Deserialize)]
pub struct Index {
    pub metadata: Metadata,
    pub casks: BTreeMap<String, Entry>,
}
#[derive(Deserialize)]
pub struct Metadata {
    pub generated_at: u64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Entry {
    pub depends_on_args: Value,
    pub names: Vec<String>,
    pub desc: Option<String>,
    pub homepage: Option<String>,
    pub version: String,
    pub tap_string: String,
    pub raw_artifacts: Vec<Value>,
    pub url_args: Vec<Value>,
    pub sha256: Value,
    pub incompatible: Value,
    pub disable_args: Value,
}

pub fn token_ok(token: &str) -> bool {
    token.starts_with(|c: char| c.is_ascii_alphanumeric())
        && token.len() <= 150
        && token
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-+@._".contains(&b))
}

impl Entry {
    pub fn available(&self) -> bool {
        self.tap_string == "homebrew/cask"
            && self.disable_args.is_null()
            && (self.incompatible.is_null() || self.incompatible == false)
    }
    pub fn artifact(&self, kind: &str) -> Option<&Value> {
        self.raw_artifacts.iter().find(|a| a[0] == kind)
    }
    pub fn app(&self) -> Option<&str> {
        let a = self.artifact(":app")?;
        a[2][":target"]
            .as_str()
            .or_else(|| a[1][0].as_str())?
            .rsplit('/')
            .next()
            .filter(|n| n.ends_with(".app"))
    }
    pub fn receipt(&self) -> Option<&str> {
        let id = self.artifact(":uninstall")?[1][":pkgutil"].as_str()?;
        (id.len() <= 180
            && id.contains('.')
            && id.starts_with(|c: char| c.is_ascii_alphanumeric())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
        .then_some(id)
    }
    pub fn direct_pkg(&self) -> Option<&str> {
        let hash = self.sha256.as_str()?;
        let url = self.url_args.first()?.as_str()?;
        if !self.available()
            || !url.starts_with("https://")
            || !url.ends_with(".pkg")
            || hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || self.raw_artifacts.iter().filter(|a| a[0] == ":pkg").count() != 1
            || self
                .raw_artifacts
                .iter()
                .any(|a| !matches!(a[0].as_str(), Some(":uninstall" | ":pkg" | ":zap")))
            || self.artifact(":pkg")?.as_array()?.len() != 2
        {
            return None;
        }
        self.receipt()
    }
}

pub fn verify(data: &[u8]) -> io::Result<Index> {
    let invalid = || io::Error::other("invalid Homebrew catalog signature");
    if data.len() > LIMIT {
        return Err(invalid());
    }
    let newline = data
        .iter()
        .take(4096)
        .position(|&b| b == b'\n')
        .ok_or_else(invalid)?;
    let header: Header = serde_json::from_slice(&data[..newline])?;
    if header.protected != "eyJhbGciOiJQUzUxMiIsImI2NCI6ZmFsc2UsImNyaXQiOlsiYjY0Il19" {
        return Err(invalid());
    }
    let signature = URL_SAFE_NO_PAD
        .decode(header.signature.trim_end_matches('='))
        .map_err(|_| invalid())?;
    let payload = &data[newline + 1..];
    let input = [header.protected.as_bytes(), b".", payload].concat();
    let pem = include_str!("homebrew-1.pem")
        .lines()
        .filter(|l| !l.starts_with('-'))
        .collect::<String>();
    let der = STANDARD.decode(pem).map_err(|_| invalid())?;
    // The pinned 4096-bit SPKI has a 24-byte wrapper around the PKCS#1 public key.
    UnparsedPublicKey::new(&RSA_PSS_2048_8192_SHA512, &der[24..])
        .verify(&input, &signature)
        .map_err(|_| invalid())?;
    Ok(serde_json::from_slice(payload)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_ambiguous_installer_recipes() {
        let mut entry:Entry=serde_json::from_value(serde_json::json!({
            "tap_string":"homebrew/cask","sha256":"a".repeat(64),"url_args":["https://example.com/app.pkg"],
            "raw_artifacts":[[":pkg",["app.pkg"]],[":uninstall",{":pkgutil":"com.example.app"}]]
        })).unwrap();
        assert_eq!(entry.direct_pkg(), Some("com.example.app"));
        entry
            .raw_artifacts
            .push(serde_json::json!([":postflight_steps"]));
        assert!(entry.direct_pkg().is_none());
        entry.raw_artifacts.pop();
        entry.raw_artifacts[1][1][":pkgutil"] = serde_json::json!("com.example.*");
        assert!(entry.direct_pkg().is_none());
        entry.raw_artifacts[1][1][":pkgutil"] = serde_json::json!("com.example.app");
        entry.sha256 = serde_json::json!("no_check");
        assert!(entry.direct_pkg().is_none());
    }
    #[test]
    fn ignores_untrusted_metadata() {
        assert!(verify(b"{}\n{}").is_err());
        assert!(!token_ok("--force"));
        assert!(!token_ok("evil/tap/app"));
        assert!(token_ok("zed@preview"));
    }
}
