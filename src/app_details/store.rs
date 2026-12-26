//! Optional promotional artwork and ratings for known Mac App Store editions.
use super::{Extra, fetch};

pub(super) fn listing(token: &str) -> Option<(u64, &'static str)> {
    Some(match token {
        "slack" => (803453959, "com.tinyspeck.slackmacgap"),
        "trello" => (1278508951, "com.atlassian.trello"),
        "todoist" => (585829637, "com.todoist.mac.Todoist"),
        "telegram" => (747648890, "ru.keepcoder.Telegram"),
        "onedrive" => (823766827, "com.microsoft.OneDrive-mac"),
        "windows-app" => (1295203466, "com.microsoft.rdc.macos"),
        "spark" => (1176895641, "com.readdle.smartemail-Mac"),
        "bitwarden" => (1352778147, "com.bitwarden.desktop"),
        _ => return None,
    })
}

fn metadata(data: &[u8], id: u64, bundle: &str) -> Option<(Option<String>, Option<String>)> {
    let json: serde_json::Value = serde_json::from_slice(data).ok()?;
    let item = json["results"]
        .as_array()?
        .iter()
        .find(|r| r["trackId"] == id && r["kind"] == "mac-software" && r["bundleId"] == bundle)?;
    let rating = match (
        item["averageUserRating"].as_f64(),
        item["userRatingCount"].as_u64(),
    ) {
        (Some(score), Some(n)) if n > 0 && (1.0..=5.0).contains(&score) => {
            Some(format!("Mac App Store US · ★ {score:.1} / 5 ({n})"))
        }
        _ => None,
    };
    let url = item["screenshotUrls"][0]
        .as_str()
        .filter(|url| {
            url.starts_with("https://is1-ssl.mzstatic.com/image/")
                && !url.contains(['{', '}', '[', ']'])
        })
        .map(str::to_owned);
    Some((rating, url))
}
pub(super) fn load((id, bundle): (u64, &str)) -> Option<Extra> {
    let data = fetch(
        &format!("https://itunes.apple.com/lookup?id={id}&country=us&entity=macSoftware"),
        500_000,
    )?;
    let (rating, url) = metadata(&data, id, bundle)?;
    let screenshot = url
        .and_then(|url| fetch(&url, 4_000_000))
        .filter(|b| b.starts_with(b"\xff\xd8\xff") || b.starts_with(b"\x89PNG\r\n\x1a\n"));
    Some(Extra {
        rating,
        screenshot,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_rated_mac_editions() {
        let mut data = serde_json::json!({"results":[{"trackId":1,"kind":"mac-software","bundleId":"org.example","averageUserRating":4.3,"userRatingCount":31,"screenshotUrls":["https://is1-ssl.mzstatic.com.example.org/image/a"]}]});
        let read =
            |json: &serde_json::Value| metadata(json.to_string().as_bytes(), 1, "org.example");
        let (score, image) = read(&data).unwrap();
        assert!(score.unwrap().contains("4.3") && image.is_none());
        data["results"][0]["userRatingCount"] = 0.into();
        assert!(read(&data).unwrap().0.is_none());
        data["results"][0]["kind"] = "software".into();
        assert!(read(&data).is_none());
    }
    #[test]
    #[ignore = "Uses a public Apple listing"]
    fn public_store_preview() {
        let info = load(listing("slack").unwrap()).unwrap();
        assert!(info.screenshot.is_some());
    }
}
