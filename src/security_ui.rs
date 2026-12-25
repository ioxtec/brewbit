use crate::{
    i18n as tr,
    security::{self, Report},
};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSButton};
use objc2_foundation::{MainThreadMarker, NSString, ns_string};

pub fn choose(mtm: MainThreadMarker) -> Option<bool> {
    NSApplication::sharedApplication(mtm).activate();
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(tr::sec_title()));
    alert.setInformativeText(&NSString::from_str(tr::sec_hint()));
    // SAFETY: No action target. Read the checkbox only after confirmation.
    let automatic = unsafe {
        NSButton::checkboxWithTitle_target_action(
            &NSString::from_str(tr::sec_auto()),
            None,
            None,
            mtm,
        )
    };
    automatic.sizeToFit();
    automatic.setState(isize::from(security::automatic()));
    alert.setAccessoryView(Some(&automatic));
    for label in [tr::sec_online(), tr::sec_local(), tr::cancel()] {
        alert.addButtonWithTitle(&NSString::from_str(label));
    }
    let online = match alert.runModal() - NSAlertFirstButtonReturn {
        0 => true,
        1 => false,
        _ => return None,
    };
    security::configure(automatic.state() == 1);
    Some(online)
}

pub fn show(mtm: MainThreadMarker, mut report: Report) {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(tr::sec_title()));
    if report.rows.is_empty() && report.completed {
        report.coverage.push(tr::sec_empty().into());
    } else if !report.rows.is_empty() {
        alert.setAccessoryView(Some(&crate::cleanup_ui::list(mtm, &report.rows)));
    }
    alert.setInformativeText(&NSString::from_str(&report.coverage.join("\n")));
    alert.addButtonWithTitle(ns_string!("OK"));
    alert.runModal();
}
