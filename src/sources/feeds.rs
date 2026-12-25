//! Treat remote versions as display hints only. Never return enclosure URLs.
use std::{
    net::{IpAddr, ToSocketAddrs},
    process::Command,
    time::{Duration, Instant},
};

fn version(text: &str) -> Option<Vec<u64>> {
    let text = text.trim();
    let parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let mut nums = Vec::new();
    for part in parts {
        if nums.len() >= 8 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        nums.push(part.parse().ok()?);
    }
    while nums.last() == Some(&0) {
        nums.pop();
    }
    Some(nums)
}

pub fn supported(value: &str) -> bool {
    version(value).is_some()
}

pub fn newer(target: &str, current: &str) -> bool {
    matches!((version(target),version(current)),(Some(a),Some(b)) if a>b)
}

fn sparkle(text: &str, system: &str, same_build: bool) -> Option<String> {
    let doc = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 30000,
            ..Default::default()
        },
    )
    .ok()?;
    if !doc.root_element().has_tag_name("rss") {
        return None;
    }
    doc.descendants()
        .filter(|n| n.has_tag_name("item"))
        .filter_map(|item| {
            let child = |key: &str| {
                item.children()
                    .find(|c| c.is_element() && c.tag_name().name() == key)
            };
            let field = |key: &str| child(key).and_then(|c| c.text()).map(str::trim);
            if child("channel").is_some() || child("informationalUpdate").is_some() {
                return None;
            }
            let os = version(system)?;
            if let Some(min) = field("minimumSystemVersion")
                && os < version(min)?
            {
                return None;
            }
            if let Some(max) = field("maximumSystemVersion")
                && os > version(max)?
            {
                return None;
            }
            let enclosure = child("enclosure")?;
            let attr = |key: &str| {
                enclosure
                    .attributes()
                    .find(|a| a.name() == key)
                    .map(|a| a.value())
            };
            if !attr("url")?.starts_with("https://")
                || attr("os").is_some_and(|s| s != "macos" && s != "osx")
            {
                return None;
            }
            let display = field("shortVersionString")
                .or_else(|| attr("shortVersionString"))
                .or_else(|| {
                    if !same_build {
                        return None;
                    }
                    field("version")
                        .or_else(|| attr("version"))
                        .filter(|v| v.contains('.'))
                })?;
            Some((version(display)?, display.to_owned()))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, v)| v)
}

fn github(bytes: &[u8]) -> Option<String> {
    let json: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if json["draft"] != false || json["prerelease"] != false {
        return None;
    }
    let tag = json["tag_name"].as_str()?;
    version(tag)?;
    Some(tag.trim_start_matches('v').into())
}

// Feed URLs come from installed bundles. Restrict them to public HTTPS hosts
// and pin the resolved address for curl to avoid a second DNS lookup.
fn host(url: &str) -> Option<&str> {
    if url.len() > 2048
        || !url.is_ascii()
        || url
            .bytes()
            .any(|b| b.is_ascii_control() || matches!(b, b' ' | b'\\' | b'#'))
    {
        return None;
    }
    let (host, _) = url.strip_prefix("https://")?.split_once('/')?;
    if !host.contains('.')
        || host.ends_with(".local")
        || host.parse::<IpAddr>().is_ok()
        || !host.split('.').all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return None;
    }
    Some(host)
}

// GitHub's latest asset URL redirects to a tagged release and then to a CDN.
// Never let curl follow a redirect without validating and pinning the next host.
fn asset_redirect(from: &str, to: &str) -> bool {
    if host(from) != Some("github.com") {
        return false;
    }
    let Some(repo) = crate::discovery::repo(from) else {
        return false;
    };
    let root = format!("https://github.com/{repo}/releases/");
    let Some(path) = from.strip_prefix(&root) else {
        return false;
    };
    if let Some(asset) = path.strip_prefix("latest/download/") {
        return host(to) == Some("github.com")
            && to
                .strip_prefix(&format!("{root}download/"))
                .and_then(|v| v.split_once('/'))
                .is_some_and(|(tag, file)| !tag.is_empty() && file == asset);
    }
    path.starts_with("download/")
        && host(to) == Some("release-assets.githubusercontent.com")
        && to.starts_with(
            "https://release-assets.githubusercontent.com/github-production-release-asset/",
        )
}

fn fetch(url: &str) -> Option<Vec<u8>> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut current = url.to_owned();
    for _ in 0..3 {
        let output = request(&current, deadline)?;
        let split = output.iter().rposition(|b| *b == b'\n')?;
        let (status, next) = std::str::from_utf8(&output[split + 1..])
            .ok()?
            .split_once('\t')?;
        match status {
            "200" if split <= 1048576 => return Some(output[..split].to_vec()),
            "301" | "302" | "303" | "307" | "308" if asset_redirect(&current, next) => {
                current = next.to_owned()
            }
            _ => return None,
        }
    }
    None
}

