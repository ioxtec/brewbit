mod activity;
mod activity_ui;
mod alerts;
mod app_details;
mod backup;
mod backup_ui;
mod brew;
mod browser;
mod catalog;
mod cleanup;
mod cleanup_ui;
mod dashboard;
mod discovery;
mod i18n;
mod icons;
mod inventory;
mod managed;
mod menu;
mod migration;
mod migration_ui;
mod panel;
mod platform;
mod policy;
mod process;
mod progress;
mod rollback;
mod rollback_ui;
mod security;
mod security_ui;
mod settings;
mod sources;
mod storefront;
mod tool_icons;
mod uninstall;
mod updater;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--terminal-upgrade") {
        if let Err(e) = brew::terminal() {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--terminal-message") {
        let message = match std::env::args().nth(2).as_deref() {
            Some("intro") => i18n::terminal_intro(),
            Some("done") => i18n::terminal_done(),
            Some("failed") => i18n::terminal_failed(),
            _ => std::process::exit(2),
        };
        println!("{message}");
        return;
    }
    if std::env::args().any(|arg| arg == "--check-helper") {
        if let Err(error) = managed::probe() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        println!("Brewbit installer ready");
        return;
    }
    if std::env::args().any(|arg| arg == "--check-catalog") {
        let lib = catalog::load().expect("signed catalog");
        println!(
            "{} entries, {} installed, {} suggestions",
            lib.apps.len(),
            lib.installed,
            lib.suggestions
        );
        for id in lib.results("", Some(catalog::Status::Adopt)) {
            println!("{}", lib.apps[id].token);
        }
        return;
    }
    let interface_only = std::env::args().any(|arg| arg == "--verify-ui");
    menu::run(
        interface_only || std::env::args().any(|arg| arg == "--verify"),
        interface_only,
    );
}
