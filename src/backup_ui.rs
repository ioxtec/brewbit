use crate::{
    backup::{self, Comparison},
    browser::frame,
    cleanup_ui::{self, Task},
    i18n as tr,
};
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSPopUpButton};
use objc2_foundation::{MainThreadMarker, NSString};

fn dialog(mtm: MainThreadMarker, hint: &str) -> Retained<NSAlert> {
    let a = NSAlert::new(mtm);
    a.setMessageText(&NSString::from_str(tr::backup_title()));
    a.setInformativeText(&NSString::from_str(hint));
    a
}
fn buttons(a: &NSAlert, labels: &[&str]) {
    for label in labels {
        a.addButtonWithTitle(&NSString::from_str(label));
    }
}
fn ask(a: &NSAlert, labels: &[&str]) -> isize {
    buttons(a, labels);
    a.runModal() - NSAlertFirstButtonReturn
}
pub fn choose(mtm: MainThreadMarker) -> Option<Task> {
    NSApplication::sharedApplication(mtm).activate();
    let on = backup::enabled();
    let alert = options(mtm, on, backup::failed());
    match (on, alert.runModal() - NSAlertFirstButtonReturn) {
        (_, 0) => profiles(mtm),
        (true, 1) => Some(Task::Compare),
        (true, 2) => Some(Task::Sync(false)),
        (true, 3) => {
            backup::enable(false);
            None
        }
        (false, 1) => {
            let a = dialog(mtm, tr::sync_consent());
            (ask(&a, &[tr::sync_on(), tr::cancel()]) == 0).then_some(Task::Sync(true))
        }
        _ => None,
    }
}
fn profiles(mtm: MainThreadMarker) -> Option<Task> {
    let a = dialog(mtm, tr::profile_hint());
    let picker = NSPopUpButton::initWithFrame_pullsDown(
        NSPopUpButton::alloc(mtm),
        frame(0., 0., 300., 28.),
        false,
    );
    for label in [tr::profile_work(), tr::profile_home(), tr::profile_dev()] {
        picker.addItemWithTitle(&NSString::from_str(label));
    }
    a.setAccessoryView(Some(&picker));
    let action = ask(&a, &[tr::restore_list(), tr::save(), tr::cancel()]);
    if !matches!(action, 0 | 1) {
        return None;
    }
    let path = match backup::profile(picker.indexOfSelectedItem() as usize) {
        Ok(p) => p,
        Err(e) => {
            dialog(mtm, &e).runModal();
            return None;
        }
    };
    if action == 0 {
        if !path.is_file() {
            dialog(mtm, tr::no_profile()).runModal();
            return None;
        }
        return Some(Task::Profile(path));
    }
    if path.exists()
        && ask(
            &dialog(mtm, tr::overwrite_profile()),
            &[tr::cancel(), tr::save()],
        ) != 1
    {
        return None;
    }
    Some(Task::Export(path))
}
pub fn compare(mtm: MainThreadMarker, reports: Vec<Comparison>) {
    if reports.is_empty() {
        dialog(mtm, tr::no_macs()).runModal();
        return;
    }
    let mut mac = 0;
    let mut page = 0;
    loop {
        let report = &reports[mac];
        let pages = report.rows.len().div_ceil(80);
        let a = dialog(
            mtm,
            &format!(
                "{} · {}/{}\n{}",
                report.title,
                page + 1,
                pages,
                tr::compare_hint()
            ),
        );
        let list = cleanup_ui::list(
            mtm,
            &report.rows[page * 80..((page + 1) * 80).min(report.rows.len())],
        );
        a.setAccessoryView(Some(&list));
        let mut labels = vec![tr::cancel()];
        if page > 0 || mac > 0 {
            labels.push(tr::go_back())
        }
        if page + 1 < pages || mac + 1 < reports.len() {
            labels.push(tr::review_next())
        }
        let choice = ask(&a, &labels);
        if choice <= 0 {
            break;
        }
        if choice == 1 && (page > 0 || mac > 0) {
            if page > 0 {
                page -= 1
            } else {
                mac -= 1;
                page = (reports[mac].rows.len() - 1) / 80
            }
        } else if page + 1 < pages {
            page += 1
        } else if mac + 1 < reports.len() {
            mac += 1;
            page = 0
        } else {
            break;
        }
    }
}

fn options(mtm: MainThreadMarker, on: bool, failed: bool) -> Retained<NSAlert> {
    let alert = dialog(
        mtm,
        if failed && on {
            tr::cloud_failed()
        } else if on {
            tr::cloud_on()
        } else {
            tr::cloud_off()
        },
    );
    let mut labels = vec![tr::profiles()];
    if on {
        labels.extend([tr::compare_macs(), tr::sync_now(), tr::sync_off()]);
    } else {
        labels.push(tr::sync_on());
    }
    labels.push(tr::cancel());

    buttons(&alert, &labels);
    alert
}

pub fn verify(mtm: MainThreadMarker) {
    for (on, failed) in [(false, false), (true, false), (true, true)] {
        let alert = options(mtm, on, failed);
        alert.layout();
        assert_eq!(alert.buttons().count(), if on { 5 } else { 3 });
    }
}
