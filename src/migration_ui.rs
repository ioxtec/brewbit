use crate::{browser::frame, cleanup_ui::Task, i18n as tr, migration::Package};
use objc2::MainThreadOnly;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSButton, NSModalResponseOK, NSOpenPanel,
    NSSavePanel, NSScrollView, NSView,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSString, NSURL, ns_string};
use std::path::PathBuf;

pub fn choose(mtm: MainThreadMarker) -> Option<Task> {
    NSApplication::sharedApplication(mtm).activate();
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(tr::migration()));
    alert.setInformativeText(&NSString::from_str(tr::migration_hint()));
    for label in [tr::export_list(), tr::restore_list(), tr::cancel()] {
        alert.addButtonWithTitle(&NSString::from_str(label));
    }
    let export = match alert.runModal() - NSAlertFirstButtonReturn {
        0 => true,
        1 => false,
        _ => return None,
    };
    let panel = if export {
        let save = NSSavePanel::savePanel(mtm);
        save.setNameFieldStringValue(ns_string!("Brewfile"));
        save
    } else {
        NSOpenPanel::openPanel(mtm).into_super()
    };
    if let Some(dir) = std::env::home_dir()
        .map(|p| p.join("Library/Mobile Documents/com~apple~CloudDocs"))
        .filter(|p| p.is_dir())
    {
        panel.setDirectoryURL(Some(&NSURL::fileURLWithPath_isDirectory(
            &NSString::from_str(&dir.to_string_lossy()),
            true,
        )));
    }
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let path = PathBuf::from(panel.URL()?.path()?.to_string());
    Some(if export {
        Task::Export(path)
    } else {
        Task::Import(path)
    })
}

pub fn select(mtm: MainThreadMarker, packages: Vec<Package>, profile: bool) -> Option<Task> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(
        tr::missing_packages(packages.len()).as_str(),
    ));
    if packages.is_empty() {
        alert.runModal();
        return None;
    }
    alert.setInformativeText(&NSString::from_str(tr::restore_hint()));
    let height = 28. * packages.len() as f64 + 8.;
    let scroll = NSScrollView::initWithFrame(
        NSScrollView::alloc(mtm),
        frame(0., 0., 500., height.min(320.)),
    );
    scroll.setHasVerticalScroller(true);
    let doc = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 478., height));
    let mut checks = vec![];
    for (i, pkg) in packages.iter().enumerate() {
        let title = NSString::from_str(&pkg.line());
        // SAFETY: The dialog reads checkbox state after dismissal, without sending actions.
        let check = unsafe { NSButton::checkboxWithTitle_target_action(&title, None, None, mtm) };
        check.setFrame(frame(6., height - 28. * (i + 1) as f64, 466., 24.));
        check.setToolTip(Some(&title));
        check.setState(if profile { 1 } else { 0 });
        doc.addSubview(&check);
        checks.push(check);
    }
    scroll.setDocumentView(Some(&doc));
    doc.scrollPoint(NSPoint::new(0., height));
    alert.setAccessoryView(Some(&scroll));
    alert.addButtonWithTitle(&NSString::from_str(tr::install()));
    alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
    while alert.runModal() == NSAlertFirstButtonReturn {
        let selected: Vec<_> = packages
            .iter()
            .zip(&checks)
            .filter(|(_, c)| c.state() == 1)
            .map(|(p, _)| p.clone())
            .collect();
        if !selected.is_empty() {
            return Some(Task::Restore(selected));
        }
        alert.setMessageText(&NSString::from_str(tr::select_one()));
    }
    None
}
