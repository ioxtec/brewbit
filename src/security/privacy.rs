//! Local read-only inspection. Never read or modify the system consent database.
use super::{Report, signature, tr};
use crate::{cleanup::FileStamp, process::wait, sources::metadata};
use objc2_foundation::{NSString, NSUserDefaults};
use std::{
    io::{Read, Seek},
    path::Path,
    process::{Command, Stdio},
};

fn probe(tool: &str, args: &[&str], path: Option<&Path>) -> Option<String> {
    let mut file = tempfile::tempfile().ok()?;
    let child = Command::new(tool)
        .args(args)
        .args(path)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(file.try_clone().ok()?)
        .stderr(file.try_clone().ok()?)
        .spawn()
        .ok()?;
    if !wait(child, 30)?.success() {
        return None;
    }
    file.rewind().ok()?;
    let mut result = String::new();
    file.take(262145).read_to_string(&mut result).ok()?;
    (result.len() <= 262144).then_some(result)
}

fn state(text: &str, on: &str, off: &str) -> Option<bool> {
    match text.trim() {
        s if s == on => Some(true),
        s if s == off => Some(false),
        _ => None,
    }
}
pub(crate) fn protections(report: &mut Report) {
    for (name, cmd, arg, on, off) in [
        (
            "FileVault",
            "/usr/bin/fdesetup",
            "status",
            "FileVault is On.",
            "FileVault is Off.",
        ),
        (
            "Gatekeeper",
            "/usr/sbin/spctl",
            "--status",
            "assessments enabled",
            "assessments disabled",
        ),
        (
            "SIP",
            "/usr/bin/csrutil",
            "status",
            "System Integrity Protection status: enabled.",
            "System Integrity Protection status: disabled.",
        ),
        (
            "Firewall",
            "/usr/libexec/ApplicationFirewall/socketfilterfw",
            "--getglobalstate",
            "Firewall is enabled. (State = 1)",
            "Firewall is disabled. (State = 0)",
        ),
    ] {
        let enabled = probe(cmd, &[arg], None).and_then(|s| {
            if name == "Firewall" && s.trim() == "Firewall is enabled. (State = 2)" {
                Some(true)
            } else {
                state(&s, on, off)
            }
        });
        let value = match enabled {
            Some(true) => tr::guard_on(),
            Some(false) => tr::guard_off(),
            None => tr::missing_info(),
        };
        report.coverage.push(format!("{name} · {value}"));
        if enabled == Some(false) {
            report.rows.push(format!("⚠ {name} · {value}"));
        }
        if enabled.is_none() {
            report.completed = false;
        }
    }
}

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(key))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}
fn valid_team(value: &str) -> bool {
    value.len() == 10
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}
fn compare(previous: Option<&str>, team: &str) -> Option<String> {
    previous
        .filter(|old| valid_team(old) && *old != team)
        .map(|old| format!("⚠ {} · {old} → {team}", tr::team_changed()))
}
fn observe(id: &str, team: &str) -> Option<String> {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(&format!("SigningTeam.{}", id.to_ascii_lowercase()));
    if let Some(old) = defaults.stringForKey(&key) {
        return compare(Some(&old.to_string()), team);
    }
    if cfg!(test) {
        return None;
    }
    // SAFETY: Both strings are property-list values. Never adopt a changed team silently.
    unsafe {
        defaults.setObject_forKey(Some(&NSString::from_str(team)), &key);
    }
    None
}

#[derive(Default)]
pub(super) struct Identity {
    pub developer: Option<String>,
    pub team: Option<String>,
    pub warning: Option<String>,
}

