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
    InstallMas,
    Security(bool),
    Export(std::path::PathBuf),
    Import(std::path::PathBuf),
    Restore(Vec<crate::migration::Package>),
    Scan,
    Inspect(App),
    Clean(Group),
    Remove(uninstall::Plan),
}
pub enum Preview {
    Security(crate::security::Report),
    Packages(Vec<crate::migration::Package>),
    Groups(Vec<Group>),
    App(Box<uninstall::Plan>),
    Finished(String),
}
impl Task {
    pub fn run(self) -> Result<Preview> {
        match self {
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
            Self::Security(online) => Ok(Preview::Security(crate::security::audit(online))),
            Self::Export(path) => crate::migration::export(&path).map(Preview::Finished),
            Self::Import(path) => crate::migration::missing(&path).map(Preview::Packages),
            Self::Restore(packages) => crate::migration::restore(packages).map(Preview::Finished),
            Self::Scan => [Kind::Brew, Kind::Deps, Kind::Downloads]
                .into_iter()
                .map(Group::scan)
                .collect::<Result<Vec<_>>>()
                .map(Preview::Groups),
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
fn smart_clean(mtm: MainThreadMarker, mut groups: Vec<Group>) -> Option<Task> {
    let alert = dialog(mtm, "Smart Clean", tr::clean_hint());
    let view = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 470., 155.));
    for (i, g) in groups.iter().enumerate() {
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
    if !groups.is_empty() {
        view.addSubview(&picker);
    }
    alert.setAccessoryView(Some(&view));
    if groups.is_empty() {
        alert.runModal();
        return None;
    }
    alert.addButtonWithTitle(&NSString::from_str(tr::app_info_clean()));
    alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
    if alert.runModal() != NSAlertFirstButtonReturn {
        return None;
    }
    let group = groups.remove(picker.indexOfSelectedItem() as usize);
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
        Ok(Preview::Security(report)) => {
            crate::security_ui::show(mtm, report);
            None
        }
        Ok(Preview::Packages(packages)) => crate::migration_ui::select(mtm, packages),
        Ok(Preview::Groups(groups)) => smart_clean(mtm, groups),
        Ok(Preview::App(plan)) => uninstall_dialog(mtm, *plan),
        Ok(Preview::Finished(text)) | Err(text) => {
            dialog(mtm, "Brewbit", &text).runModal();
            None
        }
    }
}
