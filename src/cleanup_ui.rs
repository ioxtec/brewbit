use crate::cleanup::review::{self, Category, Item};
use crate::{
    browser::frame,
    catalog::App,
    cleanup::{self, Group, Kind, Result},
    i18n as tr, uninstall,
};
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSButton, NSFont, NSLineBreakMode,
    NSPopUpButton, NSScrollView, NSTextField, NSView,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSString};

pub enum Task {
    Dashboard,
    RollbackList,
    Rollback(Box<crate::rollback::Item>),
    Retention,
    Sync(bool),
    Compare,
    Profile(std::path::PathBuf),
    InstallMas,
    Security(bool),
    Privacy(std::path::PathBuf),
    Export(std::path::PathBuf),
    Import(std::path::PathBuf),
    Restore(Vec<crate::migration::Package>),
    Scan,
    Review(Category),
    Trash(Category, Vec<Item>),
    Inspect(App),
    Clean(Group),
    Remove(uninstall::Plan),
}
pub enum Preview {
    Dashboard(String),
    Copies(Vec<crate::rollback::Item>),
    Comparison(Vec<crate::backup::Comparison>),
    Profile(Vec<crate::migration::Package>),
    Security(crate::security::Report),
    Packages(Vec<crate::migration::Package>),
    Groups(Vec<Result<Group>>),
    Items(Category, Vec<Item>),
    App(Box<uninstall::Plan>),
    Finished(String),
}
impl Task {
    pub fn run(self, progress: impl FnMut(String)) -> Result<Preview> {
        match self {
            Self::Dashboard => crate::dashboard::load().map(Preview::Dashboard),
            Self::RollbackList => Ok(Preview::Copies(crate::rollback::list())),
            Self::Rollback(item) => crate::rollback::restore(*item).map(Preview::Finished),
            Self::Retention => {
                crate::rollback::prune();
                Ok(Preview::Finished(tr::retention_saved().into()))
            }
            Self::Compare => crate::backup::compare().map(Preview::Comparison),
            Self::Sync(enable) => {
                crate::backup::sync()?;
                if enable {
                    crate::backup::enable(true)
                }
                Ok(Preview::Finished(tr::synced().into()))
            }
            Self::Profile(path) => crate::migration::missing(&path).map(Preview::Profile),
            Self::InstallMas => {
                let start = std::time::Instant::now();
                let result = cleanup::brew_output(&["install", "--formula", "mas"]);
                crate::activity::Entry::new(
                    crate::activity::Kind::Install,
                    "mas",
                    "",
                    start,
                    result.is_ok(),
                )
                .save();
                result.map(|_| Preview::Finished(tr::mas_ready().into()))
            }
            Self::Privacy(path) => crate::security::privacy::details(&path).map(Preview::Security),
            Self::Security(online) => {
                Ok(Preview::Security(crate::security::audit(online, progress)))
            }
            Self::Export(path) => crate::migration::export(&path).map(Preview::Finished),
            Self::Import(path) => crate::migration::missing(&path).map(Preview::Packages),
            Self::Restore(packages) => crate::migration::restore(packages).map(Preview::Finished),
            Self::Scan => Ok(Preview::Groups(
                [Kind::Brew, Kind::Deps, Kind::Downloads]
                    .into_iter()
                    .map(Group::scan)
                    .collect(),
            )),
            Self::Review(kind) => review::scan(kind).map(|items| Preview::Items(kind, items)),
            Self::Trash(kind, items) => {
                let start = std::time::Instant::now();
                let result = review::apply(&items, kind);
                crate::activity::Entry::new(
                    crate::activity::Kind::Trash,
                    kind.title(),
                    "",
                    start,
                    result.is_ok(),
                )
                .save();
                result.map(|_| Preview::Finished(tr::trash_done(items.len())))
            }
            Self::Inspect(app) => uninstall::Plan::scan(app).map(Box::new).map(Preview::App),
            Self::Clean(group) => group.apply().map(Preview::Finished),
            Self::Remove(plan) => {
                let start = std::time::Instant::now();
                let name = plan.app.token.clone();
                let result = plan.apply();
                crate::activity::Entry::new(
                    crate::activity::Kind::Remove,
                    &name,
                    "",
                    start,
                    result.is_ok(),
                )
                .save();
                result.map(Preview::Finished)
            }
        }
    }
}