fn request(url: &str, deadline: Instant) -> Option<Vec<u8>> {
    let domain = host(url)?;
    let address = (domain, 443)
        .to_socket_addrs()
        .ok()?
        .find_map(|s| match s.ip() {
            IpAddr::V4(ip)
                if !(ip.is_private()
                    || ip.is_loopback()
                    || ip.is_link_local()
                    || ip.is_multicast()
                    || ip.is_documentation()
                    || ip.octets()[0] == 0
                    || ip.octets()[0] >= 224
                    || matches!(
                        ip.octets(),
                        [100, 64..=127, _, _] | [198, 18..=19, _, _] | [192, 0, 0, _]
                    )) =>
            {
                Some(ip)
            }
            _ => None,
        })?;
    let remaining = deadline.checked_duration_since(Instant::now())?;
    if remaining.as_millis() == 0 {
        return None;
    }
    let result = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "-gfs",
            "--noproxy",
            "*",
            "--proto",
            "=https",
            "--resolve",
            &format!("{domain}:443:{address}"),
            "--max-time",
            &format!("{:.3}", remaining.as_secs_f64()),
            "--write-out",
            "\n%{http_code}\t%{redirect_url}",
            "--max-filesize",
            "1048576",
            "--user-agent",
            concat!("Brewbit/", env!("CARGO_PKG_VERSION")),
            "--",
            url,
        ])
        .output()
        .ok()?;
    result.status.success().then_some(result.stdout)
}

pub fn appcast(url: &str, system: &str, same_build: bool) -> Option<String> {
    sparkle(std::str::from_utf8(&fetch(url)?).ok()?, system, same_build)
}

fn redirect(repo: &str, location: &str) -> Option<String> {
    let tag = location
        .trim()
        .strip_prefix(&format!("https://github.com/{repo}/releases/tag/"))?;
    version(tag)?;
    Some(tag.trim_start_matches('v').into())
}

pub fn release(repo: &str) -> Option<String> {
    let url = format!("https://github.com/{repo}/releases/latest");
    if crate::discovery::repo(&url).as_deref() != Some(repo) {
        return None;
    }
    // Read only the redirect target. This does not consume GitHub REST API quota.
    if let Ok(out) = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "-gfsI",
            "--proto",
            "=https",
            "--max-time",
            "5",
            "-o",
            "/dev/null",
            "-w",
            "%{redirect_url}",
            "--",
            &url,
        ])
        .output()
        && out.status.success()
        && let Some(tag) = redirect(repo, &String::from_utf8_lossy(&out.stdout))
    {
        return Some(tag);
    }
    github(&fetch(&format!(
        "https://api.github.com/repos/{repo}/releases/latest"
    ))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_numeric_versions_only() {
        assert_eq!(
            redirect("org/app", "https://github.com/org/app/releases/tag/v1.10").as_deref(),
            Some("1.10")
        );
        assert!(redirect("org/app", "https://github.com/other/app/releases/tag/v3.0").is_none());
        assert!(newer("v1.10.0", "1.9"));
        for tag in ["v1.9.0", "1.10-beta", "1..10", "1.8"] {
            assert!(!newer(tag, "1.9"));
        }
        assert!(github(br#"{"tag_name":"v3","draft":false,"prerelease":true}"#).is_none());
        assert_eq!(
            github(br#"{"tag_name":"v3.0","draft":false,"prerelease":false}"#).as_deref(),
            Some("3.0")
        );
    }
    #[test]
    fn skips_channels_incompatible_systems_and_build_numbers() {
        let feed = r#"<rss xmlns:s="urn:sparkle"><channel>
        <item><s:shortVersionString>5</s:shortVersionString><s:minimumSystemVersion>18</s:minimumSystemVersion><enclosure url="https://example.org/a"/></item>
        <item><s:channel>beta</s:channel><enclosure s:shortVersionString="4" url="https://example.org/a"/></item>
        <item><enclosure s:version="9000" url="https://example.org/a"/></item>
        <item><s:shortVersionString>1.8</s:shortVersionString><enclosure url="https://example.org/a"/></item>
        <item><enclosure s:shortVersionString="1.10" url="https://example.org/a"/></item></channel></rss>"#;
        assert_eq!(sparkle(feed, "15.2", true).as_deref(), Some("1.10"));
        assert!(sparkle("<rss>", "15", false).is_none());
    }
    #[test]
    fn only_follow_matching_release_assets() {
        let latest = "https://github.com/org/app/releases/latest/download/appcast.xml";
        let tagged = "https://github.com/org/app/releases/download/v1.2/appcast.xml";
        let cdn = "https://release-assets.githubusercontent.com/github-production-release-asset/42/x?token=abc";
        assert!(asset_redirect(latest, tagged));
        assert!(asset_redirect(tagged, cdn));
        for other in [
            tagged.replace("org/app", "org/other"),
            tagged.replace("appcast.xml", "other"),
            "https://127.0.0.1/x".into(),
            "http://example.org/".into(),
        ] {
            assert!(!asset_redirect(latest, &other));
        }
        assert!(!asset_redirect(
            tagged,
            &cdn.replace(".com/", ".com.example.org/")
        ));
        assert!(!asset_redirect(cdn, tagged));
    }

    #[test]
    fn rejects_local_and_ambiguous_urls() {
        for url in [
            "file:///tmp/x",
            "http://example.org/a",
            "https://127.0.0.1/a",
            "https://localhost/a",
            "https://test.local/a",
            "https://user:pw@example.org/a",
            "https://example.com:43/a",
        ] {
            assert!(host(url).is_none());
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "uses the public iTerm2, Watra and mas release endpoints"]
fn public_feeds() {
    let sparkle = appcast("https://iterm2.com/appcasts/final_modern.xml", "15.0", true);
    let github = release("mas-cli/mas");
    println!("Sparkle {sparkle:?}, GitHub {github:?}");
    assert!(sparkle.is_some() && github.is_some());
    assert!(
        appcast(
            "https://github.com/ioxtec/watra-browser/releases/latest/download/appcast.xml",
            "15.0",
            false
        )
        .is_some()
    );
}
