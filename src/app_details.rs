//! Native detail view. Remote information is optional and never controls installation.
mod store;
use crate::{
    browser::frame,
    catalog::{App, Status},
    discovery::fetch,
    i18n as tr,
};
use objc2::{
    AnyThread, MainThreadOnly,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::{NSData, NSString, NSURL};
use std::{
    cell::RefCell,
    thread::{self, JoinHandle},
};

#[derive(Default)]
struct Extra {
    archived: bool,
    rating: Option<String>,
    license: Option<String>,
    releases: Vec<String>,
    screenshot: Option<Vec<u8>>,
}

fn screenshot_url(repo: &str, readme: &str) -> Option<String> {
    let root = format!("https://raw.githubusercontent.com/{repo}/");
    for piece in readme.split(['(', ')', '"', '\'', ' ', '\n', '\r', '<', '>']) {
        let lower = piece.to_ascii_lowercase();
        if !["screenshot", "preview", "screen-shot", "screen_shot"]
            .iter()
            .any(|s| lower.contains(s))
            || !lower.ends_with(".png")
        {
            continue;
        }
        let path = piece.strip_prefix("./").unwrap_or(piece);
        let relative = path.strip_prefix(&root).unwrap_or(path);
        if relative.split('/').any(|p| {
            p.is_empty()
                || p == ".."
                || !p
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        }) {
            continue;
        }
        return Some(if path.starts_with(&root) {
            path.into()
        } else {
            format!("{root}HEAD/{relative}")
        });
    }
    // GitHub now embeds uploads as opaque asset IDs rather than file names.
    readme
        .lines()
        .filter(|line| {
            line.contains("<img")
                && (line.contains("width=") || line.to_ascii_lowercase().contains("screenshot"))
        })
        .flat_map(|line| line.split('"'))
        .find(|url| {
            url.strip_prefix("https://github.com/user-attachments/assets/")
                .is_some_and(|id| {
                    id.len() == 36 && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
                })
        })
        .map(str::to_owned)
}

fn asset_url(url: String) -> Option<String> {
    if !url.starts_with("https://github.com/user-attachments/") {
        return Some(url);
    }
    let result = std::process::Command::new("/usr/bin/curl")
        .args([
            "-q",
            "-fsI",
            "--max-time",
            "5",
            "-o",
            "/dev/null",
            "-w",
            "%{redirect_url}",
            &url,
        ])
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    let location = String::from_utf8(result.stdout).ok()?;
    let host = location.strip_prefix("https://")?.split('/').next()?;
    let valid = host == "user-images.githubusercontent.com"
        || host == "private-user-images.githubusercontent.com"
        || (host.starts_with("github-production-user-asset-")
            && host.ends_with(".s3.amazonaws.com")
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b)));
    valid.then_some(location)
}
fn screenshot(repo: &str) -> Option<Vec<u8>> {
    let readme = fetch(
        &format!("https://raw.githubusercontent.com/{repo}/HEAD/README.md"),
        500_000,
    )?;
    let url = screenshot_url(repo, std::str::from_utf8(&readme).ok()?)?;
    let data = fetch(&asset_url(url)?, 4_000_000)?;
    if !data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") || data.len() < 24 {
        return None;
    }
    let size = |n| u32::from_be_bytes(data[n..n + 4].try_into().unwrap());
    ((1..=5000).contains(&size(16)) && (1..=5000).contains(&size(20))).then_some(data)
}

fn feed_entries(xml: &str) -> Vec<String> {
    xml.split("<entry>")
        .skip(1)
        .filter_map(|entry| {
            let tag = entry
                .split_once("<id>")?
                .1
                .split_once("</id>")?
                .0
                .rsplit('/')
                .next()?;
            let date = entry.split_once("<updated>")?.1.get(..10)?;
            Some(format!("{date}    {tag}"))
        })
        .take(5)
        .collect()
}
fn release_feed(repo: &str) -> Vec<String> {
    fetch(
        &format!("https://github.com/{repo}/releases.atom"),
        2_000_000,
    )
    .map(|b| feed_entries(&String::from_utf8_lossy(&b)))
    .unwrap_or_default()
}

fn repository(data: &[u8]) -> (Option<String>, bool) {
    let Ok(info) = serde_json::from_slice::<serde_json::Value>(data) else {
        return (None, false);
    };
    let license = info["license"]["spdx_id"]
        .as_str()
        .filter(|v| *v != "NOASSERTION")
        .map(str::to_owned);
    (license, info["archived"].as_bool() == Some(true))
}
fn fallback_license(repo: &str) -> Option<String> {
    let file = fetch(
        &format!("https://raw.githubusercontent.com/{repo}/HEAD/LICENSE"),
        100_000,
    )?;
    let title = std::str::from_utf8(&file).ok()?.lines().next()?.trim();
    match title {
        "MIT License" => Some("MIT".into()),
        "BSD 3-Clause License" => Some("BSD-3-Clause".into()),
        "BSD 2-Clause License" => Some("BSD-2-Clause".into()),
        _ => None,
    }
}
fn load(repo: String) -> Extra {
    thread::scope(|s| {
        let image = s.spawn(|| screenshot(&repo));
        let tags = s.spawn(|| release_feed(&repo));
        let (license, archived) = fetch(&format!("https://api.github.com/repos/{repo}"), 500_000)
            .as_deref()
            .map(repository)
            .unwrap_or_default();
        Extra {
            archived,
            rating: None,
            license: license.or_else(|| fallback_license(&repo)),
            releases: tags.join().unwrap_or_default(),
            screenshot: image.join().ok().flatten(),
        }
    })
}