fn dialog(mtm: MainThreadMarker, title: &str, hint: &str) -> Retained<NSAlert> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(hint));
    alert
}
fn confirm(alert: &NSAlert) -> bool {
    alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
    let action = alert.addButtonWithTitle(&NSString::from_str(tr::remove_confirm()));
    action.setHasDestructiveAction(true);
    alert.runModal() == NSAlertFirstButtonReturn + 1
}
pub(crate) fn list(mtm: MainThreadMarker, rows: &[String]) -> Retained<NSScrollView> {
    let height = (rows.len() as f64 * 26. + 10.).max(40.);
    let scroll = NSScrollView::initWithFrame(
        NSScrollView::alloc(mtm),
        frame(0., 0., 550., height.min(286.)),
    );
    scroll.setHasVerticalScroller(true);
    let doc = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 528., height));
    for (i, line) in rows.iter().enumerate() {
        let text = NSString::from_str(line);
        let label = NSTextField::labelWithString(&text, mtm);
        label.setFrame(frame(8., height - 28. - 26. * i as f64, 516., 20.));
        label.setMaximumNumberOfLines(1);
        label.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
        label.setToolTip(Some(&text));
        label.setFont(Some(&NSFont::systemFontOfSize(12.)));
        doc.addSubview(&label);
    }
    scroll.setDocumentView(Some(&doc));
    doc.scrollPoint(NSPoint::new(0., height));
    scroll
}
const CATEGORIES: [Category; 7] = [
    Category::Ghost,
    Category::Stale,
    Category::Installers,
    Category::Xcode,
    Category::Cargo,
    Category::Npm,
    Category::Docker,
];

fn overview(
    mtm: MainThreadMarker,
    scans: Vec<Result<Group>>,
) -> (Retained<NSAlert>, Retained<NSPopUpButton>, Vec<Group>) {
    let alert = dialog(mtm, "Smart Clean", tr::clean_hint());
    let view = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 470., 155.));
    let mut groups = Vec::new();
    for (i, scan) in scans.into_iter().enumerate() {
        let g = match scan {
            Ok(group) => group,
            Err(error) => {
                let kind = [Kind::Brew, Kind::Deps, Kind::Downloads][i];
                let label = NSTextField::labelWithString(
                    &NSString::from_str(&format!("{} · {}", kind.title(), tr::check_failed())),
                    mtm,
                );
                label.setFrame(frame(4., 123. - 34. * i as f64, 462., 23.));
                label.setToolTip(Some(&NSString::from_str(&error)));
                view.addSubview(&label);
                continue;
            }
        };
        let title = NSTextField::labelWithString(&NSString::from_str(g.kind.title()), mtm);
        title.setFrame(frame(4., 123. - 34. * i as f64, 310., 23.));
        view.addSubview(&title);
        let value = if g.rows.is_empty() {
            tr::empty_cleanup()
        } else if g.estimate.is_empty() {
            tr::missing_info()
        } else {
            &g.estimate
        };
        let size = NSTextField::labelWithString(&NSString::from_str(value), mtm);
        size.setFrame(frame(307., 123. - 34. * i as f64, 158., 23.));
        size.setAlignment(objc2_app_kit::NSTextAlignment::Right);
        view.addSubview(&size);
        groups.push(g);
    }
    groups.retain(|g| !g.rows.is_empty());
    let picker = NSPopUpButton::initWithFrame_pullsDown(
        NSPopUpButton::alloc(mtm),
        frame(0., 9., 470., 30.),
        false,
    );
    for group in &groups {
        picker.addItemWithTitle(&NSString::from_str(group.kind.title()));
    }
    for kind in CATEGORIES {
        picker.addItemWithTitle(&NSString::from_str(kind.title()));
    }
    view.addSubview(&picker);
    alert.setAccessoryView(Some(&view));
    (alert, picker, groups)
}
pub fn verify(mtm: MainThreadMarker) {
    let (_alert, picker, groups) = overview(mtm, vec![Err("Offline".into())]);
    assert!(groups.is_empty());
    assert_eq!(picker.numberOfItems() as usize, CATEGORIES.len());
}
fn smart_clean(mtm: MainThreadMarker, scans: Vec<Result<Group>>) -> Option<Task> {
    let (alert, picker, mut groups) = overview(mtm, scans);
    alert.addButtonWithTitle(&NSString::from_str(tr::app_info_clean()));
    alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
    if alert.runModal() != NSAlertFirstButtonReturn {
        return None;
    }
    let index = usize::try_from(picker.indexOfSelectedItem()).ok()?;
    if index >= groups.len() {
        return Some(Task::Review(*CATEGORIES.get(index - groups.len())?));
    }
    let group = groups.remove(index);
    let title = format!("{} · {}", group.kind.title(), group.estimate);
    let preview = dialog(
        mtm,
        &title,
        if group.kind == Kind::Deps {
            tr::clean_confirm()
        } else {
            tr::permanent_clean()
        },
    );
    preview.setAccessoryView(Some(&list(mtm, &group.rows)));
    confirm(&preview).then_some(Task::Clean(group))
}

