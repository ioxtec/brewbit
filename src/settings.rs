use crate::i18n as tr;
use crate::{
    platform,
    updater::{self, Updater},
};
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSApplication, NSButton, NSPopUpButton,
    NSTabView, NSTabViewItem, NSTextField, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSPoint, NSRect, NSSize, NSString, NSUserDefaults, ns_string,
};
use std::{process::Command, time::Duration};

pub(crate) const HOURS: [usize; 5] = [1, 3, 6, 12, 24];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preferences {
    pub hours: usize,
    pub start: usize,
    pub end: usize,
    pub presentation: bool,
    pub automatic: bool,
    pub ac_only: bool,
    pub night_only: bool,
    pub idle_only: bool,
    pub include_self_updating: bool,
    pub open_terminal: bool,
}

impl Preferences {
    pub fn load() -> Self {
        let d = NSUserDefaults::standardUserDefaults();
        let hours = d.integerForKey(ns_string!("IntervalHours")) as usize;
        let hour = |key: &NSString, fallback| {
            if d.objectForKey(key).is_some() {
                (d.integerForKey(key) as usize).min(23)
            } else {
                fallback
            }
        };
        Self {
            start: hour(ns_string!("StartHour"), 1),
            end: hour(ns_string!("EndHour"), 6),
            presentation: d.boolForKey(ns_string!("Presentation")),
            hours: if HOURS.contains(&hours) { hours } else { 6 },
            ac_only: d.boolForKey(ns_string!("ACOnly")),
            night_only: d.boolForKey(ns_string!("NightOnly")),
            automatic: !d.boolForKey(ns_string!("CheckOnly")),
            idle_only: !d.boolForKey(ns_string!("InstallWhileActive")),
            include_self_updating: !d.boolForKey(ns_string!("SkipSelfUpdating")),
            open_terminal: d.boolForKey(ns_string!("OpenTerminalForAdminUpdates")),
        }
    }

    pub fn paused(self) -> bool {
        self.presentation || (crate::alerts::quiet() && platform::mirrored())
    }

    pub fn interval(self) -> Duration {
        Duration::from_secs(self.hours as u64 * 3600)
    }

