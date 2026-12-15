mod brew;
mod managed;
mod menu;
mod platform;
mod settings;

fn main() {
    if std::env::args().any(|arg| arg == "--check-helper") {
        if let Err(error) = managed::probe() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        println!("Brewbit installer ready");
        return;
    }
    menu::run(std::env::args().any(|arg| arg == "--verify"));
}
