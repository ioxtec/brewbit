mod brew;
mod browser;
mod catalog;
mod icons;
mod managed;
mod menu;
mod panel;
mod platform;
mod progress;
mod settings;
mod tool_icons;
mod updater;

fn main() {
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
    menu::run(std::env::args().any(|arg| arg == "--verify"));
}