fn uninstall_dialog(mtm: MainThreadMarker, mut plan: uninstall::Plan) -> Option<Task> {
    let title = format!("{} · {}", plan.app.name, plan.version());
    let local = plan.app.status == crate::catalog::Status::Standalone;
    let dialog = dialog(
        mtm,
        &title,
        if local {
            tr::trash_hint()
        } else {
            tr::remove_hint()
        },
    );
    let view = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 510., 108.));
    let path = plan
        .app
        .local_path
        .as_ref()
        .map_or_else(|| plan.app.token.clone(), |p| p.display().to_string());
    let text = NSString::from_str(&format!(
        "{} · {}",
        plan.app_size
            .map(cleanup::size)
            .unwrap_or_else(|| tr::missing_info().into()),
        path
    ));
    let label = NSTextField::labelWithString(&text, mtm);
    label.setFrame(frame(0., 80., 510., 22.));
    label.setToolTip(Some(&text));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
    view.addSubview(&label);
    let mut options = vec![];
    for (i, (file, bytes)) in plan.extras.iter().enumerate() {
        let text = NSString::from_str(&format!(
            "{}  ·  {}",
            cleanup::size(*bytes),
            file.path.display()
        ));
        // SAFETY: Only read checkbox states after the modal dialog returns.
        let check = unsafe { NSButton::checkboxWithTitle_target_action(&text, None, None, mtm) };
        check.setFrame(frame(1., 45. - 32. * i as f64, 505., 24.));
        check.setToolTip(Some(&text));
        check.setState(0);
        view.addSubview(&check);
        options.push(check);
    }
    if options.is_empty() && !local {
        let note = NSTextField::labelWithString(&NSString::from_str(tr::no_extras()), mtm);
        note.setFrame(frame(0., 42., 510., 23.));
        view.addSubview(&note);
    }
    dialog.setAccessoryView(Some(&view));
    if !confirm(&dialog) {
        return None;
    }
    plan.extras = plan
        .extras
        .into_iter()
        .zip(options)
        .filter_map(|(item, check)| (check.state() == 1).then_some(item))
        .collect();
    Some(Task::Remove(plan))
}

