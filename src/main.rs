mod brew;
mod menu;
mod platform;
mod settings;

fn main() {
    menu::run(std::env::args().any(|arg| arg == "--verify"));
}
