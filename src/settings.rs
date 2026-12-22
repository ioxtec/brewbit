use crate::i18n as tr;
use crate::{
    platform,
    updater::{self, Updater},
};
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSButton, NSPopUpButton, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSPoint, NSRect, NSSize, NSString, NSUserDefaults, ns_string,
};
use std::{process::Command, time::Duration};

const HOURS: [usize; 5] = [1, 3, 6, 12, 24];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preferences {
    pub hours: usize,
    pub automatic: bool,
    pub idle_only: bool,
    pub include_self_updating: bool,
    pub open_terminal: bool,
}

impl Preferences {
    pub fn load() -> Self {
        let d = NSUserDefaults::standardUserDefaults();
        let hours = d.integerForKey(ns_string!("IntervalHours")) as usize;
        Self {
            hours: if HOURS.contains(&hours) { hours } else { 6 },
            automatic: !d.boolForKey(ns_string!("CheckOnly")),
            idle_only: !d.boolForKey(ns_string!("InstallWhileActive")),
            include_self_updating: !d.boolForKey(ns_string!("SkipSelfUpdating")),
            open_terminal: d.boolForKey(ns_string!("OpenTerminalForAdminUpdates")),
        }
    }

    pub fn interval(self) -> Duration {
        Duration::from_secs(self.hours as u64 * 3600)
    }

    fn save(self) {
        let d = NSUserDefaults::standardUserDefaults();
        d.setInteger_forKey(self.hours as isize, ns_string!("IntervalHours"));
        d.setBool_forKey(!self.automatic, ns_string!("CheckOnly"));
        d.setBool_forKey(!self.idle_only, ns_string!("InstallWhileActive"));
        d.setBool_forKey(!self.include_self_updating, ns_string!("SkipSelfUpdating"));
        d.setBool_forKey(
            self.open_terminal,
            ns_string!("OpenTerminalForAdminUpdates"),
        );
    }
}

struct Dialog {
    alert: Retained<NSAlert>,
    interval: Retained<NSPopUpButton>,
    options: Vec<Retained<NSButton>>,
}

impl Dialog {
    fn new(mtm: MainThreadMarker, updater: &Updater) -> Self {
        let prefs = Preferences::load();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(tr::settings_title()));
        alert.setInformativeText(&NSString::from_str(tr::schedule()));
        let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., 435., 336.));
        let interval = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            rect(0., 302., 182., 28.),
            false,
        );
        for (index, hours) in HOURS.iter().enumerate() {
            interval.addItemWithTitle(&NSString::from_str(&tr::interval(hours)));
            if prefs.hours == *hours {
                interval.selectItemAtIndex(index as isize);
            }
        }
        view.addSubview(&interval);
        let heading = objc2_app_kit::NSTextField::labelWithString(
            &NSString::from_str(&tr::last_check(updater::version(), updater.last_check())),
            mtm,
        );
        heading.setFrame(rect(0., 78., 400., 20.));
        view.addSubview(&heading);
        let options = [
            (tr::automatic(), prefs.automatic),
            (tr::idle(), prefs.idle_only),
            (tr::include_auto(), prefs.include_self_updating),
            (tr::login(), platform::login_status() == 1),
            (tr::terminal(), prefs.open_terminal),
            (tr::icons(), crate::icons::enabled()),
            (tr::self_update(), updater.enabled()),
            (tr::idle_restart(), updater::idle_only()),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (label, checked))| {
            // SAFETY: No action or target. Values are read only when saving.
            let button = unsafe {
                NSButton::checkboxWithTitle_target_action(
                    &NSString::from_str(label),
                    None,
                    None,
                    mtm,
                )
            };
            button.setState(isize::from(checked));
            button.sizeToFit();
            button.setFrameOrigin(NSPoint::new(
                1.,
                269. - index as f64 * 33. - if index >= 6 { 25. } else { 0. },
            ));
            view.addSubview(&button);
            button
        })
        .collect();
        alert.setAccessoryView(Some(&view));
        alert.addButtonWithTitle(&NSString::from_str(tr::save()));
        alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
        Self {
            alert,
            interval,
            options,
        }
    }

    fn values(&self) -> Preferences {
        Preferences {
            hours: HOURS[self.interval.indexOfSelectedItem() as usize],
            automatic: self.options[0].state() == 1,
            idle_only: self.options[1].state() == 1,
            include_self_updating: self.options[2].state() == 1,
            open_terminal: self.options[4].state() == 1,
        }
    }
}

pub fn show(mtm: MainThreadMarker, updater: &Updater) -> bool {
    let dialog = Dialog::new(mtm, updater);
    NSApplication::sharedApplication(mtm).activate();
    if dialog.alert.runModal() != NSAlertFirstButtonReturn {
        return false;
    }
    dialog.values().save();
    NSUserDefaults::standardUserDefaults().setBool_forKey(
        dialog.options[5].state() != 1,
        ns_string!("DisableCatalogIcons"),
    );
    updater.configure(
        dialog.options[6].state() == 1,
        dialog.options[7].state() == 1,
    );
    let login = dialog.options[3].state() == 1;
    if !platform::set_login(login) || login != (platform::login_status() == 1) {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(tr::login_error()));
        alert.setInformativeText(&NSString::from_str(tr::login_hint()));
        alert.runModal();
    }
    true
}

pub fn verify_dialog(mtm: MainThreadMarker, updater: &Updater) {
    assert_eq!(Dialog::new(mtm, updater).values(), Preferences::load());
}
pub fn open_terminal(mtm: MainThreadMarker) {
    let launched = std::env::current_exe().and_then(|exe| {
        let script = exe.with_file_name("../Resources/Upgrade.command");
        Command::new("/usr/bin/open")
            .args(["-b", "com.apple.Terminal"])
            .arg(script)
            .status()
    });
    if !launched.is_ok_and(|s| s.success()) {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(tr::terminal_error()));
        alert.setInformativeText(&NSString::from_str(tr::run_upgrade()));
        alert.runModal();
    }
}

pub fn manage_installer(mtm: MainThreadMarker) {
    let installed = crate::managed::supports_catalog();
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(tr::admin_title()));
    let file = if installed {
        alert.setInformativeText(&NSString::from_str(tr::remove_helper()));
        "Brewbit-Remove.pkg"
    } else {
        alert.setInformativeText(&NSString::from_str(tr::helper_info()));
        "Brewbit-Install.pkg"
    };
    alert.addButtonWithTitle(&NSString::from_str(tr::open_installer()));
    alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
    NSApplication::sharedApplication(mtm).activate();
    if alert.runModal() != NSAlertFirstButtonReturn {
        return;
    }
    let launched = std::env::current_exe().and_then(|exe| {
        let path = exe.with_file_name("../Resources").join(file);
        Command::new("/usr/bin/open")
            .args(["-b", "com.apple.installer"])
            .arg(path)
            .status()
    });
    if !launched.is_ok_and(|s| s.success()) {
        let error = NSAlert::new(mtm);
        error.setMessageText(&NSString::from_str(tr::installer_error()));
        error.runModal();
    }
}
