//! Finder icons for local bundles and a small in-memory cache for catalog artwork.
use crate::catalog::{App, Status};
use brewbit_installer::catalog::token_ok;
use objc2::{
    AnyThread, MainThreadOnly,
    rc::Retained,
    runtime::{AnyObject, Sel},
};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSCellImagePosition, NSColor, NSImage, NSImageScaling, NSImageView,
    NSView, NSWorkspace,
};
use objc2_foundation::{NSData, NSRect, NSString, NSUserDefaults, ns_string};
use std::{
    collections::HashMap,
    process::Command,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub fn enabled() -> bool {
    !NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("DisableCatalogIcons"))
}

pub fn view(parent: &NSView, frame: NSRect) -> Retained<NSImageView> {
    let v = NSImageView::initWithFrame(NSImageView::alloc(parent.mtm()), frame);
    v.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    parent.addSubview(&v);
    v
}

pub fn local(app: &App) -> Option<Retained<NSImage>> {
    let path = app.local_path.as_ref()?.to_str()?;
    Some(NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path)))
}

const LIMIT: usize = 512 * 1024;
fn valid(bytes: &[u8]) -> bool {
    bytes.len() <= LIMIT && bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0\0\0\x01\0")
}

fn download(token: &str) -> Option<Vec<u8>> {
    if !token_ok(token) {
        return None;
    }
    let output = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "-fs",
            "--max-time",
            "5",
            "--max-filesize",
            &LIMIT.to_string(),
        ])
        .arg(format!(
            "https://raw.githubusercontent.com/alielsokary/CaskFlow/icons/{token}.png"
        ))
        .output()
        .ok()?;
    (output.status.success() && valid(&output.stdout)).then_some(output.stdout)
}

struct Entry {
    image: Option<Retained<NSImage>>,
    fetched: Instant,
}

#[derive(Default)]
pub struct CatalogIcons {
    cache: HashMap<String, Entry>,
    jobs: HashMap<String, JoinHandle<Option<Vec<u8>>>>,
}

impl CatalogIcons {
    pub fn cached(&self, token: &str) -> Option<Retained<NSImage>> {
        self.cache.get(token)?.image.clone()
    }

    pub fn collect(&mut self) {
        let finished: Vec<_> = self
            .jobs
            .iter()
            .filter(|(_, job)| job.is_finished())
            .map(|(key, _)| key.clone())
            .collect();
        for token in finished {
            let image = self
                .jobs
                .remove(&token)
                .unwrap()
                .join()
                .ok()
                .flatten()
                .and_then(|bytes| {
                    NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&bytes))
                });
            if self.cache.len() >= 96
                && let Some(oldest) = self
                    .cache
                    .iter()
                    .min_by_key(|(_, entry)| entry.fetched)
                    .map(|(key, _)| key.clone())
            {
                self.cache.remove(&oldest);
            }
            self.cache.insert(
                token,
                Entry {
                    image,
                    fetched: Instant::now(),
                },
            );
        }
    }

    // Only the main thread touches AppKit. A result is matched by token, never by row number.
    pub fn display(&mut self, view: &NSImageView, app: &App, online: bool, fetch: bool) -> bool {
        if let Some(image) = local(app) {
            view.setContentTintColor(None);
            view.setImage(Some(&image));
            return false;
        }
        let initial = app
            .name
            .chars()
            .find(char::is_ascii_alphanumeric)
            .map(|c| format!("{}.square.fill", c.to_ascii_lowercase()))
            .unwrap_or_else(|| "app.fill".to_owned());
        let placeholder = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(&initial),
            None,
        );
        view.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        view.setImage(placeholder.as_deref());
        if !online || app.status != Status::Available || !token_ok(&app.token) {
            return false;
        }
        if let Some(entry) = self.cache.get(&app.token) {
            if let Some(image) = &entry.image {
                view.setContentTintColor(None);
                view.setImage(Some(image));
                return false;
            }
            if entry.fetched.elapsed() < Duration::from_secs(300) {
                return false;
            }
        }
        if fetch && self.jobs.len() < 3 && !self.jobs.contains_key(&app.token) {
            let token = app.token.clone();
            self.jobs
                .insert(token.clone(), thread::spawn(move || download(&token)));
        }
        true
    }
}

pub fn icon_button(
    parent: &NSView,
    target: &AnyObject,
    frame: NSRect,
    image: &str,
    label: &str,
    action: Sel,
) -> Retained<NSButton> {
    let title = NSString::from_str(label);
    // SAFETY: All selectors take one sender and the menu controller outlives the panel.
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(&title, Some(target), Some(action), parent.mtm())
    };
    button.setFrame(frame);
    button.setBordered(false);
    button.setToolTip(Some(&title));
    button.setAccessibilityLabel(Some(&title));
    if let Some(icon) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(image),
        None,
    ) {
        button.setImage(Some(&icon));
        button.setImagePosition(NSCellImagePosition::ImageOnly);
    }
    parent.addSubview(&button);
    button
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_catalog_images() {
        let mut header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0\0\0\x01\0".to_vec();
        assert!(valid(&header));
        header[16] = 128;
        assert!(!valid(&header));
        header[16] = 0;
        header.resize(LIMIT + 1, 0);
        assert!(!valid(&header));
        assert!(!valid(b"<html>"));
        assert!(download("../bad").is_none());
    }
}