pub fn present(mtm: MainThreadMarker, result: Result<Preview>) -> Option<Task> {
    NSApplication::sharedApplication(mtm).activate();
    match result {
        Ok(Preview::Dashboard(json)) => {
            if let Err(e) = crate::dashboard::show(mtm, json) {
                dialog(mtm, tr::dashboard_title(), &e).runModal();
            }
            None
        }
        Ok(Preview::Copies(items)) => crate::rollback_ui::show(mtm, items),
        Ok(Preview::Comparison(reports)) => {
            crate::backup_ui::compare(mtm, reports);
            None
        }
        Ok(Preview::Profile(packages)) => crate::migration_ui::select(mtm, packages, true),
        Ok(Preview::Security(report)) => {
            crate::security_ui::show(mtm, report);
            None
        }
        Ok(Preview::Packages(packages)) => crate::migration_ui::select(mtm, packages, false),
        Ok(Preview::Items(kind, items)) => review_items(mtm, kind, items),
        Ok(Preview::Groups(groups)) => smart_clean(mtm, groups),
        Ok(Preview::App(plan)) => uninstall_dialog(mtm, *plan),
        Ok(Preview::Finished(text)) | Err(text) => {
            dialog(mtm, "Brewbit", &text).runModal();
            None
        }
    }
}

// Bound native view creation even for a registry containing thousands of crates.
fn review_items(mtm: MainThreadMarker, kind: Category, items: Vec<Item>) -> Option<Task> {
    if items.is_empty() {
        dialog(mtm, kind.title(), tr::empty_cleanup()).runModal();
        return None;
    }
    const PAGE: usize = 80;
    let mut selected = vec![false; items.len()];
    let mut start = 0;
    let total = cleanup::size(items.iter().map(|i| i.bytes).sum());
    loop {
        let end = (start + PAGE).min(items.len());
        let title = format!("{} · {}", kind.title(), total);
        let mut hint = tr::review_old().to_owned();
        if kind == Category::Ghost {
            hint.push_str(&format!("\n{}", tr::ghost_warning()));
        }
        hint.push_str(&format!("\n{}", tr::range(start + 1, end, items.len())));
        let alert = dialog(mtm, &title, &hint);
        let height = (end - start) as f64 * 28. + 8.;
        let scroll = NSScrollView::initWithFrame(
            NSScrollView::alloc(mtm),
            frame(0., 0., 550., height.min(300.)),
        );
        scroll.setHasVerticalScroller(true);
        let doc = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 528., height));
        let mut checks = vec![];
        for (i, item) in items[start..end].iter().enumerate() {
            // SAFETY: No target or action. State is read after the modal closes.
            let check = unsafe {
                NSButton::checkboxWithTitle_target_action(
                    &NSString::from_str(&item.row()),
                    None,
                    None,
                    mtm,
                )
            };
            check.setFrame(frame(5., height - 28. * (i + 1) as f64, 516., 24.));
            check.setToolTip(Some(&NSString::from_str(&item.path())));
            check.setState(isize::from(selected[start + i]));
            doc.addSubview(&check);
            checks.push(check);
        }
        scroll.setDocumentView(Some(&doc));
        doc.scrollPoint(NSPoint::new(0., height));
        alert.setAccessoryView(Some(&scroll));
        alert.addButtonWithTitle(&NSString::from_str(tr::review_selection()));
        alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
        if items.len() > PAGE {
            alert.addButtonWithTitle(&NSString::from_str(tr::review_next()));
        }
        let action = alert.runModal() - NSAlertFirstButtonReturn;
        for (state, check) in selected[start..end].iter_mut().zip(checks) {
            *state = check.state() == 1;
        }
        match action {
            0 if selected.iter().any(|s| *s) => break,
            0 => {
                dialog(mtm, kind.title(), tr::pick_item()).runModal();
            }
            2 => start = end % items.len(),
            _ => return None,
        }
    }
    let chosen: Vec<_> = items
        .into_iter()
        .zip(selected)
        .filter_map(|(i, s)| s.then_some(i))
        .collect();
    let title = format!(
        "{} · {} · {}",
        kind.title(),
        chosen.len(),
        cleanup::size(chosen.iter().map(|i| i.bytes).sum())
    );
    let alert = dialog(mtm, &title, tr::review_old());
    let paths: Vec<_> = chosen.iter().map(Item::path).collect();
    alert.setAccessoryView(Some(&list(mtm, &paths)));
    alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
    alert
        .addButtonWithTitle(&NSString::from_str(tr::to_trash()))
        .setHasDestructiveAction(true);
    (alert.runModal() == NSAlertFirstButtonReturn + 1).then_some(Task::Trash(kind, chosen))
}
