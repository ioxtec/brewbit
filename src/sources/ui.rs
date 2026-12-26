use super::{Options, Report};
use crate::{browser::frame, i18n as tr};
use objc2::MainThreadOnly;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSButton, NSView};
use objc2_foundation::{MainThreadMarker, NSString};

pub enum Choice {
    Check,
    InstallMas,
}

pub fn choose(mtm: MainThreadMarker, report: &Report) -> Option<Choice> {
    NSApplication::sharedApplication(mtm).activate();
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(tr::sources_title()));
    let mut hints = vec![tr::sources_hint().to_string()];
    hints.extend(report.notes.iter().cloned());
    alert.setInformativeText(&NSString::from_str(&hints.join("\n\n")));
    let prefs = Options::load();
    let view = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 440., 120.));
    let mut buttons = vec![];
    for (title, state) in [
        ("Mac App Store · mas", prefs.store),
        ("Sparkle", prefs.sparkle),
        ("GitHub Releases", prefs.github),
        (tr::auto_sources(), prefs.automatic),
    ] {
        // SAFETY: Read checkbox state after confirmation, without an action target.
        let check = unsafe {
            NSButton::checkboxWithTitle_target_action(&NSString::from_str(title), None, None, mtm)
        };
        check.setFrame(frame(6., 92. - buttons.len() as f64 * 28., 428., 24.));
        check.setState(isize::from(state));
        view.addSubview(&check);
        buttons.push(check);
    }
    alert.setAccessoryView(Some(&view));
    alert.addButtonWithTitle(&NSString::from_str(tr::sources_check()));
    alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
    if super::mas().is_none() {
        alert.addButtonWithTitle(&NSString::from_str(tr::mas_install()));
    }
    let choice = match alert.runModal() - NSAlertFirstButtonReturn {
        0 => Choice::Check,
        2 => Choice::InstallMas,
        _ => return None,
    };
    Options {
        automatic: buttons[3].state() == 1,
        store: buttons[0].state() == 1 || matches!(choice, Choice::InstallMas),
        sparkle: buttons[1].state() == 1,
        github: buttons[2].state() == 1,
    }
    .save();
    Some(choice)
}