#[derive(Clone, PartialEq)]
struct Request {
    repo: Option<String>,
    store: Option<(u64, &'static str)>,
}
impl Request {
    fn fetch(self) -> Extra {
        let mut extra = self.repo.map(load).unwrap_or_default();
        if let Some(listing) = self.store.and_then(store::load) {
            extra.rating = listing.rating;
            if extra.screenshot.is_none() {
                extra.screenshot = listing.screenshot;
            }
        }
        extra
    }
}

pub struct Details {
    archived: Retained<NSTextField>,
    rating: Retained<NSTextField>,
    view: Retained<NSView>,
    icon: Retained<NSImageView>,
    title: Retained<NSTextField>,
    desc: Retained<NSTextField>,
    version: Retained<NSTextField>,
    arch: Retained<NSTextField>,
    license: Retained<NSTextField>,
    history: Vec<Retained<NSTextField>>,
    image: Retained<NSImageView>,
    empty: Retained<NSTextField>,
    security: Retained<NSButton>,
    action: Retained<NSButton>,
    uninstall: Retained<NSButton>,
    home: Retained<NSButton>,
    source: Retained<NSButton>,
    request: RefCell<Option<Request>>,
    job: RefCell<Option<(Request, JoinHandle<Extra>)>>,
}
impl Details {
    pub fn new(parent: &NSView, target: &AnyObject) -> Self {
        let mtm = parent.mtm();
        let view = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 686., 464.));
        view.setHidden(true);
        parent.addSubview(&view);
        let label = |x, y, w, text: &str, size, bold| {
            let f = NSTextField::labelWithString(&NSString::from_str(text), mtm);
            f.setFont(Some(&*if bold {
                NSFont::boldSystemFontOfSize(size)
            } else {
                NSFont::systemFontOfSize(size)
            }));
            f.setFrame(frame(x, y, w, 24.));
            f.setMaximumNumberOfLines(1);
            f.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            view.addSubview(&f);
            f
        };
        let button = |x, y, w, text: &str, selector: Sel| {
            // SAFETY: All actions belong to the owning menu controller.
            let btn = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text),
                    Some(target),
                    Some(selector),
                    mtm,
                )
            };
            btn.setFrame(frame(x, y, w, 30.));
            view.addSubview(&btn);
            btn
        };
        button(19., 423., 105., tr::go_back(), sel!(backToList:));
        let security = button(128., 423., 253., tr::sec_title(), sel!(inspectSecurity:));
        let home = button(385., 423., 130., tr::website(), sel!(visitWebsite:));
        let source = button(518., 423., 150., tr::source_repo(), sel!(openRepo:));
        let icon = crate::icons::view(&view, frame(20., 333., 74., 74.));
        let title = label(108., 372., 392., "", 18., true);
        let version = label(108., 345., 392., "", 12., false);
        version.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let uninstall = button(508., 354., 160., tr::remove_app(), sel!(uninstallApp:));
        let action = button(508., 354., 160., "", sel!(installApp:));
        let desc = label(24., 303., 638., "", 13., false);
        let image = crate::icons::view(&view, frame(24., 30., 346., 252.));
        let empty = label(25., 150., 344., "", 13., false);
        empty.setAlignment(NSTextAlignment::Center);
        empty.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let arch = label(387., 258., 280., "", 12., false);
        let license = label(387., 231., 280., "", 12., false);
        let archived = label(387., 209., 280., tr::archived_repo(), 12., true);
        archived.setTextColor(Some(&NSColor::systemOrangeColor()));
        archived.setToolTip(Some(&archived.stringValue()));
        label(387., 184., 280., tr::release_history(), 14., true);
        let history = (0..5)
            .map(|i| label(387., 158. - i as f64 * 24., 280., "", 12., false))
            .collect();
        let rating = label(387., 26., 279., "", 12., true);
        Self {
            archived,
            rating,
            view,
            icon,
            title,
            desc,
            version,
            arch,
            license,
            history,
            image,
            empty,
            security,
            action,
            uninstall,
            home,
            source,
            request: Default::default(),
            job: Default::default(),
        }
    }
    pub fn selected_icon(&self) -> Option<(usize, &NSImageView)> {
        (!self.view.isHidden()).then(|| (self.action.tag() as usize, &*self.icon))
    }
    pub fn show(&self, app: &App, id: usize, busy: bool) {
        self.view.setHidden(false);
        self.icon.setImage(None);
        self.title.setStringValue(&NSString::from_str(&app.name));
        self.desc.setStringValue(&NSString::from_str(&app.desc));
        self.desc.setToolTip(Some(&self.desc.stringValue()));
        self.version.setStringValue(&NSString::from_str(&format!(
            "{} · {}",
            app.token, app.version
        )));
        self.arch.setStringValue(&NSString::from_str(&format!(
            "{} · {}",
            tr::arch_name(),
            app.architecture
        )));
        self.security.setTag(id as isize);
        self.security.setHidden(app.local_path.is_none());
        self.security.setEnabled(!busy);
        self.home.setTag(id as isize);
        self.home.setEnabled(!app.homepage.is_empty());
        let installed = crate::uninstall::eligible(app);
        self.action.setHidden(installed);
        self.uninstall.setHidden(!installed);
        self.uninstall.setEnabled(installed && !busy);
        self.uninstall.setTag(id as isize);
        self.action.setTag(id as isize);
        self.action.setTitle(&NSString::from_str(match app.status {
            Status::Available => tr::install_button(),
            Status::Installed => tr::in_brew(),
            Status::Adopt => tr::adopt_button(),
            Status::Local | Status::Standalone => tr::local(),
        }));
        self.action
            .setEnabled(!busy && matches!(app.status, Status::Available | Status::Adopt));
        let request = Request {
            repo: app.repo.clone(),
            store: if app.status != Status::Standalone {
                store::listing(&app.token)
            } else {
                None
            },
        };
        self.request.take();
        self.source.setEnabled(app.repo.is_some());
        self.paint(Extra::default());
        if request.repo.is_some() || request.store.is_some() {
            self.empty
                .setStringValue(&NSString::from_str(tr::fetching_info()));
            self.start(&request);
            self.request.replace(Some(request));
        }
    }
    fn start(&self, request: &Request) {
        if self.pending() {
            return;
        }
        let key = request.clone();
        self.job
            .replace(Some((key.clone(), thread::spawn(move || key.fetch()))));
    }
    fn paint(&self, extra: Extra) {
        self.archived.setHidden(!extra.archived);
        self.rating.setStringValue(&NSString::from_str(
            extra.rating.as_deref().unwrap_or_default(),
        ));
        self.license.setStringValue(&NSString::from_str(&format!(
            "{} · {}",
            tr::license_name(),
            extra.license.as_deref().unwrap_or(tr::missing_info())
        )));
        for (i, f) in self.history.iter().enumerate() {
            f.setStringValue(&NSString::from_str(
                extra
                    .releases
                    .get(i)
                    .map_or(if i == 0 { tr::missing_info() } else { "" }, String::as_str),
            ));
            f.setToolTip(Some(&f.stringValue()));
        }
        let img = extra
            .screenshot
            .and_then(|data| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&data)));
        self.empty
            .setStringValue(&NSString::from_str(tr::no_preview()));
        self.empty.setHidden(img.is_some());
        self.image.setImage(img.as_deref());
    }
    pub fn pending(&self) -> bool {
        self.job.borrow().is_some()
    }
    pub fn poll(&self) {
        if !self
            .job
            .borrow()
            .as_ref()
            .is_some_and(|(_, h)| h.is_finished())
        {
            return;
        }
        let (slug, job) = self.job.take().unwrap();
        if let Some(current) = self.request.borrow().as_ref() {
            if *current == slug {
                self.paint(job.join().unwrap_or_default())
            } else {
                self.start(current)
            }
        }
    }
    pub fn hide(&self) {
        self.request.take();
        self.view.setHidden(true);
    }
    pub fn open_repo(&self) {
        if let Some(repo) = self.request.borrow().as_ref().and_then(|r| r.repo.as_ref())
            && let Some(url) =
                NSURL::URLWithString(&NSString::from_str(&format!("https://github.com/{repo}")))
        {
            NSWorkspace::sharedWorkspace().openURL(&url);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_archive_status_triggers_warning() {
        assert_eq!(repository(br#"{"archived":true}"#), (None, true));
        assert_eq!(
            repository(br#"{"license":{"spdx_id":"MIT"},"archived":false}"#),
            (Some("MIT".to_owned()), false)
        );
        assert_eq!(repository(br#"{"message":"rate limit"}"#), (None, false));
    }
    #[test]
    fn reads_atom_without_treating_html_as_commands() {
        assert_eq!(
            feed_entries(
                "<entry><id>tag:github/123/v1.2</id><updated>2026-04-04T20:51:59Z</updated></entry>"
            ),
            ["2026-04-04    v1.2"]
        );
        assert!(feed_entries("<html>error</html>").is_empty());
    }
    #[test]
    fn screenshot_is_repo_scoped() {
        assert_eq!(
            screenshot_url("org/app", "![pic](docs/screenshot.png)").as_deref(),
            Some("https://raw.githubusercontent.com/org/app/HEAD/docs/screenshot.png")
        );
        for bad in [
            "../screenshot.png",
            "https://bad.example/screenshot.png",
            "https://raw.githubusercontent.com/org/other/main/screenshot.png",
        ] {
            assert!(screenshot_url("org/app", bad).is_none());
        }
    }
}
