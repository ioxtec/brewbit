mod brew;
mod menu;
mod settings;

fn main() {
    menu::run(std::env::args().any(|arg| arg == "--verify"));
}