    pub(crate) fn save(self) {
        let d = NSUserDefaults::standardUserDefaults();
        d.setInteger_forKey(self.start as isize, ns_string!("StartHour"));
        d.setInteger_forKey(self.end as isize, ns_string!("EndHour"));
        d.setBool_forKey(self.presentation, ns_string!("Presentation"));
        d.setBool_forKey(self.ac_only, ns_string!("ACOnly"));
        d.setBool_forKey(self.night_only, ns_string!("NightOnly"));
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
    mode: Retained<NSPopUpButton>,
    interval: Retained<NSPopUpButton>,
    times: [Retained<NSPopUpButton>; 2],
    options: Vec<Retained<NSButton>>,
}

impl Dialog {
    fn new(mtm: MainThreadMarker, updater: &Updater) -> Self {
        let prefs = Preferences::load();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(tr::settings_title()));
        let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        let tabs = NSTabView::initWithFrame(NSTabView::alloc(mtm), rect(0., 0., 500., 360.));
        let pages = ["Homebrew", tr::alerts_tab(), "Brewbit"].map(|name| {
            let item = NSTabViewItem::new();
            item.setLabel(&NSString::from_str(name));
            let page = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., 470., 310.));
            item.setView(Some(&page));
            tabs.addTabViewItem(&item);
            page
        });
        let label = |page: usize, y: f64, text: &str| {
            let value = NSString::from_str(text);
            let field = NSTextField::labelWithString(&value, mtm);
            field.setFrame(rect(15., y, 446., 21.));
            field.setToolTip(Some(&value));
            pages[page].addSubview(&field);
        };
        label(0, 279., tr::schedule());
        let times = [prefs.start, prefs.end].map(|selected| {
            let button = NSPopUpButton::initWithFrame_pullsDown(
                NSPopUpButton::alloc(mtm),
                rect(0., 0., 94., 26.),
                false,
            );
            for h in 0..24 {
                button.addItemWithTitle(&NSString::from_str(&format!("{h:02}:00")));
            }
            button.selectItemAtIndex(selected as isize);
            button
        });
        for (i, t) in times.iter().enumerate() {
            t.setAccessibilityLabel(Some(&NSString::from_str(if i == 0 {
                tr::window_start()
            } else {
                tr::window_end()
            })));
            t.setFrameOrigin(NSPoint::new(31. + i as f64 * 115., 51.));
            pages[0].addSubview(t);
        }
        let dash = NSTextField::labelWithString(ns_string!("–"), mtm);
        dash.setFrame(rect(132., 53., 15., 20.));
        pages[0].addSubview(&dash);
        label(0, 22., tr::window_hint());
        let interval = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            rect(13., 248., 182., 28.),
            false,
        );
        for (index, hours) in HOURS.iter().enumerate() {
            interval.addItemWithTitle(&NSString::from_str(&tr::interval(hours)));
            if prefs.hours == *hours {
                interval.selectItemAtIndex(index as isize);
            }
        }
        interval.setAccessibilityLabel(Some(&NSString::from_str(tr::schedule())));
        pages[0].addSubview(&interval);
        let path = objc2_foundation::NSBundle::mainBundle()
            .bundlePath()
            .to_string();
        for (i, text) in [
            if updater.status() == tr::no_sparkle() {
                format!("Brewbit {}", updater::version())
            } else {
                tr::last_check(updater::version(), updater.last_check())
            },
            updater.status().to_owned(),
            updater.details(),
            updater.next_check(),
            if crate::managed::probe_with_timeout(Duration::from_millis(300)).is_ok() {
                tr::ready_helper()
            } else {
                tr::no_helper()
            }
            .to_owned(),
            path,
        ]
        .iter()
        .filter(|s| !s.is_empty())
        .enumerate()
        {
            label(2, 202. - i as f64 * 31., text);
        }
        let d = NSUserDefaults::standardUserDefaults();
        label(2, 277., tr::self_update());
        let mode = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            rect(13., 238., 444., 28.),
            false,
        );
        for title in [
            tr::idle_restart(),
            tr::confirm_restart(),
            tr::manual_update(),
        ] {
            mode.addItemWithTitle(&NSString::from_str(title));
        }
        mode.selectItemAtIndex(updater.mode() as isize);
        mode.setAccessibilityLabel(Some(&NSString::from_str(tr::self_update())));
        pages[2].addSubview(&mode);
        let options = [
            (tr::automatic(), prefs.automatic),
            (tr::idle(), prefs.idle_only),
            (tr::include_auto(), prefs.include_self_updating),
            (tr::login(), platform::login_status() == 1),
            (tr::terminal(), prefs.open_terminal),
            (tr::icons(), crate::icons::enabled()),
            (tr::ac_only(), prefs.ac_only),
            (tr::night_only(), prefs.night_only),
            (tr::presentation(), prefs.presentation),
            (tr::quiet(), d.boolForKey(ns_string!("Quiet"))),
            (tr::weekly(), d.boolForKey(ns_string!("Weekly"))),
            (tr::hide_ok(), d.boolForKey(ns_string!("HideOK"))),
            (
                tr::monthly_clean(),
                d.boolForKey(ns_string!("MonthlyCleanup")),
            ),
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
            let (page, y) = [
                (0, 214.),
                (0, 183.),
                (0, 152.),
                (1, 111.),
                (1, 142.),
                (1, 80.),
                (0, 121.),
                (0, 90.),
                (1, 265.),
                (1, 234.),
                (1, 203.),
                (1, 172.),
                (1, 49.),
            ][index];
            button.setFrameOrigin(NSPoint::new(15., y));
            pages[page].addSubview(&button);
            button
        })
        .collect();
        alert.setAccessoryView(Some(&tabs));
        alert.addButtonWithTitle(&NSString::from_str(tr::save()));
        alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
        Self {
            alert,
            mode,
            interval,
            times,
            options,
        }
    }

    fn values(&self) -> Preferences {
        Preferences {
            start: self.times[0].indexOfSelectedItem() as usize,
            end: self.times[1].indexOfSelectedItem() as usize,
            presentation: self.options[8].state() == 1,
            ac_only: self.options[6].state() == 1,
            night_only: self.options[7].state() == 1,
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
    let next = dialog.values();
    crate::backup::mark_changed(next);
    next.save();
    crate::cleanup::configure_monthly(dialog.options[12].state() == 1);
    for (button, key) in dialog.options[9..12].iter().zip([
        ns_string!("Quiet"),
        ns_string!("Weekly"),
        ns_string!("HideOK"),
    ]) {
        NSUserDefaults::standardUserDefaults().setBool_forKey(button.state() == 1, key);
    }
    NSUserDefaults::standardUserDefaults().setBool_forKey(
        dialog.options[5].state() != 1,
        ns_string!("DisableCatalogIcons"),
    );
    updater.configure(updater::Mode::from_index(dialog.mode.indexOfSelectedItem()));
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
    let dialog = Dialog::new(mtm, updater);
    dialog.alert.layout();
    for button in &dialog.options {
        assert!(
            button.frame().size.width <= 455.,
            "Checkbox too wide: {}",
            button.title()
        );
    }
    for popup in [
        &dialog.interval,
        &dialog.mode,
        &dialog.times[0],
        &dialog.times[1],
    ] {
        assert!(popup.accessibilityLabel().is_some());
    }
    assert_eq!(dialog.values(), Preferences::load());
    assert_eq!(dialog.mode.numberOfItems(), 3);
    assert_eq!(dialog.mode.indexOfSelectedItem(), updater.mode() as isize);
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
