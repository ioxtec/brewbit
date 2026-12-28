use crate::{
    browser::frame,
    cleanup_ui::Task,
    i18n as tr,
    rollback::{DAYS, Item, LIMITS, Settings},
};
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSButton, NSPopUpButton, NSView};
use objc2_foundation::{MainThreadMarker, NSString};

fn dialog(mtm: MainThreadMarker, hint: &str, labels: &[&str]) -> Retained<NSAlert> {
    let a = NSAlert::new(mtm);
    a.setMessageText(&NSString::from_str(tr::rollback_title()));
    a.setInformativeText(&NSString::from_str(hint));
    for l in labels {
        a.addButtonWithTitle(&NSString::from_str(l));
    }
    a
}
fn picker(
    mtm: MainThreadMarker,
    y: f64,
    w: f64,
    labels: impl Iterator<Item = String>,
) -> Retained<NSPopUpButton> {
    let p = NSPopUpButton::initWithFrame_pullsDown(
        NSPopUpButton::alloc(mtm),
        frame(0., y, w, 28.),
        false,
    );
    for label in labels {
        p.addItemWithTitle(&NSString::from_str(&label))
    }
    p
}
pub fn show(mtm: MainThreadMarker, mut items: Vec<Item>) -> Option<Task> {
    let config = Settings::load();
    let status = if config.enabled {
        tr::rollback_on(LIMITS[config.limit], DAYS[config.days])
    } else {
        tr::rollback_off().into()
    };
    if items.is_empty() {
        let a = dialog(
            mtm,
            &format!("{status}\n\n{}", tr::no_copies()),
            &[tr::settings_menu(), tr::cancel()],
        );
        return if a.runModal() == NSAlertFirstButtonReturn {
            settings(mtm)
        } else {
            None
        };
    }
    let p = picker(
        mtm,
        0.,
        440.,
        items
            .iter()
            .enumerate()
            .map(|(i, item)| format!("{}. {}", i + 1, item.label())),
    );
    let a = dialog(
        mtm,
        &format!("{status}\n\n{}", tr::rollback_hint()),
        &[tr::rollback_action(), tr::settings_menu(), tr::cancel()],
    );
    a.setAccessoryView(Some(&p));
    match a.runModal() - NSAlertFirstButtonReturn {
        0 => {
            let i = p.indexOfSelectedItem() as usize;
            let item = items.get(i)?;
            let mut hint = format!("{}\n\n{}", item.label(), tr::rollback_confirm());
            if item.homebrew() {
                hint.push_str("\n\n");
                hint.push_str(tr::receipt_warning())
            }
            let confirm = dialog(mtm, &hint, &[tr::cancel(), tr::rollback_action()]);
            if confirm.runModal() == NSAlertFirstButtonReturn + 1 {
                return Some(Task::Rollback(Box::new(items.remove(i))));
            }
            None
        }
        1 => settings(mtm),
        _ => None,
    }
}

struct Controls {
    alert: Retained<NSAlert>,
    enabled: Retained<NSButton>,
    limit: Retained<NSPopUpButton>,
    days: Retained<NSPopUpButton>,
}
fn controls(mtm: MainThreadMarker, config: Settings) -> Controls {
    let alert = dialog(mtm, tr::retention_hint(), &[tr::save(), tr::cancel()]);
    let view = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 370., 100.));
    // SAFETY: State is read after dismissal, no action is sent.
    let enabled = unsafe {
        NSButton::checkboxWithTitle_target_action(
            &NSString::from_str(tr::keep_copies()),
            None,
            None,
            mtm,
        )
    };
    enabled.setFrame(frame(0., 68., 370., 26.));
    enabled.setState(config.enabled as isize);
    let limit = picker(mtm, 34., 370., LIMITS.into_iter().map(tr::retain_size));
    let days = picker(mtm, 0., 370., DAYS.into_iter().map(tr::retain_days));
    limit.selectItemAtIndex(config.limit as isize);
    days.selectItemAtIndex(config.days as isize);
    view.addSubview(&enabled);
    view.addSubview(&limit);
    view.addSubview(&days);
    alert.setAccessoryView(Some(&view));
    Controls {
        alert,
        enabled,
        limit,
        days,
    }
}
fn settings(mtm: MainThreadMarker) -> Option<Task> {
    let c = controls(mtm, Settings::load());
    if c.alert.runModal() != NSAlertFirstButtonReturn {
        return None;
    }
    Settings {
        enabled: c.enabled.state() == 1,
        limit: c.limit.indexOfSelectedItem() as usize,
        days: c.days.indexOfSelectedItem() as usize,
    }
    .save();
    Some(Task::Retention)
}
pub fn verify(mtm: MainThreadMarker) {
    let c = controls(
        mtm,
        Settings {
            enabled: true,
            limit: 1,
            days: 1,
        },
    );
    c.alert.layout();
    assert_eq!(c.limit.indexOfSelectedItem(), 1);
    assert_eq!(c.days.indexOfSelectedItem(), 1);
    assert_eq!(c.enabled.state(), 1);
}
