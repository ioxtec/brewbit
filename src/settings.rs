use objc2::rc::Retained;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSButton};
use objc2_foundation::{MainThreadMarker, NSUserDefaults, ns_string};
use std::process::Command;

pub fn auto_open() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("OpenTerminalForAdminUpdates"))
}

fn dialog(mtm: MainThreadMarker) -> (Retained<NSAlert>, Retained<NSButton>) {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(ns_string!("Brewbit · Ustawienia"));
    alert.setInformativeText(ns_string!("Aktualizacje z uprawnieniami administratora\n\nGdy Homebrew wymaga hasła, możesz dokończyć aktualizacje w Terminalu. Hasło wpisujesz tylko na prośbę sudo. Brewbit go nie odczytuje ani nie zapisuje.\n\nJeśli wyłączysz tę opcję, Terminal otworzysz z menu Brewbit."));
    // SAFETY: The checkbox has no action. Its state is read after the modal closes.
    let checkbox = unsafe {
        NSButton::checkboxWithTitle_target_action(
            ns_string!("Otwieraj Terminal automatycznie"),
            None,
            None,
            mtm,
        )
    };
    checkbox.setState(isize::from(auto_open()));
    checkbox.sizeToFit();
    alert.setAccessoryView(Some(&checkbox));
    alert.addButtonWithTitle(ns_string!("Zapisz"));
    alert.addButtonWithTitle(ns_string!("Anuluj"));
    (alert, checkbox)
}

pub fn show(mtm: MainThreadMarker) {
    let (alert, checkbox) = dialog(mtm);
    NSApplication::sharedApplication(mtm).activate();
    if alert.runModal() == NSAlertFirstButtonReturn {
        NSUserDefaults::standardUserDefaults().setBool_forKey(
            checkbox.state() == 1,
            ns_string!("OpenTerminalForAdminUpdates"),
        );
    }
}

pub fn verify_dialog(mtm: MainThreadMarker) {
    let (_, checkbox) = dialog(mtm);
    assert_eq!(checkbox.state() == 1, auto_open());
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
        alert.setMessageText(ns_string!("Nie udało się otworzyć Terminala"));
        alert.setInformativeText(ns_string!(
            "W Terminalu uruchom polecenie brew upgrade --greedy-auto-updates"
        ));
        alert.runModal();
    }
}