pub(super) fn identity_for(path: &Path, id: &str) -> Identity {
    let mut result = Identity::default();
    let Some(text) = probe("/usr/bin/codesign", &["-dv", "--verbose=4"], Some(path)) else {
        return result;
    };
    if id.is_empty()
        || id.len() > 255
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        || field(&text, "Identifier=") != Some(id)
    {
        return result;
    }
    let Some(team) = field(&text, "TeamIdentifier=").filter(|s| valid_team(s)) else {
        return result;
    };
    if probe(
        "/usr/bin/codesign",
        &["--verify", "-R=anchor apple generic"],
        Some(path),
    )
    .is_none()
    {
        return result;
    }
    if path
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .any(|b| b.is_ascii_control())
    {
        return result;
    }
    result.team = Some(team.to_owned());
    result.developer = field(&text, "Authority=")
        .filter(|s| *s != "(unavailable)")
        .map(String::from);
    result
}
pub(super) fn record(identity: &mut Identity, id: &str) {
    if let Some(team) = identity.team.as_deref() {
        identity.warning = observe(id, team);
    }
}

fn assessment(text: &str) -> &'static str {
    match field(text, "source=") {
        Some("Notarized Developer ID") => tr::notarized(),
        Some("Mac App Store") => "Mac App Store",
        _ => tr::not_confirmed(),
    }
}
fn permission(key: &str) -> &str {
    match key {
        "NSCameraUsageDescription" | "com.apple.security.device.camera" => tr::access_camera(),
        "NSMicrophoneUsageDescription" | "com.apple.security.device.audio-input" => {
            tr::access_mic()
        }
        "NSContactsUsageDescription" | "com.apple.security.personal-information.addressbook" => {
            tr::access_contacts()
        }
        "NSLocationUsageDescription"
        | "NSLocationWhenInUseUsageDescription"
        | "NSLocationAlwaysAndWhenInUseUsageDescription"
        | "com.apple.security.personal-information.location" => tr::access_location(),
        "NSPhotoLibraryUsageDescription"
        | "NSPhotoLibraryAddUsageDescription"
        | "com.apple.security.personal-information.photos-library" => tr::access_photos(),
        "NSCalendarsUsageDescription"
        | "NSCalendarsFullAccessUsageDescription"
        | "NSCalendarsWriteOnlyAccessUsageDescription"
        | "com.apple.security.personal-information.calendars" => tr::access_calendars(),
        "NSAppleEventsUsageDescription" | "com.apple.security.automation.apple-events" => {
            "Apple Events"
        }
        "NSBluetoothAlwaysUsageDescription"
        | "NSBluetoothPeripheralUsageDescription"
        | "com.apple.security.device.bluetooth" => "Bluetooth",
        "NSLocalNetworkUsageDescription" => tr::access_network(),
        _ => key,
    }
}
fn entitlements(output: &str) -> Option<Vec<String>> {
    let start = output.find("<plist")?;
    let end = output.find("</plist>")? + 8;
    let dict = plist::Value::from_reader_xml(output.get(start..end)?.as_bytes())
        .ok()?
        .into_dictionary()?;
    let mut keys: Vec<_> = dict
        .iter()
        .filter(|(k, v)| k.starts_with("com.apple.security.") && v.as_boolean() == Some(true))
        .map(|(k, _)| {
            if permission(k) == k {
                k.to_string()
            } else {
                format!("{} · {k}", permission(k))
            }
        })
        .collect();
    keys.sort();
    Some(keys)
}
fn declarations(info: &plist::Dictionary) -> Vec<String> {
    let mut keys = info
        .iter()
        .filter_map(|(key, value)| {
            if !key.starts_with("NS") || !key.ends_with("UsageDescription") {
                return None;
            }
            let purpose = value
                .as_string()?
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            Some(format!(
                "{} · {}",
                permission(key),
                purpose.chars().take(500).collect::<String>()
            ))
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys
}
pub fn details(path: &Path) -> Result<Report, String> {
    let stamp = FileStamp::read(path).ok_or(tr::changed())?;
    if !path.is_dir() || path.extension().is_none_or(|v| v != "app") {
        return Err(tr::changed().into());
    }
    let info = metadata(path).ok_or(tr::changed())?;
    let id = info
        .get("CFBundleIdentifier")
        .and_then(|v| v.as_string())
        .ok_or(tr::changed())?;
    let verified = if signature(Path::new("/usr/bin/true")) == Some(Ok(())) {
        signature(path)
    } else {
        None
    };
    let mut identity = Identity::default();
    let mut notary = tr::not_confirmed();
    let mut claims = None;
    if verified == Some(Ok(())) {
        identity = identity_for(path, id);
        claims = probe(
            "/usr/bin/codesign",
            &["--display", "--entitlements", "-", "--xml"],
            Some(path),
        )
        .and_then(|s| entitlements(&s));
        if let Some(text) = probe(
            "/usr/sbin/spctl",
            &["--assess", "--type", "execute", "--verbose=2"],
            Some(path),
        ) {
            notary = assessment(&text);
        }
    }
    if !stamp.unchanged() {
        return Err(tr::changed().into());
    }
    record(&mut identity, id);
    let status = match verified {
        Some(Ok(())) => tr::valid_signature(),
        Some(Err(e)) => e,
        None => tr::sec_no_trust(),
    };
    let mut rows = vec![
        path.display().to_string(),
        id.into(),
        format!(
            "{} · {}",
            tr::publisher(),
            identity.developer.as_deref().unwrap_or(tr::missing_info())
        ),
        format!(
            "Team ID · {}",
            identity.team.as_deref().unwrap_or(tr::missing_info())
        ),
        status.into(),
        format!("Gatekeeper · {notary}"),
    ];
    if let Some(warning) = identity.warning {
        rows.insert(0, warning);
    }
    let declared = declarations(&info);
    rows.push(format!("{} · {}", tr::declarations(), declared.len()));
    rows.extend(declared);
    if let Some(keys) = claims {
        rows.push(format!("{} · {}", tr::access_claims(), keys.len()));
        rows.extend(keys);
    } else {
        rows.push(format!("{} · {}", tr::access_claims(), tr::missing_info()));
    }
    Ok(Report {
        coverage: vec![tr::privacy_hint().into()],
        completed: true,
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambiguous_output_is_never_an_all_clear() {
        assert_eq!(state("enabled\n", "enabled", "disabled"), Some(true));
        assert_eq!(state("disabled", "enabled", "disabled"), Some(false));
        for value in ["unknown", "enabled (custom)", "not enabled", ""] {
            assert_eq!(state(value, "enabled", "disabled"), None);
        }
        assert_eq!(
            assessment("accepted\nsource=Developer ID"),
            tr::not_confirmed()
        );
        assert_eq!(
            assessment("accepted\nsource=Notarized Developer ID"),
            tr::notarized()
        );
        assert_eq!(assessment("source=Mac App Store"), "Mac App Store");
    }
    #[test]
    fn team_changes_remain_visible() {
        assert!(compare(None, "ABC1234567").is_none());
        assert!(compare(Some("ABC1234567"), "ABC1234567").is_none());
        let message = compare(Some("ABC1234567"), "XYZ1234567").unwrap();
        assert!(message.contains("ABC1234567 → XYZ1234567"));
        assert!(!valid_team("not set"));
    }
    #[test]
    fn descriptions_and_entitlements_are_separate() {
        let mut info = plist::Dictionary::new();
        info.insert("NSCameraUsageDescription".into(), "Take\n  pictures".into());
        info.insert("CFBundleName".into(), "Example".into());
        let rows = declarations(&info);
        assert_eq!(
            rows,
            vec![format!("{} · Take pictures", tr::access_camera())]
        );
        let xml = r#"Executable=/tmp/example
<plist version="1.0"><dict><key>com.apple.security.device.camera</key><false/><key>com.apple.security.network.client</key><true/><key>com.apple.application-identifier</key><string>hidden</string></dict></plist>"#;
        assert_eq!(
            entitlements(xml).unwrap(),
            ["com.apple.security.network.client"]
        );
        assert!(entitlements("unavailable").is_none());
    }
    #[test]
    #[ignore = "Requires a Developer ID signed, notarized Mac application"]
    fn signed_app_report() {
        let path = std::env::var("SECURITY_APP").unwrap();
        let report = details(Path::new(&path)).unwrap();
        assert!(report.rows.iter().any(|r| r == tr::valid_signature()));
        assert!(
            report
                .rows
                .iter()
                .any(|r| r.strip_prefix("Team ID · ").is_some_and(valid_team))
        );
        assert!(report.rows.iter().any(|r| r.ends_with(tr::notarized())));
    }
}
